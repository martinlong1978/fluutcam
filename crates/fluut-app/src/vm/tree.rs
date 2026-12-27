// SPDX-License-Identifier: MIT OR Apache-2.0

//! The browser (S 08 §8.2, §8.6): Setups → toolpaths with status icons, and
//! the model's bodies.

use super::Selection;
use super::tool_libs::{self, ToolLibRow};
use crate::jobs::{JobKind, Running};
use crate::session::{Snapshot, ToolpathStatus};
use crate::text::{data, tr, tr_args};
use crate::vm::artwork::{self, ArtworkRow};
use crate::vm::playback::clock;
use crate::vm::setup::sheet;
use fluut_model::PValue;
use fluut_model::edit::{ArtworkEdit, Edit, apply};
use fluut_model::project::{SetupKind, plan_id};
use fluut_model::tools::Tool;
use std::path::Path;

/// Status icon of a toolpath row (S 08 §8.6). Each has its own shape, so
/// colour is not the only signal.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum RowStatus {
    NotCalculated,
    /// Percent of the running job.
    Calculating(u8),
    Done,
    Stale,
    Warning,
    Error,
    Disabled,
    /// A named pick is no longer in the model (spec 03 §3.5 item 4).
    Broken,
}

impl RowStatus {
    pub fn of(status: ToolpathStatus) -> RowStatus {
        match status {
            ToolpathStatus::NotCalculated => RowStatus::NotCalculated,
            ToolpathStatus::Done => RowStatus::Done,
            ToolpathStatus::Warning => RowStatus::Warning,
            ToolpathStatus::Stale => RowStatus::Stale,
            ToolpathStatus::Error => RowStatus::Error,
            ToolpathStatus::Disabled => RowStatus::Disabled,
            ToolpathStatus::Broken => RowStatus::Broken,
        }
    }

    pub fn text(self) -> String {
        match self {
            RowStatus::NotCalculated => tr("status-not-calculated"),
            RowStatus::Calculating(p) => {
                tr_args("status-calculating", &[("percent", &p.to_string())])
            }
            RowStatus::Done => tr("status-done"),
            RowStatus::Stale => tr("status-stale"),
            RowStatus::Warning => tr("status-warning"),
            RowStatus::Error => tr("status-error"),
            RowStatus::Disabled => tr("status-disabled"),
            RowStatus::Broken => tr("status-broken"),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct ToolpathRow {
    pub id: String,
    pub label: String,
    /// Toolpath type.
    pub detail: String,
    pub status: RowStatus,
    pub status_text: String,
    pub selected: bool,
    pub enabled: bool,
    /// The tools of one with a list of them, in their order.
    pub parts: Vec<PartRow>,
}

/// One tool of a toolpath with several (D19 §4.2): it is shown, and all that
/// changes it is done to its toolpath.
#[derive(Clone, PartialEq, Debug)]
pub struct PartRow {
    /// `t1~2`.
    pub id: String,
    /// The name of its tool.
    pub label: String,
    pub status: RowStatus,
    pub status_text: String,
    /// Its machining time; empty while it has none.
    pub time: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct SetupRow {
    pub id: String,
    pub label: String,
    /// Setup kind.
    pub detail: String,
    /// Where a Sheet has its Z zero, `Z0 top` (D19 decision 10).
    pub zero: Option<String>,
    /// The artwork on a Sheet, in drawing order; `None` for a Setup of
    /// another kind, which has none.
    pub artwork: Option<Vec<ArtworkRow>>,
    pub selected: bool,
    pub toolpaths: Vec<ToolpathRow>,
}

/// A body under "Model" (#61).
#[derive(Clone, PartialEq, Debug)]
pub struct BodyRow {
    pub id: String,
    pub label: String,
    pub selected: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct TreeVm {
    pub setups: Vec<SetupRow>,
    /// The bodies under "Model".
    pub bodies: Vec<BodyRow>,
    /// The artwork that is on no Sheet, under "Model" too.
    pub loose: Vec<ArtworkRow>,
    /// The tool libraries the project refers to (D06 §7.2.1).
    pub tool_libraries: Vec<ToolLibRow>,
    /// Shown instead of the tree when no project is open.
    pub empty: Option<String>,
}

/// The toolpath that the running job calculates, or the part of one, and its
/// percent.
pub fn calculating(running: Option<&Running>) -> Option<(&str, u8)> {
    let r = running?;
    let calc = matches!(r.kind, JobKind::Calculate | JobKind::Post);
    let id = r.toolpath.as_deref().filter(|_| calc)?;
    let pct = (r.cx.progress.fraction() * 100.0).round().clamp(0.0, 100.0) as u8;
    Some((id, pct))
}

/// The rows of the tools of toolpath `id`, if it has a list.
pub fn parts(s: &Snapshot, id: &str, calculating: Option<(&str, u8)>) -> Vec<PartRow> {
    let made = s.parts.get(id).into_iter().flatten();
    made.map(|t| {
        let status = match calculating {
            Some((id, p)) if id == t.id => RowStatus::Calculating(p),
            _ => RowStatus::of(s.status(&t.id)),
        };
        let time = s.times.get(&t.id);
        PartRow {
            id: t.id.clone(),
            label: tool_name(s, &t.tool),
            status,
            status_text: status.text(),
            time: time.map_or_else(String::new, |t| clock(*t)),
        }
    })
    .collect()
}

/// The name of the tool `reference`, or its id, or else the reference.
pub fn tool_name(s: &Snapshot, reference: &str) -> String {
    let name = |t: &Tool| data(if t.name.is_empty() { &t.id } else { &t.name });
    (s.tools.get(reference)).map_or_else(|| data(reference), name)
}

impl TreeVm {
    pub fn new(snap: Option<&Snapshot>, running: Option<&Running>, sel: &Selection) -> TreeVm {
        let Some(s) = snap else {
            return TreeVm {
                empty: Some(tr("browser-empty")),
                ..TreeVm::default()
            };
        };
        let calculating = calculating(running);
        let resolved = fluut_model::setup::resolve_all(&s.project);
        let setups = s
            .project
            .setups
            .iter()
            .zip(&resolved)
            .map(|(st, rs)| SetupRow {
                id: st.id.clone(),
                label: data(&st.name),
                // The kind may be inherited (#113).
                detail: data(
                    rs.as_ref()
                        .map_or_else(|_| st.kind.map_or("", |k| k.as_str()), |r| r.kind.as_str()),
                ),
                zero: rs.as_ref().ok().and_then(sheet::zero_mark),
                artwork: (rs.as_ref().is_ok_and(|r| r.kind == SetupKind::Sheet))
                    .then(|| artwork::rows_on(s, &st.id, sel)),
                selected: *sel == Selection::Setup(st.id.clone()),
                toolpaths: st
                    .toolpaths
                    .iter()
                    .map(|t| {
                        let status = match &calculating {
                            Some((id, p)) if plan_id(id) == t.id => RowStatus::Calculating(*p),
                            _ => RowStatus::of(s.status(&t.id)),
                        };
                        ToolpathRow {
                            id: t.id.clone(),
                            label: data(&t.name),
                            detail: data(t.kind().as_str()),
                            status,
                            status_text: status.text(),
                            selected: *sel == Selection::Toolpath(t.id.clone()),
                            enabled: t.is_enabled(),
                            parts: parts(s, &t.id, calculating),
                        }
                    })
                    .collect(),
            })
            .collect();
        let bodies = s
            .project
            .geometry
            .iter()
            .flat_map(|g| g.bodies.iter())
            .map(|b| BodyRow {
                id: b.id.clone(),
                label: match &b.name {
                    Some(n) if !n.is_empty() => data(n),
                    _ => tr_args("browser-body", &[("id", &b.id)]),
                },
                selected: *sel == Selection::Body(b.id.clone()),
            })
            .collect();
        let dir = s.path.parent().map(Path::to_path_buf).unwrap_or_default();
        TreeVm {
            setups,
            bodies,
            loose: artwork::rows_nowhere(s, sel),
            tool_libraries: tool_libs::rows(&s.project, &dir, &s.warnings),
            empty: None,
        }
    }
}

/// The edit that renames a row. A blank name is refused.
pub fn rename_edit(item: &Selection, name: &str) -> Option<Edit> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let text = PValue::Enum(name.to_owned()).to_toml();
    match item {
        Selection::Setup(id) => Some(Edit::set_setup_field(id, "name", Some(&text))),
        Selection::Toolpath(id) => Some(Edit::set_toolpath_field(id, "name", Some(&text))),
        Selection::Artwork(a) => Some(Edit::Artwork(ArtworkEdit::Set {
            artwork: a.whole_one()?.to_owned(),
            key: "name".to_owned(),
            value: Some(text),
        })),
        _ => None,
    }
}

/// The name a rename starts from.
pub fn name_of(s: &Snapshot, item: &Selection) -> Option<String> {
    match item {
        Selection::Setup(id) => s.project.setup(id).map(|x| x.name.clone()),
        Selection::Toolpath(id) => s.project.toolpath(id).map(|(_, t)| t.name.clone()),
        Selection::Artwork(a) => s.project.artwork(a.whole_one()?).map(|a| a.name.clone()),
        _ => None,
    }
}

/// The edit that removes a Setup or a toolpath. Artwork goes with its
/// drawing: [`crate::jobs::Edit::RemoveArtwork`].
pub fn delete_edit(item: &Selection) -> Option<Edit> {
    match item {
        Selection::Setup(id) => Some(Edit::RemoveSetup(id.clone())),
        Selection::Toolpath(id) => Some(Edit::RemoveToolpath(id.clone())),
        _ => None,
    }
}

/// The edit that turns a toolpath on or off. Enabled is the default, so on
/// clears the key.
pub fn enable_edit(toolpath: &str, on: bool) -> Edit {
    Edit::set_toolpath_field(toolpath, "enabled", (!on).then_some("false"))
}

/// Keeps an edit the model takes: a move that would break a `based_on`
/// chain has none (spec 03 §3.9.4).
fn allowed(s: &Snapshot, e: Edit) -> Option<Edit> {
    apply(&s.project, &e).ok().map(|_| e)
}

fn move_setup(s: &Snapshot, id: &str, to: usize) -> Option<Edit> {
    let from = s.project.setup_index(id)?;
    (from != to).then_some(())?;
    allowed(
        s,
        Edit::MoveSetup {
            id: id.to_owned(),
            to: to as u32,
        },
    )
}

fn move_toolpath(s: &Snapshot, id: &str, setup: &str, to: usize) -> Option<Edit> {
    let (from, _) = s.project.toolpath(id)?;
    if from.id == setup && from.toolpaths.iter().position(|t| t.id == id) == Some(to) {
        return None;
    }
    allowed(
        s,
        Edit::MoveToolpath {
            id: id.to_owned(),
            setup: setup.to_owned(),
            to: to as u32,
        },
    )
}

fn move_artwork(s: &Snapshot, sheet: &str, id: &str, to: usize) -> Option<Edit> {
    let from = place_on(s, sheet, id)?;
    (from != to).then_some(())?;
    allowed(
        s,
        Edit::Artwork(ArtworkEdit::MovePlace {
            setup: sheet.to_owned(),
            artwork: id.to_owned(),
            to: to as u32,
        }),
    )
}

/// The place of artwork `id` in the drawing order of `sheet`.
fn place_on(s: &Snapshot, sheet: &str, id: &str) -> Option<usize> {
    let on = &s.project.setup(sheet)?.artwork;
    on.iter().position(|x| x.artwork == id)
}

/// Where a Setup, toolpath or artwork row stands in its list: its index and the
/// length of the list.
pub fn position(s: &Snapshot, item: &Selection) -> Option<(usize, usize)> {
    match item {
        Selection::Setup(id) => Some((s.project.setup_index(id)?, s.project.setups.len())),
        Selection::Toolpath(id) => {
            let (st, _) = s.project.toolpath(id)?;
            Some((
                st.toolpaths.iter().position(|t| t.id == *id)?,
                st.toolpaths.len(),
            ))
        }
        Selection::Artwork(a) => {
            let sheet = a.sheet.as_deref()?;
            let i = place_on(s, sheet, a.whole_one()?)?;
            Some((i, s.project.setup(sheet)?.artwork.len()))
        }
        _ => None,
    }
}

/// Whether the model takes the removal of a row: a Setup that another is
/// based on stays.
pub fn can_delete(s: &Snapshot, item: &Selection) -> bool {
    if let Selection::Artwork(a) = item {
        let mut all = a.artworks().into_iter();
        return !a.is_inside() && all.all(|id| s.project.artwork(id).is_some());
    }
    delete_edit(item).is_some_and(|e| apply(&s.project, &e).is_ok())
}

/// The edit that moves a row up (`up`) or down within its list, if it can.
pub fn step_edit(s: &Snapshot, item: &Selection, up: bool) -> Option<Edit> {
    let shift = |i: usize, n: usize| {
        if up {
            i.checked_sub(1)
        } else {
            Some(i + 1).filter(|j| *j < n)
        }
    };
    match item {
        Selection::Setup(id) => {
            let i = s.project.setup_index(id)?;
            move_setup(s, id, shift(i, s.project.setups.len())?)
        }
        Selection::Toolpath(id) => {
            let (st, _) = s.project.toolpath(id)?;
            let i = st.toolpaths.iter().position(|t| t.id == *id)?;
            move_toolpath(s, id, &st.id, shift(i, st.toolpaths.len())?)
        }
        Selection::Artwork(a) => {
            let (i, n) = position(s, item)?;
            move_artwork(s, a.sheet.as_deref()?, a.whole_one()?, shift(i, n)?)
        }
        _ => None,
    }
}

/// The edit for dropping row `item` on row `on`: a toolpath takes the place
/// of the toolpath it lands on, or goes last in the Setup it lands on; a
/// Setup takes the place of the Setup it lands on, and an artwork that of the
/// artwork of the same Sheet.
pub fn drop_edit(s: &Snapshot, item: &Selection, on: &Selection) -> Option<Edit> {
    match (item, on) {
        (Selection::Setup(a), Selection::Setup(b)) => move_setup(s, a, s.project.setup_index(b)?),
        (Selection::Toolpath(a), Selection::Toolpath(b)) => {
            let (st, _) = s.project.toolpath(b)?;
            let to = st.toolpaths.iter().position(|t| t.id == *b)?;
            move_toolpath(s, a, &st.id, to)
        }
        (Selection::Toolpath(a), Selection::Setup(b)) => {
            let st = s.project.setup(b)?;
            let same = st.toolpaths.iter().any(|t| t.id == *a);
            move_toolpath(s, a, b, st.toolpaths.len() - usize::from(same))
        }
        (Selection::Artwork(a), Selection::Artwork(b)) if a.sheet == b.sheet => {
            let sheet = a.sheet.as_deref()?;
            move_artwork(
                s,
                sheet,
                a.whole_one()?,
                place_on(s, sheet, b.whole_one()?)?,
            )
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::CalcTargets;
    use crate::session::tests::opened;

    fn run(j: &mut crate::jobs::Jobs, e: Edit) -> std::sync::Arc<Snapshot> {
        j.edit(crate::jobs::Edit::Model(e));
        j.wait_snapshot().unwrap()
    }

    fn order(s: &Snapshot) -> Vec<String> {
        s.project.setups[0]
            .toolpaths
            .iter()
            .map(|t| t.id.clone())
            .collect()
    }

    #[test]
    fn rename_refuses_a_blank_name() {
        let mut j = opened("block");
        let t = Selection::Toolpath("t1".into());
        assert_eq!(rename_edit(&t, "   "), None);
        let s = run(&mut j, rename_edit(&t, " Roughing ").unwrap());
        assert_eq!(s.project.toolpath("t1").unwrap().1.name, "Roughing");
        let st = Selection::Setup("s1".into());
        let s = run(&mut j, rename_edit(&st, "First \"op\"").unwrap());
        assert_eq!(s.project.setup("s1").unwrap().name, "First \"op\"");
        assert_eq!(name_of(&s, &st).as_deref(), Some("First \"op\""));
    }

    #[test]
    fn steps_stay_in_the_list_and_undo() {
        let mut j = opened("block");
        let s = j.snapshot.clone().unwrap();
        let t1 = Selection::Toolpath("t1".into());
        let t3 = Selection::Toolpath("t3".into());
        assert_eq!(step_edit(&s, &t1, true), None);
        assert_eq!(step_edit(&s, &t3, false), None);
        let s = run(&mut j, step_edit(&s, &t1, false).unwrap());
        assert_eq!(order(&s), ["t2", "t1", "t3"]);
        let s = run(&mut j, step_edit(&s, &t3, true).unwrap());
        assert_eq!(order(&s), ["t2", "t3", "t1"]);
        j.undo();
        j.wait();
        assert_eq!(order(j.snapshot.as_ref().unwrap()), ["t2", "t1", "t3"]);
    }

    #[test]
    fn drops_move_rows_and_respect_based_on() {
        let mut j = opened("block");
        j.add_setup(fluut_model::project::SetupKind::ThreeAxis, Some("s1"));
        j.wait();
        let s = j.snapshot.clone().unwrap();
        let child = s.project.setups[1].id.clone();
        let (a, b) = (
            Selection::Setup("s1".into()),
            Selection::Setup(child.clone()),
        );
        // A parent must stay before its child, either way round.
        assert_eq!(drop_edit(&s, &a, &b), None);
        assert_eq!(drop_edit(&s, &b, &a), None);
        assert_eq!(step_edit(&s, &a, false), None);
        // A toolpath dropped on a toolpath takes its place.
        let t1 = Selection::Toolpath("t1".into());
        let t3 = Selection::Toolpath("t3".into());
        assert_eq!(drop_edit(&s, &t1, &t1), None);
        let s = run(&mut j, drop_edit(&s, &t3, &t1).unwrap());
        assert_eq!(order(&s), ["t3", "t1", "t2"]);
        // On a Setup row it goes last: there, and here.
        let s = run(&mut j, drop_edit(&s, &t3, &a).unwrap());
        assert_eq!(order(&s), ["t1", "t2", "t3"]);
        let s = run(&mut j, drop_edit(&s, &t1, &b).unwrap());
        assert_eq!(order(&s), ["t2", "t3"]);
        assert_eq!(s.project.setup(&child).unwrap().toolpaths[0].id, "t1");
    }

    /// A toolpath with two tools has a row for each, with its own state and
    /// time, and one state for them together (#144).
    #[test]
    fn the_parts_of_a_plan_are_below_it() {
        use crate::session::tests::plans::{TWO, planned};
        let mut j = planned(TWO);
        let row = |j: &crate::jobs::Jobs| {
            let t = TreeVm::new(j.snapshot.as_deref(), j.running.as_ref(), &Selection::None);
            assert!(
                t.setups[0].toolpaths[1..]
                    .iter()
                    .all(|r| r.parts.is_empty())
            );
            t.setups[0].toolpaths[0].clone()
        };
        let before = row(&j);
        assert_eq!(before.label, "Pocket");
        let names: Vec<_> = (before.parts.iter())
            .map(|p| (&*p.id, &*p.label, p.status, &*p.time))
            .collect();
        let none = RowStatus::NotCalculated;
        let want = [
            ("t1~1", "12 mm flat end mill", none, ""),
            ("t1~2", "6 mm flat", none, ""),
        ];
        assert_eq!(names, want);
        j.calculate(CalcTargets::All);
        while (j.running.as_ref()).is_some_and(|r| r.toolpath.as_deref() != Some("t1~2")) {
            assert!(j.wait_event());
        }
        // The second tool runs, and with it the toolpath.
        let now = row(&j);
        assert!(matches!(now.status, RowStatus::Calculating(_)), "{now:?}");
        assert!(matches!(now.parts[1].status, RowStatus::Calculating(_)));
        assert!(!matches!(now.parts[0].status, RowStatus::Calculating(_)));
        j.wait();
        let done = row(&j);
        let s = j.snapshot.clone().unwrap();
        for p in &done.parts {
            assert_eq!(p.time, crate::vm::playback::clock(s.times[&p.id]));
            assert_eq!(p.status_text, p.status.text());
        }
        assert_eq!(done.status, RowStatus::of(s.status("t1")));
    }

    #[test]
    fn delete_and_enable_undo() {
        let mut j = opened("block");
        let t = Selection::Toolpath("t2".into());
        let s = run(&mut j, enable_edit("t2", false));
        let row = |s: &Snapshot| {
            TreeVm::new(Some(s), None, &Selection::None).setups[0].toolpaths[1].clone()
        };
        assert!(!row(&s).enabled);
        assert_eq!(row(&s).status, RowStatus::Disabled);
        let s = run(&mut j, enable_edit("t2", true));
        assert!(row(&s).enabled);
        assert_eq!(s.project.toolpath("t2").unwrap().1.enabled, None);
        let s = run(&mut j, delete_edit(&t).unwrap());
        assert_eq!(order(&s), ["t1", "t3"]);
        j.undo();
        j.wait();
        assert_eq!(order(j.snapshot.as_ref().unwrap()), ["t1", "t2", "t3"]);
        // A parent cannot go while a child names it: the refusal is the edit's.
        assert_eq!(delete_edit(&Selection::None), None);
    }

    #[test]
    fn no_project() {
        let t = TreeVm::new(None, None, &Selection::None);
        assert!(t.setups.is_empty());
        assert_eq!(
            t.empty.as_deref(),
            Some("Open a project to see its Setups and toolpaths.")
        );
    }

    /// A Setup that inherits its kind shows the inherited kind (#113).
    #[test]
    fn an_inherited_kind_shows_in_the_browser() {
        let j = opened("flipside");
        let t = TreeVm::new(j.snapshot.as_deref(), None, &Selection::None);
        let kinds: Vec<_> = t.setups.iter().map(|s| s.detail.as_str()).collect();
        assert_eq!(kinds, ["indexed", "indexed"]);
    }

    #[test]
    fn block_before_and_after_calculating() {
        let mut j = opened("block");
        let sel = Selection::Toolpath("t2".into());
        let t = TreeVm::new(j.snapshot.as_deref(), None, &sel);
        assert_eq!(t.setups.len(), 1);
        let s = &t.setups[0];
        assert_eq!((s.label.as_str(), s.detail.as_str()), ("Top", "three_axis"));
        let names: Vec<_> = s.toolpaths.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(names, ["Pocket", "Pocket floor raster", "Cut out"]);
        assert!(
            s.toolpaths
                .iter()
                .all(|r| r.status == RowStatus::NotCalculated)
        );
        assert!(s.toolpaths[1].selected && !s.toolpaths[0].selected);
        assert_eq!(
            t.bodies,
            [BodyRow {
                id: "b-494".into(),
                label: "pocket_block".into(),
                selected: false,
            }]
        );
        let body = Selection::Body("b-494".into());
        assert!(TreeVm::new(j.snapshot.as_deref(), None, &body).bodies[0].selected);

        j.calculate(CalcTargets::All);
        // While running, the current toolpath shows a progress ring.
        while j.running.as_ref().is_some_and(|r| r.toolpath.is_none()) {
            assert!(j.wait_event());
        }
        let t = TreeVm::new(j.snapshot.as_deref(), j.running.as_ref(), &sel);
        assert!(
            t.setups[0]
                .toolpaths
                .iter()
                .any(|r| matches!(r.status, RowStatus::Calculating(_))),
            "{t:?}"
        );
        j.wait();
        let t = TreeVm::new(j.snapshot.as_deref(), None, &sel);
        let st: Vec<RowStatus> = t.setups[0].toolpaths.iter().map(|r| r.status).collect();
        // The cut-out goes below the stock: a warning (as in the CLI test).
        assert_eq!(st, [RowStatus::Done, RowStatus::Done, RowStatus::Warning]);
        assert_eq!(
            t.setups[0].toolpaths[2].status_text,
            "Calculated with warnings"
        );
    }
}
