// SPDX-License-Identifier: MIT OR Apache-2.0

//! Showing and hiding bodies (S 08 §8.3, #61).
//!
//! Visibility is a view state (D13 §2, `DisplayOptions`): it is not saved
//! in the project and does not change machining. A hidden body is still
//! part of its Setups, its toolpaths still cut it and Simulate still checks
//! against it; the viewport just does not draw it or pick it.

use super::Selection;
use crate::scene::SetupScene;
use crate::session::Snapshot;
use std::collections::BTreeSet;

/// The ids of every body of the project, in the order of the Browser.
pub fn all(s: &Snapshot) -> Vec<String> {
    s.project
        .geometry
        .iter()
        .flat_map(|g| g.bodies.iter().map(|b| b.id.clone()))
        .collect()
}

/// The body of face `face` in Setup `setup`'s scene (or the model's).
pub fn of_face(s: &Snapshot, setup: &str, face: &str) -> Option<String> {
    let scene = s.scenes.get(setup).or(s.all_bodies.as_ref())?;
    let i = scene.faces.iter().position(|f| f == face)?;
    let b = *scene.face_body.get(i)?;
    scene.body_ids.get(b as usize).cloned()
}

/// The body of an edge.
fn of_edge(s: &Snapshot, setup: &str, edge: &str) -> Option<String> {
    let scene = s.scenes.get(setup).or(s.all_bodies.as_ref())?;
    let i = scene.edge_ids.iter().position(|e| e == edge)?;
    let b = *scene.edge_body.get(i)?;
    scene.body_ids.get(b as usize).cloned()
}

/// The body a selection stands for: a body, or the body of a face or edge.
pub fn of_selection(s: &Snapshot, sel: &Selection) -> Option<String> {
    match sel {
        Selection::Body(id) => Some(id.clone()),
        Selection::Face { setup, face } => of_face(s, setup, face),
        Selection::Edge { setup, edge } => of_edge(s, setup, edge),
        _ => None,
    }
}

/// Shows `body` if it is hidden, else hides it.
pub fn toggle(hidden: &mut BTreeSet<String>, body: &str) {
    if !hidden.remove(body) {
        hidden.insert(body.to_owned());
    }
}

/// Shows `body` alone: every other body of `all` is hidden.
pub fn isolate(hidden: &mut BTreeSet<String>, all: &[String], body: &str) {
    hidden.clear();
    hidden.extend(all.iter().filter(|b| *b != body).cloned());
}

/// Whether some body other than `body` is shown, so Isolate would hide it.
pub fn others_shown(hidden: &BTreeSet<String>, all: &[String], body: &str) -> bool {
    all.iter().any(|b| b != body && !hidden.contains(b))
}

/// What is hidden of `scene`: by face pick index, then by edge pick index.
pub fn masks(scene: &SetupScene, hidden: &BTreeSet<String>) -> (Vec<bool>, Vec<bool>) {
    let off: Vec<bool> = scene
        .body_ids
        .iter()
        .map(|id| hidden.contains(id))
        .collect();
    let of = |b: &u32| off.get(*b as usize).copied().unwrap_or(false);
    (
        scene.face_body.iter().map(of).collect(),
        scene.edge_body.iter().map(of).collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::tests::opened;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn toggle_isolate_and_show_all() {
        let all = ids(&["b-1", "b-2", "b-3"]);
        let mut hidden = BTreeSet::new();
        toggle(&mut hidden, "b-2");
        assert!(hidden.contains("b-2"));
        assert!(others_shown(&hidden, &all, "b-1"));
        toggle(&mut hidden, "b-2");
        assert!(hidden.is_empty());
        isolate(&mut hidden, &all, "b-3");
        assert_eq!(hidden, ["b-1", "b-2"].map(String::from).into());
        assert!(!others_shown(&hidden, &all, "b-3"));
        // Isolating a hidden body shows it.
        isolate(&mut hidden, &all, "b-1");
        assert_eq!(hidden, ["b-2", "b-3"].map(String::from).into());
        hidden.clear();
        assert!(!others_shown(&hidden, &ids(&["b-1"]), "b-1"));
    }

    #[test]
    fn masks_follow_the_bodies_of_faces_and_edges() {
        let mut scene = SetupScene {
            body_ids: ids(&["b-1", "b-2"]),
            face_body: vec![0, 0, 1],
            edge_body: vec![1, 0],
            ..SetupScene::default()
        };
        let hidden: BTreeSet<String> = ["b-2".to_owned()].into();
        assert_eq!(
            masks(&scene, &hidden),
            (vec![false, false, true], vec![true, false])
        );
        scene.body_ids.clear();
        assert_eq!(masks(&scene, &hidden), (vec![false; 3], vec![false; 2]));
    }

    #[test]
    fn a_face_stands_for_its_body() {
        let j = opened("block");
        let s = j.snapshot.clone().unwrap();
        let face = s.scenes["s1"].faces[3].clone();
        let sel = Selection::Face {
            setup: "s1".into(),
            face,
        };
        assert_eq!(of_selection(&s, &sel).as_deref(), Some("b-494"));
        assert_eq!(
            of_selection(&s, &Selection::Body("b-494".into())).as_deref(),
            Some("b-494")
        );
        assert_eq!(of_selection(&s, &Selection::Setup("s1".into())), None);
        assert_eq!(all(&s), ["b-494"]);
    }
}
