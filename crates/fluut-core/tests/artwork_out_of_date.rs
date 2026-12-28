// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which toolpaths go out of date when something changes (D19 §3.7, CH-29).
//!
//! A toolpath that wrongly stays current is the worst error here: its program
//! would be posted for a drawing that has moved. So there are three tests.
//! The table has every input and every kind of pick, and says for each pair
//! whether it changes the toolpath. After each change of the table, and after
//! random ones, a session that never calculated before does all the work
//! again: what still counts as current must be the same as there.

use fluut_core::graph::NodeId;
use fluut_core::{JobState, Session, Targets};
use fluut_model::Diagnostic;
use fluut_model::edit::{ArtworkEdit, Edit};
use fluut_model::hash::sha256_hex;
use fluut_path::ToolpathResult;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const TOOLS: &str = r#"
format = "fluut.tools/1"
id     = "shop"
name   = "Shop"

[[tool]]
id = "flat"
name = "3 mm flat"
number = 1
shape = "flat"
diameter = 3.0
flute_length = 20
  [[tool.preset]]
  material = "MDF"
  rpm = 18000
  feed = 2000
  plunge = 600
  stepover = 1.2
  step_down = 2.0

[[tool]]
id = "big"
name = "6 mm flat"
number = 2
shape = "flat"
diameter = 6.0
flute_length = 20
  [[tool.preset]]
  material = "MDF"
  rpm = 15000
  feed = 3000
  plunge = 700
  stepover = 2.4
  step_down = 3.0

[[tool]]
id = "small"
name = "2 mm flat"
number = 3
shape = "flat"
diameter = 2.0
flute_length = 20
  [[tool.preset]]
  material = "MDF"
  rpm = 20000
  feed = 900
  plunge = 400
  stepover = 0.8
  step_down = 1.5

[[tool]]
id = "mid"
name = "4 mm flat"
number = 4
shape = "flat"
diameter = 4.0
flute_length = 20
  [[tool.preset]]
  material = "MDF"
  rpm = 15000
  feed = 2500
  plunge = 650
  stepover = 1.6
  step_down = 2.5

[[tool]]
id = "tiny"
name = "1.5 mm flat"
number = 5
shape = "flat"
diameter = 1.5
flute_length = 20
  [[tool.preset]]
  material = "MDF"
  rpm = 20000
  feed = 600
  plunge = 300
  stepover = 0.5
  step_down = 1.0

[[tool]]
id = "vee"
name = "60 degree V"
number = 6
shape = "v"
diameter = 12.0
half_angle_deg = 30
tip_diameter = 0.2
flute_length = 21
  [[tool.preset]]
  material = "MDF"
  rpm = 16000
  feed = 1200
  plunge = 500

[[tool]]
id = "wide"
name = "90 degree V"
number = 7
shape = "v"
diameter = 12.0
half_angle_deg = 45
flute_length = 22
  [[tool.preset]]
  material = "MDF"
  rpm = 16000
  feed = 1300
  plunge = 500
"#;

/// The curves of `one.dxf`: layer, then the lines of the entity.
fn curves() -> Vec<String> {
    let p = [[0, 0], [60, 0], [60, 40], [0, 40]];
    let mut v: Vec<String> = (0..4)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % 4]);
            line("Frame", a, b)
        })
        .collect();
    v.push(circle("Holes", 15, 20, 5));
    v.push(circle("Holes", 45, 20, 8));
    v
}

fn line(layer: &str, a: [i32; 2], b: [i32; 2]) -> String {
    format!(
        "0\nLINE\n8\n{layer}\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n",
        a[0], a[1], b[0], b[1]
    )
}

fn circle(layer: &str, x: i32, y: i32, r: i32) -> String {
    format!("0\nCIRCLE\n8\n{layer}\n10\n{x}\n20\n{y}\n40\n{r}\n")
}

fn dxf(curves: &[String]) -> String {
    let c = curves.concat();
    format!("0\nSECTION\n2\nENTITIES\n{c}0\nENDSEC\n0\nEOF\n")
}

/// `two.svg`: a rectangle, and a circle round it that is hidden.
const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="50mm" viewBox="0 0 60 50">
<rect id="plate" x="15" y="15" width="30" height="20" fill="none" stroke="#ff0000"/>
<circle id="guide" cx="30" cy="25" r="22" display="none" fill="none" stroke="#0000ff"/>
</svg>
"##;

/// The toolpaths, each alone on a Sheet of its own, because each one also
/// depends on what those before it on the same Setup left of the stock.
/// `t8` is on a 3-axis Setup and cuts the drawing itself. That Setup has the
/// bodies of all files, so every new version of a file changes it. `t9` has a
/// list of tools. `t10` is a V-carving inside a border, with tools for its
/// flat areas.
const PATHS: [(&str, &str, &str); 10] = [
    ("t1", "trace", "drive_curves = [{ artwork = \"a1\" }]"),
    (
        "t2",
        "trace",
        "drive_curves = [{ artwork = \"a1\", curve = \"e-g1.1.0\" }]",
    ),
    ("t3", "bore", "drive_curves = [{ artwork = \"a2\" }]"),
    ("t4", "trace", "drive_curves = [{ artwork = \"a3\" }]"),
    ("t5", "trace", "drive_curves = [HIDDEN]"),
    ("t6", "face", ""),
    (
        "t7",
        "pocket_2d",
        "drive_curves = [{ artwork = \"a3\" }]\n    \
         boundary = { curves = [{ artwork = \"a4\" }] }",
    ),
    ("t8", "trace", "drive_curves = [{ body = \"b-g1.1\" }]"),
    ("t9", "pocket_2d", "drive_curves = [{ artwork = \"a2\" }]"),
    (
        "t10",
        "engrave",
        "drive_curves = [{ artwork = \"a2\" }]\n    \
         border = { curves = [{ artwork = \"a4\" }] }",
    ),
];

/// What is calculated: the toolpaths, and the parts of the one with a list.
const NODES: [&str; 14] = [
    "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9~1", "t9~2", "t9~3", "t10~1", "t10~2",
    "t10~3",
];

const LIST: [&str; 3] = ["shop#big", "shop#flat", "shop#small"];
const FLAT: [&str; 2] = ["shop#big", "shop#small"];

/// The file text of a list, of `tool` or `tool, stepover = 1`.
fn list_text(tools: &[&str]) -> String {
    let entry = |t: &&str| {
        let (tool, more) = t.split_at(t.find(',').unwrap_or(t.len()));
        format!("{{ tool = \"{tool}\"{more} }}")
    };
    format!(
        "[{}]",
        tools.iter().map(entry).collect::<Vec<_>>().join(", ")
    )
}

fn text(hidden: &str) -> String {
    let mut s = String::from(
        "format = \"fluut.project/1.5\"\nname = \"P\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-3axis-router@1\"\n\n[[geometry]]\nid = \"g1\"\n\
         path = \"one.dxf\"\nkind = \"dxf\"\nunit = \"mm\"\n\n[[geometry]]\nid = \"g2\"\n\
         path = \"two.svg\"\nkind = \"svg\"\n",
    );
    for (id, name, rest) in [
        ("a1", "All", "source = \"g1\""),
        ("a2", "Holes", "source = \"g1\"\nlayers = [\"Holes\"]"),
        ("a3", "Plate", "source = \"g2\""),
        ("a4", "Limit", "source = \"g1\"\nlayers = [\"Frame\"]"),
        ("a5", "Not used", "source = \"g1\""),
    ] {
        writeln!(
            s,
            "\n[[artwork]]\nid = \"{id}\"\nname = \"{name}\"\nkind = \"file\"\n{rest}"
        )
        .unwrap();
    }
    for (i, (t, ty, geometry)) in PATHS.iter().enumerate() {
        let id = i + 1;
        write!(s, "\n[[setup]]\nid = \"s{id}\"\nname = \"{id}\"\n").unwrap();
        s.push_str("material = \"MDF\"\n");
        if *t == "t8" {
            s.push_str("kind = \"three_axis\"\nstock = { kind = \"block\", margin = [5, 5, 2] }\n");
        } else {
            s.push_str(
                "kind = \"sheet\"\nsheet = { width = 100, length = 80, thickness = 6 }\n\
                 zero = { method = \"sheet\", at = \"centre\", z = \"top\" }\n",
            );
            for a in ["a1", "a2", "a3", "a4", "a5"] {
                write!(
                    s,
                    "\n  [[setup.artwork]]\n  artwork = \"{a}\"\n  anchor = \"centre\"\n  at = [0, 0]\n"
                )
                .unwrap();
            }
        }
        let list = *t == "t9";
        let carving = *t == "t10";
        let tool = match *t {
            "t9" => "",
            "t10" => "tool = \"shop#vee\"",
            _ => "tool = \"shop#flat\"",
        };
        let bottom =
            "[setup.toolpath.heights]\n    bottom = { ref = \"stock_top\", offset = -2 }\n";
        write!(
            s,
            "\n  [[setup.toolpath]]\n  id = \"{t}\"\n  name = \"{t}\"\n  type = \"{ty}\"\n  \
             {tool}\n    [setup.toolpath.geometry]\n    {}\n    {}",
            geometry.replace("HIDDEN", hidden),
            if carving { "" } else { bottom }
        )
        .unwrap();
        if list {
            write!(
                s,
                "    [setup.toolpath.passes]\n    tools = {}\n    wall_allowance = 0.2\n",
                list_text(&LIST)
            )
            .unwrap();
        }
        if carving {
            write!(
                s,
                "[setup.toolpath.passes]\n    max_depth = 1.5\n    flat_tools = {}\n",
                list_text(&FLAT)
            )
            .unwrap();
        }
    }
    s
}

/// Writes a drawing, and keeps this version of it: after an undo the project
/// has an older one than the folder.
fn write(d: &Path, file: &str, text: &str) {
    std::fs::write(d.join(file), text).unwrap();
    std::fs::write(d.join(version(text)), text).unwrap();
}

fn version(text: &str) -> String {
    sha256_hex(text.as_bytes()).replace(':', "-")
}

fn folder(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("out-of-date-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("tools")).unwrap();
    d
}

/// The project of the tests, calculated.
fn project(name: &str) -> (Session, PathBuf) {
    let d = folder(name);
    std::fs::write(d.join("tools/shop.toml"), TOOLS).unwrap();
    write(&d, "one.dxf", &dxf(&curves()));
    write(&d, "two.svg", SVG);
    let f = d.join("p.fluut");
    let open = |t: &str| {
        std::fs::write(&f, t).unwrap();
        Session::open(&f, &[]).unwrap()
    };
    // The curves of the guide, by their own names.
    let s = open(&text(""));
    let all = fluut_core::artwork::curves(&s.project, &s.store, "a3").unwrap();
    let hidden = (all.iter().filter(|c| c.look.hidden))
        .map(|c| format!("{{ artwork = \"a3\", curve = {:?} }}", c.id));
    let hidden = hidden.collect::<Vec<_>>().join(", ");
    assert!(!hidden.is_empty());
    s.close();
    let mut s = open(&text(&hidden));
    for r in s.calculate(&Targets::All) {
        assert!(matches!(r.state, JobState::Done { .. }), "{r:#?}");
    }
    (s, d)
}

fn hashes(s: &Session) -> Vec<String> {
    let g = s.graph();
    let hash = |t: &&str| {
        let h = g.hash(&NodeId::Result((*t).into()));
        h.unwrap_or("none").to_owned()
    };
    NODES.iter().map(hash).collect()
}

type Work = BTreeMap<String, (Option<Arc<ToolpathResult>>, Vec<Diagnostic>)>;

fn all_work(s: &mut Session) -> Work {
    let r = s.calculate(&Targets::All);
    r.into_iter()
        .map(|r| {
            let done = matches!(r.state, JobState::Done { .. });
            let result = s.result(&r.toolpath).filter(|_| done);
            (r.toolpath, (result, r.diagnostics))
        })
        .collect()
}

/// What counts as current now must be what a session gets that has nothing
/// from before.
fn assert_true(s: &mut Session, d: &Path, what: &str) {
    let name = d.file_name().unwrap().to_string_lossy().into_owned();
    let cold = folder(&format!("cold-{name}"));
    for g in &s.project.geometry {
        let version = s.store.source(&g.id).unwrap().hash.replace(':', "-");
        std::fs::copy(d.join(version), cold.join(&g.path)).unwrap();
    }
    std::fs::copy(d.join("tools/shop.toml"), cold.join("tools/shop.toml")).unwrap();
    let f = cold.join("p.fluut");
    std::fs::write(&f, fluut_model::project::write(&s.project)).unwrap();
    let mut fresh = Session::open(&f, &[]).unwrap();
    let current: BTreeMap<String, Arc<ToolpathResult>> = (s.divided().project().setups.iter())
        .flat_map(|x| x.toolpaths.iter())
        .filter_map(|t| Some((t.id.clone(), s.result(&t.id)?)))
        .collect();
    let truth = all_work(&mut fresh);
    let now = all_work(s);
    for (t, (result, told)) in &truth {
        if let Some(c) = current.get(t) {
            let same = result.as_ref().is_some_and(|r| r == c);
            assert!(
                same,
                "{what}: {t} stayed current, and its result is another"
            );
        }
        let n = &now[t];
        assert_eq!(n.0, *result, "{what}: {t}");
        assert_eq!(n.1, *told, "{what}: {t}");
    }
    fresh.close();
}

fn sheets(s: &Session) -> Vec<String> {
    let all = s.project.setups.iter().map(|x| x.id.clone());
    all.filter(|x| s.is_sheet(x)).collect()
}

/// Sets `key` of `artwork` on every Sheet.
fn place(s: &mut Session, artwork: &str, key: &str, v: &str) {
    for setup in sheets(s) {
        s.apply(Edit::Artwork(ArtworkEdit::SetPlace {
            setup,
            artwork: artwork.into(),
            key: key.into(),
            value: Some(v.into()),
        }))
        .unwrap();
    }
}

fn set(s: &mut Session, artwork: &str, key: &str, v: &str) {
    s.apply(Edit::Artwork(ArtworkEdit::Set {
        artwork: artwork.into(),
        key: key.into(),
        value: Some(v.into()),
    }))
    .unwrap();
}

/// Sets `key` of every Sheet.
fn sheet(s: &mut Session, key: &str, v: &str) {
    for id in sheets(s) {
        s.apply(Edit::set_setup_field(&id, key, Some(v))).unwrap();
    }
}

fn param(s: &mut Session, key: &str, v: &str) {
    for (t, ..) in PATHS {
        // A V-carving has no bottom height.
        if t != "t10" {
            s.apply(Edit::set_toolpath_field(t, key, Some(v))).unwrap();
        }
    }
}

/// Sets `key` of the V-carving.
fn carve(s: &mut Session, key: &str, v: &str) {
    s.apply(Edit::set_toolpath_field("t10", key, Some(v)))
        .unwrap();
}

fn flat<const N: usize>(s: &mut Session, tools: [&str; N]) {
    carve(s, "passes.flat_tools", &list_text(&tools));
}

/// Sets `key` of the toolpath with the list.
fn pocket(s: &mut Session, key: &str, v: &str) {
    s.apply(Edit::set_toolpath_field("t9", key, Some(v)))
        .unwrap();
}

fn list<const N: usize>(s: &mut Session, tools: [&str; N]) {
    pocket(s, "passes.tools", &list_text(&tools));
}

/// Changes the tool library.
fn library(s: &mut Session, d: &Path, from: &str, to: &str) {
    assert!(TOOLS.contains(from), "{from}");
    let t = TOOLS.replacen(from, to, 1);
    std::fs::write(d.join("tools/shop.toml"), t).unwrap();
    s.reload_tool_libraries();
}

fn file(s: &mut Session, d: &Path, id: &str, text: &str) {
    let f = if id == "g1" { "one.dxf" } else { "two.svg" };
    write(d, f, text);
    s.reimport(id).unwrap();
}

/// `one.dxf` with the entity `i` in place of the one that is there.
fn with(i: usize, new: String) -> String {
    let mut c = curves();
    c[i] = new;
    dxf(&c)
}

fn svg(from: &str, to: &str) -> String {
    assert!(SVG.contains(from), "{from}");
    SVG.replacen(from, to, 1)
}

type Change = fn(&mut Session, &Path);

/// Every input: what changes, which of [`NODES`] it changes, and how it is
/// done. `x` is out of date, `.` stays current.
const TABLE: &[(&str, &str, Change)] = &[
    // The place of artwork.
    ("a1 at", "xx...... ... ...", |s, _| {
        place(s, "a1", "at", "[1, 0]")
    }),
    ("a1 anchor", "xx...... ... ...", |s, _| {
        place(s, "a1", "anchor", "\"left\"")
    }),
    ("a1 turn", "xx...... ... ...", |s, _| {
        place(s, "a1", "turn", "10")
    }),
    ("a1 scale", "xx...... ... ...", |s, _| {
        place(s, "a1", "scale", "[0.5, 0.5]")
    }),
    ("a1 mirror", "xx...... ... ...", |s, _| {
        place(s, "a1", "mirror", "true")
    }),
    ("a1 hidden", "........ ... ...", |s, _| {
        place(s, "a1", "hidden", "true")
    }),
    ("a1 locked", "........ ... ...", |s, _| {
        place(s, "a1", "locked", "true")
    }),
    ("a2 at", "..x..... xxx xxx", |s, _| {
        place(s, "a2", "at", "[0, 1]")
    }),
    ("a3 at", "...xx.x. ... ...", |s, _| {
        place(s, "a3", "at", "[1, 1]")
    }),
    ("a4 at", "......x. ... xxx", |s, _| {
        place(s, "a4", "at", "[2, 0]")
    }),
    ("a5 at", "........ ... ...", |s, _| {
        place(s, "a5", "at", "[2, 0]")
    }),
    ("drawing order", "........ ... ...", |s, _| {
        for setup in sheets(s) {
            s.apply(Edit::Artwork(ArtworkEdit::MovePlace {
                setup,
                artwork: "a1".into(),
                to: 4,
            }))
            .unwrap();
        }
    }),
    // Not there any more.
    ("a1 off the Sheet", "xx...... ... ...", |s, _| {
        for setup in sheets(s) {
            s.apply(Edit::Artwork(ArtworkEdit::Unplace {
                setup,
                artwork: "a1".into(),
            }))
            .unwrap();
        }
    }),
    ("a3 removed", "...xx.x. ... ...", |s, _| {
        s.apply(Edit::Artwork(ArtworkEdit::Remove("a3".into())))
            .unwrap();
    }),
    ("a5 removed", "........ ... ...", |s, _| {
        s.apply(Edit::Artwork(ArtworkEdit::Remove("a5".into())))
            .unwrap();
    }),
    // What an artwork is.
    ("a1 name", "........ ... ...", |s, _| {
        set(s, "a1", "name", "\"New\"")
    }),
    // The holes are in the frame, so the box and the picked line stay.
    ("a1 layers, one less", "x....... ... ...", |s, _| {
        set(s, "a1", "layers", "[\"Frame\"]")
    }),
    (
        "a1 layers, not the picked one",
        "xx...... ... ...",
        |s, _| set(s, "a1", "layers", "[\"Holes\"]"),
    ),
    ("a1 layers, all by name", "........ ... ...", |s, _| {
        set(s, "a1", "layers", "[\"Frame\", \"Holes\"]")
    }),
    ("a1 source", "xx...... ... ...", |s, _| {
        set(s, "a1", "source", "\"g2\"")
    }),
    ("a2 layers", "..x..... xxx xxx", |s, _| {
        set(s, "a2", "layers", "[\"Frame\", \"Holes\"]")
    }),
    ("more artwork", "........ ... ...", |s, _| {
        s.apply(Edit::Artwork(ArtworkEdit::Add {
            at: Some(0),
            text: "[[artwork]]\nid = \"a6\"\nkind = \"file\"\nsource = \"g1\"\n".into(),
        }))
        .unwrap();
        for setup in sheets(s) {
            s.apply(Edit::Artwork(ArtworkEdit::Place {
                setup,
                at: Some(0),
                text: "[[setup.artwork]]\nartwork = \"a6\"\nanchor = \"left\"\nat = [0, 0]\n"
                    .into(),
            }))
            .unwrap();
        }
    }),
    // The files.
    ("the picked line moves", "xx....xx ... xxx", |s, d| {
        file(s, d, "g1", &with(0, line("Frame", [0, -5], [60, 0])))
    }),
    (
        "another line moves, in the box",
        "x.....xx ... xxx",
        |s, d| file(s, d, "g1", &with(2, line("Frame", [60, 40], [0, 39]))),
    ),
    ("a hole gets larger", "x.x....x xxx xxx", |s, d| {
        file(s, d, "g1", &with(4, circle("Holes", 15, 20, 6)))
    }),
    ("a hole more", "x.x....x xxx xxx", |s, d| {
        let mut c = curves();
        c.push(circle("Holes", 30, 20, 2));
        file(s, d, "g1", &dxf(&c));
    }),
    ("a curve that cannot be read", "x.x....x xxx xxx", |s, d| {
        let mut c = curves();
        c.push("0\nCIRCLE\n8\nHoles\n10\n30\n20\n20\n40\nx\n".into());
        file(s, d, "g1", &dxf(&c));
    }),
    ("a layer more, in the box", "x......x ... ...", |s, d| {
        let mut c = curves();
        c.push(line("Notes", [10, 10], [12, 10]));
        file(s, d, "g1", &dxf(&c));
    }),
    ("only the text of the file", ".......x ... ...", |s, d| {
        file(s, d, "g1", &format!("999\nA note\n{}", dxf(&curves())))
    }),
    ("a colour", ".......x ... ...", |s, d| {
        file(s, d, "g2", &svg("#ff0000", "#00ff00"))
    }),
    ("the name of a shape", ".......x ... ...", |s, d| {
        file(s, d, "g2", &svg("plate", "panel"))
    }),
    ("the shown curve grows", "...xx.xx ... ...", |s, d| {
        file(s, d, "g2", &svg("width=\"30\"", "width=\"31\""))
    }),
    // It is all that the drawing shows, so its middle, and with it the whole
    // of it, is still at the same place of the sheet. The hidden one is not.
    ("the shown curve moves", "....x..x ... ...", |s, d| {
        file(s, d, "g2", &svg("x=\"15\"", "x=\"14\""))
    }),
    ("the hidden curve moves", "....x..x ... ...", |s, d| {
        file(s, d, "g2", &svg("cx=\"30\"", "cx=\"31\""))
    }),
    ("the hidden curve is shown", "...xx.xx ... ...", |s, d| {
        file(s, d, "g2", &svg("display=\"none\" ", ""))
    }),
    // The Sheet.
    ("width", "xxxxxxx. xxx xxx", |s, _| {
        sheet(s, "sheet", "{ width = 101, length = 80, thickness = 6 }")
    }),
    ("length", "xxxxxxx. xxx xxx", |s, _| {
        sheet(s, "sheet", "{ width = 100, length = 81, thickness = 6 }")
    }),
    ("thickness", "xxxxxxx. xxx xxx", |s, _| {
        sheet(s, "sheet", "{ width = 100, length = 80, thickness = 5 }")
    }),
    ("work zero, place", "xxxxxxx. xxx xxx", |s, _| {
        sheet(
            s,
            "zero",
            "{ method = \"sheet\", at = \"front_left\", z = \"top\" }",
        )
    }),
    ("work zero, height", "xxxxxxx. xxx xxx", |s, _| {
        sheet(
            s,
            "zero",
            "{ method = \"sheet\", at = \"centre\", z = \"table\" }",
        )
    }),
    ("cut_through", "xxxxxxx. xxx xxx", |s, _| {
        sheet(s, "cut_through", "0.5")
    }),
    ("clearance", "xxxxxxx. xxx xxx", |s, _| {
        sheet(s, "clearance", "{ kind = \"plane\", offset = 25 }")
    }),
    ("fixtures", "xxxxxxx. xxx xxx", |s, _| {
        sheet(
            s,
            "fixtures",
            "[{ kind = \"clamp\", min = [0, 0, 0], max = [5, 5, 10] }]",
        )
    }),
    // The toolpath and its tool.
    ("depth", "xxxxxxxx xxx xxx", |s, _| {
        param(s, "heights.bottom", "{ ref = \"stock_top\", offset = -3 }");
        carve(s, "passes.max_depth", "1.8");
    }),
    ("the picks", "x....... ... ...", |s, _| {
        let p = "[{ artwork = \"a5\" }]";
        s.apply(Edit::set_toolpath_field(
            "t1",
            "geometry.drive_curves",
            Some(p),
        ))
        .unwrap();
    }),
    ("the tool", "xxxxxxxx .xx ...", |s, d| {
        let t = TOOLS.replace("diameter = 3.0", "diameter = 2.5");
        std::fs::write(d.join("tools/shop.toml"), t).unwrap();
        s.reload_tool_libraries();
    }),
    // A list of tools (#144): its parts are calculated, each with its own.
    ("a tool only in the list", "........ xxx xxx", |s, d| {
        library(s, d, "diameter = 6.0", "diameter = 5.5")
    }),
    ("the last tool of the list", "........ ..x .xx", |s, d| {
        library(s, d, "diameter = 2.0", "diameter = 1.9")
    }),
    ("its stepover in the library", "........ ..x .xx", |s, d| {
        library(s, d, "stepover = 0.8", "stepover = 0.7")
    }),
    (
        "its step-down in the library",
        "........ ..x .xx",
        |s, d| library(s, d, "step_down = 1.5", "step_down = 1.4"),
    ),
    ("its feed in the library", "........ ... ...", |s, d| {
        library(s, d, "feed = 900", "feed = 800")
    }),
    ("the first entry, tool", "........ xxx ...", |s, _| {
        list(s, ["shop#mid", "shop#flat", "shop#small"])
    }),
    ("the second entry, tool", "........ .xx ...", |s, _| {
        list(s, ["shop#big", "shop#mid", "shop#small"])
    }),
    ("the last entry, tool", "........ ..x ...", |s, _| {
        list(s, ["shop#big", "shop#flat", "shop#tiny"])
    }),
    ("two entries change places", "........ .xx ...", |s, _| {
        list(s, ["shop#big", "shop#small", "shop#flat"])
    }),
    ("an entry less", "........ .xx ...", |s, _| {
        list(s, ["shop#big", "shop#flat"])
    }),
    // The last tool goes along the wall and says what is left.
    ("an entry more", "........ ..x ...", |s, _| {
        list(s, ["shop#big", "shop#flat", "shop#small", "shop#tiny"])
    }),
    ("the first entry, stepover", "........ xxx ...", |s, _| {
        list(s, ["shop#big, stepover = 2.1", "shop#flat", "shop#small"])
    }),
    ("the second entry, stepover", "........ .xx ...", |s, _| {
        list(s, ["shop#big", "shop#flat, stepover = 1.1", "shop#small"])
    }),
    ("the last entry, stepover", "........ ..x ...", |s, _| {
        list(s, ["shop#big", "shop#flat", "shop#small, stepover = 0.6"])
    }),
    ("the second entry, step_down", "........ .xx ...", |s, _| {
        list(s, ["shop#big", "shop#flat, step_down = 1", "shop#small"])
    }),
    ("the entries, feed and speed", "........ ... ...", |s, _| {
        list(
            s,
            [
                "shop#big, feed = 77",
                "shop#flat, spindle_rpm = 7777",
                "shop#small",
            ],
        )
    }),
    ("wall_allowance", "........ xxx ...", |s, _| {
        pocket(s, "passes.wall_allowance", "0.3")
    }),
    ("wall_pass", "........ ..x ...", |s, _| {
        pocket(s, "passes.wall_pass", "\"first\"")
    }),
    ("pocket_order", "........ xxx ...", |s, _| {
        pocket(s, "passes.pocket_order", "\"shortest\"")
    }),
    ("stock_to_leave", "........ xxx ...", |s, _| {
        pocket(s, "passes.stock_to_leave", "0.1")
    }),
    ("the plan's name", "........ ... ...", |s, _| {
        pocket(s, "name", "\"New\"")
    }),
    ("coolant", "........ ... ...", |s, _| {
        pocket(s, "tool_params.coolant", "\"mist\"")
    }),
    // A V-carving (#146): the tools for its flat areas clear the floor that
    // the V tool gives them, so all that is about it changes them too.
    ("the V tool's angle", "........ ... xxx", |s, d| {
        library(s, d, "half_angle_deg = 30", "half_angle_deg = 31")
    }),
    ("the V tool's tip", "........ ... xxx", |s, d| {
        library(s, d, "tip_diameter = 0.2", "tip_diameter = 0.3")
    }),
    ("the V tool's corner radius", "........ ... xxx", |s, d| {
        library(s, d, "tip_diameter = 0.2", "corner_radius = 0.2")
    }),
    ("the V tool's flute", "........ ... xxx", |s, d| {
        library(s, d, "flute_length = 21", "flute_length = 1")
    }),
    ("the V tool's feed", "........ ... ...", |s, d| {
        library(s, d, "feed = 1200", "feed = 1100")
    }),
    ("another V tool", "........ ... xxx", |s, _| {
        carve(s, "tool", "\"shop#wide\"")
    }),
    ("the first flat tool", "........ ... xxx", |s, _| {
        flat(s, ["shop#mid", "shop#small"])
    }),
    ("the second flat tool", "........ ... .xx", |s, _| {
        flat(s, ["shop#big", "shop#mid"])
    }),
    (
        "two flat tools change places",
        "........ ... xxx",
        |s, _| flat(s, ["shop#small", "shop#big"]),
    ),
    ("a flat tool less", "........ ... .xx", |s, _| {
        flat(s, ["shop#big"])
    }),
    ("a flat tool more", "........ ... ..x", |s, _| {
        flat(s, ["shop#big", "shop#small", "shop#tiny"])
    }),
    ("no flat tool", "........ ... xxx", |s, _| {
        carve(s, "passes.flat_tools", "[]")
    }),
    (
        "the first flat tool, stepover",
        "........ ... xxx",
        |s, _| flat(s, ["shop#big, stepover = 2.1", "shop#small"]),
    ),
    (
        "the second flat tool, step_down",
        "........ ... .xx",
        |s, _| flat(s, ["shop#big", "shop#small, step_down = 0.7"]),
    ),
    (
        "the flat tools, feed and speed",
        "........ ... ...",
        |s, _| flat(s, ["shop#big, feed = 77", "shop#small, spindle_rpm = 7777"]),
    ),
    ("the border, a distance", "........ ... xxx", |s, _| {
        carve(s, "geometry.border", "{ distance = 6 }")
    }),
    ("the border, another artwork", "........ ... xxx", |s, _| {
        carve(
            s,
            "geometry.border",
            "{ curves = [{ artwork = \"a1\", curve = \"e-g1.1.0\" }] }",
        )
    }),
    ("the shapes", "........ ... xxx", |s, _| {
        carve(s, "geometry.drive_curves", "[{ artwork = \"a3\" }]")
    }),
    ("the start depth", "........ ... xxx", |s, _| {
        carve(s, "heights.top", "{ ref = \"stock_top\", offset = -1 }")
    }),
    ("the largest depth", "........ ... xxx", |s, _| {
        carve(s, "passes.max_depth", "1.4")
    }),
    ("the V tool's step_down", "........ ... xxx", |s, _| {
        carve(s, "passes.step_down", "0.5")
    }),
    ("the V tool's stepover", "........ ... xxx", |s, _| {
        carve(s, "passes.stepover", "0.4")
    }),
    ("corner_sharpening", "........ ... xxx", |s, _| {
        carve(s, "passes.corner_sharpening", "false")
    }),
    ("clear_flat", "........ ... xxx", |s, _| {
        carve(s, "passes.clear_flat", "false")
    }),
    ("lines", "........ ... xxx", |s, _| {
        carve(s, "passes.line_depth", "0.5");
        carve(s, "passes.lines", "\"all\"")
    }),
    ("line_depth", "........ ... xxx", |s, _| {
        carve(s, "passes.line_depth", "0.5")
    }),
    ("line_width", "........ ... xxx", |s, _| {
        carve(s, "passes.line_width", "0.9")
    }),
    ("the tolerance", "........ ... xxx", |s, _| {
        carve(s, "passes.machining_tolerance", "0.02")
    }),
    (
        "the V-carving's name and coolant",
        "........ ... ...",
        |s, _| {
            carve(s, "name", "\"New\"");
            carve(s, "tool_params.coolant", "\"mist\"")
        },
    ),
];

/// What the table says against the graph.
fn compare(name: &str, wrong: impl Fn(char, bool) -> bool) {
    let mut out = String::new();
    for (what, wanted, change) in TABLE {
        let (mut s, d) = project(name);
        let before = hashes(&s);
        change(&mut s, &d);
        let after = hashes(&s);
        for (i, w) in wanted.chars().filter(|c| *c != ' ').enumerate() {
            let changed = before[i] != after[i];
            if wrong(w, changed) {
                let is = if changed { "out of date" } else { "current" };
                writeln!(out, "{what}: {} is {is}", NODES[i]).unwrap();
            }
        }
        s.close();
    }
    assert!(out.is_empty(), "\n{out}");
}

#[test]
fn every_change_makes_the_toolpaths_that_it_touches_out_of_date() {
    compare("touched", |wanted, changed| wanted == 'x' && !changed);
}

#[test]
fn feeds_and_speeds_of_a_list_go_into_the_program_of_their_part() {
    let post = |s: &Session| {
        let g = s.graph();
        ["t9~1", "t9~2", "t9~3"].map(|t| g.hash(&NodeId::Post(t.into())).map(str::to_owned))
    };
    let changes: [(&str, Change); 5] = [
        ("x..", |s, _| {
            list(s, ["shop#big, feed = 77", "shop#flat", "shop#small"])
        }),
        (".x.", |s, _| {
            list(
                s,
                ["shop#big", "shop#flat, spindle_rpm = 7777", "shop#small"],
            )
        }),
        ("..x", |s, d| library(s, d, "feed = 900", "feed = 800")),
        ("..x", |s, d| library(s, d, "number = 3", "number = 9")),
        ("xxx", |s, _| pocket(s, "tool_params.coolant", "\"mist\"")),
    ];
    for (i, (wanted, change)) in changes.into_iter().enumerate() {
        let (mut s, d) = project("post");
        let sim = |s: &Session| {
            let g = s.graph();
            g.hash(&NodeId::Simulation("s9".into())).map(str::to_owned)
        };
        let (before, sim0) = (post(&s), sim(&s));
        assert!(before.iter().all(Option::is_some));
        change(&mut s, &d);
        let after = post(&s);
        let is: String = (0..3)
            .map(|k| if before[k] == after[k] { '.' } else { 'x' })
            .collect();
        assert_eq!(is, wanted, "change {i}");
        assert_ne!(sim(&s), sim0, "change {i}: the simulation");
        s.close();
    }
}

#[test]
fn a_change_leaves_the_other_toolpaths_current() {
    compare("others", |wanted, changed| wanted == '.' && changed);
}

#[test]
fn what_stays_current_is_what_a_new_session_calculates() {
    for (what, _, change) in TABLE {
        let (mut s, d) = project("truth");
        change(&mut s, &d);
        assert_true(&mut s, &d, what);
        s.close();
    }
}

/// The last part also says what no tool of the list reaches. In a pocket with
/// corners and with no wall allowance that is all that changes for a part when
/// it is no longer the last one, or becomes it.
#[test]
fn what_a_list_leaves_is_said_by_the_part_that_is_last_now() {
    let left = |s: &mut Session| -> Vec<String> {
        let all = all_work(s);
        let says = |x: &&(&String, &(_, Vec<Diagnostic>))| {
            let told = &x.1.1;
            told.iter().any(|d| d.code == "cam.pocket_2d.left")
        };
        all.iter()
            .collect::<Vec<_>>()
            .iter()
            .filter(says)
            .map(|x| x.0.clone())
            .collect()
    };
    let changes: [(&str, &str, Change); 3] = [
        ("an entry more", "t9~4", |s, _| {
            list(s, ["shop#big", "shop#flat", "shop#small", "shop#tiny"])
        }),
        ("an entry less", "t9~2", |s, _| {
            list(s, ["shop#big", "shop#flat"])
        }),
        ("a smaller last tool", "t9~3", |s, _| {
            list(s, ["shop#big", "shop#flat", "shop#tiny"])
        }),
    ];
    for (what, last, change) in changes {
        let (mut s, d) = project("last");
        pocket(&mut s, "geometry.drive_curves", "[{ artwork = \"a3\" }]");
        // Not 0: parts that are not the last one do not have the setting.
        let none = Edit::set_toolpath_field("t9", "passes.wall_allowance", None);
        s.apply(none).unwrap();
        assert_eq!(left(&mut s), ["t9~3"]);
        change(&mut s, &d);
        assert_true(&mut s, &d, what);
        assert_eq!(left(&mut s), [last], "{what}");
        s.close();
    }
}

/// Knuth's generator: the same cases on every machine.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = (self.0)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

/// Many changes one after the other, with undo between them.
#[test]
fn random_changes_leave_nothing_current_that_is_not() {
    let mut rng = Rng(29);
    for case in 0..5 {
        let (mut s, d) = project("random");
        let mut done: Vec<&str> = Vec::new();
        for _ in 0..8 {
            // A few at a time, so that some cancel each other out.
            for _ in 0..=rng.below(3) {
                if rng.below(4) == 0 {
                    s.undo();
                    done.push("undo");
                    continue;
                }
                let (what, _, change) = TABLE[rng.below(TABLE.len())];
                // What needs artwork that an earlier change took away.
                let known = |a: &str| {
                    let on = |x: &str| s.project.setup(x).is_some_and(|x| x.placed(a).is_some());
                    s.project.artwork(a).is_some() && sheets(&s).iter().all(|x| on(x))
                };
                let need: Vec<&str> = match what {
                    "drawing order" => vec!["a1", "a2", "a3", "a4", "a5"],
                    "more artwork" if s.project.artwork("a6").is_some() => continue,
                    w if w.starts_with('a') && w.as_bytes()[1].is_ascii_digit() => vec![&w[..2]],
                    _ => Vec::new(),
                };
                if need.iter().all(|a| known(a)) {
                    change(&mut s, &d);
                    done.push(what);
                }
            }
            assert_true(&mut s, &d, &format!("case {case}: {done:?}"));
        }
        s.close();
    }
}

/// On one Sheet a toolpath also depends on what those before it left.
#[test]
fn a_change_goes_on_to_the_later_toolpaths_of_the_sheet() {
    let (mut s, d) = project("later");
    for (id, a) in [("n1", "a2"), ("n2", "a3")] {
        let t = format!(
            "[[setup.toolpath]]\nid = \"{id}\"\nname = \"{id}\"\ntype = \"trace\"\n\
             tool = \"shop#flat\"\n[setup.toolpath.geometry]\ndrive_curves = [{{ artwork = \"{a}\" }}]\n\
             [setup.toolpath.heights]\nbottom = {{ ref = \"stock_top\", offset = -1 }}\n"
        );
        s.apply(Edit::AddToolpath {
            setup: "s1".into(),
            at: None,
            text: t,
        })
        .unwrap();
    }
    s.calculate(&Targets::All);
    let stale = |s: &Session| ["t1", "n1", "n2"].map(|t| s.is_stale(t));
    assert_eq!(stale(&s), [false; 3]);
    place(&mut s, "a2", "at", "[1, 0]");
    assert_eq!(stale(&s), [false, true, true]);
    assert_true(&mut s, &d, "later");
}

/// One file read with another unit is another drawing.
#[test]
fn another_unit_is_another_drawing() {
    let (mut s, d) = project("unit");
    // Only this source, so that nothing but the unit is another.
    s.apply(Edit::RemoveGeometry("g2".into())).unwrap();
    s.calculate(&Targets::All);
    let cut = ["t1", "t2", "t3", "t8"];
    assert!(cut.iter().all(|t| !s.is_stale(t)));
    s.apply(Edit::RemoveGeometry("g1".into())).unwrap();
    s.import_model_unit(&d.join("one.dxf"), Some("in")).unwrap();
    assert_eq!(s.project.geometry[0].id, "g1");
    let current: Vec<&str> = cut.into_iter().filter(|t| !s.is_stale(t)).collect();
    assert_eq!(current, Vec::<&str>::new(), "still those in mm");
}

// Shapes (#139): the settings of a shape are inputs like the place.

/// The settings of the shapes, in a project that has no drawing.
const SHAPES: &str = r#"
[[artwork]]
id     = "a1"
name   = "Plate"
kind   = "rectangle"
size   = [60, 40]
corner = { style = "round", radius = 5 }

[[artwork]]
id       = "a2"
kind     = "circle"
diameter = 20

[[artwork]]
id       = "a3"
kind     = "polygon"
sides    = 6
diameter = 30

[[artwork]]
id   = "a4"
kind = "curves"

  [[artwork.curve]]
  id   = "c1"
  path = "M 0 0 L 40 0 L 40 30"

  [[artwork.curve]]
  id   = "c2"
  path = "M 10 10 L 20 10 A 30 20 90"

[[artwork]]
id     = "a5"
kind   = "slot"
length = 30
width  = 8
"#;

/// Each alone on a Sheet of its own.
const SHAPE_PATHS: [(&str, &str); 7] = [
    ("t1", "{ artwork = \"a1\" }"),
    ("t2", "{ artwork = \"a1\", curve = \"e-outline.0\" }"),
    ("t3", "{ artwork = \"a2\" }"),
    ("t4", "{ artwork = \"a3\", curve = \"e-outline.0\" }"),
    ("t5", "{ artwork = \"a4\", curve = \"e-c1.0\" }"),
    ("t6", "{ artwork = \"a1\", curve = \"e-outline.1\" }"),
    ("t7", "{ artwork = \"a5\" }"),
];

fn shape_project(name: &str) -> (Session, PathBuf) {
    let d = folder(name);
    std::fs::write(d.join("tools/shop.toml"), TOOLS).unwrap();
    let mut t = String::from(
        "format = \"fluut.project/1.5\"\nname = \"P\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-3axis-router@1\"\n",
    );
    t.push_str(SHAPES);
    for (i, (id, pick)) in SHAPE_PATHS.iter().enumerate() {
        let n = i + 1;
        write!(
            t,
            "\n[[setup]]\nid = \"s{n}\"\nname = \"{n}\"\nmaterial = \"MDF\"\n\
             kind = \"sheet\"\nsheet = {{ width = 100, length = 80, thickness = 6 }}\n\
             zero = {{ method = \"sheet\", at = \"centre\", z = \"top\" }}\n"
        )
        .unwrap();
        for a in ["a1", "a2", "a3", "a4", "a5"] {
            write!(
                t,
                "\n  [[setup.artwork]]\n  artwork = \"{a}\"\n  anchor = \"centre\"\n  at = [0, 0]\n"
            )
            .unwrap();
        }
        // Each Sheet is its own piece of material: the program stops for it.
        write!(
            t,
            "\n  [[setup.toolpath]]\n  id = \"m{n}\"\n  name = \"Change\"\n  \
             type = \"manual_nc\"\n    [setup.toolpath.passes]\n    kind = \"stop\"\n"
        )
        .unwrap();
        write!(
            t,
            "\n  [[setup.toolpath]]\n  id = \"{id}\"\n  name = \"{id}\"\n  type = \"trace\"\n  \
             tool = \"shop#flat\"\n    [setup.toolpath.geometry]\n    drive_curves = [{pick}]\n    \
             [setup.toolpath.heights]\n    bottom = {{ ref = \"stock_top\", offset = -1 }}\n"
        )
        .unwrap();
    }
    let f = d.join("p.fluut");
    std::fs::write(&f, t).unwrap();
    let mut s = Session::open(&f, &[]).unwrap();
    for r in s.calculate(&Targets::All) {
        assert!(matches!(r.state, JobState::Done { .. }), "{r:#?}");
    }
    (s, d)
}

fn result_hashes(s: &Session) -> Vec<String> {
    let g = s.graph();
    let hash = |(t, _): &(&str, &str)| {
        let h = g.hash(&NodeId::Result((*t).into()));
        h.unwrap_or("none").to_owned()
    };
    SHAPE_PATHS.iter().map(hash).collect()
}

const SHAPE_TABLE: &[(&str, &str, Change)] = &[
    ("rectangle size", "xx...x.", |s, _| {
        set(s, "a1", "size", "[60.5, 40]")
    }),
    ("rectangle height only", "xx...x.", |s, _| {
        set(s, "a1", "size", "[60, 41]")
    }),
    ("corner radius", "xx...x.", |s, _| {
        set(s, "a1", "corner", "{ style = \"round\", radius = 6 }")
    }),
    // The sides stay as they are.
    ("corner chamfer", "x....x.", |s, _| {
        set(s, "a1", "corner", "{ style = \"chamfer\", radius = 5 }")
    }),
    ("corner cut in", "x....x.", |s, _| {
        set(s, "a1", "corner", "{ style = \"cut_in\", radius = 5 }")
    }),
    ("corner square", "xx...x.", |s, _| {
        set(s, "a1", "corner", "{ style = \"square\", radius = 5 }")
    }),
    ("circle diameter", "..x....", |s, _| {
        set(s, "a2", "diameter", "21")
    }),
    ("polygon diameter", "...x...", |s, _| {
        set(s, "a3", "diameter", "31")
    }),
    ("polygon sides", "...x...", |s, _| {
        set(s, "a3", "sides", "8")
    }),
    ("the picked curve", "....x..", |s, _| {
        set(
            s,
            "a4",
            "curve",
            "[{ id = \"c1\", path = \"M 0 0 L 40 1 L 40 30\" }, \
              { id = \"c2\", path = \"M 10 10 L 20 10 A 30 20 90\" }]",
        )
    }),
    ("another curve, in the box", ".......", |s, _| {
        set(
            s,
            "a4",
            "curve",
            "[{ id = \"c1\", path = \"M 0 0 L 40 0 L 40 30\" }, \
              { id = \"c2\", path = \"M 10 11 L 20 10 A 30 20 90\" }]",
        )
    }),
    ("slot length", "......x", |s, _| {
        set(s, "a5", "length", "31")
    }),
    ("slot width", "......x", |s, _| set(s, "a5", "width", "9")),
    ("the name of a shape", ".......", |s, _| {
        set(s, "a1", "name", "\"New\"")
    }),
    ("shape at", "xx...x.", |s, _| place(s, "a1", "at", "[1, 0]")),
    ("shape removed", "xx...x.", |s, _| {
        s.apply(Edit::Artwork(ArtworkEdit::Remove("a1".into())))
            .unwrap();
    }),
];

#[test]
fn a_setting_of_a_shape_makes_the_toolpaths_that_cut_it_out_of_date() {
    for (what, wanted, change) in SHAPE_TABLE {
        let (mut s, d) = shape_project("shapes");
        let before = result_hashes(&s);
        change(&mut s, &d);
        let after = result_hashes(&s);
        let is: String = (0..SHAPE_PATHS.len())
            .map(|i| if before[i] == after[i] { '.' } else { 'x' })
            .collect();
        assert_eq!(is, *wanted, "{what}");
        assert_true(&mut s, &d, what);
        s.close();
    }
}

/// The toolpaths that are not done, with the codes of what they say.
fn failed(s: &mut Session) -> Vec<(String, String)> {
    let all = s.calculate(&Targets::All);
    let mut out: Vec<(String, String)> = (all.into_iter())
        .filter(|r| !matches!(r.state, JobState::Done { .. }))
        .map(|r| {
            let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code.as_str()).collect();
            (r.toolpath, codes.join(" "))
        })
        .collect();
    out.sort();
    out
}

/// A pick is the same side, or there is an error: never another curve.
#[test]
fn a_pick_of_a_side_is_that_side_or_an_error() {
    let unproven = |t: &str| (t.to_owned(), "model.pick.unproven".to_owned());
    // Sizes: the sides are the same ones.
    for (what, _, change) in &SHAPE_TABLE[..3] {
        let (mut s, d) = shape_project("sides");
        change(&mut s, &d);
        assert_eq!(failed(&mut s), [], "{what}");
        s.close();
    }
    let (mut s, _) = shape_project("sides");
    set(&mut s, "a3", "sides", "8");
    assert_eq!(failed(&mut s), [unproven("t4")]);
    s.undo();
    assert_eq!(failed(&mut s), []);
    // A round corner is not a chamfered one.
    set(
        &mut s,
        "a1",
        "corner",
        "{ style = \"chamfer\", radius = 5 }",
    );
    assert_eq!(failed(&mut s), [unproven("t6")]);
    s.undo();
    // With this radius the short sides of the slot are all there is.
    set(&mut s, "a1", "corner", "{ style = \"round\", radius = 20 }");
    set(&mut s, "a1", "size", "[40, 40]");
    assert_eq!(failed(&mut s), [unproven("t2")]);
    s.close();
}

/// What is saved and opened again says the same: the sides are held by their
/// names, not by their places in a list.
#[test]
fn a_pick_of_a_side_holds_after_the_project_is_opened_again() {
    let (mut s, d) = shape_project("again");
    set(&mut s, "a3", "sides", "8");
    s.save().unwrap();
    s.close();
    let mut s = Session::open(&d.join("p.fluut"), &[]).unwrap();
    assert_eq!(
        failed(&mut s),
        [("t4".to_owned(), "model.pick.unproven".to_owned())]
    );
    s.close();
}
