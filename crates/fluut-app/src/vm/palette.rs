// SPDX-License-Identifier: MIT OR Apache-2.0

//! The command palette (S 08 §8.8, #60): every command in one searchable
//! list.

use super::ribbon::{Command, MenuAction, RibbonCx, RibbonVm, Stage, menu_commands};
use super::shortcuts::Chord;
use crate::jobs::Jobs;
use crate::text::{tr, tr_args};

/// Opens and closes the palette. Fixed: the shortcuts window keeps it.
pub fn shortcut() -> Chord {
    Chord::ctrl("K")
}

/// What a row does.
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    /// A command, as the ribbon runs it.
    Run(MenuAction),
    /// Selects an object and shows it (#112).
    GoTo(Goto),
}

/// One row of the palette.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub action: Action,
    pub stage: Stage,
    pub label: String,
    pub place: String,
    pub keys: Option<String>,
    pub enabled: bool,
    pub checked: bool,
    pub reason: Option<String>,
}

/// What the user has typed, and the row the keys are on.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct PaletteState {
    pub query: String,
    pub selected: usize,
}

impl PaletteState {
    /// Moves the row by `delta` within `len` rows, stopping at the ends.
    pub fn step(&mut self, delta: isize, len: usize) {
        let last = len.saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }

    /// Keeps the row inside `len` rows; a new query starts at the first.
    pub fn clamp(&mut self, len: usize) {
        self.selected = self.selected.min(len.saturating_sub(1));
    }
}

/// The palette: the rows that match the query, best first.
#[derive(Debug)]
pub struct PaletteVm {
    pub entries: Vec<Entry>,
    /// One ribbon per stage: a row runs against the one it was read from.
    vms: Vec<RibbonVm>,
}

/// The words of a text, lower case: a word starts at a letter or digit.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

struct Row {
    entry: Entry,
    label_words: Vec<String>,
    other_words: Vec<String>,
}

impl Row {
    /// How well the row matches every word of the query: lower is better;
    /// `None` when a word matches no word start.
    fn score(&self, query: &[String]) -> Option<usize> {
        let mut total = 0;
        for q in query {
            let in_label = self
                .label_words
                .iter()
                .position(|w| w.starts_with(q.as_str()));
            let score = match in_label {
                Some(0) => 0,
                Some(_) => 1,
                None if self.other_words.iter().any(|w| w.starts_with(q.as_str())) => 2,
                None => return None,
            };
            total += score;
        }
        Some(total)
    }
}

impl PaletteVm {
    /// The commands for `cx.selection`, those matching `query`. Every
    /// command comes from [`Command::all`] and the stages of the ribbon.
    pub fn new(jobs: &Jobs, cx: RibbonCx<'_>, query: &str) -> PaletteVm {
        let vms: Vec<RibbonVm> = Stage::ALL
            .into_iter()
            .map(|stage| RibbonVm::new(jobs, RibbonCx { stage, ..cx }))
            .collect();
        let mut rows = rows(&vms, cx.stage);
        let query: Vec<String> = words(query);
        // Objects only when something is typed: they would bury the list.
        if !query.is_empty() {
            rows.extend(jobs.snapshot.as_deref().into_iter().flat_map(objects::rows));
        }
        let mut ranked: Vec<(usize, Row)> = rows
            .into_iter()
            .filter_map(|r| r.score(&query).map(|s| (s, r)))
            .collect();
        // Stable: equal scores keep the ribbon's order.
        ranked.sort_by_key(|(s, _)| *s);
        PaletteVm {
            entries: ranked.into_iter().map(|(_, r)| r.entry).collect(),
            vms,
        }
    }

    /// The ribbon of `stage`, to run a row of it.
    pub fn vm(&self, stage: Stage) -> &RibbonVm {
        &self.vms[Stage::ALL.iter().position(|s| *s == stage).unwrap_or(0)]
    }
}

/// Where the ribbon puts each command: the stages and groups, in order.
fn places(vms: &[RibbonVm]) -> Vec<(Command, Vec<(Stage, String)>)> {
    let mut out: Vec<(Command, Vec<(Stage, String)>)> = Vec::new();
    for vm in vms {
        for g in &vm.groups {
            for item in &g.items {
                let mut inside = vec![item.command];
                menu_commands(item.menu.as_deref().unwrap_or_default(), &mut inside);
                for c in inside {
                    match out.iter_mut().find(|(x, _)| *x == c) {
                        Some((_, p)) => p.push((vm.stage, g.label.clone())),
                        None => out.push((c, vec![(vm.stage, g.label.clone())])),
                    }
                }
            }
        }
    }
    out
}

fn rows(vms: &[RibbonVm], current: Stage) -> Vec<Row> {
    let mut placed = places(vms);
    // Commands no stage shows (the roll glyphs of the view cube).
    for c in Command::all() {
        if !placed.iter().any(|(x, _)| *x == c) {
            placed.push((c, vec![(current, tr("palette-place-view"))]));
        }
    }
    let stage_vm = |s: Stage| &vms[Stage::ALL.iter().position(|x| *x == s).unwrap_or(0)];
    let mut rows = Vec::new();
    for (c, at) in placed {
        if c.menu_only() && !matches!(c, Command::BaseOn | Command::ChoosePost) {
            continue;
        }
        let (stage, group) = at[0].clone();
        let vm = stage_vm(stage);
        // The Draw tab shows these for every Setup, with the reason.
        let drawn = matches!(
            c,
            Command::PlaceArtwork
                | Command::SelectArtwork
                | Command::FlatView
                | Command::Grid
                | Command::Snap
                | Command::Draw(_)
        );
        if !vm.offered(c) && !drawn {
            continue;
        }
        // The ribbon shows these in every stage: say only the group.
        let place = if Stage::ALL.iter().all(|s| at.iter().any(|(x, _)| x == s))
            || group == tr("palette-place-view")
        {
            group.clone()
        } else {
            tr_args(
                "palette-place",
                &[("stage", &stage.label()), ("group", &group)],
            )
        };
        let mut other = Vec::new();
        for (s, g) in &at {
            other.extend(words(&s.label()));
            other.extend(words(g));
        }
        if matches!(c, Command::AddToolpath(_)) {
            other.extend(words(&Command::AddToolpathMenu.label()));
        }
        let item = vm.item(c);
        let reason = vm.why_not(c);
        let base = Entry {
            action: Action::Run(MenuAction::Run(c)),
            stage,
            label: item.label.clone(),
            place,
            keys: vm.keys.text(c),
            enabled: item.enabled,
            checked: item.checked,
            reason,
        };
        let mut push = |entry: Entry| {
            rows.push(Row {
                label_words: words(&entry.label),
                other_words: other.clone(),
                entry,
            });
        };
        match (c, item.menu) {
            // Base on: a row for each Setup it can be based on.
            (Command::BaseOn, Some(menu)) if !menu.is_empty() => {
                for m in menu {
                    let reason = if m.checked {
                        Some(tr("why-already-based-on"))
                    } else {
                        base.reason.clone()
                    };
                    push(Entry {
                        action: Action::Run(m.action),
                        label: tr_args("palette-base-on", &[("name", &m.label)]),
                        enabled: m.enabled,
                        checked: m.checked,
                        reason: if m.enabled { None } else { reason },
                        keys: None,
                        ..base.clone()
                    });
                }
            }
            // Post processor: a row for each post (#69).
            (Command::ChoosePost, Some(menu)) if !menu.is_empty() => {
                for m in menu {
                    let reason = if m.checked {
                        Some(tr("why-post-in-use"))
                    } else {
                        base.reason.clone()
                    };
                    push(Entry {
                        action: Action::Run(m.action),
                        label: match &m.badge {
                            Some(b) => tr_args(
                                "palette-choose-post-badge",
                                &[("name", &m.label), ("badge", b)],
                            ),
                            None => tr_args("palette-choose-post", &[("name", &m.label)]),
                        },
                        enabled: m.enabled,
                        checked: m.checked,
                        reason: if m.enabled { None } else { reason },
                        keys: None,
                        ..base.clone()
                    });
                }
            }
            _ => push(base),
        }
    }
    rows
}

mod objects;
pub use objects::Goto;

#[cfg(test)]
mod tests;
