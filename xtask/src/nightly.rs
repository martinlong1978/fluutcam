// SPDX-License-Identifier: MIT OR Apache-2.0

//! The nightly beta (#278): what to do tonight (`nightly-pick`), the notes of
//! a release (`release-notes`), the check of a draft before it is published
//! (`release-check`) and the change of `main` afterwards (`after-release`).
//! The workflows only call these and GitHub.

use crate::manifest::{compare_versions, is_prerelease};
use crate::util::{self, Flags};
use crate::{notes, version};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const NEXT_NOTES: &str = "docs/releases/next.md";

/// The start of the message of a tag made by the nightly. A tag without it
/// was pushed by a person, whose draft the nightly never publishes.
pub const TAG_MESSAGE: &str = "Nightly beta";

/// The start of the subject of the commit that follows a release.
pub const NEXT_COMMIT: &str = "Next beta after";

#[derive(Debug, Clone)]
pub struct Commit {
    pub sha: String,
    pub tree: String,
    pub version: String,
    /// It has the notes file and so the nightly's workflows.
    pub ready: bool,
}

#[derive(Debug, Clone)]
pub struct Tag {
    pub name: String,
    pub sha: String,
    pub nightly: bool,
}

/// What is known when the night begins.
#[derive(Debug, Default)]
pub struct State {
    /// `main`, newest first, along its first parents.
    pub commits: Vec<Commit>,
    pub head_subject: String,
    /// Whether any CI run was started for the newest commit.
    pub head_has_run: bool,
    pub tags: Vec<Tag>,
    /// Tags with a published release.
    pub published: BTreeSet<String>,
    /// Tags whose release workflow is still running.
    pub running: BTreeSet<String>,
    /// The trees that have a green CI run.
    pub green: BTreeSet<String>,
}

#[derive(Debug, PartialEq)]
pub enum Action {
    /// Nothing to do; why.
    Nothing(String),
    /// Test this commit, tag it and release it.
    Release { sha: String, version: String },
    /// The tag of the nightly is there but no release: start it again.
    Resume { sha: String, version: String },
    /// The release is published; `main` still has its version.
    Finish { version: String },
    /// The commit after a release has no CI run: start it.
    StartCi,
}

fn short(sha: &str) -> &str {
    sha.get(..8).unwrap_or(sha)
}

/// `changed(tag, commit)` says whether the program differs between them.
pub fn pick(
    s: &State,
    changed: impl Fn(&Tag, &Commit) -> Result<bool, String>,
) -> Result<(Action, Option<String>), String> {
    let head = s.commits.first().ok_or("main has no commits")?;
    let mut note = None;
    let done = |a: Action| Ok((a, None));
    if let Some(t) = s.running.iter().next() {
        return done(Action::Nothing(format!("the release of {t} is running")));
    }
    let version = head.version.clone();
    let name = format!("v{version}");
    if let Some(tag) = s.tags.iter().find(|t| t.name == name) {
        return done(if s.published.contains(&name) {
            Action::Finish { version }
        } else if tag.nightly {
            Action::Resume {
                sha: tag.sha.clone(),
                version,
            }
        } else {
            Action::Nothing(format!(
                "{name} was tagged by hand and waits for the maintainer to publish it"
            ))
        });
    }
    if !is_prerelease(&version) {
        return done(Action::Nothing(format!(
            "{version} is not a beta; the maintainer tags a stable release"
        )));
    }
    if s.head_subject.starts_with(NEXT_COMMIT) && !s.head_has_run {
        return done(Action::StartCi);
    }
    if !s.green.contains(&head.tree) {
        note = Some(format!(
            "the newest commit of main, {}, has no green CI run",
            short(&head.sha)
        ));
    }
    let candidate = s
        .commits
        .iter()
        .take_while(|c| c.version == version)
        .find(|c| c.ready && s.green.contains(&c.tree));
    let Some(c) = candidate else {
        return Ok((
            Action::Nothing(format!("no commit of {version} on main has a green CI run")),
            note,
        ));
    };
    let last = s
        .tags
        .iter()
        .max_by(|a, b| compare_versions(&a.name[1..], &b.name[1..]));
    if let Some(last) = last {
        if compare_versions(&version, &last.name[1..]) != Ordering::Greater {
            return Ok((
                Action::Nothing(format!("{version} is not above {}", last.name)),
                note,
            ));
        }
        if !changed(last, c)? {
            return Ok((
                Action::Nothing(format!(
                    "only documents, workflows or the version changed since {}",
                    last.name
                )),
                note,
            ));
        }
    }
    let action = Action::Release {
        sha: c.sha.clone(),
        version,
    };
    Ok((action, note))
}

/// Documents and workflows are not part of the program.
pub fn is_outside_the_program(path: &str) -> bool {
    path.starts_with("docs/") || path.starts_with(".github/") || path.ends_with(".md")
}

/// A file without what the version change after a release writes into it.
pub fn without_version(path: &str, text: &str, versions: [&str; 2]) -> String {
    let mut text = text.to_owned();
    if path.ends_with(".metainfo.xml")
        && let (Some(a), Some(b)) = (text.find("<releases>"), text.find("</releases>"))
        && a < b
    {
        text.replace_range(a..b, "");
    }
    for v in versions {
        text = version::replace_version(&text, "", v, "@VERSION@");
    }
    text
}

fn git_bytes(root: &Path, args: &[&str]) -> Result<Option<Vec<u8>>, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    Ok(out.status.success().then_some(out.stdout))
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = git_bytes(root, args)?.ok_or_else(|| format!("git {} failed", args.join(" ")))?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// The file at a revision; `None` when it is not there.
fn show(root: &Path, rev: &str, path: &str) -> Result<Option<String>, String> {
    Ok(git_bytes(root, &["show", &format!("{rev}:{path}")])?
        .map(|b| String::from_utf8_lossy(&b).into_owned()))
}

fn version_at(root: &Path, rev: &str) -> Result<String, String> {
    let toml = show(root, rev, "Cargo.toml")?.ok_or("no Cargo.toml")?;
    util::workspace_version(&toml)
}

fn program_changed(root: &Path, tag: &Tag, c: &Commit) -> Result<bool, String> {
    let old_version = &tag.name[1..];
    let names = git(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            &tag.sha,
            &c.sha,
        ],
    )?;
    for path in names.split('\0').filter(|p| !p.is_empty()) {
        if is_outside_the_program(path) {
            continue;
        }
        let (Some(a), Some(b)) = (show(root, &tag.sha, path)?, show(root, &c.sha, path)?) else {
            return Ok(true);
        };
        // The longer version first, so that one never eats part of the other.
        let mut v = [old_version, c.version.as_str()];
        v.sort_by_key(|v| std::cmp::Reverse(v.len()));
        if without_version(path, &a, v) != without_version(path, &b, v) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The version tags with the commit each stands on.
fn tags(root: &Path) -> Result<Vec<Tag>, String> {
    let format = "--format=%(refname:short)%09%(objectname)%09%(*objectname)%09%(contents:subject)";
    let text = git(root, &["for-each-ref", format, "refs/tags/v*"])?;
    Ok(text
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (name, object, peeled) = (f.next()?, f.next()?, f.next()?);
            let subject = f.next().unwrap_or("");
            let annotated = !peeled.is_empty();
            Some(Tag {
                name: name.to_owned(),
                sha: if annotated { peeled } else { object }.to_owned(),
                nightly: annotated && subject.starts_with(TAG_MESSAGE),
            })
        })
        .collect())
}

fn lines_of(path: &str) -> Result<BTreeSet<String>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

fn read_state(root: &Path, main: &str, f: &Flags) -> Result<State, String> {
    let log = git(
        root,
        &["log", "--first-parent", "-n", "200", "--format=%H %T", main],
    )?;
    let tags = tags(root)?;
    let mut commits = Vec::new();
    for line in log.lines() {
        let (sha, tree) = line.split_once(' ').ok_or("unexpected git log")?;
        let version = version_at(root, sha)?;
        let ready = git_bytes(root, &["cat-file", "-e", &format!("{sha}:{NEXT_NOTES}")])?.is_some();
        let older = commits
            .first()
            .is_some_and(|h: &Commit| h.version != version);
        commits.push(Commit {
            sha: sha.to_owned(),
            tree: tree.to_owned(),
            version,
            ready,
        });
        if older {
            break;
        }
    }
    Ok(State {
        commits,
        head_subject: git(root, &["log", "-1", "--format=%s", main])?
            .trim()
            .to_owned(),
        head_has_run: f.req("head-has-run")? == "true",
        tags,
        published: lines_of(f.req("published")?)?,
        running: lines_of(f.req("running")?)?,
        green: lines_of(f.req("green")?)?,
    })
}

/// `cargo xtask nightly-pick --green F --published F --running F
/// --head-has-run true|false [--main REF]`: prints `key=value` lines for
/// `GITHUB_OUTPUT`. The files hold one tree id or tag name per line.
pub fn run_pick(args: Vec<String>) -> Result<(), String> {
    let f = Flags::parse(args)?;
    let root = util::workspace_root();
    let state = read_state(root, f.opt("main").unwrap_or("HEAD"), &f)?;
    let (action, note) = pick(&state, |t, c| program_changed(root, t, c))?;
    let (mode, sha, version, reason) = match action {
        Action::Nothing(why) => ("none", String::new(), String::new(), why),
        Action::Release { sha, version } => {
            let why = format!("release {version} from {}", short(&sha));
            ("release", sha, version, why)
        }
        Action::Resume { sha, version } => {
            let why = format!("v{version} is tagged without a release: start it again");
            ("resume", sha, version, why)
        }
        Action::Finish { version } => {
            let why = format!("v{version} is published: raise the version on main");
            ("finish", String::new(), version, why)
        }
        Action::StartCi => (
            "ci",
            String::new(),
            String::new(),
            "the commit after the release has no CI run: start it".to_owned(),
        ),
    };
    println!("mode={mode}\nsha={sha}\nversion={version}\nreason={reason}");
    println!("note={}", note.unwrap_or_default());
    Ok(())
}

/// What changed on `main` since the last tag below `version`: the titles of
/// its merges, or of its commits when there is no merge.
fn titles(root: &Path, version: &str, rev: &str) -> Result<Vec<String>, String> {
    let last = tags(root)?
        .into_iter()
        .filter(|t| compare_versions(&t.name[1..], version) == Ordering::Less)
        .max_by(|a, b| compare_versions(&a.name[1..], &b.name[1..]));
    let Some(last) = last else {
        return Ok(Vec::new());
    };
    let range = format!("{}..{rev}", last.sha);
    for which in ["--merges", "--no-merges"] {
        let text = git(
            root,
            &["log", "--first-parent", which, "--format=%s", &range],
        )?;
        let found: Vec<String> = text
            .lines()
            .filter(|l| !l.starts_with(NEXT_COMMIT))
            .map(str::to_owned)
            .collect();
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Ok(Vec::new())
}

/// The notes of `version` as built from the tree at `rev`.
fn notes_of(root: &Path, version: &str, rev: &str) -> Result<String, String> {
    if let Some(own) = show(root, rev, &format!("docs/releases/{version}.md"))? {
        return Ok(own);
    }
    let next = show(root, rev, NEXT_NOTES)?.ok_or(format!("{NEXT_NOTES} is missing"))?;
    notes::render(&next, &titles(root, version, rev)?)
}

/// `cargo xtask release-notes --version V --out F`.
pub fn run_notes(args: Vec<String>) -> Result<(), String> {
    let f = Flags::parse(args)?;
    let text = notes_of(util::workspace_root(), f.req("version")?, "HEAD")?;
    let out = f.req("out")?;
    std::fs::write(out, text).map_err(|e| format!("{out}: {e}"))
}

/// The files a release of `version` holds.
pub fn expected_files(version: &str, macos: bool, signed: bool) -> Vec<String> {
    let mut files: Vec<String> = [
        "windows-x86_64.zip",
        "windows-x86_64.msi",
        "linux-x86_64.tar.gz",
        "linux-x86_64.AppImage",
        "linux-x86_64.flatpak",
        "sbom-fluut-app.cdx.json",
        "sbom-fluut-cli.cdx.json",
    ]
    .iter()
    .map(|s| format!("fluutcam-{version}-{s}"))
    .collect();
    if macos {
        for s in ["macos-universal.dmg", "macos-universal-cli.tar.gz"] {
            files.push(format!("fluutcam-{version}-{s}"));
        }
    }
    let mut lists = vec!["releases-beta.json", "SHA256SUMS"];
    if !is_prerelease(version) {
        lists.push("releases.json");
    }
    for l in lists {
        files.push(l.to_owned());
        if signed {
            files.push(format!("{l}.minisig"));
        }
    }
    files
}

/// Every expected file is there and not empty, and `SHA256SUMS` names every
/// file but the signatures and itself, with its hash.
pub fn check_dist(dir: &Path, version: &str, macos: bool) -> Result<(), String> {
    let read = |name: &str| -> Result<Vec<u8>, String> {
        std::fs::read(dir.join(name)).map_err(|_| format!("{name} is missing"))
    };
    for name in expected_files(version, macos, true) {
        if read(&name)?.is_empty() {
            return Err(format!("{name} is empty"));
        }
    }
    let sums = String::from_utf8(read("SHA256SUMS")?).map_err(|e| e.to_string())?;
    let mut listed = BTreeSet::new();
    for line in sums.lines() {
        let (hash, name) = line.split_once("  ").ok_or("SHA256SUMS: bad line")?;
        if util::sha256_hex(&read(name)?) != hash {
            return Err(format!("{name} does not match SHA256SUMS"));
        }
        listed.insert(name.to_owned());
    }
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let name = e.map_err(|e| e.to_string())?.file_name();
        let name = name.to_string_lossy();
        if name != "SHA256SUMS" && !name.ends_with(".minisig") && !listed.contains(name.as_ref()) {
            return Err(format!("{name} is not in SHA256SUMS"));
        }
    }
    Ok(())
}

/// `cargo xtask release-check --dir D --version V --macos true|false`.
pub fn run_check(args: Vec<String>) -> Result<(), String> {
    let f = Flags::parse(args)?;
    let dir = PathBuf::from(f.req("dir")?);
    check_dist(&dir, f.req("version")?, f.req("macos")? == "true")?;
    println!("release-check: all files there, checksums right");
    Ok(())
}

/// Writes what `main` holds after the release of `version`: its notes, the
/// cleared notes of the next one and the raised version. Returns `false`, and
/// changes nothing, when `main` is past that version already.
pub fn after_release(root: &Path, version: &str, date: &str) -> Result<bool, String> {
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    if util::workspace_version(&read(&root.join("Cargo.toml"))?)? != version {
        return Ok(false);
    }
    let tag = format!("v{version}");
    let released = match show(root, &tag, NEXT_NOTES)? {
        Some(next) => next,
        // A tag from before the nightly has only the notes of its version:
        // those lines are taken out of every block.
        None => {
            let own = show(root, &tag, &format!("docs/releases/{version}.md"))?
                .ok_or(format!("{tag} has no release notes"))?;
            ["summary", "safety", "changes", "tested"]
                .map(|n| format!("<!-- clear:{n} -->\n{own}\n<!-- /clear -->\n"))
                .concat()
        }
    };
    let own = root.join(format!("docs/releases/{version}.md"));
    if !own.exists() {
        std::fs::write(&own, notes_of(root, version, &tag)?)
            .map_err(|e| format!("{}: {e}", own.display()))?;
    }
    let next = root.join(NEXT_NOTES);
    let cleared = notes::clear(&read(&next)?, &released, version)?;
    std::fs::write(&next, cleared).map_err(|e| format!("{}: {e}", next.display()))?;
    version::bump_tree(root, &version::next_version(version)?, date)?;
    Ok(true)
}

/// `cargo xtask after-release --version V [--date YYYY-MM-DD]`: prints
/// `changed=true|false`.
pub fn run_after(args: Vec<String>) -> Result<(), String> {
    let f = Flags::parse(args)?;
    let date = f.opt("date").map_or_else(util::today, str::to_owned);
    let changed = after_release(util::workspace_root(), f.req("version")?, &date)?;
    println!("changed={changed}");
    Ok(())
}

#[cfg(test)]
mod tests;
