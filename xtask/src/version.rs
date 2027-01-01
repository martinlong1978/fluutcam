// SPDX-License-Identifier: MIT OR Apache-2.0

//! `cargo xtask next-version`: raises the workspace version everywhere it
//! stands (issue #278). Only strings that name the version of this workspace
//! change; other text that names an old version is left alone.

use crate::manifest::is_prerelease;
use crate::util::{self, Flags};
use std::path::Path;

const METAINFO: &str = "packaging/flatpak/io.github.martinlong1978.FluutCAM.metainfo.xml";

/// The version after `v`: `0.2.0-beta.9` gives `0.2.0-beta.10`, and a
/// release `0.3.0` gives `0.3.1-beta.1`.
pub fn next_version(v: &str) -> Result<String, String> {
    let bad = || format!("cannot raise the version {v}");
    if let Some((core, pre)) = v.split_once('-') {
        let (head, last) = pre.rsplit_once('.').ok_or_else(bad)?;
        let n: u64 = last.parse().map_err(|_| bad())?;
        Ok(format!("{core}-{head}.{}", n + 1))
    } else {
        let (head, last) = v.rsplit_once('.').ok_or_else(bad)?;
        let n: u64 = last.parse().map_err(|_| bad())?;
        Ok(format!("{head}.{}-beta.1", n + 1))
    }
}

/// `text` with each `<before><old>` replaced by `<before><new>`, where the
/// match does not go on into a longer version (`beta.1` in `beta.10`).
pub fn replace_version(text: &str, before: &str, old: &str, new: &str) -> String {
    let needle = format!("{before}{old}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(&needle) {
        let end = i + needle.len();
        let mut after = rest[end..].chars();
        let longer = match after.next() {
            Some('.') => after.next().is_some_and(|c| c.is_ascii_alphanumeric()),
            Some(c) => c.is_ascii_alphanumeric() || c == '-',
            None => false,
        };
        out.push_str(&rest[..i]);
        if longer {
            out.push_str(&needle);
        } else {
            out.push_str(before);
            out.push_str(new);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The root `Cargo.toml`: the workspace version and the versions of the
/// path dependencies on the crates of this workspace.
pub fn bump_cargo_toml(text: &str, old: &str, new: &str) -> String {
    let quoted = format!("version = \"{old}\"");
    let mut in_package = false;
    text.split_inclusive('\n')
        .map(|line| {
            if line.trim_start().starts_with('[') {
                in_package = line.trim() == "[workspace.package]";
            }
            let ours = (in_package && line.trim_start().starts_with("version"))
                || line.contains("path = \"crates/");
            if ours {
                line.replace(&quoted, &format!("version = \"{new}\""))
            } else {
                line.to_owned()
            }
        })
        .collect()
}

/// A `Cargo.lock`: the packages without a `source` (those of this workspace)
/// that have the old version.
pub fn bump_lock(text: &str, old: &str, new: &str) -> String {
    let quoted = format!("\nversion = \"{old}\"");
    text.split("[[package]]")
        .map(|block| {
            if block.contains("\nsource = ") {
                block.to_owned()
            } else {
                block.replacen(&quoted, &format!("\nversion = \"{new}\""), 1)
            }
        })
        .collect::<Vec<_>>()
        .join("[[package]]")
}

/// A golden program: the version in the header comment.
pub fn bump_golden(text: &str, old: &str, new: &str) -> String {
    replace_version(text, "FluutCAM ", old, new)
}

/// The metainfo: the entry of the released version gets the day of its
/// release, and the next version gets an entry above it. The date of that
/// entry is set again when the package is made (`build-flatpak.sh`).
pub fn bump_metainfo(text: &str, old: &str, new: &str, date: &str) -> Result<String, String> {
    let mut text = text.to_owned();
    let old_start = format!("<release version=\"{old}\" date=\"");
    if let Some(i) = text.find(&old_start) {
        let from = i + old_start.len();
        let len = text[from..]
            .find('"')
            .ok_or("metainfo: a release date has no end")?;
        text.replace_range(from..from + len, date);
    }
    if text.contains(&format!("<release version=\"{new}\"")) {
        return Ok(text);
    }
    let first = text
        .find("<release version=")
        .ok_or("metainfo: no <release> entry")?;
    let line = text[..first].rfind('\n').map_or(0, |i| i + 1);
    let pad = text[line..first].to_owned();
    let kind = if is_prerelease(new) {
        " type=\"development\""
    } else {
        ""
    };
    let entry = format!(
        "{pad}<release version=\"{new}\" date=\"{date}\"{kind}>\n\
         {pad}  <description>\n\
         {pad}    <p>Beta for testing. The release notes say what changed.</p>\n\
         {pad}  </description>\n\
         {pad}</release>\n"
    );
    text.insert_str(line, &entry);
    Ok(text)
}

fn edit(path: &Path, f: impl FnOnce(&str) -> Result<String, String>) -> Result<bool, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let new = f(&text)?;
    if new == text {
        return Ok(false);
    }
    std::fs::write(path, new).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(true)
}

/// Every file below a `tests/golden` folder of a crate.
fn golden_files(root: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let mut dirs: Vec<_> = std::fs::read_dir(root.join("crates"))
        .map_err(|e| format!("crates: {e}"))?
        .filter_map(|e| Some(e.ok()?.path().join("tests/golden")))
        .filter(|p| p.is_dir())
        .collect();
    let mut files = Vec::new();
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                dirs.push(p);
            } else {
                files.push(p);
            }
        }
    }
    Ok(files)
}

/// Raises the version of the tree at `root` from the one it has to `new`.
/// Returns the number of files changed.
pub fn bump_tree(root: &Path, new: &str, date: &str) -> Result<usize, String> {
    let toml = root.join("Cargo.toml");
    let old = util::workspace_version(
        &std::fs::read_to_string(&toml).map_err(|e| format!("{}: {e}", toml.display()))?,
    )?;
    if crate::manifest::compare_versions(new, &old) != std::cmp::Ordering::Greater {
        return Err(format!("{new} is not above {old}"));
    }
    let mut changed = 0;
    let mut count = |did: bool| changed += usize::from(did);
    count(edit(&toml, |t| Ok(bump_cargo_toml(t, &old, new)))?);
    for lock in ["Cargo.lock", "fuzz/Cargo.lock"] {
        count(edit(&root.join(lock), |t| Ok(bump_lock(t, &old, new)))?);
    }
    for file in golden_files(root)? {
        // A golden file that is not text names no version.
        if std::fs::read_to_string(&file).is_ok() {
            count(edit(&file, |t| Ok(bump_golden(t, &old, new)))?);
        }
    }
    count(edit(&root.join(METAINFO), |t| {
        bump_metainfo(t, &old, new, date)
    })?);
    Ok(changed)
}

/// `cargo xtask next-version [--to V] [--date YYYY-MM-DD] [--root DIR]`.
pub fn run(args: Vec<String>) -> Result<(), String> {
    let f = Flags::parse(args)?;
    let root = f
        .opt("root")
        .map_or_else(|| util::workspace_root().to_path_buf(), Into::into);
    let toml = std::fs::read_to_string(root.join("Cargo.toml")).map_err(|e| e.to_string())?;
    let new = match f.opt("to") {
        Some(v) => v.to_owned(),
        None => next_version(&util::workspace_version(&toml)?)?,
    };
    let date = f.opt("date").map_or_else(util::today, str::to_owned);
    let n = bump_tree(&root, &new, &date)?;
    eprintln!("next-version: {new}, {n} files changed");
    println!("{new}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_raised() {
        assert_eq!(next_version("0.2.0-beta.9").unwrap(), "0.2.0-beta.10");
        assert_eq!(next_version("1.0.0-rc.1").unwrap(), "1.0.0-rc.2");
        assert_eq!(next_version("0.3.0").unwrap(), "0.3.1-beta.1");
        assert!(next_version("0.3.0-beta").is_err());
    }

    #[test]
    fn a_longer_version_is_not_touched() {
        let t = "FluutCAM 1.0.0-beta.1) FluutCAM 1.0.0-beta.10) FluutCAM 1.0.0-beta.1. FluutCAM 1.0.0-beta.1";
        assert_eq!(
            bump_golden(t, "1.0.0-beta.1", "1.0.0-beta.2"),
            "FluutCAM 1.0.0-beta.2) FluutCAM 1.0.0-beta.10) FluutCAM 1.0.0-beta.2. FluutCAM 1.0.0-beta.2"
        );
        // Text that names the version without the program is left alone.
        assert_eq!(bump_golden("since 1.0.0", "1.0.0", "1.0.1"), "since 1.0.0");
    }

    #[test]
    fn only_the_workspace_in_cargo_toml() {
        let t = "[workspace.package]\nversion = \"1.0.0-beta.9\"\n[workspace.dependencies]\n\
                 fluut-geom = { path = \"crates/fluut-geom\", version = \"1.0.0-beta.9\" }\n\
                 other = { version = \"1.0.0-beta.9\" }\n";
        let n = bump_cargo_toml(t, "1.0.0-beta.9", "1.0.0-beta.10");
        assert_eq!(n.matches("1.0.0-beta.10").count(), 2);
        assert!(n.contains("other = { version = \"1.0.0-beta.9\" }"));
    }

    #[test]
    fn only_the_workspace_in_a_lock_file() {
        let t = "version = 4\n\n[[package]]\nname = \"fluut-geom\"\nversion = \"0.2.0\"\n\n\
                 [[package]]\nname = \"libc\"\nversion = \"0.2.0\"\nsource = \"registry+x\"\n";
        let n = bump_lock(t, "0.2.0", "0.2.1");
        assert!(n.contains("\"fluut-geom\"\nversion = \"0.2.1\""));
        assert!(n.contains("\"libc\"\nversion = \"0.2.0\""));
    }

    #[test]
    fn metainfo_gets_an_entry_and_the_release_day() {
        let t = "<x>\n  <releases>\n    <release version=\"1.0.0-beta.1\" date=\"2000-01-01\" type=\"development\">\n    </release>\n  </releases>\n</x>\n";
        let n = bump_metainfo(t, "1.0.0-beta.1", "1.0.0-beta.2", "2000-02-03").unwrap();
        assert!(n.contains(
            "  <releases>\n    <release version=\"1.0.0-beta.2\" date=\"2000-02-03\" type=\"development\">\n      <description>\n"
        ));
        assert!(n.contains("version=\"1.0.0-beta.1\" date=\"2000-02-03\""));
        assert_eq!(
            bump_metainfo(&n, "1.0.0-beta.1", "1.0.0-beta.2", "2000-02-03").unwrap(),
            n
        );
    }

    #[test]
    fn a_tree_is_raised_and_nothing_else_changes() {
        let dir = std::env::temp_dir().join(format!("xtask-bump-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = [
            (
                "Cargo.toml",
                "[workspace.package]\nversion = \"1.0.0-beta.1\"\n",
            ),
            (
                "Cargo.lock",
                "[[package]]\nname = \"a\"\nversion = \"1.0.0-beta.1\"\n",
            ),
            (
                "fuzz/Cargo.lock",
                "[[package]]\nname = \"a\"\nversion = \"1.0.0-beta.1\"\n",
            ),
            (
                "crates/a/tests/golden/sub/p.nc",
                "(FluutCAM 1.0.0-beta.1)\n",
            ),
            (
                METAINFO,
                "<release version=\"1.0.0-beta.1\" date=\"2000-01-01\">\n",
            ),
            ("docs/Known.md", "Up to version FluutCAM 1.0.0-beta.1\n"),
        ];
        for (name, text) in files {
            let p = dir.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        assert!(bump_tree(&dir, "1.0.0-beta.1", "2000-01-02").is_err());
        assert_eq!(bump_tree(&dir, "1.0.0-beta.2", "2000-01-02").unwrap(), 5);
        let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap();
        assert_eq!(read("docs/Known.md"), files[5].1);
        assert_eq!(
            read("crates/a/tests/golden/sub/p.nc"),
            "(FluutCAM 1.0.0-beta.2)\n"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
