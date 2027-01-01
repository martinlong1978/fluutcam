// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

fn commit(sha: &str, version: &str) -> Commit {
    Commit {
        sha: sha.into(),
        tree: format!("t-{sha}"),
        version: version.into(),
        ready: true,
    }
}

fn tag(name: &str, nightly: bool) -> Tag {
    Tag {
        name: name.into(),
        sha: format!("sha-{name}"),
        nightly,
    }
}

fn state() -> State {
    State {
        commits: vec![commit("c", "1.0.0-beta.10"), commit("b", "1.0.0-beta.10")],
        tags: vec![tag("v1.0.0-beta.9", true), tag("v1.0.0-beta.2", false)],
        green: ["t-c", "t-b"].map(String::from).into(),
        ..State::default()
    }
}

fn action(s: &State) -> Action {
    pick(s, |t, _| {
        assert_eq!(t.name, "v1.0.0-beta.9");
        Ok(true)
    })
    .unwrap()
    .0
}

fn release(sha: &str) -> Action {
    Action::Release {
        sha: sha.into(),
        version: "1.0.0-beta.10".into(),
    }
}

#[test]
fn the_newest_green_commit_is_released() {
    let mut s = state();
    assert_eq!(action(&s), release("c"));
    s.green.remove("t-c");
    let (a, note) = pick(&s, |_, _| Ok(true)).unwrap();
    assert_eq!(a, release("b"));
    assert!(note.unwrap().contains("no green CI run"));
    s.green.clear();
    assert!(matches!(action(&s), Action::Nothing(_)));
}

#[test]
fn nothing_when_the_program_did_not_change() {
    let (a, _) = pick(&state(), |_, _| Ok(false)).unwrap();
    assert!(matches!(a, Action::Nothing(w) if w.contains("v1.0.0-beta.9")));
}

#[test]
fn a_commit_without_the_notes_file_is_not_released() {
    let mut s = state();
    s.commits[0].ready = false;
    s.commits[1].ready = false;
    assert!(matches!(action(&s), Action::Nothing(_)));
}

#[test]
fn a_second_night_goes_on_where_the_first_stopped() {
    let mut s = state();
    s.tags.push(tag("v1.0.0-beta.10", true));
    assert_eq!(
        action(&s),
        Action::Resume {
            sha: "sha-v1.0.0-beta.10".into(),
            version: "1.0.0-beta.10".into()
        }
    );
    s.running.insert("v1.0.0-beta.10".into());
    assert!(matches!(action(&s), Action::Nothing(w) if w.contains("running")));
    s.running.clear();
    s.published.insert("v1.0.0-beta.10".into());
    assert_eq!(
        action(&s),
        Action::Finish {
            version: "1.0.0-beta.10".into()
        }
    );
}

#[test]
fn a_tag_of_a_person_is_left_to_them() {
    let mut s = state();
    s.tags.push(tag("v1.0.0-beta.10", false));
    assert!(matches!(action(&s), Action::Nothing(w) if w.contains("by hand")));
}

#[test]
fn the_commit_after_a_release_gets_its_ci_run() {
    let mut s = state();
    s.head_subject = format!("{NEXT_COMMIT} 1.0.0-beta.9 (#278)");
    assert_eq!(action(&s), Action::StartCi);
    s.head_has_run = true;
    assert_eq!(action(&s), release("c"));
}

#[test]
fn a_stable_version_is_not_released_by_itself() {
    let mut s = state();
    s.commits = vec![commit("c", "1.0.0")];
    assert!(matches!(action(&s), Action::Nothing(w) if w.contains("not a beta")));
}

#[test]
fn documents_and_versions_are_not_the_program() {
    assert!(is_outside_the_program("docs/wiki/images/a.png"));
    assert!(is_outside_the_program(".github/workflows/ci.yml"));
    assert!(is_outside_the_program("CONTRIBUTING.md"));
    assert!(!is_outside_the_program("crates/a/src/lib.rs"));
    let v = ["1.0.0-beta.10", "1.0.0-beta.9"];
    assert_eq!(
        without_version("Cargo.toml", "version = \"1.0.0-beta.9\"", v),
        without_version("Cargo.toml", "version = \"1.0.0-beta.10\"", v)
    );
    assert_ne!(
        without_version("Cargo.toml", "libc = \"1\"", v),
        without_version("Cargo.toml", "libc = \"2\"", v)
    );
    let m = |r: &str| format!("<a/><releases>{r}</releases>");
    assert_eq!(
        without_version("x.metainfo.xml", &m("<release date=\"1\"/>"), v),
        without_version("x.metainfo.xml", &m(""), v)
    );
}

#[test]
fn a_release_is_complete_and_its_sums_are_right() {
    let dir = std::env::temp_dir().join(format!("xtask-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let v = "1.0.0-beta.1";
    for f in expected_files(v, false, true) {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    std::fs::remove_file(dir.join("SHA256SUMS")).unwrap();
    std::fs::remove_file(dir.join("SHA256SUMS.minisig")).unwrap();
    crate::package::write_checksums(&dir).unwrap();
    // The workflow writes the sums before it signs the lists.
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
    let sums: String = sums
        .lines()
        .filter(|l| !l.ends_with(".minisig"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(dir.join("SHA256SUMS"), sums).unwrap();
    std::fs::write(dir.join("SHA256SUMS.minisig"), "s").unwrap();
    check_dist(&dir, v, false).unwrap();
    assert!(check_dist(&dir, v, true).is_err(), "no macOS package");
    std::fs::write(dir.join(format!("fluutcam-{v}-windows-x86_64.zip")), "y").unwrap();
    assert!(
        check_dist(&dir, v, false)
            .unwrap_err()
            .contains("does not match")
    );
    std::fs::write(dir.join(format!("fluutcam-{v}-windows-x86_64.zip")), "x").unwrap();
    std::fs::write(dir.join("extra"), "x").unwrap();
    assert!(
        check_dist(&dir, v, false)
            .unwrap_err()
            .contains("not in SHA256SUMS")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_release_in_a_repository_is_followed_by_the_next_version() {
    let dir = std::env::temp_dir().join(format!("xtask-after-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let metainfo = "packaging/flatpak/io.github.martinlong1978.FluutCAM.metainfo.xml";
    let write = |name: &str, text: &str| {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    let git = |args: &[&str]| {
        let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.org"];
        all.extend(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"]);
        all.extend(["-c", "tag.gpgsign=false"]);
        all.extend(args);
        super::git(&dir, &all).unwrap()
    };
    write(
        "Cargo.toml",
        "[workspace.package]\nversion = \"1.0.0-beta.1\"\n",
    );
    write("Cargo.lock", "");
    write("fuzz/Cargo.lock", "");
    write("crates/a/src/lib.rs", "");
    write(
        metainfo,
        "<releases>\n<release version=\"1.0.0-beta.1\" date=\"2000-01-01\">\n</releases>\n",
    );
    let notes = "## What changed since 0.9.0\n\n<!-- clear:changes -->\n- a\n<!-- /clear -->\n";
    write(NEXT_NOTES, notes);
    git(&["init", "-q", "-b", "main"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "one"]);
    git(&[
        "tag",
        "-a",
        "v1.0.0-beta.1",
        "-m",
        "Nightly beta v1.0.0-beta.1",
    ]);
    let t = tags(&dir).unwrap();
    assert!(t[0].nightly);
    assert_eq!(t[0].sha, git(&["rev-parse", "HEAD"]).trim());
    // A line that reaches main after the tag.
    write(NEXT_NOTES, &notes.replace("- a\n", "- a\n- later\n"));
    git(&["commit", "-qam", "two"]);

    assert!(after_release(&dir, "1.0.0-beta.1", "2000-01-02").unwrap());
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap();
    assert_eq!(
        read("docs/releases/1.0.0-beta.1.md"),
        "## What changed since 0.9.0\n\n- a\n"
    );
    assert_eq!(
        read(NEXT_NOTES),
        "## What changed since 1.0.0-beta.1\n\n<!-- clear:changes -->\n- later\n<!-- /clear -->\n"
    );
    assert!(read("Cargo.toml").contains("1.0.0-beta.2"));
    // A second run changes nothing.
    assert!(!after_release(&dir, "1.0.0-beta.1", "2000-01-02").unwrap());

    // The commit made is not a change of the program.
    git(&["add", "-A"]);
    git(&["commit", "-qm", "Next beta after 1.0.0-beta.1"]);
    let head = Commit {
        sha: git(&["rev-parse", "HEAD"]).trim().to_owned(),
        tree: String::new(),
        version: "1.0.0-beta.2".into(),
        ready: true,
    };
    assert!(!program_changed(&dir, &t[0], &head).unwrap());
    write("crates/a/src/lib.rs", "// new\n");
    git(&["commit", "-qam", "Merge a change (#1)"]);
    let head = Commit {
        sha: git(&["rev-parse", "HEAD"]).trim().to_owned(),
        ..head
    };
    assert!(program_changed(&dir, &t[0], &head).unwrap());
    // With no merge since the tag, the commits tell what changed.
    assert_eq!(
        titles(&dir, "1.0.0-beta.2", "HEAD").unwrap(),
        ["Merge a change (#1)", "two"]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A version tagged before the nightly existed has no `next.md` at its tag.
#[test]
fn a_tag_without_next_notes_clears_the_lines_of_its_own_notes() {
    let dir = std::env::temp_dir().join(format!("xtask-old-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let write = |name: &str, text: &str| {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    let git = |args: &[&str]| {
        let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.org"];
        all.extend(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"]);
        all.extend(args);
        super::git(&dir, &all).unwrap()
    };
    write(
        "Cargo.toml",
        "[workspace.package]\nversion = \"1.0.0-beta.1\"\n",
    );
    write("Cargo.lock", "");
    write("fuzz/Cargo.lock", "");
    write("crates/a/tests/golden/p.nc", "");
    write(
        "packaging/flatpak/io.github.martinlong1978.FluutCAM.metainfo.xml",
        "<release version=\"1.0.0-beta.1\" date=\"2000-01-01\">\n",
    );
    write("docs/releases/1.0.0-beta.1.md", "- a\n");
    git(&["init", "-q", "-b", "main"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "one"]);
    git(&["tag", "v1.0.0-beta.1"]);
    write(
        NEXT_NOTES,
        "<!-- clear:changes -->\n- a\n- b\n<!-- /clear -->\n",
    );
    assert!(after_release(&dir, "1.0.0-beta.1", "2000-01-02").unwrap());
    assert_eq!(
        std::fs::read_to_string(dir.join(NEXT_NOTES)).unwrap(),
        "<!-- clear:changes -->\n- b\n<!-- /clear -->\n"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
