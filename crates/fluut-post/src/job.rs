// SPDX-License-Identifier: MIT OR Apache-2.0

//! What to post: the emitter's input (spec 05 §5.6). `fluut-core` fills it
//! from the project; tests build it directly.

use fluut_model::Resolved;
use fluut_model::machine::{ToolChangeStyle, TouchPlate};
use fluut_path::{FeedRef, ToolpathResult};
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct PostJob {
    pub project_name: String,
    /// Shown by `[FILE_NOTES]`.
    pub notes: String,
    /// `[DATE]`, `[TIME]`: supplied by the caller so output is reproducible.
    pub date: String,
    pub time: String,
    pub provenance: Provenance,
    pub machine: MachineInfo,
    pub setups: Vec<SetupJob>,
}

/// Recorded in the output's first comment block (spec 05 §5.9).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Provenance {
    pub post_id: String,
    pub layers: Vec<String>,
    /// `sha256:<hex>` of the resolved post.
    pub hash: String,
    /// The definitions of FluutCAM that the user changed and this program is
    /// made with (D06 §4.1a).
    pub changed: Vec<ChangedDef>,
}

/// A changed built-in definition, for the header of the program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChangedDef {
    /// `post`, `mixin` or `machine`.
    pub kind: &'static str,
    pub id: String,
    /// FluutCAM has another original than the one it was made from.
    pub newer_original: bool,
}

impl ChangedDef {
    fn all<'a>(
        resolved: &'a Resolved,
        kind: impl Fn(&str) -> &'static str + 'a,
    ) -> impl Iterator<Item = ChangedDef> + 'a {
        resolved.changed.iter().map(move |(_, c)| ChangedDef {
            kind: kind(&c.id),
            id: c.id.clone(),
            newer_original: c.newer_original,
        })
    }
}

impl Provenance {
    pub fn of(resolved: &Resolved, post_id: &str) -> Provenance {
        let text = toml::to_string(&resolved.table).expect("a TOML table always serialises");
        let hash: String = Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Provenance {
            post_id: post_id.to_owned(),
            layers: resolved.layers.iter().map(|l| l.0.clone()).collect(),
            hash: format!("sha256:{hash}"),
            changed: ChangedDef::all(resolved, |id| {
                if id.contains("/mixin/") {
                    "mixin"
                } else {
                    "post"
                }
            })
            .collect(),
        }
    }

    /// Adds what is changed in the machine of the program.
    pub fn on_machine(mut self, machine: &Resolved) -> Provenance {
        self.changed.extend(ChangedDef::all(machine, |_| "machine"));
        self
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct MachineInfo {
    pub name: String,
    /// `none`, `manual` or `atc`.
    pub tool_changer: String,
    pub has_rotary: bool,
    /// The rotary axis along X: its letter, sense and clamp codes (#69, #88).
    pub rotary: RotaryOut,
    /// How tools are changed (#80). Every project has a machine (#95), so
    /// this is always the machine's choice.
    pub tool_change: ToolChangeStyle,
    /// With the pause style: a Z re-probe after each change. Always on
    /// where the post has no tool length offset.
    pub reprobe_z: bool,
    /// The machine is homed before a program runs, so a program may move in
    /// machine coordinates (`G53`, `G28`, `G30`). Where it is not, no line
    /// of a program does (#172).
    pub homed: bool,
    /// The top of the machine's Z travel (machine coordinates, mm): where
    /// the safe retract before a pause goes with G53. When unknown, that is
    /// 0, or a height in work coordinates where the post sets
    /// `machine_moves.needs_z_top`.
    pub z_top: Option<f64>,
    /// The touch plate the re-probe of a pause goes down to, if the machine
    /// re-probes with one.
    pub touch_plate: Option<TouchPlate>,
    /// Retract and park at the end of each program.
    pub park_at_end: bool,
}

/// The word letter of a rotary axis (#88).
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum RotaryLetter {
    #[default]
    A,
    B,
    C,
}

impl RotaryLetter {
    pub const ALL: [RotaryLetter; 3] = [RotaryLetter::A, RotaryLetter::B, RotaryLetter::C];

    /// The letter, which is also the placeholder of its word.
    pub fn as_str(self) -> &'static str {
        match self {
            RotaryLetter::A => "A",
            RotaryLetter::B => "B",
            RotaryLetter::C => "C",
        }
    }

    /// The placeholder with a Setup's index angle.
    pub fn index(self) -> &'static str {
        match self {
            RotaryLetter::A => "INDEX_A",
            RotaryLetter::B => "INDEX_B",
            RotaryLetter::C => "INDEX_C",
        }
    }

    /// The axis a machine file calls `name`.
    pub fn from_name(name: &str) -> Option<RotaryLetter> {
        let name = name.trim();
        RotaryLetter::ALL
            .into_iter()
            .find(|l| l.as_str().eq_ignore_ascii_case(name))
    }
}

/// What the machine's rotary axis needs of a program (#69).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct RotaryOut {
    /// What the machine calls its rotary axis along X: the letter of every
    /// angle in the program (#88). The post must have an axis of that name.
    pub letter: RotaryLetter,
    /// A positive A turns the part left-handed about the axis. Toolpaths
    /// and index angles turn it right-handed (spec 03 §3.9.3), so the
    /// emitter writes their A values with the other sign.
    pub reversed: bool,
    /// The codes that hold the axis and let it go, where it has a clamp.
    pub clamp: Option<String>,
    pub unclamp: Option<String>,
    /// The highest speed of the axis, rev/min (#118): no rotary line of a
    /// cut is written to turn it faster.
    pub max_rpm: Option<f64>,
    /// The axis turns without limit (machine file `continuous`).
    pub continuous: bool,
    /// The machine asks for the axis to be turned back after a toolpath
    /// that wound it up, though it turns without limit (#120).
    pub unwind: bool,
}

impl RotaryOut {
    /// The axis may take any angle that is the same on the part: after a
    /// toolpath that turned it many times, the next move takes the nearest
    /// one, a half turn away at most (#120). An axis with limits, or one
    /// that is asked to unwind, goes back to the angle the next toolpath
    /// is written at.
    pub fn takes_nearest(&self) -> bool {
        self.continuous && !self.unwind
    }
}

/// A machine file with no settings: one file per tool, with a re-probe.
impl Default for MachineInfo {
    fn default() -> MachineInfo {
        MachineInfo {
            name: String::new(),
            tool_changer: String::new(),
            has_rotary: false,
            rotary: RotaryOut::default(),
            tool_change: ToolChangeStyle::default(),
            reprobe_z: true,
            homed: false,
            z_top: None,
            touch_plate: None,
            park_at_end: false,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum SetupKind {
    #[default]
    ThreeAxis,
    Rotary,
    Indexed,
}

impl SetupKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SetupKind::ThreeAxis => "three_axis",
            SetupKind::Rotary => "rotary",
            SetupKind::Indexed => "indexed",
        }
    }
}

/// How the tool goes to a Setup's first toolpath from the Setup before it,
/// over the fixtures of both (D08 §7): up, across, and straight down.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Approach {
    /// Across at this Z in W.
    Over(f64),
    /// Across at the top of the machine's Z travel. The two Setups have
    /// different work offsets, so no height in the one is known in the
    /// other.
    Top,
}

#[derive(Clone, PartialEq, Debug)]
pub struct SetupJob {
    pub name: String,
    pub kind: SetupKind,
    pub work_offset: String,
    /// The index angle about the rotary axis in degrees, for indexed
    /// Setups; written with the letter of the machine's axis.
    pub index_a: Option<f64>,
    /// Z in W above which the tool clears everything that turns about the
    /// rotary axis (spec 05 §5.6): the post retracts to it before turning
    /// A at the Setup start, once the tool has moved.
    pub turn_z: Option<f64>,
    /// The way to the first toolpath, once the tool has moved; `None` for
    /// the straight one.
    pub approach: Option<Approach>,
    /// An earlier Setup set the work zero of the same offset at another
    /// place, or for the part held another way: the operator sets it again
    /// at the last stop before this Setup's first cut (#194).
    pub new_zero: bool,
    /// Where the work zero is, in words: comments at the head of every file
    /// of the program, each a line (D19 decision 10). Empty: the program
    /// says nothing of it.
    pub zero_words: Vec<String>,
    pub toolpaths: Vec<ToolpathJob>,
}

impl Default for SetupJob {
    /// Work offset G54: the controller's default, and the Setup's.
    fn default() -> SetupJob {
        SetupJob {
            name: String::new(),
            kind: SetupKind::default(),
            work_offset: "G54".to_owned(),
            index_a: None,
            turn_z: None,
            approach: None,
            new_zero: false,
            zero_words: Vec::new(),
            toolpaths: Vec::new(),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ToolInfo {
    pub number: u32,
    pub name: String,
    pub diameter: f64,
    pub corner_radius: f64,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Coolant {
    #[default]
    Off,
    Flood,
    Mist,
}

impl Coolant {
    pub fn as_str(self) -> &'static str {
        match self {
            Coolant::Off => "off",
            Coolant::Flood => "flood",
            Coolant::Mist => "mist",
        }
    }
}

/// Feeds in mm/min for each symbolic feed (D08 §9).
#[derive(Copy, Clone, PartialEq, Debug, Default)]
pub struct Feeds {
    pub cut: f64,
    pub plunge: f64,
    pub ramp: f64,
    pub lead_in: f64,
    pub lead_out: f64,
    pub transition: f64,
}

impl Feeds {
    /// `None` for rapid moves.
    pub fn get(&self, f: FeedRef) -> Option<f64> {
        match f {
            FeedRef::Rapid => None,
            FeedRef::Cut => Some(self.cut),
            FeedRef::Plunge => Some(self.plunge),
            FeedRef::Ramp => Some(self.ramp),
            FeedRef::LeadIn => Some(self.lead_in),
            FeedRef::LeadOut => Some(self.lead_out),
            FeedRef::Transition => Some(self.transition),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct ToolpathJob {
    pub name: String,
    /// Toolpath type id (spec 04 §4.13), e.g. `parallel`.
    pub kind: String,
    pub tool: ToolInfo,
    pub spindle_rpm: f64,
    pub coolant: Coolant,
    pub feeds: Feeds,
    /// The thread's pitch, mm, for a tapping toolpath: the post works out
    /// the feed from it and the spindle speed it writes (#86).
    pub tap_pitch: Option<f64>,
    /// How far a chip-break cycle backs off after each peck, mm.
    pub chip_break_retract: Option<f64>,
    pub safe_z: f64,
    pub result: Arc<ToolpathResult>,
}
