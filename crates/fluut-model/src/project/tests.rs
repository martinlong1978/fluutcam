// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::params::{Num, PValue};
use std::sync::Arc;

const HEADER: &str = "format  = \"fluut.project/1\"
name    = \"D15 examples\"
units   = \"mm\"
machine = \"fluut/generic-3axis-router@1\"

[[setup]]
id   = \"s1\"
name = \"Top\"
kind = \"three_axis\"
";

/// The ```toml blocks of D15, by the heading they follow.
fn d15_examples() -> Vec<(String, String)> {
    doc_examples("D15-toolpath-parameters.md")
}

/// The ```toml blocks of a design document, by the heading they follow.
fn doc_examples(file: &str) -> Vec<(String, String)> {
    let path = format!("{}/../../docs/design/{file}", env!("CARGO_MANIFEST_DIR"));
    let doc = std::fs::read_to_string(path).unwrap();
    let mut out = Vec::new();
    let mut heading = String::new();
    let mut block: Option<String> = None;
    for line in doc.lines() {
        if let Some(b) = &mut block {
            if line == "```" {
                out.push((heading.clone(), block.take().unwrap()));
            } else {
                b.push_str(line);
                b.push('\n');
            }
        } else if line.starts_with('#') {
            heading = line.to_owned();
        } else if line == "```toml" {
            block = Some(String::new());
        }
    }
    out
}

/// Removes `# …` comments outside strings and trailing spaces.
fn strip_comments(s: &str) -> String {
    let mut out = String::new();
    for line in s.lines() {
        let mut in_str = false;
        let mut end = line.len();
        for (i, c) in line.char_indices() {
            match c {
                '"' => in_str = !in_str,
                '#' if !in_str => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        out.push_str(line[..end].trim_end());
        out.push('\n');
    }
    out
}

#[test]
fn every_d15_example_round_trips() {
    let examples: Vec<_> = d15_examples()
        .into_iter()
        .filter(|(_, b)| b.contains("[[setup.toolpath]]"))
        .collect();
    let headings: Vec<&str> = examples.iter().map(|(h, _)| h.as_str()).collect();
    assert_eq!(
        headings,
        ["### 3.4 Example", "### 4.3 Example", "### 5.3 Example"]
    );
    for (h, block) in examples {
        let src = format!("{HEADER}\n{}", strip_comments(&block));
        let loaded = read(&src).unwrap_or_else(|e| panic!("{h}: {e}"));
        assert!(loaded.warnings.is_empty(), "{h}: {:?}", loaded.warnings);
        assert_eq!(write(&loaded.project), src, "{h}");
    }
}

/// The type of an example toolpath, if this build has it.
fn example_type(block: &str) -> Option<ToolpathTypeId> {
    let line = block.lines().find(|l| l.trim_start().starts_with("type"))?;
    let v = line.split('"').nth(1)?;
    ToolpathTypeId::parse(v)
}

#[test]
fn every_d15b_example_round_trips() {
    // D15b examples of the types this build has (D15 §6 test).
    let mut seen = Vec::new();
    for (h, block) in doc_examples("D15b-toolpath-parameters-2.md") {
        let Some(kind) = example_type(&block) else {
            continue;
        };
        seen.push(kind.as_str());
        let src = format!("{HEADER}\n{}", strip_comments(&block));
        let loaded = read(&src).unwrap_or_else(|e| panic!("{h}: {e}"));
        assert!(loaded.warnings.is_empty(), "{h}: {:?}", loaded.warnings);
        assert_eq!(write(&loaded.project), src, "{h}");
    }
    assert_eq!(
        seen,
        [
            "face",
            "optimised_load_2d",
            "trace",
            "engrave",
            "chamfer_2d",
            "bore",
            "drill",
            "optimised_load_3d",
            "pocket_3d",
            "contour",
            "horizontal",
            "spiral",
            "scallop",
            "steep_and_shallow",
            "rotary_rough",
            "rotary_along_x",
            "rotary_around_a",
            "rotary_spiral",
            "manual_nc"
        ]
    );
}

const FULL: &str = r#"format  = "fluut.project/1"
name    = "Bracket"
units   = "inch"
machine = "fluut/generic-3axis-router@1"

[[geometry]]
id   = "g1"
path = "parts/bracket.step"
kind = "step"
hash = "sha256:00ff"

  [[geometry.body]]
  id   = "b-17"
  name = "Bracket"

  [[geometry.body]]
  id = "b-90"

[[setup]]
id          = "s1"
name        = "Top"
kind        = "three_axis"
material    = "MDF"
work_offset = "G55"
geometry    = { bodies = ["b-17"] }
orientation = { tool_axis = "-Y", x_axis = "+X" }
stock       = { kind = "block", margin = [2, 2, 1.5] }
zero        = { method = "stock_top_corner", corner = "back_right" }
clearance   = { kind = "plane", offset = 15 }

  [[setup.toolpath]]
  id       = "t1"
  name     = "Pocket"
  type     = "pocket_2d"
  tool     = "user/router-bits#flat-6"
  enabled  = false
  template = "user/mdf-pocket@1"

    [setup.toolpath.passes]
    pattern = "raster"

[[setup]]
id   = "s2"
name = "Bottom"
kind = "three_axis"
zero = { method = "point", at = [0, 0.5, -12.25] }
"#;

#[test]
fn full_project_round_trips() {
    let l = read(FULL).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let p = &l.project;
    assert_eq!(p.units, DisplayUnit::Inch);
    assert_eq!(p.geometry[0].bodies.len(), 2);
    let s = &p.setups[0];
    assert_eq!(s.work_offset.as_deref(), Some("G55"));
    assert_eq!(
        s.orientation,
        Some(Orientation::ThreeAxis {
            tool_axis: AxisDir::NegY.into(),
            x_axis: AxisDir::PosX.into()
        })
    );
    assert_eq!(p.setups[1].work_offset, None);
    let (_, t) = p.toolpath("t1").unwrap();
    assert!(!t.is_enabled());
    assert_eq!(write(p), FULL);
}

#[test]
fn edits_write_canonically() {
    let mut p = Project::new("New", "fluut/generic-3axis-router@1");
    let mut s = Setup::new("s1", "Top");
    let mut t = Toolpath::new("t1", "Profile", ToolpathTypeId::Contour2d, "lib#flat-6");
    t.params
        .set("passes.step_down", Some(PValue::Num(Num::float(3.0))))
        .unwrap();
    t.params
        .set(
            "tool_params.feed.cut",
            Some(PValue::Num(Num::float(1500.0))),
        )
        .unwrap();
    s.toolpaths.push(t);
    p.setups.push(Arc::new(s));
    let text = write(&p);
    assert!(text.ends_with(
        "    [setup.toolpath.tool_params]\n    feed = { cut = 1500.0 }\n\n    [setup.toolpath.passes]\n    step_down = 3.0\n"
    ), "{text}");
    assert_eq!(read(&text).unwrap().project, p);
}

#[test]
fn format_versions() {
    let body = "name = \"x\"\n";
    assert!(
        read(&format!(
            "format = \"fluut.project/1\"\nmachine = \"fluut/generic-3axis-router@1\"\n{body}"
        ))
        .unwrap()
        .warnings
        .is_empty()
    );
    let l = read(&format!(
        "format = \"fluut.project/1.0\"\nmachine = \"fluut/generic-3axis-router@1\"\n{body}"
    ))
    .unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    // The writer writes the current format, whatever was read.
    assert!(write(&l.project).starts_with("format  = \"fluut.project/1\"\n"));
    let l = read(&format!(
        "format = \"fluut.project/1.5\"\nmachine = \"fluut/generic-3axis-router@1\"\n{body}"
    ))
    .unwrap();
    assert!(l.warnings[0].contains("newer"), "{:?}", l.warnings);
    assert!(
        l.warnings[0].contains("will not be saved"),
        "{:?}",
        l.warnings
    );
    assert!(read(&format!("format = \"fluut.project/1.x\"\n{body}")).is_err());
    let e = read(&format!("format = \"fluut.project/2\"\n{body}")).unwrap_err();
    assert!(e.0.contains("not supported"), "{e}");
    assert!(read(&format!("format = \"fluut.post/1\"\n{body}")).is_err());
    assert!(read(body).is_err());
}

#[test]
fn load_errors_and_warnings() {
    let base = "format = \"fluut.project/1\"\nmachine = \"fluut/generic-3axis-router@1\"\n";
    for (src, want) in [
        (
            "[[setup]]\nid = \"s\"\nkind = \"five_axis\"",
            "is not one of",
        ),
        (
            "[[setup]]\nid = \"s\"\nstock = { kind = \"cylinder\" }",
            "`setup[0].stock.radius` is missing",
        ),
        (
            "[[setup]]\nid = \"s\"\nstock = { kind = \"slab\" }",
            "is not one of block, cylinder, body, from_previous",
        ),
        (
            "[[setup]]\nid = \"s\"\nstock = { kind = \"block\", margin = [1, 1, 1], size = [9, 9, 9] }",
            "not both",
        ),
        (
            "[[setup]]\nid = \"s\"\norientation = { tool_axis = \"+Z\" }",
            "`setup[0].orientation.x_axis` is missing",
        ),
        (
            "[[setup]]\nid = \"s\"\norientation = { tool_axis = { body = \"b\" }, x_axis = \"+X\" }",
            "expected an axis",
        ),
        (
            "[[setup]]\nid = \"s\"\nindex_angle = { mode = \"sideways\", value = 1 }",
            "is not one of absolute, relative",
        ),
        (
            "[[setup]]\nid = \"s\"\nzero = { x = \"middle\" }",
            "is not stock_left, stock_right or a number",
        ),
        (
            "[[setup]]\nid = \"s\"\ngeometry = { mirror = [true, false] }",
            "expected [x, y, z] of true or false",
        ),
        (
            "[[setup]]\nid = \"s\"\nregion = { floor_z = \"low\" }",
            "`setup[0].region.floor_z`: expected a number",
        ),
        (
            "[[setup]]\nid = \"s\"\nclearance = { kind = \"cylinder\" }",
            "`setup[0].clearance.radius` is missing",
        ),
        (
            "[[setup]]\nid = \"s\"\n[[setup.toolpath]]\nid = \"t\"\ntype = \"lathe_turn\"\ntool = \"a#b\"",
            "not supported by this build",
        ),
        ("[[setup]]\nid = \"s\"\n[[setup]]\nid = \"s\"", "used twice"),
        (
            "[[setup]]\nid = \"s\"\nzero = { method = \"point\" }",
            "expected [x, y, z]",
        ),
    ] {
        let e = read(&format!("{base}{src}")).unwrap_err();
        assert!(e.0.contains(want), "{src}: {e}");
    }
    let l = read(&format!(
        "{base}colour = 1\n[[setup]]\nid = \"s\"\nspeed = 2\nstock = {{ kind = \"block\", fill = 1 }}\n"
    ))
    .unwrap();
    assert_eq!(
        l.warnings,
        [
            "unknown key `colour` ignored",
            "unknown key `setup[0].speed` ignored",
            "unknown key `setup[0].stock.fill` ignored"
        ]
    );
    // Ignored keys are not written back (D06 §7.2).
    let text = write(&l.project);
    for k in ["colour", "speed", "fill"] {
        assert!(!text.contains(k), "{text}");
    }
    assert!(read(&text).unwrap().warnings.is_empty());
}

#[test]
fn a_project_without_a_machine_is_not_read() {
    // #95: no compatibility path; the message says what to add.
    let e = read("format = \"fluut.project/1\"\nname = \"x\"\nunits = \"mm\"\n").unwrap_err();
    assert!(e.0.starts_with("the project has no machine"), "{e}");
    assert!(
        e.0.contains("`machine = \"fluut/generic-3axis-router@1\"` after `units`"),
        "{e}"
    );
    let e = read("format = \"fluut.project/1\"\nmachine = \" \"\n").unwrap_err();
    assert!(e.0.starts_with("`machine` is empty"), "{e}");
    // A Setup has no machine of its own (#95): the key is unknown.
    let l = read(
        "format = \"fluut.project/1\"\nmachine = \"m@1\"\n[[setup]]\nid = \"s\"\nmachine = \"x@1\"\n",
    )
    .unwrap();
    assert_eq!(l.warnings, ["unknown key `setup[0].machine` ignored"]);
    let e = read("format = \"fluut.project/1\"\nmachine = 3\n").unwrap_err();
    assert!(e.0.contains("`machine`"), "{e}");
}

#[test]
fn the_project_machine_is_written_after_the_unit() {
    let p = Project::new("P", "shop/router@2");
    assert_eq!(
        write(&p),
        "format  = \"fluut.project/1\"\nname    = \"P\"\nunits   = \"mm\"\nmachine = \"shop/router@2\"\n"
    );
    assert_eq!(read(&write(&p)).unwrap().project, p);
    // An edit changes it, but never to nothing.
    let (q, changed) =
        crate::edit::apply(&p, &crate::edit::Edit::SetMachine("user/mill@1".into())).unwrap();
    assert_eq!(q.machine, "user/mill@1");
    assert!(changed.contains("project"));
    for bad in ["", "  ", "not a ref@"] {
        assert!(
            crate::edit::apply(&p, &crate::edit::Edit::SetMachine(bad.into())).is_err(),
            "{bad:?}"
        );
    }
}

/// The post chosen for the project's programs (#69): written only when one
/// is chosen, and dropped with the machine it was chosen on.
#[test]
fn the_chosen_post_belongs_to_the_machine() {
    use crate::edit::{Edit, apply};
    let p = Project::new("P", "shop/router@2");
    assert_eq!(p.post, None);
    assert!(!write(&p).contains("post"));
    let (q, changed) = apply(&p, &Edit::SetPost(Some("fluut/grbl@1".into()))).unwrap();
    assert!(changed.contains("project"));
    assert_eq!(
        write(&q),
        "format  = \"fluut.project/1.3\"\nname    = \"P\"\nunits   = \"mm\"\n\
         machine = \"shop/router@2\"\npost    = \"fluut/grbl@1\"\n"
    );
    let back = read(&write(&q)).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(back.project, q);
    // The same machine again keeps it; another machine brings its own post.
    let (same, _) = apply(&q, &Edit::SetMachine("shop/router@2".into())).unwrap();
    assert_eq!(same.post.as_deref(), Some("fluut/grbl@1"));
    let (other, _) = apply(&q, &Edit::SetMachine("shop/mill@1".into())).unwrap();
    assert_eq!(other.post, None);
    // Back to the machine's.
    assert_eq!(apply(&q, &Edit::SetPost(None)).unwrap().0, p);
    for bad in ["", " ", "not a ref@"] {
        assert!(
            apply(&p, &Edit::SetPost(Some(bad.into()))).is_err(),
            "{bad:?}"
        );
    }
    let src = write(&q).replace("fluut/grbl@1", "not a ref@");
    let e = read(&src).unwrap_err().to_string();
    assert!(e.contains("`post`"), "{e}");
}

#[test]
fn inch_entry_round_trip() {
    // D15 §6: entering a length in inches and reading it back gives the
    // same value to 1e-12.
    for v in [0.25, 1.0 / 3.0, 12.7, 1e-4, 39.37] {
        let mm = length_entry(&format!("{v}"), DisplayUnit::Inch).unwrap();
        assert!((mm / 25.4 - v).abs() <= 1e-12 * v.max(1.0));
        let mm2 = length_entry(&format!("{v}in"), DisplayUnit::Mm).unwrap();
        assert_eq!(mm, mm2);
    }
    assert_eq!(length_entry("6mm", DisplayUnit::Inch), Some(6.0));
    assert_eq!(length_entry("6", DisplayUnit::Mm), Some(6.0));
    assert_eq!(length_entry("six", DisplayUnit::Mm), None);
}

/// Collapses runs of blank lines and drops blank lines at the end.
fn squeeze_blank(s: &str) -> String {
    let mut out = String::new();
    let mut blank = false;
    for line in s.lines() {
        if line.is_empty() {
            blank = true;
            continue;
        }
        if blank && !out.is_empty() {
            out.push('\n');
        }
        blank = false;
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The spec 02 §2.1 project: the first ```toml block of the section.
fn spec_project() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/spec/02-data-formats.md"
    );
    let doc = std::fs::read_to_string(path).unwrap();
    let at = doc.find("## 2.1 Project file").unwrap();
    let start = doc[at..].find("```toml\n").unwrap() + at + 8;
    let end = doc[start..].find("```").unwrap() + start;
    doc[start..end].to_owned()
}

/// Drops the toolpaths whose type this build does not have (the rotary
/// types come with M6), with their group tables.
fn drop_unknown_toolpaths(src: &str) -> String {
    let mut out = String::new();
    let mut chunk = String::new();
    let flush = |chunk: &mut String, out: &mut String| {
        let unknown = chunk.starts_with("  [[setup.toolpath]]")
            && !["contour_2d", "pocket_2d", "parallel"]
                .iter()
                .any(|t| chunk.contains(&format!("type = \"{t}\"")));
        if !unknown {
            out.push_str(chunk);
        }
        chunk.clear();
    };
    for line in src.lines() {
        if line == "  [[setup.toolpath]]" || line.starts_with("[[") {
            flush(&mut chunk, &mut out);
        }
        chunk.push_str(line);
        chunk.push('\n');
    }
    flush(&mut chunk, &mut out);
    out
}

#[test]
fn spec_project_round_trips() {
    // D06 §8: the spec example, comments removed.
    let src = squeeze_blank(&drop_unknown_toolpaths(&strip_comments(&spec_project())));
    assert!(src.contains("based_on    = \"s1\""), "{src}");
    let l = read(&src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let p = &l.project;
    assert_eq!(p.setups.len(), 3);
    let s1 = &p.setups[0];
    assert_eq!(s1.kind, Some(SetupKind::Rotary));
    assert_eq!(
        s1.orientation,
        Some(Orientation::Rotary {
            rotary_axis: AxisPick::Face("f-12".into()),
            a_zero_toward: Some(AxisDir::PosZ.into())
        })
    );
    assert_eq!(
        s1.stock,
        Some(StockSpec::Cylinder {
            radius: Num::int(26),
            length: Num::int(120)
        })
    );
    assert_eq!(
        s1.zero,
        Some(ZeroSpec::OnAxis {
            x: AxisX::StockLeft
        })
    );
    let g = s1.geometry.as_ref().unwrap();
    assert_eq!(g.mirror, Some([false; 3]));
    let s3 = &p.setups[2];
    assert_eq!(s3.based_on.as_deref(), Some("s2"));
    assert_eq!(s3.kind, None);
    assert_eq!(s3.stock, Some(StockSpec::FromPrevious));
    assert_eq!(
        s3.index_angle,
        Some(IndexAngle {
            mode: AngleMode::Relative,
            value: Num::int(90)
        })
    );
    let (_, t3) = p.toolpath("t3").unwrap();
    assert_eq!(t3.tool, "");
    assert_eq!(p.views.len(), 1);
    assert_eq!(write(p), src);
}

#[test]
fn every_reference_project_round_trips() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../fluut-cli/tests/projects");
    let mut n = 0;
    let mut dirs: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    dirs.sort_by_key(|e| e.path());
    for d in dirs {
        let mut files: Vec<_> = std::fs::read_dir(d.path()).unwrap().flatten().collect();
        files.sort_by_key(|e| e.path());
        for f in files {
            let path = f.path();
            if path.extension().is_none_or(|x| x != "fluut") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let l = read(&src).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(
                l.warnings.is_empty(),
                "{}: {:?}",
                path.display(),
                l.warnings
            );
            assert_eq!(write(&l.project), src, "{}", path.display());
            n += 1;
        }
    }
    assert!(n >= 4, "{n} reference projects");
}

const FORMS: &str = r#"format  = "fluut.project/1"
name    = "Forms"
units   = "mm"
machine = "fluut/generic-4axis-router@1"

[[setup]]
id          = "s1"
name        = "Block"
kind        = "three_axis"
geometry    = { bodies = ["b-1", "b-2"], scale = [1, 1, 0.5], mirror = [true, false, false] }
orientation = { tool_axis = { face = "f-3" }, x_axis = { edge = "e-1.4" } }
stock       = { kind = "block", size = [100, 80, 25.5] }
zero        = { method = "stock_top_centre" }
region      = { floor_z = -20 }
clearance   = { kind = "plane" }

[[setup]]
id        = "s2"
name      = "Casting"
based_on  = "s1"
stock     = { kind = "body", body = "b-2" }
zero      = { method = "stock_bottom_corner", corner = "front_right" }
clearance = { kind = "plane", offset = 12.5 }

[[setup]]
id          = "s3"
name        = "Turn"
kind        = "rotary"
orientation = { rotary_axis = "+X" }
stock       = { kind = "cylinder", radius = 20, length = 90.5 }
zero        = { x = -3.5 }
clearance   = { kind = "cylinder", radius = 30 }
fixtures    = [{ kind = "chuck", diameter = 120, length = 40 }, { kind = "tailstock", diameter = 60, length = 30, tip_diameter = 10 }, { kind = "clamp", min = [10, -30, -5.5], max = [20, 30, 5] }, { kind = "clamp", min = [0, 25, -40], max = [90, 45, -10], turns = false }, { kind = "vise", opens = "Y", width = 100, height = 40, thickness = 20.5, depth = 8, opening = 60, turns = false }]

[[setup]]
id          = "s4"
name        = "Side"
based_on    = "s3"
kind        = "indexed"
index_angle = { mode = "absolute", value = 45.5 }
stock       = { kind = "from_previous" }
zero        = { x = "stock_right" }

[[setup]]
id    = "s5"
name  = "Plain"
stock = { kind = "block" }

[[view]]
eye    = [0, -100, 50]
name   = "Front"
target = { x = 0, y = 0.5 }
"#;

#[test]
fn every_setup_form_round_trips() {
    let l = read(FORMS).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let p = &l.project;
    assert_eq!(
        p.setups[0].stock,
        Some(StockSpec::Block {
            margin: None,
            size: Some([Num::int(100), Num::int(80), Num::float(25.5)])
        })
    );
    assert_eq!(
        p.setups[0].clearance.as_ref().unwrap().plane_offset(),
        Some(10.0)
    );
    assert_eq!(
        p.setups[1].clearance.as_ref().unwrap().plane_offset(),
        Some(12.5)
    );
    assert_eq!(
        p.setups[2].zero,
        Some(ZeroSpec::OnAxis {
            x: AxisX::At(Num::float(-3.5))
        })
    );
    assert_eq!(p.setups[4].kind, None);
    let fx = p.setups[2].fixtures.as_ref().unwrap();
    assert_eq!(fx.len(), 5);
    assert_eq!(
        fx.iter().map(Fixture::turns).collect::<Vec<_>>(),
        [true, true, true, false, false]
    );
    assert_eq!(
        fx[0],
        Fixture::Chuck {
            diameter: Num::int(120),
            length: Num::int(40)
        }
    );
    assert!(matches!(
        fx[1],
        Fixture::Tailstock {
            tip_diameter: Some(_),
            ..
        }
    ));
    assert_eq!(p.setups[3].fixtures, None);
    assert_eq!(write(p), FORMS);
}

#[test]
fn fixtures_are_inherited_as_a_list_and_reset_by_an_empty_one() {
    use crate::setup::{FieldOrigin, resolve_setup};
    let l = read(FORMS).unwrap();
    let mut p = l.project;
    // `s4` is based on `s3`: it takes its five fixtures.
    let r = resolve_setup(&p, "s4").unwrap();
    assert_eq!(r.fixtures.len(), 5);
    assert_eq!(r.origin("fixtures"), &FieldOrigin::Inherited("s3".into()));
    // Its own list replaces the parent's.
    let one = Fixture::Chuck {
        diameter: Num::int(80),
        length: Num::int(25),
    };
    std::sync::Arc::make_mut(&mut p.setups[3]).fixtures = Some(vec![one.clone()]);
    let r = resolve_setup(&p, "s4").unwrap();
    assert_eq!(r.fixtures, vec![one]);
    assert_eq!(r.origin("fixtures"), &FieldOrigin::Local);
    // An empty list says "none"; the file keeps it.
    std::sync::Arc::make_mut(&mut p.setups[3]).fixtures = Some(Vec::new());
    assert!(resolve_setup(&p, "s4").unwrap().fixtures.is_empty());
    let again = read(&write(&p)).unwrap().project;
    assert_eq!(again.setups[3].fixtures, Some(Vec::new()));
}

#[test]
fn bad_fixtures_are_load_errors() {
    for (value, want) in [
        (
            "[{ kind = \"vice\" }]",
            "is not one of chuck, tailstock, clamp, vise",
        ),
        (
            "[{ kind = \"chuck\", diameter = 0, length = 5 }]",
            "`setup[0].fixtures[0].diameter` must be above 0",
        ),
        (
            "[{ kind = \"chuck\", diameter = 50 }]",
            "`setup[0].fixtures[0].length` is missing",
        ),
        (
            "[{ kind = \"clamp\", min = [0, 0, 0], max = [1, 0, 1] }]",
            "every coordinate of `max` must be above `min`",
        ),
        (
            "[{ kind = \"clamp\", min = [0, 0, 0], max = [1, 1, 1], turns = 1 }]",
            "expected true or false",
        ),
        (
            "[{ kind = \"vise\", opens = \"Z\", width = 1, height = 1, thickness = 1, depth = 1 }]",
            "is not one of X, Y",
        ),
        (
            "[{ kind = \"vise\", opens = \"X\", width = 1, height = 1, thickness = 1, depth = 0 }]",
            "`setup[0].fixtures[0].depth` must be above 0",
        ),
        ("\"chuck\"", "expected an array of fixtures"),
    ] {
        let src = format!(
            "format = \"fluut.project/1\"
machine = \"fluut/generic-3axis-router@1\"
[[setup]]
id = \"s\"
fixtures = {value}
"
        );
        let e = read(&src).unwrap_err();
        assert!(e.0.contains(want), "{value}: {}", e.0);
    }
}

#[test]
fn a_vise_stands_on_both_sides_of_the_stock() {
    let vise = |opens: &str, opening: &str| {
        let src = format!(
            "format = \"fluut.project/1\"
machine = \"fluut/generic-3axis-router@1\"
[[setup]]
id = \"s\"
fixtures = [{{ kind = \"vise\", opens = \"{opens}\", width = 100, height = 40, thickness = 20, depth = 8{opening} }}]
"
        );
        let p = read(&src).unwrap().project;
        let f = p.setups[0].fixtures.as_ref().unwrap()[0].clone();
        assert!(f.turns(), "it turns unless the file says otherwise");
        f.boxes(([10.0, -30.0, -20.0], [90.0, 10.0, 0.0]))
    };
    // The jaws touch the stock's faces at y -30 and 10, and hold it 8 deep.
    assert_eq!(
        vise("Y", ""),
        [
            ([0.0, -50.0, -52.0], [100.0, -30.0, -12.0]),
            ([0.0, 10.0, -52.0], [100.0, 30.0, -12.0]),
        ]
    );
    // Opened wider, about the middle of the stock.
    assert_eq!(
        vise("X", ", opening = 100"),
        [
            ([-20.0, -60.0, -52.0], [0.0, 40.0, -12.0]),
            ([100.0, -60.0, -52.0], [120.0, 40.0, -12.0]),
        ]
    );
}

#[test]
fn setups_are_shared_between_clones() {
    let p = read(FORMS).unwrap().project;
    let mut q = p.clone();
    q.setup_mut("s2").unwrap().name = "Renamed".into();
    assert!(Arc::ptr_eq(&p.setups[0], &q.setups[0]));
    assert!(!Arc::ptr_eq(&p.setups[1], &q.setups[1]));
    assert_eq!(p.setups[1].name, "Casting");
}

#[test]
fn old_adaptive_type_ids_are_unknown() {
    assert!(ToolpathTypeId::parse("adaptive_2d").is_none());
    assert!(ToolpathTypeId::parse("adaptive_3d").is_none());
    assert!(ToolpathTypeId::parse("optimised_load_2d").is_some());
}

const LINKED: &str = r#"format  = "fluut.project/1.2"
name    = "Linked"
units   = "mm"
machine = "fluut/generic-3axis-router@1"

[[geometry]]
id        = "g1"
path      = "block.craftx"
kind      = "craftx"
hash      = "sha256:00"
source_id = "3f6c0d4e"
revision  = "7"

  [[geometry.body]]
  id = "b-x1-0"

[[setup]]
id   = "s1"
name = "Top"
kind = "three_axis"

  [[setup.toolpath]]
  id   = "t1"
  name = "Pocket"
  type = "pocket_2d"
  tool = "shop#flat-6"

    [setup.toolpath.geometry]
    drive_faces = [{ face = "f-x1-0.10", name = "F2:floor" }, { face = "f-x1-0.3" }]
"#;

#[test]
fn linked_sources_and_named_picks_round_trip() {
    let l = read(LINKED).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let p = &l.project;
    let g = &p.geometry[0];
    assert_eq!(g.kind, SourceKind::Craftx);
    assert_eq!(
        g.link,
        Some(Link {
            source_id: "3f6c0d4e".into(),
            revision: "7".into()
        })
    );
    let (_, t) = p.toolpath("t1").unwrap();
    assert_eq!(t.params.pick_name("f-x1-0.10"), Some("F2:floor"));
    assert_eq!(t.params.pick_name("f-x1-0.3"), None);
    assert_eq!(write(p), LINKED);
    // A named pick alone also needs minor 2; without names or links the
    // file stays at minor 0.
    let mut q = p.clone();
    q.geometry[0].kind = SourceKind::Step;
    q.geometry[0].link = None;
    assert!(write(&q).starts_with("format  = \"fluut.project/1.2\""));
    let t = q.toolpath_mut("t1").unwrap();
    let v: toml::Value = toml::from_str::<toml::Table>("v = [{ face = \"f-x1-0.10\" }]")
        .unwrap()
        .remove("v")
        .unwrap();
    // Given without a name, a pick keeps the name stored for its id.
    t.params.set_toml("geometry.drive_faces", Some(&v)).unwrap();
    assert_eq!(t.params.pick_name("f-x1-0.10"), Some("F2:floor"));
    // Cleared, the name goes with it.
    t.params.set_toml("geometry.drive_faces", None).unwrap();
    assert!(!t.params.has_pick_names());
    assert!(write(&q).starts_with("format  = \"fluut.project/1\"\n"));
}

#[test]
fn pick_names_follow_remapped_ids_and_bad_names_are_refused() {
    let mut p = read(LINKED).unwrap().project;
    let (q, _) = crate::edit::apply(
        &p,
        &crate::edit::Edit::MovePicks(vec![crate::picks::PickMove {
            pick: crate::picks::PickKey {
                owner: "t1".into(),
                field: "geometry.drive_faces".into(),
                id: "f-x1-0.10".into(),
            },
            to: "f-x1-0.12".into(),
        }]),
    )
    .unwrap();
    let (_, t) = q.toolpath("t1").unwrap();
    assert_eq!(t.params.pick_name("f-x1-0.12"), Some("F2:floor"));
    assert_eq!(t.params.pick_name("f-x1-0.10"), None);
    assert_eq!(
        t.params.field_toml("geometry.drive_faces").as_deref(),
        Some("[{ face = \"f-x1-0.12\", name = \"F2:floor\" }, { face = \"f-x1-0.3\" }]")
    );
    for bad in [
        "drive_faces = [{ face = \"f-1\", name = 3 }]",
        "drive_faces = [{ body = \"b-1\", name = \"x\" }]",
        "drive_faces = [{ face = \"f-1\", edge = \"e-1\" }]",
        "drive_faces = [{ name = \"x\" }]",
    ] {
        let text = LINKED.replace(
            "drive_faces = [{ face = \"f-x1-0.10\", name = \"F2:floor\" }, { face = \"f-x1-0.3\" }]",
            bad,
        );
        assert!(read(&text).is_err(), "{bad}");
    }
    p.geometry.clear();
    assert!(write(&p).starts_with("format  = \"fluut.project/1.2\""));
}

#[test]
fn fingerprints_of_picks_are_read_written_moved_and_dropped() {
    use crate::edit::{Edit, apply};
    let prints = r#"
[[pick]]
of    = "t1"
field = "geometry.drive_faces"
id    = "f-x1-0.10"
kind  = "plane"
in    = "g1"
dir   = [0, 0, 1]
at    = [1.5, 2, -3.25]

[[pick]]
of    = "t1"
field = "geometry.drive_faces"
id    = "f-x1-0.3"
kind  = "unknown"
"#;
    let text = write(&read(LINKED).unwrap().project).replace("project/1.2", "project/1.4") + prints;
    let l = read(&text).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let p = l.project;
    assert_eq!(write(&p), text);
    assert_eq!(p.prints.len(), 2);
    let pick = p.prints.keys().next().unwrap().clone();
    let to = "f-x1-0.12".to_owned();
    let mv = Edit::MovePicks(vec![crate::picks::PickMove { pick, to }]);
    let (q, _) = apply(&p, &mv).unwrap();
    let ids: Vec<&str> = q.prints.keys().map(|k| k.id.as_str()).collect();
    assert_eq!(ids, ["f-x1-0.12", "f-x1-0.3"]);
    // A fingerprint goes with its pick.
    let drop = Edit::set_toolpath_field("t1", "geometry.drive_faces", None);
    assert!(apply(&p, &drop).unwrap().0.prints.is_empty());
    let bad = text.replace("dir   = [0, 0, 1]", "dir   = [0, \"up\", 1]");
    assert!(read(&bad).is_err());
}
