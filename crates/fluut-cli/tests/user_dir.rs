// SPDX-License-Identifier: MIT OR Apache-2.0

//! The command line reads the user folder (D06 §4.1): the platform's data
//! folder (`FLUUT_DATA_DIR` names another), or the one `--user-dir` names,
//! or none (`--user-dir none`).

use std::path::{Path, PathBuf};
use std::process::Command;

fn here(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(p)
}

/// `fluut` with the data folder set to `data`, so the test never reads the
/// real user folder.
fn fluut(data: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_fluut"))
        .env("FLUUT_DATA_DIR", data)
        .args(args)
        .output()
        .unwrap()
}

/// The `block` project in `<name>/job` without its tool library, which is
/// in `<name>/user/tools` instead. Returns `(job project, user folder, an
/// empty folder)`.
fn workspace(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    let (job, user, empty) = (d.join("job"), d.join("user"), d.join("empty"));
    for p in [&job, &user.join("tools"), &empty] {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::copy(here("projects/block/block.step"), job.join("block.step")).unwrap();
    std::fs::copy(here("projects/block/block.fluut"), job.join("block.fluut")).unwrap();
    std::fs::copy(
        here("projects/block/tools/shop.toml"),
        user.join("tools/shop.toml"),
    )
    .unwrap();
    (job.join("block.fluut"), user, empty)
}

fn ok(o: &std::process::Output) -> bool {
    o.status.success()
}

#[test]
fn the_flag_names_the_user_folder_or_none() {
    let (p, user, empty) = workspace("cli-user-flag");
    let (p, user_s) = (p.to_str().unwrap(), user.to_str().unwrap());
    // The user folder has the tool library the project lacks.
    assert!(ok(&fluut(&empty, &["calc", p, "--user-dir", user_s])));
    // The flag may come first or last.
    assert!(ok(&fluut(&empty, &["--user-dir", user_s, "calc", p])));
    // Not named, the data folder (here empty) is the user folder.
    let o = fluut(&empty, &["calc", p]);
    assert!(!ok(&o));
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("shop"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    // `none` uses no user folder even when the data folder has the library.
    assert!(!ok(&fluut(&user, &["calc", p, "--user-dir", "none"])));
    // A flag with no value is a usage error.
    assert_eq!(
        fluut(&empty, &["calc", p, "--user-dir"]).status.code(),
        Some(2)
    );
}

#[test]
fn the_data_folder_is_the_user_folder_by_default() {
    let (p, user, _) = workspace("cli-user-default");
    assert!(ok(&fluut(&user, &["calc", p.to_str().unwrap()])));
}

/// The command line writes the shipped definitions into the user folder and
/// uses the ones that the user changed; `--user-dir none` has the originals.
#[test]
fn a_changed_built_in_definition_counts_here_too() {
    let (p, user, _) = workspace("cli-user-built-in");
    let out = user.with_file_name("out.ngc");
    let run = |dir: &str| {
        let args = [
            "post",
            p.to_str().unwrap(),
            "--post",
            "fluut/linuxcnc",
            "-o",
        ];
        let mut args = args.to_vec();
        args.extend([out.to_str().unwrap(), "--user-dir", dir]);
        let o = fluut(&user, &args);
        let text = std::fs::read_to_string(&out).unwrap_or_default();
        let _ = std::fs::remove_file(&out);
        (
            ok(&o),
            String::from_utf8_lossy(&o.stderr).into_owned(),
            text,
        )
    };
    // Beside the project, for the run without a user folder.
    let tools = p.with_file_name("tools");
    std::fs::create_dir_all(&tools).unwrap();
    std::fs::copy(user.join("tools/shop.toml"), tools.join("shop.toml")).unwrap();
    std::fs::remove_file(user.join("tools/shop.toml")).unwrap();

    let dir = user.to_str().unwrap();
    let (done, e, plain) = run(dir);
    assert!(done, "{e}");
    let post = user.join("built-in/posts/linuxcnc.post.toml");
    let original = std::fs::read_to_string(&post).unwrap();
    std::fs::write(&post, format!("{original}# mine\n")).unwrap();
    let (done, e, text) = run(dir);
    assert!(done, "{e}");
    assert!(
        text.contains("(Changed built-in post: fluut/linuxcnc)"),
        "{text}"
    );
    assert!(!run("none").2.contains("Changed built-in"));
    assert!(!plain.contains("Changed built-in"));
    // An error in it: no program, and the line.
    std::fs::write(&post, "id = [\n").unwrap();
    let (done, e, text) = run(dir);
    assert!(!done && text.is_empty());
    assert!(e.contains("linuxcnc.post.toml:"), "{e}");
    assert!(run("none").0);
}
