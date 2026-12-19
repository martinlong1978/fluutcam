// SPDX-License-Identifier: MIT OR Apache-2.0

//! Post warnings in the window (issue #78): after a post whose fallbacks
//! changed what the machine does, a window lists one row per kind, and each
//! row opens to show where it happened.

use super::*;

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// `block` in a temporary folder with a post that writes no arcs.
fn block_without_arcs(name: &str) -> PathBuf {
    let d = temp(name);
    copy_dir(project("block").parent().unwrap(), &d);
    std::fs::create_dir_all(d.join("posts")).unwrap();
    std::fs::write(
        d.join("posts/no-arcs.post.toml"),
        "format = 'fluut.post/1'\nid = 'user/no-arcs'\nversion = '1.0'\n\
         extends = 'fluut/linuxcnc@1'\n[arcs]\nenabled = false\n",
    )
    .unwrap();
    d
}

fn post_with(h: &mut Harness<'static, State>, post: &str, out: PathBuf) {
    app(h).ui.clock = fixed_clock;
    app(h).ui.post_id = post.into();
    stage(h, "POST");
    scripted(h).answer(DialogKind::PostOutput, out);
    h.get_by_label("Post").click();
    settle(h);
    h.run_steps(2);
}

fn label_starting(h: &Harness<'static, State>, start: &str) -> Option<String> {
    // A plain label keeps its text in `value` (AccessKit's `Role::Label`).
    let text = |n: &egui_kittest::kittest::AccessKitNode<'_>| n.label().or_else(|| n.value());
    h.query_all(
        egui_kittest::kittest::by()
            .predicate(move |n| text(n).is_some_and(|l| l.starts_with(start))),
    )
    .next()
    .and_then(|n| text(&n.accesskit_node()))
}

#[test]
fn warnings_after_posting_show_in_a_window_with_details_on_expand() {
    let d = block_without_arcs("warnings_window");
    let mut h = harness();
    h.step();
    open(&mut h, d.join("block.fluut"));
    let out = d.join("out.ngc");
    post_with(&mut h, "user/no-arcs", out.clone());
    assert!(out.exists());
    h.get_by_label(&format!("Wrote {} with 1 warning", out.display()));
    h.get_by_label("Post warnings");
    let summary = label_starting(&h, "arcs written as lines: ").expect("the summary row");
    assert!(summary.ends_with(" in 3 toolpaths"), "{summary}");
    // The details show once the row is opened.
    assert!(label_starting(&h, "Setup \"").is_none());
    h.get_by_label(&summary).click();
    // The row opens with a short animation.
    h.run_steps(30);
    let detail = label_starting(&h, "Setup \"").expect("a detail line");
    assert!(
        detail.ends_with("the post writes no arcs (arcs.enabled = false)"),
        "{detail}"
    );
    h.get_by_label("Close").click();
    h.run_steps(2);
    assert!(h.query_by_label("Post warnings").is_none());
}

#[test]
fn no_window_without_warnings() {
    let d = block_without_arcs("no_warnings_window");
    let mut h = harness();
    h.step();
    open(&mut h, d.join("block.fluut"));
    let out = d.join("out.ngc");
    post_with(&mut h, "fluut/linuxcnc", out.clone());
    h.get_by_label(&format!("Wrote {}", out.display()));
    assert!(h.query_by_label("Post warnings").is_none());
}

/// Lines the controller does not accept (#87): nothing is written, the
/// status bar gives the first reason, and the same window lists every
/// reason, each opening to its lines.
#[test]
fn lines_the_controller_does_not_accept_show_in_the_window() {
    let d = block_without_arcs("dialect_window");
    std::fs::write(
        d.join("posts/no-g49.post.toml"),
        "format = 'fluut.post/1'\nid = 'user/no-g49'\nversion = '1.0'\n\
         extends = 'fluut/linuxcnc@1'\n[dialect]\nremove_g_codes = ['G49']\n",
    )
    .unwrap();
    let mut h = harness();
    h.step();
    open(&mut h, d.join("block.fluut"));
    let out = d.join("out.ngc");
    post_with(&mut h, "user/no-g49", out.clone());
    assert!(!out.exists());
    let why = "the controller does not accept G49: it is not in the post's dialect.g_codes";
    let status = crate::vm::status::StatusVm::new(&app(&mut h).jobs).text;
    assert_eq!(status, format!("Failed: cannot post: {why} (1 line)"));
    h.get_by_label("Cannot post");
    let summary = format!("{why} (1 line)");
    assert!(label_starting(&h, "The program: ").is_none());
    h.get_by_label(&summary).click();
    h.run_steps(30);
    let detail = label_starting(&h, "The program: ").expect("a detail line");
    assert!(detail.ends_with(": G17 G40 G49 G80 G90 G94"), "{detail}");
    h.get_by_label("Close").click();
    h.run_steps(2);
    assert!(h.query_by_label("Cannot post").is_none());
}
