// SPDX-License-Identifier: MIT OR Apache-2.0

//! The shipped definitions as files of the user folder (#226): a change of
//! one has effect in the window without a command.

use super::machines::opened_with_user;
use super::*;
use crate::jobs::PostRequest;
use fluut_core::builtins::{CODE_BROKEN, State as FileState};

const POST: &str = "built-in/posts/linuxcnc.post.toml";

/// Steps the window as if it has the focus and a watch is due each time,
/// until the snapshot satisfies `done`.
fn until(h: &mut Harness<'static, State>, done: impl Fn(&crate::session::Snapshot) -> bool) {
    for _ in 0..2000 {
        // The next check does not wait for its two seconds.
        app(h).ui.built_in.check_soon();
        h.step();
        if app(h).jobs.snapshot.as_deref().is_some_and(&done) {
            h.run_steps(3);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the snapshot did not change");
}

fn name(s: &crate::session::Snapshot) -> String {
    let e = s.post_defs.iter().find(|e| e.def.id == "fluut/linuxcnc");
    let name = e.and_then(|e| e.def.table.get("name")?.as_str());
    name.unwrap_or_default().to_owned()
}

#[test]
fn a_changed_file_counts_in_the_open_window() {
    let (mut h, _, user) = opened_with_user("built-in-watch");
    // Written when the program started.
    let file = user.join(POST);
    let original = std::fs::read_to_string(&file).unwrap();
    let before = app(&mut h).jobs.snapshot.clone().unwrap();
    assert!(!before.built_in_files.is_empty());
    let as_shipped = |f: &fluut_core::builtins::BuiltinFile| f.state == FileState::Original;
    assert!(before.built_in_files.iter().all(as_shipped));

    let old = name(&before);
    std::fs::write(&file, original.replace(&format!("\"{old}\""), "\"Mine\"")).unwrap();
    until(&mut h, |s| name(s) == "Mine");
    // The Posts window shows it, and a copy is one of the changed file.
    app(&mut h).ui.library_posts.show();
    h.run_steps(3);
    h.get_by_label("Mine");

    // An error: the message, and the post is no longer offered.
    std::fs::write(&file, "id = [\n").unwrap();
    until(&mut h, |s| s.warnings.iter().any(|d| d.code == CODE_BROKEN));
    let s = app(&mut h).jobs.snapshot.clone().unwrap();
    assert!(!s.posts.iter().any(|p| p.id == "fluut/linuxcnc"));
    assert!(s.posts.iter().any(|p| p.id == "fluut/gcode"));

    // Deleted: the original is used at once.
    std::fs::remove_file(&file).unwrap();
    until(&mut h, |s| name(s) == old);
    let s = app(&mut h).jobs.snapshot.clone().unwrap();
    assert!(s.warnings.iter().all(|d| d.code != CODE_BROKEN));
    assert_eq!(s.posts, before.posts);
}

/// A program that is made and not written yet is not written after a change
/// of its post.
#[test]
fn a_program_is_not_written_when_its_post_has_changed() {
    let (mut h, dir, user) = opened_with_user("built-in-stale");
    let jobs = &mut app(&mut h).jobs;
    jobs.post(PostRequest {
        post: Some("fluut/linuxcnc-4x@1".into()),
        output: None,
        date: "d".into(),
        time: "t".into(),
    });
    let made = jobs.wait();
    assert!(matches!(made, Some(Outcome::Programmed(_))), "{made:?}");
    let program = jobs.program.take().unwrap();
    let text = std::fs::read_to_string(user.join(POST)).unwrap();
    std::fs::write(user.join(POST), format!("{text}# mine\n")).unwrap();
    jobs.edit(crate::jobs::Edit::ReloadDefinitions);
    let out = dir.join("out.ngc");
    jobs.write_program(program, vec![out.clone()], Vec::new());
    assert_eq!(jobs.wait(), Some(Outcome::Stale));
    assert!(!out.exists());
}
