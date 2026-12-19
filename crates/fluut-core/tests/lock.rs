// SPDX-License-Identifier: MIT OR Apache-2.0

//! The project lock (spec 01 §1.9, D06 §7.4): one writer per project file,
//! across processes; a lock whose owner ended is taken over.

use fluut_core::lock::{LockError, Owner, Probe, ProjectLock, lock_path, probe};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn project(name: &str) -> PathBuf {
    let p = dir(name).join("p.fluut");
    std::fs::write(&p, "format = \"fluut.project/1\"\n").unwrap();
    p
}

/// This test binary again, running only [`child`]: it takes the lock of
/// `project`, says `locked`, then waits for a line on stdin. `crash` makes
/// it end without releasing the lock, as a crash does.
#[allow(clippy::zombie_processes)] // `finish` waits for it.
fn spawn_child(project: &Path, crash: bool) -> (Running, String) {
    let mut c = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env("FLUUT_LOCK_CHILD", project)
        .env("FLUUT_LOCK_CRASH", if crash { "1" } else { "0" })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(c.stdout.take().unwrap());
    let mut line = String::new();
    loop {
        line.clear();
        assert!(out.read_line(&mut line).unwrap() > 0, "the child ended");
        // The test harness may print `test child ... ` on the same line.
        if let Some((_, pid)) = line.trim().rsplit_once("locked ") {
            return (Running(c, out), pid.to_owned());
        }
    }
}

/// The child's side of [`spawn_child`]; does nothing in a normal run.
#[test]
fn child() {
    let Some(p) = std::env::var_os("FLUUT_LOCK_CHILD") else {
        return;
    };
    let l = ProjectLock::acquire(Path::new(&p), false).unwrap();
    println!("locked {}", l.owner().pid);
    std::io::stdout().flush().unwrap();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    if std::env::var("FLUUT_LOCK_CRASH").as_deref() == Ok("1") {
        // No destructors: the lock file stays, its OS lock goes.
        std::process::exit(0);
    }
    drop(l);
}

/// A child and its output, read to the end when it finishes (the harness
/// fails on a closed pipe).
struct Running(Child, BufReader<std::process::ChildStdout>);

fn finish(Running(mut c, mut out): Running) {
    let _ = c.stdin.take().unwrap().write_all(b"go\n");
    let mut rest = String::new();
    let _ = std::io::Read::read_to_string(&mut out, &mut rest);
    assert!(c.wait().unwrap().success(), "{rest}");
}

#[test]
fn a_second_opener_in_this_process_sees_the_lock() {
    let p = project("lock-same");
    let a = ProjectLock::acquire(&p, false).unwrap();
    assert!(a.took_over.is_none());
    assert_eq!(a.owner().pid, std::process::id());
    assert!(lock_path(&p).is_file());
    match ProjectLock::acquire(&p, false) {
        Err(LockError::Held(o)) => assert_eq!(&o, a.owner()),
        other => panic!("{other:?}"),
    }
    // Asking to take over never takes a lock that is held.
    assert!(matches!(
        ProjectLock::acquire(&p, true),
        Err(LockError::Held(_))
    ));
    assert_eq!(probe(&p), Probe::Held(a.owner().clone()));
    // Released on close: the file goes and the next opener gets it.
    drop(a);
    assert!(!lock_path(&p).exists());
    assert_eq!(probe(&p), Probe::Free);
    let b = ProjectLock::acquire(&p, false).unwrap();
    assert!(b.took_over.is_none());
}

#[test]
fn another_process_holding_the_lock_is_seen_and_its_release_frees_it() {
    let p = project("lock-other");
    let (c, pid) = spawn_child(&p, false);
    match ProjectLock::acquire(&p, false) {
        Err(LockError::Held(o)) => {
            assert_eq!(o.pid.to_string(), pid);
            assert_ne!(o.pid, std::process::id());
            assert_eq!(o.host, fluut_core::lock::this_host());
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(probe(&p), Probe::Held(_)));
    finish(c);
    assert!(!lock_path(&p).exists());
    assert!(ProjectLock::acquire(&p, false).unwrap().took_over.is_none());
}

#[test]
fn a_crashed_process_leaves_a_stale_lock_that_is_taken_over() {
    let p = project("lock-crash");
    let (c, pid) = spawn_child(&p, true);
    finish(c);
    // The file is still there, naming the process that ended.
    assert!(lock_path(&p).is_file());
    match probe(&p) {
        Probe::Stale(o) => assert_eq!(o.pid.to_string(), pid),
        other => panic!("{other:?}"),
    }
    let l = ProjectLock::acquire(&p, false).unwrap();
    assert_eq!(l.took_over.as_ref().map(|o| o.pid.to_string()), Some(pid));
    assert_eq!(l.owner().pid, std::process::id());
    assert!(l.is_held());
}

#[test]
fn a_lock_file_naming_a_dead_process_is_taken_over() {
    let p = project("lock-dead");
    // A process that has ended: its id is free.
    let mut c = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--test-threads=1"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let dead = c.id();
    c.wait().unwrap();
    let old = Owner {
        pid: dead,
        ..Owner::this_process()
    };
    std::fs::write(lock_path(&p), old.to_text()).unwrap();
    assert_eq!(probe(&p), Probe::Stale(old.clone()));
    let l = ProjectLock::acquire(&p, false).unwrap();
    assert_eq!(l.took_over, Some(old));
    // A damaged or empty lock file is no owner: taken quietly.
    drop(l);
    std::fs::write(lock_path(&p), "not a lock").unwrap();
    let l = ProjectLock::acquire(&p, false).unwrap();
    assert_eq!(l.took_over, None);
}

#[test]
fn a_folder_that_cannot_hold_the_lock_file_is_an_error() {
    let d = dir("lock-nofolder");
    let p = d.join("missing").join("p.fluut");
    assert!(matches!(
        ProjectLock::acquire(&p, false),
        Err(LockError::Io(_))
    ));
    assert_eq!(probe(&p), Probe::Free);
}
