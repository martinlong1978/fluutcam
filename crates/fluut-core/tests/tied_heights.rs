// SPDX-License-Identifier: MIT OR Apache-2.0

//! Heights tied to a face, an edge or a corner of the model (design D20 §4):
//! the height in every kind of Setup, what stops the toolpath, and what
//! becomes of the pick when the model changes. A wrong height can damage the
//! machine, so each test also says that there is none.

#[path = "../../fluut-io-craftx/tests/support/craftx.rs"]
mod craftx;
#[path = "tied/plates.rs"]
mod plates;
#[path = "../../fluut-cam/tests/support/step.rs"]
mod step;

use fluut_cam::cutter::synth::Lcg;
use fluut_cam::geometry::{BodyGeom, edge_id, face_id, vertex_id};
use fluut_core::fluut_sim::Quiet;
use fluut_core::{
    JobReport, JobState, PostOptions, Session, SetupFrame, SimSettings, Targets, builtin_library,
};
use fluut_geom::Point3;
use fluut_model::edit::Edit;
use fluut_model::library::DefKind;
use fluut_model::params::{HeightRef, HeightSpec, Num, PValue, Sel, height_toml};
use fluut_model::project::{DisplayUnit, SetupKind, Toolpath};
use fluut_model::setup::resolve_setup;
use fluut_model::{Diagnostic, ToolpathTypeId};
use plates::{File, Part, Plate};
use std::path::{Path, PathBuf};

const BOTTOM: &str = "heights.bottom";
const MISSING: &str = "model.pick.missing";
const UNPROVEN: &str = "model.pick.unproven";
const NOT_LEVEL: &str = "param.heights.pick.not_level";
const BODY: &str = "param.heights.pick.body";
const ROWS: [&str; 5] = [
    "heights.clearance",
    "heights.retract",
    "heights.feed",
    "heights.top",
    "heights.bottom",
];

const IN_ORDER: [usize; 6] = [4, 5, 0, 1, 2, 3];

/// The plate of the tests that need no other: 20 mm high, with two equal
/// pockets side by side, and a third one.
fn plate() -> Plate {
    Plate {
        top: 20.0,
        floors: [Some(12.0), Some(12.0), None, Some(6.0)],
    }
}

/// A project with the model file `file` and a Setup whose Z is that of the
/// model.
fn project(name: &str, file: &str, bytes: &[u8]) -> (Session, PathBuf) {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tied-heights-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(file), bytes).unwrap();
    let mut s = Session::new_project(
        &d.join("p.fluut"),
        DisplayUnit::Mm,
        "fluut/generic-4axis-router@1",
    )
    .unwrap();
    s.import_model(&d.join(file)).unwrap();
    s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    setup(&mut s, "zero", "{ method = \"point\", at = [0, 0, 0] }");
    setup(&mut s, "stock", "{ kind = \"block\", margin = [1, 1, 0] }");
    (s, d)
}

fn setup(s: &mut Session, key: &str, v: &str) {
    s.apply(Edit::set_setup_field("s1", key, Some(v))).unwrap();
}

fn set(s: &mut Session, t: &str, key: &str, v: &str) {
    s.apply(Edit::set_toolpath_field(t, key, Some(v))).unwrap();
}

fn tied(sel: &Sel, offset: Option<f64>) -> String {
    height_toml(
        &HeightSpec {
            reference: HeightRef::Pick(sel.clone()),
            offset: offset.map(Num::float),
        },
        None,
    )
}

/// A `face` toolpath: it cuts the whole part down to its bottom.
fn facing(s: &mut Session, name: &str) -> String {
    let t = s.add_toolpath("s1", ToolpathTypeId::Face, name).unwrap();
    set(s, &t, "passes.step_down", "20");
    t
}

fn open(d: &Path) -> Session {
    Session::open(&d.join("p.fluut"), &[]).unwrap()
}

fn close(mut s: Session) {
    s.save().unwrap();
    s.close();
}

fn bottom(s: &Session, t: &str) -> HeightSpec {
    match s.project.toolpath(t).unwrap().1.params.get(BOTTOM) {
        Some(PValue::Height(h)) => h.clone(),
        x => panic!("{x:?}"),
    }
}

fn one(s: &mut Session, t: &str) -> JobReport {
    // Those before it are in the answer too: it can need their stock.
    let r = s.calculate(&Targets::Toolpaths(vec![t.to_owned()]));
    r.into_iter().find(|r| r.toolpath == t).unwrap()
}

fn done(r: &JobReport) -> bool {
    matches!(r.state, JobState::Done { .. })
}

/// The lowest Z of the result of `t`, in the frame of the Setup.
fn lowest(s: &mut Session, t: &str) -> f64 {
    let r = one(s, t);
    assert!(done(&r), "{r:?}");
    s.result(t).unwrap().stats().bounds.min.z()
}

/// The error with `code` that stops `t`, which is also not posted and not
/// simulated.
fn stopped(s: &mut Session, t: &str, code: &str) -> Diagnostic {
    let r = one(s, t);
    assert!(!done(&r), "{t} is calculated: {r:?}");
    let of = |d: &&Diagnostic| d.code == code && d.is_error();
    let d = r.diagnostics.iter().find(of).cloned();
    let d = d.unwrap_or_else(|| panic!("no {code}: {:?}", r.diagnostics));
    let posts = builtin_library().mem_store(DefKind::Post);
    assert!(
        s.post("fluut/linuxcnc", &posts, &PostOptions::default())
            .is_err()
    );
    let sim = s.simulate("s1", &SimSettings::default(), &Quiet);
    assert!(sim.is_err() || sim.is_ok_and(|r| !r.diagnostics.is_empty()));
    d
}

/// A face, edge or corner that can be picked, and points of it in the model:
/// its ends, and many on its curves.
struct Thing {
    sel: Sel,
    points: Vec<Point3>,
}

fn things(s: &Session) -> Vec<Thing> {
    let mut out = Vec::new();
    for body in s.store.bodies() {
        let BodyGeom::Brep(b) = &body.geom else {
            continue;
        };
        let along = |i: u32| -> Vec<Point3> {
            let e = &b.edges[i as usize];
            let mut v = vec![b.vertices[e.v0 as usize].p, b.vertices[e.v1 as usize].p];
            if let Some(c) = e.curve {
                let at = |k: u32| e.range.lo + (e.range.hi - e.range.lo) * f64::from(k) / 720.0;
                v.extend((0..=720).map(|k| b.curves[c as usize].eval(at(k))));
            }
            v
        };
        let mut faces = std::collections::BTreeMap::<u32, Vec<Point3>>::new();
        for (i, f) in (0u32..).zip(&b.faces) {
            let edges = f.loops.iter().flat_map(|&l| &b.loops[l as usize].coedges);
            let points = edges.flat_map(|&c| along(b.coedges[c as usize].edge));
            faces.entry(b.pick_id(i)).or_default().extend(points);
        }
        out.extend(faces.into_iter().map(|(i, points)| Thing {
            sel: Sel::Face(face_id(&body.id, i)),
            points,
        }));
        let border = fluut_topo::region::border_edges(b);
        let edges = (0u32..).zip(border).filter(|(_, b)| *b);
        out.extend(edges.map(|(i, _)| Thing {
            sel: Sel::Edge(edge_id(&body.id, i)),
            points: along(i),
        }));
        out.extend((0u32..).zip(&b.vertices).map(|(i, v)| Thing {
            sel: Sel::Vertex(vertex_id(&body.id, b.corner_id(i))),
            points: vec![v.p],
        }));
    }
    out
}

/// The thing of a kind (`f-`, `e-` or `v-`) that belongs to `part`.
fn thing_of(s: &Session, p: &Plate, kind: &str, part: Part) -> Sel {
    let of = |t: &Thing| t.sel.id().starts_with(kind) && p.part_of(&t.points) == Some(part);
    things(s).into_iter().find(of).unwrap().sel
}

/// As the calculation finds the heights of `t`: nothing with a pick that is
/// gone or not proven.
fn z_of(s: &Session, t: &str) -> Result<f64, Vec<Diagnostic>> {
    let (_, tp) = s.project.toolpath(t).unwrap();
    let mut lost: Vec<Diagnostic> = (s.broken_picks(t).iter())
        .map(|b| b.diagnostic(&tp.name))
        .collect();
    lost.extend(s.unproven_picks(t).iter().map(|u| u.diagnostic(None)));
    if !lost.is_empty() {
        return Err(lost);
    }
    at(s, tp)
}

fn at(s: &Session, t: &Toolpath) -> Result<f64, Vec<Diagnostic>> {
    let r = resolve_setup(&s.project, "s1").unwrap();
    let f = SetupFrame::new(&r, s.store.bodies().cloned().collect()).unwrap();
    let out = s.tied_heights(&r, &f.to_work, t);
    if !out.errors.is_empty() {
        return Err(out.errors);
    }
    assert_eq!(out.z.len(), 1);
    Ok(out.z.into_values().next().unwrap())
}

#[test]
fn a_toolpath_cuts_to_the_picked_face_edge_or_corner() {
    for file in File::ALL {
        let p = plate();
        let (mut s, _) = project(
            &format!("cut-{}", file.name()),
            file.name(),
            &p.bytes(file, &IN_ORDER),
        );
        let t = facing(&mut s, "Face");
        for kind in ["f-", "e-", "v-"] {
            for (part, z) in [
                (Part::Floor(0), 12.0),
                (Part::Floor(3), 6.0),
                (Part::Bottom, 0.0),
            ] {
                let sel = thing_of(&s, &p, kind, part);
                set(&mut s, &t, BOTTOM, &tied(&sel, None));
                assert!((lowest(&mut s, &t) - z).abs() < 1e-6, "{sel:?}");
                set(&mut s, &t, BOTTOM, &tied(&sel, Some(1.5)));
                assert!((lowest(&mut s, &t) - z - 1.5).abs() < 1e-6, "{sel:?}");
            }
        }
    }
}

/// Every type of toolpath and every row: a pick that is not in the model
/// stops the toolpath and names the row, whatever else is wrong with it.
#[test]
fn no_type_of_toolpath_goes_past_a_pick_that_is_gone() {
    let p = plate();
    let (mut s, _) = project("types", "part.step", &p.bytes(File::Step, &IN_ORDER));
    let real = thing_of(&s, &p, "f-", Part::Floor(0));
    let (stem, _) = real.id().rsplit_once('.').unwrap();
    let gone = [
        Sel::Face(format!("{stem}.9999")),
        Sel::Edge(format!("{}.9999", stem.replace("f-", "e-"))),
        Sel::Vertex(format!("{}.9999", stem.replace("f-", "v-"))),
        Sel::Face("f-none.0".into()),
    ];
    let mut rows = 0;
    for ty in ToolpathTypeId::ALL {
        if ty == ToolpathTypeId::ManualNc {
            continue;
        }
        let t = s.add_toolpath("s1", ty, "Cut").unwrap();
        // What most of them need, so that the height is the only fault.
        let faces = format!("[{{ face = \"{}\" }}]", real.id());
        for key in ["geometry.drive_faces", "geometry.drive_curves"] {
            let _ = s.apply(Edit::set_toolpath_field(&t, key, Some(&faces)));
        }
        for (k, row) in ROWS.into_iter().enumerate() {
            let sel = &gone[(rows + k) % gone.len()];
            let e = Edit::set_toolpath_field(&t, row, Some(&tied(sel, Some(-1.0))));
            if s.apply(e).is_err() {
                continue;
            }
            rows += 1;
            let r = one(&mut s, &t);
            assert!(!done(&r), "{ty} {row}");
            let of = |d: &&Diagnostic| d.field.as_deref() == Some(row) && d.is_error();
            let found = r.diagnostics.iter().find(of);
            assert!(
                found.is_some_and(|d| d.code == MISSING),
                "{ty} {row}: {:?}",
                r.diagnostics
            );
            s.undo().unwrap();
        }
        s.apply(Edit::RemoveToolpath(t)).unwrap();
    }
    assert!(rows > 80, "{rows}");
}

/// A tied height and the same height as a number give the same path, for
/// every type that can cut the plate.
#[test]
fn a_tied_height_gives_the_path_of_the_same_number() {
    let p = plate();
    let (mut s, _) = project("same", "part.step", &p.bytes(File::Step, &IN_ORDER));
    let floor = thing_of(&s, &p, "f-", Part::Floor(3));
    let mid = thing_of(&s, &p, "v-", Part::Floor(0));
    let top = thing_of(&s, &p, "e-", Part::Top);
    let mut calculated = Vec::new();
    for ty in ToolpathTypeId::ALL {
        if ty == ToolpathTypeId::ManualNc || ty.as_str().starts_with("rotary") {
            continue;
        }
        let t = s.add_toolpath("s1", ty, "Cut").unwrap();
        let faces = format!("[{{ face = \"{}\" }}]", floor.id());
        for key in ["geometry.drive_faces", "geometry.drive_curves"] {
            // Its faces are walls, and this is a floor.
            if ty != ToolpathTypeId::Contour2d || key == "geometry.drive_curves" {
                let _ = s.apply(Edit::set_toolpath_field(&t, key, Some(&faces)));
            }
        }
        let mut paths = Vec::new();
        for picked in [false, true] {
            // The top of the model is at 20 and that of the stock too.
            let h = |sel: &Sel, z: f64, off: f64| {
                if picked {
                    tied(sel, Some(off))
                } else {
                    format!("{{ ref = \"stock_top\", offset = {:?} }}", z + off - 20.0)
                }
            };
            for (row, v) in [
                ("heights.clearance", h(&top, 20.0, 11.0)),
                ("heights.retract", h(&mid, 12.0, 14.0)),
                ("heights.feed", h(&floor, 6.0, 16.5)),
                ("heights.top", h(&top, 20.0, -0.5)),
                ("heights.bottom", h(&mid, 12.0, 1.25)),
            ] {
                let _ = s.apply(Edit::set_toolpath_field(&t, row, Some(&v)));
            }
            let r = one(&mut s, &t);
            let path = done(&r).then(|| s.result(&t).unwrap().passes().to_vec());
            paths.push((path, r.diagnostics));
        }
        assert_eq!(
            paths[0].0.is_some(),
            paths[1].0.is_some(),
            "{ty}: {:?}",
            paths[1].1
        );
        let (a, b) = (format!("{:?}", paths[0].0), format!("{:?}", paths[1].0));
        let at = a.bytes().zip(b.bytes()).position(|(a, b)| a != b);
        assert!(
            at.is_none(),
            "{ty}: {}\n{}",
            &a[at.unwrap().saturating_sub(200)..][..300],
            &b[at.unwrap().saturating_sub(200)..][..300]
        );
        if paths[0].0.is_some() {
            calculated.push(ty.as_str());
        }
        s.apply(Edit::RemoveToolpath(t)).unwrap();
    }
    for ty in [
        "contour_2d",
        "pocket_2d",
        "face",
        "pocket_3d",
        "parallel",
        "contour",
    ] {
        assert!(calculated.contains(&ty), "{ty}: {calculated:?}");
    }
}

#[test]
fn what_is_not_level_stops_the_toolpath_and_says_its_heights() {
    let p = plate();
    let (mut s, _) = project("slope", "part.step", &p.bytes(File::Step, &IN_ORDER));
    let t = facing(&mut s, "Face");
    let all = things(&s);
    let wall = all
        .iter()
        .find(|x| matches!(x.sel, Sel::Face(_)) && p.part_of(&x.points).is_none());
    set(&mut s, &t, BOTTOM, &tied(&wall.unwrap().sel, None));
    let d = stopped(&mut s, &t, NOT_LEVEL);
    assert_eq!(d.field.as_deref(), Some(BOTTOM));
    for part in ["Bottom", "Z 0.000", "Z 20.000"] {
        assert!(d.message.contains(part), "{part}: {}", d.message);
    }
    // Level from above is not level from the side.
    let floor = thing_of(&s, &p, "f-", Part::Floor(0));
    set(&mut s, &t, BOTTOM, &tied(&floor, None));
    assert!(done(&one(&mut s, &t)));
    setup(
        &mut s,
        "orientation",
        "{ tool_axis = \"+X\", x_axis = \"+Y\" }",
    );
    stopped(&mut s, &t, NOT_LEVEL);
}

#[test]
fn a_pick_in_a_body_that_the_setup_does_not_machine() {
    let two = |apart: f64| {
        let mut t = fluut_topo::synth::cuboid([0.0; 3], [40.0, 30.0, 10.0]);
        t.extend(fluut_topo::synth::cuboid(
            [60.0 + apart, 0.0, 0.0],
            [90.0 + apart, 30.0, 4.0],
        ));
        fluut_topo::synth::stl(&t)
    };
    let (mut s, _) = project("bodies", "part.stl", &two(0.0));
    let ids: Vec<String> = s.store.bodies().map(|b| b.id.clone()).collect();
    assert_eq!(ids.len(), 2);
    let low = things(&s).into_iter().find(|x| {
        matches!(x.sel, Sel::Face(_)) && x.points.iter().all(|p| (p.z() - 4.0).abs() < 1e-9)
    });
    let low = low.unwrap().sel;
    let t = facing(&mut s, "Face");
    set(&mut s, &t, BOTTOM, &tied(&low, None));
    assert!((lowest(&mut s, &t) - 4.0).abs() < 1e-6);
    let other = ids
        .iter()
        .find(|b| !low.id().starts_with(&format!("f-{}.", &b[2..])))
        .unwrap();
    setup(&mut s, "geometry", &format!("{{ bodies = [\"{other}\"] }}"));
    let d = stopped(&mut s, &t, BODY);
    assert_eq!(d.field.as_deref(), Some(BOTTOM));
    for part in ["Bottom", "Top", "is not in it"] {
        assert!(d.message.contains(part), "{part}: {}", d.message);
    }
    // The body that is the stock is not machined either.
    s.undo().unwrap();
    let own = ids.iter().find(|b| *b != other).unwrap();
    setup(
        &mut s,
        "stock",
        &format!("{{ kind = \"body\", body = \"{own}\" }}"),
    );
    let d = stopped(&mut s, &t, BODY);
    assert!(d.message.contains("is its stock"), "{}", d.message);
}

#[test]
fn heights_in_the_wrong_order_are_still_an_error() {
    let p = plate();
    let (mut s, _) = project("order", "part.step", &p.bytes(File::Step, &IN_ORDER));
    let t = facing(&mut s, "Face");
    let sel = thing_of(&s, &p, "f-", Part::Top);
    set(&mut s, &t, BOTTOM, &tied(&sel, Some(1.0)));
    stopped(&mut s, &t, "param.heights.order");
}

#[test]
fn a_copy_an_undo_and_a_saved_file_keep_the_height() {
    for file in File::ALL {
        let p = plate();
        let (mut s, d) = project(
            &format!("keep-{}", file.name()),
            file.name(),
            &p.bytes(file, &IN_ORDER),
        );
        let t = facing(&mut s, "Face");
        let sel = thing_of(&s, &p, "v-", Part::Floor(3));
        set(&mut s, &t, BOTTOM, &tied(&sel, Some(0.5)));
        let c = s.duplicate_toolpath(&t, "Copy").unwrap();
        let s2 = s.duplicate_setup("s1", "Other").unwrap();
        let copies = s.project.setup(&s2).unwrap().toolpaths.len();
        assert_eq!(copies, 2);
        assert_eq!(bottom(&s, &c), bottom(&s, &t));
        assert!((lowest(&mut s, &c) - 6.5).abs() < 1e-6);
        set(&mut s, &t, BOTTOM, "{ ref = \"stock_top\", offset = -3 }");
        assert!((lowest(&mut s, &t) - 17.0).abs() < 1e-6);
        s.undo().unwrap();
        assert!((lowest(&mut s, &t) - 6.5).abs() < 1e-6);
        let (project, before) = (s.project.clone(), bottom(&s, &t));
        close(s);
        let text = std::fs::read_to_string(d.join("p.fluut")).unwrap();
        // Each of the four toolpaths has its proof.
        assert_eq!(
            text.matches("field = \"heights.bottom\"").count(),
            4,
            "{text}"
        );
        let mut s = open(&d);
        assert_eq!(s.project, project);
        assert_eq!(s.warnings, []);
        assert_eq!(bottom(&s, &t), before);
        let all = s.calculate(&Targets::All);
        assert!(all.iter().all(done), "{all:?}");
        // The changed file reaches every copy.
        close(s);
        let q = Plate {
            floors: [Some(12.0), Some(12.0), None, None],
            ..p
        };
        std::fs::write(d.join(file.name()), q.bytes(file, &IN_ORDER)).unwrap();
        let mut s = open(&d);
        let all = s.calculate(&Targets::All);
        assert_eq!(all.len(), 4);
        assert!(!all.iter().any(done), "{file:?}: {all:?}");
    }
}

/// The floor goes deeper while the project is closed. Without names nobody
/// knows that it is the same floor.
#[test]
fn an_unproven_height_says_where_it_was_and_where_it_would_be() {
    let p = plate();
    let (mut s, d) = project("unproven", "part.step", &p.bytes(File::Step, &IN_ORDER));
    let t = facing(&mut s, "Face");
    let sel = thing_of(&s, &p, "f-", Part::Floor(0));
    set(&mut s, &t, BOTTOM, &tied(&sel, None));
    // The Setup stands on its top: the heights of the message are its own.
    setup(&mut s, "zero", "{ method = \"stock_top_corner\" }");
    assert!((lowest(&mut s, &t) + 8.0).abs() < 1e-6);
    close(s);
    let mut q = p.clone();
    q.floors[0] = Some(9.0);
    std::fs::write(d.join("part.step"), q.bytes(File::Step, &IN_ORDER)).unwrap();
    let mut s = open(&d);
    let e = stopped(&mut s, &t, UNPROVEN);
    for part in ["Bottom", "Face", "Z -8.000", "Z -11.000", "part.step"] {
        assert!(e.message.contains(part), "{part}: {}", e.message);
    }
    // Another offset says nothing about the face.
    set(&mut s, &t, BOTTOM, &tied(&sel, Some(1.0)));
    stopped(&mut s, &t, UNPROVEN);
    // Nor does another field, or a copy.
    set(&mut s, &t, "passes.step_down", "19");
    stopped(&mut s, &t, UNPROVEN);
    let c = s.duplicate_toolpath(&t, "Copy").unwrap();
    stopped(&mut s, &c, UNPROVEN);
    s.undo().unwrap();
    // The user looks at it and confirms.
    s.confirm_picks(&t).unwrap();
    assert!((lowest(&mut s, &t) + 10.0).abs() < 1e-6);
    s.undo().unwrap();
    stopped(&mut s, &t, UNPROVEN);
    // Or ties it again.
    let other = thing_of(&s, &q, "f-", Part::Floor(3));
    set(&mut s, &t, BOTTOM, &tied(&other, None));
    assert!((lowest(&mut s, &t) + 14.0).abs() < 1e-6);
}

#[test]
fn a_height_whose_named_face_is_gone_says_its_old_height() {
    let p = plate();
    let (mut s, d) = project("gone", "part.craftx", &p.bytes(File::Named, &IN_ORDER));
    let t = facing(&mut s, "Face");
    let sel = thing_of(&s, &p, "f-", Part::Floor(3));
    set(&mut s, &t, BOTTOM, &tied(&sel, None));
    let text = s.project.toolpath(&t).unwrap().1.params.field_toml(BOTTOM);
    assert!(
        text.as_ref().unwrap().contains("name = \"P3:floor\""),
        "{text:?}"
    );
    let q = Plate {
        floors: [Some(12.0), Some(12.0), Some(12.0), None],
        ..p
    };
    std::fs::write(
        d.join("part.craftx"),
        q.bytes(File::Named, &[5, 4, 0, 1, 2, 3]),
    )
    .unwrap();
    s.reimport("g1").unwrap();
    for again in [false, true] {
        let e = stopped(&mut s, &t, MISSING);
        for part in ["P3:floor", "Face", "Bottom", "Z 6.000"] {
            assert!(e.message.contains(part), "{again} {part}: {}", e.message);
        }
        assert_eq!(e.field.as_deref(), Some(BOTTOM));
        // The row is kept as it is.
        assert!(matches!(bottom(&s, &t).reference, HeightRef::Pick(_)));
        close(s);
        s = open(&d);
    }
}

/// An edit of the offset alone, with the name or without it, does not make
/// another face of the pick that is lost.
#[test]
fn an_edit_of_a_lost_height_leaves_it_lost() {
    let p = plate();
    let (mut s, d) = project("edit", "part.craftx", &p.bytes(File::Named, &IN_ORDER));
    let t = facing(&mut s, "Face");
    let sel = thing_of(&s, &p, "f-", Part::Floor(1));
    set(&mut s, &t, BOTTOM, &tied(&sel, None));
    let mut q = p.clone();
    q.floors[1] = None;
    std::fs::write(d.join("part.craftx"), q.bytes(File::Named, &IN_ORDER)).unwrap();
    s.reimport("g1").unwrap();
    stopped(&mut s, &t, MISSING);
    let lost = bottom(&s, &t);
    let kept = lost.pick().unwrap().clone();
    for (k, name) in [Some("P1:floor"), None].into_iter().enumerate() {
        let h = HeightSpec::tied(kept.clone(), 1.0 + k as f64);
        set(&mut s, &t, BOTTOM, &height_toml(&h, name));
        let r = one(&mut s, &t);
        assert!(!done(&r), "{name:?}: {r:?}");
        let codes: Vec<&str> = r.diagnostics.iter().map(|d| &*d.code).collect();
        assert!(
            codes.contains(&MISSING) || codes.contains(&UNPROVEN),
            "{codes:?}"
        );
        assert!(z_of(&s, &t).is_err());
    }
}

/// A pick that the user makes is proven: also when it is the number of a
/// pick that was lost or unproven. It is one undo step.
#[test]
fn a_height_picked_by_the_user_is_proven() {
    let p = plate();
    let (mut s, d) = project("pickit", "part.step", &p.bytes(File::Step, &IN_ORDER));
    let t = facing(&mut s, "Face");
    setup(&mut s, "zero", "{ method = \"stock_top_corner\" }");
    let sel = thing_of(&s, &p, "f-", Part::Floor(0));
    s.pick_height(&t, BOTTOM, &sel).unwrap();
    assert!((lowest(&mut s, &t) + 8.0).abs() < 1e-6);
    s.undo().unwrap();
    assert!(
        s.project
            .toolpath(&t)
            .unwrap()
            .1
            .params
            .get(BOTTOM)
            .is_none()
    );
    s.redo().unwrap();
    close(s);
    let mut q = p.clone();
    q.floors[0] = Some(9.0);
    std::fs::write(d.join("part.step"), q.bytes(File::Step, &IN_ORDER)).unwrap();
    let mut s = open(&d);
    stopped(&mut s, &t, UNPROVEN);
    s.pick_height(&t, BOTTOM, &sel).unwrap();
    assert!((lowest(&mut s, &t) + 11.0).abs() < 1e-6);
    s.undo().unwrap();
    stopped(&mut s, &t, UNPROVEN);
}

/// An update finds the floor again by its name: one step that says so, and
/// the height follows.
#[test]
fn a_height_follows_its_named_floor_edge_and_corner() {
    for kind in ["f-", "e-", "v-"] {
        let p = plate();
        let (mut s, d) = project(
            &format!("follow-{kind}"),
            "part.craftx",
            &p.bytes(File::Named, &IN_ORDER),
        );
        let t = facing(&mut s, "Face");
        let sel = thing_of(&s, &p, kind, Part::Floor(1));
        set(&mut s, &t, BOTTOM, &tied(&sel, Some(0.25)));
        assert!((lowest(&mut s, &t) - 12.25).abs() < 1e-6);
        let mut q = p.clone();
        q.floors[1] = Some(9.0);
        // The pocket beside it is now as deep as this one was.
        q.floors[0] = Some(12.0);
        std::fs::write(
            d.join("part.craftx"),
            q.bytes(File::Named, &[1, 0, 5, 4, 3, 2]),
        )
        .unwrap();
        let r = s.reimport("g1").unwrap();
        assert!(r.unmatched.is_empty(), "{:?}", r.unmatched);
        assert_ne!(bottom(&s, &t).pick().unwrap(), &sel);
        assert_eq!(bottom(&s, &t).offset(), 0.25);
        assert!((lowest(&mut s, &t) - 9.25).abs() < 1e-6, "{kind}");
        close(s);
        let mut s = open(&d);
        assert!((lowest(&mut s, &t) - 9.25).abs() < 1e-6);
    }
}

/// The most important test of the design. Floors move, pockets come and go,
/// the top moves, and every number of the file is another one. A tied height
/// follows its own floor exactly, or there is none: never another height.
#[test]
fn a_height_never_becomes_another_one() {
    let mut rng = Lcg(0x00d2_0242);
    for _ in 0..8 {
        rng.uniform();
    }
    let mut n = |k: usize| ((rng.uniform() * k as f64) as usize).min(k - 1);
    let (mut followed, mut refused) = (0, 0);
    for round in 0..90 {
        let file = File::ALL[round % 3];
        let closed = round % 2 == 0;
        let mut order = |same: bool| {
            let mut v = IN_ORDER.to_vec();
            for i in (1..6).rev() {
                let j = n(i + 1);
                if !same {
                    v.swap(i, j);
                }
            }
            v
        };
        let (before, after) = (order(false), order(round % 5 == 0));
        let mut deep = || [None, Some(4.0), Some(8.0), Some(8.0), Some(12.0)][n(5)];
        let p = Plate {
            top: 20.0,
            floors: [Some(8.0), Some(8.0), deep(), deep()],
        };
        let mut q = p.clone();
        for f in &mut q.floors {
            if n(2) == 0 {
                *f = [None, Some(4.0), Some(8.0), Some(12.0), Some(7.3)][n(5)];
            }
        }
        if n(4) == 0 {
            q.top = 22.0;
        }
        let (mut s, d) = project(
            &format!("never-{round}"),
            file.name(),
            &p.bytes(file, &before),
        );
        let level: Vec<(Sel, Part)> = things(&s)
            .into_iter()
            .filter_map(|x| Some((x.sel, p.part_of(&x.points)?)))
            .collect();
        // Faces are few among the edges and the corners.
        let kind = ["f-", "e-", "v-"][n(3)];
        let level: Vec<_> = level
            .iter()
            .filter(|x| x.0.id().starts_with(kind))
            .collect();
        let mut ties = Vec::new();
        for _ in 0..6 {
            let (sel, part) = level[n(level.len())];
            let t = facing(&mut s, "Face");
            set(&mut s, &t, BOTTOM, &tied(sel, None));
            assert_eq!(z_of(&s, &t), Ok(p.z(*part).unwrap()), "{file:?} {sel:?}");
            ties.push((t, sel, *part));
        }
        if closed {
            close(s);
            std::fs::write(d.join(file.name()), q.bytes(file, &after)).unwrap();
            s = open(&d);
        } else {
            std::fs::write(d.join(file.name()), q.bytes(file, &after)).unwrap();
            s.reimport("g1").unwrap();
        }
        for reopened in [false, true] {
            for (t, sel, part) in &ties {
                let told =
                    format!("round {round} {file:?} {reopened} {sel:?} {part:?}\n{p:?}\n{q:?}");
                match z_of(&s, t) {
                    Ok(z) => {
                        assert_eq!(Some(z), q.z(*part), "{told}");
                        followed += 1;
                        if z < 15.0 && !reopened {
                            assert!((lowest(&mut s, t) - z).abs() < 1e-6, "{told}");
                        }
                    }
                    Err(e) => {
                        // Only numbers changed: everything is found again.
                        assert_ne!(p, q, "{told}: {e:?}");
                        let there = q.z(*part).is_some();
                        let named = file == File::Named && !closed;
                        assert!(!(there && named && kind == "f-"), "{told}: {e:?}");
                        assert!(!done(&one(&mut s, t)), "{told}");
                        refused += 1;
                    }
                }
            }
            s.save().unwrap();
            s.close();
            s = open(&d);
        }
    }
    assert!(followed > 150 && refused > 50, "{followed} {refused}");
}

fn unit(k: usize, sign: f64) -> [f64; 3] {
    let mut v = [0.0; 3];
    v[k] = sign;
    v
}

fn axis(v: [f64; 3]) -> &'static str {
    let k = (0..3).find(|k| v[*k] != 0.0).unwrap();
    [["+X", "-X"], ["+Y", "-Y"], ["+Z", "-Z"]][k][usize::from(v[k] < 0.0)]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A plate with round holes too, so that not every edge is a line.
fn rounded() -> String {
    use step::Profile;
    let mut w = step::Writer::new([3.0, -7.0, 2.0]);
    let outer = Profile::rounded_rect(0.0, 0.0, 60.0, 40.0, 6.0);
    let hole = Profile::circle(20.0, 20.0, 8.0);
    let pocket = Profile::rounded_rect(34.0, 10.0, 52.0, 30.0, 4.0);
    w.walls(&outer, 0.0, 15.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, &[hole.clone(), pocket.clone()], 15.0, true);
    w.walls(&hole, 4.0, 15.0, false);
    w.cap(&hole, &[], 4.0, true);
    w.walls(&pocket, 9.5, 15.0, false);
    w.cap(&pocket, &[], 9.5, true);
    w.finish("rounded")
}

/// Every face, edge and corner in Setups turned six ways, indexed, scaled and
/// mirrored: the height is that of the geometry, worked out here with nothing
/// of the program but the points of the model.
#[test]
fn the_height_is_that_of_the_geometry_in_every_setup() {
    let mut rng = Lcg(0x0d20_0403);
    for _ in 0..8 {
        rng.uniform();
    }
    let p = plate();
    let parts = [
        ("step", "part.step", rounded().into_bytes()),
        ("stl", "part.stl", p.bytes(File::Mesh, &IN_ORDER)),
    ];
    for (name, file, bytes) in parts {
        let (mut s, _) = project(&format!("frames-{name}"), file, &bytes);
        let t = facing(&mut s, "Face");
        let all = things(&s);
        let (mut level, mut kinds) = (0, [0; 3]);
        for i in 0..72 {
            let mut u = || rng.uniform();
            let up = unit(i % 3, if i % 6 < 3 { 1.0 } else { -1.0 });
            let along = unit(
                (i + 1 + usize::from(u() < 0.5)) % 3,
                if u() < 0.5 { 1.0 } else { -1.0 },
            );
            let k = [1.0, 2.0, 0.5, 25.4][(u() * 3.99) as usize];
            let mirror = [u() < 0.5, u() < 0.5, u() < 0.5];
            let scale = mirror.map(|m| if m { -k } else { k });
            let indexed = i >= 36;
            setup(
                &mut s,
                "geometry",
                &format!("{{ scale = [{k}, {k}, {k}], mirror = {mirror:?} }}"),
            );
            // The row that gives Z from scaled points, and what is added.
            let z: Box<dyn Fn(Point3) -> f64> = if indexed {
                let a = [0.0, 90.0, 180.0, 270.0, 30.0, 45.0, 137.0][(u() * 6.99) as usize];
                let (sin, cos) = match a {
                    0.0 => (0.0, 1.0),
                    90.0 => (1.0, 0.0),
                    180.0 => (0.0, -1.0),
                    270.0 => (-1.0, 0.0),
                    a => libm::sincos(f64::to_radians(a)),
                };
                s.apply(Edit::Group {
                    label: "Indexed".into(),
                    edits: vec![
                        Edit::set_setup_field("s1", "kind", Some("\"indexed\"")),
                        Edit::set_setup_field(
                            "s1",
                            "orientation",
                            Some(&format!(
                                "{{ rotary_axis = \"{}\", a_zero_toward = \"{}\" }}",
                                axis(along),
                                axis(up)
                            )),
                        ),
                        Edit::set_setup_field(
                            "s1",
                            "index_angle",
                            Some(&format!("{{ mode = \"absolute\", value = {a:?} }}")),
                        ),
                        Edit::set_setup_field("s1", "zero", Some("{ x = \"stock_left\" }")),
                    ],
                })
                .unwrap();
                let y = cross(up, along);
                Box::new(move |q: Point3| {
                    let q = [q.x() * scale[0], q.y() * scale[1], q.z() * scale[2]];
                    sin * dot(y, q) + cos * dot(up, q)
                })
            } else {
                let o = [u(), u(), u()].map(|v| (v * 40.0).round());
                setup(
                    &mut s,
                    "orientation",
                    &format!(
                        "{{ tool_axis = \"{}\", x_axis = \"{}\" }}",
                        axis(up),
                        axis(along)
                    ),
                );
                setup(
                    &mut s,
                    "zero",
                    &format!("{{ method = \"point\", at = {o:?} }}"),
                );
                Box::new(move |q: Point3| {
                    let q = [q.x() - o[0], q.y() - o[1], q.z() - o[2]];
                    dot(up, [q[0] * scale[0], q[1] * scale[1], q[2] * scale[2]])
                })
            };
            let r = resolve_setup(&s.project, "s1").unwrap();
            let f = SetupFrame::new(&r, s.store.bodies().cloned().collect()).unwrap();
            let mut tp = s.project.toolpath(&t).unwrap().1.clone();
            for x in &all {
                let zs = x.points.iter().map(|q| z(*q));
                let (lo, hi) = zs.fold((f64::INFINITY, f64::NEG_INFINITY), |a, z| {
                    (a.0.min(z), a.1.max(z))
                });
                let h = HeightSpec::tied(x.sel.clone(), 0.0);
                tp.params.set(BOTTOM, Some(PValue::Height(h))).unwrap();
                let got = s.tied_heights(&r, &f.to_work, &tp);
                let told = format!("{name} {i} {:?} {lo} {hi}", x.sel);
                if hi - lo < 1e-4 {
                    assert!(got.errors.is_empty(), "{told}: {:?}", got.errors);
                    assert!((got.z[&x.sel] - hi).abs() < 1e-6, "{told}: {:?}", got.z);
                    level += 1;
                    kinds[usize::from(matches!(x.sel, Sel::Edge(_)))
                        + 2 * usize::from(matches!(x.sel, Sel::Vertex(_)))] += 1;
                } else {
                    assert!(hi - lo > 0.1, "{told}: the test part is nearly level");
                    assert!(got.z.is_empty(), "{told}: {:?}", got.z);
                    assert_eq!(got.errors[0].code, NOT_LEVEL, "{told}");
                }
            }
        }
        assert!(
            level > 2000 && kinds.iter().all(|k| *k > 50),
            "{level} {kinds:?}"
        );
    }
}
