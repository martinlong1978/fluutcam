// SPDX-License-Identifier: MIT OR Apache-2.0

//! The result cache sidecar (D06 §7.5) and the session's save, journal
//! and recovery (D06 §7).

#[path = "../../fluut-cam/tests/support/step.rs"]
mod step;

use fluut_core::cache::{DiskCache, KEEP_UNUSED, decode, encode};
use fluut_core::{JobState, OpenOptions, Session, Targets};
use fluut_geom::{Point3, UnitVec3};
use fluut_model::Diagnostic;
use fluut_model::edit::Edit;
use fluut_path::{
    AxisPos, CompSide, CycleKind, CycleParams, FeedRef, MarkerKind, Motion, MotionInfo, Pass,
    PassKind, PersistId, Segment, ToolpathResult,
};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

fn at(x: f64, y: f64, z: f64) -> AxisPos {
    AxisPos {
        xyz: Point3::new(x, y, z),
        a: Some(0.0),
        b: None,
    }
}

fn mi(motion: Motion, feed: FeedRef) -> MotionInfo {
    MotionInfo {
        motion,
        feed,
        tol: 0.01,
        face: Some(PersistId(u128::MAX - 7)),
    }
}

/// One result with every segment kind.
fn sample() -> ToolpathResult {
    let mut rot_end = at(0.0, 0.0, -1.0);
    rot_end.a = Some(90.0);
    let p1 = Pass::new(
        PassKind::Cut,
        vec![
            Segment::Line {
                a: at(0.1, -0.0, 5.0),
                b: at(0.1, 0.0, 0.0),
                m: mi(Motion::Plunge, FeedRef::Plunge),
            },
            Segment::Marker {
                kind: MarkerKind::Comment("hello (world)".into()),
            },
            Segment::Arc {
                a: at(0.1, 0.0, 0.0),
                b: at(10.1, 0.0, 0.0),
                centre: Point3::new(5.1, 0.0, 0.0),
                normal: UnitVec3::Z,
                sweep: std::f64::consts::PI,
                m: mi(Motion::Cut, FeedRef::Cut),
            },
            Segment::Helix {
                a: at(10.1, 0.0, 0.0),
                b: at(0.1, 0.0, -1.0),
                centre: Point3::new(5.1, 0.0, 0.0),
                normal: -UnitVec3::Z,
                sweep: -std::f64::consts::PI,
                m: mi(Motion::Ramp, FeedRef::Ramp),
            },
        ],
    )
    .with_comp(CompSide::Right);
    let p2 = Pass::new(
        PassKind::Link,
        vec![
            Segment::Marker {
                kind: MarkerKind::Dwell(0.5),
            },
            Segment::Line {
                a: at(0.1, 0.0, -1.0),
                b: at(0.0, 0.0, -1.0),
                m: mi(Motion::Link, FeedRef::Transition),
            },
            Segment::Rotary {
                a: at(0.0, 0.0, -1.0),
                b: rot_end,
                radius: 12.5,
                m: mi(Motion::Cut, FeedRef::Cut),
            },
            Segment::Cycle {
                at: rot_end,
                cycle: CycleParams {
                    kind: CycleKind::Peck,
                    top_z: 0.0,
                    depth_z: -5.0,
                    retract_z: 2.0,
                    peck: Some(1.0),
                    dwell_s: None,
                },
                m: mi(Motion::Cut, FeedRef::Plunge),
            },
            Segment::Marker {
                kind: MarkerKind::OptionalStop,
            },
            Segment::Marker {
                kind: MarkerKind::PassThrough("M7".into()),
            },
            Segment::Marker {
                kind: MarkerKind::Stop,
            },
        ],
    );
    ToolpathResult::new(vec![p1, p2]).unwrap()
}

fn diags() -> Vec<Diagnostic> {
    vec![
        Diagnostic::warning("cam.parallel.empty", "nothing")
            .on("t1")
            .with_places(vec![[1.5, -2.0, 0.1], [0.0, 0.0, -3.0]]),
        Diagnostic::error("x.y", "z").at("passes.stepover"),
    ]
}

#[test]
fn files_round_trip_bit_for_bit() {
    let r = sample();
    let bytes = encode("sha256:ab", &r, &diags()).unwrap();
    assert_eq!(&bytes[..4], b"FLUT");
    let (back, d) = decode(&bytes, "sha256:ab").unwrap();
    assert_eq!(back, r);
    assert_eq!(d, diags());
    // Bitwise: the sign of -0.0 survives.
    let first = back.segments().next().unwrap().start().unwrap();
    assert_eq!(first.xyz.y().to_bits(), (-0.0f64).to_bits());
}

#[test]
fn damaged_files_are_misses() {
    let bytes = encode("sha256:ab", &sample(), &diags()).unwrap();
    assert!(decode(&bytes, "sha256:cd").is_none());
    for cut in [0, 3, 6, bytes.len() / 2, bytes.len() - 1] {
        assert!(decode(&bytes[..cut], "sha256:ab").is_none(), "{cut}");
    }
    for i in [0, 4, 10, bytes.len() / 2, bytes.len() - 2] {
        let mut b = bytes.clone();
        b[i] ^= 1;
        assert!(decode(&b, "sha256:ab").is_none(), "{i}");
    }
    // Another schema, with a valid check: still a miss.
    let mut b = bytes[..bytes.len() - 4].to_vec();
    b[4] = 99;
    let crc = crc32fast::hash(&b);
    b.extend_from_slice(&crc.to_le_bytes());
    assert!(decode(&b, "sha256:ab").is_none());
}

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn gc_keeps_referenced_and_recent_files() {
    let c = DiskCache::new(dir("cache-gc").join("p.fluut-cache"));
    let r = sample();
    for h in ["sha256:01", "sha256:02", "sha256:03"] {
        assert!(c.put(h, &r, &[]).unwrap());
    }
    let old = SystemTime::now() - KEEP_UNUSED - Duration::from_secs(60);
    for h in ["sha256:01", "sha256:02"] {
        std::fs::File::options()
            .append(true)
            .open(c.file(h))
            .unwrap()
            .set_modified(old)
            .unwrap();
    }
    let keep: BTreeSet<String> = ["sha256:01".to_owned()].into();
    assert_eq!(c.gc(&keep, SystemTime::now()).unwrap(), 1);
    assert!(c.file("sha256:01").exists(), "referenced");
    assert!(!c.file("sha256:02").exists(), "old and unreferenced");
    assert!(c.file("sha256:03").exists(), "recent");
    // A hit counts as use.
    std::fs::File::options()
        .append(true)
        .open(c.file("sha256:03"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert!(c.get("sha256:03").is_some());
    assert_eq!(c.gc(&BTreeSet::new(), SystemTime::now()).unwrap(), 1);
    assert!(c.file("sha256:03").exists());
    // No folder, nothing to do.
    assert_eq!(
        DiskCache::new(dir("cache-none").join("x"))
            .gc(&keep, SystemTime::now())
            .unwrap(),
        0
    );
}

const TOOLS: &str = r#"format = "fluut.tools/1"
id     = "shop"
[[tool]]
id = "flat-6"
name = "6 mm flat"
number = 1
shape = "flat"
diameter = 6
flute_length = 25
  [[tool.preset]]
  material = "MDF"
  rpm = 18000
  feed = 2000
  plunge = 600
  stepover = 2.4
  step_down = 4
"#;

/// The boss project in a fresh folder.
fn workspace(name: &str) -> PathBuf {
    let d = dir(name);
    std::fs::create_dir_all(d.join("tools")).unwrap();
    let text = step::boss([0.0; 3]);
    std::fs::write(d.join("boss.step"), &text).unwrap();
    std::fs::write(d.join("tools/shop.toml"), TOOLS).unwrap();
    let id = text
        .lines()
        .find(|l| l.contains("MANIFOLD_SOLID_BREP"))
        .and_then(|l| l.strip_prefix('#'))
        .and_then(|l| l.split('=').next())
        .unwrap()
        .to_owned();
    let project = format!(
        r#"format  = "fluut.project/1"
name    = "Boss"
units   = "mm"
machine = "fluut/generic-3axis-router@1"

[[geometry]]
id   = "g1"
path = "boss.step"
kind = "step"

[[setup]]
id       = "s1"
name     = "Top"
kind     = "three_axis"
material = "MDF"
stock    = {{ kind = "block", margin = [5, 5, 1] }}

  [[setup.toolpath]]
  id   = "t1"
  name = "Profile"
  type = "contour_2d"
  tool = "shop#flat-6"

    [setup.toolpath.geometry]
    drive_curves = [{{ face = "f-{id}.8" }}]

  [[setup.toolpath]]
  id   = "t2"
  name = "Finish"
  type = "contour_2d"
  tool = "shop#flat-6"

    [setup.toolpath.geometry]
    drive_curves = [{{ face = "f-{id}.8" }}]

    [setup.toolpath.passes]
    step_down = 2.0
"#
    );
    std::fs::write(d.join("p.fluut"), project).unwrap();
    d.join("p.fluut")
}

fn opts() -> OpenOptions {
    OpenOptions {
        cache: true,
        journal: true,
        recover: true,
        ..OpenOptions::default()
    }
}

fn states(r: &[fluut_core::JobReport]) -> Vec<JobState> {
    r.iter().map(|r| r.state).collect()
}

#[test]
fn results_survive_a_reload_and_follow_the_r_p_split() {
    let path = workspace("cache-session");
    let mut s = Session::open_with(&path, &opts()).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let r = s.calculate(&Targets::All);
    assert_eq!(states(&r), [JobState::Done { cached: false }; 2], "{r:?}");
    assert_eq!(s.calculated, 2);
    let t1 = s.result("t1").unwrap();
    drop(s);

    // Reload: both results come from the files, nothing is calculated.
    let mut s = Session::open_with(&path, &opts()).unwrap();
    let r = s.calculate(&Targets::All);
    assert_eq!(states(&r), [JobState::Done { cached: true }; 2]);
    assert_eq!(s.calculated, 0);
    assert_eq!(*s.result("t1").unwrap(), *t1);
    drop(s);

    // A P edit (cut feed) keeps the cache file.
    let mut s = Session::open_with(&path, &opts()).unwrap();
    s.apply(Edit::set_toolpath_field(
        "t1",
        "tool_params.feed.cut",
        Some("1500"),
    ))
    .unwrap();
    let r = s.calculate(&Targets::All);
    assert_eq!(states(&r), [JobState::Done { cached: true }; 2]);
    assert_eq!(s.calculated, 0);
    // An R edit (stock to leave) misses it. The second contour's links
    // stop above the in-process stock t1 leaves (D08 §8.2), so it misses
    // too.
    s.apply(Edit::set_toolpath_field(
        "t1",
        "passes.stock_to_leave",
        Some("0.5"),
    ))
    .unwrap();
    let r = s.calculate(&Targets::All);
    assert_eq!(states(&r), [JobState::Done { cached: false }; 2]);
    assert_eq!(s.calculated, 2);
    // An R edit of the second toolpath leaves the first cached.
    s.apply(Edit::set_toolpath_field(
        "t2",
        "passes.stock_to_leave",
        Some("0.5"),
    ))
    .unwrap();
    let r = s.calculate(&Targets::All);
    assert_eq!(
        states(&r),
        [
            JobState::Done { cached: true },
            JobState::Done { cached: false }
        ]
    );
    s.undo().unwrap();
    // Undo makes the first result current again, from memory.
    s.undo().unwrap();
    assert!(!s.is_stale("t1"));
}

#[test]
fn save_collects_garbage_and_resets_the_journal() {
    let path = workspace("cache-save");
    let mut s = Session::open_with(&path, &opts()).unwrap();
    s.calculate(&Targets::All);
    let cache = DiskCache::for_project(&path);
    assert_eq!(results(&path), 2);
    // A stale file from an earlier edit, unused for 8 days.
    let stale = cache.file("sha256:dead");
    std::fs::copy(cache.file(&cache.index()["t1"]), &stale).unwrap();
    std::fs::File::options()
        .append(true)
        .open(&stale)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(8 * 24 * 3600))
        .unwrap();
    s.apply(Edit::SetName("Saved".into())).unwrap();
    assert_eq!(Session::pending_recovery(&path), Some(1));
    s.save().unwrap();
    assert!(!stale.exists());
    assert_eq!(results(&path), 2);
    // Saved: nothing to recover; the file has the edit.
    assert_eq!(Session::pending_recovery(&path), None);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("name    = \"Saved\""), "{text}");
    assert!(fluut_model::persist::backup_path(&path).exists());
}

#[test]
fn a_crash_is_recovered_on_open() {
    let path = workspace("cache-crash");
    let mut s = Session::open_with(&path, &opts()).unwrap();
    s.apply(Edit::set_setup_field("s1", "material", Some("\"Oak\"")))
        .unwrap();
    s.apply(Edit::RemoveToolpath("t2".into())).unwrap();
    s.apply(Edit::SetName("A".into())).unwrap();
    s.undo().unwrap();
    let want = s.project.clone();
    // Crash: the session goes away without saving.
    drop(s);
    assert_eq!(Session::pending_recovery(&path), Some(4));
    let s = Session::open_with(&path, &opts()).unwrap();
    assert_eq!(s.project, want);
    assert!(
        s.warnings
            .iter()
            .any(|w| w.code == "model.journal.recovered")
    );
    drop(s);
    // The recovered edits are in the new journal: a second crash keeps them.
    let s = Session::open_with(&path, &opts()).unwrap();
    assert_eq!(s.project, want);
    // Without `recover`, the file is opened as saved.
    let s = Session::open_with(
        &path,
        &OpenOptions {
            recover: false,
            ..opts()
        },
    )
    .unwrap();
    assert_eq!(s.project.setups[0].material.as_deref(), Some("MDF"));
}

#[test]
fn every_reference_result_is_stored_exactly() {
    let root = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fluut-cli/tests/projects"
    ));
    for name in ["block", "boss", "plate", "ridge"] {
        let path = root.join(name).join(format!("{name}.fluut"));
        let mut s = Session::open(&path, &[]).unwrap();
        let reports = s.calculate(&Targets::All);
        for r in reports {
            let res = s.result(&r.toolpath).unwrap();
            let bytes = encode("sha256:00", &res, &r.diagnostics)
                .unwrap_or_else(|| panic!("{name} {}: not cacheable", r.toolpath));
            let (back, d) = decode(&bytes, "sha256:00").unwrap();
            assert_eq!(back, *res, "{name} {}", r.toolpath);
            assert_eq!(d, r.diagnostics);
        }
    }
}

/// Opened as the window opens a project (issue #66): locked, journalled,
/// with the result cache.
fn window() -> OpenOptions {
    OpenOptions {
        lock: true,
        ..opts()
    }
}

#[test]
fn results_survive_a_save_and_reopen() {
    let path = workspace("saved-reopen");
    let mut s = Session::open_with(&path, &window()).unwrap();
    assert!(s.load_results().is_empty(), "nothing saved yet");
    s.calculate(&Targets::All);
    let t1 = s.result("t1").unwrap();
    s.apply(Edit::SetName("Saved".into())).unwrap();
    s.save().unwrap();
    s.close();

    let mut s = Session::open_with(&path, &window()).unwrap();
    // Not calculated until the saved results are taken.
    assert!(s.result("t1").is_none());
    let r = s.load_results();
    assert_eq!(
        r.iter().map(|r| r.toolpath.as_str()).collect::<Vec<_>>(),
        ["t1", "t2"]
    );
    assert_eq!(states(&r), [JobState::Done { cached: true }; 2]);
    assert!(r.iter().all(|r| r.stats.is_some()));
    assert_eq!(*s.result("t1").unwrap(), *t1);
    assert!(!s.is_stale("t2"));
    assert_eq!(s.calculated, 0);
}

#[test]
fn a_saved_result_for_other_inputs_is_not_used() {
    let path = workspace("saved-stale");
    let mut s = Session::open_with(&path, &window()).unwrap();
    s.calculate(&Targets::All);
    s.save().unwrap();
    s.close();
    // The file changes outside: t2 steps down further. Its result, and
    // nothing else, is no longer current.
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("step_down = 2.0", "step_down = 3.0")).unwrap();
    let mut s = Session::open_with(&path, &window()).unwrap();
    let r = s.load_results();
    assert_eq!(
        r.iter().map(|r| r.toolpath.as_str()).collect::<Vec<_>>(),
        ["t1"]
    );
    assert!(s.is_stale("t2"));
    let r = s.calculate(&Targets::All);
    assert_eq!(
        states(&r),
        [
            JobState::Done { cached: true },
            JobState::Done { cached: false }
        ]
    );
}

#[test]
fn a_changed_machine_makes_saved_results_stale() {
    let path = workspace("saved-machine");
    let dir = path.parent().unwrap().to_owned();
    // A project machine, so it can change between sessions.
    let machine = |rpm: u32| {
        format!(
            "format = \"fluut.machine/1\"\nid = \"shop/router\"\nversion = \"1.0\"\n\
             extends = \"fluut/generic-3axis-router@1\"\nname = \"Shop router\"\n\
             [spindle]\nrpm = [6000, {rpm}]\n"
        )
    };
    std::fs::create_dir_all(dir.join("machines")).unwrap();
    std::fs::write(
        dir.join("machines/shop-router.machine.toml"),
        machine(24000),
    )
    .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace(
            "machine = \"fluut/generic-3axis-router@1\"",
            "machine = \"shop/router@1\"",
        ),
    )
    .unwrap();
    let mut s = Session::open_with(&path, &window()).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    s.calculate(&Targets::All);
    s.save().unwrap();
    s.close();
    let mut s = Session::open_with(&path, &window()).unwrap();
    assert_eq!(s.load_results().len(), 2);
    s.close();
    // Same machine id, other limits: not the machine the results were for.
    std::fs::write(
        dir.join("machines/shop-router.machine.toml"),
        machine(30000),
    )
    .unwrap();
    let mut s = Session::open_with(&path, &window()).unwrap();
    assert!(s.load_results().is_empty());
    assert!(s.is_stale("t1"));
}

#[test]
fn a_damaged_or_old_cache_opens_cleanly() {
    let path = workspace("saved-damaged");
    let mut s = Session::open_with(&path, &window()).unwrap();
    s.calculate(&Targets::All);
    s.save().unwrap();
    s.close();
    let cache = DiskCache::for_project(&path);
    let files: Vec<PathBuf> = std::fs::read_dir(cache.dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "tpr"))
        .collect();
    assert_eq!(files.len(), 2);
    // One file cut short, the other from an older schema.
    let bytes = std::fs::read(&files[0]).unwrap();
    std::fs::write(&files[0], &bytes[..bytes.len() / 2]).unwrap();
    let mut old = std::fs::read(&files[1]).unwrap();
    old.truncate(old.len() - 4);
    old[4..6].copy_from_slice(&1u16.to_le_bytes());
    let crc = crc32fast::hash(&old);
    old.extend_from_slice(&crc.to_le_bytes());
    std::fs::write(&files[1], old).unwrap();
    let mut s = Session::open_with(&path, &window()).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    assert!(s.load_results().is_empty());
    // Calculated again, and written over the bad files.
    let r = s.calculate(&Targets::All);
    assert_eq!(states(&r), [JobState::Done { cached: false }; 2]);
    s.close();
    let mut s = Session::open_with(&path, &window()).unwrap();
    assert_eq!(s.load_results().len(), 2);
    s.close();

    // The cache folder is a file: nothing is cached, and nothing fails.
    std::fs::remove_dir_all(cache.dir()).unwrap();
    std::fs::write(cache.dir(), "not a folder").unwrap();
    let mut s = Session::open_with(&path, &window()).unwrap();
    assert!(s.load_results().is_empty());
    let r = s.calculate(&Targets::All);
    assert_eq!(states(&r), [JobState::Done { cached: false }; 2]);
    s.apply(Edit::SetName("Still saves".into())).unwrap();
    s.save().unwrap();
}

#[test]
fn a_second_window_is_refused_and_a_read_only_one_writes_nothing() {
    let path = workspace("saved-lock");
    let mut a = Session::open_with(&path, &window()).unwrap();
    a.calculate(&Targets::All);
    a.apply(Edit::SetName("Owner".into())).unwrap();
    let err = Session::open_with(&path, &window()).unwrap_err();
    assert_eq!(err[0].code, "model.project.locked", "{err:?}");
    assert!(err[0].message.contains("process"), "{err:?}");

    let ro = OpenOptions {
        read_only: true,
        ..window()
    };
    let journal = fluut_model::journal::journal_path(&path);
    let before = std::fs::read(&journal).unwrap();
    let mut b = Session::open_with(&path, &ro).unwrap();
    assert!(b.is_read_only());
    assert!(b.project_lock().is_none());
    // The owner's unsaved change is not offered to the reader.
    assert_eq!(b.project.name, "Boss");
    // It sees the owner's results, and writes none of its own.
    assert_eq!(b.load_results().len(), 2);
    b.apply(Edit::set_toolpath_field(
        "t1",
        "passes.stock_to_leave",
        Some("0.5"),
    ))
    .unwrap();
    let cache = DiskCache::for_project(&path);
    let n = std::fs::read_dir(cache.dir()).unwrap().count();
    b.calculate(&Targets::All);
    assert_eq!(std::fs::read_dir(cache.dir()).unwrap().count(), n);
    // Save is refused; the owner's journal is untouched.
    assert_eq!(b.save().unwrap_err().code, "model.project.read_only");
    assert_eq!(std::fs::read(&journal).unwrap(), before);
    // Save as over the owner's file is refused too; to a new file it works,
    // and that file is then this session's.
    assert_eq!(b.save_as(&path).unwrap_err().code, "model.project.locked");
    let copy = path.with_file_name("copy.fluut");
    b.save_as(&copy).unwrap();
    assert!(!b.is_read_only());
    assert!(fluut_core::lock::lock_path(&copy).is_file());
    assert!(DiskCache::for_project(&copy).dir().is_dir());
    assert_eq!(
        Session::open_with(&copy, &window()).unwrap_err()[0].code,
        "model.project.locked"
    );
    b.close();
    assert!(!fluut_core::lock::lock_path(&copy).exists());

    // Closing the owner releases the lock: the next window edits.
    a.close();
    assert!(!fluut_core::lock::lock_path(&path).exists());
    let c = Session::open_with(&path, &window()).unwrap();
    assert!(!c.is_read_only());
}

#[test]
fn a_crash_leaves_a_lock_that_the_next_open_takes_over() {
    let path = workspace("saved-crash-lock");
    let s = Session::open_with(&path, &window()).unwrap();
    let owner = s.project_lock().unwrap().owner().clone();
    // A crash: the process ends, the file stays, its OS lock goes. Here the
    // lock file is written back after the session is dropped.
    drop(s);
    std::fs::write(fluut_core::lock::lock_path(&path), owner.to_text()).unwrap();
    let s = Session::open_with(&path, &window()).unwrap();
    let l = s.project_lock().unwrap();
    assert_eq!(l.took_over.as_ref(), Some(&owner));
    assert_ne!(l.owner(), &owner);
}

#[test]
fn gc_keeps_the_unreferenced_files_under_a_size() {
    let c = DiskCache::new(dir("cache-gc-size").join("p.fluut-cache"));
    let r = sample();
    let hashes = ["sha256:01", "sha256:02", "sha256:03", "sha256:04"];
    for (i, h) in hashes.iter().enumerate() {
        assert!(c.put(h, &r, &[]).unwrap());
        // Older first.
        std::fs::File::options()
            .append(true)
            .open(c.file(h))
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(3600 * (10 - i as u64)))
            .unwrap();
    }
    // Deflate gives files a byte or two apart.
    let size = hashes
        .iter()
        .map(|h| std::fs::metadata(c.file(h)).unwrap().len())
        .max()
        .unwrap();
    let keep: BTreeSet<String> = ["sha256:01".to_owned()].into();
    // Room for two unreferenced files: the oldest unreferenced one goes.
    assert_eq!(c.gc_to(&keep, SystemTime::now(), 2 * size).unwrap(), 1);
    assert!(c.file("sha256:01").exists(), "referenced, however old");
    assert!(!c.file("sha256:02").exists());
    assert!(c.file("sha256:03").exists());
    assert!(c.file("sha256:04").exists());
}

/// Two builds of one version may calculate differently, so a file names
/// the commit too, and one from another build is a miss.
#[test]
fn files_of_another_build_are_misses() {
    let v = fluut_core::cache::fluut_version();
    assert!(v.contains(&fluut_core::build_info::version_string()), "{v}");
    let bytes = encode("sha256:ab", &sample(), &[]).unwrap();
    let mut raw = Vec::new();
    std::io::Read::read_to_end(
        &mut flate2::read::DeflateDecoder::new(&bytes[6..bytes.len() - 4]),
        &mut raw,
    )
    .unwrap();
    // The same file, but for the build it names.
    let at = raw
        .windows(v.len())
        .position(|w| w == v.as_bytes())
        .unwrap();
    raw[at + "fluut ".len()] ^= 1;
    let mut z =
        flate2::write::DeflateEncoder::new(bytes[..6].to_vec(), flate2::Compression::fast());
    std::io::Write::write_all(&mut z, &raw).unwrap();
    let mut other = z.finish().unwrap();
    let crc = crc32fast::hash(&other);
    other.extend_from_slice(&crc.to_le_bytes());
    assert!(decode(&other, "sha256:ab").is_none());
}

/// The names in the project's cache folder that end with `.tpr`.
fn results(path: &std::path::Path) -> usize {
    std::fs::read_dir(DiskCache::for_project(path).dir())
        .unwrap()
        .filter(|e| {
            let p = e.as_ref().unwrap().path();
            p.extension().is_some_and(|x| x == "tpr")
        })
        .count()
}

/// Changes the project file outside FluutCAM.
fn rewrite(path: &std::path::Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{from}");
    std::fs::write(path, text.replace(from, to)).unwrap();
}

/// Makes the file of `hash` look unused for 8 days.
fn age(path: &std::path::Path, hash: &str) {
    std::fs::File::options()
        .append(true)
        .open(DiskCache::for_project(path).file(hash))
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(8 * 24 * 3600))
        .unwrap();
}

/// The project calculated and saved, then `t2` changed in its file: the
/// saved result of `t2` no longer fits. Returns that result.
fn with_stale_t2(name: &str) -> (PathBuf, std::sync::Arc<ToolpathResult>) {
    let path = workspace(name);
    let mut s = Session::open_with(&path, &window()).unwrap();
    s.calculate(&Targets::All);
    let old = s.result("t2").unwrap();
    s.save().unwrap();
    s.close();
    rewrite(&path, "step_down = 2.0", "step_down = 3.0");
    (path, old)
}

fn reopen(path: &std::path::Path) -> Session {
    let mut s = Session::open_with(path, &window()).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    s.load_results();
    s
}

/// What the project posts with no cache at all.
fn fresh_program(path: &std::path::Path) -> String {
    let mut s = Session::open(path, &[]).unwrap();
    program(&mut s)
}

fn program(s: &mut Session) -> String {
    let store = s.library.mem_store(fluut_model::library::DefKind::Post);
    let opts = fluut_core::PostOptions {
        date: "2026-12-22".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let (out, _) = s.post("fluut/linuxcnc", &store, &opts).unwrap();
    out.files.concat()
}

#[test]
fn an_out_of_date_result_is_there_to_look_at_after_a_reopen() {
    let (path, old) = with_stale_t2("stale-reopen");
    let s = reopen(&path);
    // Only for looking at: it is no result, and has no time.
    assert_eq!(*s.last_result("t2").unwrap(), *old);
    assert!(s.is_stale("t2"));
    assert!(s.result("t2").is_none());
    assert_eq!(s.time_estimate("t2"), None);
    assert!(!s.is_stale("t1"));
    assert!(s.time_estimate("t1").is_some());
}

#[test]
fn an_out_of_date_result_is_never_simulated() {
    let (path, _) = with_stale_t2("stale-simulate");
    let mut s = reopen(&path);
    let st = fluut_core::SimSettings {
        error: 0.25,
        ..fluut_core::SimSettings::default()
    };
    let e = s
        .simulate("s1", &st, &fluut_core::fluut_sim::Quiet)
        .unwrap_err();
    assert_eq!(e[0].code, "sim.result.missing", "{e:?}");
    assert!(e[0].message.contains("t2"), "{e:?}");
    assert!(s.simulation("s1", &st).is_none());
}

#[test]
fn an_out_of_date_result_is_never_posted() {
    let (path, old) = with_stale_t2("stale-post");
    let want = fresh_program(&path);
    let mut s = reopen(&path);
    assert_eq!(program(&mut s), want);
    // Calculated for it, not taken from the old result.
    assert_eq!(s.calculated, 1);
    assert_ne!(*s.result("t2").unwrap(), *old);
}

#[test]
fn an_out_of_date_result_is_not_the_stock_of_a_later_toolpath() {
    // t2 links above the stock t1 leaves, so an old t1 must not reach it.
    let path = workspace("stale-stock");
    let mut s = Session::open_with(&path, &window()).unwrap();
    s.calculate(&Targets::All);
    let old = s.result("t1").unwrap();
    s.save().unwrap();
    s.close();
    // t1 leaves 2 mm more on the walls.
    rewrite(
        &path,
        "  [[setup.toolpath]]\n  id   = \"t2\"",
        "    [setup.toolpath.passes]\n    stock_to_leave = 2.0\n\n  [[setup.toolpath]]\n  id   = \"t2\"",
    );
    let mut fresh = Session::open(&path, &[]).unwrap();
    fresh.calculate(&Targets::All);
    let mut s = reopen(&path);
    assert_eq!(*s.last_result("t1").unwrap(), *old);
    assert!(s.is_stale("t1") && s.is_stale("t2"));
    let only = Targets::Toolpaths(vec!["t2".into()]);
    let r = s.calculate(&only);
    // t1 is calculated for its stock.
    assert_eq!(states(&r), [JobState::Done { cached: false }; 2], "{r:?}");
    assert_eq!(*s.result("t2").unwrap(), *fresh.result("t2").unwrap());
    assert_eq!(*s.result("t1").unwrap(), *fresh.result("t1").unwrap());
}

#[test]
fn putting_the_old_value_back_makes_the_old_result_current() {
    let (path, old) = with_stale_t2("stale-put-back");
    let mut s = reopen(&path);
    s.apply(Edit::set_toolpath_field(
        "t2",
        "passes.step_down",
        Some("2.0"),
    ))
    .unwrap();
    assert_eq!(*s.result("t2").unwrap(), *old);
    assert_eq!(s.calculated, 0);
}

/// The index only says where to look: a hash that is another toolpath's,
/// or wrong, never makes a result current.
#[test]
fn the_index_never_makes_a_result_current() {
    let (path, _) = with_stale_t2("stale-forged");
    let cache = DiskCache::for_project(&path);
    let mut index = cache.index();
    assert_eq!(index.len(), 2, "{index:?}");
    let t1 = index["t1"].clone();
    index.insert("t2".into(), t1);
    cache.put_index(&index).unwrap();
    let want = fresh_program(&path);
    let mut s = reopen(&path);
    assert!(s.is_stale("t2"));
    assert_eq!(program(&mut s), want);
}

#[test]
fn a_bad_index_opens_quietly_without_the_old_results() {
    let (path, _) = with_stale_t2("stale-bad-index");
    let cache = DiskCache::for_project(&path);
    let good = std::fs::read_to_string(cache.index_file()).unwrap();
    let t2 = cache.index()["t2"].clone();
    let shown = |s: &Session| (s.is_stale("t1"), s.last_result("t2").is_some());
    let mut bad = vec![
        String::new(),
        good[..good.len() / 2].to_owned(),
        "not an index".to_owned(),
        good.replace("fluut.results/1", "fluut.results/0"),
        good.replace("[last]", "last = 3\n[other]"),
        good.replace(&t2, "sha256:00"),
        good.replace(&t2, "../../p.fluut"),
    ];
    for text in bad.drain(..) {
        std::fs::write(cache.index_file(), &text).unwrap();
        assert_eq!(shown(&reopen(&path)), (false, false), "{text}");
    }
    std::fs::write(cache.index_file(), &good).unwrap();
    assert_eq!(shown(&reopen(&path)), (false, true));
    // The result file itself is damaged, or gone.
    std::fs::write(cache.file(&t2), "damaged").unwrap();
    assert_eq!(shown(&reopen(&path)), (false, false));
    std::fs::write(cache.index_file(), &good).unwrap();
    std::fs::remove_file(cache.file(&t2)).unwrap();
    assert_eq!(shown(&reopen(&path)), (false, false));
    // No index, or a folder in its place: calculating still works.
    let _ = std::fs::remove_file(cache.index_file());
    assert_eq!(shown(&reopen(&path)), (false, false));
    std::fs::create_dir(cache.index_file()).unwrap();
    let mut s = reopen(&path);
    assert_eq!(shown(&s), (false, false));
    let r = s.calculate(&Targets::All);
    assert!(r.iter().all(|r| matches!(r.state, JobState::Done { .. })));
    s.save().unwrap();
}

#[test]
fn a_crash_keeps_the_index_of_the_results_written() {
    let path = workspace("stale-crash");
    let mut s = Session::open_with(&path, &window()).unwrap();
    s.calculate(&Targets::Toolpaths(vec!["t1".into()]));
    let t1 = s.result("t1").unwrap();
    drop(s);
    rewrite(
        &path,
        "  [[setup.toolpath]]\n  id   = \"t2\"",
        "    [setup.toolpath.passes]\n    step_down = 1.5\n\n  [[setup.toolpath]]\n  id   = \"t2\"",
    );
    let s = reopen(&path);
    assert_eq!(*s.last_result("t1").unwrap(), *t1);
    assert!(s.is_stale("t1"));
    assert!(s.last_result("t2").is_none());
}

#[test]
fn a_deleted_toolpaths_result_is_not_another_toolpaths() {
    let (path, old) = with_stale_t2("stale-delete");
    let mut s = reopen(&path);
    s.apply(Edit::RemoveToolpath("t2".into())).unwrap();
    // A new toolpath does not take the id of the old one's result.
    let new = s
        .add_toolpath(
            "s1",
            fluut_model::params::ToolpathTypeId::Contour2d,
            "Another",
        )
        .unwrap();
    assert_ne!(new, "t2");
    assert!(s.last_result(&new).is_none());
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(*s.last_result("t2").unwrap(), *old);
    assert!(s.is_stale("t2"));
    // An edit that does reuse the id starts without a result.
    let (_, t) = s.project.toolpath("t2").unwrap();
    let mut t = t.clone();
    t.name = "Reused".into();
    s.apply(Edit::RemoveToolpath("t2".into())).unwrap();
    s.apply(Edit::add_toolpath("s1", None, &t)).unwrap();
    assert!(s.last_result("t2").is_none());
    s.save().unwrap();
    s.close();
    assert_eq!(
        DiskCache::for_project(&path)
            .index()
            .into_keys()
            .collect::<Vec<_>>(),
        ["t1"]
    );
    assert!(reopen(&path).last_result("t2").is_none());
}

#[test]
fn a_saved_delete_takes_the_toolpath_out_of_the_index() {
    let (path, old) = with_stale_t2("stale-delete-saved");
    let hash = DiskCache::for_project(&path).index()["t2"].clone();
    age(&path, &hash);
    let mut s = reopen(&path);
    age(&path, &hash);
    s.apply(Edit::RemoveToolpath("t2".into())).unwrap();
    s.save().unwrap();
    let cache = DiskCache::for_project(&path);
    assert!(!cache.index().contains_key("t2"));
    assert!(!cache.has(&hash), "cleaned by the 7 day rule");
    // Undone after the save: there again, and saved again.
    s.undo().unwrap();
    assert_eq!(*s.last_result("t2").unwrap(), *old);
    s.save().unwrap();
    s.close();
    assert_eq!(*reopen(&path).last_result("t2").unwrap(), *old);
}

#[test]
fn a_renamed_toolpath_keeps_its_old_result_and_a_copy_has_its_own() {
    let (path, old) = with_stale_t2("stale-copy");
    let mut s = reopen(&path);
    s.apply(Edit::set_toolpath_field("t2", "name", Some("\"Fine\"")))
        .unwrap();
    // A copy was never calculated: the result of the original is not its
    // last one.
    let copy = s.duplicate_toolpath("t2", "Copy of Finish").unwrap();
    assert!(s.last_result(&copy).is_none());
    // In the place of its original, a copy has the inputs of the original
    // result, so that one is its own.
    let other = s.duplicate_toolpath("t1", "Copy of Profile").unwrap();
    s.apply(Edit::RemoveToolpath("t1".into())).unwrap();
    let current = s.result(&other).unwrap();
    s.save().unwrap();
    s.close();
    let mut s = reopen(&path);
    assert_eq!(*s.last_result("t2").unwrap(), *old);
    assert!(s.is_stale("t2"));
    assert!(s.last_result(&copy).is_none());
    assert_eq!(*s.result(&other).unwrap(), *current);
    s.apply(Edit::set_toolpath_field(
        &other,
        "passes.step_down",
        Some("1.0"),
    ))
    .unwrap();
    assert!(s.is_stale(&other));
    assert_eq!(*s.last_result(&other).unwrap(), *current);
}

/// The last result is the one last up to date, not the one last calculated.
#[test]
fn undo_takes_the_last_result_back_with_it() {
    let path = workspace("stale-undo");
    let mut s = Session::open_with(&path, &window()).unwrap();
    s.calculate(&Targets::All);
    let first = s.result("t2").unwrap();
    let step = |s: &mut Session, v: &str| {
        s.apply(Edit::set_toolpath_field("t2", "passes.step_down", Some(v)))
            .unwrap();
    };
    step(&mut s, "1.0");
    assert_eq!(*s.last_result("t2").unwrap(), *first);
    s.calculate(&Targets::All);
    let second = s.result("t2").unwrap();
    assert_ne!(*first, *second);
    s.undo().unwrap();
    assert_eq!(*s.result("t2").unwrap(), *first);
    step(&mut s, "3.0");
    assert_eq!(*s.last_result("t2").unwrap(), *first);
    s.save().unwrap();
    s.close();
    let mut s = reopen(&path);
    assert!(s.is_stale("t2"));
    assert_eq!(*s.last_result("t2").unwrap(), *first);
    // Undo does not reach into the last session.
    assert!(s.undo().is_none());
}

#[test]
fn save_as_takes_the_out_of_date_results_along() {
    let (path, old) = with_stale_t2("stale-save-as");
    let mut s = reopen(&path);
    let copy = path.with_file_name("copy.fluut");
    // Another project was there before, with an index of its own.
    DiskCache::for_project(&copy)
        .put_index(&[("t9".to_owned(), "sha256:09".to_owned())].into())
        .unwrap();
    s.save_as(&copy).unwrap();
    s.close();
    let index = DiskCache::for_project(&copy).index();
    assert_eq!(index.keys().collect::<Vec<_>>(), ["t1", "t2"]);
    for p in [&path, &copy] {
        let s = reopen(p);
        assert!(!s.is_stale("t1"));
        assert!(s.is_stale("t2"));
        assert_eq!(*s.last_result("t2").unwrap(), *old);
    }
}

#[test]
fn the_cache_keeps_the_last_result_until_there_is_a_newer_one() {
    let (path, old) = with_stale_t2("stale-gc");
    let cache = DiskCache::for_project(&path);
    let hash = cache.index()["t2"].clone();
    let mut s = reopen(&path);
    age(&path, &hash);
    s.apply(Edit::SetName("Saved".into())).unwrap();
    s.save().unwrap();
    assert!(cache.has(&hash), "the index names it");
    assert_eq!(*s.last_result("t2").unwrap(), *old);
    // A newer result takes its place, and the old file goes by its age.
    s.calculate(&Targets::All);
    assert_ne!(cache.index()["t2"], hash);
    assert!(cache.has(&hash));
    s.save().unwrap();
    assert!(!cache.has(&hash));
    assert_eq!(results(&path), 2);
}

#[test]
fn a_toolpath_switched_off_at_open_has_its_result_when_switched_on() {
    let (path, old) = with_stale_t2("stale-disabled");
    rewrite(
        &path,
        "  name = \"Finish\"",
        "  name = \"Finish\"\n  enabled = false",
    );
    let mut s = Session::open_with(&path, &window()).unwrap();
    // No report for it: it is off.
    let r = s.load_results();
    assert_eq!(r.len(), 1, "{r:?}");
    s.apply(Edit::set_toolpath_field("t2", "enabled", Some("true")))
        .unwrap();
    assert!(s.is_stale("t2"));
    assert_eq!(*s.last_result("t2").unwrap(), *old);
}

#[test]
fn a_read_only_window_leaves_the_owners_index_alone() {
    let (path, old) = with_stale_t2("stale-read-only");
    let owner = Session::open_with(&path, &window()).unwrap();
    let cache = DiskCache::for_project(&path);
    let before = std::fs::read(cache.index_file()).unwrap();
    let ro = OpenOptions {
        read_only: true,
        ..window()
    };
    let mut b = Session::open_with(&path, &ro).unwrap();
    b.load_results();
    assert_eq!(*b.last_result("t2").unwrap(), *old);
    b.calculate(&Targets::All);
    b.apply(Edit::RemoveToolpath("t2".into())).unwrap();
    assert_eq!(std::fs::read(cache.index_file()).unwrap(), before);
    drop(b);
    owner.close();
}
