// SPDX-License-Identifier: MIT OR Apache-2.0

//! The typed post: a resolved post table read into structs with spec 05
//! defaults (§5.3, §5.5), plus validation (§5.2.5).

use crate::options::PostOption;
use fluut_model::Resolved;
use fluut_model::machine::ToolChangeStyle;
use serde::Deserialize;
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Post {
    pub name: String,
    /// `"imported"` until reviewed (spec 05 §5.9).
    pub origin: Option<String>,
    pub output: Output,
    /// The comment forms the controller reads (issue #84).
    pub comments: Comments,
    pub line_numbering: LineNumbering,
    pub words: BTreeMap<String, WordFmt>,
    pub blocks: BTreeMap<String, Block>,
    pub arcs: Arcs,
    pub helix: Helix,
    pub rotary: Rotary,
    pub spline: Spline,
    pub cycles: Cycles,
    pub feed: Feed,
    /// The program's frame: `%` lines (issue #79).
    pub program: Program,
    /// How the controller takes a tool's length (issue #81).
    pub tool_length: ToolLength,
    /// The tool change styles the controller can do (issue #80).
    pub tool_change: ToolChange,
    /// Moves in machine coordinates (issue #80, D18 "Machine moves G53").
    pub machine_moves: MachineMoves,
    /// What G28 and G30 do, and how a pause parks (issue #80).
    pub park: Park,
    /// A probing cycle for the re-probe of a pause (issue #80).
    pub probe: Probe,
    /// The work offsets the controller has, and how each is written
    /// (issue #82).
    pub work_offsets: WorkOffsets,
    /// The dwells the controller takes (issue #83).
    pub dwell: Dwell,
    /// How the controller runs the spindle (issue #83).
    pub spindle: Spindle,
    /// The coolant kinds the controller switches (issue #83).
    pub coolant: CoolantKinds,
    /// What the controller's M1 does (issue #83).
    pub optional_stop: OptionalStop,
    /// Post options by name (issue #78, `options.rs`).
    pub options: BTreeMap<String, PostOption>,
    /// What the controller accepts beyond what the sections above declare
    /// (issue #87). Required: posting stops on any code, word or form the
    /// controller does not accept (`dialect.rs`).
    pub dialect: Option<Dialect>,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    #[default]
    Mm,
    Inch,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineEnding {
    #[default]
    Lf,
    Crlf,
    Cr,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::Crlf => "\r\n",
            LineEnding::Cr => "\r",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Output {
    pub extension: String,
    pub units: Units,
    pub line_ending: LineEnding,
    pub decimal_char: String,
    /// Text replacements applied to every output line.
    pub substitute: BTreeMap<String, String>,
    /// Text replacements applied only to user text put into a line (see
    /// [`crate::text::USER_TEXT`]): names, notes, comments and dates
    /// (Vectric `SUBSTITUTE`). The engine's own replacements for the
    /// controller's character set and comment form come after them.
    pub substitute_values: BTreeMap<String, String>,
    /// Bytes per file before splitting; 0 = no split.
    pub max_file_size: u64,
    /// Longest line move before splitting, mm; 0 = no limit.
    pub max_segment_length: f64,
    /// The most characters a line may have, without its line ending; 0 for
    /// no limit (issue #84). A longer comment is shortened or left out, with
    /// a warning; a longer line of codes stops the post.
    pub max_line_length: usize,
    /// The characters the controller reads (issue #84). User text is mapped
    /// into them; posting stops on any other character.
    pub characters: Characters,
}

impl Default for Output {
    fn default() -> Output {
        Output {
            extension: "nc".into(),
            units: Units::Mm,
            line_ending: LineEnding::Lf,
            decimal_char: ".".into(),
            substitute: BTreeMap::new(),
            substitute_values: BTreeMap::new(),
            max_file_size: 0,
            max_segment_length: 0.0,
            max_line_length: 0,
            characters: Characters::Ascii,
        }
    }
}

/// The characters a controller reads (issue #84, D18 "Allowed
/// characters").
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Characters {
    /// Printable ASCII, space to `~`: what every controller in D18 reads.
    /// Masso skips a whole line that holds anything else.
    #[default]
    Ascii,
    /// Any character but a control character.
    Unicode,
}

impl Characters {
    pub fn as_str(self) -> &'static str {
        match self {
            Characters::Ascii => "ascii",
            Characters::Unicode => "unicode",
        }
    }

    /// Whether the controller reads `c` in a line.
    pub fn allows(self, c: char) -> bool {
        match self {
            Characters::Ascii => (' '..='~').contains(&c),
            Characters::Unicode => !c.is_control(),
        }
    }
}

/// A comment form (issue #84, D18 "Comment styles").
#[derive(Copy, Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentStyle {
    /// `(text)`: RS-274/NGC.
    Parentheses,
    /// `;text` to the end of the line (LinuxCNC, grbl, Marlin, Centroid's
    /// internal comment).
    Semicolon,
    /// `:text` as the whole line: Centroid's comment shown on screen.
    ColonLine,
    /// `'text` to the end of the line: written by some imported posts.
    Apostrophe,
}

impl CommentStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            CommentStyle::Parentheses => "parentheses",
            CommentStyle::Semicolon => "semicolon",
            CommentStyle::ColonLine => "colon_line",
            CommentStyle::Apostrophe => "apostrophe",
        }
    }

    /// The character that opens it.
    pub fn open(self) -> char {
        match self {
            CommentStyle::Parentheses => '(',
            CommentStyle::Semicolon => ';',
            CommentStyle::ColonLine => ':',
            CommentStyle::Apostrophe => '\'',
        }
    }

    /// The character that closes it; the others run to the end of the
    /// line.
    pub fn close(self) -> Option<char> {
        (self == CommentStyle::Parentheses).then_some(')')
    }

    /// `body` as a comment of this form.
    pub fn wrap(self, body: &str) -> String {
        match self.close() {
            Some(c) => format!("{}{body}{c}", self.open()),
            None => format!("{}{body}", self.open()),
        }
    }
}

/// The comment forms the controller reads (issue #84). The engine writes
/// its own comments (the program's provenance, the tool of each file, the
/// first tool of a pause) in the first. The dialect check takes a comment
/// only in a listed form.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Comments {
    pub styles: Vec<CommentStyle>,
    /// A comment in parentheses may hold parentheses in pairs. Without it
    /// (Mach3, Masso, and the default), a parenthesis in a name inside a
    /// comment is written as a square bracket, and the dialect check
    /// refuses one in a post's own line.
    pub nesting: bool,
}

impl Default for Comments {
    fn default() -> Comments {
        Comments {
            styles: vec![CommentStyle::Parentheses],
            nesting: false,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct LineNumbering {
    pub enabled: bool,
    pub start: u64,
    pub increment: u64,
    /// The highest number the controller reads (grbl 9999999, Mach3 and
    /// RS-274/NGC 99999): after it, numbering restarts at `start`, with a
    /// warning (issue #84).
    pub maximum: u64,
    pub prefix: String,
}

impl Default for LineNumbering {
    fn default() -> LineNumbering {
        LineNumbering {
            enabled: false,
            start: 10,
            increment: 10,
            maximum: 99_999,
            prefix: "N".into(),
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    #[default]
    Always,
    Changed,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sign {
    /// Only negative values carry a sign.
    #[default]
    Negative,
    Always,
}

/// Word format (spec 05 §5.3).
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct WordFmt {
    /// The `[NAME]` the word answers to; defaults to the table key.
    pub placeholder: Option<String>,
    pub when: When,
    pub prefix: String,
    pub decimals: u32,
    pub scale: f64,
    pub sign: Sign,
    pub trailing_zeros: bool,
    pub leading_zero: bool,
    pub pad_width: u32,
    /// Emitted only when its modal group changes (spec 05 §5.3.1).
    pub modal: bool,
}

impl Default for WordFmt {
    fn default() -> WordFmt {
        WordFmt {
            placeholder: None,
            when: When::Always,
            prefix: String::new(),
            decimals: 3,
            scale: 1.0,
            sign: Sign::Negative,
            trailing_zeros: false,
            leading_zero: true,
            pad_width: 0,
            modal: false,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Block {
    pub lines: Vec<Line>,
    /// Declared to write nothing (`mode = "noop"`). A block without lines
    /// and without this flag is unset: the engine falls back as if the post
    /// had no such block.
    pub noop: bool,
}

/// A merged block line (see `merge`): every line is a table there.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct Line {
    pub id: Option<String>,
    /// Condition expression (spec 05 §5.4.3).
    pub when: Option<String>,
    pub line: String,
    /// Layer that supplied or last changed the line.
    pub layer: Option<String>,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Deserialize)]
pub enum ArcPlane {
    XY,
    XZ,
    YZ,
    #[serde(rename = "ANY")]
    Any,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CentreMode {
    #[default]
    IjkIncremental,
    IjkAbsolute,
    R,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Arcs {
    pub enabled: bool,
    pub planes: Vec<ArcPlane>,
    pub centre_mode: CentreMode,
    pub min_radius: f64,
    pub max_radius: f64,
    pub max_sweep_deg: f64,
    /// The controller's start/end radius check (spec 05 §5.8).
    pub radius_tolerance: f64,
}

impl Default for Arcs {
    fn default() -> Arcs {
        Arcs {
            enabled: true,
            planes: vec![ArcPlane::XY, ArcPlane::XZ, ArcPlane::YZ],
            centre_mode: CentreMode::IjkIncremental,
            min_radius: 0.0,
            max_radius: 1e5,
            max_sweep_deg: 360.0,
            radius_tolerance: 0.002,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Helix {
    pub enabled: bool,
    pub planes: Vec<ArcPlane>,
}

impl Default for Helix {
    fn default() -> Helix {
        Helix {
            enabled: false,
            planes: vec![ArcPlane::XY],
        }
    }
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Rotary {
    pub enabled: bool,
    pub max_angle_per_line: f64,
    /// X/Z interpolated in the same line as A.
    pub linear_with_rotary: bool,
}

impl Default for Rotary {
    fn default() -> Rotary {
        Rotary {
            enabled: false,
            max_angle_per_line: 90.0,
            linear_with_rotary: true,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Spline {
    pub enabled: bool,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CycleName {
    Drill,
    Spot,
    Peck,
    ChipBreak,
    Tap,
    Ream,
    Bore,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Cycles {
    pub enabled: bool,
    pub supported: Vec<CycleName>,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RotaryMethod {
    #[default]
    Degrees,
    InverseTime,
    LinearOnly,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Feed {
    pub rotary_method: RotaryMethod,
    /// The highest feed the controller takes, mm/min; 0 for no limit
    /// (issue #83). A higher feed of a line, arc or cycle is written at it,
    /// with a warning.
    pub max: f64,
}

/// The dwells a controller takes (issue #83, D18 "Dwell G4"). A dwell is
/// in seconds inside FluutCAM; templates get it in seconds (`[DWELL]`) and
/// milliseconds (`[DWELL_MS]`), and each post writes the one its controller
/// reads.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Dwell {
    /// The shortest dwell, s; 0 for no limit. A shorter one is written at
    /// it, with a warning.
    pub min: f64,
    /// The longest dwell, s; 0 for no limit. A longer one is written at
    /// it, with a warning.
    pub max: f64,
}

/// How the controller runs the spindle (issue #83, D18 "Spindle").
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Spindle {
    /// The program switches the spindle (M3, M5). Where it does not, the
    /// `spindle_prompt` block asks the operator, or the start or stop is
    /// left out with a warning.
    pub controlled: bool,
    /// The lowest and highest speed the controller takes, rev/min; 0 for
    /// no limit. A speed outside is written at the limit, with a warning.
    pub min_rpm: f64,
    pub max_rpm: f64,
}

impl Default for Spindle {
    fn default() -> Spindle {
        Spindle {
            controlled: true,
            min_rpm: 0.0,
            max_rpm: 0.0,
        }
    }
}

/// A kind of coolant a toolpath can ask for.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoolantKind {
    Flood,
    Mist,
}

/// The coolant kinds the controller switches (issue #83, D18 "Coolant").
/// The code of each kind is in the `coolant_on` block.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct CoolantKinds {
    pub kinds: Vec<CoolantKind>,
}

impl Default for CoolantKinds {
    /// RS-274/NGC's two: what a post that declares nothing (an imported
    /// one) writes in its `coolant_on` block.
    fn default() -> CoolantKinds {
        CoolantKinds {
            kinds: vec![CoolantKind::Flood, CoolantKind::Mist],
        }
    }
}

/// What a post writes for an optional stop (issue #83, D18 "Optional stop
/// M1 and stop M0").
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionalStopMethod {
    /// The controller's M1 stops only when its optional stop switch is
    /// on: the `manual_nc` block writes it.
    #[default]
    Native,
    /// M1 always stops, or does something else: the optional stop is
    /// written as a stop, with a warning.
    Stop,
    /// It is left out, with a warning.
    Drop,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OptionalStop {
    pub method: OptionalStopMethod,
}

/// The frame of every file (issue #79): `%` lines around it. The program
/// number is the engine option `o_number` (see [`O_NUMBER`]); the start and
/// end codes are the `program_start` and `program_end` blocks.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Program {
    /// `%` is the first and the last line of every file.
    pub percent: bool,
}

/// How a controller takes a tool's length (issue #81, D18 "Tool length
/// offset").
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
pub enum LengthMethod {
    /// `G43 H` with an offset number: the controller has a tool table
    /// (RS-274/NGC, LinuxCNC, Mach3, Centroid).
    #[default]
    #[serde(rename = "g43_h")]
    G43H,
    /// Only a dynamic offset, `G43.1` (grbl, FluidNC). FluutCAM never writes
    /// it from its own tool library: the operator or the controller's own
    /// probing sets it.
    #[serde(rename = "g43_1")]
    G431,
    /// No length offset at all (Masso, Marlin, RepRapFirmware).
    #[serde(rename = "none")]
    None,
}

impl LengthMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            LengthMethod::G43H => "g43_h",
            LengthMethod::G431 => "g43_1",
            LengthMethod::None => "none",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ToolLength {
    pub method: LengthMethod,
    /// With "M6, semi-automatic with touch off": the controller keeps a
    /// touch off in its tool table, so `G43` applies it (LinuxCNC,
    /// PathPilot). Needs `g43_h`.
    pub touch_off_g43: bool,
    /// With "M6, automatic with a tool table" and no length offset: M6
    /// applies the stored length by itself (Masso). Needs `none`.
    pub m6_applies_length: bool,
}

/// The tool change styles a controller can do (issue #80). The machine's
/// choice must be one of them.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct ToolChange {
    pub styles: Vec<ToolChangeStyle>,
    /// Shown beside the machine setting with an M6 style, where M6 needs a
    /// macro or a setting on the controller.
    pub m6_note: String,
}

impl Default for ToolChange {
    /// One file per tool writes no tool change code, so any controller can
    /// run it: the choice of a post that declares nothing (an imported one).
    fn default() -> ToolChange {
        ToolChange {
            styles: vec![ToolChangeStyle::OneFilePerTool],
            m6_note: String::new(),
        }
    }
}

/// Moves in machine coordinates (D18 "Machine moves G53").
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MachineMoves {
    /// `G53 G0` moves in machine coordinates: the safe retract before a
    /// pause uses it.
    pub g53: bool,
}

/// A probing cycle to a touch plate: the re-probe of a pause, where the
/// machine has a touch plate.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Probe {
    /// The controller has `G38.2` and a way to set the work offset from
    /// the probed position: the `tool_probe_cycle` block writes them.
    pub g38_2: bool,
}

/// The work offsets a controller has (issue #82, D18 "Work offsets
/// available"): codes written as they stand, such as `G54` or `G59.1`, and
/// numbered forms, such as `G54.1 P1` to `G54.1 P500`. A Setup's work
/// offset must be one of them: posting refuses any other, and writes the
/// offset in the post's form. A post that declares none (an imported one)
/// runs in the controller's default, G54.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(default)]
pub struct WorkOffsets {
    /// Offsets written as they stand.
    pub codes: Vec<String>,
    /// Offsets written as a prefix and a number.
    pub numbered: Vec<NumberedOffsets>,
}

impl Default for WorkOffsets {
    fn default() -> WorkOffsets {
        WorkOffsets {
            codes: vec!["G54".to_owned()],
            numbered: Vec::new(),
        }
    }
}

/// A numbered form of work offsets: `prefix` and a whole number from
/// `first` to `last`, such as `G54.1 P` 1 to 500 (Mach4, Masso, PathPilot),
/// `G59 P` (Mach3) or `E` (Centroid).
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NumberedOffsets {
    /// The words before the number; the last is the number's letter alone.
    pub prefix: String,
    pub first: u32,
    pub last: u32,
}

/// The words of `text`, each a letter and a number (perhaps none), with
/// codes normalised (`g055` → `G55`, `P07` → `P7`); `None` for text that is
/// not words.
fn offset_words(text: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while let Some(c) = rest.chars().next() {
        if !c.is_ascii_alphabetic() {
            return None;
        }
        let after = rest[1..].trim_start();
        let len = after
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(after.len());
        let letter = c.to_ascii_uppercase();
        out.push(if len == 0 {
            letter.to_string()
        } else {
            crate::dialect::normalise_code(&format!("{letter}{}", &after[..len]))?
        });
        rest = after[len..].trim_start();
    }
    Some(out)
}

impl NumberedOffsets {
    /// The prefix's words, the last being the number's letter alone.
    fn words(&self) -> Option<Vec<String>> {
        offset_words(&self.prefix).filter(|w| w.last().is_some_and(|l| l.len() == 1))
    }

    fn text(&self, n: u32) -> String {
        format!("{}{n}", self.prefix)
    }

    /// The number of `words` in this form, if they are one.
    fn number_of(&self, words: &[String]) -> Option<u32> {
        let own = self.words()?;
        let (letter, head) = own.split_last()?;
        let (last, rest) = words.split_last()?;
        if rest != head || !last.starts_with(letter.as_str()) {
            return None;
        }
        let n: u32 = last[letter.len()..].parse().ok()?;
        (self.first..=self.last).contains(&n).then_some(n)
    }
}

/// The most offsets one numbered form may have; controllers have at most
/// a few hundred (D18).
const MAX_NUMBERED: u32 = 1000;

impl WorkOffsets {
    /// How many offsets the post can write.
    pub fn count(&self) -> usize {
        self.codes.len()
            + self
                .numbered
                .iter()
                .map(|f| (f.last.saturating_sub(f.first) as usize) + 1)
                .sum::<usize>()
    }

    /// Every offset the post can write, in the post's form: the codes, then
    /// each numbered form in order.
    pub fn list(&self) -> Vec<String> {
        let mut out = self.codes.clone();
        for f in &self.numbered {
            out.extend((f.first..=f.last).map(|n| f.text(n)));
        }
        out
    }

    /// The offset `text` names, in the post's form, if the post can write
    /// it. Words compare by value: `g055` is `G55`, `G54.1P07` is
    /// `G54.1 P7`.
    pub fn find(&self, text: &str) -> Option<String> {
        let words = offset_words(text).filter(|w| !w.is_empty())?;
        if let Some(c) = self
            .codes
            .iter()
            .find(|c| offset_words(c).as_ref() == Some(&words))
        {
            return Some(c.clone());
        }
        self.numbered
            .iter()
            .find_map(|f| f.number_of(&words).map(|n| f.text(n)))
    }

    /// The offsets in short: `G54, G55, G54.1 P1 to G54.1 P500`.
    pub fn describe(&self) -> String {
        let mut parts = self.codes.clone();
        for f in &self.numbered {
            parts.push(if f.first == f.last {
                f.text(f.first)
            } else {
                format!("{} to {}", f.text(f.first), f.text(f.last))
            });
        }
        parts.join(", ")
    }

    /// The G codes the offsets write, normalised, for the dialect check.
    pub fn g_codes(&self) -> Vec<String> {
        self.words(|w| w.len() > 1 && w.starts_with('G'))
    }

    /// The word letters the offsets write besides G, such as the `P` of
    /// `G54.1 P`; `dialect.words` must list them.
    pub fn letters(&self) -> Vec<String> {
        self.words(|w| !w.starts_with('G'))
            .into_iter()
            .map(|w| w[..1].to_owned())
            .fold(Vec::new(), |mut v, l| {
                if !v.contains(&l) {
                    v.push(l);
                }
                v
            })
    }

    fn words(&self, keep: impl Fn(&str) -> bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let forms = self
            .codes
            .iter()
            .filter_map(|c| offset_words(c))
            .chain(self.numbered.iter().filter_map(NumberedOffsets::words));
        for w in forms.flatten() {
            if keep(&w) && !out.contains(&w) {
                out.push(w);
            }
        }
        out
    }

    /// What is wrong with the declaration.
    fn errors(&self) -> Vec<String> {
        let mut e = Vec::new();
        if self.codes.is_empty() && self.numbered.is_empty() {
            e.push("work_offsets offers no work offset: list at least \"G54\"".to_owned());
        }
        for c in &self.codes {
            let ok =
                offset_words(c).is_some_and(|w| !w.is_empty() && w.iter().all(|x| x.len() > 1));
            if !ok {
                e.push(format!(
                    "work_offsets.codes: `{c}` is not a code: write words of a letter and a \
                     number each, such as `G54` or `G59 P1`"
                ));
            }
        }
        for f in &self.numbered {
            if f.words().is_none() {
                e.push(format!(
                    "work_offsets.numbered: the prefix `{}` must end with the letter of the \
                     number, such as `G54.1 P` or `E`",
                    f.prefix
                ));
            }
            if f.first < 1 || f.first > f.last {
                e.push(format!(
                    "work_offsets.numbered `{}`: first must be at least 1 and at most last",
                    f.prefix
                ));
            } else if f.last - f.first >= MAX_NUMBERED {
                e.push(format!(
                    "work_offsets.numbered `{}`: at most {MAX_NUMBERED} offsets in one form",
                    f.prefix
                ));
            }
        }
        e
    }
}

/// What G28 does on the controller (D18 "Park and home").
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum G28Meaning {
    /// Not a park: unknown or not accepted.
    #[default]
    None,
    /// Goes to a stored position (RS-274/NGC, LinuxCNC, grbl, Mach3).
    Stored,
    /// Runs the homing cycle (RepRapFirmware, Marlin).
    Homing,
}

/// What G30 does on the controller.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum G30Meaning {
    /// Not a park (RepRapFirmware's G30 probes; Marlin has none).
    #[default]
    None,
    /// Goes to a second stored position.
    Stored,
}

/// How the pause style parks the machine for a tool change.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
pub enum ParkMethod {
    #[serde(rename = "g28")]
    G28,
    #[serde(rename = "g30")]
    G30,
    /// `G53 G0` to `park.position`.
    #[serde(rename = "g53")]
    G53,
    /// No park: the tool stops for the change where it is, with a warning.
    #[default]
    #[serde(rename = "none")]
    None,
}

impl ParkMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            ParkMethod::G28 => "g28",
            ParkMethod::G30 => "g30",
            ParkMethod::G53 => "g53",
            ParkMethod::None => "none",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Park {
    pub g28: G28Meaning,
    pub g30: G30Meaning,
    pub method: ParkMethod,
    /// Machine X and Y of the park position, mm, for `method = "g53"`.
    pub position: Option<[f64; 2]>,
}

/// The codes, words and forms the controller accepts that no other section
/// declares (issue #87). A code another section covers is not listed here:
/// `arcs` declares G2 and G3, `cycles.supported` the cycle codes,
/// `tool_change.styles` M6, `machine_moves.g53` G53 and so on (the list is
/// [`crate::dialect::governed`]). The dialect check accepts the union of
/// both and rejects everything else.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Dialect {
    /// G codes, such as `"G0"` or `"G59.1"`.
    pub g_codes: Vec<String>,
    /// M codes, such as `"M3"`.
    pub m_codes: Vec<String>,
    /// Word letters other than G and M: the axes and the parameters, such
    /// as `"X"`, `"F"` or `"P"`.
    pub words: Vec<String>,
    /// Letters whose number must be whole, such as `"T"` or `"N"`.
    pub integer_words: Vec<String>,
    /// The most digits one number may have; 0 for no limit.
    pub max_digits: u32,
    /// A line of `%` alone, for a post that writes it from its own blocks
    /// (`program.percent` declares it where the engine writes it).
    pub percent: bool,
}

/// The option a post declares when its controller reads a program number:
/// the engine writes `O<n>` at the start of each file, and none for 0.
pub const O_NUMBER: &str = "o_number";

/// The option that gives the seconds to wait after the spindle starts or
/// changes speed (issue #83): the engine writes a dwell after `spindle_on`.
pub const SPINDLE_START_DELAY: &str = "spindle_start_delay";

/// Block names (spec 05 §5.4.1).
pub const EVENTS: [&str; 40] = [
    "program_start",
    "header",
    "footer",
    "program_end",
    "tool_change",
    "tool_length",
    "tool_pause",
    "tool_probe",
    "tool_probe_cycle",
    "setup_start",
    "rotary_index",
    "rotary_clamp",
    "rotary_unclamp",
    "setup_end",
    "toolpath_start",
    "toolpath_end",
    "spindle_on",
    "spindle_off",
    "spindle_prompt",
    "coolant_on",
    "coolant_off",
    "rapid",
    "feed",
    "plunge",
    "retract",
    "arc_cw",
    "arc_ccw",
    "helix_cw",
    "helix_ccw",
    "rotary",
    "spline",
    "feed_change",
    "dwell",
    "cutter_comp_left",
    "cutter_comp_right",
    "cutter_comp_off",
    "cycle_start",
    "cycle_point",
    "cycle_end",
    "manual_nc",
];

/// Events that may also have a `first_*` block (spec 05 §5.4.1).
pub const FIRST_EVENTS: [&str; 9] = [
    "rapid",
    "feed",
    "plunge",
    "retract",
    "arc_cw",
    "arc_ccw",
    "helix_cw",
    "helix_ccw",
    "rotary",
];

/// Blocks every post must set (spec 05 §5.2.5). A no-op counts as set: a
/// controller that needs no end code declares `program_end` as a no-op
/// (#79), and a post that leaves it unset is refused.
pub const REQUIRED_BLOCKS: [&str; 3] = ["rapid", "feed", "program_end"];

/// Blocks that may not be a no-op: writing nothing for them would drop a
/// move, a hole, the cutter compensation, an index turn, a stop the user
/// asked for or the stop and re-probe of a tool change, so the machine
/// would cut something else without a word.
pub fn noop_forbidden(name: &str) -> bool {
    const BLOCKS: [&str; 12] = [
        "tool_pause",
        "spindle_prompt",
        "tool_probe",
        "tool_probe_cycle",
        "spline",
        "cycle_start",
        "cycle_point",
        "cutter_comp_left",
        "cutter_comp_right",
        "cutter_comp_off",
        "rotary_index",
        "manual_nc",
    ];
    BLOCKS.contains(&name)
        || FIRST_EVENTS.contains(&name)
        || name
            .strip_prefix("first_")
            .is_some_and(|e| FIRST_EVENTS.contains(&e))
}

/// The engine reads `spindle_start_delay` as seconds: a number, 0 or more.
fn start_delay_errors(o: &PostOption) -> Vec<String> {
    use crate::options::OptionType;
    if o.ty != Some(OptionType::Number) {
        return vec![format!(
            "options.{SPINDLE_START_DELAY} must be a number: the seconds to wait after the \
             spindle starts"
        )];
    }
    // A `min` of 0 or more reports a negative value itself.
    if o.min.is_some_and(|m| m >= 0.0) {
        return Vec::new();
    }
    let ok = |v: &toml::Value| match v {
        toml::Value::Integer(i) => *i >= 0,
        toml::Value::Float(f) => *f >= 0.0,
        _ => true, // a wrong type is reported by the option itself
    };
    [&o.default, &o.value]
        .into_iter()
        .flatten()
        .filter(|v| !ok(v))
        .map(|v| format!("options.{SPINDLE_START_DELAY} must be >= 0, not {v}"))
        .collect()
}

/// The engine writes `o_number` as a program number: a whole number, 0 for
/// none.
fn o_number_errors(o: &PostOption) -> Vec<String> {
    use crate::options::OptionType;
    if o.ty != Some(OptionType::Number) {
        return vec![format!(
            "options.{O_NUMBER} must be a number: the engine writes it as the program number"
        )];
    }
    let whole = |v: &toml::Value| match v {
        toml::Value::Integer(i) => *i >= 0,
        toml::Value::Float(f) => *f >= 0.0 && f.fract() == 0.0,
        _ => true, // a wrong type is reported by the option itself
    };
    [&o.default, &o.value]
        .into_iter()
        .flatten()
        .filter(|v| !whole(v))
        .map(|v| format!("options.{O_NUMBER} must be a whole number >= 0, not {v}"))
        .collect()
}

/// The `origin` of a post written by a post importer (spec 05 §5.9).
pub const IMPORTED: &str = "imported";

/// `v > 0`, false for NaN.
fn positive(v: f64) -> bool {
    v > 0.0
}

fn known_block(name: &str) -> bool {
    name == "comment"
        || EVENTS.contains(&name)
        || name
            .strip_prefix("first_")
            .is_some_and(|e| FIRST_EVENTS.contains(&e))
}

#[derive(Clone, PartialEq, Debug, thiserror::Error)]
pub enum PostError {
    #[error("post: {0}")]
    Read(String),
    #[error("post is invalid:\n  {}", .0.join("\n  "))]
    Invalid(Vec<String>),
}

/// A typed, validated post with the warnings found while reading it.
#[derive(Clone, PartialEq, Debug)]
pub struct LoadedPost {
    pub post: Post,
    pub warnings: Vec<String>,
}

impl Post {
    /// Whether block `name` is set: it has lines, or it is a declared no-op.
    /// A block that is absent or emptied by `mode = "remove"` is unset.
    pub fn declares_block(&self, name: &str) -> bool {
        self.blocks
            .get(name)
            .is_some_and(|b| b.noop || !b.lines.is_empty())
    }

    /// Reads a resolved post without validating it, with a warning per
    /// unknown key. The post importer uses it to find what a converted
    /// post writes before it declares the post's dialect.
    pub fn read(resolved: &Resolved) -> Result<(Post, Vec<String>), PostError> {
        let mut warnings = Vec::new();
        let post: Post =
            serde_ignored::deserialize(toml::Value::Table(resolved.table.clone()), |path| {
                warnings.push(format!("unknown key `{path}`"))
            })
            .map_err(|e| PostError::Read(e.to_string()))?;
        Ok((post, warnings))
    }

    /// Reads and validates a resolved post. Unknown keys are warnings (spec
    /// 02 §2.0); validation failures are errors (spec 05 §5.2.5).
    pub fn load(resolved: &Resolved) -> Result<LoadedPost, PostError> {
        let (mut post, mut warnings) = Post::read(resolved)?;
        // A machine may set an option of the post it was made for and then
        // be used with another post: ignore the value, do not fail.
        post.options.retain(|name, o| {
            if !o.is_undeclared() {
                return true;
            }
            let by = resolved
                .provenance
                .get(&format!("options.{name}.value"))
                .map_or_else(|| "a layer".to_owned(), |l| l.to_string());
            warnings.push(format!(
                "option `{name}` is set by {by}, but the post does not declare it; ignored"
            ));
            false
        });
        // A post the importer wrote before every post declared its end has
        // no `program_end`; its imported footer writes the end code, so the
        // end is a no-op. A hand-written post that leaves it unset is still
        // refused (validation below).
        if post.origin.as_deref() == Some(IMPORTED) && !post.declares_block("program_end") {
            post.blocks.insert(
                "program_end".to_owned(),
                Block {
                    lines: Vec::new(),
                    noop: true,
                },
            );
            warnings.push(
                "the imported post does not declare its program end, so its footer is taken \
                 as the end; import the post again to add `[blocks.program_end]` with \
                 `mode = \"noop\"`"
                    .to_owned(),
            );
        }
        // A controller without a tool table never offers "M6, automatic
        // with a tool table" (#80): a child that changes the length method
        // of a parent that offers it (the root offers all four) loses it.
        if let Some(why) = post.no_tool_table() {
            post.tool_change
                .styles
                .retain(|s| *s != ToolChangeStyle::M6ToolTable);
            warnings.push(format!(
                "tool_change.styles offers \"m6_tool_table\", but {why}; it is not offered: \
                 list the styles the controller can do in tool_change.styles"
            ));
        }
        let errors = post.validate();
        if errors.is_empty() {
            Ok(LoadedPost { post, warnings })
        } else {
            Err(PostError::Invalid(errors))
        }
    }

    /// Checks limits and required blocks; placeholders are checked when
    /// templates compile.
    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        for name in self.blocks.keys() {
            if !known_block(name) {
                e.push(format!("unknown block `{name}`"));
            }
        }
        for (name, b) in &self.blocks {
            if b.noop && !b.lines.is_empty() {
                e.push(format!("blocks.{name} is a no-op but has lines"));
            } else if b.noop && noop_forbidden(name) {
                e.push(format!(
                    "blocks.{name} cannot be a no-op: writing nothing would change the cut; \
                     use `mode = \"remove\"` to leave it unset"
                ));
            }
        }
        // A required block emptied by `mode = "remove"` is as good as
        // missing: its events would write nothing.
        let mut need = |cond: bool, blocks: &[&str], why: &str| {
            if cond {
                for b in blocks {
                    if self.declares_block(b) {
                        continue;
                    }
                    e.push(if *b == "program_end" {
                        "block `program_end` is required: every post says how its program \
                         ends, with the controller's end code (for example `M30` or `M2`), \
                         or with `mode = \"noop\"` when the controller needs none"
                            .to_owned()
                    } else {
                        format!("block `{b}` is required ({why})")
                    });
                }
            }
        };
        need(true, &REQUIRED_BLOCKS, "every post");
        need(self.arcs.enabled, &["arc_cw", "arc_ccw"], "arcs.enabled");
        need(
            self.helix.enabled,
            &["helix_cw", "helix_ccw"],
            "helix.enabled",
        );
        need(self.rotary.enabled, &["rotary"], "rotary.enabled");
        need(
            self.cycles.enabled,
            &["cycle_start", "cycle_point", "cycle_end"],
            "cycles.enabled",
        );
        let a = &self.arcs;
        if a.centre_mode == CentreMode::R && a.max_sweep_deg > 180.0 {
            e.push("arcs.centre_mode = \"r\" needs arcs.max_sweep_deg <= 180".into());
        }
        if !(a.max_sweep_deg > 0.0 && a.max_sweep_deg <= 360.0) {
            e.push("arcs.max_sweep_deg must be in (0, 360]".into());
        }
        if !(a.min_radius >= 0.0 && a.min_radius <= a.max_radius) {
            e.push("arcs.min_radius must be >= 0 and <= arcs.max_radius".into());
        }
        if !positive(a.radius_tolerance) {
            e.push("arcs.radius_tolerance must be > 0".into());
        }
        if !positive(self.rotary.max_angle_per_line) {
            e.push("rotary.max_angle_per_line must be > 0".into());
        }
        if self.output.max_segment_length < 0.0 {
            e.push("output.max_segment_length must be >= 0".into());
        }
        if self.output.decimal_char.chars().count() != 1 {
            e.push("output.decimal_char must be one character".into());
        }
        if self.line_numbering.increment == 0 {
            e.push("line_numbering.increment must be > 0".into());
        }
        if self.line_numbering.start > self.line_numbering.maximum {
            e.push(
                "line_numbering.start must be <= line_numbering.maximum, the highest number \
                 the controller reads"
                    .into(),
            );
        }
        e.extend(self.comment_errors());
        for (k, w) in &self.words {
            if w.decimals > 9 {
                e.push(format!("words.{k}.decimals must be <= 9"));
            }
            if !(w.scale.is_finite() && w.scale != 0.0) {
                e.push(format!("words.{k}.scale must be finite and non-zero"));
            }
        }
        for (name, o) in &self.options {
            e.extend(o.validate(name));
        }
        let method = self.tool_length.method;
        if method != LengthMethod::G43H
            && self
                .blocks
                .get("tool_length")
                .is_some_and(|b| !b.lines.is_empty())
        {
            e.push(format!(
                "blocks.tool_length writes a length code, but tool_length.method = \"{}\": {}",
                method.as_str(),
                if method == LengthMethod::None {
                    "the controller has no tool length offset and may skip the line"
                } else {
                    "FluutCAM does not write G43.1 from its tool library"
                }
            ));
        }
        if let Some(o) = self.options.get(O_NUMBER) {
            e.extend(o_number_errors(o));
        }
        if let Some(o) = self.options.get(SPINDLE_START_DELAY) {
            e.extend(start_delay_errors(o));
        }
        e.extend(self.limit_errors());
        e.extend(self.tool_change_errors());
        e.extend(self.work_offsets.errors());
        // A post that offers a choice must write it.
        let writes_offset = self
            .blocks
            .values()
            .flat_map(|b| &b.lines)
            .any(|l| l.line.contains("[WORK_OFFSET]"));
        if self.work_offsets.count() > 1 && !writes_offset {
            e.push(
                "work_offsets offers more than one work offset, but no block writes \
                 [WORK_OFFSET] (the root writes it in setup_start)"
                    .to_owned(),
            );
        }
        match &self.dialect {
            None => e.push(
                "section `dialect` is required: every post says which G and M codes and \
                 word letters its controller accepts, so that posting stops on any other \
                 (the built-in `fluut/gcode` declares one to extend)"
                    .to_owned(),
            ),
            Some(d) => {
                e.extend(crate::dialect::declaration_errors(d));
                for l in self.work_offsets.letters() {
                    if !d.words.contains(&l) {
                        e.push(format!(
                            "work_offsets writes the word {l}, which dialect.words does not \
                             list"
                        ));
                    }
                }
            }
        }
        e
    }

    /// The comment forms (#84): at least one, since the engine writes its
    /// own comments in the first, and each once.
    fn comment_errors(&self) -> Vec<String> {
        let styles = &self.comments.styles;
        let mut e = Vec::new();
        if styles.is_empty() {
            e.push(
                "comments.styles must list at least one comment form: FluutCAM writes its \
                 own comments (the program's provenance) in the first"
                    .to_owned(),
            );
        }
        for (i, s) in styles.iter().enumerate() {
            if styles[..i].contains(s) {
                e.push(format!("comments.styles lists \"{}\" twice", s.as_str()));
            }
        }
        e
    }

    /// The controller's limits (#83): each 0 or more, and a lowest no
    /// higher than a highest.
    fn limit_errors(&self) -> Vec<String> {
        let mut e = Vec::new();
        let pairs = [
            ("dwell.min", self.dwell.min, "dwell.max", self.dwell.max),
            (
                "spindle.min_rpm",
                self.spindle.min_rpm,
                "spindle.max_rpm",
                self.spindle.max_rpm,
            ),
        ];
        for (lo_key, lo, hi_key, hi) in pairs {
            for (k, v) in [(lo_key, lo), (hi_key, hi)] {
                if !(v.is_finite() && v >= 0.0) {
                    e.push(format!("{k} must be 0 (no limit) or more"));
                }
            }
            if lo > 0.0 && hi > 0.0 && lo > hi {
                e.push(format!("{lo_key} must not be above {hi_key}"));
            }
        }
        if !(self.feed.max.is_finite() && self.feed.max >= 0.0) {
            e.push("feed.max must be 0 (no limit) or more".to_owned());
        }
        if self.spindle.controlled
            && self
                .blocks
                .get("spindle_prompt")
                .is_some_and(|b| !b.lines.is_empty())
        {
            e.push(
                "blocks.spindle_prompt asks the operator to switch the spindle, but \
                 spindle.controlled = true: the program switches it"
                    .to_owned(),
            );
        }
        e
    }

    /// Why the post cannot offer "M6, automatic with a tool table" when it
    /// lists it: the controller has no tool table, and M6 does not apply a
    /// stored length by itself.
    fn no_tool_table(&self) -> Option<String> {
        let tl = &self.tool_length;
        let ok = tl.method == LengthMethod::G43H
            || tl.method == LengthMethod::None && tl.m6_applies_length;
        (self
            .tool_change
            .styles
            .contains(&ToolChangeStyle::M6ToolTable)
            && !ok)
            .then(|| {
                format!(
                    "the controller has no tool table (tool_length.method = \"{}\"; set \
                 tool_length.m6_applies_length where M6 applies the stored length by itself)",
                    tl.method.as_str()
                )
            })
    }

    /// What each offered tool change style needs (#80), and the park and
    /// length keys that go with them.
    fn tool_change_errors(&self) -> Vec<String> {
        use ToolChangeStyle as S;
        let mut e = Vec::new();
        let styles = &self.tool_change.styles;
        let lines = |b: &str| self.blocks.get(b).is_some_and(|b| !b.lines.is_empty());
        if styles.is_empty() {
            e.push(
                "tool_change.styles offers no tool change style: list at least \
                 \"one_file_per_tool\""
                    .to_owned(),
            );
        }
        if styles.iter().any(|s| s.is_m6()) && !lines("tool_change") {
            e.push(
                "tool_change.styles offers an M6 style, so blocks.tool_change needs lines"
                    .to_owned(),
            );
        }
        if styles.contains(&S::Pause) {
            for b in ["tool_pause", "tool_probe"] {
                if !lines(b) {
                    e.push(format!(
                        "tool_change.styles offers \"pause\", so blocks.{b} needs lines"
                    ));
                }
            }
        }
        if self.probe.g38_2 && !lines("tool_probe_cycle") {
            e.push("probe.g38_2 is set, so blocks.tool_probe_cycle needs lines".to_owned());
        }
        let tl = &self.tool_length;
        // `load` drops it with a warning; a post validated directly says so.
        if let Some(why) = self.no_tool_table() {
            e.push(format!(
                "tool_change.styles offers \"m6_tool_table\", but {why}"
            ));
        }
        if tl.touch_off_g43 && tl.method != LengthMethod::G43H {
            e.push("tool_length.touch_off_g43 needs tool_length.method = \"g43_h\"".to_owned());
        }
        if tl.m6_applies_length && tl.method != LengthMethod::None {
            e.push(
                "tool_length.m6_applies_length is for a controller without a length offset \
                 (tool_length.method = \"none\")"
                    .to_owned(),
            );
        }
        let p = &self.park;
        let why = match p.method {
            ParkMethod::G28 if p.g28 == G28Meaning::None => {
                Some("park.g28 says G28 does not park on this controller")
            }
            ParkMethod::G30 if p.g30 != G30Meaning::Stored => {
                Some("park.g30 says G30 does not go to a stored position on this controller")
            }
            ParkMethod::G53 if !self.machine_moves.g53 => {
                Some("the controller has no G53 (machine_moves.g53)")
            }
            ParkMethod::G53 if p.position.is_none() => {
                Some("it needs park.position, the machine X and Y")
            }
            _ => None,
        };
        if let Some(why) = why {
            e.push(format!("park.method = \"{}\": {why}", p.method.as_str()));
        }
        e
    }
}
