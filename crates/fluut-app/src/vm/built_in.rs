// SPDX-License-Identifier: MIT OR Apache-2.0

//! The definitions that FluutCAM ships, as the Machines, Posts and Tools
//! windows change them (#226): their marks, the commands on them, where a
//! change is written and the line differences from the original. No `egui`
//! here.

use super::machines::write_atomic;
use crate::text::{tr, tr_args};
use fluut_core::builtins::{BuiltinFile, Builtins, SaveError, State};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a change of a definition is written to.
#[derive(Clone, Debug)]
pub enum Target {
    /// A file of the user's own.
    File(PathBuf),
    /// The file of a shipped definition.
    BuiltIn {
        builtins: Builtins,
        id: String,
        path: PathBuf,
    },
}

/// Why nothing was written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WriteError {
    /// The file no longer says what it was read as.
    Changed,
    /// Text for the user.
    Failed(String),
}

impl Target {
    pub fn path(&self) -> &Path {
        match self {
            Target::File(path) | Target::BuiltIn { path, .. } => path,
        }
    }

    /// The text that is used now.
    pub fn read(&self) -> Result<String, String> {
        match self {
            Target::File(path) => std::fs::read_to_string(path).map_err(|e| e.to_string()),
            Target::BuiltIn { builtins, id, .. } => {
                let f = builtins.list().into_iter().find(|f| &f.id == id);
                f.map(|f| f.text().to_owned()).ok_or_else(|| id.clone())
            }
        }
    }

    /// Writes `new` in the place of `before`, the text of [`Target::read`]
    /// that the change was made from.
    pub fn write(&self, before: &str, new: &str) -> Result<(), WriteError> {
        match self {
            Target::File(path) => {
                write_atomic(path, new).map_err(|e| WriteError::Failed(e.to_string()))
            }
            Target::BuiltIn { builtins, id, .. } => {
                builtins.save(id, before, new).map_err(|e| match e {
                    SaveError::ChangedOutside => WriteError::Changed,
                    SaveError::Invalid(why) => WriteError::Failed(why),
                    e => WriteError::Failed(e.to_string()),
                })
            }
        }
    }
}

/// A shipped definition as an editor changes it.
#[derive(Clone, Debug)]
pub struct Opened {
    pub target: Target,
    /// The text that the editor shows, or saved last.
    pub text: String,
    /// The text that the window's snapshot had when it was last looked at.
    pub seen: String,
}

impl Opened {
    pub fn new(target: Target, text: &str) -> Opened {
        Opened {
            target,
            text: text.to_owned(),
            seen: text.to_owned(),
        }
    }

    /// Whether the snapshot's `now` is a change that the editor does not show.
    pub fn follows(&self, now: &str) -> bool {
        now != self.seen && now != self.text
    }
}

/// The shipped definitions as a window sees them.
#[derive(Clone, Debug, Default)]
pub struct BuiltIns {
    pub files: Arc<Vec<BuiltinFile>>,
    /// `None` without a user folder.
    pub folder: Option<Builtins>,
    /// Why nothing can be changed, if nothing can.
    pub off: Option<String>,
}

impl BuiltIns {
    /// `files` as the window's library was read, `user` the user folder and
    /// `write_error` why its `built-in` folder cannot be written to.
    pub fn new(
        files: Arc<Vec<BuiltinFile>>,
        user: Option<&Path>,
        write_error: Option<&str>,
    ) -> BuiltIns {
        let folder = user
            .map(Builtins::in_user_dir)
            .filter(|_| !files.is_empty());
        let off = match (&folder, write_error) {
            (None, _) => Some(tr("built-in-off-no-folder")),
            (Some(b), Some(why)) => {
                let folder = b.folder().display().to_string();
                let args = [("folder", folder.as_str()), ("reason", why)];
                Some(tr_args("built-in-off-not-writable", &args))
            }
            (Some(_), None) => None,
        };
        BuiltIns { files, folder, off }
    }

    pub fn file(&self, id: &str) -> Option<&BuiltinFile> {
        self.files.iter().find(|f| f.id == id)
    }

    /// Where a change of `id` goes; `None` while nothing can be changed.
    pub fn target(&self, id: &str) -> Option<Target> {
        let f = self.file(id).filter(|_| self.off.is_none())?;
        Some(Target::BuiltIn {
            builtins: self.folder.clone()?,
            id: f.id.clone(),
            path: f.path.clone(),
        })
    }
}

/// A command on the definition selected in a window. The button row of the
/// pane and the menu of its row in the list are made from [`commands`]
/// (#27).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum BuiltInCommand {
    Differences,
    TakeNew,
    KeepMine,
    Reset,
    ShowInFolder,
}

impl BuiltInCommand {
    pub fn label_id(self) -> &'static str {
        match self {
            BuiltInCommand::Differences => "built-in-differences",
            BuiltInCommand::TakeNew => "built-in-take-new",
            BuiltInCommand::KeepMine => "built-in-keep-mine",
            BuiltInCommand::Reset => "built-in-reset",
            BuiltInCommand::ShowInFolder => "built-in-show-in-folder",
        }
    }

    pub fn help_id(self) -> &'static str {
        match self {
            BuiltInCommand::Differences => "built-in-differences-help",
            BuiltInCommand::TakeNew => "built-in-take-new-help",
            BuiltInCommand::KeepMine => "built-in-keep-mine-help",
            BuiltInCommand::Reset => "built-in-reset-help",
            BuiltInCommand::ShowInFolder => "built-in-show-in-folder-help",
        }
    }
}

/// The commands of a definition that is a file, and whether each can be run:
/// `built_in` is its file when FluutCAM ships it, `writable` whether such
/// files can be changed.
pub fn commands(built_in: Option<&BuiltinFile>, writable: bool) -> Vec<(BuiltInCommand, bool)> {
    let mut v = Vec::new();
    if let Some(f) = built_in {
        let changed = f.state.is_changed();
        v.push((BuiltInCommand::Differences, changed));
        if is_newer(f) {
            v.push((BuiltInCommand::TakeNew, writable));
            v.push((BuiltInCommand::KeepMine, writable));
        }
        v.push((BuiltInCommand::Reset, changed && writable));
    }
    v.push((BuiltInCommand::ShowInFolder, true));
    v
}

/// The user changed the file, and FluutCAM has another original since.
pub fn is_newer(f: &BuiltinFile) -> bool {
    f.state
        == State::Changed {
            newer_original: true,
        }
}

/// What a line of the differences is.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum LineKind {
    Same,
    /// In the original only.
    Removed,
    /// In the file only.
    Added,
}

impl LineKind {
    pub fn mark(self) -> char {
        match self {
            LineKind::Same => ' ',
            LineKind::Removed => '-',
            LineKind::Added => '+',
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DiffLine {
    pub kind: LineKind,
    /// The line in the original, from 1.
    pub old: Option<usize>,
    /// The line in the file.
    pub new: Option<usize>,
    pub text: String,
}

/// `old` and `new` as one list of lines: those of the longest common
/// subsequence once, the others as removed or added, the removed first.
pub fn diff(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    // What the two begin and end with needs no table.
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (am, bm) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    // `len[i][j]`: the common length of `am[i..]` and `bm[j..]`.
    let width = bm.len() + 1;
    let mut len = vec![0u32; (am.len() + 1) * width];
    for i in (0..am.len()).rev() {
        for j in (0..bm.len()).rev() {
            len[i * width + j] = if am[i] == bm[j] {
                len[(i + 1) * width + j + 1] + 1
            } else {
                len[(i + 1) * width + j].max(len[i * width + j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let mut put = |kind, i: Option<usize>, j: Option<usize>| {
        let text = i.map_or_else(|| j.map(|j| b[j]), |i| Some(a[i]));
        out.push(DiffLine {
            kind,
            old: i.map(|i| i + 1),
            new: j.map(|j| j + 1),
            text: text.unwrap_or_default().to_owned(),
        });
    };
    for k in 0..head {
        put(LineKind::Same, Some(k), Some(k));
    }
    let (mut i, mut j) = (0, 0);
    while i < am.len() || j < bm.len() {
        if i < am.len() && j < bm.len() && am[i] == bm[j] {
            put(LineKind::Same, Some(head + i), Some(head + j));
            (i, j) = (i + 1, j + 1);
        } else if i < am.len()
            && (j == bm.len() || len[(i + 1) * width + j] >= len[i * width + j + 1])
        {
            put(LineKind::Removed, Some(head + i), None);
            i += 1;
        } else {
            put(LineKind::Added, None, Some(head + j));
            j += 1;
        }
    }
    for k in 0..tail {
        let (i, j) = (a.len() - tail + k, b.len() - tail + k);
        put(LineKind::Same, Some(i), Some(j));
    }
    out
}

#[cfg(test)]
mod tests;
