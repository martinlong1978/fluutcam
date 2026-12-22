// SPDX-License-Identifier: MIT OR Apache-2.0

//! Machining times of many toolpaths at once (#123): the same, to the last
//! bit, as each worked out from nothing, and worked out again only for the
//! toolpaths an edit can change.

use fluut_core::{Session, Targets};
use fluut_model::edit::Edit;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}

/// The sample project `name` in a folder of its own.
fn sample(name: &str, at: &str) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects")
        .join(name);
    let to = Path::new(env!("CARGO_TARGET_TMPDIR")).join(at);
    let _ = std::fs::remove_dir_all(&to);
    copy_dir(&from, &to);
    to.join(format!("{name}.fluut"))
}

fn ids(s: &Session) -> Vec<String> {
    let setups = s.project.setups.iter();
    setups
        .flat_map(|x| x.toolpaths.iter().map(|t| t.id.clone()))
        .collect()
}

fn set(s: &mut Session, toolpath: &str, field: &str, value: &str) {
    s.apply(Edit::set_toolpath_field(toolpath, field, Some(value)))
        .unwrap();
}

/// The times of every toolpath, checked against fresh ones, and how many
/// toolpaths were gone over for them.
fn times(s: &mut Session) -> (BTreeMap<String, f64>, usize) {
    let ids = ids(s);
    let before = s.times_worked_out();
    let graph = s.graph();
    let all: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    let got = s.time_estimates(&graph, &all);
    let worked = s.times_worked_out() - before;
    let fresh: BTreeMap<String, f64> = ids
        .iter()
        .filter_map(|id| Some((id.clone(), s.time_estimate(id)?)))
        .collect();
    let bits = |m: &BTreeMap<String, f64>| -> Vec<(String, u64)> {
        m.iter().map(|(k, v)| (k.clone(), v.to_bits())).collect()
    };
    assert_eq!(bits(&got), bits(&fresh));
    (got, worked)
}

#[test]
fn only_what_an_edit_changes_is_worked_out_again() {
    let mut s = Session::open(&sample("block", "times-block"), &[]).unwrap();
    assert_eq!(times(&mut s), (BTreeMap::new(), 0));
    s.calculate(&Targets::All);
    let (first, worked) = times(&mut s);
    assert_eq!((first.len(), worked), (3, 3));
    assert_eq!(times(&mut s), (first.clone(), 0));

    // A feed: the result stays, its time does not.
    set(&mut s, "t1", "tool_params.feed.cut", "123");
    let (slow, worked) = times(&mut s);
    assert_eq!(worked, 1);
    assert!(slow["t1"] > first["t1"]);
    assert!(s.undo().is_some());
    assert_eq!(times(&mut s), (first.clone(), 1));

    // What changes the path: no time until it is calculated, and the old
    // one is still known when the edit is undone.
    set(&mut s, "t2", "passes.machining_tolerance", "0.05");
    let (stale, worked) = times(&mut s);
    assert!(!stale.contains_key("t2"), "{stale:?}");
    assert_eq!(worked, 0);
    assert!(s.undo().is_some());
    assert_eq!(times(&mut s), (first.clone(), 0));

    // A new name changes no time.
    set(&mut s, "t1", "name", "\"Other\"");
    assert_eq!(times(&mut s), (first, 0));
}

#[test]
fn machine_limits_and_rapids_change_the_times() {
    let path = sample("block", "times-machine");
    let dir = path.parent().unwrap();
    let file = dir.join("machines/test.machine.toml");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let machine = |feed: &str| {
        std::fs::write(
            &file,
            format!(
                "format = 'fluut.machine/1'\nid = 'test/router'\nversion = '1.0'\n\
                 extends = 'fluut/generic-3axis-router@1'\n[feed]\n{feed}\n"
            ),
        )
        .unwrap();
    };
    machine("max_cut = 5000\nmax_rapid = 5000");
    let text = std::fs::read_to_string(&path).unwrap();
    let text = text.replace("fluut/generic-3axis-router@1", "test/router@1");
    std::fs::write(&path, text).unwrap();
    let mut s = Session::open(&path, &[]).unwrap();
    s.calculate(&Targets::All);
    let (mut last, _) = times(&mut s);
    assert_eq!(last.len(), 3);
    for feed in [
        "max_cut = 100\nmax_rapid = 5000",
        "max_cut = 100\nmax_rapid = 50",
    ] {
        machine(feed);
        s.reload_definitions();
        times(&mut s);
        s.calculate(&Targets::All);
        let (now, worked) = times(&mut s);
        assert_eq!((now.len(), worked), (3, 3), "{feed}");
        assert!(now.values().sum::<f64>() > last.values().sum::<f64>());
        last = now;
    }
}

/// The turn back to the next toolpath (#120) follows the order and what is
/// enabled, without going over the cuts again.
#[test]
fn the_turn_back_follows_the_next_toolpath() {
    let path = sample("shaft", "times-shaft");
    let file = path
        .parent()
        .unwrap()
        .join("machines/router-4x.machine.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let text = text.replace(
        "continuous  = true\n",
        "continuous  = true\nunwind = true\n",
    );
    std::fs::write(&file, text).unwrap();
    let mut s = Session::open(&path, &[]).unwrap();
    s.calculate(&Targets::All);
    let (first, worked) = times(&mut s);
    assert_eq!(worked, first.len());
    let on: Vec<String> = s.project.setups[0]
        .toolpaths
        .iter()
        .filter(|t| t.is_enabled())
        .map(|t| t.id.clone())
        .collect();
    assert!(on.len() > 2, "{on:?}");
    let mut changed = 0;
    for id in &on {
        set(&mut s, id, "enabled", "false");
        let (now, worked) = times(&mut s);
        assert_eq!(worked, 0, "{id}");
        changed += usize::from(now.iter().any(|(k, v)| k != id && first[k] != *v));
        assert!(s.undo().is_some());
    }
    assert!(changed > 0, "no toolpath's turn back changed");
    assert_eq!(times(&mut s), (first, 0));
}
