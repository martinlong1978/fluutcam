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
use fluut_i18n::{Catalog, shared_english};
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
    /// The arc centre form and the largest sweep per line in it. An arc is
    /// split to fit; posting stops where no split brings an arc in the R
    /// form within its tolerance (#85).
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
    /// What F means on a cut that turns the rotary axis (#116). A cut the
    /// post's method would run too fast is refused; with the feed written
    /// as it is, a little too fast is a warning.
    RotaryFeed,
    /// A block that turns the rotary axis to a Setup's index angle.
    RotaryIndex,
    Dwell,
    /// The shortest and longest dwell the controller takes (#83): a dwell
    /// outside is written at the limit, with a warning.
    DwellRange,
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
    /// Whether the controller's M1 is an optional stop (#83). Where it is
    /// not, an optional stop is written as a stop or left out, with a
    /// warning.
    OptionalStop,
    /// The spindle speeds the controller takes (#83): a speed outside is
    /// written at the limit, with a warning.
    SpindleRange,
    /// Whether the controller switches the spindle, and the codes that do
    /// (#83). Without them a start or stop is a prompt (the `spindle_prompt`
    /// block), or left out with a warning.
    SpindleControl,
    /// The coolant kinds the controller switches (#83); another kind is
    /// left out, with a warning.
    Coolant,
    /// The highest feed the controller takes (#83): a feed above it is
    /// written at it, with a warning.
    FeedLimit,
    /// The longest line the controller reads (#84): a longer comment is
    /// shortened, or left out, with a warning. A longer line of codes is
    /// refused by the dialect check.
    LineLength,
    /// The comment forms the controller reads, and whether it nests
    /// parentheses (#84). User text in a comment is made to fit its form,
    /// with a warning; a post's own comment in a form it does not declare
    /// is refused by the dialect check.
    CommentStyles,
    /// The characters the controller reads (#84). User text is mapped into
    /// them, with a warning; a character with no replacement is refused by
    /// the dialect check.
    Characters,
    /// The highest line number the controller reads (#84): numbering
    /// restarts after it, with a warning.
    LineNumbers,
    /// Exact stop and blending between moves (#85): what the controller
    /// does not have is left out, with a warning.
    PathControl,
    /// The program's unit (#88): values are converted to it, and a line
    /// that sets the other unit is refused by the dialect check.
    Units,
}

impl Capability {
    pub const ALL: [Capability; 33] = [
        Capability::Arcs,
        Capability::ArcForm,
        Capability::Helix,
        Capability::Cycles,
        Capability::Tapping,
        Capability::CutterComp,
        Capability::Rotary,
        Capability::RotaryFeed,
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
        Capability::DwellRange,
        Capability::OptionalStop,
        Capability::SpindleRange,
        Capability::SpindleControl,
        Capability::Coolant,
        Capability::FeedLimit,
        Capability::LineLength,
        Capability::CommentStyles,
        Capability::Characters,
        Capability::LineNumbers,
        Capability::PathControl,
        Capability::Units,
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
            Capability::RotaryFeed => "rotary_feed",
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
            Capability::DwellRange => "dwell_range",
            Capability::OptionalStop => "optional_stop",
            Capability::SpindleRange => "spindle_range",
            Capability::SpindleControl => "spindle_control",
            Capability::Coolant => "coolant",
            Capability::FeedLimit => "feed_limit",
            Capability::LineLength => "line_length",
            Capability::CommentStyles => "comment_styles",
            Capability::Characters => "characters",
            Capability::LineNumbers => "line_numbers",
            Capability::PathControl => "path_control",
            Capability::Units => "units",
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
            Capability::ArcForm => &["arcs.centre_mode", "arcs.max_sweep_deg", "options.arc_form"],
            Capability::Helix => &["helix.enabled", "helix.planes"],
            Capability::Cycles => &[
                "blocks.cycle_drill",
                "blocks.cycle_spot",
                "blocks.cycle_peck",
                "blocks.cycle_chip_break",
                "blocks.cycle_ream",
                "blocks.cycle_bore",
                "cycles.every_hole",
                "options.cycle_return",
            ],
            Capability::Tapping => &["blocks.cycle_tap", "cycles.tap_feed"],
            Capability::CutterComp => &[
                "blocks.cutter_comp_left",
                "blocks.cutter_comp_right",
                "blocks.cutter_comp_off",
            ],
            Capability::Rotary => &["dialect.axes", "rotary.enabled"],
            Capability::RotaryFeed => &["feed.rotary_method"],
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
            Capability::MachineMoves => &[
                "machine_moves.g53",
                "machine_moves.needs_z_top",
                "machine_moves.g53_alone",
            ],
            Capability::Park => &["park.g28", "park.g30", "park.method", "park.position"],
            Capability::Probe => &["probe.g38_2", "blocks.tool_probe_cycle"],
            Capability::WorkOffsets => &["work_offsets.codes", "work_offsets.numbered"],
            Capability::Dialect => &[
                "dialect.g_codes",
                "dialect.m_codes",
                "dialect.words",
                "dialect.integer_words",
                "dialect.max_digits",
                "dialect.max_angle",
                "dialect.tool_numbers",
                "dialect.percent",
                "dialect.quoted_strings",
                "dialect.message_codes",
                "dialect.one_code_per_line",
            ],
            Capability::Splines => &[],
            Capability::DwellRange => &["dwell.min", "dwell.max"],
            Capability::OptionalStop => &["optional_stop.method"],
            Capability::SpindleRange => &["spindle.min_rpm", "spindle.max_rpm"],
            Capability::SpindleControl => &[
                "spindle.controlled",
                "spindle.restart_after_stop",
                "blocks.spindle_on",
                "blocks.spindle_off",
                "blocks.spindle_prompt",
            ],
            Capability::Coolant => &["coolant.kinds", "blocks.coolant_on"],
            Capability::FeedLimit => &["feed.max"],
            Capability::LineLength => &["output.max_line_length"],
            Capability::CommentStyles => &["comments.styles", "comments.nesting"],
            Capability::Characters => &["output.characters", "output.substitute_values"],
            Capability::LineNumbers => &["line_numbering.maximum"],
            Capability::PathControl => &[
                "path_control.codes",
                "path_control.tolerance",
                "blocks.path_control",
            ],
            Capability::Units => &["output.units"],
        }
    }

    /// The one fallback rule (design, "The capability model").
    pub fn fallback(self) -> Fallback {
        match self {
            Capability::Arcs
            | Capability::ArcForm
            | Capability::Helix
            | Capability::Cycles
            | Capability::RotaryFeed
            | Capability::RotaryIndex
            | Capability::ProgramForm
            | Capability::MachineMoves
            | Capability::Probe
            | Capability::Splines
            | Capability::DwellRange
            | Capability::OptionalStop
            | Capability::SpindleRange
            | Capability::FeedLimit
            | Capability::LineLength
            | Capability::CommentStyles
            | Capability::Characters
            | Capability::LineNumbers => Fallback::Emulate,
            Capability::Tapping
            | Capability::CutterComp
            | Capability::Rotary
            | Capability::ProgramEnd
            | Capability::ToolLength
            | Capability::ToolChange
            | Capability::WorkOffsets
            | Capability::Units
            | Capability::Dialect => Fallback::Refuse,
            Capability::Dwell
            | Capability::ManualNc
            | Capability::Park
            | Capability::SpindleControl
            | Capability::Coolant
            | Capability::PathControl => Fallback::Drop,
        }
    }

    /// The warnings it gives when a move is written differently from the
    /// toolpath, or something is left out or clamped (#91, #83). Splitting
    /// lines and sweeps, expanding cycles and turning with a rapid make the
    /// same motion, so they do not warn. An optional stop has two: the post
    /// chooses whether it becomes a stop or is left out.
    pub fn warnings(self) -> &'static [WarningKind] {
        match self {
            Capability::Arcs => &[WarningKind::ArcsAsLines],
            Capability::Helix => &[WarningKind::HelixesAsLines],
            Capability::Splines => &[WarningKind::SplinesAsLines],
            Capability::RotaryFeed => &[
                WarningKind::RotaryCutsFaster,
                WarningKind::RotarySpeedLimited,
            ],
            Capability::Dwell => &[WarningKind::DwellsDropped],
            Capability::DwellRange => &[WarningKind::DwellsClamped],
            Capability::ManualNc => &[WarningKind::ManualNcDropped],
            Capability::OptionalStop => &[
                WarningKind::OptionalStopsAsStops,
                WarningKind::OptionalStopsDropped,
            ],
            Capability::SpindleRange => &[WarningKind::SpindleSpeedsClamped],
            Capability::SpindleControl => &[WarningKind::SpindleCodesDropped],
            Capability::Coolant => &[WarningKind::CoolantDropped],
            Capability::FeedLimit => &[WarningKind::FeedsClamped],
            Capability::MachineMoves => &[
                WarningKind::MachineCoordinates,
                WarningKind::TurnsBeforeRise,
                WarningKind::RetractsInWorkCoordinates,
            ],
            Capability::Park => &[WarningKind::ParksDropped],
            Capability::Probe => &[WarningKind::ProbesAsPrompts],
            Capability::LineLength => {
                &[WarningKind::CommentsShortened, WarningKind::CommentsDropped]
            }
            Capability::CommentStyles => &[WarningKind::CommentTextReshaped],
            Capability::Characters => &[WarningKind::CharactersReplaced],
            Capability::LineNumbers => &[WarningKind::LineNumbersRestarted],
            Capability::PathControl => &[
                WarningKind::PathControlDropped,
                WarningKind::BlendToleranceDropped,
            ],
            _ => &[],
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
    /// The controller runs a rotary cut faster than the toolpath means:
    /// the post writes the feed as it is (#116).
    RotaryCutsFaster,
    /// A rotary cut was given a longer time, to keep the axis within its
    /// highest speed (#118).
    RotarySpeedLimited,
    DwellsDropped,
    /// A dwell outside the controller's range was written at its limit
    /// (#83).
    DwellsClamped,
    ManualNcDropped,
    /// An optional stop was written as a stop: the controller's M1 is not
    /// one (#83).
    OptionalStopsAsStops,
    /// An optional stop was left out (#83).
    OptionalStopsDropped,
    /// A spindle speed outside the controller's range was written at its
    /// limit (#83).
    SpindleSpeedsClamped,
    /// A spindle start or stop was left out: the post has no code for it,
    /// or the controller does not switch the spindle and the post has no
    /// prompt (#83).
    SpindleCodesDropped,
    /// Coolant the post cannot switch on was left out (#83).
    CoolantDropped,
    /// A feed above the controller's highest was written at it (#83).
    FeedsClamped,
    /// The program moves in machine coordinates, so the machine must be
    /// homed (#172).
    MachineCoordinates,
    /// The part turns before a stop, while the program does not know how high
    /// the tool stands: the machine is not homed and has loaded no tool (#206).
    TurnsBeforeRise,
    /// The retract before a pause went to the safe Z in work coordinates:
    /// the post has no G53, or the machine is not homed.
    RetractsInWorkCoordinates,
    /// A pause did not park: the post has no park position.
    ParksDropped,
    /// The machine's touch plate re-probe was written as a stop: the post
    /// has no probing cycle.
    ProbesAsPrompts,
    /// A file of one tool goes to more than one work offset, and each needs
    /// a Z zero for that tool (#180).
    ZeroInEachOffset,
    /// The program is made with a built-in definition that the user changed,
    /// and FluutCAM has a newer original of it (#226).
    NewerOriginals,
    /// A comment longer than a line was shortened (#84).
    CommentsShortened,
    /// A comment that could not be shortened enough was left out (#84).
    CommentsDropped,
    /// Parentheses in user text inside a comment were written as square
    /// brackets (#84).
    CommentTextReshaped,
    /// Characters of user text the controller does not read were replaced
    /// (#84).
    CharactersReplaced,
    /// Line numbers passed the controller's highest and started again
    /// (#84).
    LineNumbersRestarted,
    /// The exact stop or blending asked for was left out: the controller
    /// does not have it (#85).
    PathControlDropped,
    /// Blending was written without the tolerance asked for: the controller
    /// reads none (#85).
    BlendToleranceDropped,
}

impl WarningKind {
    pub const ALL: [WarningKind; 29] = [
        WarningKind::PostDefinition,
        WarningKind::ArcsAsLines,
        WarningKind::HelixesAsLines,
        WarningKind::SplinesAsLines,
        WarningKind::RotaryCutsFaster,
        WarningKind::RotarySpeedLimited,
        WarningKind::DwellsDropped,
        WarningKind::DwellsClamped,
        WarningKind::ManualNcDropped,
        WarningKind::OptionalStopsAsStops,
        WarningKind::OptionalStopsDropped,
        WarningKind::SpindleSpeedsClamped,
        WarningKind::SpindleCodesDropped,
        WarningKind::CoolantDropped,
        WarningKind::FeedsClamped,
        WarningKind::MachineCoordinates,
        WarningKind::TurnsBeforeRise,
        WarningKind::RetractsInWorkCoordinates,
        WarningKind::ParksDropped,
        WarningKind::ProbesAsPrompts,
        WarningKind::ZeroInEachOffset,
        WarningKind::NewerOriginals,
        WarningKind::CommentsShortened,
        WarningKind::CommentsDropped,
        WarningKind::CommentTextReshaped,
        WarningKind::CharactersReplaced,
        WarningKind::LineNumbersRestarted,
        WarningKind::PathControlDropped,
        WarningKind::BlendToleranceDropped,
    ];

    /// Also the catalog id's tail: `post-warning-<id>` is the label, and
    /// `post-warning-<id>-one` and `-many` count what it counts.
    pub fn id(self) -> &'static str {
        match self {
            WarningKind::PostDefinition => "post_definition",
            WarningKind::ArcsAsLines => "arcs_as_lines",
            WarningKind::HelixesAsLines => "helixes_as_lines",
            WarningKind::SplinesAsLines => "splines_as_lines",
            WarningKind::RotaryCutsFaster => "rotary_cuts_faster",
            WarningKind::RotarySpeedLimited => "rotary_speed_limited",
            WarningKind::DwellsDropped => "dwells_dropped",
            WarningKind::DwellsClamped => "dwells_clamped",
            WarningKind::ManualNcDropped => "manual_nc_dropped",
            WarningKind::OptionalStopsAsStops => "optional_stops_as_stops",
            WarningKind::OptionalStopsDropped => "optional_stops_dropped",
            WarningKind::SpindleSpeedsClamped => "spindle_speeds_clamped",
            WarningKind::SpindleCodesDropped => "spindle_codes_dropped",
            WarningKind::CoolantDropped => "coolant_dropped",
            WarningKind::FeedsClamped => "feeds_clamped",
            WarningKind::MachineCoordinates => "machine_coordinates",
            WarningKind::TurnsBeforeRise => "turns_before_rise",
            WarningKind::RetractsInWorkCoordinates => "retracts_in_work_coordinates",
            WarningKind::ParksDropped => "parks_dropped",
            WarningKind::ProbesAsPrompts => "probes_as_prompts",
            WarningKind::ZeroInEachOffset => "zero_in_each_offset",
            WarningKind::NewerOriginals => "newer_originals",
            WarningKind::CommentsShortened => "comments_shortened",
            WarningKind::CommentsDropped => "comments_dropped",
            WarningKind::CommentTextReshaped => "comment_text_reshaped",
            WarningKind::CharactersReplaced => "characters_replaced",
            WarningKind::LineNumbersRestarted => "line_numbers_restarted",
            WarningKind::PathControlDropped => "path_control_dropped",
            WarningKind::BlendToleranceDropped => "blend_tolerance_dropped",
        }
    }

    /// The start of the summary, such as "arcs written as lines".
    pub fn label_in(self, c: &Catalog) -> String {
        c.get(&format!("post-warning-{}", self.id()))
    }

    /// What is counted, with the count: "1 move", "214 moves".
    fn amount(self, c: &Catalog, n: usize) -> String {
        let form = if n == 1 { "one" } else { "many" };
        c.format(
            &format!("post-warning-{}-{form}", self.id()),
            &[("count", &n.to_string())],
        )
    }

    /// The capability whose fallback gives it.
    pub fn capability(self) -> Option<Capability> {
        Capability::ALL
            .into_iter()
            .find(|c| c.warnings().contains(&self))
    }
}

/// Why a fallback happened: a message of the text catalogue
/// (`fluut-i18n`, `post.ftl`) and its values, or, for the post
/// definition's own warnings, text as it is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reason {
    Message {
        id: &'static str,
        args: Vec<(&'static str, String)>,
    },
    Text(String),
}

impl Reason {
    /// The message `id`, with no values.
    pub fn msg(id: &'static str) -> Reason {
        Reason::Message {
            id,
            args: Vec::new(),
        }
    }

    /// The message `id` with one value.
    pub fn with(id: &'static str, name: &'static str, value: String) -> Reason {
        Reason::Message {
            id,
            args: vec![(name, value)],
        }
    }

    pub fn text_in(&self, c: &Catalog) -> String {
        match self {
            Reason::Message { id, args } => {
                let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
                c.format(id, &args)
            }
            // Not in the catalogue: shown as it is.
            Reason::Text(t) => t.clone(),
        }
    }
}

/// Where one count of a warning happened, how many, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WarningItem {
    /// The Setup and toolpath, or `None` for the program's own lines.
    pub place: Option<(String, String)>,
    pub count: usize,
    pub reason: Reason,
}

/// The warnings of one kind after posting: a summary such as "arcs written
/// as lines: 214 moves in 3 toolpaths", and one detail line per Setup,
/// toolpath and reason, in program order. The text comes from the text
/// catalogue: [`PostWarning::summary_in`] and [`PostWarning::details_in`]
/// for the user's language, [`PostWarning::summary`] and
/// [`PostWarning::details`] for English.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PostWarning {
    pub kind: WarningKind,
    /// How many in all: moves, dwells, items.
    pub count: usize,
    /// In how many toolpaths; 0 when none is named.
    pub toolpaths: usize,
    pub items: Vec<WarningItem>,
}

impl PostWarning {
    pub fn summary_in(&self, c: &Catalog) -> String {
        let label = self.kind.label_in(c);
        let amount = self.kind.amount(c, self.count);
        let toolpaths = self.toolpaths.to_string();
        let (id, args): (&str, Vec<(&str, &str)>) = match self.toolpaths {
            0 => ("post-warning-summary", vec![]),
            1 => ("post-warning-summary-one-toolpath", vec![]),
            _ => (
                "post-warning-summary-toolpaths",
                vec![("toolpaths", toolpaths.as_str())],
            ),
        };
        let mut args = args;
        args.extend([("label", label.as_str()), ("amount", amount.as_str())]);
        c.format(id, &args)
    }

    /// One line per item: `Setup "Top", toolpath "Pocket": 3 moves; why`,
    /// or the post definition's warning as it is.
    pub fn details_in(&self, c: &Catalog) -> Vec<String> {
        self.items
            .iter()
            .map(|i| {
                let reason = i.reason.text_in(c);
                if self.kind == WarningKind::PostDefinition {
                    return reason;
                }
                let amount = self.kind.amount(c, i.count);
                match &i.place {
                    Some((setup, toolpath)) => c.format(
                        "post-warning-at-toolpath",
                        &[
                            ("setup", setup),
                            ("toolpath", toolpath),
                            ("amount", &amount),
                            ("reason", &reason),
                        ],
                    ),
                    None => c.format(
                        "post-warning-at-program",
                        &[("amount", &amount), ("reason", &reason)],
                    ),
                }
            })
            .collect()
    }

    /// The summary in English.
    pub fn summary(&self) -> String {
        self.summary_in(shared_english())
    }

    /// The detail lines in English.
    pub fn details(&self) -> Vec<String> {
        self.details_in(shared_english())
    }
}

impl fmt::Display for PostWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.summary())
    }
}

/// One fallback count: kind, (Setup, toolpath) by index, reason.
#[derive(Clone, PartialEq, Debug)]
struct Record {
    kind: WarningKind,
    at: Option<(usize, usize)>,
    reason: Reason,
    count: usize,
}

/// The fallbacks of one posting, in the order they happened.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Fallbacks {
    records: Vec<Record>,
}

impl Fallbacks {
    /// Counts one fallback of `kind` in toolpath `at` (Setup and toolpath
    /// index), for `reason`.
    pub fn record(&mut self, kind: WarningKind, at: Option<(usize, usize)>, reason: Reason) {
        match self
            .records
            .iter_mut()
            .find(|r| r.kind == kind && r.at == at && r.reason == reason)
        {
            Some(r) => r.count += 1,
            None => self.records.push(Record {
                kind,
                at,
                reason,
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
            out.push(PostWarning {
                kind: WarningKind::PostDefinition,
                count: definition.len(),
                toolpaths: 0,
                items: definition
                    .iter()
                    .map(|d| WarningItem {
                        place: None,
                        count: 1,
                        reason: Reason::Text(d.clone()),
                    })
                    .collect(),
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
            let mut paths: Vec<(usize, usize)> = Vec::new();
            for at in recs.iter().filter_map(|r| r.at) {
                if !paths.contains(&at) {
                    paths.push(at);
                }
            }
            let items = recs
                .iter()
                .map(|r| WarningItem {
                    place: r.at.map(|(s, t)| {
                        let setup = job.setups.get(s);
                        let sname = setup.map_or("", |x| x.name.as_str());
                        let tname = setup
                            .and_then(|x| x.toolpaths.get(t))
                            .map_or("", |x| x.name.as_str());
                        (sname.to_owned(), tname.to_owned())
                    }),
                    count: r.count,
                    reason: r.reason.clone(),
                })
                .collect();
            out.push(PostWarning {
                kind: k,
                count: recs.iter().map(|r| r.count).sum(),
                toolpaths: paths.len(),
                items,
            });
        }
        out
    }
}
