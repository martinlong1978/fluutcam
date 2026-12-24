// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a STEP file says of the size and the place of its parts: a file
//! without a unit of length (#191), and the parts of an assembly (#190).

use fluut_core::{Session, Targets};
use fluut_geom::Point3;
use fluut_model::ToolpathTypeId;
use fluut_model::project::{DisplayUnit, SetupKind};
use std::path::{Path, PathBuf};

const NO_UNIT: &str = "model.geometry.unit_assumed";

/// The model of the reference project `block` with each `(from, to)` made.
fn edited(edits: &[(&str, &str)]) -> String {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/block/block.step");
    let mut text = std::fs::read_to_string(file).unwrap();
    for (from, to) in edits {
        assert!(text.contains(from), "{from}");
        text = text.replace(from, to);
    }
    text
}

/// A new project with the model `text`, and the codes of the import.
fn imported(name: &str, text: &str) -> (Session, Vec<String>, PathBuf) {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("places-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("part.step"), text).unwrap();
    let path = d.join("p.fluut");
    let mut s = Session::new_project(
        &path,
        DisplayUnit::Inch,
        fluut_core::ops::MACHINE_THREE_AXIS,
    )
    .unwrap();
    let r = s.import_model(&d.join("part.step")).unwrap();
    s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    let said = (r.diagnostics.iter())
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    (s, said, path)
}

#[test]
fn a_file_without_a_unit_says_which_one_is_taken() {
    let units = "GLOBAL_UNIT_ASSIGNED_CONTEXT((#9003,#9004))";
    let metre = "SI_UNIT(.MILLI.,.METRE.)";
    for (name, edit, told) in [
        ("good", None, false),
        ("no-context", Some((units, "OTHER_CONTEXT()")), true),
        (
            "no-length",
            Some((units, "GLOBAL_UNIT_ASSIGNED_CONTEXT((#9004))")),
            true,
        ),
        ("unknown", Some((metre, "SI_UNIT(.MILLI.,.CUBIT.)")), true),
    ] {
        let edits: Vec<_> = edit.into_iter().collect();
        let (mut s, said, path) = imported(name, &edited(&edits));
        let has = |all: &[String]| {
            all.iter()
                .any(|m| m.starts_with(NO_UNIT) && m.contains("millimetres"))
        };
        assert_eq!(has(&said), told, "{name}: {said:?}");
        s.save().unwrap();
        drop(s);
        let s = Session::open(&path, &[]).unwrap();
        let again: Vec<String> = (s.warnings.iter())
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect();
        assert_eq!(has(&again), told, "{name}: {again:?}");
        // At the Setup too, unless it does not use the body.
        let mut r = fluut_model::setup::resolve_setup(&s.project, "s1").unwrap();
        let notes = s.setup_notes(&r);
        assert_eq!(notes.len(), usize::from(told), "{name}: {notes:?}");
        for d in &notes {
            assert_eq!(d.code, "setup.geometry.unit_assumed");
            assert!(d.message.contains("millimetres"), "{d:?}");
        }
        r.geometry.bodies = Some(Vec::new());
        assert!(s.setup_notes(&r).is_empty(), "{name}");
    }
}

/// The part and a second one 100 mm further along X.
const TWICE: &str = "#9100=CARTESIAN_POINT('',(0.,0.,0.));\n\
    #9101=AXIS2_PLACEMENT_3D('',#9100,$,$);\n#9102=CARTESIAN_POINT('',(100.,0.,0.));\n\
    #9103=AXIS2_PLACEMENT_3D('',#9102,$,$);\n#9104=REPRESENTATION_MAP(#9101,#9001);\n\
    #9105=MAPPED_ITEM('',#9104,#9101);\n#9106=MAPPED_ITEM('',#9104,#9103);\n\
    #9107=SHAPE_REPRESENTATION('',(#9105,#9106),#9002);\nENDSEC;\nEND-ISO";

#[test]
fn both_uses_of_a_part_are_machined() {
    let (mut s, _, _) = imported("twice", &edited(&[("ENDSEC;\nEND-ISO", TWICE)]));
    assert_eq!(s.store.bodies().count(), 2);
    let r = fluut_model::setup::resolve_setup(&s.project, "s1").unwrap();
    let f = fluut_core::SetupFrame::new(&r, s.store.bodies().cloned().collect()).unwrap();
    let size = f.model.max - f.model.min;
    assert!((size.x() - 180.0).abs() < 1e-6, "{size:?}");
    let mid = Point3::new(f.model.min.x() + 140.0, 0.0, 0.0).x();
    s.add_toolpath("s1", ToolpathTypeId::Parallel, "Finish")
        .unwrap();
    let t = s.project.setup("s1").unwrap().toolpaths[0].id.clone();
    for r in s.calculate(&Targets::All) {
        let bad: Vec<_> = r.diagnostics.iter().filter(|d| d.is_error()).collect();
        assert!(bad.is_empty(), "{bad:?}");
    }
    assert!(s.result(&t).unwrap().stats().bounds.max.x() > mid);
}

/// A part that is in a file of its own has no shape here (#206).
#[test]
fn parts_in_other_files_are_named() {
    const CODE: &str = "model.geometry.parts_elsewhere";
    let use_ = |n: u32, name: &str| {
        format!(
            "#{}=PRODUCT('{name}','{name}','',());\n\
             #{}=PRODUCT_DEFINITION_FORMATION('','',#{});\n\
             #{}=PRODUCT_DEFINITION('design','',#{},$);\n\
             #{}=NEXT_ASSEMBLY_USAGE_OCCURRENCE('{n}','','',#9200,#{},$);\n",
            n,
            n + 1,
            n,
            n + 2,
            n + 1,
            n + 3,
            n + 2
        )
    };
    let whole = "#9200=PRODUCT_DEFINITION('design','',$,$);\n";
    let end = "ENDSEC;\nEND-ISO";
    let more = format!(
        "{whole}{}{}{end}",
        use_(9210, "Bolt M6"),
        use_(9220, "Plate")
    );
    let (_, said, _) = imported("elsewhere", &edited(&[(end, &more)]));
    let own: Vec<_> = said.iter().filter(|m| m.starts_with(CODE)).collect();
    assert_eq!(own.len(), 1, "{said:?}");
    for text in ["2 parts", "`Bolt M6`", "`Plate`"] {
        assert!(own[0].contains(text), "{text}: {}", own[0]);
    }
    let (_, said, _) = imported("not-elsewhere", &edited(&[]));
    assert!(!said.iter().any(|m| m.starts_with(CODE)), "{said:?}");
}
