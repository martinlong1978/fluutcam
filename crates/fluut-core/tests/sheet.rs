// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Setup kind `sheet` through the session (D19 §3.2, #136): the frame,
//! the depth limit on finished paths, the work zero in posted programs, and
//! the work around it as in a 3-axis Setup.

#[path = "audit_program/gcode.rs"]
#[allow(dead_code)]
mod gcode;

use fluut_core::{
    JobReport, JobState, PostOptions, Session, SetupFrame, SimSettings, Targets, sheet,
};
use fluut_model::params::{Num, PValue, ToolpathTypeId};
use fluut_model::project::{SetupKind, SheetAt, SheetSize, SheetZ, ZeroSpec};
use fluut_model::{Diagnostic, Severity};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sheet-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("tools")).unwrap();
    d
}

const TOOLS: &str = r#"
format = "fluut.tools/1"
id     = "shop"
name   = "Shop"

[[tool]]
id = "flat"
name = "6 mm flat"
number = 1
shape = "flat"
diameter = 6.0
flute_length = 40
  [[tool.preset]]
  material = "MDF"
  rpm = 18000
  feed = 2000
  plunge = 600
  stepover = 2.4
  step_down = 4.0
  optimal_load = 0.9

[[tool]]
id = "vee"
name = "V bit"
number = 2
shape = "v"
diameter = 30.0
half_angle_deg = 45
tip_diameter = 0.2
flute_length = 40
  [[tool.preset]]
  material = "MDF"
  rpm = 18000
  feed = 1500
  plunge = 500
  step_down = 2.0

[[tool]]
id = "drill"
name = "6 mm drill"
number = 3
shape = "drill"
diameter = 6.0
point_angle_deg = 118
flute_length = 40
  [[tool.preset]]
  material = "MDF"
  rpm = 3000
  feed = 300
  plunge = 300
"#;

/// Layer `PART` (artwork a1): a rectangle from (20, 15) to (70, 45). Layer
/// `HOLES` (a2): circles of 6 mm at (45, 30) and (90, 50). Layer `BIG`
/// (a3): a circle of 16 mm at (30, 30). [`ON_SHEET`] puts them there from the
/// front left corner of the sheet.
fn dxf() -> String {
    let mut s = String::from(
        "  0\nSECTION\n  2\nHEADER\n  9\n$INSUNITS\n 70\n4\n  0\nENDSEC\n  0\nSECTION\n  2\nENTITIES\n",
    );
    s.push_str("  0\nLWPOLYLINE\n  8\nPART\n 90\n4\n 70\n1\n");
    for (x, y) in [(20, 15), (70, 15), (70, 45), (20, 45)] {
        write!(s, " 10\n{x}\n 20\n{y}\n").unwrap();
    }
    for (layer, x, y, r) in [
        ("HOLES", 45, 30, 3),
        ("HOLES", 90, 50, 3),
        ("BIG", 30, 30, 8),
    ] {
        write!(
            s,
            "  0\nCIRCLE\n  8\n{layer}\n 10\n{x}\n 20\n{y}\n 30\n0\n 40\n{r}\n"
        )
        .unwrap();
    }
    s.push_str("  0\nENDSEC\n  0\nEOF\n");
    s
}

/// Each artwork where the drawing has it.
const ON_SHEET: &str = r#"
  [[setup.artwork]]
  artwork = "a1"
  anchor = "front_left"
  at = [20, 15]
  [[setup.artwork]]
  artwork = "a2"
  anchor = "front_left"
  at = [42, 27]
  [[setup.artwork]]
  artwork = "a3"
  anchor = "front_left"
  at = [22, 22]
"#;

struct Sheet {
    size: [f64; 3],
    at: SheetAt,
    z: SheetZ,
    cut_through: f64,
    more: String,
    paths: String,
}

impl Sheet {
    fn new(paths: &str) -> Sheet {
        Sheet {
            size: [110.0, 70.0, 4.0],
            at: SheetAt::Centre,
            z: SheetZ::Top,
            cut_through: 0.0,
            more: String::new(),
            paths: paths.to_owned(),
        }
    }

    fn setup(&self, id: &str) -> String {
        format!(
            "\n[[setup]]\nid = \"{id}\"\nname = \"Sheet {id}\"\nkind = \"sheet\"\nmaterial = \"MDF\"\n\
             sheet = {{ width = {:?}, length = {:?}, thickness = {:?} }}\n\
             zero = {{ method = \"sheet\", at = \"{}\", z = \"{}\" }}\ncut_through = {:?}\n{}\n{ON_SHEET}\n{}",
            self.size[0],
            self.size[1],
            self.size[2],
            self.at.as_str(),
            self.z.as_str(),
            self.cut_through,
            self.more,
            self.paths
        )
    }

    fn open(&self, name: &str) -> Session {
        open(name, &self.setup("s1"))
    }

    /// The work zero from the front left corner of the sheet, on its top.
    fn zero(&self) -> [f64; 3] {
        let (fx, fy) = self.at.part();
        let z = match self.z {
            SheetZ::Top => 0.0,
            SheetZ::Table => -self.size[2],
        };
        [fx * self.size[0], fy * self.size[1], z]
    }
}

fn open(name: &str, setups: &str) -> Session {
    let d = tmp(name);
    std::fs::write(d.join("tools/shop.toml"), TOOLS).unwrap();
    std::fs::write(d.join("part.dxf"), dxf()).unwrap();
    if setups.contains("block.step") {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/block");
        std::fs::copy(from.join("block.step"), d.join("block.step")).unwrap();
    }
    let artwork: String = [("a1", "PART"), ("a2", "HOLES"), ("a3", "BIG")]
        .map(|(id, layer)| {
            format!(
                "\n[[artwork]]\nid = \"{id}\"\nname = \"{layer}\"\nkind = \"file\"\n\
                 source = \"g1\"\nlayers = [\"{layer}\"]\n"
            )
        })
        .concat();
    let text = format!(
        "format = \"fluut.project/1.5\"\nname = \"P\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-3axis-router@1\"\n\n[[geometry]]\nid = \"g1\"\n\
         path = \"part.dxf\"\nkind = \"dxf\"\nunit = \"mm\"\n{artwork}{setups}"
    );
    std::fs::write(d.join("p.fluut"), text).unwrap();
    let s = Session::open(&d.join("p.fluut"), &[]).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    s
}

/// A toolpath of type `ty` in TOML; `body` is the artwork that it follows.
fn path(id: &str, ty: &str, tool: &str, body: Option<&str>, rest: &str) -> String {
    let drive = body.map_or(String::new(), |b| {
        format!("    [setup.toolpath.geometry]\n    drive_curves = [{{ artwork = \"{b}\" }}]\n")
    });
    format!(
        "\n  [[setup.toolpath]]\n  id = \"{id}\"\n  name = \"{id} {ty}\"\n  type = \"{ty}\"\n  \
         tool = \"shop#{tool}\"\n{drive}{rest}"
    )
}

/// The height `v` mm above the underside of the sheet as the bottom.
fn bottom(v: f64) -> String {
    format!(
        "    [setup.toolpath.heights]\n    bottom = {{ ref = \"stock_bottom\", offset = {v:?} }}\n"
    )
}

/// Every type that a Sheet offers and that moves, each with its lowest point
/// at `v` mm above the underside of a sheet 4 mm thick.
fn every_type(v: f64) -> Vec<(ToolpathTypeId, String)> {
    use ToolpathTypeId as T;
    let passes = |t: &str| format!("    [setup.toolpath.passes]\n    {t}\n");
    let deep = 4.0 - v;
    let part = Some("a1");
    T::ALL
        .iter()
        .filter(|t| t.allowed_setups().contains(&SetupKind::Sheet))
        .filter_map(|&t| {
            let (tool, body, rest) = match t {
                T::ManualNc => return None,
                T::Contour2d | T::Pocket2d | T::OptimisedLoad2d => ("flat", part, bottom(v)),
                T::Face => ("flat", None, bottom(v)),
                T::Trace => ("vee", part, bottom(v)),
                T::Bore => ("flat", Some("a3"), bottom(v)),
                T::Drill => (
                    "drill",
                    Some("a2"),
                    bottom(v) + &passes("depth_to = \"tip\""),
                ),
                T::Engrave => ("vee", part, passes(&format!("max_depth = {deep:?}"))),
                T::Chamfer2d => (
                    "vee",
                    part,
                    passes(&format!(
                        "tip_offset = 0.5\n    chamfer_width = {:?}",
                        deep - 0.5
                    )),
                ),
                other => panic!("no case for {other}: add one"),
            };
            Some((t, path("t1", t.as_str(), tool, body, &rest)))
        })
        .collect()
}

fn options() -> PostOptions {
    PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    }
}

fn post(s: &mut Session) -> Result<(String, Vec<JobReport>), Vec<Diagnostic>> {
    s.post(
        "fluut/linuxcnc",
        &fluut_post::builtin::builtin_store(),
        &options(),
    )
    .map(|(o, r)| (o.files.concat(), r))
}

fn errors(d: &[Diagnostic]) -> Vec<&str> {
    let e = d.iter().filter(|d| d.severity == Severity::Error);
    e.map(|d| d.code.as_str()).collect()
}

fn has(d: &[Diagnostic], code: &str) -> bool {
    d.iter().any(|d| d.code == code)
}

/// The lowest Z of the cuts of a program.
fn lowest_cut(program: &str) -> f64 {
    let moves = gcode::read(program, |_| 3.0);
    moves
        .iter()
        .flat_map(|m| [m.a[2], m.b[2]])
        .filter(|z| !z.is_nan())
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn every_type_stops_at_the_limit_with_either_zero() {
    for z in SheetZ::ALL {
        for limit in [0.0, 0.3] {
            let under = match z {
                SheetZ::Top => -4.0,
                SheetZ::Table => 0.0,
            };
            // Exactly the allowed depth.
            let types = every_type(-limit);
            assert_eq!(types.len(), 9);
            for (ty, paths) in types {
                let what = format!("{ty} {z:?} {limit}");
                let mut sh = Sheet::new(&paths);
                (sh.z, sh.cut_through) = (z, limit);
                let mut s = sh.open("limit");
                let (g, r) = post(&mut s).unwrap_or_else(|d| panic!("{what}: {d:#?}"));
                let low = lowest_cut(&g);
                // Not only allowed: the case reaches the limit.
                assert!((low - (under - limit)).abs() < 2e-3, "{what}: {low}");
                let told = has(&r[0].diagnostics, "cam.sheet.cuts_table");
                assert_eq!(told, limit > 0.0, "{what}: {:?}", r[0].diagnostics);
            }
            // A hundredth of a millimetre deeper.
            for (ty, paths) in every_type(-limit - 0.01) {
                let what = format!("{ty} {z:?} {limit}");
                let mut sh = Sheet::new(&paths);
                (sh.z, sh.cut_through) = (z, limit);
                let mut s = sh.open("limit");
                let r = s.calculate(&Targets::All);
                assert_eq!(r[0].state, JobState::Failed, "{what}: {r:#?}");
                // The typed depth of a V-carving is looked at first.
                let code = match ty {
                    ToolpathTypeId::Engrave => "param.engrave.max_depth.sheet",
                    _ => "cam.sheet.below_limit",
                };
                assert_eq!(errors(&r[0].diagnostics), [code], "{what}");
                assert_eq!(
                    r[0].diagnostics.last().unwrap().toolpath.as_deref(),
                    Some("t1")
                );
                assert!(s.result("t1").is_none(), "{what}: a result was kept");
                let d = post(&mut s).unwrap_err();
                assert!(has(&d, code), "{what}: {d:#?}");
            }
        }
    }
}

/// The depths of a V-carving are typed, so they are refused before anything
/// is calculated, also when no shape is wide enough to reach them. The tools
/// for its flat areas do not start either.
#[test]
fn the_depths_of_a_v_carving_are_looked_at_before_the_calculation() {
    let of = |heights: &str, passes: &str| {
        let rest = format!("{heights}    [setup.toolpath.passes]\n{passes}");
        let mut sh = Sheet::new(&path("t1", "engrave", "vee", Some("a1"), &rest));
        sh.cut_through = 0.2;
        let mut s = sh.open("v-depth");
        let r = s.calculate(&Targets::All);
        r.iter()
            .map(|r| errors(&r.diagnostics).join(" "))
            .collect::<Vec<_>>()
    };
    let top = |v: f64| {
        format!(
            "    [setup.toolpath.heights]\n    top = {{ ref = \"stock_top\", offset = {v:?} }}\n"
        )
    };
    let max = "param.engrave.max_depth.sheet";
    assert_eq!(of("", "    max_depth = 4.2\n"), [""]);
    assert_eq!(of("", "    max_depth = 4.21\n"), [max]);
    assert_eq!(of(&top(-1.0), "    max_depth = 3.2\n"), [""]);
    assert_eq!(of(&top(-1.0), "    max_depth = 3.21\n"), [max]);
    let flat = "    flat_tools = [{ tool = \"shop#flat\" }]\n";
    assert_eq!(of("", &format!("    max_depth = 4.21\n{flat}")), [max, max]);
    let lines = "    lines = \"all\"\n";
    let deep = format!("{lines}    line_depth = 4.21\n");
    assert_eq!(of("", &deep), ["param.engrave.line_depth.sheet"]);
    // A largest depth that no line has does not count.
    let deep = format!("    max_depth = 5\n{lines}    line_depth = 4.2\n");
    assert_eq!(of("", &deep), [""]);
    let wide = format!("{lines}    line_width = 9.9\n");
    assert_eq!(of("", &wide), ["param.engrave.line_width.sheet"]);
}

#[test]
fn the_point_of_a_drill_counts() {
    let full = |v: f64| {
        path(
            "t1",
            "drill",
            "drill",
            Some("a2"),
            &(bottom(v) + "    [setup.toolpath.passes]\n    depth_to = \"full_diameter\"\n"),
        )
    };
    // The point of a 6 mm drill of 118 degrees is 1.8026 mm long.
    let mut s = Sheet::new(&full(1.8027)).open("point");
    post(&mut s).unwrap();
    let mut s = Sheet::new(&full(1.80)).open("point");
    assert!(has(&post(&mut s).unwrap_err(), "cam.sheet.below_limit"));
    // Down to the underside by its full diameter: too deep by the point.
    let mut s = Sheet::new(&full(0.0)).open("point");
    assert!(has(&post(&mut s).unwrap_err(), "cam.sheet.below_limit"));
}

/// A result in memory that was made under a wider limit is not posted under
/// a smaller one.
#[test]
fn a_smaller_limit_refuses_what_was_calculated_before() {
    let mut sh = Sheet::new(&every_type(-0.3)[0].1);
    sh.cut_through = 0.3;
    let mut s = sh.open("smaller");
    let (_, r) = post(&mut s).unwrap();
    assert_eq!(r[0].state, JobState::Done { cached: false });
    let kept = s.result("t1").unwrap();
    s.project.setup_mut("s1").unwrap().cut_through = Some(Num::float(0.1));
    assert!(has(&post(&mut s).unwrap_err(), "cam.sheet.below_limit"));
    // The check itself, as it is asked right before the post writes.
    let rs = fluut_model::setup::resolve_setup(&s.project, "s1").unwrap();
    let d = sheet::check(&rs, &kept).unwrap();
    assert_eq!(
        (d.code.as_str(), d.is_error()),
        ("cam.sheet.below_limit", true)
    );
    // A limit that is no number allows nothing.
    let refused = |rs: &fluut_model::setup::ResolvedSetup| {
        sheet::check(rs, &kept).is_some_and(|d| d.is_error())
    };
    for no in [f64::NAN, f64::INFINITY, -1.0] {
        let mut bad = rs.clone();
        bad.cut_through = Num::float(no);
        assert!(refused(&bad), "cut_through {no}");
        bad.cut_through = Num::float(0.3);
        assert!(!refused(&bad));
        bad.sheet.as_mut().unwrap().thickness = Some(Num::float(no));
        assert!(refused(&bad), "thickness {no}");
        bad.sheet.as_mut().unwrap().thickness = None;
        assert!(refused(&bad), "no thickness");
    }
}

struct Rng(u64);

impl Rng {
    /// From `lo` to `hi`, in steps of a tenth.
    fn tenths(&mut self, lo: i64, hi: i64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let span = ((hi - lo) * 10 + 1) as u64;
        (lo * 10 + ((self.0 >> 33) % span) as i64) as f64 / 10.0
    }
}

#[test]
fn a_new_zero_moves_nothing_on_the_sheet() {
    let mut rng = Rng(136);
    for case in 0..6 {
        let t = rng.tenths(2, 25);
        let paths = path(
            "t1",
            "pocket_2d",
            "flat",
            Some("a1"),
            &bottom((t * 0.4 * 10.0).round() / 10.0),
        ) + &path("t2", "drill", "drill", Some("a2"), &bottom(1.9))
            + &path("t3", "contour_2d", "flat", Some("a1"), &bottom(0.0));
        let size = [rng.tenths(100, 900), rng.tenths(60, 900), t];
        let mut first: Option<Vec<[f64; 3]>> = None;
        for at in SheetAt::ALL {
            for z in SheetZ::ALL {
                let mut sh = Sheet::new(&paths);
                (sh.size, sh.at, sh.z) = (size, at, z);
                let what = format!("case {case}: {size:?} {at:?} {z:?}");
                let mut s = sh.open("zero");
                let (g, _) = post(&mut s).unwrap_or_else(|d| panic!("{what}: {d:#?}"));
                let zero = sh.zero();
                let here: Vec<[f64; 3]> = gcode::read(&g, |_| 3.0)
                    .iter()
                    .filter(|m| m.b.iter().all(|v| !v.is_nan()))
                    .map(|m| std::array::from_fn(|i| m.b[i] + zero[i]))
                    .collect();
                assert!(here.len() > 100, "{what}");
                // The deepest cut is the underside of the sheet.
                let low = here.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
                assert!((low + t).abs() < 1e-3, "{what}: {low}");
                let Some(first) = &first else {
                    first = Some(here);
                    continue;
                };
                // Rounding may split an arc into one more chord: compare as
                // sets of places, both ways.
                same_places(first, &here, &what);
            }
        }
    }
}

/// Each place of the one way lies on the other, in the same order.
fn same_places(a: &[[f64; 3]], b: &[[f64; 3]], what: &str) {
    for (a, b) in [(a, b), (b, a)] {
        let mut k = 0;
        for p in a {
            let near = |i: usize| {
                let (u, v) = (b[i], b[(i + 1).min(b.len() - 1)]);
                let d: [f64; 3] = std::array::from_fn(|j| v[j] - u[j]);
                let l: f64 = d.iter().map(|x| x * x).sum();
                let t = if l > 0.0 {
                    let s: f64 = (0..3).map(|j| (p[j] - u[j]) * d[j]).sum();
                    (s / l).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let off: f64 = (0..3).map(|j| p[j] - u[j] - d[j] * t).map(|x| x * x).sum();
                off.sqrt() < 0.004
            };
            match (k.max(1) - 1..b.len()).take(40).find(|&i| near(i)) {
                Some(i) => k = i,
                None => panic!("{what}: {p:?} is not on the other way after {:?}", b[k]),
            }
        }
    }
}

#[test]
fn a_new_thickness_moves_the_heights_that_name_it() {
    let paths = path("t1", "contour_2d", "flat", Some("a1"), &bottom(1.0))
        + &path(
            "t2",
            "pocket_2d",
            "flat",
            Some("a1"),
            "    [setup.toolpath.heights]\n    bottom = { ref = \"stock_top\", offset = -1.5 }\n",
        );
    let mut s = Sheet::new(&paths).open("thickness");
    s.calculate(&Targets::All);
    let low = |s: &Session, t: &str| sheet::lowest(&s.result(t).unwrap()).unwrap();
    assert!((low(&s, "t1") + 3.0).abs() < 1e-9);
    assert!((low(&s, "t2") + 1.5).abs() < 1e-9);
    s.project
        .setup_mut("s1")
        .unwrap()
        .sheet
        .as_mut()
        .unwrap()
        .thickness = Some(Num::float(9.0));
    assert!(s.is_stale("t1"));
    s.calculate(&Targets::All);
    assert!((low(&s, "t1") + 8.0).abs() < 1e-9);
    assert!((low(&s, "t2") + 1.5).abs() < 1e-9);
}

#[test]
fn a_toolpath_without_a_depth_does_not_calculate() {
    use ToolpathTypeId as T;
    for (ty, field, tool, body) in [
        (T::Contour2d, "heights.bottom", "flat", Some("a1")),
        (T::Pocket2d, "heights.bottom", "flat", Some("a1")),
        (T::OptimisedLoad2d, "heights.bottom", "flat", Some("a1")),
        (T::Face, "heights.bottom", "flat", None),
        (T::Trace, "heights.bottom", "vee", Some("a1")),
        (T::Bore, "heights.bottom", "flat", Some("a3")),
        (T::Drill, "heights.bottom", "drill", Some("a2")),
        (T::Engrave, "passes.max_depth", "vee", Some("a1")),
        (T::Chamfer2d, "passes.chamfer_width", "vee", Some("a1")),
    ] {
        let mut s = Sheet::new(&path("t1", ty.as_str(), tool, body, "")).open("no-depth");
        let r = s.calculate(&Targets::All);
        assert_eq!(r[0].state, JobState::Failed, "{ty}");
        let e = r[0].diagnostics.iter().find(|d| d.is_error()).unwrap();
        assert_eq!(
            (e.code.as_str(), e.field.as_deref()),
            ("param.sheet.depth", Some(field))
        );
        assert!(e.message.contains(field), "{ty}: {}", e.message);
        assert!(has(&post(&mut s).unwrap_err(), "param.sheet.depth"), "{ty}");
    }
}

#[test]
fn a_3d_type_is_refused_with_the_reason() {
    let mut s = Sheet::new(&path("t1", "parallel", "flat", None, "")).open("3d");
    let r = s.calculate(&Targets::All);
    let e = r[0].diagnostics.iter().find(|d| d.is_error()).unwrap();
    assert_eq!(e.code, "param.type.sheet");
    assert!(e.message.contains("needs a 3D model"), "{}", e.message);
}

#[test]
fn new_setup_and_toolpaths() {
    let mut s = open("ops", "");
    let id = s.add_setup(SetupKind::Sheet, None, "New").unwrap();
    // It asks for the size and does not guess one.
    let r = fluut_model::setup::resolve_setup(&s.project, &id).unwrap();
    assert_eq!(errors(&r.diagnostics), ["setup.sheet.size"]);
    assert!(SetupFrame::new(&r, Vec::new()).is_err());
    let n = Num::float;
    s.project.setup_mut(&id).unwrap().sheet = Some(SheetSize::new(n(200.0), n(100.0), n(12.0)));
    assert_eq!(
        s.project.setup(&id).unwrap().zero,
        Some(ZeroSpec::Sheet {
            at: SheetAt::Corner(fluut_model::project::Corner::FrontLeft),
            z: SheetZ::Top
        })
    );
    let bottom_of = |s: &Session, t: &str| {
        s.project
            .toolpath(t)
            .unwrap()
            .1
            .params
            .get("heights.bottom")
            .cloned()
    };
    s.add_toolpath(&id, ToolpathTypeId::Contour2d, "New")
        .unwrap();
    s.add_toolpath(&id, ToolpathTypeId::Pocket2d, "New")
        .unwrap();
    let ids: Vec<String> = (s.project.setup(&id).unwrap().toolpaths.iter())
        .map(|t| t.id.clone())
        .collect();
    assert!(
        matches!(bottom_of(&s, &ids[0]), Some(PValue::Height(h)) if h.named() == Some("stock_bottom"))
    );
    assert_eq!(bottom_of(&s, &ids[1]), None);

    // Sheets are based on Sheets only.
    let child = s.add_setup(SetupKind::Sheet, Some(&id), "New").unwrap();
    let c = fluut_model::setup::resolve_setup(&s.project, &child).unwrap();
    assert_eq!(errors(&c.diagnostics), Vec::<&str>::new());
    assert_eq!(c.sheet.unwrap().mm(), Some([200.0, 100.0, 12.0]));
    for kind in [SetupKind::ThreeAxis, SetupKind::Rotary, SetupKind::Indexed] {
        assert_eq!(
            s.add_setup(kind, Some(&id), "New").unwrap_err().code,
            "setup.add.kind"
        );
    }
    let three = s.add_setup(SetupKind::ThreeAxis, None, "New").unwrap();
    let e = s
        .add_setup(SetupKind::Sheet, Some(&three), "New")
        .unwrap_err();
    assert_eq!(e.code, "setup.add.kind");
    // Another kind keeps its defaults.
    s.add_toolpath(&three, ToolpathTypeId::Contour2d, "New")
        .unwrap();
    let t = s.project.setup(&three).unwrap().toolpaths[0].id.clone();
    assert_eq!(bottom_of(&s, &t), None);
}

#[test]
fn templates_keep_the_sheet_and_its_limit() {
    use fluut_core::ops::TemplateTarget;
    use fluut_model::library::{DefKind, LayerKind};
    use fluut_model::template::{Source, save_text};
    let mut sheet = Sheet::new(&path("t1", "contour_2d", "flat", Some("a1"), &bottom(-0.3)));
    (sheet.z, sheet.cut_through) = (SheetZ::Table, 0.3);
    let mut s = sheet.open("template");
    let text = save_text(&s.project, Source::Setup("s1"), "user/panel", "Panel").unwrap();
    s.library
        .add(DefKind::Template, LayerKind::User, "panel.toml", &text)
        .unwrap();
    let id = s
        .apply_template("user/panel", TemplateTarget::Setup { name: "Second" })
        .unwrap();
    let (a, b) = (
        s.project.setup("s1").unwrap(),
        s.project.setup(&id).unwrap(),
    );
    assert_eq!(b.kind, Some(SetupKind::Sheet));
    // The artwork is of the project, not of the template.
    assert!(!a.artwork.is_empty() && b.artwork.is_empty());
    assert_eq!(
        (&a.sheet, &a.zero, &a.cut_through),
        (&b.sheet, &b.zero, &b.cut_through)
    );
    let depth =
        |s: &fluut_model::project::Setup| s.toolpaths[0].params.get("heights.bottom").cloned();
    assert!(depth(a).is_some());
    assert_eq!(depth(a), depth(b));

    // A toolpath template without a depth gets none on a Sheet.
    let mut three = open("template-3", "");
    let id = three
        .add_setup(SetupKind::ThreeAxis, None, "Three")
        .unwrap();
    let t = three
        .add_toolpath(&id, ToolpathTypeId::Pocket2d, "Pocket")
        .unwrap();
    let text = save_text(&three.project, Source::Toolpath(&t), "user/pocket", "P").unwrap();
    s.library
        .add(DefKind::Template, LayerKind::User, "pocket.toml", &text)
        .unwrap();
    let to = TemplateTarget::Toolpath {
        setup: "s1",
        name: "From a template",
    };
    let t = s.apply_template("user/pocket", to).unwrap();
    let r = s.calculate(&Targets::Toolpaths(vec![t.clone()]));
    let of = r.iter().find(|r| r.toolpath == t).unwrap();
    assert_eq!(of.state, JobState::Failed);
    assert!(has(&of.diagnostics, "param.sheet.depth"), "{of:?}");
}

#[test]
fn a_clamp_stays_where_it_is_on_the_sheet() {
    // On the way between the two small holes.
    let more = "fixtures = [{ kind = \"clamp\", min = [60, 32, 0], max = [75, 48, 40] }]";
    let mut at = Vec::new();
    for corner in SheetAt::ALL {
        for z in SheetZ::ALL {
            let mut sh = Sheet::new(&path("t1", "drill", "drill", Some("a2"), &bottom(1.9)));
            (sh.at, sh.z, sh.more) = (corner, z, more.into());
            let mut s = sh.open("clamp");
            let rs = fluut_model::setup::resolve_setup(&s.project, "s1").unwrap();
            let fr = SetupFrame::new(&rs, s.setup_bodies(&rs).unwrap()).unwrap();
            let fluut_core::fixture::FixtureShape::Box { min, .. } = &fr.fixtures[0] else {
                panic!("{:?}", fr.fixtures);
            };
            let zero = sh.zero();
            at.push(std::array::from_fn::<f64, 3, _>(|i| min[i] + zero[i]));
            // The tool goes over it.
            let (g, _) = post(&mut s).unwrap();
            for m in gcode::read(&g, |_| 3.0) {
                for i in 0..=20 {
                    let p = m.at(f64::from(i) / 20.0);
                    let (x, y, z) = (p[0] + zero[0], p[1] + zero[1], p[2] + zero[2]);
                    let over = (60.0..75.0).contains(&x) && (32.0..48.0).contains(&y);
                    assert!(!over || z > 40.0, "{corner:?} {z:?}: {}", m.text);
                }
            }
        }
    }
    for p in &at {
        let off = p.iter().zip([60.0, 32.0, 0.0]).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, f64::max) < 1e-9, "{at:?}");
    }
}

#[test]
fn simulation_runs_without_a_model_and_says_so() {
    for z in SheetZ::ALL {
        let paths = path("t1", "pocket_2d", "flat", Some("a1"), &bottom(1.0))
            + &path("t2", "contour_2d", "flat", Some("a1"), &bottom(0.0));
        let mut sh = Sheet::new(&paths);
        sh.z = z;
        let mut s = sh.open("sim");
        s.calculate(&Targets::All);
        let settings = SimSettings {
            error: 0.25,
            ..SimSettings::default()
        };
        let r = s
            .simulate("s1", &settings, &fluut_core::fluut_sim::Quiet)
            .unwrap();
        let d: Vec<Diagnostic> = r.notes.iter().map(|n| n.diagnostic.clone()).collect();
        assert_eq!(errors(&d), Vec::<&str>::new(), "{d:#?}");
        assert!(has(&d, "sim.part.none"), "{d:#?}");
    }
}

#[test]
fn the_head_says_where_zero_is() {
    let head = |at, z| {
        let mut sh = Sheet::new(&every_type(0.0)[0].1);
        (sh.at, sh.z) = (at, z);
        let (g, _) = post(&mut sh.open("head")).unwrap();
        let end = g.find("G21").unwrap();
        g[..end].to_owned()
    };
    let top = head(SheetAt::Centre, SheetZ::Top);
    assert!(top.contains("X0 Y0 is the centre of the sheet"), "{top}");
    assert!(
        top.contains("Z0 is the TOP of the sheet, not the table"),
        "{top}"
    );
    let table = head(
        SheetAt::Corner(fluut_model::project::Corner::BackRight),
        SheetZ::Table,
    );
    assert!(table.contains("X0 Y0 is the back right corner"), "{table}");
    assert!(table.contains("Z0 is the TABLE under the sheet"), "{table}");
}

const CHANGE: &str = "setup.sheet.change";

/// Sheet `id` with one hole drilled by toolpath `t` (`t1` for Sheet `s1`),
/// and `more` keys. `first` comes before the cut, `last` after it.
fn drilled(id: &str, t: &str, more: &str, first: &str, last: &str) -> String {
    let cut = path(t, "drill", "drill", Some("a2"), &bottom(1.0));
    let mut sh = Sheet::new(&format!("{first}{cut}{last}"));
    sh.more = more.into();
    sh.setup(id)
}

/// A Manual NC toolpath of `kind`.
fn manual(id: &str, kind: &str) -> String {
    format!(
        "\n  [[setup.toolpath]]\n  id = \"{id}\"\n  name = \"Change\"\n  type = \"manual_nc\"\n  \
         [setup.toolpath.passes]\n    kind = \"{kind}\"\n"
    )
}

/// The toolpaths with the warning that the sheet is not changed, after the
/// check that posting stops for the same ones with nothing else wrong. A
/// program of each Setup of `each` alone is written.
fn unchanged(s: &mut Session, each: &[&str]) -> Vec<String> {
    let reports = s.calculate(&Targets::All);
    let brief = |d: &Diagnostic| (d.toolpath.clone().unwrap(), d.severity);
    let of_reports: Vec<_> = (reports.iter())
        .flat_map(|r| {
            let d = r.diagnostics.iter().filter(|d| d.code == CHANGE);
            d.map(|d| (r.toolpath.clone(), d.severity))
        })
        .collect();
    let live = s.program_warnings();
    let found: Vec<_> = live
        .iter()
        .filter(|d| d.code == CHANGE)
        .map(brief)
        .collect();
    assert_eq!(of_reports, found);
    assert!(found.iter().all(|f| f.1 == Severity::Warning));
    let errors = match post(s) {
        Ok(_) => Vec::new(),
        Err(e) => e,
    };
    let refused: Vec<_> = errors.iter().filter(|d| d.code == CHANGE).collect();
    assert!(refused.iter().all(|d| d.severity == Severity::Error));
    let on: Vec<String> = found.into_iter().map(|f| f.0).collect();
    let stops: Vec<_> = refused.iter().filter_map(|d| d.toolpath.clone()).collect();
    assert_eq!(on, stops, "{errors:#?}");
    for id in each {
        let store = fluut_post::builtin::builtin_store();
        let only = [(*id).to_owned()];
        s.post_setups("fluut/linuxcnc", &store, &options(), Some(&only))
            .unwrap_or_else(|e| panic!("{id}: {e:#?}"));
    }
    on
}

/// Two Sheets are two pieces of material: a program that goes from one to the
/// other in one work offset needs a stop (#232).
#[test]
fn two_sheets_in_one_offset_need_a_stop() {
    let s1 = drilled("s1", "t1", "", "", "");
    let s2 = |more: &str, first: &str| drilled("s2", "t2", more, first, "");
    let stop = manual("m1", "stop");
    let optional = manual("m1", "optional_stop");
    let cases = [
        ("same", s1.clone() + &s2("", ""), true),
        (
            "offset",
            s1.clone() + &s2("work_offset = \"G55\"", ""),
            false,
        ),
        (
            "stop-last",
            drilled("s1", "t1", "", "", &stop) + &s2("", ""),
            false,
        ),
        ("stop-first", s1.clone() + &s2("", &stop), false),
        (
            "stop-before",
            drilled("s1", "t1", "", &stop, "") + &s2("", ""),
            true,
        ),
        ("optional", s1.clone() + &s2("", &optional), true),
    ];
    for (name, setups, refused) in cases {
        let mut s = open(&format!("change-{name}"), &setups);
        let on = unchanged(&mut s, &["s1", "s2"]);
        assert_eq!(on, ["t2"][..usize::from(refused)], "{name}");
        if refused {
            let e = post(&mut s).unwrap_err();
            assert_eq!(errors(&e), [CHANGE], "{name}: {e:#?}");
            for part in ["\"Sheet s1\"", "\"Sheet s2\"", "G54", "Manual NC", "Stop"] {
                assert!(e[0].message.contains(part), "{name}: {}", e[0].message);
            }
        } else {
            post(&mut s).unwrap_or_else(|e| panic!("{name}: {e:#?}"));
        }
    }
}

/// A Sheet with nothing to cut neither needs a stop nor stands for one.
#[test]
fn a_sheet_with_no_cuts_does_not_count() {
    let off = |id: &str, t: &str| {
        let text = drilled(id, t, "", "", "");
        text.replace("type = \"drill\"", "type = \"drill\"\n  enabled = false")
    };
    let setups = drilled("s1", "t1", "", "", "") + &off("s2", "t2");
    let mut s = open("change-none", &setups);
    assert!(unchanged(&mut s, &[]).is_empty());
    post(&mut s).unwrap();
    let setups = setups + &drilled("s3", "t3", "", "", "");
    let mut s = open("change-between", &setups);
    assert_eq!(unchanged(&mut s, &[]), ["t3"]);
    let e = post(&mut s).unwrap_err();
    assert!(e[0].message.contains("\"Sheet s1\""), "{}", e[0].message);
}

/// A Sheet based on another one is a piece of material of its own too.
#[test]
fn a_sheet_based_on_another_needs_the_stop() {
    let child = |more: &str| {
        format!(
            "\n[[setup]]\nid = \"s2\"\nname = \"Sheet s2\"\nbased_on = \"s1\"\n{more}\n{ON_SHEET}\n{}",
            path("t2", "drill", "drill", Some("a2"), &bottom(1.0))
        )
    };
    let s1 = drilled("s1", "t1", "", "", "");
    let mut s = open("change-based", &(s1.clone() + &child("")));
    assert_eq!(unchanged(&mut s, &["s1", "s2"]), ["t2"]);
    let g55 = child("work_offset = \"G55\"");
    let mut s = open("change-based-offset", &(s1 + &g55));
    assert!(unchanged(&mut s, &[]).is_empty());
    post(&mut s).unwrap();
}

/// A 3-axis Setup between two Sheets does not change the sheet, and a stop on
/// either side of it does.
#[test]
fn a_setup_between_two_sheets_does_not_change_the_sheet() {
    let block = "\n[[geometry]]\nid = \"g2\"\npath = \"block.step\"\nkind = \"step\"\n  \
                 [[geometry.body]]\n  id = \"b-494\"\n  name = \"pocket_block\"\n";
    let between = |first: &str| {
        format!(
            "\n[[setup]]\nid = \"s3\"\nname = \"Block\"\nkind = \"three_axis\"\n\
             material = \"MDF\"\nstock = {{ kind = \"block\", margin = [5, 5, 0] }}\n\
             zero = {{ method = \"stock_top_corner\", corner = \"front_left\" }}\n{first}\n  \
             [[setup.toolpath]]\n  id = \"u1\"\n  name = \"Sides\"\n  type = \"contour_2d\"\n  \
             tool = \"shop#flat\"\n  [setup.toolpath.geometry]\n    drive_faces = \
             [{{ face = \"f-494.0\" }}, {{ face = \"f-494.1\" }}]\n"
        )
    };
    let stop = manual("m1", "stop");
    for (name, first, refused) in [("no-stop", "", true), ("stop", stop.as_str(), false)] {
        let setups = format!(
            "{}{}{}{block}",
            drilled("s1", "t1", "", "", ""),
            between(first),
            drilled("s2", "t2", "", "", "")
        );
        let mut s = open(&format!("change-3axis-{name}"), &setups);
        let on = unchanged(&mut s, &[]);
        assert_eq!(on, ["t2"][..usize::from(refused)], "{name}");
        // Of the two Sheets there is one finding: not the zeros as well.
        let zero = "setup.zero.shared_offset";
        let other = s.program_warnings();
        let both = other.iter().filter(|d| d.toolpath.as_deref() == Some("t2"));
        assert!(both.clone().all(|d| d.code != zero), "{name}: {other:#?}");
    }
}

/// Two Sheets whose zeros are not at the same place on the table get one
/// finding, the change of the sheet; a stop or another offset answers both.
#[test]
fn a_program_of_two_sheets_minds_the_zero() {
    let two = |name: &str, t: f64, z: SheetZ, second: &str| {
        let paths = &every_type(0.0)[0].1;
        let mut a = Sheet::new(paths);
        let other = paths.replace("\"t1\"", "\"t2\"").replace("t1 ", "t2 ");
        let mut b = Sheet::new(&other);
        (a.z, b.z, b.size[2]) = (z, z, t);
        b.more = second.into();
        let mut s = open(&format!("two-{name}"), &(a.setup("s1") + &b.setup("s2")));
        post(&mut s).map(|(g, _)| g)
    };
    // The top of a thicker sheet is higher, so the zero is not the same.
    for (name, t, z) in [
        ("top", 6.0, SheetZ::Top),
        ("table", 6.0, SheetZ::Table),
        ("equal", 4.0, SheetZ::Top),
    ] {
        let e = two(name, t, z, "").unwrap_err();
        assert_eq!(errors(&e), [CHANGE], "{name}: {e:#?}");
        let g = two(name, t, z, "work_offset = \"G55\"").unwrap();
        assert!(g.contains("G55"), "{g}");
        assert!(
            g.contains(&format!("Sheet s2: sheet 110 x 70 x {t} mm")),
            "{g}"
        );
    }
}
