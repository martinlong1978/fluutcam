// SPDX-License-Identifier: MIT OR Apache-2.0

//! The job strip (D13 §8): what runs, how far it is, and how the last job
//! ended.

use crate::jobs::{JobKind, Jobs, Outcome};
use crate::text::{diagnostic, tr, tr_args};

#[derive(Clone, PartialEq, Debug)]
pub struct StatusVm {
    pub text: String,
    /// Fraction done, while a job runs.
    pub progress: Option<f32>,
    pub cancellable: bool,
    /// The last job failed.
    pub failed: bool,
}

impl StatusVm {
    pub fn new(jobs: &Jobs) -> StatusVm {
        if let Some(r) = &jobs.running {
            let (done, total) = r.cx.progress.get();
            let text = match r.kind {
                JobKind::Open => tr_args("job-opening", &[("file", &r.subject)]),
                JobKind::New => tr_args("job-creating", &[("file", &r.subject)]),
                JobKind::Save => tr_args("job-saving", &[("file", &r.subject)]),
                JobKind::Import => tr_args("job-importing", &[("file", &r.subject)]),
                JobKind::Reimport => tr("job-reimporting"),
                JobKind::Update => tr("job-updating"),
                JobKind::ReadLink => tr_args("job-reading-link", &[("file", &r.subject)]),
                JobKind::AddSetup => tr("job-adding-setup"),
                JobKind::AddToolpath => tr("job-adding-toolpath"),
                JobKind::Duplicate => tr("job-duplicating"),
                JobKind::Undo => tr("job-undoing"),
                JobKind::Redo => tr("job-redoing"),
                JobKind::Simulate => {
                    let name = jobs
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.project.setup(&r.subject))
                        .map_or_else(|| r.subject.clone(), |s| s.name.clone());
                    tr_args("job-simulating", &[("setup", &name)])
                }
                JobKind::Post if r.toolpath.is_none() => {
                    tr_args("job-posting", &[("post", &r.subject)])
                }
                JobKind::Calculate | JobKind::Post => {
                    let name = jobs
                        .snapshot
                        .as_ref()
                        .zip(r.toolpath.as_ref())
                        .and_then(|(s, id)| s.project.toolpath(id))
                        .map_or_else(String::new, |(_, t)| t.name.clone());
                    tr_args(
                        "job-calculating",
                        &[
                            ("name", &name),
                            ("done", &(done + 1).min(total).to_string()),
                            ("total", &total.to_string()),
                        ],
                    )
                }
            };
            return StatusVm {
                text,
                progress: Some(r.cx.progress.fraction()),
                cancellable: true,
                failed: false,
            };
        }
        if let Some(e) = jobs.snapshot.as_ref().and_then(|s| s.edit_error.as_ref()) {
            return StatusVm {
                text: tr_args("job-edit-refused", &[("reason", e)]),
                progress: None,
                cancellable: false,
                failed: true,
            };
        }
        let (text, failed) = match &jobs.last {
            None => (tr("job-idle"), false),
            Some((_, o)) => match o {
                Outcome::Opened { file } => (tr_args("job-opened", &[("file", file)]), false),
                Outcome::Recovered { file, changes } => (
                    tr_args(
                        "job-recovered",
                        &[("file", file), ("count", &changes.to_string())],
                    ),
                    false,
                ),
                Outcome::RecoveryOffered(o) => (
                    tr_args(
                        "job-recovery-offered",
                        &[(
                            "file",
                            &o.path
                                .file_name()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                        )],
                    ),
                    false,
                ),
                Outcome::OpenedReadOnly { file } => {
                    (tr_args("job-opened-read-only", &[("file", file)]), false)
                }
                Outcome::LockOffered(o) => (
                    tr_args(
                        "job-lock-offered",
                        &[(
                            "file",
                            &o.path
                                .file_name()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                        )],
                    ),
                    false,
                ),
                Outcome::Created { file } => (tr_args("job-created", &[("file", file)]), false),
                Outcome::Saved { file } => (tr_args("job-saved", &[("file", file)]), false),
                Outcome::Imported { file, bodies } => (
                    tr_args(
                        "job-imported",
                        &[("file", file), ("count", &bodies.to_string())],
                    ),
                    false,
                ),
                Outcome::SetupAdded { id, name } => (setup_added(jobs, id, name), false),
                Outcome::SetupDuplicated { name, .. } => {
                    (tr_args("job-setup-added", &[("name", name)]), false)
                }
                Outcome::ToolpathAdded { name, .. } => {
                    (tr_args("job-toolpath-added", &[("name", name)]), false)
                }
                Outcome::Reimported { reports } => (
                    tr_args(
                        "job-reimported",
                        &[
                            ("count", &reports.len().to_string()),
                            (
                                "unmatched",
                                &reports
                                    .iter()
                                    .map(|r| r.unmatched.len())
                                    .sum::<usize>()
                                    .to_string(),
                            ),
                        ],
                    ),
                    false,
                ),
                Outcome::Updated { reports } => {
                    let mut broken: Vec<&str> = reports.iter().flat_map(|r| r.broken()).collect();
                    broken.sort_unstable();
                    broken.dedup();
                    (
                        tr_args(
                            "job-updated",
                            &[
                                ("count", &reports.len().to_string()),
                                ("broken", &broken.len().to_string()),
                            ],
                        ),
                        !broken.is_empty(),
                    )
                }
                Outcome::LinkRead(l) => {
                    let file = l
                        .path
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    (tr_args("job-reading-link", &[("file", &file)]), false)
                }
                Outcome::Undone { label } => (tr_args("job-undone", &[("label", label)]), false),
                Outcome::Redone { label } => (tr_args("job-redone", &[("label", label)]), false),
                Outcome::Calculated { count } => (
                    tr_args("job-calculated", &[("count", &count.to_string())]),
                    false,
                ),
                Outcome::Programmed(_) => (tr("job-programmed"), false),
                Outcome::Posted { files, warnings } => {
                    let names: Vec<String> =
                        files.iter().map(|f| f.display().to_string()).collect();
                    let files = names.join(", ");
                    let text = if warnings.is_empty() {
                        tr_args("job-posted", &[("files", &files)])
                    } else if warnings.len() == 1 {
                        tr_args("job-posted-warning", &[("files", &files)])
                    } else {
                        tr_args(
                            "job-posted-warnings",
                            &[("files", &files), ("count", &warnings.len().to_string())],
                        )
                    };
                    (text, false)
                }
                Outcome::Simulated { findings } => (
                    tr_args("job-simulated", &[("count", &findings.to_string())]),
                    false,
                ),
                Outcome::Cancelled => (tr("job-cancelled"), false),
                Outcome::Failed(d) => {
                    // A message of several lines (a post stopped by its
                    // dialect, #87) gives its first; the window lists the
                    // rest.
                    let reason = d.first().map(diagnostic).unwrap_or_default();
                    let reason = reason.lines().next().unwrap_or_default();
                    (tr_args("job-failed", &[("reason", reason)]), true)
                }
            },
        };
        StatusVm {
            text,
            progress: None,
            cancellable: false,
            failed,
        }
    }
}

/// "Added Setup 2", and for a new rotary or indexed Setup based on no other
/// while an earlier one could be its parent, how to share that one's frame
/// (#26).
fn setup_added(jobs: &Jobs, id: &str, name: &str) -> String {
    let parent = jobs.snapshot.as_ref().and_then(|s| {
        let st = s.project.setup(id).filter(|st| st.based_on.is_none())?;
        let r = fluut_model::setup::resolve_setup(&s.project, &st.id).ok()?;
        if !r.kind.is_rotary() {
            return None;
        }
        crate::vm::setup::based_on::parents(s, id)
            .into_iter()
            .next()
    });
    match parent {
        Some((_, p)) => tr_args("job-setup-added-hint", &[("name", name), ("parent", &p)]),
        None => tr_args("job-setup-added", &[("name", name)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::tests::opened;
    use fluut_model::project::SetupKind;

    #[test]
    fn a_new_rotary_setup_says_how_to_share_the_frame() {
        let mut j = opened("shaft");
        j.add_setup(SetupKind::Indexed, None);
        j.wait();
        assert_eq!(
            StatusVm::new(&j).text,
            "Added Setup 2. To share the frame of Turn, choose Turn in Based on, \
             at the top of the inspector."
        );
        // Based on it already: nothing to say.
        j.add_setup(SetupKind::Rotary, Some("s1"));
        j.wait();
        assert_eq!(StatusVm::new(&j).text, "Added Setup 3");
        // A 3-axis Setup cannot share a rotary frame.
        let mut j = opened("shaft");
        j.add_setup(SetupKind::ThreeAxis, None);
        j.wait();
        assert_eq!(StatusVm::new(&j).text, "Added Setup 2");
    }

    /// UAT-PST-32 and UAT-SET-78: a work offset the post cannot write
    /// stops posting in the window as on the command line (#82): the status
    /// bar shows the error, and no file is written.
    #[test]
    fn a_work_offset_the_post_cannot_write_fails_the_post() {
        let src = crate::session::tests::project("boss");
        let from = src.parent().unwrap();
        let d = std::env::temp_dir().join(format!("fluut-app-dialect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("tools")).unwrap();
        for f in ["boss.step", "tools/shop.toml"] {
            std::fs::copy(from.join(f), d.join(f)).unwrap();
        }
        let p = std::fs::read_to_string(&src).unwrap().replace(
            "kind     = \"three_axis\"",
            "kind     = \"three_axis\"\nwork_offset = \"G59.9\"",
        );
        std::fs::write(d.join("boss.fluut"), p).unwrap();
        let mut j = Jobs::start(|| {});
        j.open(d.join("boss.fluut"));
        j.wait();
        let out = d.join("boss.gcode");
        j.post(crate::jobs::PostRequest {
            post: "fluut/linuxcnc".into(),
            output: Some(out.clone()),
            date: "2026-12-04".into(),
            time: "12:00:00".into(),
        });
        j.wait();
        let s = StatusVm::new(&j);
        assert!(s.failed, "{}", s.text);
        assert!(
            s.text.ends_with(
                "Setup \"Top\": cannot post: the work offset \"G59.9\" is not one this post \
                 can write (it offers: G54, G55, G56, G57, G58, G59, G59.1, G59.2, G59.3); \
                 choose one of them for the Setup"
            ),
            "{}",
            s.text
        );
        assert!(!out.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// UAT-PST-35: an indexed Setup that needs a turn stops posting in the
    /// window, as on the command line, with a post that cannot turn the
    /// part (#100).
    #[test]
    fn an_index_turn_the_post_cannot_make_fails_the_post() {
        let mut j = opened("flipside");
        let d = std::env::temp_dir().join(format!("fluut-app-no-turn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let out = d.join("flipside.ngc");
        j.post(crate::jobs::PostRequest {
            post: "fluut/linuxcnc".into(),
            output: Some(out.clone()),
            date: "2026-12-07".into(),
            time: "12:00:00".into(),
        });
        j.wait();
        let s = StatusVm::new(&j);
        assert!(s.failed, "{}", s.text);
        assert!(
            s.text.ends_with(
                "Setup \"Bottom\": cannot post: the Setup is turned to A180, and the post has \
                 no rotary axis (rotary.enabled) or `rotary_index` block to turn the part; \
                 choose a post with a rotary axis"
            ),
            "{}",
            s.text
        );
        assert!(!out.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn idle_open_and_failed() {
        let j = Jobs::start(|| {});
        assert_eq!(StatusVm::new(&j).text, "Ready");
        let j = opened("boss");
        assert_eq!(StatusVm::new(&j).text, "Opened boss.fluut");
        let mut j = Jobs::start(|| {});
        j.open("/no/such.fluut".into());
        let s = StatusVm::new(&j);
        assert!(s.cancellable && s.progress.is_some());
        assert_eq!(s.text, "Opening such.fluut");
        j.wait();
        let s = StatusVm::new(&j);
        assert!(
            s.failed && s.text.starts_with("Failed: cannot read"),
            "{}",
            s.text
        );
    }
}
