// SPDX-License-Identifier: MIT OR Apache-2.0

//! The job strip (D13 §8): what runs, how far it is, and how the last job
//! ended.

use crate::jobs::{JobKind, Jobs, Outcome};
use crate::text::{data, diagnostic, tr, tr_args};
use fluut_model::Diagnostic;
use fluut_model::project::Project;

#[derive(Clone, PartialEq, Debug)]
pub struct StatusVm {
    pub text: String,
    /// Fraction done, while a job runs.
    pub progress: Option<f32>,
    pub cancellable: bool,
    /// The last job failed.
    pub failed: bool,
    /// The last job failed with errors the window can list (#117).
    pub errors: bool,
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
                JobKind::ReadDrawing => tr_args("job-reading-link", &[("file", &r.subject)]),
                JobKind::PlaceArtwork => tr_args("job-importing", &[("file", &r.subject)]),
                JobKind::ReadLink => tr_args("job-reading-link", &[("file", &r.subject)]),
                JobKind::AddSetup => tr("job-adding-setup"),
                JobKind::AddToolpath => tr("job-adding-toolpath"),
                JobKind::Duplicate => tr("job-duplicating"),
                JobKind::ApplyTemplate => tr("job-applying-template"),
                JobKind::SaveTemplate => tr_args("job-saving", &[("file", &r.subject)]),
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
                JobKind::Fit => tr("job-fitting"),
                JobKind::Post if r.toolpath.is_none() => {
                    tr_args("job-posting", &[("post", &r.subject)])
                }
                JobKind::Calculate | JobKind::Post => {
                    let name = jobs
                        .snapshot
                        .as_ref()
                        .zip(r.toolpath.as_ref())
                        .and_then(|(s, id)| s.toolpath(id))
                        .map_or_else(String::new, |t| t.name.clone());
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
            let (text, failed) = after_save(jobs, text);
            return StatusVm {
                text,
                progress: Some(r.cx.progress.fraction()),
                cancellable: true,
                failed,
                errors: false,
            };
        }
        let refused = jobs.snapshot.as_ref().and_then(|s| s.edit_error.as_ref());
        if let Some(e) = refused.or(jobs.refused.as_ref()) {
            return StatusVm {
                text: tr_args("job-edit-refused", &[("reason", e)]),
                progress: None,
                cancellable: false,
                failed: true,
                errors: false,
            };
        }
        let mut errors = false;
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
                Outcome::DrawingRead(d) => {
                    let file = d.path.file_name();
                    let file = file.map_or_else(String::new, |n| data(n.to_string_lossy()));
                    (tr_args("job-drawing-read", &[("file", &file)]), false)
                }
                Outcome::ArtworkPlaced { name, sheet, .. } => {
                    let on = jobs.snapshot.as_ref().and_then(|s| s.project.setup(sheet));
                    let on = on.map_or_else(String::new, |st| data(&st.name));
                    let args = [("name", &*data(name)), ("sheet", &on)];
                    (tr_args("job-artwork-placed", &args), false)
                }
                Outcome::SetupAdded { id, name } => (setup_added(jobs, id, name), false),
                Outcome::SetupDuplicated { name, .. } => {
                    (tr_args("job-setup-added", &[("name", name)]), false)
                }
                Outcome::TemplateSaved { name, .. } => {
                    (tr_args("job-saved", &[("file", name)]), false)
                }
                Outcome::TemplateRefused(why) => {
                    (tr_args("templates-save-failed", &[("reason", why)]), true)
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
                Outcome::Stale => (tr("job-post-stale"), false),
                Outcome::Posted {
                    files,
                    removed,
                    warnings,
                } => {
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
                    let text = if removed.is_empty() {
                        text
                    } else {
                        let names: Vec<String> =
                            removed.iter().map(|f| f.display().to_string()).collect();
                        let args = [("text", text.as_str()), ("files", &names.join(", "))];
                        tr_args("job-posted-removed", &args)
                    };
                    (text, false)
                }
                Outcome::Simulated { findings } => (
                    tr_args("job-simulated", &[("count", &findings.to_string())]),
                    false,
                ),
                Outcome::Fitted { name } => (tr_args("job-fitted", &[("name", name)]), false),
                Outcome::Cancelled => (tr("job-cancelled"), false),
                Outcome::Abandoned => (tr("job-abandoned"), true),
                Outcome::Failed(d) => {
                    // A message of several lines (a post stopped by its
                    // dialect, #87) gives its first; the window lists the
                    // rest. The first error names its Setup and toolpath,
                    // and the rest are counted (#117).
                    let project = jobs.snapshot.as_ref().map(|s| &s.project);
                    let lines = failure_lines(d, project);
                    let first = lines.first().map(String::as_str).unwrap_or_default();
                    let reason = first.lines().next().unwrap_or_default();
                    let mut text = tr_args("job-failed", &[("reason", reason)]);
                    if d.len() > 1 {
                        let more = (d.len() - 1).to_string();
                        text = tr_args("job-failed-more", &[("text", &text), ("count", &more)]);
                    }
                    errors = !d.is_empty();
                    (text, true)
                }
            },
        };
        // A save that failed while the job ran is not lost with its end.
        let (text, failed) = match &jobs.saved_meanwhile {
            Some(Outcome::Failed(_)) => after_save(jobs, text),
            _ => (text, failed),
        };
        StatusVm {
            text,
            progress: None,
            cancellable: false,
            failed,
            errors,
        }
    }
}

/// `job`, the text of a job, with how the save made beside it ended; whether
/// that failed.
fn after_save(jobs: &Jobs, job: String) -> (String, bool) {
    let (save, failed) = match &jobs.saved_meanwhile {
        Some(Outcome::Saved { file }) => (tr_args("job-saved", &[("file", file)]), false),
        Some(Outcome::Failed(d)) => {
            let lines = failure_lines(d, None);
            let first = lines.first().map(String::as_str).unwrap_or_default();
            let reason = first.lines().next().unwrap_or_default();
            (tr_args("job-failed", &[("reason", reason)]), true)
        }
        _ => return (job, false),
    };
    let text = tr_args("job-saved-meanwhile", &[("job", &job), ("save", &save)]);
    (text, failed)
}

/// Each error as the status bar and the errors window show it: the Setup and
/// the toolpath it happened in, then the message in the window's language
/// (#117). The place is the one the command line prints (#115).
pub fn failure_lines(d: &[Diagnostic], project: Option<&Project>) -> Vec<String> {
    d.iter()
        .map(|x| match project.and_then(|p| x.place(p)) {
            Some(place) => format!("{place}: {}", diagnostic(x)),
            None => diagnostic(x),
        })
        .collect()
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

    /// A failed job names the Setup and the toolpath of the error it shows
    /// and says how many more there are (#117).
    #[test]
    fn a_failure_names_the_setup_and_toolpath_and_counts_the_rest() {
        let mut j = opened("holes");
        let two = vec![
            Diagnostic::error("test.one", "no tap cycle").on("t2"),
            Diagnostic::error("test.two", "too wide").on("t1"),
        ];
        j.last = Some((JobKind::Post, Outcome::Failed(two.clone())));
        let s = StatusVm::new(&j);
        assert!(s.failed && s.errors);
        assert_eq!(
            s.text,
            "Failed: Setup \"Top\", toolpath \"Drill 5 mm\": no tap cycle (and 1 more: click to list them)"
        );
        // One error, or one on no toolpath: no count, no place.
        j.last = Some((JobKind::Post, Outcome::Failed(two[..1].to_vec())));
        assert_eq!(
            StatusVm::new(&j).text,
            "Failed: Setup \"Top\", toolpath \"Drill 5 mm\": no tap cycle"
        );
        j.last = Some((
            JobKind::Post,
            Outcome::Failed(vec![Diagnostic::error("post.load", "no such post")]),
        ));
        assert_eq!(StatusVm::new(&j).text, "Failed: no such post");
        // The window lists every one, each with its place.
        assert_eq!(
            failure_lines(&two, j.snapshot.as_ref().map(|s| &s.project)),
            vec![
                "Setup \"Top\", toolpath \"Drill 5 mm\": no tap cycle".to_owned(),
                "Setup \"Top\", toolpath \"Bore 22 mm\": too wide".to_owned(),
            ]
        );
    }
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
            post: Some("fluut/linuxcnc".into()),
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
            post: Some("fluut/linuxcnc".into()),
            output: Some(out.clone()),
            date: "2026-12-07".into(),
            time: "12:00:00".into(),
        });
        j.wait();
        let s = StatusVm::new(&j);
        assert!(s.failed, "{}", s.text);
        assert!(
            s.text.ends_with(
                "Setup \"Bottom\": cannot post: the Setup is turned to A180, and the post \
                 fluut/linuxcnc has no A axis (its axes: X, Y, Z); choose a post with a rotary A \
                 axis"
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
