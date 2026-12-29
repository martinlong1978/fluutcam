// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork through the session (#137, D19 §3.3 and §3.7): a drawing comes in,
//! lies on a Sheet, is picked and cut, and comes in again after a change.

use fluut_cam::geometry::BodyGeom;
use fluut_core::artwork::import::look;
use fluut_core::artwork::{User, summary, users};
use fluut_core::{JobState, Session, Targets};
use fluut_geom::Point3;
use fluut_model::edit::{ArtworkEdit, Edit};
use fluut_model::project::{DisplayUnit, Inlay, SetupKind, SheetAt};
use fluut_model::setup::resolve_setup;
use fluut_model::{Diagnostic, ToolpathTypeId};
use fluut_path::Segment;
use std::path::PathBuf;

fn line(layer: &str, a: [f64; 2], b: [f64; 2]) -> String {
    format!(
        "0\nLINE\n8\n{layer}\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n",
        a[0], a[1], b[0], b[1]
    )
}

fn circle(layer: &str, x: f64, y: f64, r: f64) -> String {
    format!("0\nCIRCLE\n8\n{layer}\n10\n{x}\n20\n{y}\n40\n{r}\n")
}

fn dxf(parts: &[String]) -> String {
    let parts = parts.concat();
    format!("0\nSECTION\n2\nENTITIES\n{parts}0\nENDSEC\n0\nEOF\n")
}

/// Layer `Frame`: a rectangle of 60 × 40 from (100, 200). Layer `Holes`: two
/// circles in it.
fn frame() -> Vec<String> {
    let p = [
        [100.0, 200.0],
        [160.0, 200.0],
        [160.0, 240.0],
        [100.0, 240.0],
    ];
    let mut v: Vec<String> = (0..4)
        .map(|i| line("Frame", p[i], p[(i + 1) % 4]))
        .collect();
    v.push(circle("Holes", 115.0, 220.0, 5.0));
    v.push(circle("Holes", 145.0, 220.0, 8.0));
    v
}

/// A project with a Sheet of 200 × 100 × 6, and the folder of it.
fn project(name: &str) -> (Session, PathBuf) {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("artwork-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let mut s = Session::new_project(
        &d.join("p.fluut"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    )
    .unwrap();
    s.add_setup(SetupKind::Sheet, None, "Sheet").unwrap();
    let size = "{ width = 200, length = 100, thickness = 6 }";
    s.apply(Edit::set_setup_field("s1", "sheet", Some(size)))
        .unwrap();
    (s, d)
}

/// The project with the drawing `text` as artwork `a1` on the Sheet.
fn with(name: &str, file: &str, text: &str) -> (Session, PathBuf) {
    let (mut s, d) = project(name);
    std::fs::write(d.join(file), text).unwrap();
    s.import_artwork(&d.join(file), None, Some("s1")).unwrap();
    (s, d)
}

fn place(s: &mut Session, artwork: &str, key: &str, value: &str) {
    s.apply(Edit::Artwork(ArtworkEdit::SetPlace {
        setup: "s1".into(),
        artwork: artwork.into(),
        key: key.into(),
        value: Some(value.into()),
    }))
    .unwrap();
}

fn set(s: &mut Session, artwork: &str, key: &str, value: &str) {
    s.apply(Edit::Artwork(ArtworkEdit::Set {
        artwork: artwork.into(),
        key: key.into(),
        value: Some(value.into()),
    }))
    .unwrap();
}

/// Points along every curve on the Sheet, with the id of its body.
fn points(s: &Session) -> Vec<(String, Vec<[f64; 2]>)> {
    let r = resolve_setup(&s.project, "s1").unwrap();
    let mut out = Vec::new();
    for b in s.setup_bodies(&r).unwrap() {
        let BodyGeom::Wire(w) = &b.geom else {
            panic!("{}: not a drawing", b.id)
        };
        for c in &w.curves {
            let at = |k: u32| {
                let t = c.range.lo + (c.range.hi - c.range.lo) * f64::from(k) / 400.0;
                let p = c.curve.eval(t);
                assert_eq!(p.z(), 0.0);
                [p.x(), p.y()]
            };
            out.push((b.id.clone(), (0..=400).map(at).collect()));
        }
    }
    out
}

fn box_of<'a>(p: impl Iterator<Item = &'a [f64; 2]>) -> [f64; 4] {
    p.fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        },
    )
}

/// The box of the artwork `id` on the Sheet, from points along it.
fn lies(s: &Session, id: &str) -> [f64; 4] {
    let all = points(s);
    let own = all.iter().filter(|(b, _)| b.starts_with(&format!("{id}/")));
    box_of(own.flat_map(|(_, p)| p))
}

fn near(a: [f64; 4], b: [f64; 4], tol: f64, what: &str) {
    let off = a.iter().zip(&b).any(|(a, b)| (a - b).abs() > tol);
    assert!(!off, "{what}: {a:?}, wanted {b:?}");
}

/// A toolpath with `picks`, 2 mm deep.
fn add(s: &mut Session, ty: ToolpathTypeId, picks: &str) -> String {
    let t = s.add_toolpath("s1", ty, "Cut").unwrap();
    let mut set = |k: &str, v: &str| {
        s.apply(Edit::set_toolpath_field(&t, k, Some(v))).unwrap();
    };
    set("geometry.drive_curves", picks);
    set("heights.bottom", "{ ref = \"stock_top\", offset = -2 }");
    t
}

/// The box of the deepest moves of `t`, which for a trace are on its curves,
/// from the front left corner of the sheet.
fn cut(s: &Session, t: &str) -> [f64; 4] {
    let r = s.result(t).unwrap();
    let mut p = Vec::new();
    for seg in r.segments() {
        let mut way: Vec<Point3> = (seg.start().into_iter())
            .chain(seg.end())
            .map(|x| x.xyz)
            .collect();
        if let Segment::Arc {
            a,
            centre,
            normal,
            sweep,
            ..
        } = seg
        {
            let u = a.xyz - *centre;
            let v = normal.get().cross(u);
            way.extend((0..=360).map(|k| {
                let (sin, cos) = libm::sincos(sweep * f64::from(k) / 360.0);
                *centre + u * cos + v * sin
            }));
        }
        p.extend(
            (way.iter())
                .filter(|x| x.z() < -1.9)
                .map(|x| [x.x(), x.y()]),
        );
    }
    box_of(p.iter())
}

fn codes(d: &[Diagnostic]) -> Vec<&str> {
    d.iter().map(|d| d.code.as_str()).collect()
}

fn calculated(s: &mut Session) {
    for r in s.calculate(&Targets::All) {
        assert!(matches!(r.state, JobState::Done { .. }), "{r:#?}");
    }
}

/// The messages of the first toolpath, which must fail.
fn failed(s: &mut Session) -> Vec<Diagnostic> {
    let r = s.calculate(&Targets::All).remove(0);
    let stopped = [JobState::Failed, JobState::Broken];
    assert!(stopped.contains(&r.state), "{r:#?}");
    r.diagnostics
}

fn picks(s: &Session, t: &str) -> Vec<String> {
    let v = s.project.toolpath(t).unwrap().1.params.selections();
    v.iter().map(|x| x.1.id().to_owned()).collect()
}

#[test]
fn an_import_puts_the_drawing_in_the_middle_in_one_step() {
    let (mut s, d) = project("import");
    std::fs::write(d.join("sign.dxf"), dxf(&frame())).unwrap();
    let before = s.project.clone();
    let r = s
        .import_artwork(&d.join("sign.dxf"), None, Some("s1"))
        .unwrap();
    assert_eq!(r.artwork, "a1");
    assert_eq!(s.project.artwork[0].name, "sign");
    assert_eq!(s.project.artwork[0].source(), Some("g1"));
    near(lies(&s, "a1"), [70.0, 30.0, 130.0, 70.0], 1e-9, "centre");
    s.undo().unwrap();
    assert_eq!(s.project, before);
    s.redo().unwrap();
    near(lies(&s, "a1"), [70.0, 30.0, 130.0, 70.0], 1e-9, "again");

    // The same file again: another artwork of another source.
    let r = s
        .import_artwork(&d.join("sign.dxf"), Some("in"), None)
        .unwrap();
    assert_eq!(r.artwork, "a2");
    assert_eq!(s.project.setups[0].artwork.len(), 1);
    let bad = s.import_artwork(&d.join("sign.stl"), None, None);
    assert_eq!(codes(&bad.unwrap_err()), ["model.import.kind"]);
}

#[test]
fn the_size_is_known_before_the_import() {
    let (_, d) = project("look");
    let f = d.join("sign.dxf");
    std::fs::write(&f, dxf(&frame())).unwrap();
    let mm = look(&f, Some("mm")).unwrap();
    assert!(mm.needs_unit);
    assert_eq!(mm.declared, None);
    assert_eq!((mm.shown, mm.hidden), (6, 0));
    assert_eq!(mm.layers, ["Frame", "Holes"]);
    let size = |l: &fluut_core::artwork::import::DrawingLook| l.size.unwrap();
    assert!((size(&mm)[0] - 60.0).abs() < 1e-9 && (size(&mm)[1] - 40.0).abs() < 1e-9);
    let inch = look(&f, Some("in")).unwrap();
    assert!((size(&inch)[0] - 1524.0).abs() < 1e-6, "{inch:?}");
    // One look is enough for all units.
    assert_eq!(mm.units(), ["mm", "cm", "m", "in", "ft"]);
    let from_mm = mm.size_in("in").unwrap();
    assert!((from_mm[0] - size(&inch)[0]).abs() < 1e-6);
    assert!((inch.size_in("mm").unwrap()[1] - 40.0).abs() < 1e-9);
    // The lines of the small picture fill its size.
    let all = || mm.lines.iter().flatten();
    assert_eq!(mm.lines.len(), 6);
    assert!(all().all(|p| p[0] > -1e-9 && p[0] < 60.0 + 1e-9 && p[1] > -1e-9));
    assert!(all().any(|p| p[0] > 60.0 - 1e-9) && all().any(|p| p[1] > 40.0 - 1e-9));

    let f = d.join("sign.svg");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="10mm" viewBox="0 0 20 10">
        <rect x="1" y="1" width="8" height="4"/><rect display="none" width="20" height="10"/></svg>"#;
    std::fs::write(&f, svg).unwrap();
    let l = look(&f, None).unwrap();
    assert!(!l.needs_unit && l.units().is_empty());
    assert_eq!(l.size_in("in"), l.size);
    assert_eq!((l.shown > 0, l.hidden > 0), (true, true));
    // What is hidden does not count.
    assert!((size(&l)[0] - 8.0).abs() < 1e-9 && (size(&l)[1] - 4.0).abs() < 1e-9);

    std::fs::write(d.join("x.dxf"), "no drawing").unwrap();
    assert!(look(&d.join("x.dxf"), Some("mm")).is_err());
    assert!(look(&d.join("none.svg"), None).is_err());
}

/// Knuth's generator: the same cases on every machine.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = (self.0)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }

    /// From `lo` to `hi` in steps of a tenth.
    fn tenths(&mut self, lo: i64, hi: i64) -> f64 {
        (lo * 10 + self.below(((hi - lo) * 10 + 1) as u64) as i64) as f64 / 10.0
    }
}

#[test]
fn a_drawing_lies_where_its_numbers_say() {
    let mut parts = frame();
    // An arc, which goes past its ends.
    parts.push("0\nARC\n8\nFrame\n10\n160\n20\n220\n40\n12\n50\n300\n51\n50\n".into());
    let (mut s, _) = with("place", "a.dxf", &dxf(&parts));
    // The drawing as it is, from its own coordinates.
    place(&mut s, "a1", "anchor", "\"front_left\"");
    let raw = points(&s);
    let mut rng = Rng(137);
    for case in 0..60 {
        let anchor = SheetAt::ALL[case % 9];
        let at = [rng.tenths(-50, 50), rng.tenths(-50, 50)];
        let turn = [0.0, 90.0, 180.0, 270.0, rng.tenths(-360, 360)][rng.below(5) as usize];
        let sx = 0.1 + rng.tenths(0, 3);
        let scale = [
            sx,
            if rng.below(2) == 0 {
                sx
            } else {
                0.1 + rng.tenths(0, 3)
            },
        ];
        let mirror = rng.below(2) == 1;
        for (k, v) in [
            ("anchor", format!("{:?}", anchor.as_str())),
            ("at", format!("{at:?}")),
            ("turn", format!("{turn:?}")),
            ("scale", format!("{scale:?}")),
            ("mirror", format!("{mirror}")),
        ] {
            place(&mut s, "a1", k, &v);
        }
        let what = format!("case {case}: {anchor:?} {at:?} {turn} {scale:?} {mirror}");
        // Scale, mirror, turn, then the anchor of the box to its place.
        let (sin, cos) = libm::sincos(turn.to_radians());
        let there: Vec<Vec<[f64; 2]>> = raw
            .iter()
            .map(|(_, p)| {
                p.iter()
                    .map(|p| {
                        let x = p[0] * scale[0] * if mirror { -1.0 } else { 1.0 };
                        let y = p[1] * scale[1];
                        [x * cos - y * sin, x * sin + y * cos]
                    })
                    .collect()
            })
            .collect();
        let b = box_of(there.iter().flatten());
        let (fx, fy) = anchor.part();
        let shift = [
            fx * 200.0 + at[0] - (b[0] + fx * (b[2] - b[0])),
            fy * 100.0 + at[1] - (b[1] + fy * (b[3] - b[1])),
        ];
        let here = points(&s);
        assert_eq!(here.len(), there.len(), "{what}");
        near(
            lies(&s, "a1"),
            [
                b[0] + shift[0],
                b[1] + shift[1],
                b[2] + shift[0],
                b[3] + shift[1],
            ],
            // The box of the points is a little smaller than that of the arc.
            5e-3,
            &what,
        );
        // Every curve, not only the box: each point lies on its own curve.
        for ((_, h), t) in here.iter().zip(&there) {
            for p in t.iter().step_by(40) {
                let p = [p[0] + shift[0], p[1] + shift[1]];
                let d = h
                    .windows(2)
                    .map(|w| away(p, w[0], w[1]))
                    .fold(f64::INFINITY, f64::min);
                assert!(d < 5e-3, "{what}: {p:?} is {d} away");
            }
        }
    }
}

/// How far `p` is from the line from `a` to `b`.
fn away(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    libm::hypot(p[0] - a[0] - d[0] * t, p[1] - a[1] - d[1] * t)
}

#[test]
fn the_box_is_that_of_the_curve_and_not_of_its_poles() {
    // The poles of this spline are at Y 0 and 30; its top is at 22.5.
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50">
        <path fill="none" stroke="black" d="M10,40 C10,10 60,10 60,40"/></svg>"#;
    let (mut s, _) = with("box", "a.svg", svg);
    place(&mut s, "a1", "anchor", "\"back_left\"");
    let r = resolve_setup(&s.project, "s1").unwrap();
    let b = s.artwork_on(&r)[0].bounds.unwrap();
    near(b, [0.0, 77.5, 50.0, 100.0], 1e-6, "box");
    near(lies(&s, "a1"), [0.0, 77.5, 50.0, 100.0], 1e-3, "points");
}

#[test]
fn a_toolpath_cuts_what_it_picks_and_nothing_else() {
    let (mut s, _) = with("picks", "a.dxf", &dxf(&frame()));
    // The same drawing a second time, only its holes, at the left.
    let a = "[[artwork]]\nid = \"a2\"\nname = \"Holes\"\nkind = \"file\"\nsource = \"g1\"\nlayers = [\"Holes\"]\n";
    s.apply(Edit::Artwork(ArtworkEdit::Add {
        at: None,
        text: a.into(),
    }))
    .unwrap();
    let on = "[[setup.artwork]]\nartwork = \"a2\"\nanchor = \"front_left\"\nat = [5, 5]\n";
    s.apply(Edit::Artwork(ArtworkEdit::Place {
        setup: "s1".into(),
        at: None,
        text: on.into(),
    }))
    .unwrap();
    use ToolpathTypeId::Trace;
    let all = add(&mut s, Trace, "[{ artwork = \"a1\" }]");
    let holes = add(&mut s, Trace, "[{ artwork = \"a2\" }]");
    // The first layer of the file is body 1, and curves count from 0.
    let one = add(
        &mut s,
        Trace,
        "[{ artwork = \"a1\", curve = \"e-g1.2.1\" }]",
    );
    calculated(&mut s);
    near(cut(&s, &all), [70.0, 30.0, 130.0, 70.0], 1e-2, "all");
    // Circles of 5 at (15, 20) and 8 at (45, 20) in the frame.
    near(cut(&s, &holes), [5.0, 5.0, 48.0, 21.0], 1e-2, "holes");
    near(cut(&s, &one), [107.0, 42.0, 123.0, 58.0], 1e-2, "one");
}

#[test]
fn what_the_drawing_hides_is_not_cut() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50">
        <rect id="seen" x="40" y="20" width="20" height="10" fill="none" stroke="red"/>
        <circle id="guide" cx="50" cy="25" r="24" style="display:none" stroke="blue"/></svg>"#;
    let (mut s, _) = with("hidden", "a.svg", svg);
    // Its place is that of what is shown.
    let curves = fluut_core::artwork::curves(&s.project, &s.store, "a1").unwrap();
    let guide: Vec<_> = curves.iter().filter(|c| c.look.hidden).collect();
    assert!(!guide.is_empty());
    assert!(
        guide
            .iter()
            .all(|c| c.look.name.as_deref() == Some("guide"))
    );
    let t = add(&mut s, ToolpathTypeId::Trace, "[{ artwork = \"a1\" }]");
    calculated(&mut s);
    near(cut(&s, &t), [90.0, 45.0, 110.0, 55.0], 1e-2, "shown");
    // One hidden curve can be picked by itself.
    let ids: Vec<String> = (guide.iter())
        .map(|c| format!("{{ artwork = \"a1\", curve = {:?} }}", c.id))
        .collect();
    let g = add(
        &mut s,
        ToolpathTypeId::Trace,
        &format!("[{}]", ids.join(", ")),
    );
    calculated(&mut s);
    near(cut(&s, &g), [76.0, 26.0, 124.0, 74.0], 1e-2, "guide");
}

#[test]
fn a_new_version_of_the_file_keeps_place_picks_and_toolpaths() {
    let (mut s, d) = with("again", "a.dxf", &dxf(&frame()));
    place(&mut s, "a1", "anchor", "\"front_left\"");
    place(&mut s, "a1", "at", "[10, 20]");
    place(&mut s, "a1", "turn", "90");
    let big = "[{ artwork = \"a1\", curve = \"e-g1.2.1\" }]";
    let one = add(&mut s, ToolpathTypeId::Trace, big);
    let all = add(&mut s, ToolpathTypeId::Trace, "[{ artwork = \"a1\" }]");
    calculated(&mut s);
    let was = (cut(&s, &one), s.project.setups[0].artwork.clone());
    // Another hole in front of the picked one, inside the frame.
    let mut new = frame();
    new.insert(4, circle("Holes", 130.0, 210.0, 2.0));
    std::fs::write(d.join("a.dxf"), dxf(&new)).unwrap();
    s.reimport("g1").unwrap();
    assert_eq!(picks(&s, &one), ["a1/e-g1.2.2"]);
    assert_eq!(picks(&s, &all), ["a1"]);
    assert_eq!(s.project.setups[0].artwork, was.1);
    assert!(s.is_stale(&all), "it has a hole more");
    calculated(&mut s);
    assert_eq!(cut(&s, &one), was.0);

    // The picked hole is gone: nothing is cut in its place.
    new.pop();
    std::fs::write(d.join("a.dxf"), dxf(&new)).unwrap();
    s.reimport("g1").unwrap();
    assert!(s.result(&one).is_none());
    let e = failed(&mut s);
    assert!(codes(&e).contains(&"model.pick.unproven"), "{e:#?}");
}

#[test]
fn a_file_that_changed_while_closed_is_told_apart_too() {
    let (mut s, d) = with("closed", "a.dxf", &dxf(&frame()));
    let big = "[{ artwork = \"a1\", curve = \"e-g1.2.1\" }]";
    let one = add(&mut s, ToolpathTypeId::Trace, big);
    calculated(&mut s);
    let was = cut(&s, &one);
    s.save().unwrap();
    s.close();
    let mut new = frame();
    new.insert(4, circle("Holes", 130.0, 210.0, 2.0));
    std::fs::write(d.join("a.dxf"), dxf(&new)).unwrap();
    let mut s = Session::open(&d.join("p.fluut"), &[]).unwrap();
    assert_eq!(picks(&s, &one), ["a1/e-g1.2.2"]);
    calculated(&mut s);
    assert_eq!(cut(&s, &one), was);
}

/// Circles of one drawing, each with a radius of its own: after any change
/// of the file a pick has the circle that it had, or an error.
#[test]
fn a_pick_never_gets_another_curve() {
    let mut rng = Rng(1370);
    let mut kept = 0;
    for case in 0..12 {
        let n = 3 + rng.below(5) as usize;
        let mut all: Vec<[f64; 3]> = (0..n)
            .map(|i| [20.0 * i as f64, rng.tenths(0, 40), 2.0 + 0.7 * i as f64])
            .collect();
        let text = |c: &[[f64; 3]]| {
            let c: Vec<String> = c.iter().map(|c| circle("0", c[0], c[1], c[2])).collect();
            dxf(&c)
        };
        let (mut s, d) = with(&format!("never-{case}"), "a.dxf", &text(&all));
        let k = rng.below(n as u64) as usize;
        let mine = all[k];
        let pick = format!("[{{ artwork = \"a1\", curve = \"e-g1.1.{k}\" }}]");
        let t = add(&mut s, ToolpathTypeId::Trace, &pick);
        calculated(&mut s);
        for _ in 0..4 {
            match rng.below(4) {
                0 if all.len() > 1 => {
                    all.remove(rng.below(all.len() as u64) as usize);
                }
                1 => {
                    let i = rng.below(all.len() as u64) as usize;
                    let j = rng.below(all.len() as u64) as usize;
                    all.swap(i, j);
                }
                2 => {
                    let i = rng.below(all.len() as u64) as usize;
                    all[i][2] += 0.1;
                }
                _ => {
                    let new = [rng.tenths(0, 100), 60.0, 0.1 + rng.tenths(1, 9)];
                    all.insert(rng.below(all.len() as u64 + 1) as usize, new);
                }
            }
            std::fs::write(d.join("a.dxf"), text(&all)).unwrap();
            s.reimport("g1").unwrap();
            let r = s.calculate(&Targets::All).remove(0);
            if matches!(r.state, JobState::Done { .. }) {
                assert!(all.contains(&mine), "case {case}: {mine:?} is gone");
                let id = picks(&s, &t).remove(0);
                let at: usize = id.rsplit('.').next().unwrap().parse().unwrap();
                assert_eq!(all[at], mine, "case {case}");
                let b = cut(&s, &t);
                assert!((b[2] - b[0] - 2.0 * mine[2]).abs() < 1e-2, "case {case}");
                kept += 1;
            } else {
                assert!(s.result(&t).is_none(), "case {case}");
                break;
            }
        }
    }
    assert!(kept > 15, "only {kept} picks were kept");
}

#[test]
fn a_pick_that_finds_nothing_stops_the_toolpath() {
    let (mut s, _) = with("wrong", "a.dxf", &dxf(&frame()));
    let t = add(&mut s, ToolpathTypeId::Trace, "[{ artwork = \"a1\" }]");
    let told = |s: &mut Session, picks: &str| {
        s.apply(Edit::set_toolpath_field(
            &t,
            "geometry.drive_curves",
            Some(picks),
        ))
        .unwrap();
        let d = failed(s);
        assert!(s.result(&t).is_none());
        d
    };
    // No such artwork; a body and a curve of the drawing itself.
    for p in [
        "[{ artwork = \"a9\" }]",
        "[{ artwork = \"a1\" }, { artwork = \"a9\", curve = \"e-g1.1.0\" }]",
        "[{ body = \"b-g1.1\" }]",
        "[{ edge = \"e-g1.1.0\" }]",
    ] {
        let d = told(&mut s, p);
        assert_eq!(codes(&d), ["art.unknown"], "{p}");
        assert!(d[0].field.is_some(), "{p}: {d:?}");
    }
    // Taken off the Sheet.
    s.apply(Edit::set_toolpath_field(
        &t,
        "geometry.drive_curves",
        Some("[{ artwork = \"a1\" }]"),
    ))
    .unwrap();
    calculated(&mut s);
    s.apply(Edit::Artwork(ArtworkEdit::Unplace {
        setup: "s1".into(),
        artwork: "a1".into(),
    }))
    .unwrap();
    assert!(s.result(&t).is_none());
    assert_eq!(codes(&failed(&mut s)), ["art.unknown"]);
    s.undo().unwrap();
    // Out of the project, with its file.
    s.remove_artwork(&["a1"]).unwrap();
    assert!(s.project.geometry.is_empty());
    assert_eq!(codes(&failed(&mut s)), ["art.unknown"]);
    // New artwork does not take its place.
    assert_eq!(s.free_artwork_id(), "a2");
    s.undo().unwrap();
    calculated(&mut s);
    // A layer that has nothing.
    set(&mut s, "a1", "layers", "[\"None\"]");
    assert_eq!(codes(&failed(&mut s)), ["art.empty"]);
}

#[test]
fn a_model_setup_does_not_take_artwork() {
    let (mut s, _) = with("kinds", "a.dxf", &dxf(&frame()));
    let m = s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    let t = s.add_toolpath(&m, ToolpathTypeId::Trace, "Cut").unwrap();
    let pick = |s: &mut Session, p: &str| {
        s.apply(Edit::set_toolpath_field(
            &t,
            "geometry.drive_curves",
            Some(p),
        ))
        .unwrap();
    };
    pick(&mut s, "[{ artwork = \"a1\" }]");
    assert_eq!(codes(&failed(&mut s)), ["art.unknown"]);
    // The drawing itself is a source as before.
    pick(&mut s, "[{ body = \"b-g1.1\" }]");
    calculated(&mut s);
}

#[test]
fn what_lies_over_the_edge_is_told_and_cut_in_full() {
    let (mut s, _) = with("edge", "a.dxf", &dxf(&frame()));
    let notes = |s: &Session| {
        let r = resolve_setup(&s.project, "s1").unwrap();
        s.setup_notes(&r)
    };
    assert_eq!(codes(&notes(&s)), Vec::<&str>::new());
    let t = add(&mut s, ToolpathTypeId::Trace, "[{ artwork = \"a1\" }]");
    calculated(&mut s);
    // 5 mm over the right edge.
    place(&mut s, "a1", "at", "[75, 0]");
    let d = notes(&s);
    assert_eq!(codes(&d), ["art.place.outside"]);
    assert!(d[0].message.contains("right edge") && d[0].message.contains("5.000 mm"));
    let r = s.calculate(&Targets::All).remove(0);
    assert!(matches!(r.state, JobState::Done { .. }));
    assert_eq!(codes(&r.diagnostics), ["cam.sheet.beyond_edge"], "{r:#?}");
    assert!(r.diagnostics[0].message.contains("right edge"));
    near(cut(&s, &t), [145.0, 30.0, 205.0, 70.0], 1e-2, "in full");
    // The tool is wider than its path.
    place(&mut s, "a1", "at", "[69.9, 0]");
    assert_eq!(codes(&notes(&s)), Vec::<&str>::new());
    let r = s.calculate(&Targets::All).remove(0);
    assert_eq!(codes(&r.diagnostics), ["cam.sheet.beyond_edge"]);
    // A face goes over every edge on purpose.
    let f = s.add_toolpath("s1", ToolpathTypeId::Face, "Face").unwrap();
    s.apply(Edit::set_toolpath_field(
        &f,
        "heights.bottom",
        Some("{ ref = \"stock_top\", offset = -1 }"),
    ))
    .unwrap();
    let r = s.calculate(&Targets::Toolpaths(vec![f.clone()]));
    let r = r.into_iter().find(|r| r.toolpath == f).unwrap();
    assert!(matches!(r.state, JobState::Done { .. }), "{r:#?}");
    assert!(!codes(&r.diagnostics).contains(&"cam.sheet.beyond_edge"));
}

#[test]
fn the_other_notes_of_artwork() {
    let (mut s, _) = with("notes", "a.dxf", &dxf(&frame()));
    let notes = |s: &Session| {
        let r = resolve_setup(&s.project, "s1").unwrap();
        s.setup_notes(&r)
    };
    place(&mut s, "a1", "scale", "[1, 0.5]");
    assert_eq!(codes(&notes(&s)), ["art.scale.arcs"]);
    place(&mut s, "a1", "scale", "[0.5, 0.5]");
    set(&mut s, "a1", "layers", "[\"Frame\", \"Old\"]");
    let d = notes(&s);
    assert_eq!(codes(&d), ["art.layer.missing"]);
    assert!(d[0].message.contains("`Old`"));
}

#[test]
fn removing_artwork_leaves_what_others_use() {
    let (mut s, d) = with("remove", "a.dxf", &dxf(&frame()));
    s.apply(Edit::Artwork(ArtworkEdit::Add {
        at: None,
        text: "[[artwork]]\nid = \"a2\"\nkind = \"file\"\nsource = \"g1\"\n".into(),
    }))
    .unwrap();
    let t = add(
        &mut s,
        ToolpathTypeId::Trace,
        "[{ artwork = \"a1\", curve = \"e-g1.1.0\" }]",
    );
    let i = s.add_inlay(Inlay::new("", "Star", "a1", "")).unwrap();
    let users = |s: &Session, id: &str| -> Vec<String> {
        let all = users(&s.project, id).into_iter();
        all.map(|u| match u {
            User::Toolpath(s, t) => format!("{}/{}", s.id, t.id),
            User::Inlay(i) => i.id.clone(),
        })
        .collect()
    };
    assert_eq!(users(&s, "a1"), [format!("s1/{t}"), i]);
    assert_eq!(users(&s, "a2"), [""; 0]);
    s.remove_artwork(&["a1"]).unwrap();
    assert_eq!(s.project.geometry.len(), 1);
    s.remove_artwork(&["a2"]).unwrap();
    assert!(s.project.geometry.is_empty());
    assert!(s.remove_artwork(&["a2"]).is_err());
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(lies(&s, "a1")[2], 130.0);
    // A Setup of another kind cuts the drawings of the project themselves.
    s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    s.remove_artwork(&["a1"]).unwrap();
    s.remove_artwork(&["a2"]).unwrap();
    assert_eq!(s.project.geometry.len(), 1);
    drop(d);
}

#[test]
fn several_artworks_go_in_one_step() {
    let (mut s, _) = with("remove-two", "a.dxf", &dxf(&frame()));
    let other = "[[artwork]]\nid = \"a2\"\nkind = \"file\"\nsource = \"g1\"\n";
    s.apply(Edit::Artwork(ArtworkEdit::Add {
        at: None,
        text: other.into(),
    }))
    .unwrap();
    assert!(s.remove_artwork(&["a1", "a9"]).is_err());
    assert_eq!(s.project.artwork.len(), 2);
    s.remove_artwork(&["a1", "a2"]).unwrap();
    assert!(s.project.artwork.is_empty() && s.project.geometry.is_empty());
    s.undo().unwrap();
    assert_eq!((s.project.artwork.len(), s.project.geometry.len()), (2, 1));
    assert_eq!(lies(&s, "a1")[2], 130.0);
}

#[test]
fn the_summary_has_the_size_and_the_parts() {
    let (mut s, _) = with("summary", "a.dxf", &dxf(&frame()));
    let sum = |s: &Session| summary(&s.project, &s.store, "a1").unwrap();
    let a = sum(&s);
    assert_eq!((a.size, a.shown, a.hidden), (Some([60.0, 40.0]), 6, 0));
    let parts: Vec<_> = (a.parts.iter())
        .map(|p| (p.name.as_deref().unwrap(), p.curves.len()))
        .collect();
    assert_eq!(parts, [("Frame", 4), ("Holes", 2)]);
    assert_eq!(a.parts[1].curves[0], "e-g1.2.0");
    // Its place is not in it, and one layer is no list.
    place(&mut s, "a1", "scale", "[2, 3]");
    assert_eq!(sum(&s), a);
    set(&mut s, "a1", "layers", "[\"Holes\"]");
    let a = sum(&s);
    assert_eq!((a.size, a.parts.len()), (Some([43.0, 16.0]), 0));
    assert!(summary(&s.project, &s.store, "a9").is_none());
}

#[test]
fn the_summary_has_the_groups_and_colours_of_an_svg() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 40 20">
        <g id="text" stroke="#ff0000" fill="none"><g id="in"><rect width="10" height="10"/></g>
          <circle cx="5" cy="5" r="2"/></g>
        <g id="rim" stroke="#0000ff" fill="none"><rect width="40" height="20"/>
          <rect width="90" height="90" display="none"/></g></svg>"##;
    let (s, _) = with("summary-svg", "a.svg", svg);
    let a = summary(&s.project, &s.store, "a1").unwrap();
    let size = a.size.unwrap();
    assert!((size[0] - 40.0).abs() < 1e-9 && (size[1] - 20.0).abs() < 1e-9);
    // The four sides of the hidden rectangle are no part of it.
    assert_eq!((a.shown, a.hidden), (9, 4));
    assert_eq!(a.colour, None);
    let parts: Vec<_> = (a.parts.iter())
        .map(|p| (p.name.as_deref().unwrap(), p.colour.as_deref().unwrap()))
        .collect();
    assert_eq!(parts, [("text", "#ff0000"), ("rim", "#0000ff")]);
}
