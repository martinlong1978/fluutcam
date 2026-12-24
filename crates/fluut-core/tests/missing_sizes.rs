// SPDX-License-Identifier: MIT OR Apache-2.0

//! A tool that lacks a size which a check needs is named, once, where the
//! check could have found something (#179).

use fluut_core::{PostOptions, Session, SimSettings, Targets};
use fluut_model::{Diagnostic, Severity};
use std::path::Path;

const HOLDER: &str = "cam.tool.holder_missing";
const FLUTES: &str = "cam.tool.flute_length_missing";
const SHANK: &str = "cam.tool.shank_diameter_missing";
const COMPLETE: &str = "flute_length = 25\noverall_length = 60\nshank_diameter = 6\n\
                        holder = { diameter = 20, length = 40 }";

/// The sample `block`, 20 mm high and cut through by its last toolpath, for
/// the test `test`: the tool with the sizes `sizes` and the project file
/// changed by `edit`.
fn block(test: &str, sizes: &str, edit: impl Fn(String) -> String) -> Session {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sizes-{test}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("tools")).unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/block");
    std::fs::copy(from.join("block.step"), d.join("block.step")).unwrap();
    let read = |f: &str| std::fs::read_to_string(from.join(f)).unwrap();
    let tools: String = read("tools/shop.toml")
        .lines()
        .filter(|l| {
            !["overall_length", "holder"]
                .iter()
                .any(|k| l.starts_with(k))
        })
        .map(|l| match l.starts_with("flute_length") {
            true => format!("{sizes}\n"),
            false => format!("{l}\n"),
        })
        .collect();
    std::fs::write(d.join("tools/shop.toml"), tools).unwrap();
    std::fs::write(d.join("block.fluut"), edit(read("block.fluut"))).unwrap();
    let s = Session::open(&d.join("block.fluut"), &[]).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    s
}

fn as_it_is(t: String) -> String {
    t
}

/// The findings about missing sizes, as (toolpath, code).
fn sizes<'a>(d: impl IntoIterator<Item = &'a Diagnostic>) -> Vec<(String, String)> {
    d.into_iter()
        .filter(|d| d.code.starts_with("cam.tool."))
        .map(|d| {
            assert_eq!(d.severity, Severity::Warning);
            (d.toolpath.clone().unwrap_or_default(), d.code.clone())
        })
        .collect()
}

fn calculated(s: &mut Session) -> Vec<(String, String)> {
    let reports = s.calculate(&Targets::All);
    let all: Vec<_> = reports.iter().flat_map(|r| &r.diagnostics).collect();
    assert!(all.iter().all(|d| !d.is_error()), "{all:#?}");
    sizes(all)
}

fn simulated(s: &mut Session) -> Vec<(String, String)> {
    let settings = SimSettings {
        error: 0.5,
        ..SimSettings::default()
    };
    let quiet = fluut_core::fluut_sim::Quiet;
    sizes(&s.simulate("s1", &settings, &quiet).unwrap().diagnostics)
}

fn posted(s: &mut Session) -> Vec<(String, String)> {
    let store = s.library.mem_store(fluut_model::library::DefKind::Post);
    let opts = PostOptions {
        date: "2026-12-24".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let (_, reports) = s.post("fluut/gcode", &store, &opts).unwrap();
    sizes(reports.iter().flat_map(|r| &r.diagnostics))
}

fn on(toolpath: &str, codes: &[&str]) -> Vec<(String, String)> {
    let one = |c: &&str| (toolpath.to_owned(), (*c).to_owned());
    codes.iter().map(one).collect()
}

/// Three toolpaths use the tool: it is named once for each size, by the
/// calculation, the post, the simulation and the window.
#[test]
fn a_tool_without_a_holder_and_a_flute_length_is_named_once() {
    let mut s = block("none", "", as_it_is);
    let want = on("t1", &[HOLDER, FLUTES]);
    let reports = s.calculate(&Targets::All);
    let all: Vec<_> = reports.iter().flat_map(|r| &r.diagnostics).collect();
    let text = |code: &str| {
        let d = all.iter().find(|d| d.code == code);
        d.unwrap_or_else(|| panic!("no {code} in {all:#?}"))
            .message
            .clone()
    };
    let holder = text(HOLDER);
    for part in ["`flat-6` has no holder", "overall length", "nut"] {
        assert!(holder.contains(part), "{holder}");
    }
    let flutes = text(FLUTES);
    for part in ["`flat-6` has no flute length", "shank"] {
        assert!(flutes.contains(part), "{flutes}");
    }
    assert_eq!(sizes(all.iter().copied()), want);
    assert_eq!(sizes(&s.whole_program_warnings()), want);
    assert!(Session::is_whole_program_code(HOLDER));
    assert!(Session::is_whole_program_code(FLUTES));
    assert_eq!(posted(&mut s), want);
    assert_eq!(simulated(&mut s), want);
}

#[test]
fn a_complete_tool_has_no_message() {
    let mut s = block("complete", COMPLETE, as_it_is);
    assert_eq!(calculated(&mut s), []);
    assert_eq!(s.whole_program_warnings(), []);
    assert_eq!(posted(&mut s), []);
    assert_eq!(simulated(&mut s), []);
}

/// A holder or a length of 0 is no holder and no length.
#[test]
fn a_size_of_zero_is_a_missing_size() {
    let zero = "flute_length = 0\noverall_length = 5\nholder = { diameter = 0, length = 40 }";
    let mut s = block("zero", zero, as_it_is);
    assert_eq!(calculated(&mut s), on("t1", &[HOLDER, FLUTES]));
}

/// The deepest cut is 20.2 mm below the top of the stock, and nothing is
/// higher than that. A holder that starts higher than 20.2 mm above the tip
/// meets nothing, however wide it is.
#[test]
fn a_missing_holder_that_could_reach_nothing_has_no_message() {
    for (name, sizes, want) in [
        (
            "long",
            "flute_length = 10\noverall_length = 20.3\nshank_diameter = 6",
            &[][..],
        ),
        (
            "short",
            "flute_length = 10\noverall_length = 20.1\nshank_diameter = 6",
            &["t3"],
        ),
        // With no overall length the flutes are what surely sticks out.
        (
            "flutes-long",
            "flute_length = 20.3\nshank_diameter = 6",
            &[],
        ),
        (
            "flutes-short",
            "flute_length = 20.1\nshank_diameter = 6",
            &["t3"],
        ),
    ] {
        let mut s = block(&format!("reach-{name}"), sizes, as_it_is);
        let want: Vec<_> = want.iter().flat_map(|t| on(t, &[HOLDER])).collect();
        assert_eq!(calculated(&mut s), want, "{name}");
        assert_eq!(simulated(&mut s), want, "{name}");
    }
}

/// The rest of a tool with a flute length and no shank diameter: above the
/// flutes the shank may be wider than the cutter (#199).
#[test]
fn a_missing_shank_diameter_is_named_where_the_shank_goes_below_the_top() {
    let rest = "overall_length = 60\nholder = { diameter = 20, length = 40 }";
    for (name, flutes, want) in [
        // The deepest cut is 20.2 mm: the first is no deeper than the flutes.
        ("long", "flute_length = 20.3", &[][..]),
        ("short", "flute_length = 20.1", &["t3"]),
        ("shorter", "flute_length = 2", &["t1"]),
        ("zero", "flute_length = 2\nshank_diameter = 0", &["t1"]),
        ("known", "flute_length = 2\nshank_diameter = 6", &[]),
    ] {
        let mut s = block(
            &format!("shank-{name}"),
            &format!("{flutes}\n{rest}"),
            as_it_is,
        );
        let want: Vec<_> = want.iter().flat_map(|t| on(t, &[SHANK])).collect();
        assert_eq!(calculated(&mut s), want, "{name}");
        assert_eq!(simulated(&mut s), want, "{name}");
        assert_eq!(sizes(&s.whole_program_warnings()), want, "{name}");
    }
    assert!(Session::is_whole_program_code(SHANK));
}

/// A cutter as thick as the thickest common shank has no wider one.
#[test]
fn the_shank_of_a_thick_cutter_is_not_asked_for() {
    let rest = "flute_length = 2\noverall_length = 60\nholder = { diameter = 20, length = 40 }";
    for (d, want) in [(12.0, true), (12.7, false)] {
        let mut s = block(&format!("shank-of-{d}"), rest, |t| {
            // The cut-out alone, which any tool fits.
            let at = t.find("  [[setup.toolpath]]").unwrap();
            let last = t.rfind("  [[setup.toolpath]]").unwrap();
            format!("{}{}", &t[..at], &t[last..])
        });
        let lib = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("sizes-shank-of-{d}/tools/shop.toml"));
        let text = std::fs::read_to_string(&lib).unwrap();
        let text = text.replace("diameter      = 6.0", &format!("diameter = {d:?}"));
        std::fs::write(&lib, text).unwrap();
        drop(s);
        s = Session::open(&lib.with_file_name("../block.fluut"), &[]).unwrap();
        let want = if want { on("t3", &[SHANK]) } else { Vec::new() };
        assert_eq!(calculated(&mut s), want, "{d}");
    }
}

/// A clamp higher than the stock counts for the shank too, near the tool.
#[test]
fn a_clamp_that_a_wide_shank_could_reach_counts() {
    let clamp = |x: f64| {
        move |t: String| {
            let f = format!(
                "material = \"MDF\"\nfixtures = [{{ kind = \"clamp\", min = [{x}, 0, -20], \
                 max = [{}, 20, 30] }}]\n",
                x + 5.0
            );
            t.replacen("material = \"MDF\"\n", &f, 1)
        }
    };
    let tool = "flute_length = 25\noverall_length = 200";
    let shank = |mut s: Session| {
        let all = calculated(&mut s);
        all.into_iter().any(|(_, code)| code == SHANK)
    };
    assert!(shank(block("shank-near", tool, clamp(-10.0))));
    assert!(!shank(block("shank-far", tool, clamp(-60.0))));
}

/// A clamp higher than the stock counts where a wide holder could get to it.
#[test]
fn a_fixture_in_reach_of_a_wide_holder_counts() {
    let clamp = |x: f64| {
        move |t: String| {
            t.replacen(
                "material = \"MDF\"\n",
                &format!(
                    "material = \"MDF\"\nfixtures = [{{ kind = \"clamp\", min = [{x}, 0, -20], \
                     max = [{}, 20, 60] }}]\n",
                    x + 10.0
                ),
                1,
            )
        }
    };
    let long = "flute_length = 25\noverall_length = 60\nshank_diameter = 6";
    let mut near = block("clamp-near", long, clamp(-30.0));
    assert_eq!(calculated(&mut near), on("t1", &[HOLDER]));
    let mut far = block("clamp-far", long, clamp(-100.0));
    assert_eq!(calculated(&mut far), []);
}

/// A toolpath that cuts nothing below the top of the stock needs no flutes.
#[test]
fn flutes_do_not_matter_above_the_stock() {
    let face = |bottom: &'static str| {
        move |t: String| {
            let head = t.split("  [[setup.toolpath]]").next().unwrap().to_owned();
            head + "  [[setup.toolpath]]\n  id = \"t1\"\n  name = \"Face\"\n  type = \"face\"\n  \
                    tool = \"shop#flat-6\"\n\n    [setup.toolpath.heights]\n    top = { ref = \
                    \"stock_top\", offset = 1 }\n    bottom = { ref = \"stock_top\", offset = "
                + bottom
                + " }\n"
        }
    };
    let mut s = block("face-at", "overall_length = 60", face("0"));
    assert_eq!(calculated(&mut s), []);
    let mut s = block("face-below", "overall_length = 60", face("-0.5"));
    assert_eq!(calculated(&mut s), on("t1", &[FLUTES]));
}

/// The two tools of the starter library that most projects begin with name
/// what to enter, and lack no length.
#[test]
fn the_starter_tools_lack_only_a_holder() {
    let lib = fluut_model::tools::ToolLibrary::parse(fluut_model::tools::BUILTIN_TOOLS[0].1);
    for t in lib.unwrap().0.tools {
        assert!(t.parts().flute_length.is_some(), "{}", t.id);
        assert!(t.gauge_length().is_some(), "{}", t.id);
        assert!(t.shank_diameter.is_some(), "{}", t.id);
        assert!(t.holder.is_none(), "{}", t.id);
    }
}
