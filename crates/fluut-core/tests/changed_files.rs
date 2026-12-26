// SPDX-License-Identifier: MIT OR Apache-2.0

//! A model file that changes while the project is closed (#178). A pick is
//! stored by number, and the numbers can mean other faces and curves in the
//! new file: the pick follows, or nothing is calculated with it.

#[path = "../../fluut-cam/tests/support/step.rs"]
mod step;

use fluut_cam::geometry::{BodyGeom, edge_id};
use fluut_core::{JobState, PostOptions, Session, SimSettings, Targets, builtin_library};
use fluut_geom::Point3;
use fluut_model::Diagnostic;
use fluut_model::ToolpathTypeId;
use fluut_model::edit::Edit;
use fluut_model::library::DefKind;
use fluut_model::project::{DisplayUnit, SetupKind};
use fluut_topo::synth::{self, Tri, extrude, filleted, moved, pocket_block};
use std::path::{Path, PathBuf};
use step::{Profile, Writer};

const UNPROVEN: &str = "model.pick.unproven";
const MOVED: &str = "model.pick.moved";
const CHANGED: &str = "model.geometry.changed";
const CURVES: &str = "geometry.drive_curves";
const FACES: &str = "geometry.drive_faces";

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

/// The drawing of these tests: a frame, a small circle and a large one,
/// which are curves 4 and 5.
fn drawing(first: &[String], last: &[String]) -> String {
    let p = [[0.0, 0.0], [90.0, 0.0], [90.0, 60.0], [0.0, 60.0]];
    let mut v = first.to_vec();
    v.extend((0..4).map(|i| line("Part", p[i], p[(i + 1) % 4])));
    v.push(circle("Part", 20.0, 30.0, 8.0));
    v.push(circle("Part", 60.0, 30.0, 15.0));
    v.extend_from_slice(last);
    dxf(&v)
}

/// The 40 × 30 boss, `h` high: its caps after the walls (faces 8 and 9), or
/// before them (faces 0 and 1).
fn boss(h: f64, caps_first: bool) -> String {
    let mut w = Writer::new([0.0; 3]);
    let p = Profile::rounded_rect(0.0, 0.0, 40.0, 30.0, 5.0);
    if !caps_first {
        w.walls(&p, 0.0, h, true);
    }
    w.cap(&p, &[], 0.0, false);
    w.cap(&p, &[], h, true);
    if caps_first {
        w.walls(&p, 0.0, h, true);
    }
    w.finish("boss")
}

/// A project `p.fluut` with the model file `file` and a Setup.
fn project(name: &str, file: &str, bytes: &[u8]) -> (Session, PathBuf) {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("changed-files-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(file), bytes).unwrap();
    let mut s = Session::new_project(
        &d.join("p.fluut"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    )
    .unwrap();
    s.import_model(&d.join(file)).unwrap();
    s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    (s, d)
}

/// Adds a toolpath with `picks` (a TOML array) in `field`.
fn add(s: &mut Session, ty: ToolpathTypeId, field: &str, picks: &str) -> String {
    let t = s.add_toolpath("s1", ty, "Cut").unwrap();
    s.apply(Edit::set_toolpath_field(&t, field, Some(picks)))
        .unwrap();
    s.apply(Edit::set_toolpath_field(
        &t,
        "heights.bottom",
        Some("{ ref = \"stock_top\", offset = -2 }"),
    ))
    .unwrap();
    t
}

fn open(d: &Path) -> Session {
    Session::open(&d.join("p.fluut"), &[]).unwrap()
}

/// Saves and closes the project.
fn close(mut s: Session) {
    s.save().unwrap();
    s.close();
}

fn ids(s: &Session, t: &str) -> Vec<String> {
    let v = s.project.toolpath(t).unwrap().1.params.selections();
    v.iter().map(|x| x.1.id().to_owned()).collect()
}

fn told<'a>(s: &'a Session, code: &str) -> Vec<&'a Diagnostic> {
    s.warnings.iter().filter(|d| d.code == code).collect()
}

/// The errors of the first toolpath's calculation; empty when it is done.
fn errors(s: &mut Session) -> Vec<Diagnostic> {
    let r = s.calculate(&Targets::All).remove(0);
    let done = matches!(r.state, JobState::Done { .. });
    let e: Vec<Diagnostic> = r.diagnostics.into_iter().filter(|d| d.is_error()).collect();
    assert_eq!(done, e.is_empty(), "{e:?}");
    e
}

/// The bounds of the cutting moves of `t` in X and Y, to compare paths.
fn cut_box(s: &Session, t: &str) -> [f64; 4] {
    let r = s.result(t).unwrap();
    let b = r.stats().bounds;
    let (lo, hi) = (b.min, b.max);
    [lo.x(), lo.y(), hi.x(), hi.y()]
}

fn post(s: &mut Session) -> Result<(), Vec<Diagnostic>> {
    let lib = builtin_library();
    let opts = PostOptions::default();
    s.post("fluut/linuxcnc", &lib.mem_store(DefKind::Post), &opts)
        .map(|_| ())
}

fn assert_blocked(s: &mut Session, names: &[&str]) {
    for e in [errors(s), post(s).unwrap_err()] {
        assert!(e.iter().any(|d| d.code == UNPROVEN), "{e:?}");
        for n in names {
            assert!(e.iter().any(|d| d.message.contains(n)), "{n}: {e:?}");
        }
    }
    let sim = s.simulate("s1", &SimSettings::default(), &fluut_core::fluut_sim::Quiet);
    assert!(sim.is_err());
}

const BIG: &str = "[{ edge = \"e-g1.1.5\" }]";

/// A drawing with a contour on its large circle, closed.
fn drawing_project(name: &str) -> (PathBuf, String, [f64; 4]) {
    let (mut s, d) = project(name, "a.dxf", drawing(&[], &[]).as_bytes());
    let t = add(&mut s, ToolpathTypeId::Contour2d, CURVES, BIG);
    assert_eq!(errors(&mut s), []);
    let b = cut_box(&s, &t);
    close(s);
    (d, t, b)
}

#[test]
fn a_curve_in_front_moves_the_picks_of_a_drawing() {
    let (d, t, was) = drawing_project("front");
    let front = [circle("Part", 5.0, 5.0, 2.0)];
    std::fs::write(d.join("a.dxf"), drawing(&front, &[])).unwrap();
    let mut s = open(&d);
    assert_eq!(ids(&s, &t), ["e-g1.1.6"]);
    let m = told(&s, MOVED);
    assert_eq!(m.len(), 1, "{:?}", s.warnings);
    assert!(m[0].message.contains("Cut"), "{}", m[0].message);
    assert_eq!(told(&s, CHANGED).len(), 1);
    assert_eq!(errors(&mut s), []);
    assert_eq!(cut_box(&s, &t), was);
    post(&mut s).unwrap();
    // The move is an edit: undone, the pick is not proven.
    s.undo().unwrap();
    assert_eq!(ids(&s, &t), ["e-g1.1.5"]);
    assert_blocked(&mut s, &["Cut"]);
    s.redo().unwrap();
    // Re-import takes the file as it is now.
    let r = s.reimport("g1").unwrap();
    assert!(r.unmatched.is_empty(), "{:?}", r.unmatched);
    assert_eq!(ids(&s, &t), ["e-g1.1.6"]);
    close(s);
    let mut s = open(&d);
    assert_eq!(s.warnings, []);
    assert_eq!(errors(&mut s), []);
}

#[test]
fn reimport_after_opening_does_not_find_what_it_cannot_prove() {
    let (d, t, _) = drawing_project("gone");
    // The large circle is moved, and another curve has its number.
    let new = |x: f64| {
        let front = [circle("Part", 5.0, 5.0, 2.0)];
        drawing(&front, &[]).replace("10\n60\n20\n30\n", &format!("10\n{x}\n20\n30\n"))
    };
    std::fs::write(d.join("a.dxf"), new(62.0)).unwrap();
    let mut s = open(&d);
    assert_eq!(ids(&s, &t), ["e-g1.1.5"]);
    assert_blocked(&mut s, &["Cut", &t]);
    let w = told(&s, CHANGED);
    assert!(w[0].message.contains("Cut"), "{}", w[0].message);
    // Saved as it is, it stays so.
    close(s);
    let mut s = open(&d);
    assert_blocked(&mut s, &["Cut"]);
    let r = s.reimport("g1").unwrap();
    assert_eq!(r.unmatched.len(), 1, "{r:?}");
    assert_eq!(r.unmatched[0].owner, t);
    assert_blocked(&mut s, &["Cut"]);
    close(s);
    let mut s = open(&d);
    assert_eq!(told(&s, CHANGED).len(), 0);
    assert_blocked(&mut s, &["Cut"]);
    // The old drawing comes back: the pick is right again.
    std::fs::write(d.join("a.dxf"), drawing(&[], &[])).unwrap();
    let mut back = open(&d);
    assert_eq!(errors(&mut back), []);
    // Picked again, it is good.
    std::fs::write(d.join("a.dxf"), new(62.0)).unwrap();
    s.apply(Edit::set_toolpath_field(
        &t,
        CURVES,
        Some("[{ edge = \"e-g1.1.6\" }]"),
    ))
    .unwrap();
    assert_eq!(errors(&mut s), []);
}

#[test]
fn a_project_without_fingerprints_is_not_trusted_with_a_changed_file() {
    let (d, t, _) = drawing_project("plain");
    let file = d.join("p.fluut");
    let text = std::fs::read_to_string(&file).unwrap();
    let plain = text.split("\n[[pick]]").next().unwrap().to_owned();
    std::fs::write(&file, plain).unwrap();
    let mut s = open(&d);
    assert_eq!(s.warnings, []);
    assert_eq!(errors(&mut s), []);
    // Even a curve behind the others: nobody can tell.
    std::fs::write(
        d.join("a.dxf"),
        drawing(&[], &[circle("Part", 5.0, 5.0, 2.0)]),
    )
    .unwrap();
    let mut s = open(&d);
    assert_blocked(&mut s, &["Cut"]);
    let r = s.reimport("g1").unwrap();
    assert_eq!(r.unmatched.len(), 1, "{r:?}");
    assert_eq!(ids(&s, &t), ["e-g1.1.5"]);
    assert_blocked(&mut s, &["Cut"]);
    close(s);
    assert_blocked(&mut open(&d), &["Cut"]);
}

#[test]
fn a_layer_in_front_moves_the_picks_of_a_whole_layer() {
    let (mut s, d) = project("layer", "a.dxf", drawing(&[], &[]).as_bytes());
    let t = add(
        &mut s,
        ToolpathTypeId::Contour2d,
        CURVES,
        "[{ body = \"b-g1.1\" }]",
    );
    s.apply(Edit::set_setup_field(
        "s1",
        "geometry",
        Some("{ bodies = [\"b-g1.1\"] }"),
    ))
    .unwrap();
    close(s);
    let front = [circle("Notes", 5.0, 5.0, 2.0)];
    std::fs::write(d.join("a.dxf"), drawing(&front, &[])).unwrap();
    let mut s = open(&d);
    assert_eq!(ids(&s, &t), ["b-g1.2"]);
    let g = s.project.setup("s1").unwrap().geometry.clone().unwrap();
    assert_eq!(g.bodies.unwrap(), ["b-g1.2"]);
    assert_eq!(told(&s, MOVED).len(), 2, "{:?}", s.warnings);
    assert_eq!(errors(&mut s), []);
}

#[test]
fn a_reversed_curve_is_not_the_same_pick() {
    let (a, b) = ([10.0, 10.0], [50.0, 10.0]);
    let text = |a, b| dxf(&[line("Part", a, b), circle("Part", 60.0, 60.0, 9.0)]);
    let (mut s, d) = project("reversed", "a.dxf", text(a, b).as_bytes());
    let pick = "[{ edge = \"e-g1.1.0\" }]";
    add(&mut s, ToolpathTypeId::Contour2d, CURVES, pick);
    assert_eq!(errors(&mut s), []);
    close(s);
    // The tool would cut on the other side of the line.
    std::fs::write(d.join("a.dxf"), text(b, a)).unwrap();
    let mut s = open(&d);
    assert_blocked(&mut s, &["Cut"]);
    // The same when the file changes while the project is open.
    s.reimport("g1").unwrap();
    assert_blocked(&mut s, &["Cut"]);
}

fn face_of(s: &Session, z: f64) -> String {
    let all = fluut_core::entities::bodies(&s.store);
    let mut v = all.iter().flat_map(|b| &b.faces);
    let f = v.find(|f| f.bounds[2] == z && f.bounds[5] == z).unwrap();
    f.id.clone()
}

#[test]
fn the_faces_of_a_step_body_that_keeps_its_number() {
    let (mut s, d) = project("step", "a.step", boss(10.0, false).as_bytes());
    let top = face_of(&s, 10.0);
    assert!(top.ends_with(".9"));
    s.apply(Edit::set_setup_field(
        "s1",
        "orientation",
        Some(&format!(
            "{{ tool_axis = {{ face = \"{top}\" }}, x_axis = \"+X\" }}"
        )),
    ))
    .unwrap();
    let pick = format!("[{{ face = \"{top}\" }}]");
    let t = add(&mut s, ToolpathTypeId::Contour2d, CURVES, &pick);
    assert_eq!(errors(&mut s), []);
    close(s);
    // The same faces in another order: the bottom has another number too.
    std::fs::write(d.join("a.step"), boss(10.0, true)).unwrap();
    let mut s = open(&d);
    let now = face_of(&s, 10.0);
    assert_ne!(now, top);
    assert_eq!(
        now.rsplit_once('.').unwrap().0,
        top.rsplit_once('.').unwrap().0
    );
    assert_eq!(ids(&s, &t), std::slice::from_ref(&now));
    let text = fluut_model::project::write(&s.project);
    assert!(!text.contains(&top), "{text}");
    assert_eq!(told(&s, MOVED).len(), 2, "{:?}", s.warnings);
    assert_eq!(errors(&mut s), []);
    close(s);
    // Higher: the old top is nowhere, for the Setup and for its toolpath.
    std::fs::write(d.join("a.step"), boss(12.0, false)).unwrap();
    let mut s = open(&d);
    assert_blocked(&mut s, &["Cut", "Top"]);
    let r = s.reimport("g1").unwrap();
    let un: Vec<&str> = r.unmatched.iter().map(|u| u.owner.as_str()).collect();
    assert_eq!(un, ["s1", t.as_str()]);
    assert_blocked(&mut s, &["Cut", "Top"]);
}

/// The curves and edges a user can pick, with their ends.
fn edges(s: &Session) -> Vec<(String, Vec<Point3>)> {
    let mut out = Vec::new();
    for b in s.store.bodies() {
        match &b.geom {
            BodyGeom::Wire(w) => {
                let n = w.curves.len() as u32;
                out.extend((0..n).map(|i| (edge_id(&b.id, i), Vec::new())));
            }
            BodyGeom::Brep(x) => {
                let border = fluut_topo::region::border_edges(x);
                for (i, on_border) in border.iter().enumerate() {
                    if !x.from_mesh || *on_border {
                        let i = i as u32;
                        out.push((edge_id(&b.id, i), x.edge_points(i, 0.1)));
                    }
                }
            }
        }
    }
    out
}

/// The edge of the model along X, at `y` and `z`.
fn edge_of(s: &Session, y: f64, z: f64) -> String {
    let on = |p: &Point3| p.y() == y && p.z() == z;
    let e = edges(s).into_iter().find(|e| e.1.iter().all(on));
    e.unwrap().0
}

#[test]
fn the_edges_and_faces_of_a_mesh() {
    let part = pocket_block();
    let (mut s, d) = project("stl", "a.stl", &synth::stl(&part));
    let floor = face_of(&s, 12.0);
    let pick = format!("[{{ face = \"{floor}\" }}]");
    let t = add(&mut s, ToolpathTypeId::Pocket2d, FACES, &pick);
    let hi = fluut_core::entities::bodies(&s.store)[0].bounds;
    let rim = edge_of(&s, hi[1], hi[5]);
    let pick = format!("[{{ edge = \"{rim}\" }}]");
    let e = add(&mut s, ToolpathTypeId::Contour2d, CURVES, &pick);
    let done = |s: &mut Session| {
        let r = s.calculate(&Targets::All);
        r.iter()
            .map(|r| matches!(r.state, JobState::Done { .. }))
            .collect::<Vec<_>>()
    };
    assert_eq!(done(&mut s), [true, true]);
    close(s);
    // Another body in front, whose edges take the numbers.
    let other = moved(
        &extrude(&filleted(60.0, 30.0, 8.0, 18), 40.0),
        [100.0, 0.0, 0.0],
    );
    let both: Vec<Tri> = [&other[..], &part[..]].concat();
    std::fs::write(d.join("a.stl"), synth::stl(&both)).unwrap();
    let mut s = open(&d);
    assert_eq!(ids(&s, &t), [face_of(&s, 12.0)]);
    assert_eq!(ids(&s, &e), [edge_of(&s, hi[1], hi[5])]);
    assert_ne!(ids(&s, &e), [rim]);
    assert_eq!(done(&mut s), [true, true]);
    close(s);
    // The block is moved by 1 mm: nothing is where it was.
    std::fs::write(d.join("a.stl"), synth::stl(&moved(&part, [0.0, 1.0, 0.0]))).unwrap();
    let mut s = open(&d);
    assert_eq!(done(&mut s), [false, false]);
    let r = s.reimport("g1").unwrap();
    assert_eq!(r.unmatched.len(), 2);
    assert_eq!(done(&mut s), [false, false]);
}

#[test]
fn an_unchanged_file_gives_no_message() {
    let curves = drawing(&[], &[]);
    let solid = boss(10.0, false);
    let mesh = synth::stl(&pocket_block());
    for (file, bytes) in [
        ("a.dxf", curves.as_bytes()),
        ("a.step", solid.as_bytes()),
        ("a.stl", &mesh[..]),
    ] {
        let (mut s, d) = project(&file.replace('.', "-same-"), file, bytes);
        let bodies = fluut_core::entities::bodies(&s.store);
        // Every face, edge and body there is.
        let mut all = vec![format!("{{ body = \"{}\" }}", bodies[0].id)];
        let faces = bodies[0].faces.iter();
        all.extend(faces.map(|f| format!("{{ face = \"{}\" }}", f.id)));
        all.extend(
            edges(&s)
                .iter()
                .map(|e| format!("{{ edge = \"{}\" }}", e.0)),
        );
        let pick = format!("[{}]", all.join(", "));
        let t = add(&mut s, ToolpathTypeId::Contour2d, CURVES, &pick);
        close(s);
        let text = std::fs::read_to_string(d.join("p.fluut")).unwrap();
        assert_eq!(text.matches("[[pick]]").count(), all.len(), "{file}");
        let mut s = open(&d);
        assert_eq!(s.warnings, [], "{file}");
        assert!(!s.is_dirty());
        let r = s.calculate(&Targets::All).remove(0);
        assert!(r.diagnostics.iter().all(|d| d.code != UNPROVEN), "{file}");
        let r = s.reimport("g1").unwrap();
        assert!(r.unmatched.is_empty() && r.unchanged, "{file}");
        assert_eq!(ids(&s, &t).len(), all.len());
    }
}

/// The user looks at the picks and says that they are right: one undo step,
/// for one toolpath only.
#[test]
fn the_user_confirms_the_picks_as_they_are() {
    let (d, t, _) = drawing_project("confirm");
    // The large circle is wider now: nothing proves that it is the same.
    let wider = drawing(&[], &[]).replace("40\n15\n", "40\n16\n");
    std::fs::write(d.join("a.dxf"), wider).unwrap();
    let mut s = open(&d);
    assert_blocked(&mut s, &["e-g1.1.5", &t]);
    // A copy of a pick is not a new pick.
    let copy = s.duplicate_toolpath(&t, "Copy").unwrap();
    let blocked = |s: &Session, id: &str| !s.unproven_picks(id).is_empty();
    assert!(blocked(&s, &copy));
    s.confirm_picks(&t).unwrap();
    assert!(!blocked(&s, &t) && blocked(&s, &copy));
    assert_eq!(s.undo_label().as_deref(), Some("Confirm picks"));
    assert!(s.confirm_picks(&t).is_err(), "nothing left to confirm");
    s.undo();
    assert!(blocked(&s, &t));
    s.redo();
    assert_eq!(errors(&mut s), []);
    // The copy is repaired by a new pick of the same curve.
    s.apply(Edit::set_toolpath_field(&copy, CURVES, Some("[]")))
        .unwrap();
    s.apply(Edit::set_toolpath_field(&copy, CURVES, Some(BIG)))
        .unwrap();
    assert!(!blocked(&s, &copy));
    // It stays confirmed in the file.
    close(s);
    let mut s = open(&d);
    assert!(!blocked(&s, &t) && !blocked(&s, &copy));
    assert_eq!(errors(&mut s), []);
}

#[test]
fn a_pick_that_is_not_in_the_model_cannot_be_confirmed() {
    let (d, t, _) = drawing_project("not-in-model");
    let small = dxf(&[circle("Part", 20.0, 30.0, 8.0)]);
    std::fs::write(d.join("a.dxf"), small).unwrap();
    let mut s = open(&d);
    assert!(!s.unproven_picks(&t)[0].exist);
    assert!(s.confirm_picks(&t).is_err());
    assert_blocked(&mut s, &[&t]);
}

/// The orientation of a Setup counts for its toolpaths, and for those of a
/// Setup that is based on it.
#[test]
fn an_unproven_orientation_stops_the_setups_that_use_it() {
    let (mut s, d) = project("orientation", "a.step", boss(10.0, false).as_bytes());
    let top = face_of(&s, 10.0);
    let axis = format!("{{ tool_axis = {{ face = \"{top}\" }}, x_axis = \"+X\" }}");
    s.apply(Edit::set_setup_field("s1", "orientation", Some(&axis)))
        .unwrap();
    let a = s.add_toolpath("s1", ToolpathTypeId::Parallel, "A").unwrap();
    let child = s
        .add_setup(SetupKind::ThreeAxis, Some("s1"), "Child")
        .unwrap();
    let b = s
        .add_toolpath(&child, ToolpathTypeId::Parallel, "B")
        .unwrap();
    assert!(s.unproven_picks(&a).is_empty());
    close(s);
    std::fs::write(d.join("a.step"), boss(12.0, false)).unwrap();
    let mut s = open(&d);
    for t in [&a, &b] {
        let u = s.unproven_picks(t);
        assert_eq!(u.len(), 1, "{u:?}");
        assert_eq!(
            (u[0].owner.as_str(), u[0].field.as_str()),
            ("s1", "orientation")
        );
    }
    assert!(s.own_unproven_picks(&child).is_empty());
    for r in s.calculate(&Targets::All) {
        assert!(matches!(r.state, JobState::Broken), "{:?}", r.state);
    }
    assert!(post(&mut s).is_err());
    s.confirm_picks("s1").unwrap();
    assert!(s.unproven_picks(&a).is_empty() && s.unproven_picks(&b).is_empty());
}
