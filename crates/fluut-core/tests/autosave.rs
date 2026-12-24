// SPDX-License-Identifier: MIT OR Apache-2.0

//! Autosave and crash recovery (issue #65): the journal follows the
//! project file, a session that is killed mid-edit is recovered, and a
//! closed one leaves nothing behind.

use fluut_core::{OpenOptions, Session};
use fluut_model::edit::Edit;
use fluut_model::journal::journal_path;
use fluut_model::project::{DisplayUnit, SetupKind};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("autosave-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn journalled() -> OpenOptions {
    OpenOptions {
        journal: true,
        recover: true,
        ..OpenOptions::default()
    }
}

/// A saved new project with its journal on, as the window starts one.
fn started(path: &Path) -> Session {
    let mut s =
        Session::new_project(path, DisplayUnit::Mm, fluut_core::ops::MACHINE_THREE_AXIS).unwrap();
    s.start_journal().unwrap();
    s
}

/// The edits every test makes: one Setup, a name, a material.
fn edit(s: &mut Session) {
    let id = s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    s.apply(Edit::SetName("Crashed".into())).unwrap();
    s.apply(Edit::set_setup_field(&id, "material", Some("\"Oak\"")))
        .unwrap();
}

#[test]
fn a_new_project_that_was_never_saved_again_is_recovered() {
    let path = dir("never-saved").join("fresh.fluut");
    let mut s = started(&path);
    assert_eq!(Session::pending_recovery(&path), None);
    edit(&mut s);
    // Crash.
    drop(s);
    assert!(journal_path(&path).is_file());
    assert_eq!(Session::pending_recovery(&path), Some(3));
    let r = Session::open_with(&path, &journalled()).unwrap();
    assert_eq!(r.project.name, "Crashed");
    assert_eq!(r.project.setups[0].material.as_deref(), Some("Oak"));
    assert!(r.is_dirty());
    assert!(
        r.warnings
            .iter()
            .any(|w| w.code == "model.journal.recovered")
    );
}

#[test]
fn starting_the_journal_twice_changes_nothing() {
    let path = dir("twice").join("p.fluut");
    let mut s = started(&path);
    edit(&mut s);
    s.start_journal().unwrap();
    drop(s);
    assert_eq!(Session::pending_recovery(&path), Some(3));
}

#[test]
fn save_clears_the_journal() {
    let path = dir("save").join("p.fluut");
    let mut s = started(&path);
    edit(&mut s);
    s.save().unwrap();
    assert_eq!(Session::pending_recovery(&path), None);
    // The journal goes on after the save.
    s.apply(Edit::SetName("After".into())).unwrap();
    assert_eq!(Session::pending_recovery(&path), Some(1));
}

#[test]
fn closing_removes_the_journal_and_a_crash_does_not() {
    let path = dir("close").join("p.fluut");
    let mut s = started(&path);
    edit(&mut s);
    s.close();
    assert!(!journal_path(&path).exists());
    assert_eq!(Session::pending_recovery(&path), None);
    // The file is as saved.
    let o = Session::open(&path, &[]).unwrap();
    assert!(o.project.setups.is_empty());
}

#[test]
fn save_as_moves_the_journal_with_the_project() {
    let d = dir("save-as");
    let old = d.join("a").join("p.fluut");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    let new = d.join("b").join("q.fluut");
    let mut s = started(&old);
    edit(&mut s);
    s.save_as(&new).unwrap();
    // Nothing is left for the old file; the new one starts empty.
    assert!(!journal_path(&old).exists());
    assert!(journal_path(&new).is_file());
    assert_eq!(Session::pending_recovery(&new), None);
    s.apply(Edit::SetName("Moved".into())).unwrap();
    drop(s);
    assert_eq!(Session::pending_recovery(&new), Some(1));
    let r = Session::open_with(&new, &journalled()).unwrap();
    assert_eq!(r.project.name, "Moved");
    assert_eq!(r.project.setups.len(), 1);
}

#[test]
fn discarding_a_recovery_opens_the_file_as_saved() {
    let path = dir("discard").join("p.fluut");
    let mut s = started(&path);
    edit(&mut s);
    drop(s);
    assert_eq!(Session::pending_recovery(&path), Some(3));
    Session::discard_recovery(&path).unwrap();
    assert_eq!(Session::pending_recovery(&path), None);
    let r = Session::open_with(&path, &journalled()).unwrap();
    assert!(r.project.setups.is_empty());
    assert!(!r.is_dirty());
}

#[test]
fn a_journal_for_another_version_of_the_file_is_not_offered() {
    let path = dir("other-file").join("p.fluut");
    let mut s = started(&path);
    edit(&mut s);
    drop(s);
    // The file changed behind the journal's back.
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}\n# edited\n")).unwrap();
    assert_eq!(Session::pending_recovery(&path), None);
}

#[test]
fn the_journal_syncs_at_most_once_a_second() {
    let path = dir("sync").join("p.fluut");
    let mut s = started(&path);
    edit(&mut s);
    assert!(s.sync_journal(10_000).unwrap());
    s.apply(Edit::SetName("A".into())).unwrap();
    assert!(s.sync_journal(20_000).unwrap());
    // Nothing new to write.
    assert!(!s.sync_journal(30_000).unwrap());
    s.apply(Edit::SetName("B".into())).unwrap();
    assert!(!s.sync_journal(20_500).unwrap());
    assert!(s.sync_journal(21_100).unwrap());
}

/// The child half of the kill test: edits, says so, then waits to be
/// killed. Without the variable it is a test that passes at once.
#[test]
fn killed_child() {
    let Ok(path) = std::env::var("FLUUT_AUTOSAVE_CHILD") else {
        return;
    };
    let mut s = started(Path::new(&path));
    edit(&mut s);
    // A real session syncs on its worker; the kill below does not need it.
    println!("EDITED");
    std::thread::sleep(std::time::Duration::from_secs(120));
}

#[test]
fn a_session_killed_mid_edit_is_recovered() {
    let path = dir("killed").join("p.fluut");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["killed_child", "--exact", "--nocapture", "--test-threads=1"])
        .env("FLUUT_AUTOSAVE_CHILD", &path)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let out = BufReader::new(child.stdout.take().unwrap());
    let mut seen = false;
    for line in out.lines() {
        if line.unwrap().contains("EDITED") {
            seen = true;
            break;
        }
    }
    assert!(seen, "the child never reported its edits");
    // The crash: no Drop, no save, no goodbye.
    child.kill().unwrap();
    child.wait().unwrap();

    assert_eq!(Session::pending_recovery(&path), Some(3));
    let r = Session::open_with(&path, &journalled()).unwrap();
    assert_eq!(r.project.name, "Crashed");
    assert_eq!(r.project.setups.len(), 1);
    assert_eq!(r.project.setups[0].material.as_deref(), Some("Oak"));
    assert!(r.is_dirty());
}

/// The cost of journalling: the time of one typical edit with the journal
/// off and on, on the `block` sample project. Run with
/// `cargo test --release -p fluut-core --test autosave -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn the_cost_of_journalling_an_edit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/block");
    let d = dir("cost");
    for f in ["block.fluut", "block.step"] {
        std::fs::copy(root.join(f), d.join(f)).unwrap();
    }
    std::fs::create_dir_all(d.join("tools")).unwrap();
    std::fs::copy(root.join("tools/shop.toml"), d.join("tools/shop.toml")).unwrap();
    let path = d.join("block.fluut");
    let run = |journal: bool| {
        let opts = OpenOptions {
            journal,
            ..OpenOptions::default()
        };
        let mut s = Session::open_with(&path, &opts).unwrap();
        let n = 2000;
        let t = std::time::Instant::now();
        for i in 0..n {
            let feed = (1000 + i).to_string();
            s.apply(Edit::set_toolpath_field(
                "t1",
                "tool_params.feed.cut",
                Some(&feed),
            ))
            .unwrap();
            // What the window's worker does after every request.
            let _ = s.sync_journal(i as u64 * 100);
        }
        let per = t.elapsed() / n as u32;
        s.close();
        per
    };
    let off = run(false);
    let on = run(true);
    println!(
        "edit without journal {off:?}, with journal {on:?}, added {:?}",
        on.saturating_sub(off)
    );
}

#[test]
fn a_recovered_import_has_its_model_loaded() {
    let d = dir("import");
    let path = d.join("p.fluut");
    let step =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../fluut-cli/tests/projects/boss/boss.step");
    let mut s = started(&path);
    s.import_model(&step).unwrap();
    let want = s.store.sources().count();
    assert_eq!(want, 1);
    drop(s);
    assert!(Session::pending_recovery(&path).is_some());
    let r = Session::open_with(&path, &journalled()).unwrap();
    assert_eq!(r.project.geometry.len(), 1);
    assert_eq!(r.store.sources().count(), want, "{:?}", r.warnings);
    // The recovered import can be undone like any other.
    let mut r = r;
    r.undo().unwrap();
    assert!(r.project.geometry.is_empty());
}

/// Edits that waited for a calculation when the crash came (#154) are made
/// after the others, as new edits: what cannot be made is left out.
#[test]
fn edits_that_waited_are_recovered_after_the_others() {
    let path = dir("waiting").join("p.fluut");
    let mut s = started(&path);
    edit(&mut s);
    let w = s.waiting_edits().unwrap();
    let id = s.project.setups[0].id.clone();
    let ash = Edit::set_setup_field(&id, "material", Some("\"Ash\""));
    w.add(1, &ash).unwrap();
    w.add(2, &Edit::SetPost(Some("no/such@1".into()))).unwrap();
    w.add(3, &Edit::SetName("Waited".into())).unwrap();
    drop(s);
    assert_eq!(Session::pending_recovery(&path), Some(6));
    let r = Session::open_with(&path, &journalled()).unwrap();
    assert_eq!(r.project.name, "Waited");
    assert_eq!(r.project.setups[0].material.as_deref(), Some("Ash"));
    assert_eq!(r.project.post, None);
    let said = |w: &fluut_model::Diagnostic| w.message.contains("recovered 5 of 6");
    assert!(r.warnings.iter().any(said), "{:?}", r.warnings);
    // They are in the new journal: a second crash keeps them.
    drop(r);
    assert_eq!(Session::pending_recovery(&path), Some(5));
}
