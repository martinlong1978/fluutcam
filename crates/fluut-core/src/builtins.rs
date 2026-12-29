// SPDX-License-Identifier: MIT OR Apache-2.0

//! The definitions that FluutCAM ships as files of the user (D06 §4.1a,
//! #226): posts with their mixins, machines, the starter tools and the line
//! font, in the folder `built-in` of the user folder.
//!
//! The program holds the originals. A file that says the same as an original
//! is not used: the program then takes its own, so that a folder that cannot
//! be written to, or that another version wrote, changes nothing. A file
//! that the user changed takes the place of the original, also when it has
//! an error: what uses it is then refused, and never made with the original.
//!
//! `originals.toml` in the folder says, for each file, which original it
//! came from and which FluutCAM wrote it. With it, [`Builtins::start`]
//! replaces the files that no one changed, and [`State`] tells a changed
//! file whose original has moved on. A file is judged by what it says, with
//! line endings made equal, and never by its date.
//!
//! Only [`Builtins::start`], [`Builtins::reset`], [`Builtins::keep_mine`] and
//! [`Builtins::save`] write. They hold the lock of the folder, and every file
//! is replaced whole. The window and the command line call `start` once;
//! tests do so with a folder of their own.

use crate::watch::LinkedFile;
use fluut_model::defs::{ChangedFile, Version as DefVersion, line_at, line_of};
use fluut_model::hash::sha256_hex;
use fluut_model::library::{DefKind, LayerKind, Library};
use fluut_model::machine::{BUILTIN_MACHINES, MACHINE_FORMAT};
use fluut_model::tools::{BUILTIN_TOOLS, TOOLS_FORMAT, ToolLibrary};
use fluut_model::{DefRef, DefStore, Diagnostic};
use fluut_post::{CompiledPost, POST_FORMAT, Post, resolve_post};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The folder in the user folder.
pub const FOLDER: &str = "built-in";
/// What says where each file came from.
pub const RECORD: &str = "originals.toml";
const RECORD_FORMAT: &str = "fluut.built-in/1";
/// Held while the files are written, and shared while they are read.
const LOCK: &str = ".lock";
/// How often a busy file or lock is tried again, and the wait between.
const PAUSE: Duration = Duration::from_millis(20);
const LOCK_TRIES: u32 = 250;
const FILE_TRIES: u32 = 5;
/// How deep the folder is searched for files that are not shipped.
const DEPTH: usize = 4;

/// The way out that the messages of this module give. A program with a
/// command for it says that instead.
pub const DELETE_REMEDY: &str = "delete the file and start FluutCAM again";

/// A definition with an error: what uses it is refused.
pub const CODE_BROKEN: &str = "def.builtin.broken";
/// A changed definition has a newer original.
pub const CODE_NEWER: &str = "def.builtin.newer";
/// A file in the folder that FluutCAM does not ship.
pub const CODE_UNKNOWN_FILE: &str = "def.builtin.unknown_file";
/// A key that FluutCAM does not know, in a changed tool library.
pub const CODE_UNKNOWN_KEY: &str = "def.builtin.unknown_key";

/// What a file defines.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    Post,
    Machine,
    Tools,
    Font,
}

impl Kind {
    fn folder(self) -> &'static str {
        match self {
            Kind::Post => "posts",
            Kind::Machine => "machines",
            Kind::Tools => "tools",
            Kind::Font => "fonts",
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Kind::Post => ".post.toml",
            Kind::Machine => ".machine.toml",
            Kind::Tools => ".tools.toml",
            Kind::Font => ".linefont",
        }
    }

    /// The `format` of the file, where it has one.
    fn format(self) -> Option<&'static str> {
        match self {
            Kind::Post => Some(POST_FORMAT),
            Kind::Machine => Some(MACHINE_FORMAT),
            Kind::Tools => Some(TOOLS_FORMAT),
            Kind::Font => None,
        }
    }
}

/// `text` as it is compared and used: without a byte order mark, and with
/// `\n` at the end of each line, whatever the editor wrote.
fn normal(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.replace("\r\n", "\n")
}

/// A definition as a version of FluutCAM ships it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Original {
    pub kind: Kind,
    /// `fluut/…`; unique among all kinds.
    pub id: String,
    pub text: Arc<str>,
    hash: String,
}

impl Original {
    fn new(kind: Kind, id: &str, text: &str) -> Original {
        let text = normal(text);
        Original {
            kind,
            id: id.to_owned(),
            hash: sha256_hex(text.as_bytes()),
            text: text.into(),
        }
    }

    /// The file below the folder, with `/`: `posts/mixin/inch.post.toml`.
    fn name(&self) -> String {
        let rest = self.id.strip_prefix("fluut/").unwrap_or(&self.id);
        format!("{}/{rest}{}", self.kind.folder(), self.kind.suffix())
    }

    /// The major version, which references name (`fluut/grbl@1`).
    fn version(&self) -> DefVersion {
        let table = self.text.parse::<toml::Table>().unwrap_or_default();
        let v = table.get("version").and_then(|v| v.as_str());
        v.and_then(|v| DefVersion::parse(v).ok())
            .unwrap_or(DefVersion { major: 1, minor: 0 })
    }
}

/// All that a version of FluutCAM ships.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Originals {
    version: Version,
    files: Vec<Original>,
}

impl Originals {
    /// Those of this FluutCAM.
    pub fn shipped() -> Arc<Originals> {
        static SHIPPED: OnceLock<Arc<Originals>> = OnceLock::new();
        let make = || {
            let posts = fluut_post::builtin::BUILTIN_POSTS.map(|(i, t)| (Kind::Post, i, t));
            let machines = BUILTIN_MACHINES.map(|(i, t)| (Kind::Machine, i, t));
            let tools = BUILTIN_TOOLS.map(|(i, t)| (Kind::Tools, i, t));
            let (id, font) = fluut_art::linefont::BUILTIN_FONT;
            let all = posts.into_iter().chain(machines).chain(tools);
            let all = all.chain([(Kind::Font, id, font)]);
            Arc::new(Originals::new(env!("CARGO_PKG_VERSION"), all))
        };
        SHIPPED.get_or_init(make).clone()
    }

    /// Those of version `version`, `(kind, id, text)` each: for tests of what
    /// an update does.
    pub fn new<'a>(
        version: &str,
        files: impl IntoIterator<Item = (Kind, &'a str, &'a str)>,
    ) -> Originals {
        let of = |(kind, id, text)| Original::new(kind, id, text);
        Originals {
            version: parse_version(version),
            files: files.into_iter().map(of).collect(),
        }
    }

    pub fn files(&self) -> &[Original] {
        &self.files
    }

    fn get(&self, id: &str) -> Option<&Original> {
        self.files.iter().find(|o| o.id == id)
    }
}

/// A version that cannot be read is older than all others.
fn parse_version(v: &str) -> Version {
    Version::parse(v).unwrap_or(Version::new(0, 0, 0))
}

/// Which original a file came from, and the FluutCAM that wrote it or whose
/// original the user has compared it with.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
struct Came {
    original: String,
    version: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
struct Record {
    #[serde(default)]
    format: String,
    /// By the name below the folder.
    #[serde(default)]
    files: BTreeMap<String, Came>,
}

impl Record {
    fn to_text(&self) -> String {
        let body = toml::to_string(self).unwrap_or_default();
        format!(
            "# FluutCAM writes this file: it says which original each file of this folder came\n\
             # from, so that an update replaces the files that you did not change, and no others.\n\
             {body}"
        )
    }
}

/// What a file is, by what it says.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum State {
    /// As FluutCAM ships it: the program uses its own original.
    Original,
    /// Not changed, but written by a newer FluutCAM. This one uses its own
    /// original, and leaves the file as it is.
    FromNewer,
    /// Not there. The original is used, and written at the next start.
    Missing,
    /// Changed by the user: the file is used.
    Changed {
        /// This FluutCAM has another original than the one the file was made
        /// from, or it is not known which one that was.
        newer_original: bool,
    },
}

impl State {
    pub fn is_changed(self) -> bool {
        matches!(self, State::Changed { .. })
    }
}

/// A shipped definition and its file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BuiltinFile {
    pub kind: Kind,
    pub id: String,
    pub path: PathBuf,
    pub state: State,
    /// The original of this FluutCAM.
    pub original: Arc<str>,
    /// The changed text that is used in place of the original.
    pub changed: Option<Arc<str>>,
    /// Why the changed file cannot be used, with the file and the line.
    pub problem: Option<String>,
    /// `sha256:<hex>` of the file as it was read; `None` when it could not.
    hash: Option<String>,
}

impl BuiltinFile {
    /// What is used: the changed text, else the original.
    pub fn text(&self) -> &str {
        self.changed.as_deref().unwrap_or(&self.original)
    }

    fn changed_file(&self) -> Option<ChangedFile> {
        let State::Changed { newer_original } = self.state else {
            return None;
        };
        Some(ChangedFile {
            id: self.id.clone(),
            file: self.path.display().to_string(),
            text: self.text().to_owned(),
            newer_original,
            error: self.problem.clone(),
        })
    }
}

/// What [`Builtins::start`] did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Started {
    /// Files that were not there.
    pub written: usize,
    /// Files of an older version that no one had changed.
    pub replaced: usize,
    /// Files that FluutCAM no longer ships, and no one had changed.
    pub removed: usize,
    /// Why a file, or the whole folder, could not be written. The program
    /// works without.
    pub error: Option<String>,
}

/// Why a change made in the window is not saved.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum SaveError {
    #[error("`{0}` is not a definition that FluutCAM ships")]
    Unknown(String),
    /// The file is no longer what the window had read.
    #[error("the file was changed outside this window")]
    ChangedOutside,
    /// The new text cannot be used; with the line.
    #[error("{0}")]
    Invalid(String),
    #[error("cannot write the file: {0}")]
    Failed(String),
}

/// The built-in layer of a library, read from the folder.
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    pub library: Library,
    /// Files with an error, changed files with a newer original, and files
    /// that are not shipped; all codes begin with `def.builtin.`.
    pub findings: Vec<Diagnostic>,
    pub files: Arc<Vec<BuiltinFile>>,
    /// The files with their hashes as read, for the window to look whether
    /// one changed since ([`crate::watch::Stamps`]).
    pub watched: Vec<LinkedFile>,
}

enum Read {
    Missing,
    Text {
        text: String,
        hash: String,
    },
    /// Why, and the hash of what is not text.
    Unreadable(String, Option<String>),
}

/// The folder of the shipped definitions, and the originals it is made from.
#[derive(Clone, Debug)]
pub struct Builtins {
    dir: PathBuf,
    originals: Arc<Originals>,
}

impl Builtins {
    /// Those in the user folder `user`. Reads and writes nothing yet.
    pub fn in_user_dir(user: &Path) -> Builtins {
        Builtins::with_originals(user, Originals::shipped())
    }

    /// As [`Builtins::in_user_dir`], for a FluutCAM that ships `originals`.
    pub fn with_originals(user: &Path, originals: Arc<Originals>) -> Builtins {
        Builtins {
            dir: user.join(FOLDER),
            originals,
        }
    }

    /// The folder `built-in`. It may not exist.
    pub fn folder(&self) -> &Path {
        &self.dir
    }

    /// Why nothing can be written to the folder, if nothing can; it is made
    /// if it is not there.
    pub fn write_error(&self) -> Option<String> {
        let probe = self.dir.join(".probe");
        let done = write_whole(&probe, "").and_then(|()| std::fs::remove_file(&probe));
        done.err().map(|e| e.to_string())
    }

    fn path(&self, name: &str) -> PathBuf {
        // One separator in messages, that of the system.
        name.split('/').fold(self.dir.clone(), |p, x| p.join(x))
    }

    /// Whether the FluutCAM that wrote `c` is newer than this one.
    fn is_older_than(&self, c: &Came) -> bool {
        let ours = &self.originals.version;
        ours.cmp_precedence(&parse_version(&c.version)).is_lt()
    }

    fn came_from(&self, o: &Original) -> Came {
        Came {
            original: o.hash.clone(),
            version: self.originals.version.to_string(),
        }
    }

    /// The record; empty when there is none or it cannot be read.
    fn record(&self) -> Record {
        let text = std::fs::read_to_string(self.dir.join(RECORD)).unwrap_or_default();
        toml::from_str::<Record>(&text)
            .ok()
            .filter(|r| r.format == RECORD_FORMAT)
            .unwrap_or(Record {
                format: RECORD_FORMAT.to_owned(),
                files: BTreeMap::new(),
            })
    }

    fn write_record(&self, r: &Record) -> io::Result<()> {
        write_whole(&self.dir.join(RECORD), &r.to_text())
    }

    /// The lock of the folder, held until the file is dropped: alone, or
    /// shared with others that read. `None` where files cannot be locked.
    fn lock(&self, alone: bool) -> io::Result<Option<File>> {
        let path = self.dir.join(LOCK);
        let f = if alone {
            std::fs::create_dir_all(&self.dir)?;
            let mut o = File::options();
            o.create(true).truncate(false).read(true).write(true);
            o.open(path)?
        } else {
            File::open(path)?
        };
        for _ in 0..LOCK_TRIES {
            let got = if alone {
                f.try_lock()
            } else {
                f.try_lock_shared()
            };
            match got {
                Ok(()) => return Ok(Some(f)),
                Err(TryLockError::WouldBlock) => std::thread::sleep(PAUSE),
                Err(TryLockError::Error(_)) => return Ok(None),
            }
        }
        Err(io::Error::other("another FluutCAM keeps the folder busy"))
    }

    fn judge(&self, o: &Original, read: &Read, came: Option<&Came>) -> State {
        let text = match read {
            Read::Missing => return State::Missing,
            Read::Text { text, .. } => text,
            // Nothing says that it is the original.
            Read::Unreadable(..) => {
                return State::Changed {
                    newer_original: false,
                };
            }
        };
        let hash = sha256_hex(text.as_bytes());
        match came {
            _ if hash == o.hash => State::Original,
            Some(c) if c.original == hash && self.is_older_than(c) => State::FromNewer,
            Some(c) if c.original == hash => State::Original,
            Some(c) => State::Changed {
                newer_original: c.original != o.hash && !self.is_older_than(c),
            },
            None => State::Changed {
                newer_original: true,
            },
        }
    }

    /// Once at the start of a program: writes the files that are missing,
    /// and replaces those of an older version that no one changed. A folder
    /// that cannot be written to costs a line in the log and nothing else.
    pub fn start(&self) -> Started {
        let done = self.write_files().unwrap_or_else(|e| Started {
            error: Some(e.to_string()),
            ..Started::default()
        });
        match &done.error {
            Some(e) => log::warn!(
                "the built-in definitions cannot be written to {}: {e}. FluutCAM uses its \
                 originals for those that are not there",
                self.dir.display()
            ),
            None if done.written + done.replaced + done.removed > 0 => log::info!(
                "built-in definitions in {}: {} written, {} replaced by newer ones, {} removed",
                self.dir.display(),
                done.written,
                done.replaced,
                done.removed
            ),
            None => {}
        }
        done
    }

    fn write_files(&self) -> io::Result<Started> {
        let _lock = self.lock(true)?;
        let before = self.record();
        let mut record = before.clone();
        let mut done = Started::default();
        let mut failed = None;
        for o in &self.originals.files {
            let name = o.name();
            let path = self.path(&name);
            let read = read(&path);
            let came = before.files.get(&name);
            let is_ours = matches!(&read, Read::Text { text, .. } if **text == *o.text);
            match self.judge(o, &read, came) {
                State::Changed { .. } | State::FromNewer => continue,
                State::Original if is_ours => {
                    // One that the user took from an older FluutCAM stays
                    // changed for the newer one.
                    if came.is_some_and(|c| self.is_older_than(c)) {
                        continue;
                    }
                }
                state => {
                    if let Err(e) = write_whole(&path, &o.text) {
                        failed.get_or_insert(e);
                        continue;
                    }
                    if state == State::Missing {
                        done.written += 1;
                    } else {
                        done.replaced += 1;
                    }
                }
            }
            record.files.insert(name, self.came_from(o));
        }
        // What this version ships no more. A newer one may ship it.
        let shipped = |name: &str| self.originals.files.iter().any(|o| o.name() == name);
        for (name, came) in &before.files {
            if shipped(name) || self.is_older_than(came) || !is_below(name) {
                continue;
            }
            let path = self.path(name);
            if let Read::Text { text, .. } = read(&path)
                && sha256_hex(text.as_bytes()) == came.original
            {
                if let Err(e) = std::fs::remove_file(&path) {
                    failed.get_or_insert(e);
                    continue;
                }
                done.removed += 1;
            }
            record.files.remove(name);
        }
        // Last: a stop before this leaves files that are known by what they
        // say.
        if record != before {
            self.write_record(&record)?;
        }
        done.error = failed.map(|e| e.to_string());
        Ok(done)
    }

    /// Every shipped definition with its file, in the order of the originals.
    pub fn list(&self) -> Vec<BuiltinFile> {
        // Without a lock where there is none: each file is whole anyway.
        let _lock = self.lock(false).ok().flatten();
        let record = self.record();
        let of = |o: &Original| self.file(o, record.files.get(&o.name()));
        self.originals.files.iter().map(of).collect()
    }

    fn file(&self, o: &Original, came: Option<&Came>) -> BuiltinFile {
        let path = self.path(&o.name());
        let read = read(&path);
        let state = self.judge(o, &read, came);
        let shown = |(line, msg): (Option<usize>, String)| match line {
            Some(n) => format!("{}:{n}: {msg}", path.display()),
            None => format!("{}: {msg}", path.display()),
        };
        let (changed, problem, hash) = match read {
            Read::Missing => (None, None, None),
            Read::Unreadable(why, hash) => {
                let msg = format!("the file cannot be read: {why}");
                (Some("".into()), Some(shown((None, msg))), hash)
            }
            Read::Text { text, hash } if state.is_changed() => {
                let problem = check(o, &text).err().map(shown);
                (Some(text.into()), problem, Some(hash))
            }
            Read::Text { hash, .. } => (None, None, Some(hash)),
        };
        BuiltinFile {
            kind: o.kind,
            id: o.id.clone(),
            path,
            state,
            original: o.text.clone(),
            changed,
            problem,
            hash,
        }
    }

    /// The built-in layer: the originals, and the changed files in the place
    /// of theirs. Writes nothing.
    pub fn load(&self) -> Loaded {
        let files = self.list();
        let mut library = Library::new();
        let mut findings = Vec::new();
        for (o, f) in self.originals.files.iter().zip(&files) {
            findings.extend(add(&mut library, o, f));
        }
        for f in files.iter().filter(|f| f.state.is_changed()) {
            let found = f.problem.clone().or_else(|| does_not_load(&library, f));
            // One file with an error is one message, whatever it is part of.
            let known = |p: &String| findings.iter().any(|d: &Diagnostic| d.message.contains(p));
            if let Some(p) = found.filter(|p| !known(p)) {
                findings.push(Diagnostic::warning(
                    CODE_BROKEN,
                    format!(
                        "{p}. FluutCAM does not take its original in the place of a file that you \
                         changed: all that needs `{}` is refused until you correct the file. To \
                         get the original back, {DELETE_REMEDY}",
                        f.id
                    ),
                ));
            }
            if f.state
                == (State::Changed {
                    newer_original: true,
                })
            {
                findings.push(Diagnostic::warning(
                    CODE_NEWER,
                    format!(
                        "{}: you changed this file, and this FluutCAM has a newer original of \
                         `{}`, which may correct an error. Your file stays and is used. To take \
                         the new original, {DELETE_REMEDY}",
                        f.path.display(),
                        f.id
                    ),
                ));
            }
        }
        findings.extend(self.strays());
        let watched = self.watched(&files);
        Loaded {
            library,
            findings,
            files: Arc::new(files),
            watched,
        }
    }

    fn watched(&self, files: &[BuiltinFile]) -> Vec<LinkedFile> {
        let record = self.dir.join(RECORD);
        let last = LinkedFile {
            source: RECORD.to_owned(),
            hash: std::fs::read(&record).ok().map(|b| sha256_hex(&b)),
            path: record,
        };
        let of = |f: &BuiltinFile| LinkedFile {
            source: f.id.clone(),
            path: f.path.clone(),
            hash: f.hash.clone(),
        };
        files.iter().map(of).chain([last]).collect()
    }

    /// A message for each definition file that FluutCAM does not ship: it is
    /// not used. One that a newer FluutCAM wrote is no one's mistake.
    fn strays(&self) -> Vec<Diagnostic> {
        let record = self.record();
        let newer = record.files.iter().filter(|(_, c)| self.is_older_than(c));
        let mut known: Vec<String> = newer.map(|(n, _)| n.clone()).collect();
        known.extend(self.originals.files.iter().map(Original::name));
        known.push(RECORD.to_owned());
        let same = |a: &str, b: &str| {
            if cfg!(any(windows, target_os = "macos")) {
                a.eq_ignore_ascii_case(b)
            } else {
                a == b
            }
        };
        let mut found = Vec::new();
        definition_files(&self.dir, "", DEPTH, &mut found);
        found.retain(|n| !known.iter().any(|k| same(k, n)));
        found.sort();
        let own = self.dir.parent().unwrap_or(&self.dir);
        let message = |n: &String| {
            Diagnostic::warning(
                CODE_UNKNOWN_FILE,
                format!(
                    "{}: FluutCAM ships no such file, and does not use it. This folder is for the \
                     definitions that FluutCAM brings, under their own names. Put your own in the \
                     folders `posts`, `machines`, `tools` and `templates` of {}, with an id of \
                     your own",
                    self.path(n).display(),
                    own.display()
                ),
            )
        };
        found.iter().map(message).collect()
    }

    /// The line font: the changed file, else the original.
    pub fn line_font(&self) -> Result<fluut_art::Font, String> {
        let files = self.list();
        let Some(f) = files.into_iter().find(|f| f.kind == Kind::Font) else {
            return Ok(fluut_art::Font::builtin_line());
        };
        match &f.problem {
            Some(p) => Err(p.clone()),
            None => fluut_art::Font::from_bytes(f.text().as_bytes().to_vec(), 0)
                .map_err(|e| e.to_string()),
        }
    }

    fn original(&self, id: &str) -> Result<&Original, SaveError> {
        self.originals
            .get(id)
            .ok_or_else(|| SaveError::Unknown(id.to_owned()))
    }

    /// Puts the original of this FluutCAM back in the place of the file of
    /// `id`, whatever the file says.
    pub fn reset(&self, id: &str) -> Result<(), SaveError> {
        let o = self.original(id)?;
        let _lock = self.lock(true).map_err(failed)?;
        write_whole(&self.path(&o.name()), &o.text).map_err(failed)?;
        self.came_now(o).map_err(failed)
    }

    /// The user has seen the newer original of `id` and keeps the changed
    /// file: no notice until the original changes again.
    pub fn keep_mine(&self, id: &str) -> Result<(), SaveError> {
        let o = self.original(id)?;
        let _lock = self.lock(true).map_err(failed)?;
        let name = o.name();
        let record = self.record();
        let came = record.files.get(&name);
        let state = self.judge(o, &read(&self.path(&name)), came);
        // A newer FluutCAM's record stays: it knows a newer original.
        if state.is_changed() && !came.is_some_and(|c| self.is_older_than(c)) {
            self.came_now(o).map_err(failed)?;
        }
        Ok(())
    }

    /// Saves a change of `id` made in the window: `text` in the place of
    /// `before`, the text ([`BuiltinFile::text`]) that the change was made
    /// from. Refused when the file says something else by now, and when
    /// `text` cannot be used.
    pub fn save(&self, id: &str, before: &str, text: &str) -> Result<(), SaveError> {
        let o = self.original(id)?;
        let text = normal(text);
        check(o, &text).map_err(|(line, msg)| {
            let line = line.map_or_else(String::new, |n| format!("line {n}: "));
            SaveError::Invalid(format!("{line}{msg}"))
        })?;
        let _lock = self.lock(true).map_err(failed)?;
        let name = o.name();
        let record = self.record();
        let now = self.file(o, record.files.get(&name));
        if now.text() != normal(before) {
            return Err(SaveError::ChangedOutside);
        }
        write_whole(&self.path(&name), &text).map_err(failed)?;
        // The first change is made from this FluutCAM's original.
        if now.state.is_changed() {
            return Ok(());
        }
        self.came_now(o).map_err(failed)
    }

    /// Records that the file of `o` came from, or was compared with, the
    /// original of this FluutCAM.
    fn came_now(&self, o: &Original) -> io::Result<()> {
        let mut record = self.record();
        record.files.insert(o.name(), self.came_from(o));
        self.write_record(&record)
    }
}

/// `name`, as the record gives it, is a file below the folder.
fn is_below(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    parts.all(|c| matches!(c, std::path::Component::Normal(_)))
}

fn failed(e: io::Error) -> SaveError {
    SaveError::Failed(e.to_string())
}

fn read(path: &Path) -> Read {
    for n in 1.. {
        let e = match std::fs::read(path) {
            Ok(b) => {
                let hash = sha256_hex(&b);
                return match String::from_utf8(b) {
                    Ok(t) => Read::Text {
                        text: normal(&t),
                        hash,
                    },
                    Err(_) => Read::Unreadable("it is not UTF-8 text".to_owned(), Some(hash)),
                };
            }
            Err(e) => e,
        };
        if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) {
            return Read::Missing;
        }
        // An editor or a virus scanner may hold it for a moment.
        if n == FILE_TRIES {
            return Read::Unreadable(e.to_string(), None);
        }
        std::thread::sleep(PAUSE);
    }
    unreachable!("the loop returns")
}

/// Writes `text` to `path` so that others see the old file or the new one,
/// and never a part.
fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.{}-{n}.tmp", std::process::id()));
    let put = || {
        let mut f = File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_data()?;
        drop(f);
        for _ in 1..FILE_TRIES {
            match std::fs::rename(&tmp, path) {
                Err(e) if e.kind() == ErrorKind::PermissionDenied => std::thread::sleep(PAUSE),
                done => return done,
            }
        }
        std::fs::rename(&tmp, path)
    };
    let done = put();
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// The names below `dir` of the files that look like definitions.
fn definition_files(dir: &Path, below: &str, depth: usize, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = format!("{below}{}", e.file_name().to_string_lossy());
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() && depth > 1 {
            definition_files(&e.path(), &format!("{name}/"), depth - 1, out);
        } else if !t.is_dir() && (name.ends_with(".toml") || name.ends_with(".linefont")) {
            out.push(name);
        }
    }
}

/// Whether `text` can stand in the place of the original `o`: that it can be
/// read, and that it is still the same definition. Else the line, where it is
/// known, and why.
fn check(o: &Original, text: &str) -> Result<(), (Option<usize>, String)> {
    let Some(format) = o.kind.format() else {
        return match fluut_art::linefont::parse(text.as_bytes()) {
            Ok(_) => Ok(()),
            Err(e) => Err((Some(e.line), e.what)),
        };
    };
    let table = text.parse::<toml::Table>().map_err(|e| {
        let line = e.span().map(|s| line_at(text, s.start));
        (line, e.message().to_owned())
    })?;
    let at = |key: &str, msg: String| (line_of(text, key), msg);
    for (key, want) in [("format", format), ("id", o.id.as_str())] {
        let has = table.get(key);
        if has.and_then(|v| v.as_str()) != Some(want) {
            let has = has.map_or("missing".to_owned(), |v| format!("`{v}`"));
            let msg = format!("`{key}` is {has}, and must stay \"{want}\"");
            return Err(at(key, msg));
        }
    }
    let major = o.version().major;
    let version = match table.get("version") {
        None if o.kind == Kind::Tools => Ok(DefVersion { major: 1, minor: 0 }),
        v => {
            let text = v.and_then(|v| v.as_str()).unwrap_or_default();
            DefVersion::parse(text).map_err(|e| at("version", e.to_string()))
        }
    }?;
    if version.major != major {
        let msg = format!(
            "`version` is {version}, and its first number must stay {major}: projects and other \
             definitions name `{}@{major}`",
            o.id
        );
        return Err(at("version", msg));
    }
    if o.kind == Kind::Tools {
        ToolLibrary::parse(text).map_err(|e| (line_in(&e), last_lines(&e)))?;
    }
    Ok(())
}

/// The line that a message of the TOML reader names.
fn line_in(msg: &str) -> Option<usize> {
    let rest = msg.split("at line ").nth(1)?;
    let digits = rest.split(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok()
}

/// A message of the TOML reader without the picture of the line.
fn last_lines(msg: &str) -> String {
    let picture =
        |l: &&str| l.starts_with("TOML parse error") || l.contains(" | ") || l.ends_with(" |");
    let lines: Vec<&str> = msg.lines().filter(|l| !picture(l)).collect();
    lines.join(" ").trim().to_owned()
}

/// Adds the definition of `f` to the library: the original `o`, or the
/// changed file.
fn add(library: &mut Library, o: &Original, f: &BuiltinFile) -> Vec<Diagnostic> {
    let kind = match o.kind {
        Kind::Post => DefKind::Post,
        Kind::Machine => DefKind::Machine,
        Kind::Tools => return add_tools(library, o, f),
        // No library has fonts: see `Builtins::line_font`.
        Kind::Font => return Vec::new(),
    };
    match f.changed_file() {
        None => library
            .add(kind, LayerKind::BuiltIn, &o.id, &o.text)
            .unwrap_or_else(|e| panic!("built-in {}: {e}", o.id)),
        Some(c) => library
            .add_changed(kind, o.version(), c)
            .unwrap_or_else(|e| panic!("built-in {}, checked before: {e}", o.id)),
    }
    Vec::new()
}

fn add_tools(library: &mut Library, o: &Original, f: &BuiltinFile) -> Vec<Diagnostic> {
    let parse = |text: &str| {
        ToolLibrary::parse(text).unwrap_or_else(|e| panic!("built-in tools {}: {e}", o.id))
    };
    let Some(c) = f.changed_file() else {
        library
            .add_tools(LayerKind::BuiltIn, parse(&o.text).0)
            .unwrap_or_else(|e| panic!("built-in tools {}: {e}", o.id));
        return Vec::new();
    };
    if c.error.is_some() {
        library.add_changed_tools(None, c);
        return Vec::new();
    }
    let (lib, unknown) = parse(&c.text);
    let of = |w: String| Diagnostic::warning(CODE_UNKNOWN_KEY, c.says(None, &w));
    let found = unknown.into_iter().map(of).collect();
    library.add_changed_tools(Some(lib), c);
    found
}

/// Why the changed definition `f`, which can be read, is no post or machine
/// that works. A mixin shows that only in a post. A definition that needs one
/// of the user's own is not looked at here: those are not loaded yet.
fn does_not_load(library: &Library, f: &BuiltinFile) -> Option<String> {
    let kind = match f.kind {
        Kind::Post if !f.id.contains("/mixin/") => DefKind::Post,
        Kind::Machine => DefKind::Machine,
        _ => return None,
    };
    let r = DefRef::parse(&f.id).ok()?;
    let store = library.mem_store(kind);
    let def = store.lookup(&r).ok()?;
    let mixins = def.table.get("mixins").and_then(|v| v.as_array());
    let mut needs = mixins.into_iter().flatten().chain(def.table.get("extends"));
    if needs.any(|v| v.as_str().is_some_and(|s| !s.starts_with("fluut/"))) {
        return None;
    }
    if kind == DefKind::Machine {
        return library.machine(&r).err().map(|e| e.to_string());
    }
    let resolved = match resolve_post(&store, &r, None) {
        Ok(p) => p,
        Err(e) => return Some(e.to_string()),
    };
    match Post::load(&resolved) {
        Err(e) => Some(resolved.place(&e.to_string())),
        Ok(p) => CompiledPost::compile(p).err().map(|e| {
            let e: Vec<String> = e.iter().map(ToString::to_string).collect();
            resolved.place(&e.join("; "))
        }),
    }
}
