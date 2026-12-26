// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `sheet` reference project (#136): a V-carved sign, two holes and the
//! cut-out of a panel, on a Setup of the kind `sheet`. The project is there
//! twice, with Z zero on the top of the sheet and on the table. End to end to
//! golden G-code; and a script that makes a Sheet.
//!
//! `FLUUT_BLESS=1` rewrites the golden G-code after a deliberate change;
//! review the diff by eye.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn here(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(p)
}

fn check_file(path: &Path, text: &str) {
    if std::env::var_os("FLUUT_BLESS").is_some() {
        std::fs::write(path, text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(path)
        .unwrap_or_else(|_| panic!("{} missing: run with FLUUT_BLESS=1", path.display()));
    assert_eq!(text, want, "{} differs", path.display());
}

fn tmp(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sheet-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fluut(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fluut"))
        .env("FLUUT_DATA_DIR", env!("CARGO_TARGET_TMPDIR"))
        .args(args)
        .output()
        .unwrap()
}

fn post(project: &Path, out: &Path) -> Output {
    let (p, o) = (project.to_str().unwrap(), out.to_str().unwrap());
    fluut(&[
        "post",
        p,
        "--post",
        "fluut/linuxcnc",
        "-o",
        o,
        "--date",
        "2026-11-01",
        "--time",
        "12:00:00",
    ])
}

/// A copy of the project folder, with `change` made in `sheet.fluut`.
fn copy(name: &str, change: (&str, &str)) -> PathBuf {
    let d = tmp(name);
    std::fs::create_dir_all(d.join("tools")).unwrap();
    for f in ["sheet.dxf", "tools/shop.toml"] {
        std::fs::copy(here("projects/sheet").join(f), d.join(f)).unwrap();
    }
    let text = std::fs::read_to_string(here("projects/sheet/sheet.fluut")).unwrap();
    assert!(text.contains(change.0));
    std::fs::write(d.join("sheet.fluut"), text.replacen(change.0, change.1, 1)).unwrap();
    d.join("sheet.fluut")
}

#[test]
fn projects_are_canonical() {
    for p in ["sheet", "sheet-table"] {
        let text = std::fs::read_to_string(here(&format!("projects/sheet/{p}.fluut"))).unwrap();
        let l = fluut_model::project::read(&text).unwrap();
        assert!(l.warnings.is_empty(), "{p}: {:?}", l.warnings);
        assert_eq!(fluut_model::project::write(&l.project), text, "{p}");
    }
}

#[test]
fn golden_sheets() {
    for p in ["sheet", "sheet-table"] {
        let out = tmp(&format!("golden-{p}")).join("out.nc");
        let o = post(&here(&format!("projects/sheet/{p}.fluut")), &out);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{err}");
        // The cut-out goes 0.2 mm into the table, as the Sheet allows. It is
        // the only toolpath below the sheet.
        assert_eq!(err.matches("cam.sheet.cuts_table").count(), 1, "{err}");
        assert!(err.contains("Cut out"), "{err}");
        let text = std::fs::read_to_string(&out).unwrap();
        check_file(&here(&format!("golden/{p}-linuxcnc.ngc")), &text);
    }
}

/// Every number of the two programs is the same but for Z, which differs by
/// the thickness of the sheet.
#[test]
fn the_zero_changes_only_z() {
    let read =
        |p: &str| std::fs::read_to_string(here(&format!("golden/{p}-linuxcnc.ngc"))).unwrap();
    let (top, table) = (read("sheet"), read("sheet-table"));
    let lines = |s: &str| -> Vec<String> {
        let code = s.lines().filter(|l| !l.starts_with('('));
        code.map(str::to_owned).collect()
    };
    let (top, table) = (lines(&top), lines(&table));
    assert_eq!(top.len(), table.len());
    for (a, b) in top.iter().zip(&table) {
        let (x, y): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
        assert_eq!(x.len(), y.len(), "{a} / {b}");
        // The return height of a cycle is a Z too.
        let cycle = a.starts_with("G8") || a.starts_with("G9");
        for (u, v) in x.iter().zip(&y) {
            let height = u.starts_with('Z') || (cycle && u.starts_with('R'));
            if !height {
                assert_eq!(u, v, "{a} / {b}");
                continue;
            }
            let (u, v): (f64, f64) = (u[1..].parse().unwrap(), v[1..].parse().unwrap());
            assert!((v - u - 6.0).abs() < 2e-3, "{a} / {b}");
        }
    }
}

/// Too deep: no file is written, and the message says by how much.
#[test]
fn a_cut_too_deep_writes_no_program() {
    let p = copy(
        "deep",
        (
            "{ ref = \"stock_bottom\", offset = -0.2 }",
            "{ ref = \"stock_bottom\", offset = -0.21 }",
        ),
    );
    let out = p.with_file_name("out.nc");
    let o = post(&p, &out);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success());
    assert!(!out.exists());
    assert!(err.contains("cam.sheet.below_limit"), "{err}");
    assert!(err.contains("0.210 mm below the sheet"), "{err}");
}

/// There is no model to compare with: no number says that nothing is left.
#[test]
fn a_simulation_says_that_nothing_is_compared() {
    let o = fluut(&["sim", here("projects/sheet/sheet.fluut").to_str().unwrap()]);
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    assert!(o.status.success(), "{err}");
    let line = out.lines().find(|l| l.starts_with("s1 ")).unwrap();
    assert!(
        line.contains("3 toolpaths, time ") && !line.contains("; rest"),
        "{line}"
    );
    assert!(err.contains("sim.part.none"), "{err}");
}

#[test]
fn a_file_with_a_region_is_refused() {
    let p = copy(
        "region",
        ("cut_through = 0.2", "region = { floor_z = -20 }"),
    );
    let o = fluut(&["calc", p.to_str().unwrap()]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success());
    assert!(err.contains("`setup[0].region`"), "{err}");
}

#[test]
fn a_script_makes_a_sheet_and_posts_it() {
    let start = std::fs::read_to_string(here("projects/sheet/sheet.fluut")).unwrap();
    let without = &start[start.find("[[setup]]").unwrap()..];
    let p = copy("script", (without, ""));
    let script = p.with_file_name("sheet.rhai");
    std::fs::write(
        &script,
        r##"
        let p = fluut.project;
        let s = p.add_setup(#{
            name: "Panel", kind: "sheet", material: "Plywood",
            sheet: #{ width: 120, length: 80, thickness: 6 },
        });
        print(s.kind);
        print(s.cut_through);
        s.zero = #{ method: "sheet", at: "centre", z: "table" };
        for a in ["a1", "a2"] { s.place(a, #{ anchor: "centre", at: [0, 0] }); }
        // A cut-out has a depth: through the sheet. Nothing else has.
        s.add_toolpath("contour_2d", #{
            name: "Cut out", tool: "shop#flat-6",
            geometry: #{ drive_curves: [#{ artwork: "a1" }] },
        });
        let t = s.add_toolpath("engrave", #{
            name: "Sign", tool: "shop#v-60",
            geometry: #{ drive_curves: [#{ artwork: "a2" }] },
        });
        try { p.post("all", "out.ngc", #{ post: "fluut/linuxcnc" }) } catch (e) { print(`${e}`) }
        t.passes.max_depth = 1.5;
        try { s.stock = #{ kind: "block", margin: [1, 1, 1] } } catch (e) { print(`${e}`) }
        p.post("all", "out.ngc", #{ post: "fluut/linuxcnc" });
        p.save();
        "##,
    )
    .unwrap();
    let o = fluut(&["run", script.to_str().unwrap(), p.to_str().unwrap()]);
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    assert!(o.status.success(), "{out}\n{err}");
    let l: Vec<&str> = out.lines().collect();
    assert_eq!(l[0], "sheet", "{out}");
    assert!(out.contains("passes.max_depth"), "{out}");
    assert!(out.contains("`stock` cannot be used in a Sheet"), "{out}");
    let g = std::fs::read_to_string(p.with_file_name("out.ngc")).unwrap();
    assert!(g.contains("Z0 is the TABLE under the sheet"), "{g}");
    assert!(g.contains("(Cut out)") && g.contains("(Sign)"), "{g}");
    let saved = std::fs::read_to_string(&p).unwrap();
    assert!(saved.contains("= \"sheet\""), "{saved}");
    assert!(
        saved.starts_with("format  = \"fluut.project/1.5\""),
        "{saved}"
    );
}
