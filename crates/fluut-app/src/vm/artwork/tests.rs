// SPDX-License-Identifier: MIT OR Apache-2.0

use super::edit::{Act, act, act_edit, entry};
use super::place::{Fit, Placing, picture};
use super::select::{Click, added, clicked, menu_on};
use super::*;
use crate::jobs::{Edit, Jobs};
use crate::session::tests::opened;
use crate::vm::tree::{self, TreeVm};
use fluut_model::project::SheetAt;
use std::collections::BTreeSet;

/// The Sheet of the sample: `a1` Part, `a2` Sign and `a3` Holes on `s1`.
fn sheet() -> Jobs {
    opened("sheet")
}

fn now(j: &Jobs) -> Arc<Snapshot> {
    j.snapshot.clone().unwrap()
}

fn whole(ids: &[&str]) -> Selection {
    let ids: BTreeSet<String> = ids.iter().map(|x| (*x).to_owned()).collect();
    ArtworkSel::several(Some("s1"), ids).into()
}

fn inside(artwork: &str, curves: &[&str]) -> Selection {
    let curves = curves.iter().map(|x| (*x).to_owned()).collect();
    ArtworkSel::curves(Some("s1"), artwork, curves).into()
}

fn send(j: &mut Jobs, e: Result<Option<Edit>, String>) -> Arc<Snapshot> {
    j.edit(e.unwrap().expect("an edit"));
    j.wait_snapshot().unwrap()
}

/// Types `text` into row `key` of the inspector of `a1`.
fn typed(j: &mut Jobs, key: &str, text: &str, keep: bool) -> Arc<Snapshot> {
    let e = entry(&now(j), ("s1", "a1"), key, text, keep);
    send(j, e)
}

fn place_of(s: &Snapshot, id: &str) -> Placed {
    s.project.setup("s1").unwrap().placed(id).unwrap().clone()
}

/// Width and height of the box of `id` as it lies.
fn room(s: &Snapshot, id: &str) -> [f64; 2] {
    let l = s.lying["s1"].iter().find(|l| l.artwork == id).unwrap();
    let b = l.bounds.unwrap();
    [b[2] - b[0], b[3] - b[1]]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (0..2).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

fn vm(s: &Snapshot, sel: &Selection) -> ArtworkVm {
    let Selection::Artwork(a) = sel else {
        panic!("{sel:?}");
    };
    ArtworkVm::new(s, a).unwrap()
}

#[test]
fn a_click_takes_the_artwork_and_a_double_click_one_curve() {
    let sheet = Selection::Setup("s1".into());
    let hit = |now: &Selection, id: &str, how| clicked(now, "s1", Some(id), how);
    let one = hit(&sheet, "a1/e-g1.1.0", Click::One);
    assert_eq!(one, whole(&["a1"]));
    // Shift adds, and takes away again.
    let two = hit(&one, "a2/e-g1.2.0", Click::Add);
    assert_eq!(two, whole(&["a1", "a2"]));
    assert_eq!(hit(&two, "a1/e-g1.1.3", Click::Add), whole(&["a2"]));
    assert_eq!(hit(&one, "a1/e-g1.1.3", Click::Add), sheet);
    // Without Shift only the one clicked.
    assert_eq!(hit(&two, "a3/e-g1.3.0", Click::One), whole(&["a3"]));

    // Inside: one curve, more with Shift.
    let curve = hit(&one, "a1/e-g1.1.3", Click::Into);
    assert_eq!(curve, inside("a1", &["e-g1.1.3"]));
    let next = hit(&curve, "a1/e-g1.1.0", Click::One);
    assert_eq!(next, inside("a1", &["e-g1.1.0"]));
    let both = hit(&next, "a1/e-g1.1.3", Click::Add);
    assert_eq!(both, inside("a1", &["e-g1.1.0", "e-g1.1.3"]));
    assert_eq!(hit(&both, "a1/e-g1.1.0", Click::Add), curve);
    // The last curve away: all of it.
    assert_eq!(hit(&curve, "a1/e-g1.1.3", Click::Add), one);
    // A click on another artwork leaves this one.
    assert_eq!(hit(&curve, "a2/e-g1.2.0", Click::One), whole(&["a2"]));
    assert_eq!(hit(&curve, "a2/e-g1.2.0", Click::Add), whole(&["a2"]));

    // Beside everything: the Sheet. With Shift nothing is lost.
    assert_eq!(clicked(&two, "s1", None, Click::One), sheet);
    assert_eq!(clicked(&two, "s1", None, Click::Add), two);
    // What is selected on another Sheet is no part of this one.
    let other: Selection = ArtworkSel::whole(Some("s2"), "a2").into();
    assert_eq!(hit(&other, "a1/e-g1.1.0", Click::Add), one);
    assert_eq!(Click::of(true, false), Click::Into);
    assert_eq!(Click::of(true, true), Click::Add);
}

#[test]
fn esc_goes_one_level_up() {
    let Selection::Artwork(a) = inside("a1", &["e-g1.1.0", "e-g1.1.3"]) else {
        unreachable!()
    };
    let up = a.up();
    assert_eq!(up, whole(&["a1"]));
    let Selection::Artwork(a) = up else {
        unreachable!()
    };
    assert_eq!(a.up(), Selection::Setup("s1".into()));
    assert_eq!(ArtworkSel::whole(None, "a1").up(), Selection::None);
}

#[test]
fn a_selection_keeps_what_is_still_there() {
    let mut j = sheet();
    let s = now(&j);
    let kept = |sel: &Selection, s: &Snapshot| match sel {
        Selection::Artwork(a) => a.kept(s),
        x => x.clone(),
    };
    for sel in [whole(&["a1", "a2"]), inside("a2", &["e-g1.2.0"])] {
        assert_eq!(kept(&sel, &s), sel);
    }
    assert_eq!(kept(&inside("a2", &["e-g1.2.999"]), &s), whole(&["a2"]));
    // Hidden, the view has no curve of it to select.
    let hide = act(&s, "s1", &["a2"], Act::Hide(true));
    let s = send(&mut j, hide);
    assert_eq!(kept(&inside("a2", &["e-g1.2.0"]), &s), whole(&["a2"]));
    j.edit(Edit::RemoveArtwork(vec!["a2".into()]));
    let s = j.wait_snapshot().unwrap();
    assert_eq!(kept(&whole(&["a1", "a2"]), &s), whole(&["a1"]));
    assert_eq!(kept(&whole(&["a2"]), &s), Selection::Setup("s1".into()));
    assert_eq!(
        kept(&inside("a2", &["e-g1.2.0"]), &s),
        Selection::Setup("s1".into())
    );
}

#[test]
fn the_browser_lists_the_artwork_of_a_sheet() {
    let mut j = sheet();
    let s = now(&j);
    let on = |s: &Snapshot, sel: &Selection| {
        let t = TreeVm::new(Some(s), None, sel);
        t.setups[0].artwork.clone().unwrap()
    };
    let rows = on(&s, &whole(&["a2"]));
    let names: Vec<_> = rows
        .iter()
        .map(|r| (r.label.as_str(), r.selected))
        .collect();
    assert_eq!(names, [("Part", false), ("Sign", true), ("Holes", false)]);
    assert!(rows.iter().all(|r| r.shown && !r.mirrored && !r.cut_unseen));
    // While one curve is selected, its artwork is not.
    assert!(!on(&s, &inside("a2", &["e-g1.2.0"]))[1].selected);

    let e = act(&s, "s1", &["a2"], Act::Hide(true));
    let s = send(&mut j, e);
    let e = act(&s, "s1", &["a2"], Act::Mirror);
    let s = send(&mut j, e);
    let r = &on(&s, &Selection::None)[1];
    assert!(!r.shown && r.mirrored && r.cut_unseen);
    assert!(r.eye.contains("Sign"), "{}", r.eye);
    // Another kind of Setup has no such list.
    let block = opened("block");
    let t = TreeVm::new(block.snapshot.as_deref(), None, &Selection::None);
    assert!(t.setups[0].artwork.is_none() && t.loose.is_empty());
}

#[test]
fn a_drawing_with_layers_has_them_as_children() {
    let mut j = sheet();
    let e = fluut_model::edit::Edit::Artwork(fluut_model::edit::ArtworkEdit::Set {
        artwork: "a1".into(),
        key: "layers".into(),
        value: None,
    });
    j.edit(Edit::Model(e));
    let s = j.wait_snapshot().unwrap();
    let parts = &rows_on(&s, "s1", &Selection::None)[0].parts;
    let names: Vec<_> = parts.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(names, ["PART", "SIGN", "HOLES"]);
    // A click on one selects its curves, and its row shows it.
    let sel: Selection = parts[2].item.clone().into();
    let parts = &rows_on(&s, "s1", &sel)[0].parts;
    assert_eq!(parts.iter().filter(|p| p.selected).count(), 1);
    assert!(parts[2].selected);
}

#[test]
fn artwork_on_no_sheet_is_under_the_model() {
    let mut j = sheet();
    let e = fluut_model::edit::Edit::Artwork(fluut_model::edit::ArtworkEdit::Unplace {
        setup: "s1".into(),
        artwork: "a3".into(),
    });
    j.edit(Edit::Model(e));
    let s = j.wait_snapshot().unwrap();
    let sel: Selection = ArtworkSel::whole(None, "a3").into();
    let t = TreeVm::new(Some(&s), None, &sel);
    assert_eq!(t.loose.len(), 1);
    assert!(t.loose[0].selected);
    let v = vm(&s, &sel);
    assert_eq!(v.subtitle, "Artwork on no Sheet");
    assert!(v.row("at.0").is_none(), "it has no place");
    assert!(tree::can_delete(&s, &sel));
    assert_eq!(tree::position(&s, &sel), None);
}

#[test]
fn names_and_the_order_of_artwork_change() {
    let mut j = sheet();
    let s = now(&j);
    let run = |j: &mut Jobs, e| {
        j.edit(Edit::Model(e));
        j.wait_snapshot().unwrap()
    };
    let order = |s: &Snapshot| -> Vec<String> {
        let on = &s.project.setups[0].artwork;
        on.iter().map(|x| x.artwork.clone()).collect()
    };
    let a2 = whole(&["a2"]);
    assert_eq!(tree::rename_edit(&a2, " "), None);
    assert_eq!(tree::name_of(&s, &a2).as_deref(), Some("Sign"));
    assert_eq!(tree::rename_edit(&whole(&["a1", "a2"]), "x"), None);
    assert_eq!(tree::rename_edit(&inside("a2", &["e-g1.2.0"]), "x"), None);
    let s = run(&mut j, tree::rename_edit(&a2, "Logo").unwrap());
    assert_eq!(name_of(&s.project, "a2"), "Logo");

    assert_eq!(tree::position(&s, &a2), Some((1, 3)));
    let s = run(&mut j, tree::step_edit(&s, &a2, true).unwrap());
    assert_eq!(order(&s), ["a2", "a1", "a3"]);
    assert_eq!(tree::step_edit(&s, &a2, true), None);
    let s = run(&mut j, tree::drop_edit(&s, &a2, &whole(&["a3"])).unwrap());
    assert_eq!(order(&s), ["a1", "a3", "a2"]);
    // Made in the worker, with the neighbour that the window saw.
    j.edit(crate::change::step(&s, &a2, true).unwrap());
    assert_eq!(order(&j.wait_snapshot().unwrap()), ["a1", "a2", "a3"]);
    assert_eq!(
        tree::drop_edit(&s, &a2, &Selection::Toolpath("t1".into())),
        None
    );
}

#[test]
fn the_inspector_says_what_it_is_and_where_it_lies() {
    let j = sheet();
    let s = now(&j);
    let v = vm(&s, &whole(&["a1"]));
    assert_eq!(
        (v.title.as_str(), v.subtitle.as_str()),
        ("Part", "Artwork on Front")
    );
    let size = s.artwork["a1"].size.unwrap();
    let value = |k: &str| v.row(k).unwrap().value.clone();
    assert_eq!(value("file"), "sheet.dxf");
    assert_eq!(value("unit"), "mm");
    assert_eq!(value("drawn"), size_text(size, DisplayUnit::Mm));
    assert_eq!(
        (value("anchor"), value("at.0"), value("turn")),
        ("centre".into(), "0".into(), "0".into())
    );
    assert_eq!(
        value("size.0"),
        num_text(size[0], FieldKind::Length, DisplayUnit::Mm)
    );
    assert_eq!(value("mirror"), "false");
    let users: Vec<_> = v
        .users
        .iter()
        .map(|u| (u.item.clone(), u.label.as_str()))
        .collect();
    let t3 = Selection::Toolpath("t3".into());
    assert_eq!(users, [(t3, "Cut out on Front: whole artwork")]);
    // Every control has a text that explains it.
    for k in [
        "anchor", "at.0", "at.1", "turn", "size.0", "size.1", KEEP, "mirror", "room",
    ] {
        assert!(v.row(k).unwrap().help.is_some(), "{k}");
    }
    let one = vm(&s, &inside("a1", &["e-g1.1.0"]));
    assert_eq!(one.subtitle, "Part, one curve (e-g1.1.0)");
    let several = whole(&["a1", "a3"]);
    let Selection::Artwork(a) = &several else {
        unreachable!()
    };
    assert_eq!(ArtworksVm::new(&s, a).names, ["Part", "Holes"]);
}

#[test]
fn typed_places_move_the_artwork_one_step_each() {
    let mut j = sheet();
    let was = place_of(&now(&j), "a1");
    let s = typed(&mut j, "at.0", "10+2.5", true);
    assert_eq!(place_of(&s, "a1").at.map(|n| n.v), [12.5, 0.0]);
    let s = typed(&mut j, "anchor", "front_left", true);
    assert_eq!(place_of(&s, "a1").anchor.as_str(), "front_left");
    let s = typed(&mut j, "turn", "90", true);
    let size = s.artwork["a1"].size.unwrap();
    assert!(near(room(&s, "a1"), [size[1], size[0]]));
    // What stays the same is no step.
    assert_eq!(
        entry(&s, ("s1", "a1"), "turn", "90", true).map(|e| {
            let Some(Edit::Change(c)) = e else { panic!() };
            c.edit(&s).unwrap()
        }),
        Ok(None)
    );
    for _ in 0..3 {
        j.undo();
        j.wait();
    }
    assert_eq!(place_of(&now(&j), "a1"), was);
    let s = now(&j);
    assert!(entry(&s, ("s1", "a1"), "turn", "a lot", true).is_err());
    assert!(entry(&s, ("s1", "a9"), "turn", "5", true).is_err());
}

/// A number is in the unit that the window shows.
#[test]
fn a_length_is_typed_in_the_unit_of_the_project() {
    let mut j = sheet();
    j.edit(Edit::Model(fluut_model::edit::Edit::SetUnits(
        "inch".into(),
    )));
    j.wait_snapshot().unwrap();
    let s = typed(&mut j, "at.1", "1", true);
    assert!((place_of(&s, "a1").at[1].v - 25.4).abs() < 1e-9);
    let s = typed(&mut j, "at.1", "2 mm", true);
    assert!((place_of(&s, "a1").at[1].v - 2.0).abs() < 1e-9);
}

#[test]
fn a_typed_size_keeps_the_proportions_or_not() {
    let mut j = sheet();
    let s = now(&j);
    let [w, h] = s.artwork["a1"].size.unwrap();
    let s = typed(&mut j, "size.0", &format!("{}", w * 2.0), true);
    assert!(near(
        edit::size(&s, &place_of(&s, "a1")).unwrap(),
        [2.0 * w, 2.0 * h]
    ));
    let p = place_of(&s, "a1");
    assert_eq!(p.scale[0], p.scale[1], "equal to the last bit");
    let s = typed(&mut j, "size.1", &format!("{h}"), false);
    assert!(near(
        edit::size(&s, &place_of(&s, "a1")).unwrap(),
        [2.0 * w, h]
    ));
    // Both by the same factor from here.
    let s = typed(&mut j, "size.1", &format!("{}", h * 3.0), true);
    assert!(near(
        edit::size(&s, &place_of(&s, "a1")).unwrap(),
        [6.0 * w, 3.0 * h]
    ));
    for bad in ["0", "-5"] {
        assert!(entry(&s, ("s1", "a1"), "size.0", bad, true).is_err());
    }
}

/// Mirrored as it is seen: a turned artwork is flipped left to right too, and
/// twice is as before.
#[test]
fn mirror_flips_what_is_seen() {
    let mut j = sheet();
    typed(&mut j, "turn", "30", true);
    let was = place_of(&now(&j), "a1");
    let e = act(&now(&j), "s1", &["a1"], Act::Mirror);
    let s = send(&mut j, e);
    let p = place_of(&s, "a1");
    assert!(p.mirror);
    assert_eq!(p.turn.v, 330.0);
    let s = typed(&mut j, "mirror", "false", true);
    assert_eq!(place_of(&s, "a1"), was);
    j.undo();
    j.wait();
    assert_eq!(place_of(&now(&j), "a1"), p, "one step");
}

#[test]
fn centre_turn_and_hide_act_on_all_in_one_step() {
    let mut j = sheet();
    typed(&mut j, "at.0", "20", true);
    typed(&mut j, "anchor", "left", true);
    let was = now(&j).project.setups.clone();
    let e = act(&now(&j), "s1", &["a1"], Act::Centre);
    let s = send(&mut j, e);
    let p = place_of(&s, "a1");
    assert_eq!((p.anchor, p.at.map(|n| n.v)), (SheetAt::Centre, [0.0; 2]));
    j.undo();
    j.wait();
    assert_eq!(now(&j).project.setups, was);
    let e = act(&now(&j), "s1", &["a1", "a2"], Act::Turn);
    let s = send(&mut j, e);
    assert_eq!(
        (place_of(&s, "a1").turn.v, place_of(&s, "a2").turn.v),
        (90.0, 90.0)
    );
    for _ in 0..3 {
        let e = act(&now(&j), "s1", &["a1", "a2"], Act::Turn);
        send(&mut j, e);
    }
    assert_eq!(now(&j).project.setups, was, "four quarters");
    let e = act(&now(&j), "s1", &["a1", "a2", "a3"], Act::Hide(true));
    let s = send(&mut j, e);
    assert!(s.scenes["s1"].edge_ids.is_empty());
}

/// The box of `id` as it lies on `s1`.
fn box_of(s: &Snapshot, id: &str) -> [f64; 4] {
    let l = s.lying["s1"].iter().find(|l| l.artwork == id).unwrap();
    l.bounds.unwrap()
}

/// `a1` and `a2` with other anchors, off the middle, and `a1` turned.
fn scattered() -> Jobs {
    let mut j = sheet();
    for (id, key, text) in [
        ("a1", "size.0", "40"),
        ("a1", "anchor", "left"),
        ("a1", "at.0", "5.3"),
        ("a1", "turn", "30"),
        ("a2", "anchor", "back_right"),
        ("a2", "at.0", "-7"),
        ("a2", "at.1", "-3.1"),
    ] {
        let e = entry(&now(&j), ("s1", id), key, text, true);
        send(&mut j, e);
    }
    j
}

/// Several go to the middle together: the box round all of them.
#[test]
fn centre_moves_several_together() {
    let mut j = scattered();
    let s = now(&j);
    let was = ["a1", "a2"].map(|id| (place_of(&s, id), box_of(&s, id)));
    let e = act(&s, "s1", &["a1", "a2"], Act::Centre);
    let s = send(&mut j, e);
    let is = ["a1", "a2"].map(|id| (place_of(&s, id), box_of(&s, id)));

    let [a, b] = [is[0].1, is[1].1];
    let middle = [0, 1].map(|i| (a[i].min(b[i]) + a[i + 2].max(b[i + 2])) / 2.0);
    assert!(near(middle, [60.0, 40.0]), "{middle:?}");
    // Both by the same way, and nothing else of their places changes.
    let way = |k: usize| [0, 1].map(|i| is[k].1[i] - was[k].1[i]);
    assert!(near(way(0), way(1)), "{:?} {:?}", way(0), way(1));
    assert!(!near(way(0), [0.0; 2]), "they were off the middle");
    for (new, old) in is.iter().zip(&was) {
        let at = new.0.at;
        assert_eq!(
            new.0,
            Placed {
                at,
                ..old.0.clone()
            }
        );
    }

    // There already: nothing to do, and no undo step.
    let ids = ["a1", "a2"].map(str::to_owned);
    assert_eq!(act_edit(&s, "s1", &ids, &Act::Centre), Ok(None));
    j.undo();
    j.wait();
    assert_eq!(place_of(&now(&j), "a1"), was[0].0);
    assert_eq!(place_of(&now(&j), "a2"), was[1].0, "one step");
}

/// Artwork without a curve, or whose file is not loaded, has no box. It stays
/// where it is, and the others go to the middle without it.
#[test]
fn centre_leaves_what_has_no_box() {
    let mut j = scattered();
    let e = entry(&now(&j), ("s1", "a3"), "at.0", "9", true);
    let s = send(&mut j, e);
    let ids = |all: &[&str]| all.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
    let centre = |s: &Snapshot, all: &[&str]| act_edit(s, "s1", &ids(all), &Act::Centre).unwrap();
    let two = centre(&s, &["a1", "a2"]);
    assert!(two.is_some());

    let mut empty = (*s).clone();
    for l in empty.lying.get_mut("s1").unwrap() {
        if l.artwork == "a3" {
            Arc::make_mut(l).bounds = None;
        }
    }
    assert_eq!(centre(&empty, &["a1", "a2", "a3"]), two);
    let mut gone = (*s).clone();
    gone.lying
        .get_mut("s1")
        .unwrap()
        .retain(|l| l.artwork != "a3");
    assert_eq!(centre(&gone, &["a1", "a2", "a3"]), two);
    gone.lying.clear();
    assert_eq!(centre(&gone, &["a1", "a2", "a3"]), None);
}

#[test]
fn different_factors_and_other_sheets_are_told() {
    let mut j = sheet();
    let s = typed(&mut j, "size.0", "50", false);
    // Whether it has arcs is the file's: the round ones are the holes.
    let e = entry(&s, ("s1", "a3"), "size.0", "50", false);
    let s = send(&mut j, e);
    let v = vm(&s, &whole(&["a3"]));
    assert!(
        v.notes.iter().any(|n| n.contains("ellipses")),
        "{:?}",
        v.notes
    );
    let e = act(&s, "s1", &["a3"], Act::Hide(true));
    let s = send(&mut j, e);
    let v = vm(&s, &whole(&["a3"]));
    assert!(
        v.notes.iter().any(|n| n.contains("still cut")),
        "{:?}",
        v.notes
    );
}

#[test]
fn rows_add_with_shift() {
    let s1 = Selection::Setup("s1".into());
    let one = added(&s1, Some("s1"), "a1");
    assert_eq!(one, whole(&["a1"]));
    let two = added(&one, Some("s1"), "a3");
    assert_eq!(two, whole(&["a1", "a3"]));
    assert_eq!(added(&one, Some("s1"), "a1"), s1);
    assert_eq!(
        added(&inside("a1", &["e-g1.1.0"]), Some("s1"), "a2"),
        whole(&["a2"])
    );
}

#[test]
fn picks_are_told_in_words() {
    let s = now(&sheet());
    let text = |x: &Sel| pick_text(&s.project, x);
    assert_eq!(text(&Sel::artwork("a2", None)), "Sign, whole artwork");
    let one = Sel::artwork("a2", Some("e-g1.2.0"));
    assert_eq!(text(&one), "Sign, one curve (e-g1.2.0)");
    let Selection::Artwork(a) = whole(&["a1", "a2"]) else {
        unreachable!()
    };
    assert_eq!(
        a.picks(),
        [Sel::artwork("a1", None), Sel::artwork("a2", None)]
    );
}

fn drawing(size: Option<[f64; 2]>, declared: Option<&'static str>) -> crate::jobs::DrawingRead {
    crate::jobs::DrawingRead {
        path: "x.dxf".into(),
        sheet: "s1".into(),
        look: Arc::new(fluut_core::artwork::import::DrawingLook {
            declared,
            needs_unit: true,
            unit: Some("mm".into()),
            size,
            lines: Vec::new(),
            shown: 1,
            hidden: 0,
            layers: Vec::new(),
            diagnostics: Vec::new(),
        }),
    }
}

#[test]
fn a_drawing_is_held_against_the_sheet_with_each_unit() {
    let j = opened("sheet");
    let s = j.snapshot.clone().unwrap();
    let new = |size, declared| Placing::new(&s, drawing(size, declared)).unwrap();
    let mut p = new(Some([60.0, 40.0]), None);
    // Without a word of the file, the unit of the project.
    assert_eq!((p.unit, p.fit()), (Some("mm"), Fit::Fits));
    assert_eq!(p.units()[4].1, "ft: 18288 × 12192 mm");
    p.unit = Some("in");
    assert_eq!(p.fit(), Fit::Larger);
    assert!(p.can_place() && p.warning().is_some());
    // The unit that the file names comes first, also a rare one.
    let p = new(Some([1000.0, 900.0]), Some("um"));
    assert_eq!((p.unit, p.fit()), (Some("um"), Fit::Tiny));
    assert_eq!(p.units().len(), 6);
    let p = new(None, None);
    assert!(!p.can_place());
    assert_eq!(p.size_text(), "No curves");

    let plain = opened("block").snapshot.clone().unwrap();
    assert!(Placing::new(&plain, drawing(None, None)).is_none());
}

#[test]
fn the_picture_has_one_scale_for_the_sheet_and_the_drawing() {
    let (sheet, art, scale) = picture(Some([200.0, 100.0]), [50.0, 50.0], 100.0, 80.0);
    assert_eq!((sheet, scale), ([0.0, 15.0, 100.0, 50.0], 2.0));
    assert_eq!(art, [37.5, 27.5, 25.0, 25.0]);
    // A larger drawing still fits the picture.
    let (sheet, art, _) = picture(Some([200.0, 100.0]), [400.0, 100.0], 100.0, 80.0);
    assert_eq!((sheet[2], art[2]), (50.0, 100.0));
}

#[test]
fn a_menu_is_for_the_selection_when_it_opens_over_it() {
    let two = whole(&["a1", "a2"]);
    assert_eq!(menu_on(&two, "s1", "a2/e-g1.2.0"), two);
    let curve = inside("a1", &["e-g1.1.3"]);
    assert_eq!(menu_on(&curve, "s1", "a1/e-g1.1.0"), curve);
    assert_eq!(menu_on(&two, "s1", "a3/e-g1.3.0"), whole(&["a3"]));
    assert_eq!(
        menu_on(&Selection::None, "s1", "a3/e-g1.3.0"),
        whole(&["a3"])
    );
}

#[test]
fn the_view_says_what_is_selected() {
    let s = now(&sheet());
    let text = |sel: Selection| match sel {
        Selection::Artwork(a) => selected_text(&s.project, &a),
        _ => String::new(),
    };
    assert_eq!(text(whole(&["a2"])), "Sign, whole artwork");
    assert_eq!(text(whole(&["a1", "a2"])), "2 artworks");
    let one = inside("a2", &["e-g1.2.0"]);
    assert_eq!(text(one), "Sign, one curve (e-g1.2.0)");
}

/// A box to the right takes what is fully inside, one to the left what it
/// touches; Shift adds.
#[test]
fn a_box_takes_artwork_or_curves() {
    use crate::plane::Map2;
    use crate::vm::artwork::select::{Swept, swept};
    let j = sheet();
    let s = now(&j);
    let scene = &s.scenes["s1"];
    let still = vec![Map2::default(); 3];
    let none = Selection::Setup("s1".into());
    let go = |now: &Selection, area, touches, add| {
        let by = Swept { area, touches, add };
        swept(now, "s1", (scene, &still), &by)
    };
    // The scene counts from the work zero, in the middle of the sheet. The
    // sign is 40 × 30 in the middle, the part 100 × 60 round it.
    let round_sign = [-25.0, -20.0, 25.0, 20.0];
    assert_eq!(go(&none, round_sign, false, false), whole(&["a2"]));
    let all = [-55.0, -35.0, 55.0, 35.0];
    assert_eq!(go(&none, all, false, false), whole(&["a1", "a2", "a3"]));
    // Over the left side of the part only.
    let side = [-55.0, -20.0, -45.0, 20.0];
    assert_eq!(go(&none, side, false, false), none);
    assert_eq!(go(&none, side, true, false), whole(&["a1"]));
    // Inside the sign, where no line is.
    let empty = [-2.0, -2.0, 2.0, 0.0];
    assert_eq!(go(&whole(&["a1"]), empty, true, false), none);
    assert_eq!(go(&whole(&["a1"]), empty, true, true), whole(&["a1"]));
    let two = go(&whole(&["a1"]), round_sign, false, true);
    assert_eq!(two, whole(&["a1", "a2"]));
    // It adds, it never takes away.
    assert_eq!(go(&two, round_sign, false, true), two);
    // Inside an artwork it takes curves.
    let was = inside("a2", &["e-g1.2.0"]);
    let bottom = [-25.0, -16.0, 25.0, -14.0];
    let one = go(&was, bottom, false, false);
    let Selection::Artwork(a) = &one else {
        panic!("{one:?}");
    };
    assert!(a.is_inside() && a.picks().len() == 1, "{one:?}");
    let Selection::Artwork(a) = go(&was, bottom, true, false) else {
        panic!();
    };
    assert_eq!(a.picks().len(), 3, "the other two end there");
    assert_eq!(go(&was, empty, true, false), whole(&["a2"]));
    // Artwork that a drag moved is where the user sees it.
    let mut maps = still.clone();
    maps[1].o = [100.0, 0.0];
    let by = Swept {
        area: [75.0, -20.0, 125.0, 20.0],
        touches: false,
        add: false,
    };
    assert_eq!(swept(&none, "s1", (scene, &maps), &by), whole(&["a2"]));
}
