// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edit journal, `name.fluut-autosave` (D06 §7.3).
//!
//! ```text
//! header:  "FLUJ" | u16 version (LE) | SHA-256 of the project file (32 bytes)
//! records: u32 length (LE) | postcard(Record) | u32 crc32 of the payload (LE)
//! ```
//!
//! A record is appended after every apply, undo and redo. Recovery replays
//! the records up to the first that is cut off or fails its check, onto
//! the project file the header names.
//!
//! An edit that has to wait, because a calculation has the project, is
//! written down too while it waits ([`Waiting`], #154). When it has been
//! made, or refused, a second record says so, and its own records count.

use crate::edit::Edit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub const MAGIC: &[u8; 4] = b"FLUJ";
pub const VERSION: u16 = 1;
const HEADER_LEN: usize = 4 + 2 + 32;
/// Larger records are treated as damage.
const MAX_RECORD: usize = 64 << 20;
/// At most one `fsync` per second (D06 §7.3).
pub const SYNC_INTERVAL_MS: u64 = 1000;

/// One journal entry.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Record {
    Edit(Edit),
    Undo,
    Redo,
    /// An edit that waits to be made, by its number.
    Waiting(u64, Edit),
    /// The waiting edits up to this number have been made or refused.
    Settled(u64),
}

/// SHA-256 of a project file's bytes, as the journal header holds it.
pub fn file_hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// The journal path of a project file: `name.fluut-autosave`.
pub fn journal_path(project: &Path) -> PathBuf {
    let mut s = project.as_os_str().to_owned();
    s.push("-autosave");
    PathBuf::from(s)
}

fn header(hash: &[u8; 32]) -> Vec<u8> {
    let mut h = Vec::with_capacity(HEADER_LEN);
    h.extend_from_slice(MAGIC);
    h.extend_from_slice(&VERSION.to_le_bytes());
    h.extend_from_slice(hash);
    h
}

/// Encodes one record with its length and check.
pub fn encode(r: &Record) -> Vec<u8> {
    let payload = postcard::to_allocvec(r).expect("records always serialize");
    let mut out = Vec::with_capacity(payload.len() + 8);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(&crc32fast::hash(&payload).to_le_bytes());
    out
}

/// The records of a journal for the project file with `hash`: `None` when
/// the header is damaged or names another file, else every record up to
/// the first damaged one.
pub fn decode(bytes: &[u8], hash: &[u8; 32]) -> Option<Vec<Record>> {
    if bytes.len() < HEADER_LEN || bytes[..HEADER_LEN] != header(hash)[..] {
        return None;
    }
    let mut out = Vec::new();
    let mut at = HEADER_LEN;
    while let Some(len) = bytes.get(at..at + 4) {
        let n = u32::from_le_bytes(len.try_into().ok()?) as usize;
        if n > MAX_RECORD {
            break;
        }
        let (Some(payload), Some(crc)) = (
            bytes.get(at + 4..at + 4 + n),
            bytes.get(at + 4 + n..at + 8 + n),
        ) else {
            break;
        };
        if crc32fast::hash(payload).to_le_bytes() != crc {
            break;
        }
        let Ok(r) = postcard::from_bytes::<Record>(payload) else {
            break;
        };
        out.push(r);
        at += 8 + n;
    }
    Some(out)
}

/// The records to replay onto the project file with `hash`, if a journal
/// for it exists at `path` and holds any.
pub fn recover(path: &Path, hash: &[u8; 32]) -> io::Result<Option<Vec<Record>>> {
    let mut bytes = Vec::new();
    match File::open(path) {
        Ok(mut f) => f.read_to_end(&mut bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(decode(&bytes, hash)
        .map(open_records)
        .filter(|r| !r.is_empty()))
}

/// The records to replay: those of what was done, then the edits that still
/// waited.
fn open_records(records: Vec<Record>) -> Vec<Record> {
    let settled = records
        .iter()
        .filter_map(|r| match r {
            Record::Settled(n) => Some(*n),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let (mut done, mut waiting) = (Vec::new(), Vec::new());
    for r in records {
        match r {
            Record::Settled(_) => {}
            Record::Waiting(n, _) if n <= settled => {}
            Record::Waiting(..) => waiting.push(r),
            _ => done.push(r),
        }
    }
    done.append(&mut waiting);
    done
}

/// Removes the journal at `path`, if there is one. Used when the user
/// discards a recovery, and when a project is closed without saving.
pub fn discard(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The file of a journal and what waits in it.
#[derive(Debug)]
struct Inner {
    /// `None` once the journal has ended.
    file: Option<File>,
    path: PathBuf,
    /// Records written since the last sync.
    dirty: bool,
    /// The edits that wait, by number, the oldest first.
    waiting: Vec<(u64, Edit)>,
    /// The waiting edits up to this number have been made or refused.
    settled: u64,
}

impl Inner {
    fn append(&mut self, r: &Record) -> io::Result<()> {
        if let Some(f) = &mut self.file {
            f.write_all(&encode(r))?;
            self.dirty = true;
        }
        Ok(())
    }

    /// Starts over at `path` for the project file with `hash`, with only
    /// the edits that still wait.
    fn restart(&mut self, path: &Path, hash: &[u8; 32]) -> io::Result<()> {
        self.file = Some(started(path, hash)?);
        self.path = path.to_owned();
        self.dirty = false;
        for (n, e) in self.waiting.clone() {
            self.append(&Record::Waiting(n, e))?;
        }
        Ok(())
    }

    fn sync(&mut self) -> io::Result<()> {
        if let Some(f) = &self.file {
            f.sync_data()?;
        }
        self.dirty = false;
        Ok(())
    }
}

/// A new journal file with its header.
fn started(path: &Path, hash: &[u8; 32]) -> io::Result<File> {
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)?;
    file.write_all(&header(hash))?;
    file.sync_all()?;
    Ok(file)
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An open journal file. It ends when this is dropped.
#[derive(Debug)]
pub struct Journal {
    inner: Arc<Mutex<Inner>>,
    last_sync_ms: Option<u64>,
}

impl Drop for Journal {
    fn drop(&mut self) {
        // A [`Waiting`] may live on; the file must not stay open for it.
        lock(&self.inner).file = None;
    }
}

impl Journal {
    /// Starts a new journal for the project file with `hash`, replacing
    /// any old one.
    pub fn create(path: &Path, hash: &[u8; 32]) -> io::Result<Journal> {
        Ok(Journal {
            inner: Arc::new(Mutex::new(Inner {
                file: Some(started(path, hash)?),
                path: path.to_owned(),
                dirty: false,
                waiting: Vec::new(),
                settled: 0,
            })),
            last_sync_ms: None,
        })
    }

    pub fn path(&self) -> PathBuf {
        lock(&self.inner).path.clone()
    }

    /// Where edits that wait are written down, from any thread.
    pub fn waiting(&self) -> Waiting {
        Waiting(self.inner.clone())
    }

    /// The waiting edits up to number `n` have been made, and their records
    /// are written, or were refused.
    pub fn settle(&mut self, n: u64) -> io::Result<()> {
        let mut j = lock(&self.inner);
        j.settled = j.settled.max(n);
        let before = j.waiting.len();
        j.waiting.retain(|(w, _)| *w > n);
        if j.waiting.len() == before {
            return Ok(());
        }
        j.append(&Record::Settled(n))
    }

    /// Appends one record (not yet synced).
    pub fn append(&mut self, r: &Record) -> io::Result<()> {
        lock(&self.inner).append(r)
    }

    /// Syncs if records were written and the last sync is at least
    /// [`SYNC_INTERVAL_MS`] old. Returns whether it synced.
    pub fn sync_if_due(&mut self, now_ms: u64) -> io::Result<bool> {
        let due = self
            .last_sync_ms
            .is_none_or(|t| now_ms.saturating_sub(t) >= SYNC_INTERVAL_MS);
        if !due || !lock(&self.inner).dirty {
            return Ok(false);
        }
        self.sync()?;
        self.last_sync_ms = Some(now_ms);
        Ok(true)
    }

    pub fn sync(&mut self) -> io::Result<()> {
        lock(&self.inner).sync()
    }

    /// Moves the journal to `path` for the project file `hash`, with only
    /// what still waits (a Save as); the old file is removed.
    pub fn move_to(&mut self, path: &Path, hash: &[u8; 32]) -> io::Result<()> {
        let mut j = lock(&self.inner);
        let old = j.path.clone();
        j.restart(path, hash)?;
        if old != path {
            discard(&old)?;
        }
        Ok(())
    }

    /// Starts the journal over after a save, for the new file `hash`, with
    /// only what still waits.
    pub fn reset(&mut self, hash: &[u8; 32]) -> io::Result<()> {
        let mut j = lock(&self.inner);
        let path = j.path.clone();
        j.restart(&path, hash)
    }
}

/// Writes down the edits that wait for their turn in a journal, so that a
/// crash before that does not lose them (#154). Numbers go up, and the
/// edits are made in their order. It does nothing once the journal ended.
#[derive(Clone, Debug)]
pub struct Waiting(Arc<Mutex<Inner>>);

impl Waiting {
    /// The edits up to this number wait no more.
    pub fn settled(&self) -> u64 {
        lock(&self.0).settled
    }

    /// Whether both write to one journal.
    pub fn is_same(&self, other: &Waiting) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Writes down edit `n`, to the disk, unless it has had its turn.
    pub fn add(&self, n: u64, edit: &Edit) -> io::Result<()> {
        let mut j = lock(&self.0);
        if n <= j.settled || j.file.is_none() {
            return Ok(());
        }
        j.append(&Record::Waiting(n, edit.clone()))?;
        j.waiting.push((n, edit.clone()));
        j.sync()
    }
}
