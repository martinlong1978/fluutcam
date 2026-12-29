// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line differences and the commands of a built-in definition.

use super::*;

fn shown(old: &str, new: &str) -> Vec<String> {
    diff(old, new)
        .iter()
        .map(|l| {
            let n = |n: Option<usize>| n.map_or_else(|| "-".to_owned(), |n| n.to_string());
            format!("{}{} {} {}", l.kind.mark(), n(l.old), n(l.new), l.text)
        })
        .collect()
}

#[test]
fn lines_that_are_the_same_keep_both_numbers() {
    assert_eq!(shown("a\nb\n", "a\nb\n"), [" 1 1 a", " 2 2 b"]);
}

#[test]
fn a_changed_line_is_removed_and_added() {
    assert_eq!(
        shown("a\nb\nc\n", "a\nB\nc\n"),
        [" 1 1 a", "-2 - b", "+- 2 B", " 3 3 c"]
    );
}

#[test]
fn lines_added_and_taken_away_move_the_numbers() {
    assert_eq!(
        shown("a\nb\nc\nd\n", "x\na\nc\nd\ny\n"),
        ["+- 1 x", " 1 2 a", "-2 - b", " 3 3 c", " 4 4 d", "+- 5 y"]
    );
    assert_eq!(shown("", "a\n"), ["+- 1 a"]);
    assert_eq!(shown("a\n", ""), ["-1 - a"]);
}

#[test]
fn the_longest_common_part_stays() {
    let d = diff("a\nb\nc\na\nb\nb\na\n", "c\nb\na\nb\na\nc\n");
    assert_eq!(d.iter().filter(|l| l.kind == LineKind::Same).count(), 4);
    // Each file can be read from the list.
    let side = |not: LineKind| {
        let of = d.iter().filter(|l| l.kind != not);
        of.map(|l| l.text.as_str()).collect::<Vec<_>>().join("")
    };
    assert_eq!(side(LineKind::Added), "abcabba");
    assert_eq!(side(LineKind::Removed), "cbabac");
}

fn file(state: State) -> BuiltinFile {
    let mut f = Builtins::in_user_dir(&std::env::temp_dir().join("no-such-user-folder"))
        .list()
        .remove(0);
    f.state = state;
    f
}

fn enabled(f: &BuiltinFile, writable: bool) -> Vec<(BuiltInCommand, bool)> {
    commands(Some(f), writable)
}

#[test]
fn the_commands_of_a_built_in_definition_follow_its_state() {
    use BuiltInCommand::{Differences, KeepMine, Reset, ShowInFolder, TakeNew};
    let original = file(State::Original);
    assert_eq!(
        enabled(&original, true),
        [(Differences, false), (Reset, false), (ShowInFolder, true)]
    );
    let changed = file(State::Changed {
        newer_original: false,
    });
    assert_eq!(
        enabled(&changed, true),
        [(Differences, true), (Reset, true), (ShowInFolder, true)]
    );
    let newer = file(State::Changed {
        newer_original: true,
    });
    assert_eq!(
        enabled(&newer, true),
        [
            (Differences, true),
            (TakeNew, true),
            (KeepMine, true),
            (Reset, true),
            (ShowInFolder, true)
        ]
    );
    // Where nothing can be written, a file can still be looked at.
    assert_eq!(
        enabled(&newer, false),
        [
            (Differences, true),
            (TakeNew, false),
            (KeepMine, false),
            (Reset, false),
            (ShowInFolder, true)
        ]
    );
    // A definition of the user's own has its folder only.
    assert_eq!(commands(None, false), [(ShowInFolder, true)]);
}

/// What `save` refuses, and why, as a window says it (#226).
#[test]
fn a_target_refuses_what_cannot_be_used_and_what_changed_outside() {
    let user = std::env::temp_dir()
        .join("fluut-app-built-in-target")
        .join(std::process::id().to_string());
    let _ = std::fs::remove_dir_all(&user);
    let builtins = Builtins::in_user_dir(&user);
    builtins.start();
    let files = std::sync::Arc::new(builtins.list());
    let built_ins = BuiltIns::new(files, Some(&user), None);
    let id = "fluut/generic-3axis-router";
    let target = built_ins.target(id).unwrap();
    let before = target.read().unwrap();

    let bad = before.replace("version = \"1.0\"", "version = \"2.0\"");
    let Err(WriteError::Failed(why)) = target.write(&before, &bad) else {
        panic!("refused");
    };
    assert!(why.starts_with("line "), "{why}");
    assert_eq!(target.read().unwrap(), before);

    std::fs::write(target.path(), format!("{before}# theirs\n")).unwrap();
    let mine = format!("{before}# mine\n");
    assert_eq!(target.write(&before, &mine), Err(WriteError::Changed));

    let now = target.read().unwrap();
    target.write(&now, &mine).unwrap();
    assert_eq!(target.read().unwrap(), mine);
    let _ = std::fs::remove_dir_all(&user);
}

#[test]
fn without_a_folder_or_where_nothing_can_be_written_editing_is_off() {
    let off = BuiltIns::new(Default::default(), None, None);
    assert!(off.off.as_deref().unwrap().contains("no user folder"));
    assert!(off.target("fluut/starter").is_none());

    let user = std::path::Path::new("some-user-folder");
    let files = std::sync::Arc::new(Builtins::in_user_dir(user).list());
    let off = BuiltIns::new(files.clone(), Some(user), Some("denied"));
    let why = off.off.as_deref().unwrap();
    assert!(
        why.contains("cannot be written to") && why.contains("denied"),
        "{why}"
    );
    assert!(off.target("fluut/starter").is_none());
    assert!(BuiltIns::new(files, Some(user), None).off.is_none());
}
