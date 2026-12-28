// SPDX-License-Identifier: MIT OR Apache-2.0

//! Machine definitions (spec 02 §2.3): layered like posts, then read into
//! a typed [`Machine`].

use crate::defs::{DefError, DefRef, DefStore, LayerId, NoModes, Resolved, resolve};
use crate::validate::MachineLimits;
use serde::Deserialize;
use std::fmt;
use toml::Table;

/// Format id of a machine file.
pub const MACHINE_FORMAT: &str = "fluut.machine/1";

/// The machine of a new project (#95): the generic 3-axis router.
pub const DEFAULT_MACHINE: &str = "fluut/generic-3axis-router@1";

/// `(id, file text)` of every built-in machine.
pub const BUILTIN_MACHINES: [(&str, &str); 2] = [
    (
        "fluut/generic-3axis-router",
        include_str!("../machines/fluut/generic-3axis-router.machine.toml"),
    ),
    (
        "fluut/generic-4axis-router",
        include_str!("../machines/fluut/generic-4axis-router.machine.toml"),
    ),
];

#[derive(Clone, PartialEq, Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Travel {
    pub x: Option<[f64; 2]>,
    pub y: Option<[f64; 2]>,
    pub z: Option<[f64; 2]>,
}

#[derive(Clone, PartialEq, Debug, Deserialize, Default)]
pub struct Spindle {
    pub rpm: Option<[f64; 2]>,
    /// Gear ranges, each `[min, max]`.
    #[serde(default)]
    pub ranges: Vec<[f64; 2]>,
}

#[derive(Clone, PartialEq, Debug, Deserialize, Default)]
pub struct FeedLimits {
    /// mm/min.
    pub max_cut: Option<f64>,
    pub max_rapid: Option<f64>,
}

/// Positive sense of a rotary axis (spec 03 §3.9.3).
#[derive(Copy, Clone, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    RightHand,
    LeftHand,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct RotaryAxis {
    pub name: String,
    /// The linear axis it turns about: `X` or `Y`.
    pub parallel_to: String,
    /// Where the axis line stands: a point on it, X, Y and Z in machine
    /// coordinates of the spindle gauge line. `None` for a coordinate that
    /// is not known (#215): nothing takes a value for it. Only checks
    /// against the travel use it, and no move or number of a program does.
    /// Each coordinate by itself, as each is measured by itself and has its
    /// own check. In a file `centre = { y = 500, z = -100 }`, or a list of
    /// all three.
    #[serde(default, deserialize_with = "centre")]
    pub centre: [Option<f64>; 3],
    #[serde(default)]
    pub continuous: bool,
    #[serde(default)]
    pub direction: Direction,
    /// The lines that hold the axis and let it go again: both, or neither.
    pub clamp: Option<String>,
    pub unclamp: Option<String>,
    /// `[min, max]` in degrees; empty when unlimited.
    #[serde(default)]
    pub limits_deg: Vec<f64>,
    /// The highest speed of the axis, rev/min; `None` when the machine
    /// gives none, and the controller's own limit is all there is (#118).
    pub max_rpm: Option<f64>,
    /// Turn the axis back after a toolpath that wound it up, to the angle
    /// the next move wants, even though the axis can turn without limit
    /// (#120): for an axis with a cable or a hose. An axis with limits
    /// always goes back. Off: a continuous axis takes the nearest angle
    /// that is the same on the part.
    #[serde(default)]
    pub unwind: bool,
}

/// Reads `centre`: a table with some of `x`, `y` and `z`, or a list of all
/// three.
fn centre<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[Option<f64>; 3], D::Error> {
    struct Read;
    impl<'de> serde::de::Visitor<'de> for Read {
        type Value = [Option<f64>; 3];

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a table with x, y or z, or a list of all three")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, a: A) -> Result<Self::Value, A::Error> {
            <[f64; 3]>::deserialize(serde::de::value::SeqAccessDeserializer::new(a))
                .map(|p| p.map(Some))
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut a: A,
        ) -> Result<Self::Value, A::Error> {
            let mut out = [None; 3];
            while let Some(k) = a.next_key::<String>()? {
                let Some(i) = CENTRE_KEYS.iter().position(|c| *c == k) else {
                    return Err(serde::de::Error::unknown_field(&k, &CENTRE_KEYS));
                };
                out[i] = Some(a.next_value()?);
            }
            Ok(out)
        }
    }
    d.deserialize_any(Read)
}

/// The keys of the coordinates of `centre` and of `travel`.
pub(crate) const CENTRE_KEYS: [&str; 3] = ["x", "y", "z"];

impl RotaryAxis {
    /// Whether the axis goes back after a toolpath that wound it up: it has
    /// limits, or the machine asks for it (#120).
    pub fn unwinds(&self) -> bool {
        !self.continuous || self.unwind
    }

    /// Why its clamp codes cannot be used (#69). With one code of the two,
    /// the axis would turn against its clamp, or be cut unheld.
    fn clamp_error(&self) -> Option<&'static str> {
        let given = |c: &Option<String>| c.as_ref().is_some_and(|c| !c.trim().is_empty());
        if given(&self.clamp) != given(&self.unclamp) {
            return Some("a clamp code needs an unclamp code, and an unclamp code a clamp code");
        }
        if self.max_rpm.is_some_and(|v| !(v > 0.0 && v.is_finite())) {
            return Some("max_rpm is a speed above 0, in rev/min");
        }
        [&self.clamp, &self.unclamp]
            .into_iter()
            .flatten()
            .any(|c| c.contains(['\n', '\r']))
            .then_some("a clamp or unclamp code is one line")
    }
}

#[derive(Clone, PartialEq, Debug, Deserialize, Default)]
pub struct Axes {
    #[serde(default)]
    pub rotary: Vec<RotaryAxis>,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChangerKind {
    None,
    #[default]
    Manual,
    Atc,
}

impl ChangerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ChangerKind::None => "none",
            ChangerKind::Manual => "manual",
            ChangerKind::Atc => "atc",
        }
    }
}

/// How tools are changed in a program (issue #80; design "Tool change
/// default"). The post says which of them its controller can do.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Deserialize, PartialOrd, Ord, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToolChangeStyle {
    /// One file per tool; each starts with its tool's name and the tool it
    /// follows, and the operator zeroes each tool. The default.
    #[default]
    OneFilePerTool,
    /// One file: spindle off, safe retract, park, a stop naming the next
    /// tool and a Z re-probe at each change.
    Pause,
    /// One file with M6; the operator changes the tool and touches it off.
    M6TouchOff,
    /// One file with M6; the controller applies the length stored in its
    /// tool table.
    M6ToolTable,
}

impl ToolChangeStyle {
    pub const ALL: [ToolChangeStyle; 4] = [
        ToolChangeStyle::OneFilePerTool,
        ToolChangeStyle::Pause,
        ToolChangeStyle::M6TouchOff,
        ToolChangeStyle::M6ToolTable,
    ];

    /// The id in machine and post files.
    pub fn as_str(self) -> &'static str {
        match self {
            ToolChangeStyle::OneFilePerTool => "one_file_per_tool",
            ToolChangeStyle::Pause => "pause",
            ToolChangeStyle::M6TouchOff => "m6_touch_off",
            ToolChangeStyle::M6ToolTable => "m6_tool_table",
        }
    }

    pub fn from_id(id: &str) -> Option<ToolChangeStyle> {
        ToolChangeStyle::ALL.into_iter().find(|s| s.as_str() == id)
    }

    /// The program changes tools with M6.
    pub fn is_m6(self) -> bool {
        matches!(
            self,
            ToolChangeStyle::M6TouchOff | ToolChangeStyle::M6ToolTable
        )
    }
}

/// How Z is set again after a tool change in a pause.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ZProbe {
    /// A stop that asks the operator to set Z zero.
    #[default]
    Prompt,
    /// A probing cycle down to the machine's touch plate.
    TouchPlate,
}

impl ZProbe {
    pub const ALL: [ZProbe; 2] = [ZProbe::Prompt, ZProbe::TouchPlate];

    /// The id in machine files.
    pub fn as_str(self) -> &'static str {
        match self {
            ZProbe::Prompt => "prompt",
            ZProbe::TouchPlate => "touch_plate",
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct ToolChanger {
    #[serde(default)]
    pub kind: ChangerKind,
    pub slots: Option<u32>,
    /// How tools are changed in a program (#80).
    #[serde(default)]
    pub style: ToolChangeStyle,
    /// For [`ToolChangeStyle::Pause`]: a Z re-probe after each change.
    /// Always made where the post has no tool length offset.
    #[serde(default = "yes")]
    pub reprobe_z: bool,
    /// How the re-probe sets Z.
    #[serde(default)]
    pub z_probe: ZProbe,
}

impl Default for ToolChanger {
    fn default() -> ToolChanger {
        ToolChanger {
            kind: ChangerKind::default(),
            slots: None,
            style: ToolChangeStyle::default(),
            reprobe_z: true,
            z_probe: ZProbe::default(),
        }
    }
}

/// The touch plate of a re-probe cycle (#80), in mm and mm/min.
#[derive(Copy, Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TouchPlate {
    /// X and Y over the plate, in work coordinates.
    pub position: [f64; 2],
    /// From the bottom of the plate (where Z is zero) to its top.
    pub thickness: f64,
    /// Feed of the probing move.
    pub probe_feed: f64,
    /// How far down the probing move may go before it fails.
    pub max_depth: f64,
}

/// What the machine does when a program ends.
#[derive(Clone, PartialEq, Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Park {
    /// Retract and park with the post's park method at the end of each
    /// program.
    #[serde(default)]
    pub at_end: bool,
}

/// The fields of a resolved machine definition.
#[derive(Clone, PartialEq, Debug, Deserialize, Default)]
pub struct MachineFields {
    #[serde(default)]
    pub name: String,
    /// Post reference, e.g. `user/my-router@3`.
    pub post: Option<String>,
    /// The operator homes the machine before a program runs, so machine
    /// coordinates are right (#172). Not given, they are not: a retract in
    /// machine coordinates goes down on a machine that was switched on with
    /// the spindle low. Read it through [`MachineFields::is_homed`].
    #[serde(default)]
    pub homed: bool,
    #[serde(default)]
    pub travel: Travel,
    #[serde(default)]
    pub spindle: Spindle,
    #[serde(default)]
    pub feed: FeedLimits,
    #[serde(default)]
    pub axis: Axes,
    #[serde(default)]
    pub tool_changer: ToolChanger,
    pub touch_plate: Option<TouchPlate>,
    #[serde(default)]
    pub park: Park,
    /// Dotted post paths and values (spec 05 §5.2.3).
    #[serde(default)]
    pub post_overrides: Table,
}

/// A machine's change to a post option: `"options.<name>.<key>" = value` in
/// its `post_overrides`.
#[derive(Clone, PartialEq, Debug)]
pub struct OptionOverride {
    pub name: String,
    /// `value`, or another key of the option such as `max`.
    pub key: String,
    pub value: toml::Value,
}

impl MachineFields {
    /// Whether a program may move in machine coordinates (`G53`, `G28`,
    /// `G30`). An automatic tool changer finds its pockets in them, so a
    /// machine with one is homed whatever the file says.
    pub fn is_homed(&self) -> bool {
        self.homed || self.tool_changer.kind == ChangerKind::Atc
    }

    /// The post options the machine changes, in the order they are applied
    /// (a later one wins). A path may be one quoted key, dotted keys or
    /// tables: posting reads them all.
    pub fn option_overrides(&self) -> Vec<OptionOverride> {
        fn walk(t: &Table, path: &[&str], out: &mut Vec<OptionOverride>) {
            for (k, v) in t {
                let path: Vec<&str> = path.iter().copied().chain(k.split('.')).collect();
                if path[0] != "options" {
                    continue;
                }
                match (path.as_slice(), v) {
                    ([_, name, key], _) => out.push(OptionOverride {
                        name: (*name).to_owned(),
                        key: (*key).to_owned(),
                        value: v.clone(),
                    }),
                    ([_] | [_, _], toml::Value::Table(t)) => walk(t, &path, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.post_overrides, &[], &mut out);
        out
    }
}

/// A resolved machine with its layers.
#[derive(Clone, PartialEq, Debug)]
pub struct Machine {
    pub id: String,
    pub fields: MachineFields,
    pub resolved: Resolved,
    /// Unknown keys and mixin conflicts.
    pub warnings: Vec<String>,
}

/// A machine that extends another and gives a travel of its own is another
/// machine, or one that is measured in another way: a position of its rotary
/// axes that comes from the other machine says nothing about it (#215). It is
/// then not known in the directions of that travel, until the file gives its
/// own axes.
fn forget_positions(fields: &mut MachineFields, resolved: &Resolved) {
    let given_by = |path: &str| {
        let l = resolved.provenance.get(path)?;
        resolved.layers.iter().rposition(|x| x == l)
    };
    let axes = given_by("axis.rotary");
    for (i, k) in CENTRE_KEYS.iter().enumerate() {
        if given_by(&format!("travel.{k}")) > axes {
            for a in &mut fields.axis.rotary {
                a.centre[i] = None;
            }
        }
    }
}

impl Machine {
    /// Resolves `r` through `store` and reads the result.
    pub fn resolve(store: &dyn DefStore, r: &DefRef) -> Result<Machine, DefError> {
        let resolved = resolve(store, r, &NoModes)?;
        // An error that a changed built-in file gives names it and its line.
        let changed = (!resolved.changed.is_empty()).then(|| resolved.clone());
        Machine::read(r, resolved).map_err(|e| match changed {
            Some(c) => DefError::File(c.place(&e.to_string())),
            None => e,
        })
    }

    fn read(r: &DefRef, resolved: Resolved) -> Result<Machine, DefError> {
        let mut warnings: Vec<String> =
            resolved.warnings.iter().map(|w| format!("{w:?}")).collect();
        let mut fields: MachineFields =
            serde_ignored::deserialize(toml::Value::Table(resolved.table.clone()), |p| {
                warnings.push(format!("unknown key `{p}` ignored"))
            })
            .map_err(|e| DefError::Merge {
                layer: resolved
                    .layers
                    .last()
                    .cloned()
                    .unwrap_or(LayerId(r.id.clone())),
                path: String::new(),
                msg: e.to_string(),
            })?;
        forget_positions(&mut fields, &resolved);
        if fields.tool_changer.z_probe == ZProbe::TouchPlate && fields.touch_plate.is_none() {
            return Err(DefError::Merge {
                layer: resolved
                    .layers
                    .last()
                    .cloned()
                    .unwrap_or(LayerId(r.id.clone())),
                path: "tool_changer.z_probe".to_owned(),
                msg: "z_probe = \"touch_plate\" needs a [touch_plate] table with position, thickness, probe_feed and max_depth"
                    .to_owned(),
            });
        }
        for (i, a) in fields.axis.rotary.iter().enumerate() {
            if let Some(msg) = a.clamp_error() {
                return Err(DefError::Merge {
                    layer: resolved
                        .layers
                        .last()
                        .cloned()
                        .unwrap_or(LayerId(r.id.clone())),
                    path: format!("axis.rotary[{i}]"),
                    msg: msg.to_owned(),
                });
            }
        }
        Ok(Machine {
            id: r.id.clone(),
            fields,
            resolved,
            warnings,
        })
    }

    /// The layer that supplied this machine's own keys, `id@major.minor`.
    pub fn layer(&self) -> Option<&LayerId> {
        self.resolved.layers.last()
    }

    /// The rotary axis that turns the part: the first one parallel to X,
    /// wherever the file lists it. Rotary and indexed Setups are
    /// calculated, checked, simulated and posted for this axis (#164).
    pub fn turning_axis(&self) -> Option<&RotaryAxis> {
        self.fields
            .axis
            .rotary
            .iter()
            .find(|a| a.parallel_to.eq_ignore_ascii_case("x"))
    }

    pub fn has_rotary(&self) -> bool {
        !self.fields.axis.rotary.is_empty()
    }

    /// Limits for the machine validation rules, when the file gives both
    /// the spindle range and the cutting feed.
    pub fn limits(&self) -> Option<MachineLimits> {
        let [lo, hi] = self.fields.spindle.rpm?;
        Some(MachineLimits {
            rpm: (lo, hi),
            max_cut_feed: self.fields.feed.max_cut?,
        })
    }
}
