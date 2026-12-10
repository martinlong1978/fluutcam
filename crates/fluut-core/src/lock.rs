// SPDX-License-Identifier: MIT OR Apache-2.0

//! The project lock, `name.fluut.lock` beside the project (spec 01 §1.9,
//! D06 §7.4): one writer per project file.
//!
//! The lock file holds who has the project open (FluutCAM version, user,
//! host, process id, start time and a token) as TOML. While the project is
//! open, the owner holds an operating-system lock on that file (a shared
//! `flock` on Unix, `LockFileEx` on Windows). The operating system drops it
//! when the process ends in any way, a crash included, and also does so on
//! network shares that support byte-range locks (SMB, NFSv4). So:
//!
//! - the file's lock is held: another process has the project open (held);
//! - the file exists but its lock is free: its owner ended without
//!   removing it (a crash). That lock is stale and is taken over.
//!
//! The process id is that of the process that holds the file, which is the
//! window itself, also when a watcher process starts the window. Stale
//! detection does not depend on it: it is only shown to the user, and used
//! where the file system cannot lock (below).
//!
//! The owner takes the file's lock exclusively, writes its details, then
//! holds the lock shared so that others can read who it is (Windows forbids
//! reading a range locked exclusively). It reads the file back: if another
//! opener wrote in between, the lock is theirs. On release the owner
//! removes the file while it still holds the lock.
//!
//! A file system that cannot lock files at all (`Unsupported`) falls back
//! to the details: a lock on this host whose process has ended (where that
//! can be checked) is stale; one on another host cannot be checked
//! ([`LockError::Unknown`]), and the user may take it over.

use serde::{Deserialize, Serialize};
use std::fs::{File, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// When the lock file cannot be made (a read-only folder, say), the
/// window opens the project read-only. The code of that error:
pub const CODE_UNAVAILABLE: &str = "model.project.lock";

/// `name.fluut.lock` beside the project file `name.fluut`.
pub fn lock_path(project: &Path) -> PathBuf {
    let mut s = project.as_os_str().to_owned();
    s.push(".lock");
    PathBuf::from(s)
}

/// Who holds a project lock.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Owner {
    /// The FluutCAM program and version.
    pub app: String,
    pub user: String,
    pub host: String,
    /// The process that holds the lock: the window, or the command.
    pub pid: u32,
    /// When the lock was taken, seconds since 1970 (UTC).
    pub since: u64,
    /// Tells two locks of one process apart.
    pub token: String,
}

impl Owner {
    /// This process, now.
    pub fn this_process() -> Owner {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let (since, nanos) = (now.as_secs(), now.subsec_nanos());
        let pid = std::process::id();
        Owner {
            app: format!("FluutCAM {}", env!("CARGO_PKG_VERSION")),
            user: this_user(),
            host: this_host(),
            pid,
            since,
            token: format!(
                "{pid}-{since}-{nanos}-{}",
                NEXT.fetch_add(1, Ordering::Relaxed)
            ),
        }
    }

    /// The text of the lock file.
    pub fn to_text(&self) -> String {
        let body = toml::to_string(self).unwrap_or_default();
        format!("# FluutCAM project lock: the project is open for editing.\n{body}")
    }

    /// The owner a lock file names; `None` when the file is empty or not
    /// a lock (being written, or damaged).
    pub fn parse(text: &str) -> Option<Owner> {
        toml::from_str(text).ok()
    }

    /// When the lock was taken, `yyyy-mm-dd hh:mm UTC`.
    pub fn since_text(&self) -> String {
        let secs = self.since as i64;
        let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
        // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        format!(
            "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
            rem / 3600,
            rem / 60 % 60
        )
    }

    /// `user on host (process n) since time`, for messages.
    pub fn describe(&self) -> String {
        format!(
            "{} on {} (process {}) since {}",
            self.user,
            self.host,
            self.pid,
            self.since_text()
        )
    }
}

/// The user name, from the environment; `?` when it is not set.
fn this_user() -> String {
    ["USERNAME", "USER", "LOGNAME"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "?".into())
}

/// The computer's name.
pub fn this_host() -> String {
    let h = gethostname::gethostname().to_string_lossy().into_owned();
    if h.is_empty() { "?".into() } else { h }
}

/// Whether process `pid` on this computer is running, where the standard
/// library can tell (Linux: `/proc`); `None` elsewhere.
fn pid_alive(pid: u32) -> Option<bool> {
    let proc = Path::new("/proc");
    proc.join("self")
        .exists()
        .then(|| proc.join(pid.to_string()).exists())
}

/// What is known about a lock that the file system cannot lock, from its
/// details alone. `alive` says whether a process of this host runs.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Judged {
    /// Its owner is running, or may be on this host.
    Held,
    /// Its owner was on this host and has ended.
    Stale,
    /// Its owner is on another computer: cannot be checked.
    Unknown,
}

/// Judges a lock without an operating-system lock (see the module notes).
pub fn judge(owner: &Owner, host: &str, alive: impl Fn(u32) -> Option<bool>) -> Judged {
    if !owner.host.eq_ignore_ascii_case(host) {
        return Judged::Unknown;
    }
    match alive(owner.pid) {
        Some(false) => Judged::Stale,
        _ => Judged::Held,
    }
}

/// Why a lock was not taken.
#[derive(Debug)]
pub enum LockError {
    /// Another FluutCAM has the project open.
    Held(Owner),
    /// A lock on another computer, on a file system that cannot lock
    /// files: it may be stale. [`ProjectLock::acquire`] with `take_over`
    /// takes it anyway.
    Unknown(Owner),
    /// The lock file cannot be made or read (a read-only folder, say).
    Io(io::Error),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LockError::Held(o) => write!(f, "the project is open in FluutCAM: {}", o.describe()),
            LockError::Unknown(o) => write!(
                f,
                "the project is locked by FluutCAM: {}; that computer cannot be checked",
                o.describe()
            ),
            LockError::Io(e) => write!(f, "cannot lock the project: {e}"),
        }
    }
}

/// What a project's lock file says now, without taking it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Probe {
    /// No lock: the project can be opened for editing.
    Free,
    /// A lock left by an owner that has ended; opening takes it over.
    Stale(Owner),
    /// Another FluutCAM has the project open.
    Held(Owner),
    /// A lock that cannot be checked (see [`LockError::Unknown`]).
    Unknown(Owner),
}

/// How often to try again when another opener is part-way through taking
/// or releasing the lock, and how long to wait between tries.
const TRIES: u32 = 50;
const PAUSE: Duration = Duration::from_millis(20);

fn read_owner(path: &Path) -> io::Result<Option<Owner>> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Owner::parse(&t)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Whether an error is another opener part-way through (Windows denies
/// access to a file being deleted, and reads of a range locked
/// exclusively).
fn transient(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::WouldBlock
    ) || (cfg!(windows) && e.raw_os_error() == Some(33)) // ERROR_LOCK_VIOLATION
}

/// Looks at the lock of `project` without taking it. Needs only read
/// access to the folder.
pub fn probe(project: &Path) -> Probe {
    let path = lock_path(project);
    for _ in 0..TRIES {
        let f = match File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Probe::Free,
            Err(e) if transient(&e) => {
                std::thread::sleep(PAUSE);
                continue;
            }
            // Cannot be read: opening for editing will say why.
            Err(_) => return Probe::Free,
        };
        match f.try_lock() {
            Ok(()) => {
                let _ = f.unlock();
                return match read_owner(&path) {
                    Ok(Some(o)) => Probe::Stale(o),
                    _ => Probe::Free,
                };
            }
            Err(TryLockError::WouldBlock) => match read_owner(&path) {
                Ok(Some(o)) => return Probe::Held(o),
                // Being written: look again.
                _ => std::thread::sleep(PAUSE),
            },
            Err(TryLockError::Error(_)) => {
                return match read_owner(&path) {
                    Ok(Some(o)) => match judge(&o, &this_host(), pid_alive) {
                        Judged::Held => Probe::Held(o),
                        Judged::Stale => Probe::Stale(o),
                        Judged::Unknown => Probe::Unknown(o),
                    },
                    _ => Probe::Free,
                };
            }
        }
    }
    // Someone keeps the file busy without saying who: treat it as held.
    Probe::Held(Owner {
        app: "FluutCAM".into(),
        user: "?".into(),
        host: "?".into(),
        pid: 0,
        since: 0,
        token: String::new(),
    })
}

/// A held project lock. Dropping it releases it and removes the file.
#[derive(Debug)]
pub struct ProjectLock {
    path: PathBuf,
    owner: Owner,
    /// The lock file, held with an operating-system lock; `None` where the
    /// file system cannot lock (the file alone is the lock then).
    file: Option<File>,
    /// The owner of a stale lock this one replaced.
    pub took_over: Option<Owner>,
}

impl ProjectLock {
    /// Takes the lock of `project` for this process. A stale lock is taken
    /// over (`took_over` says whose it was); a held one is refused. With
    /// `take_over`, a lock that cannot be checked ([`LockError::Unknown`])
    /// is taken as well; a lock that is held is never taken.
    pub fn acquire(project: &Path, take_over: bool) -> Result<ProjectLock, LockError> {
        let path = lock_path(project);
        let mut last = None;
        for _ in 0..TRIES {
            match Self::try_once(&path, take_over) {
                Ok(Some(l)) => return Ok(l),
                Ok(None) => {}
                Err(LockError::Io(e)) if transient(&e) => last = Some(e),
                Err(e) => return Err(e),
            }
            std::thread::sleep(PAUSE);
        }
        Err(match last {
            Some(e) => LockError::Io(e),
            None => match read_owner(&path) {
                Ok(Some(o)) => LockError::Held(o),
                _ => LockError::Io(io::Error::other("the lock file stays busy")),
            },
        })
    }

    /// One attempt; `Ok(None)` to try again.
    fn try_once(path: &Path, take_over: bool) -> Result<Option<ProjectLock>, LockError> {
        let mut f = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(LockError::Io)?;
        match f.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return match read_owner(path) {
                    Ok(Some(o)) => Err(LockError::Held(o)),
                    // Being taken or released: try again.
                    _ => Ok(None),
                };
            }
            Err(TryLockError::Error(e)) if e.kind() == io::ErrorKind::Unsupported => {
                return Self::without_os_lock(path, take_over).map(Some);
            }
            Err(TryLockError::Error(e)) => return Err(LockError::Io(e)),
        }
        // Held exclusively: whatever the file says is stale.
        let mut old = String::new();
        let _ = f.read_to_string(&mut old);
        let took_over = Owner::parse(&old);
        let owner = Owner::this_process();
        let text = owner.to_text();
        let write = |f: &mut File| -> io::Result<()> {
            f.set_len(0)?;
            f.seek(SeekFrom::Start(0))?;
            f.write_all(text.as_bytes())?;
            f.sync_all()
        };
        write(&mut f).map_err(LockError::Io)?;
        // Shared, so others can read who holds it.
        f.unlock().map_err(LockError::Io)?;
        f.lock_shared().map_err(LockError::Io)?;
        // Another opener may have written in between, or the file may have
        // been removed under us by an owner releasing it.
        match read_owner(path) {
            Ok(Some(o)) if o == owner => Ok(Some(ProjectLock {
                path: path.to_owned(),
                owner,
                file: Some(f),
                took_over,
            })),
            Ok(Some(o)) => Err(LockError::Held(o)),
            Ok(None) => Ok(None),
            Err(e) if transient(&e) => Ok(None),
            Err(e) => Err(LockError::Io(e)),
        }
    }

    /// The lock on a file system that cannot lock files: the file alone.
    fn without_os_lock(path: &Path, take_over: bool) -> Result<ProjectLock, LockError> {
        let old = read_owner(path).map_err(LockError::Io)?;
        if let Some(o) = &old {
            match judge(o, &this_host(), pid_alive) {
                Judged::Held => return Err(LockError::Held(o.clone())),
                Judged::Unknown if !take_over => return Err(LockError::Unknown(o.clone())),
                _ => {}
            }
        }
        let owner = Owner::this_process();
        std::fs::write(path, owner.to_text()).map_err(LockError::Io)?;
        Ok(ProjectLock {
            path: path.to_owned(),
            owner,
            file: None,
            took_over: old,
        })
    }

    pub fn owner(&self) -> &Owner {
        &self.owner
    }

    /// The lock file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the lock file still names this lock. Only a file system that
    /// cannot lock lets another opener take it over.
    pub fn is_held(&self) -> bool {
        matches!(read_owner(&self.path), Ok(Some(o)) if o == self.owner)
    }

    /// Releases the lock and removes its file (also done on drop).
    pub fn release(self) {}
}

impl Drop for ProjectLock {
    fn drop(&mut self) {
        // Removed while still held, so no other opener's file goes.
        if self.is_held() {
            let _ = std::fs::remove_file(&self.path);
        }
        if let Some(f) = self.file.take() {
            let _ = f.unlock();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(host: &str, pid: u32) -> Owner {
        Owner {
            host: host.into(),
            pid,
            ..Owner::this_process()
        }
    }

    #[test]
    fn the_lock_file_is_beside_the_project() {
        assert_eq!(
            lock_path(Path::new("a/b.fluut")),
            PathBuf::from("a/b.fluut.lock")
        );
    }

    #[test]
    fn owners_round_trip_and_describe_themselves() {
        let o = Owner {
            since: 86_400 * 365 + 3600 + 120,
            ..owner("bench", 42)
        };
        assert_eq!(Owner::parse(&o.to_text()), Some(o.clone()));
        assert_eq!(o.since_text(), "1971-01-01 01:02 UTC");
        assert!(o.describe().contains("on bench (process 42)"));
        assert_eq!(Owner::parse(""), None);
        assert_eq!(Owner::parse("pid = \"x\""), None);
    }

    #[test]
    fn two_locks_of_one_process_differ() {
        assert_ne!(Owner::this_process(), Owner::this_process());
    }

    #[test]
    fn without_a_file_lock_the_details_decide() {
        let alive = |pid| Some(pid == 1);
        assert_eq!(judge(&owner("Bench", 1), "bench", alive), Judged::Held);
        assert_eq!(judge(&owner("bench", 2), "bench", alive), Judged::Stale);
        assert_eq!(judge(&owner("other", 2), "bench", alive), Judged::Unknown);
        // A process that cannot be checked may be running.
        assert_eq!(judge(&owner("bench", 2), "bench", |_| None), Judged::Held);
    }
}
