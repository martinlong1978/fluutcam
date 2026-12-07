// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a post's controller can do, and what the engine does when it cannot
//! (issue #78; design "The capability model", D18 "Engine support").
//!
//! Each [`Capability`] is declared in the layered post file (a section or a
//! block, inherited and patched like any other key) and has one
//! [`Fallback`]: the engine writes equivalent moves (**emulate**), stops
//! posting with a message naming the Setup, the toolpath and what is
//! missing (**refuse**), or leaves it out (**drop**). Every fallback that
//! changes what the machine does gives a warning of a [`WarningKind`]; the
//! emitter records each one with its Setup and toolpath, and
//! [`Fallbacks::group`] turns them into one [`PostWarning`] per kind.
//!
//! Phase 2 issues add their capabilities here (#79 to #88): a variant, its
//! declaration keys, its fallback and, when it warns, a warning kind. A
//! capability that covers G or M codes or word letters also adds them to
//! `dialect::governed`, so the dialect check (#87) accepts them only where
//! the post declares it.

use crate::job::PostJob;
use std::fmt;

#[cfg(test)]
mod tests;

/// What the engine does when the post lacks a capability.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Fallback {
    /// Equivalent moves or text.
    Emulate,
    /// Posting stops with a message naming the Setup, the toolpath and what
    /// is missing.
    Refuse,
    /// Left out, with a warning.
    Drop,
}

/// A capability a post declares (D18, "Engine support").
#[derive(Copy, Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Capability {
    /// G2 and G3 per plane, within the radius limits.
    Arcs,
    /// The arc centre form and the largest sweep per line.
    ArcForm,
    /// Arcs with a move along the axis.
    Helix,
    /// Native canned drilling cycles, per kind.
    Cycles,
    /// A native tapping cycle.
    Tapping,
    /// Controller cutter compensation (G41, G42, G40).
    CutterComp,
    /// Moves of a rotary axis.
    Rotary,
    /// A block that turns the rotary axis to a Setup's index angle.
    RotaryIndex,
    Dwell,
    /// Manual NC items: stops, comments, dwells, text passed through.
    ManualNc,
    /// The program's end code (M30, M2, or nothing on purpose). A post that
    /// leaves it unset is refused when it is read (#79).
    ProgramEnd,
    /// `%` lines, a program number and a start block: written where the
    /// post declares them, left out where it does not (#79).
    ProgramForm,
    /// The tool length offset method: whether `G43 H` follows a tool
    /// change (#81, #80).
    ToolLength,
    /// The tool change styles the controller can do; the machine's style
    /// must be one of them (#80).
    ToolChange,
    /// `G53` machine-coordinate moves, for the safe retract before a pause
    /// (#80).
    MachineMoves,
    /// What G28 and G30 do, and how a pause parks (#80).
    Park,
    /// A `G38.2` probing cycle to a touch plate for the re-probe of a
    /// pause (#80).
    Probe,
    /// The work offsets the controller has and their code form; a Setup
    /// whose offset the post cannot write is refused (#82).
    WorkOffsets,
    /// The codes, words and forms the controller accepts that no other
    /// declaration covers (#87). Output with any code, word or form the
    /// post's declarations do not accept is refused (`dialect.rs`).
    Dialect,
    /// Spline moves. No post key declares them: spline output is out of
    /// scope (spec 05 OQ-07), so every spline is written as lines (#91).
    Splines,
}

impl Capability {
    pub const ALL: [Capability; 20] = [
        Capability::Arcs,
        Capability::ArcForm,
        Capability::Helix,
        Capability::Cycles,
        Capability::Tapping,
        Capability::CutterComp,
        Capability::Rotary,
        Capability::RotaryIndex,
        Capability::Dwell,
        Capability::ManualNc,
        Capability::ProgramEnd,
        Capability::ProgramForm,
        Capability::ToolLength,
        Capability::ToolChange,
        Capability::MachineMoves,
        Capability::Park,
        Capability::Probe,
        Capability::WorkOffsets,
        Capability::Dialect,
        Capability::Splines,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Capability::Arcs => "arcs",
            Capability::ArcForm => "arc_form",
            Capability::Helix => "helix",
            Capability::Cycles => "cycles",
            Capability::Tapping => "tapping",
            Capability::CutterComp => "cutter_comp",
            Capability::Rotary => "rotary",
            Capability::RotaryIndex => "rotary_index",
            Capability::Dwell => "dwell",
            Capability::ManualNc => "manual_nc",
            Capability::ProgramEnd => "program_end",
            Capability::ProgramForm => "program_form",
            Capability::ToolLength => "tool_length",
            Capability::ToolChange => "tool_change",
            Capability::MachineMoves => "machine_moves",
            Capability::Park => "park",
            Capability::Probe => "probe",
            Capability::WorkOffsets => "work_offsets",
            Capability::Dialect => "dialect",
            Capability::Splines => "splines",
        }
    }

    /// The post keys and blocks that declare it.
    pub fn declared_by(self) -> &'static [&'static str] {
        match self {
            Capability::Arcs => &[
                "arcs.enabled",
                "arcs.planes",
                "arcs.min_radius",
                "arcs.max_radius",
            ],
            Capability::ArcForm => &["arcs.centre_mode", "arcs.max_sweep_deg"],
            Capability::Helix => &["helix.enabled", "helix.planes"],
            Capability::Cycles => &["cycles.enabled", "cycles.supported"],
            Capability::Tapping => &["cycles.supported"],
            Capability::CutterComp => &[
                "blocks.cutter_comp_left",
                "blocks.cutter_comp_right",
                "blocks.cutter_comp_off",
            ],
            Capability::Rotary => &["rotary.enabled", "feed.rotary_method"],
            Capability::RotaryIndex => &["blocks.rotary_index"],
            Capability::Dwell => &["blocks.dwell"],
            Capability::ManualNc => &["blocks.manual_nc"],
            Capability::ProgramEnd => &["blocks.program_end"],
            Capability::ProgramForm => &[
                "program.percent",
                "options.o_number",
                "blocks.program_start",
            ],
            Capability::ToolLength => &[
                "tool_length.method",
                "tool_length.touch_off_g43",
                "tool_length.m6_applies_length",
                "blocks.tool_length",
            ],
            Capability::ToolChange => &[
                "tool_change.styles",
                "tool_change.m6_note",
                "blocks.tool_change",
                "blocks.tool_pause",
                "blocks.tool_probe",
            ],
            Capability::MachineMoves => &["machine_moves.g53"],
            Capability::Park => &["park.g28", "park.g30", "park.method", "park.position"],
            Capability::Probe => &["probe.g38_2", "blocks.tool_probe_cycle"],
            Capability::WorkOffsets => &["work_offsets.codes", "work_offsets.numbered"],
            Capability::Dialect => &[
                "dialect.g_codes",
                "dialect.m_codes",
                "dialect.words",
                "dialect.integer_words",
                "dialect.max_digits",
                "dialect.percent",
            ],
            Capability::Splines => &[],
        }
    }

    /// The one fallback rule (design, "The capability model").
    pub fn fallback(self) -> Fallback {
        match self {
            Capability::Arcs
            | Capability::ArcForm
            | Capability::Helix
            | Capability::Cycles
            | Capability::RotaryIndex
            | Capability::ProgramForm
            | Capability::MachineMoves
            | Capability::Probe
            | Capability::Splines => Fallback::Emulate,
            Capability::Tapping
            | Capability::CutterComp
            | Capability::Rotary
            | Capability::ProgramEnd
            | Capability::ToolLength
            | Capability::ToolChange
            | Capability::WorkOffsets
            | Capability::Dialect => Fallback::Refuse,
            Capability::Dwell | Capability::ManualNc | Capability::Park => Fallback::Drop,
        }
    }

    /// The warning it gives when a move is written differently from the
    /// toolpath, or something is left out (#91). Splitting lines and sweeps,
    /// expanding cycles and turning with a rapid make the same motion, so
    /// they do not warn.
    pub fn warning(self) -> Option<WarningKind> {
        match self {
            Capability::Arcs => Some(WarningKind::ArcsAsLines),
            Capability::Helix => Some(WarningKind::HelixesAsLines),
            Capability::Splines => Some(WarningKind::SplinesAsLines),
            Capability::Cycles => Some(WarningKind::CycleLinksLowered),
            Capability::RotaryIndex => Some(WarningKind::IndexTurnsDropped),
            Capability::Dwell => Some(WarningKind::DwellsDropped),
            Capability::ManualNc => Some(WarningKind::ManualNcDropped),
            Capability::MachineMoves => Some(WarningKind::RetractsInWorkCoordinates),
            Capability::Park => Some(WarningKind::ParksDropped),
            Capability::Probe => Some(WarningKind::ProbesAsPrompts),
            _ => None,
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// The kinds of post warning; warnings are grouped per kind.
#[derive(Copy, Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum WarningKind {
    /// Found while reading the post: unknown keys, ignored option values,
    /// condition notes.
    PostDefinition,
    ArcsAsLines,
    HelixesAsLines,
    SplinesAsLines,
    /// A native canned cycle goes from hole to hole at its R plane, below
    /// the link the toolpath makes.
    CycleLinksLowered,
    /// An indexed Setup's turn was not written: the post can turn nothing.
    IndexTurnsDropped,
    DwellsDropped,
    ManualNcDropped,
    /// The retract before a pause went to the safe Z in work coordinates:
    /// the post has no G53.
    RetractsInWorkCoordinates,
    /// A pause did not park: the post has no park position.
    ParksDropped,
    /// The machine's touch plate re-probe was written as a stop: the post
    /// has no probing cycle.
    ProbesAsPrompts,
}

impl WarningKind {
    pub const ALL: [WarningKind; 11] = [
        WarningKind::PostDefinition,
        WarningKind::ArcsAsLines,
        WarningKind::HelixesAsLines,
        WarningKind::SplinesAsLines,
        WarningKind::CycleLinksLowered,
        WarningKind::IndexTurnsDropped,
        WarningKind::DwellsDropped,
        WarningKind::ManualNcDropped,
        WarningKind::RetractsInWorkCoordinates,
        WarningKind::ParksDropped,
        WarningKind::ProbesAsPrompts,
    ];

    pub fn id(self) -> &'static str {
        match self {
            WarningKind::PostDefinition => "post_definition",
            WarningKind::ArcsAsLines => "arcs_as_lines",
            WarningKind::HelixesAsLines => "helixes_as_lines",
            WarningKind::SplinesAsLines => "splines_as_lines",
            WarningKind::CycleLinksLowered => "cycle_links_lowered",
            WarningKind::IndexTurnsDropped => "index_turns_dropped",
            WarningKind::DwellsDropped => "dwells_dropped",
            WarningKind::ManualNcDropped => "manual_nc_dropped",
            WarningKind::RetractsInWorkCoordinates => "retracts_in_work_coordinates",
            WarningKind::ParksDropped => "parks_dropped",
            WarningKind::ProbesAsPrompts => "probes_as_prompts",
        }
    }

    /// The start of the summary.
    pub fn label(self) -> &'static str {
        match self {
            WarningKind::PostDefinition => "post definition",
            WarningKind::ArcsAsLines => "arcs written as lines",
            WarningKind::HelixesAsLines => "helixes written as lines",
            WarningKind::SplinesAsLines => "splines written as lines",
            WarningKind::CycleLinksLowered => "links between holes lowered to the R plane",
            WarningKind::IndexTurnsDropped => "index turns left out",
            WarningKind::DwellsDropped => "dwells left out",
            WarningKind::ManualNcDropped => "manual NC items left out",
            WarningKind::RetractsInWorkCoordinates => "safe retracts in work coordinates",
            WarningKind::ParksDropped => "parks left out",
            WarningKind::ProbesAsPrompts => "touch plate re-probes written as stops",
        }
    }

    /// What is counted, singular and plural.
    fn unit(self, n: usize) -> &'static str {
        let (one, many) = match self {
            WarningKind::PostDefinition => ("warning", "warnings"),
            WarningKind::ArcsAsLines
            | WarningKind::HelixesAsLines
            | WarningKind::SplinesAsLines => ("move", "moves"),
            WarningKind::CycleLinksLowered => ("link", "links"),
            WarningKind::IndexTurnsDropped => ("turn", "turns"),
            WarningKind::DwellsDropped => ("dwell", "dwells"),
            WarningKind::ManualNcDropped => ("item", "items"),
            WarningKind::RetractsInWorkCoordinates => ("retract", "retracts"),
            WarningKind::ParksDropped => ("park", "parks"),
            WarningKind::ProbesAsPrompts => ("re-probe", "re-probes"),
        };
        if n == 1 { one } else { many }
    }

    /// The capability whose fallback gives it.
    pub fn capability(self) -> Option<Capability> {
        Capability::ALL
            .into_iter()
            .find(|c| c.warning() == Some(self))
    }
}

/// The warnings of one kind after posting: a summary such as "arcs written
/// as lines: 214 moves in 3 toolpaths", and one detail line per Setup,
/// toolpath and reason, in program order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PostWarning {
    pub kind: WarningKind,
    pub summary: String,
    pub details: Vec<String>,
}

impl fmt::Display for PostWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.summary)
    }
}

/// Where a fallback happened: a Setup and, unless it is the Setup's own, a
/// toolpath, both by index.
type At = Option<(usize, Option<usize>)>;

/// One fallback count: kind, place, reason.
#[derive(Clone, PartialEq, Debug)]
struct Record {
    kind: WarningKind,
    at: At,
    reason: String,
    count: usize,
}

/// The fallbacks of one posting, in the order they happened.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Fallbacks {
    records: Vec<Record>,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Fallbacks {
    /// Counts one fallback of `kind` in toolpath `at` (Setup and toolpath
    /// index), for `reason`.
    pub fn record(&mut self, kind: WarningKind, at: Option<(usize, usize)>, reason: &str) {
        self.add(kind, at.map(|(s, t)| (s, Some(t))), reason);
    }

    /// As [`Self::record`], for a fallback of Setup `setup` itself.
    pub fn record_setup(&mut self, kind: WarningKind, setup: usize, reason: &str) {
        self.add(kind, Some((setup, None)), reason);
    }

    fn add(&mut self, kind: WarningKind, at: At, reason: &str) {
        match self
            .records
            .iter_mut()
            .find(|r| r.kind == kind && r.at == at && r.reason == reason)
        {
            Some(r) => r.count += 1,
            None => self.records.push(Record {
                kind,
                at,
                reason: reason.to_owned(),
                count: 1,
            }),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// One warning per kind: the post definition's own warnings first, then
    /// each fallback kind in the order it first happened. Setup and toolpath
    /// names come from `job`.
    pub fn group(&self, job: &PostJob, definition: &[String]) -> Vec<PostWarning> {
        let mut out = Vec::new();
        if !definition.is_empty() {
            let k = WarningKind::PostDefinition;
            out.push(PostWarning {
                kind: k,
                summary: format!(
                    "{}: {} {}",
                    k.label(),
                    definition.len(),
                    k.unit(definition.len())
                ),
                details: definition.to_vec(),
            });
        }
        let mut kinds: Vec<WarningKind> = Vec::new();
        for r in &self.records {
            if !kinds.contains(&r.kind) {
                kinds.push(r.kind);
            }
        }
        for k in kinds {
            let recs: Vec<&Record> = self.records.iter().filter(|r| r.kind == k).collect();
            let n: usize = recs.iter().map(|r| r.count).sum();
            let mut paths: Vec<(usize, usize)> = Vec::new();
            for at in recs
                .iter()
                .filter_map(|r| r.at.and_then(|(s, t)| Some((s, t?))))
            {
                if !paths.contains(&at) {
                    paths.push(at);
                }
            }
            let mut summary = format!("{}: {n} {}", k.label(), k.unit(n));
            if !paths.is_empty() {
                summary.push_str(&format!(
                    " in {}",
                    plural(paths.len(), "toolpath", "toolpaths")
                ));
            }
            let details = recs
                .iter()
                .map(|r| {
                    let place = r.at.map_or_else(
                        || "In the program".to_owned(),
                        |(s, t)| {
                            let setup = job.setups.get(s);
                            let sname = setup.map_or("", |x| x.name.as_str());
                            let Some(t) = t else {
                                return format!("Setup \"{sname}\"");
                            };
                            let tname = setup
                                .and_then(|x| x.toolpaths.get(t))
                                .map_or("", |x| x.name.as_str());
                            format!("Setup \"{sname}\", toolpath \"{tname}\"")
                        },
                    );
                    format!("{place}: {} {}; {}", r.count, k.unit(r.count), r.reason)
                })
                .collect();
            out.push(PostWarning {
                kind: k,
                summary,
                details,
            });
        }
        out
    }
}
