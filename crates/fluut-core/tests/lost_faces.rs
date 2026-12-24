// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parts of a model file that the importer cannot read (#189). Every
//! toolpath must stop on such a body and name it: before, the tool went
//! through the place of the missing face, and the only message was one
//! warning at the import.

use fluut_cam::geometry::BodyGeom;
use fluut_core::fluut_sim::Quiet;
use fluut_core::{JobReport, Session, SetupFrame, SimSettings, Targets};
use fluut_geom::Point3;
use fluut_model::params::{PValue, Sel};
use fluut_model::project::{DisplayUnit, GeometrySel, SetupKind};
use fluut_model::setup::resolve_setup;
use fluut_model::{Diagnostic, ToolpathTypeId};
use std::path::{Path, PathBuf};

const LOST: &str = "cam.geometry.body_incomplete";
const LOST_SIM: &str = "sim.part.body_incomplete";
const UNCHECKED: &str = "cam.geometry.face_unchecked";

/// The last face of the block, on a surface FluutCAM does not read.
const FACE: (&str, &str) = (
    "#491=PLANE('',#490);",
    "#491=OFFSET_SURFACE('',#490,0.,.F.);",
);
/// Its number in the good file.
const FACE_INDEX: u32 = 15;
const FACE_ID: &str = "f-494.lost-492";

fn sample(project: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects")
        .join(project)
}

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lost-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The text of the reference project's model with each `(from, to)` made.
fn edited(edits: &[(&str, &str)]) -> String {
    let mut text = std::fs::read_to_string(sample("block").join("block.step")).unwrap();
    for (from, to) in edits {
        assert!(text.contains(from), "{from}");
        text = text.replace(from, to);
    }
    text
}

/// The `block` project in its own folder, with the model `text`.
fn block(name: &str, text: &str) -> Session {
    let (src, d) = (sample("block"), dir(name));
    std::fs::create_dir_all(d.join("tools")).unwrap();
    for e in std::fs::read_dir(src.join("tools")).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), d.join("tools").join(e.file_name())).unwrap();
    }
    std::fs::copy(src.join("block.fluut"), d.join("block.fluut")).unwrap();
    std::fs::write(d.join("block.step"), text).unwrap();
    Session::open(&d.join("block.fluut"), &[]).unwrap()
}

/// Every job of `rep` stopped with the one error about the lost part, which
/// says each of `words`.
fn assert_stopped(what: &str, rep: &[JobReport], words: &[&str]) {
    assert!(!rep.is_empty(), "{what}");
    for r in rep {
        assert!(r.stats.is_none(), "{what}: {} was calculated", r.toolpath);
        let e: Vec<&Diagnostic> = r.diagnostics.iter().filter(|d| d.is_error()).collect();
        assert_eq!(e.len(), 1, "{what}: {e:?}");
        assert_eq!(e[0].code, LOST, "{what}: {e:?}");
        for w in words {
            assert!(e[0].message.contains(w), "{what}: {w}: {}", e[0].message);
        }
    }
}

/// The first place that `msg` gives.
fn place(msg: &str) -> Point3 {
    let (_, m) = msg.split_once(" at (").unwrap_or_else(|| panic!("{msg}"));
    let p: Vec<f64> = m
        .split_once(')')
        .unwrap()
        .0
        .split(',')
        .map(|x| x.trim().parse().unwrap())
        .collect();
    Point3::new(p[0], p[1], p[2])
}

fn coarse() -> SimSettings {
    SimSettings {
        error: 0.25,
        ..SimSettings::default()
    }
}

/// The simulation's one error about the lost part, whatever is cut.
fn sim_error(s: &mut Session) -> (Diagnostic, Option<[f64; 3]>) {
    for t in ["t1", "t2", "t3"] {
        if s.is_stale(t) {
            s.project.toolpath_mut(t).unwrap().enabled = Some(false);
        }
    }
    let r = s.simulate("s1", &coarse(), &Quiet).unwrap();
    let of = |n: &&fluut_core::SimNote| n.diagnostic.code == LOST_SIM;
    let n: Vec<_> = r.notes.iter().filter(of).collect();
    assert_eq!(n.len(), 1, "{:?}", r.diagnostics);
    assert!(n[0].diagnostic.is_error());
    assert!(r.diagnostics.contains(&n[0].diagnostic));
    (n[0].diagnostic.clone(), n[0].place)
}

#[test]
fn a_face_that_cannot_be_read_stops_every_toolpath() {
    // Where the face is, in the frame of the Setup.
    let good = block("good", &edited(&[]));
    let setup = resolve_setup(&good.project, "s1").unwrap();
    let frame = SetupFrame::new(&setup, good.store.bodies().cloned().collect()).unwrap();
    let BodyGeom::Brep(b) = &frame.geometry.bodies[0].geom else {
        panic!()
    };
    let border: Vec<Point3> = b.faces[FACE_INDEX as usize]
        .loops
        .iter()
        .flat_map(|&l| &b.loops[l as usize].coedges)
        .flat_map(|&c| b.edge_points(b.coedges[c as usize].edge, 0.01))
        .collect();

    let mut s = block("face", &edited(&[FACE]));
    let rep = s.calculate(&Targets::All);
    assert_stopped("face", &rep, &["`b-494`", FACE_ID, "OFFSET_SURFACE"]);
    let at = place(
        &rep[0]
            .diagnostics
            .iter()
            .find(|d| d.is_error())
            .unwrap()
            .message,
    );
    let off = border
        .iter()
        .map(|p| p.distance(at))
        .fold(f64::MAX, f64::min);
    assert!(off < 2e-3, "{at:?} is {off} from the edges of the face");

    // The simulation cannot see what cuts there either.
    let (d, p) = sim_error(&mut s);
    assert!(d.message.contains("`b-494`") && d.message.contains(FACE_ID));
    let p = p.unwrap();
    assert!(Point3::new(p[0], p[1], p[2]).distance(at) < 2e-3);
}

/// The import itself, and the project it makes after it is opened again.
#[test]
fn a_saved_project_still_stops() {
    let d = dir("saved");
    let file = d.join("part.step");
    std::fs::write(&file, edited(&[FACE])).unwrap();
    let path = d.join("p.fluut");
    let mut s =
        Session::new_project(&path, DisplayUnit::Mm, fluut_core::ops::MACHINE_THREE_AXIS).unwrap();
    let r = s.import_model(&file).unwrap();
    let w: Vec<_> = r.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert!(w.contains(&"model.geometry.faces_skipped"), "{w:?}");
    s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    s.add_toolpath("s1", ToolpathTypeId::Parallel, "Finish")
        .unwrap();
    assert_stopped("imported", &s.calculate(&Targets::All), &["`b-494`"]);
    s.save().unwrap();
    drop(s);

    let mut s = Session::open(&path, &[]).unwrap();
    assert!(
        s.warnings
            .iter()
            .any(|d| d.code == "model.geometry.faces_skipped"),
        "{:?}",
        s.warnings
    );
    assert_stopped("opened", &s.calculate(&Targets::All), &["`b-494`"]);
}

/// The other ways a face or a whole body can be lost.
#[test]
fn whatever_the_importer_leaves_out_stops_every_toolpath() {
    let all = "(#40,#71,#102,#124,#156,#202,#233,#257,#281,#298,#364,#400,#429,#458,#480,#492)";
    // A second solid whose shell is of a kind FluutCAM does not read.
    let more = |body: &str| format!("#9900=OPEN_THING('',{all});\n#9901={body};\nENDSEC;\nEND-ISO");
    let shell = more("MANIFOLD_SOLID_BREP('second',#9900)");
    let faceted = more("FACETED_BREP('second',#493)");
    let model = more("SHELL_BASED_SURFACE_MODEL('second',(#493,#9900))");
    let mesh = more("TESSELLATED_SOLID('second',(#9900),$)");
    let end = "ENDSEC;\nEND-ISO";
    for (what, edit, words) in [
        // The surface is not in the file.
        (
            "dangling",
            ("#491=PLANE('',#490);", ""),
            &["`b-494`", FACE_ID][..],
        ),
        // A kind of face that is not read.
        (
            "kind of face",
            ("#492=ADVANCED_FACE(", "#492=ODD_FACE("),
            &["`b-494`", FACE_ID],
        ),
        ("shell", (end, shell.as_str()), &["`b-9901`"]),
        ("body", (end, faceted.as_str()), &["`b-9901`"]),
        ("one shell of two", (end, model.as_str()), &["`b-9901`"]),
        ("tessellated", (end, mesh.as_str()), &["`b-9901`"]),
    ] {
        let mut s = block("others", &edited(&[edit]));
        let rep = s.calculate(&Targets::All);
        assert_stopped(what, &rep, words);
        let msg = &rep[0]
            .diagnostics
            .iter()
            .find(|d| d.is_error())
            .unwrap()
            .message;
        place(msg);
        sim_error(&mut s);
    }
}

/// A tessellated copy of a solid that is read loses nothing.
#[test]
fn a_tessellated_copy_of_a_body_is_not_missed() {
    let end = "ENDSEC;\nEND-ISO";
    let copy = format!("#9901=TESSELLATED_SOLID('',(),#494);\n{end}");
    let mut s = block("copy", &edited(&[(end, &copy)]));
    assert_eq!(s.store.bodies().count(), 1);
    assert!(s.calculate(&Targets::All).iter().all(|r| r.stats.is_some()));
}

/// The user can work on without the body, or without the face.
#[test]
fn a_body_or_a_face_that_is_left_out_stops_nothing() {
    let end = "ENDSEC;\nEND-ISO";
    let faceted = format!("#9901=FACETED_BREP('second',#493);\n{end}");
    let mut s = block("left-out", &edited(&[(end, &faceted)]));
    s.project.setup_mut("s1").unwrap().geometry = Some(GeometrySel {
        bodies: Some(vec!["b-494".into()]),
        ..GeometrySel::default()
    });
    assert!(s.calculate(&Targets::All).iter().all(|r| r.stats.is_some()));

    let mut s = block("excluded", &edited(&[FACE]));
    let ids: Vec<String> = s.project.setups[0]
        .toolpaths
        .iter()
        .map(|t| t.id.clone())
        .collect();
    for t in ids {
        let v = PValue::Selection(vec![Sel::Face(FACE_ID.into())]);
        let t = s.project.toolpath_mut(&t).unwrap();
        t.params.set("geometry.excluded_faces", Some(v)).unwrap();
    }
    let mut rep = s.calculate(&Targets::All);
    // The leads of the last one are kept off the whole model.
    let leads = rep.pop().unwrap();
    assert_eq!(leads.toolpath, "t3");
    assert_stopped("leads", &[leads], &[FACE_ID]);
    for r in rep {
        assert!(r.stats.is_some(), "{:?}", r.diagnostics);
        let w: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.message.contains(FACE_ID))
            .collect();
        assert_eq!(w.len(), 1, "{:?}", r.diagnostics);
        assert_eq!(w[0].code, UNCHECKED);
    }
    // The simulation has no such choice.
    sim_error(&mut s);
}

/// How big the stock is comes from the faces of its body.
#[test]
fn a_stock_body_that_is_not_whole_is_refused() {
    let end = "ENDSEC;\nEND-ISO";
    // The same solid again, as the stock. The face is lost from both.
    let two = format!("#9901=MANIFOLD_SOLID_BREP('stock',#493);\n{end}");
    let turned = "orientation = { rotary_axis = \"+X\", a_zero_toward = \"+Z\" }\n\
                  zero = { x = \"stock_left\" }\n\
                  clearance = { kind = \"cylinder\", radius = 100 }\n";
    let flat = "zero = { method = \"stock_top_corner\", corner = \"front_left\" }\n";
    for (kind, more) in [
        ("three_axis", flat),
        ("indexed", turned),
        ("rotary", turned),
    ] {
        for sound in [true, false] {
            let mut edits = vec![(end, two.as_str())];
            edits.extend((!sound).then_some(FACE));
            let d = dir("stock");
            std::fs::write(d.join("part.step"), edited(&edits)).unwrap();
            let text = format!(
                "format = \"fluut.project/1\"\nmachine = \"fluut/generic-4axis-router@1\"\n\
                 [[geometry]]\nid = \"g1\"\npath = \"part.step\"\nkind = \"step\"\n\
                 [[setup]]\nid = \"s1\"\nkind = \"{kind}\"\n\
                 geometry = {{ bodies = [\"b-494\"] }}\n\
                 stock = {{ kind = \"body\", body = \"b-9901\" }}\n{more}"
            );
            std::fs::write(d.join("p.fluut"), text).unwrap();
            let s = Session::open(&d.join("p.fluut"), &[]).unwrap();
            let r = resolve_setup(&s.project, "s1").unwrap();
            match SetupFrame::new(&r, s.store.bodies().cloned().collect()) {
                Ok(_) => assert!(sound, "{kind}"),
                Err(e) => {
                    assert!(!sound, "{kind}: {e:?}");
                    assert_eq!(e.code, "setup.stock.body_incomplete", "{kind}");
                    assert!(e.message.contains("`f-9901.lost-492`"), "{}", e.message);
                }
            }
        }
    }
}

/// A closed box as ASCII STL, twelve triangles, without the last word.
fn stl_box() -> Vec<String> {
    let p = |i: usize| {
        let c = |k: usize, v: f64| if i >> k & 1 == 1 { v } else { 0.0 };
        format!("vertex {} {} {}\n", c(0, 30.0), c(1, 20.0), c(2, 10.0))
    };
    [
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ]
    .iter()
    .map(|t: &[usize; 3]| {
        let v: String = t.iter().map(|&i| p(i)).collect();
        format!("facet normal 0 0 0\nouter loop\n{v}endloop\nendfacet\n")
    })
    .collect()
}

/// A project with the mesh `text` and one finishing toolpath over it.
fn mesh(name: &str, text: &str) -> Session {
    let d = dir(name);
    std::fs::write(d.join("part.stl"), text).unwrap();
    let mut s = Session::new_project(
        &d.join("p.fluut"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    )
    .unwrap();
    s.import_model(&d.join("part.stl")).unwrap();
    s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    s.add_toolpath("s1", ToolpathTypeId::Parallel, "Finish")
        .unwrap();
    s
}

/// Triangles that the importer drops leave a hole in a mesh, but for those
/// too small to matter.
#[test]
fn lost_triangles_stop_every_toolpath() {
    let all = stl_box();
    let solid = |t: &[String], end: &str| format!("solid t\n{}{end}", t.concat());
    let end = "endsolid t\n";
    let runs = |name: &str, text: &str| {
        let mut s = mesh(name, text);
        let r = s.calculate(&Targets::All);
        assert!(r[0].stats.is_some(), "{name}: {:?}", r[0].diagnostics);
    };
    runs("mesh", &solid(&all, end));

    // One triangle of the top with a corner that is no number.
    let mut bad = all.clone();
    bad[2] = bad[2].replacen("vertex 30 0 10", "vertex nan 0 10", 1);
    assert_ne!(bad, all);
    let mut s = mesh("mesh-nan", &solid(&bad, end));
    let rep = s.calculate(&Targets::All);
    assert_stopped("nan", &rep, &["`b-1`", "triangles from number 3 on"]);
    let msg = &rep[0]
        .diagnostics
        .iter()
        .find(|d| d.is_error())
        .unwrap()
        .message;
    place(msg);
    let r = {
        s.project.toolpath_mut("t1").unwrap().enabled = Some(false);
        s.simulate("s1", &coarse(), &Quiet).unwrap()
    };
    assert!(r.diagnostics.iter().any(|d| d.code == LOST_SIM));

    // A file that was cut off between two triangles.
    let mut s = mesh("mesh-cut", &solid(&all[..10], ""));
    assert_stopped("cut off", &s.calculate(&Targets::All), &["`b-1`"]);

    // Nothing is missing where the rest is closed.
    let mut more = all.clone();
    more.push(bad[2].clone());
    runs("mesh-more", &solid(&more, end));
    runs("mesh-no-end", &solid(&all, ""));
}
