// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

fn ctrl(k: &str) -> Chord {
    Chord::ctrl(k)
}

#[test]
fn chords_read_back_as_written() {
    for text in ["Ctrl+Shift+S", "Del", "F2", "Ctrl+Alt+7", "S"] {
        assert_eq!(Chord::parse(text).unwrap().text_for(false), text);
    }
    assert_eq!(Chord::parse("Cmd+S"), Some(ctrl("S")));
    assert_eq!(Chord::parse("Hyper+S"), None);
    assert_eq!(Chord::parse("Ctrl+"), None);
}

#[test]
fn without_changes_the_defaults_run() {
    let k = Keymap::default();
    assert_eq!(k.chords(Command::Save), vec![ctrl("S")]);
    assert_eq!(k.chords(Command::Redo).len(), 2);
    assert_eq!(k.chords(Command::Delete), vec![Chord::plain("Delete")]);
    assert_eq!(k.chords(Command::Stock), vec![]);
    assert!(!k.any_changed());
}

#[test]
fn a_new_key_replaces_every_default_of_the_command() {
    let mut k = Keymap::default();
    k.set(Command::Redo, Some(ctrl("R"))).unwrap();
    assert_eq!(k.chords(Command::Redo), vec![ctrl("R")]);
    k.set(Command::Redo, None).unwrap();
    assert_eq!(k.chords(Command::Redo), vec![]);
    assert!(k.is_changed(Command::Redo));
    k.reset(Command::Redo).unwrap();
    assert!(!k.any_changed());
}

#[test]
fn a_key_in_use_is_refused_until_taken() {
    let mut k = Keymap::default();
    assert_eq!(
        k.set(Command::Stock, Some(ctrl("O"))),
        Err(Refused::Used {
            chord: ctrl("O"),
            by: Command::Open
        })
    );
    assert!(!k.any_changed());
    k.take(Command::Stock, ctrl("O")).unwrap();
    assert_eq!(k.chords(Command::Stock), vec![ctrl("O")]);
    assert_eq!(k.chords(Command::Open), vec![]);
    // Open cannot have it back quietly.
    assert!(k.reset(Command::Open).is_err());
    k.take_back(Command::Open);
    assert_eq!(k.chords(Command::Open), vec![ctrl("O")]);
    assert_eq!(k.chords(Command::Stock), vec![]);
}

#[test]
fn taking_one_of_two_chords_leaves_the_other() {
    let mut k = Keymap::default();
    k.take(Command::Stock, ctrl("Y")).unwrap();
    assert_eq!(k.chords(Command::Redo), vec![Chord::ctrl_shift("Z")]);
}

#[test]
fn keys_the_window_needs_are_refused() {
    let mut k = Keymap::default();
    for (chord, why) in [
        (ctrl("C"), Reserved::Clipboard),
        (ctrl("K"), Reserved::Palette),
        (ctrl("0"), Reserved::Zoom),
        (Chord::plain("Escape"), Reserved::Window),
        (Chord::plain("Enter"), Reserved::Window),
    ] {
        assert_eq!(
            k.set(Command::Stock, Some(chord)),
            Err(Refused::Reserved(why))
        );
    }
}

#[test]
fn text_fields_keep_their_keys() {
    for c in [ctrl("Z"), ctrl("A"), Chord::plain("S"), Chord::plain("F2")] {
        assert!(c.needed_by_text(), "{}", c.text_for(false));
    }
    assert!(!ctrl("S").needed_by_text());
}

#[test]
fn the_changes_go_to_the_settings_and_back() {
    let mut k = Keymap::default();
    k.set(Command::Stock, Some(ctrl("R"))).unwrap();
    k.set(Command::Save, None).unwrap();
    let stored = k.to_settings();
    assert_eq!(stored["setup.stock"], ["Ctrl+R"]);
    assert_eq!(stored["project.save"], Vec::<String>::new());
    assert_eq!(Keymap::from_settings(&stored), k);
    // What cannot be read keeps the default.
    let bad = BTreeMap::from([
        ("project.open".to_owned(), vec!["Nope+O".to_owned()]),
        ("no.such".to_owned(), vec!["Ctrl+J".to_owned()]),
    ]);
    assert_eq!(Keymap::from_settings(&bad), Keymap::default());
}

#[test]
fn a_hand_edited_override_wins_over_a_default() {
    let stored = BTreeMap::from([("setup.stock".to_owned(), vec!["Ctrl+S".to_owned()])]);
    let k = Keymap::from_settings(&stored);
    assert_eq!(k.chords(Command::Save), vec![]);
    assert_eq!(k.chords(Command::Stock), vec![ctrl("S")]);
}

#[test]
fn no_two_commands_share_a_default() {
    let mut seen = Vec::new();
    for c in Command::all() {
        for d in c.default_chords() {
            assert!(!seen.contains(&d), "{}", d.text_for(false));
            assert_eq!(d.reserved(), None);
            seen.push(d);
        }
    }
}
