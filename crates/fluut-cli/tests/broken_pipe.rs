// SPDX-License-Identifier: MIT OR Apache-2.0

//! A closed stdout pipe ends a command quietly (issue #93): no panic text,
//! no crash report, exit status 0.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn tmp(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_closed_output_pipe_ends_the_command_quietly() {
    let dir = tmp("broken-pipe");
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    // Far more output than any pipe buffer holds, so the child is still
    // writing when the reader goes away.
    let script = dir.join("long.rhai");
    std::fs::write(&script, "for i in 0..300000 { print(`line ${i}`); }").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_fluut"))
        .env("FLUUT_DATA_DIR", env!("CARGO_TARGET_TMPDIR"))
        .arg("run")
        .arg(&script)
        .env("FLUUT_DATA_DIR", &data)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Read the first line, as `head -1` does, then close the pipe.
    let mut first = String::new();
    {
        let stdout = child.stdout.take().unwrap();
        BufReader::new(stdout).read_line(&mut first).unwrap();
    }
    assert_eq!(first, "line 0\n");
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert!(!stderr.contains("crash report"), "{stderr}");
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    let reports = data.join("crashes");
    let saved = std::fs::read_dir(&reports).map_or(0, Iterator::count);
    assert_eq!(saved, 0, "a crash report was written in {reports:?}");
}
