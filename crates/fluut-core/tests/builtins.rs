// SPDX-License-Identifier: MIT OR Apache-2.0

//! The shipped definitions as files of the user (D06 §4.1a, #226): which
//! files a start writes, which it leaves alone, and what a changed file does.

use fluut_core::builtins::{BuiltinFile, FOLDER, Kind, Originals, RECORD, SaveError, State};
use fluut_core::builtins::{Builtins, CODE_BROKEN, CODE_NEWER, CODE_UNKNOWN_FILE};
use fluut_model::DefRef;
use fluut_model::library::DefKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const CHANGED: State = State::Changed {
    newer_original: false,
};
const CHANGED_NEWER: State = State::Changed {
    newer_original: true,
};

/// An empty user folder of this test's own.
fn user(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("builtins-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn post(id: &str, word: &str) -> String {
    format!(
        "# A post.\nformat = \"fluut.post/1\"\nid = \"fluut/{id}\"\nversion = \"1.0\"\n\
         name = \"{word}\"\n"
    )
}

/// A FluutCAM `version` with the mixins `mixin/a` and `mixin/b`, whose name is `word`.
fn ships(version: &str, word: &str) -> Arc<Originals> {
    let (a, b) = (post("mixin/a", word), post("mixin/b", word));
    Arc::new(Originals::new(
        version,
        [
            (Kind::Post, "fluut/mixin/a", &*a),
            (Kind::Post, "fluut/mixin/b", &*b),
        ],
    ))
}

fn of(user: &Path, version: &str, word: &str) -> Builtins {
    Builtins::with_originals(user, ships(version, word))
}

fn path(user: &Path, name: &str) -> PathBuf {
    user.join(FOLDER).join(name)
}

fn text(user: &Path, name: &str) -> String {
    std::fs::read_to_string(path(user, name)).unwrap()
}

fn put(user: &Path, name: &str, text: &str) {
    let p = path(user, name);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn file(b: &Builtins, id: &str) -> BuiltinFile {
    b.list().into_iter().find(|f| f.id == id).unwrap()
}

fn codes(b: &Builtins) -> Vec<String> {
    b.load()
        .findings
        .iter()
        .map(|d| d.code.to_string())
        .collect()
}

const A: &str = "posts/mixin/a.post.toml";

#[test]
fn a_first_start_writes_every_definition_with_its_comments() {
    let u = user("first");
    let b = Builtins::in_user_dir(&u);
    // Before it the originals are used, and nothing is written by a look.
    assert!(b.list().iter().all(|f| f.state == State::Missing));
    assert!(!b.folder().exists());
    let all = Originals::shipped();
    let done = b.start();
    assert_eq!((done.written, done.error), (all.files().len(), None));
    for name in [
        "posts/gcode.post.toml",
        "posts/mixin/rotary-a.post.toml",
        "machines/generic-3axis-router.machine.toml",
        "tools/starter.tools.toml",
        "fonts/fluutcam-line.linefont",
    ] {
        assert!(path(&u, name).is_file(), "{name}");
    }
    for (o, f) in all.files().iter().zip(b.list()) {
        assert_eq!((f.state, &f.id), (State::Original, &o.id));
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), *o.text);
        assert_eq!(f.text(), &*o.text);
    }
    assert!(
        text(&u, "posts/gcode.post.toml").contains("\n#")
            || text(&u, "posts/gcode.post.toml").starts_with('#')
    );
    assert!(b.load().findings.is_empty());
    // The second start has nothing to do.
    let record = std::fs::metadata(path(&u, RECORD))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(b.start(), Default::default());
    let after = std::fs::metadata(path(&u, RECORD))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(record, after);
}

/// `reset(id)` and the rest name a definition by its id alone.
#[test]
fn the_ids_and_the_files_are_unique() {
    let all = Originals::shipped();
    let mut ids: Vec<&str> = all.files().iter().map(|o| o.id.as_str()).collect();
    ids.sort_unstable();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n);
    assert!(ids.iter().all(|i| i.starts_with("fluut/")));
}

#[test]
fn an_update_replaces_what_no_one_changed_and_keeps_the_rest() {
    let u = user("update");
    of(&u, "1.0.0", "one").start();
    let mine = post("mixin/a", "mine");
    put(&u, A, &mine);
    let old = of(&u, "1.0.0", "one");
    assert_eq!(file(&old, "fluut/mixin/a").state, CHANGED);
    assert!(codes(&old).is_empty());

    let new = of(&u, "1.1.0", "two");
    // Before the start of the new one, its original counts already.
    assert_eq!(file(&new, "fluut/mixin/b").text(), post("mixin/b", "two"));
    let done = new.start();
    assert_eq!((done.written, done.replaced), (0, 1));
    assert_eq!(text(&u, "posts/mixin/b.post.toml"), post("mixin/b", "two"));
    assert_eq!(text(&u, A), mine);
    let f = file(&new, "fluut/mixin/a");
    assert_eq!((f.state, f.text()), (CHANGED_NEWER, mine.as_str()));
    assert_eq!(&*f.original, post("mixin/a", "two"));
    assert_eq!(codes(&new), [CODE_NEWER]);
    // The notice stays until the user answers it.
    new.start();
    assert_eq!(file(&new, "fluut/mixin/a").state, CHANGED_NEWER);
    // An update that does not change the original says nothing.
    let u = user("update-same");
    of(&u, "1.0.0", "one").start();
    put(&u, A, &mine);
    let same = of(&u, "1.0.1", "one");
    same.start();
    assert_eq!(file(&same, "fluut/mixin/a").state, CHANGED);
}

/// A user who made the file say what the new original says has no change.
#[test]
fn a_file_that_says_what_the_new_original_says_is_not_changed() {
    let u = user("equal");
    of(&u, "1.0.0", "one").start();
    put(&u, A, &post("mixin/a", "two"));
    let new = of(&u, "1.1.0", "two");
    new.start();
    assert_eq!(file(&new, "fluut/mixin/a").state, State::Original);
    let next = of(&u, "1.2.0", "three");
    next.start();
    assert_eq!(text(&u, A), post("mixin/a", "three"));
}

#[test]
fn an_older_fluutcam_leaves_the_files_of_a_newer_one() {
    let u = user("older");
    of(&u, "2.0.0-beta.2", "new").start();
    let before = (text(&u, A), text(&u, RECORD));
    let old = of(&u, "2.0.0-beta.1", "old");
    let done = old.start();
    assert_eq!((done.written, done.replaced, done.removed), (0, 0, 0));
    assert_eq!((text(&u, A), text(&u, RECORD)), before);
    // It works, with its own originals and without a message.
    let f = file(&old, "fluut/mixin/a");
    assert_eq!(
        (f.state, f.text()),
        (State::FromNewer, &*post("mixin/a", "old"))
    );
    assert!(codes(&old).is_empty());
    // A change made from the newer original is used, and is not one from an
    // older original.
    put(&u, A, &post("mixin/a", "mine"));
    assert_eq!(file(&old, "fluut/mixin/a").state, CHANGED);
    assert!(codes(&old).is_empty());
}

#[test]
fn a_definition_that_only_one_of_two_versions_ships() {
    let u = user("dropped");
    let a = post("mixin/a", "one");
    let less = |v: &str| Arc::new(Originals::new(v, [(Kind::Post, "fluut/mixin/a", &*a)]));
    of(&u, "2.0.0", "one").start();
    // An older one that does not know `mixin/b`: no message, no change.
    let old = Builtins::with_originals(&u, less("1.0.0"));
    old.start();
    assert!(path(&u, "posts/mixin/b.post.toml").exists());
    assert!(codes(&old).is_empty());
    // A newer one that ships it no more takes it away.
    let new = Builtins::with_originals(&u, less("3.0.0"));
    assert_eq!(new.start().removed, 1);
    assert!(!path(&u, "posts/mixin/b.post.toml").exists());
    // Not one that the user changed.
    let u = user("dropped-changed");
    of(&u, "2.0.0", "one").start();
    put(&u, "posts/mixin/b.post.toml", &post("mixin/b", "mine"));
    let new = Builtins::with_originals(&u, less("3.0.0"));
    assert_eq!(new.start().removed, 0);
    assert!(path(&u, "posts/mixin/b.post.toml").exists());
    assert_eq!(codes(&new), [CODE_UNKNOWN_FILE]);
}

/// The record can be edited: a name in it never leads out of the folder.
#[test]
fn the_record_cannot_name_a_file_outside_the_folder() {
    let u = user("outside");
    of(&u, "1.0.0", "one").start();
    std::fs::write(u.join("mine.post.toml"), post("mixin/a", "one")).unwrap();
    let hash = fluut_model::hash::sha256_hex(post("mixin/a", "one").as_bytes());
    let mut r = text(&u, RECORD);
    r += &format!("\n[files.\"../mine.post.toml\"]\noriginal = \"{hash}\"\nversion = \"1.0.0\"\n");
    put(&u, RECORD, &r);
    assert_eq!(of(&u, "1.1.0", "one").start().removed, 0);
    assert!(u.join("mine.post.toml").exists());
}

#[test]
fn a_deleted_file_comes_back_at_the_next_start() {
    let u = user("deleted");
    let b = of(&u, "1.0.0", "one");
    b.start();
    std::fs::remove_file(path(&u, A)).unwrap();
    let f = file(&b, "fluut/mixin/a");
    assert_eq!(
        (f.state, f.text()),
        (State::Missing, &*post("mixin/a", "one"))
    );
    assert_eq!(b.start().written, 1);
    assert_eq!(text(&u, A), post("mixin/a", "one"));
}

/// Without its record a file is known by what it says; one that says
/// something else may come from any original.
#[test]
fn a_lost_record_keeps_changed_files() {
    let u = user("record");
    let b = of(&u, "1.0.0", "one");
    b.start();
    put(&u, A, &post("mixin/a", "mine"));
    for bad in [None, Some("not toml ["), Some("format = \"other/9\"\n")] {
        match bad {
            None => std::fs::remove_file(path(&u, RECORD)).unwrap(),
            Some(t) => put(&u, RECORD, t),
        }
        b.start();
        assert_eq!(text(&u, A), post("mixin/a", "mine"));
        assert_eq!(file(&b, "fluut/mixin/a").state, CHANGED_NEWER);
        assert_eq!(file(&b, "fluut/mixin/b").state, State::Original);
    }
}

#[test]
fn line_endings_and_a_byte_order_mark_are_no_change() {
    let u = user("crlf");
    let b = of(&u, "1.0.0", "one");
    b.start();
    put(
        &u,
        A,
        &format!("\u{feff}{}", post("mixin/a", "one").replace('\n', "\r\n")),
    );
    assert_eq!(file(&b, "fluut/mixin/a").state, State::Original);
    // Nor for an update.
    let new = of(&u, "1.1.0", "two");
    assert_eq!(new.start().replaced, 2);
    assert_eq!(text(&u, A), post("mixin/a", "two"));
    // A changed one is used with the line endings of the program.
    put(&u, A, &post("mixin/a", "mine").replace('\n', "\r\n"));
    let f = file(&new, "fluut/mixin/a");
    assert_eq!((f.state, f.text()), (CHANGED, &*post("mixin/a", "mine")));
}

#[test]
fn reset_puts_the_original_back() {
    let u = user("reset");
    of(&u, "1.0.0", "one").start();
    put(&u, A, "not even toml [");
    let b = of(&u, "1.1.0", "two");
    b.start();
    b.reset("fluut/mixin/a").unwrap();
    assert_eq!(text(&u, A), post("mixin/a", "two"));
    assert_eq!(file(&b, "fluut/mixin/a").state, State::Original);
    assert!(codes(&b).is_empty());
    let e = b.reset("fluut/none").unwrap_err();
    assert_eq!(e, SaveError::Unknown("fluut/none".into()));
}

#[test]
fn keep_mine_ends_the_notice_until_the_next_new_original() {
    let u = user("keep");
    of(&u, "1.0.0", "one").start();
    put(&u, A, &post("mixin/a", "mine"));
    let b = of(&u, "1.1.0", "two");
    b.start();
    assert_eq!(file(&b, "fluut/mixin/a").state, CHANGED_NEWER);
    b.keep_mine("fluut/mixin/a").unwrap();
    assert_eq!(file(&b, "fluut/mixin/a").state, CHANGED);
    assert_eq!(text(&u, A), post("mixin/a", "mine"));
    b.start();
    assert_eq!(file(&b, "fluut/mixin/a").state, CHANGED);
    let next = of(&u, "1.2.0", "three");
    next.start();
    assert_eq!(file(&next, "fluut/mixin/a").state, CHANGED_NEWER);
    // An older FluutCAM takes nothing back.
    next.keep_mine("fluut/mixin/a").unwrap();
    b.keep_mine("fluut/mixin/a").unwrap();
    assert_eq!(file(&next, "fluut/mixin/a").state, CHANGED);
}

#[test]
fn a_change_made_in_the_window_is_saved_and_is_a_change() {
    let u = user("save");
    // The first save of all makes the folder.
    let b = of(&u, "1.0.0", "one");
    b.save(
        "fluut/mixin/a",
        &post("mixin/a", "one"),
        &post("mixin/a", "mine"),
    )
    .unwrap();
    assert_eq!(text(&u, A), post("mixin/a", "mine"));
    assert_eq!(file(&b, "fluut/mixin/a").state, CHANGED);
    // The file moved on since the window read it.
    let e = b.save(
        "fluut/mixin/a",
        &post("mixin/a", "one"),
        &post("mixin/a", "other"),
    );
    assert_eq!(e, Err(SaveError::ChangedOutside));
    // What cannot be used is not saved, and the message has the line.
    for (bad, want) in [
        ("format = ".to_owned(), "line 1: "),
        (post("b", "mine"), "line 3: `id` is"),
        (
            post("mixin/a", "mine").replace("1.0", "2.0"),
            "line 4: `version` is 2.0",
        ),
    ] {
        let e = b
            .save("fluut/mixin/a", &post("mixin/a", "mine"), &bad)
            .unwrap_err();
        assert!(
            matches!(&e, SaveError::Invalid(m) if m.starts_with(want)),
            "{e}"
        );
    }
    assert_eq!(text(&u, A), post("mixin/a", "mine"));
    // After an update a further change does not end the notice.
    let new = of(&u, "1.1.0", "two");
    new.start();
    new.save(
        "fluut/mixin/a",
        &post("mixin/a", "mine"),
        &post("mixin/a", "more"),
    )
    .unwrap();
    assert_eq!(file(&new, "fluut/mixin/a").state, CHANGED_NEWER);
}

#[test]
fn a_file_with_an_error_is_never_replaced_by_the_original() {
    let u = user("broken");
    let b = Builtins::in_user_dir(&u);
    b.start();
    let original = text(&u, "posts/grbl.post.toml");
    let lines = original.lines().count();
    put(
        &u,
        "posts/grbl.post.toml",
        &format!("{original}\nnot toml\n"),
    );
    let l = b.load();
    let of_post = |id: &str| {
        let store = l.library.mem_store(DefKind::Post);
        fluut_post::resolve_post(&store, &DefRef::parse(id).unwrap(), None)
    };
    let e = of_post("fluut/grbl@1").unwrap_err().to_string();
    let shown = path(&u, "posts").join("grbl.post.toml");
    let at = format!("{}:{}: ", shown.display(), lines + 2);
    assert!(e.starts_with(&at), "{e}\n{at}");
    assert!(of_post("fluut/linuxcnc@1").is_ok());
    assert_eq!(l.findings.len(), 1, "{:?}", l.findings);
    assert_eq!(l.findings[0].code, CODE_BROKEN);
    assert!(l.findings[0].message.starts_with(&at));
    // A file that is not text, and a folder in its place.
    std::fs::write(&shown, [0xff, 0xfe, 0]).unwrap();
    assert_eq!(codes(&b), [CODE_BROKEN]);
    std::fs::remove_file(&shown).unwrap();
    std::fs::create_dir(&shown).unwrap();
    assert_eq!(codes(&b), [CODE_BROKEN]);
    b.start();
    assert_eq!(codes(&b), [CODE_BROKEN]);
}

/// Every kind of error in a file that can be read: with the file and line.
#[test]
fn errors_of_each_kind_name_the_line() {
    let u = user("kinds");
    let b = Builtins::in_user_dir(&u);
    b.start();
    let cases = [
        ("posts/grbl.post.toml", "id", "id = \"fluut/other\""),
        (
            "posts/grbl.post.toml",
            "format",
            "format = \"fluut.post/9\"",
        ),
        ("posts/grbl.post.toml", "version", "version = \"2.0\""),
        (
            "machines/generic-3axis-router.machine.toml",
            "homed",
            "homed = 3",
        ),
        ("tools/starter.tools.toml", "id", "id = \"fluut/other\""),
    ];
    for (name, key, new) in cases {
        let original = text(&u, name);
        let is_key = |l: &str| l.split('=').next().is_some_and(|k| k.trim() == key);
        let line = original.lines().position(is_key).unwrap();
        let mut lines: Vec<&str> = original.lines().collect();
        lines[line] = new;
        put(&u, name, &lines.join("\n"));
        let l = b.load();
        assert_eq!(l.findings.len(), 1, "{name} {new}: {:?}", l.findings);
        let m = &l.findings[0].message;
        let file_name = name.rsplit('/').next().unwrap();
        assert!(
            m.contains(&format!("{file_name}:{}: ", line + 1)),
            "{new}: {m}"
        );
        assert_eq!(l.findings[0].code, CODE_BROKEN);
        put(&u, name, &original);
    }
    // A mixin that is not there.
    let grbl = text(&u, "posts/grbl.post.toml");
    let top = "mixins = [\"fluut/mixin/none@1\"]\n";
    put(&u, "posts/grbl.post.toml", &format!("{top}{grbl}"));
    let l = b.load();
    let m = &l.findings[0].message;
    assert!(
        m.contains("grbl.post.toml:1: ") && m.contains("fluut/mixin/none"),
        "{m}"
    );
    // The font.
    put(&u, "posts/grbl.post.toml", &grbl);
    assert!(b.line_font().is_ok());
    put(&u, "fonts/fluutcam-line.linefont", "nonsense\n");
    assert_eq!(codes(&b), [CODE_BROKEN]);
    assert!(b.line_font().is_err());
}

#[test]
fn files_that_are_not_shipped_are_named_and_not_used() {
    let u = user("strays");
    let b = of(&u, "1.0.0", "one");
    b.start();
    put(&u, "posts/mine.post.toml", &post("mine", "mine"));
    put(&u, "readme.txt", "notes are no definitions");
    put(&u, "posts/mixin/.a.post.toml.1-1.tmp", "half");
    let l = b.load();
    assert_eq!(l.findings.len(), 1, "{:?}", l.findings);
    assert_eq!(l.findings[0].code, CODE_UNKNOWN_FILE);
    let m = &l.findings[0].message;
    assert!(m.contains("mine.post.toml") && m.contains("`posts`"), "{m}");
    let r = DefRef::parse("fluut/mine").unwrap();
    assert!(l.library.find(DefKind::Post, &r).is_none());
}

/// A plain file where the folder should be: no system, and no right of the
/// user that runs the test, can write there.
#[test]
fn a_folder_that_cannot_be_written_to_costs_nothing() {
    let u = user("read-only");
    std::fs::write(u.join(FOLDER), "in the way").unwrap();
    let b = Builtins::in_user_dir(&u);
    assert!(b.start().error.is_some());
    assert!(b.list().iter().all(|f| f.state == State::Missing));
    let l = b.load();
    assert!(l.findings.is_empty(), "{:?}", l.findings);
    assert_eq!(l.library, fluut_core::builtin_library());
    assert!(matches!(b.reset("fluut/grbl"), Err(SaveError::Failed(_))));
}

/// Files that cannot be replaced: the program still uses its originals, and
/// the record does not say that they were written.
#[cfg(unix)]
#[test]
fn a_read_only_folder_keeps_the_old_files_and_uses_the_new_originals() {
    use std::os::unix::fs::PermissionsExt;
    let u = user("read-only-files");
    of(&u, "1.0.0", "one").start();
    let posts = path(&u, "posts/mixin");
    let set = |mode| std::fs::set_permissions(&posts, PermissionsExt::from_mode(mode)).unwrap();
    set(0o555);
    let root = std::fs::write(posts.join("probe"), "").is_ok();
    let new = of(&u, "1.1.0", "two");
    let done = new.start();
    set(0o755);
    if root {
        return;
    }
    assert!(done.error.is_some());
    assert_eq!(text(&u, A), post("mixin/a", "one"));
    assert_eq!(file(&new, "fluut/mixin/a").text(), post("mixin/a", "two"));
    new.start();
    assert_eq!(text(&u, A), post("mixin/a", "two"));
}

/// Two versions, each in several windows, that start at the same moment:
/// the files end as those of the newer one, and no reader sees a part.
#[test]
fn many_starts_at_once_end_with_the_newest_files() {
    let u = user("race");
    for round in 0..5 {
        let _ = std::fs::remove_dir_all(u.join(FOLDER));
        let starts: Vec<_> = (0..8)
            .map(|i| {
                let (v, w) = [("1.0.0", "one"), ("1.1.0", "two")][i % 2];
                let b = of(&u, v, w);
                std::thread::spawn(move || {
                    let done = b.start();
                    assert_eq!(done.error, None);
                    for f in b.list() {
                        assert!(!f.state.is_changed(), "{f:?}");
                    }
                })
            })
            .collect();
        for s in starts {
            s.join().unwrap();
        }
        assert_eq!(text(&u, A), post("mixin/a", "two"), "round {round}");
        assert!(text(&u, RECORD).contains("1.1.0"));
        assert!(!text(&u, RECORD).contains("1.0.0"));
        let left = std::fs::read_dir(path(&u, "posts/mixin"))
            .unwrap()
            .flatten();
        let left: Vec<_> = left
            .filter(|e| e.path().extension().is_some_and(|x| x == "tmp"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }
}

/// The originals through the folder are the embedded library.
#[test]
fn an_unchanged_folder_gives_the_embedded_library() {
    let u = user("same");
    let b = Builtins::in_user_dir(&u);
    b.start();
    assert_eq!(b.load().library, fluut_core::builtin_library());
}

#[test]
fn a_folder_that_cannot_be_written_to_says_why() {
    let user = user("writable");
    let b = of(&user, "1.0.0", "one");
    b.start();
    assert_eq!(b.write_error(), None);
    // Nothing of the check stays behind.
    let names: Vec<_> = std::fs::read_dir(b.folder())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().all(|n| !n.ends_with(".tmp")), "{names:?}");

    // A file where the folder should be.
    let user = user_with_a_file_for_a_folder("not-writable");
    assert!(of(&user, "1.0.0", "one").write_error().is_some());
}

fn user_with_a_file_for_a_folder(name: &str) -> PathBuf {
    let user = user(name);
    std::fs::write(user.join(FOLDER), "a file").unwrap();
    user
}
