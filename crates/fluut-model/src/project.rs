// SPDX-License-Identifier: MIT OR Apache-2.0

//! The project document (spec 02 §2.1, D06 §1, §7.2).
//!
//! A project holds geometry sources, Setups and their toolpaths. Every
//! Setup field is optional: an absent field is inherited from `based_on`
//! or takes its default ([`crate::setup`]). Setups are shared `Arc`s, so a
//! cloned project (an undo entry) costs only the Setups that change
//! (CH-02). [`read`] and [`write`] round-trip a canonical file byte for
//! byte.

mod artwork;
mod inlay;
mod read;
mod shape;
mod write;

#[cfg(test)]
mod tests;

pub use artwork::{Artwork, ArtworkKind, Placed, artwork_value};
pub use inlay::{Half, HalfSpec, Inlay, Row, half_id, half_of, rows};
pub use read::{LoadError, Loaded, read};
pub use shape::{CornerStyle, Corners, MAX_POINTS, MAX_SIZE, PathPiece, ShapeCurve, pieces};
pub use write::write;

pub(crate) use artwork::{ARTWORK_KEYS, PLACED_KEYS, placed_value, write_artwork, write_placed};
pub(crate) use inlay::{
    HALF_KEYS, INLAY_KEYS, check_rows, half_value, inlay_value, row_ids, set_rows, write_inlay,
};
pub(crate) use read::{Cx, SETUP_KEYS, TOOLPATH_KEYS, check_ids, parse, wrong_in_sheet};
pub(crate) use write::{
    setup as write_setup, setup_value, source as write_source, toolpath as write_toolpath,
};

use crate::params::{Num, PValue, ParamMap, Params, ToolpathTypeId};
use crate::picks::{PickKey, PickPrint};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// File format id and version (D06 §7.2). The writer writes
/// `fluut.project/1`, `fluut.project/1.1` when the project lists tool
/// libraries (D06 §7.2.1), or `fluut.project/1.2` when it has a linked
/// model or named picks (spec 02 §2.1), or `fluut.project/1.4` when it has
/// fingerprints of picks (#178), or `fluut.project/1.5` when it has a Sheet
/// (#136), artwork (#137) or an inlay (#147); the reader accepts minors up to
/// [`PROJECT_MINOR`] and runs the migrations of older minors.
pub const PROJECT_FORMAT: &str = "fluut.project";
pub const PROJECT_MAJOR: u32 = 1;
pub const PROJECT_MINOR: u32 = 5;

#[derive(Clone, PartialEq, Debug)]
pub struct Project {
    pub name: String,
    /// Display and entry unit; the file always holds mm (D15 §1.2).
    pub units: DisplayUnit,
    /// The machine of every Setup that names none, `id@major` (#95). Never
    /// empty: a file without it is not read.
    pub machine: String,
    /// The post chosen for the project's programs, `id@major` (#69).
    /// `None`: the machine's own post. A change of machine drops it.
    pub post: Option<String>,
    /// Tool library files the project uses besides its `tools/` folder
    /// (D06 §7.2.1), as written: relative to the project file with `/`,
    /// or absolute. In load order; empty is not written.
    pub tool_libraries: Vec<String>,
    pub geometry: Vec<GeometrySource>,
    /// What Sheets place and their toolpaths pick (D19 §3.3).
    pub artwork: Vec<Artwork>,
    /// Inlays, whose halves are on Sheets (D19 §3.9).
    pub inlays: Vec<Inlay>,
    /// In machining order.
    pub setups: Vec<Arc<Setup>>,
    /// What each pick looked like when it was made (#178). A pick without an
    /// entry was made before there were fingerprints.
    pub prints: Arc<BTreeMap<PickKey, PickPrint>>,
    /// Saved camera views, kept as written (D13 owns their keys).
    pub views: Vec<toml::Table>,
}

impl Project {
    /// An empty project on `machine` (`id@major`).
    pub fn new(name: &str, machine: &str) -> Project {
        Project {
            name: name.to_owned(),
            units: DisplayUnit::Mm,
            machine: machine.to_owned(),
            post: None,
            tool_libraries: Vec::new(),
            geometry: Vec::new(),
            artwork: Vec::new(),
            inlays: Vec::new(),
            setups: Vec::new(),
            prints: Arc::default(),
            views: Vec::new(),
        }
    }

    pub fn setup(&self, id: &str) -> Option<&Setup> {
        self.setups.iter().find(|s| s.id == id).map(|s| &**s)
    }

    pub fn setup_index(&self, id: &str) -> Option<usize> {
        self.setups.iter().position(|s| s.id == id)
    }

    /// The Setup holding toolpath `id`, and the toolpath.
    pub fn toolpath(&self, id: &str) -> Option<(&Setup, &Toolpath)> {
        self.setups
            .iter()
            .find_map(|s| s.toolpaths.iter().find(|t| t.id == id).map(|t| (&**s, t)))
    }

    /// The toolpath, unsharing its Setup.
    pub fn toolpath_mut(&mut self, id: &str) -> Option<&mut Toolpath> {
        let i = self
            .setups
            .iter()
            .position(|s| s.toolpaths.iter().any(|t| t.id == id))?;
        Arc::make_mut(&mut self.setups[i])
            .toolpaths
            .iter_mut()
            .find(|t| t.id == id)
    }

    /// The Setup, unshared.
    pub fn setup_mut(&mut self, id: &str) -> Option<&mut Setup> {
        let i = self.setup_index(id)?;
        Some(Arc::make_mut(&mut self.setups[i]))
    }

    pub fn source(&self, id: &str) -> Option<&GeometrySource> {
        self.geometry.iter().find(|g| g.id == id)
    }

    pub fn artwork(&self, id: &str) -> Option<&Artwork> {
        self.artwork.iter().find(|a| a.id == id)
    }

    pub fn inlay(&self, id: &str) -> Option<&Inlay> {
        self.inlays.iter().find(|i| i.id == id)
    }

    /// Every id in the document: sources, artwork, inlays, Setups, toolpaths.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.geometry
            .iter()
            .map(|g| g.id.as_str())
            .chain(self.artwork.iter().map(|a| a.id.as_str()))
            .chain(self.inlays.iter().map(|i| i.id.as_str()))
            .chain(self.setups.iter().map(|s| s.id.as_str()))
            .chain(
                self.setups
                    .iter()
                    .flat_map(|s| s.toolpaths.iter().map(|t| t.id.as_str())),
            )
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum DisplayUnit {
    Mm,
    Inch,
}

impl DisplayUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            DisplayUnit::Mm => "mm",
            DisplayUnit::Inch => "inch",
        }
    }

    pub fn parse(s: &str) -> Option<DisplayUnit> {
        match s {
            "mm" => Some(DisplayUnit::Mm),
            "inch" => Some(DisplayUnit::Inch),
            _ => None,
        }
    }

    /// mm per display unit.
    pub fn mm(self) -> f64 {
        match self {
            DisplayUnit::Mm => 1.0,
            DisplayUnit::Inch => 25.4,
        }
    }
}

/// Converts an inspector entry to mm (D15 §1.2): a plain number is in the
/// project unit; `mm` or `in` after the number wins. Converted once, at entry.
pub fn length_entry(text: &str, unit: DisplayUnit) -> Option<f64> {
    let t = text.trim();
    let (num, scale) = if let Some(n) = t.strip_suffix("mm") {
        (n, 1.0)
    } else if let Some(n) = t.strip_suffix("in") {
        (n, 25.4)
    } else {
        (t, unit.mm())
    };
    let v: f64 = num.trim().parse().ok()?;
    let mm = v * scale;
    mm.is_finite().then_some(mm)
}

/// Kind of geometry file (spec 02 §2.1).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum SourceKind {
    Step,
    /// A craft exchange file: a linked model (spec 02 §2.6.4).
    Craftx,
    Stl,
    Dxf,
    Svg,
    Bitmap,
}

impl SourceKind {
    pub const ALL: [SourceKind; 6] = [
        SourceKind::Step,
        SourceKind::Craftx,
        SourceKind::Stl,
        SourceKind::Dxf,
        SourceKind::Svg,
        SourceKind::Bitmap,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            SourceKind::Step => "step",
            SourceKind::Craftx => "craftx",
            SourceKind::Stl => "stl",
            SourceKind::Dxf => "dxf",
            SourceKind::Svg => "svg",
            SourceKind::Bitmap => "bitmap",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct GeometrySource {
    pub id: String,
    /// Relative to the project file.
    pub path: String,
    pub kind: SourceKind,
    /// `sha256:<hex>` of the file when it was imported (spec 02 §2.6.3).
    pub hash: Option<String>,
    /// Required for stl and dxf.
    pub unit: Option<String>,
    pub bodies: Vec<BodyEntry>,
    /// For a linked model (`craftx`): the design and revision the source
    /// holds (spec 02 §2.6.4).
    pub link: Option<Link>,
}

/// The link of a linked model: the design's permanent id and the revision
/// last taken from it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Link {
    pub source_id: String,
    pub revision: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct BodyEntry {
    pub id: String,
    pub name: Option<String>,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum SetupKind {
    ThreeAxis,
    Rotary,
    Indexed,
    /// A flat sheet that is cut from drawings, without a 3D model (D19 §3.2).
    Sheet,
}

impl SetupKind {
    pub const ALL: [SetupKind; 4] = [
        SetupKind::ThreeAxis,
        SetupKind::Rotary,
        SetupKind::Indexed,
        SetupKind::Sheet,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            SetupKind::ThreeAxis => "three_axis",
            SetupKind::Rotary => "rotary",
            SetupKind::Indexed => "indexed",
            SetupKind::Sheet => "sheet",
        }
    }

    /// Rotary and indexed Setups turn about the rotary axis.
    pub fn is_rotary(self) -> bool {
        matches!(self, SetupKind::Rotary | SetupKind::Indexed)
    }
}

impl fmt::Display for SetupKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A signed model axis.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum AxisDir {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl AxisDir {
    pub const ALL: [AxisDir; 6] = [
        AxisDir::PosX,
        AxisDir::NegX,
        AxisDir::PosY,
        AxisDir::NegY,
        AxisDir::PosZ,
        AxisDir::NegZ,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AxisDir::PosX => "+X",
            AxisDir::NegX => "-X",
            AxisDir::PosY => "+Y",
            AxisDir::NegY => "-Y",
            AxisDir::PosZ => "+Z",
            AxisDir::NegZ => "-Z",
        }
    }

    /// Unit vector in the model frame.
    pub fn vector(self) -> [f64; 3] {
        match self {
            AxisDir::PosX => [1.0, 0.0, 0.0],
            AxisDir::NegX => [-1.0, 0.0, 0.0],
            AxisDir::PosY => [0.0, 1.0, 0.0],
            AxisDir::NegY => [0.0, -1.0, 0.0],
            AxisDir::PosZ => [0.0, 0.0, 1.0],
            AxisDir::NegZ => [0.0, 0.0, -1.0],
        }
    }
}

/// A direction picked from the model (spec 03 §3.9.3): a signed model axis,
/// a face (planar normal, or cylinder or cone axis) or an edge (line).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AxisPick {
    Axis(AxisDir),
    Face(String),
    Edge(String),
}

impl From<AxisDir> for AxisPick {
    fn from(a: AxisDir) -> AxisPick {
        AxisPick::Axis(a)
    }
}

/// How model axes map to machine axes (spec 03 §3.9.3).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Orientation {
    /// `three_axis`: +Z and +X of the work frame.
    ThreeAxis {
        tool_axis: AxisPick,
        x_axis: AxisPick,
    },
    /// `rotary` and `indexed`: the rotary axis line and the model direction
    /// that points to +Z of W at A = 0 (default +Z).
    Rotary {
        rotary_axis: AxisPick,
        a_zero_toward: Option<AxisPick>,
    },
}

impl Default for Orientation {
    fn default() -> Self {
        Orientation::ThreeAxis {
            tool_axis: AxisPick::Axis(AxisDir::PosZ),
            x_axis: AxisPick::Axis(AxisDir::PosX),
        }
    }
}

/// Body selection, scale and mirror of a Setup (spec 02 §2.1).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct GeometrySel {
    /// Body ids; `None` = every body of every source.
    pub bodies: Option<Vec<String>>,
    /// Per-axis scale about the model origin.
    pub scale: Option<[Num; 3]>,
    pub mirror: Option<[bool; 3]>,
}

/// Stock (spec 03 §3.9.6).
#[derive(Clone, PartialEq, Debug)]
pub enum StockSpec {
    /// A box: the model bounds in the aligned frame grown by `margin = [x,
    /// y, z]` (both X sides, both Y sides, the top), or an explicit `size`
    /// centred on the model in X and Y with its bottom at the model bottom.
    Block {
        margin: Option<[Num; 3]>,
        size: Option<[Num; 3]>,
    },
    /// Coaxial with the rotary axis.
    Cylinder { radius: Num, length: Num },
    /// A body of the model (a casting, a prior-operation part).
    Body { body: String },
    /// The material left by the parent Setup (`based_on`).
    FromPrevious,
}

impl StockSpec {
    pub fn kind(&self) -> &'static str {
        match self {
            StockSpec::Block { .. } => "block",
            StockSpec::Cylinder { .. } => "cylinder",
            StockSpec::Body { .. } => "body",
            StockSpec::FromPrevious => "from_previous",
        }
    }
}

impl Default for StockSpec {
    fn default() -> Self {
        StockSpec::Block {
            margin: None,
            size: None,
        }
    }
}

/// A corner of the stock seen from above: front is −Y, left is −X.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Corner {
    FrontLeft,
    FrontRight,
    BackLeft,
    BackRight,
}

impl Corner {
    pub const ALL: [Corner; 4] = [
        Corner::FrontLeft,
        Corner::FrontRight,
        Corner::BackLeft,
        Corner::BackRight,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Corner::FrontLeft => "front_left",
            Corner::FrontRight => "front_right",
            Corner::BackLeft => "back_left",
            Corner::BackRight => "back_right",
        }
    }
}

/// The size of a Sheet along X, Y and Z of the sheet, mm (D19 §3.2). One
/// that is not given yet is `None`: such a Sheet is not finished, and nothing
/// is calculated on it ([`SheetSize::mm`]).
#[derive(Copy, Clone, PartialEq, Debug, Default)]
pub struct SheetSize {
    pub width: Option<Num>,
    pub length: Option<Num>,
    pub thickness: Option<Num>,
}

impl SheetSize {
    pub const KEYS: [&'static str; 3] = ["width", "length", "thickness"];

    pub fn new(width: Num, length: Num, thickness: Num) -> SheetSize {
        SheetSize {
            width: Some(width),
            length: Some(length),
            thickness: Some(thickness),
        }
    }

    /// The sizes in the order of [`SheetSize::KEYS`].
    pub fn sizes(&self) -> [Option<Num>; 3] {
        [self.width, self.length, self.thickness]
    }

    /// The size with this name.
    pub fn size_mut(&mut self, key: &str) -> Option<&mut Option<Num>> {
        match key {
            "width" => Some(&mut self.width),
            "length" => Some(&mut self.length),
            "thickness" => Some(&mut self.thickness),
            _ => None,
        }
    }

    /// Width, length and thickness, mm, when all three are given and are
    /// lengths that a sheet can have.
    pub fn mm(&self) -> Option<[f64; 3]> {
        let [w, l, t] = self.sizes().map(|n| usable(n).map(|n| n.v));
        Some([w?, l?, t?])
    }

    /// The names of the sizes that are not given, or no length of a sheet.
    pub fn missing(&self) -> Vec<&'static str> {
        SheetSize::KEYS
            .into_iter()
            .zip(self.sizes())
            .filter(|(_, n)| usable(*n).is_none())
            .map(|(k, _)| k)
            .collect()
    }
}

/// `n` when it is a length above 0.
fn usable(n: Option<Num>) -> Option<Num> {
    n.filter(|n| n.v.is_finite() && n.v > 0.0)
}

/// A place on a Sheet, for X and Y of its work zero: a corner, the middle of
/// an edge, or the centre.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum SheetAt {
    Corner(Corner),
    /// The middle of the front edge.
    Front,
    /// The middle of the back edge.
    Back,
    /// The middle of the left edge.
    Left,
    /// The middle of the right edge.
    Right,
    Centre,
}

impl SheetAt {
    /// As a person who stands in front of the sheet sees them: the back row
    /// first, each from left to right.
    pub const ALL: [SheetAt; 9] = [
        SheetAt::Corner(Corner::BackLeft),
        SheetAt::Back,
        SheetAt::Corner(Corner::BackRight),
        SheetAt::Left,
        SheetAt::Centre,
        SheetAt::Right,
        SheetAt::Corner(Corner::FrontLeft),
        SheetAt::Front,
        SheetAt::Corner(Corner::FrontRight),
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            SheetAt::Corner(c) => c.as_str(),
            SheetAt::Front => "front",
            SheetAt::Back => "back",
            SheetAt::Left => "left",
            SheetAt::Right => "right",
            SheetAt::Centre => "centre",
        }
    }

    /// The place as parts of the width and the length, from the front left
    /// corner.
    pub fn part(self) -> (f64, f64) {
        match self {
            SheetAt::Corner(Corner::FrontLeft) => (0.0, 0.0),
            SheetAt::Corner(Corner::FrontRight) => (1.0, 0.0),
            SheetAt::Corner(Corner::BackLeft) => (0.0, 1.0),
            SheetAt::Corner(Corner::BackRight) => (1.0, 1.0),
            SheetAt::Front => (0.5, 0.0),
            SheetAt::Back => (0.5, 1.0),
            SheetAt::Left => (0.0, 0.5),
            SheetAt::Right => (1.0, 0.5),
            SheetAt::Centre => (0.5, 0.5),
        }
    }
}

/// Where on a Sheet Z of the work zero is.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum SheetZ {
    /// The top of the sheet.
    Top,
    /// The table: the underside of the sheet.
    Table,
}

impl SheetZ {
    pub const ALL: [SheetZ; 2] = [SheetZ::Top, SheetZ::Table];

    pub fn as_str(self) -> &'static str {
        match self {
            SheetZ::Top => "top",
            SheetZ::Table => "table",
        }
    }
}

/// X of the work zero on the rotary axis.
#[derive(Clone, PartialEq, Debug)]
pub enum AxisX {
    StockLeft,
    StockRight,
    /// An X in the aligned frame.
    At(Num),
}

/// Work zero (spec 03 §3.9.3).
#[derive(Clone, PartialEq, Debug)]
pub enum ZeroSpec {
    StockTopCorner(Corner),
    StockBottomCorner(Corner),
    StockTopCentre,
    /// A point in the model frame M.
    Point([Num; 3]),
    /// Rotary and indexed Setups: Y and Z on the rotary axis, X free.
    OnAxis {
        x: AxisX,
    },
    /// A Sheet: a corner or the centre, on its top or on the table.
    Sheet {
        at: SheetAt,
        z: SheetZ,
    },
}

impl Default for ZeroSpec {
    fn default() -> Self {
        ZeroSpec::StockTopCorner(Corner::FrontLeft)
    }
}

/// The Setup clearance: a plane `offset` above the stock top, or a
/// cylinder about the rotary axis.
#[derive(Clone, PartialEq, Debug)]
pub enum ClearanceSpec {
    Plane { offset: Option<Num> },
    Cylinder { radius: Num },
}

impl ClearanceSpec {
    pub const DEFAULT_OFFSET: f64 = 10.0;

    /// The plane offset above the stock top (default 10 mm).
    pub fn plane_offset(&self) -> Option<f64> {
        match self {
            ClearanceSpec::Plane { offset } => {
                Some(offset.map_or(ClearanceSpec::DEFAULT_OFFSET, |n| n.v))
            }
            ClearanceSpec::Cylinder { .. } => None,
        }
    }
}

/// The way a vise opens: its jaws stand on both sides of the stock along
/// this axis of W.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Opens {
    X,
    Y,
}

impl Opens {
    pub const ALL: [&'static str; 2] = ["X", "Y"];

    pub fn as_str(self) -> &'static str {
        match self {
            Opens::X => "X",
            Opens::Y => "Y",
        }
    }

    pub fn parse(s: &str) -> Option<Opens> {
        match s {
            "X" => Some(Opens::X),
            "Y" => Some(Opens::Y),
            _ => None,
        }
    }
}

/// What holds the part of a Setup (spec 03 section 3.9.8). Positions are in
/// the Setup's work frame W, whose X is the rotary axis in a rotary or
/// indexed Setup; sizes are in mm. A `three_axis` Setup takes clamps and
/// vises. In a rotary or indexed Setup a fixture turns with A, unless its
/// `turns` is false: then it stands on the table.
#[derive(Clone, PartialEq, Debug)]
pub enum Fixture {
    /// A cylinder about the axis against the stock's start face (its lowest
    /// X), reaching `length` outward.
    Chuck { diameter: Num, length: Num },
    /// A cylinder, or a cone when `tip_diameter` is given, about the axis
    /// against the stock's end face (its highest X), reaching `length`
    /// outward. `diameter` is the width at the far end, `tip_diameter` the
    /// width at the stock.
    Tailstock {
        diameter: Num,
        length: Num,
        tip_diameter: Option<Num>,
    },
    /// A box with corners `min` and `max` in W (at A = 0 when it turns).
    Clamp {
        min: [Num; 3],
        max: [Num; 3],
        turns: bool,
    },
    /// Two jaws on both sides of the stock's box, centred on it.
    Vise {
        opens: Opens,
        /// The jaws' width, across the way they open.
        width: Num,
        /// The jaws' height, down from their top.
        height: Num,
        /// The jaws' thickness, along the way they open.
        thickness: Num,
        /// How deep the jaws hold the stock: their top above its bottom.
        depth: Num,
        /// The distance between the jaws; `None` is the stock's size.
        opening: Option<Num>,
        turns: bool,
    },
}

impl Fixture {
    pub const KINDS: [&'static str; 4] = ["chuck", "tailstock", "clamp", "vise"];

    pub fn kind(&self) -> &'static str {
        match self {
            Fixture::Chuck { .. } => "chuck",
            Fixture::Tailstock { .. } => "tailstock",
            Fixture::Clamp { .. } => "clamp",
            Fixture::Vise { .. } => "vise",
        }
    }

    /// Whether a fixture of `kind` can stand in a `three_axis` Setup; a
    /// chuck and a tailstock need a rotary axis.
    pub fn needs_axis(kind: &str) -> bool {
        matches!(kind, "chuck" | "tailstock")
    }

    /// Whether the fixture turns with A in a rotary or indexed Setup.
    pub fn turns(&self) -> bool {
        match self {
            Fixture::Chuck { .. } | Fixture::Tailstock { .. } => true,
            Fixture::Clamp { turns, .. } | Fixture::Vise { turns, .. } => *turns,
        }
    }

    /// The boxes of a clamp or a vise as `(min, max)` in W, for a stock
    /// whose box is `stock`; none for a chuck or a tailstock.
    pub fn boxes(&self, stock: ([f64; 3], [f64; 3])) -> Vec<([f64; 3], [f64; 3])> {
        match self {
            Fixture::Chuck { .. } | Fixture::Tailstock { .. } => Vec::new(),
            Fixture::Clamp { min, max, .. } => vec![(min.map(|n| n.v), max.map(|n| n.v))],
            Fixture::Vise {
                opens,
                width,
                height,
                thickness,
                depth,
                opening,
                ..
            } => {
                let (o, w) = match opens {
                    Opens::X => (0, 1),
                    Opens::Y => (1, 0),
                };
                let (lo, hi) = stock;
                let mid = |i: usize| 0.5 * (lo[i] + hi[i]);
                // The stock's own faces, not its middle and half its size:
                // the jaws then touch it to the last bit.
                let (low, high) =
                    opening.map_or((lo[o], hi[o]), |g| (mid(o) - 0.5 * g.v, mid(o) + 0.5 * g.v));
                let top = lo[2] + depth.v;
                let jaw = |from: f64, to: f64| {
                    let (mut min, mut max) = ([0.0; 3], [0.0; 3]);
                    (min[o], max[o]) = (from, to);
                    (min[w], max[w]) = (mid(w) - 0.5 * width.v, mid(w) + 0.5 * width.v);
                    (min[2], max[2]) = (top - height.v, top);
                    (min, max)
                };
                vec![jaw(low - thickness.v, low), jaw(high, high + thickness.v)]
            }
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum AngleMode {
    Absolute,
    Relative,
}

impl AngleMode {
    pub fn as_str(self) -> &'static str {
        match self {
            AngleMode::Absolute => "absolute",
            AngleMode::Relative => "relative",
        }
    }
}

/// Rotary position of an indexed Setup, degrees (spec 03 §3.9.5).
#[derive(Clone, PartialEq, Debug)]
pub struct IndexAngle {
    pub mode: AngleMode,
    pub value: Num,
}

/// A Setup as stored: `None` fields are inherited from `based_on` or take
/// their defaults (spec 03 §3.9.4).
#[derive(Clone, PartialEq, Debug)]
pub struct Setup {
    pub id: String,
    pub name: String,
    pub based_on: Option<String>,
    pub kind: Option<SetupKind>,
    pub material: Option<String>,
    pub work_offset: Option<String>,
    pub geometry: Option<GeometrySel>,
    pub orientation: Option<Orientation>,
    pub index_angle: Option<IndexAngle>,
    pub stock: Option<StockSpec>,
    pub zero: Option<ZeroSpec>,
    /// The size of a Sheet; no other kind has one.
    pub sheet: Option<SheetSize>,
    /// How far the lowest point of a tool may go below a Sheet, mm
    /// (`None`: not at all, or as the parent). Deeper is an error.
    pub cut_through: Option<Num>,
    pub clearance: Option<ClearanceSpec>,
    /// What holds the part; inherited as a whole list.
    pub fixtures: Option<Vec<Fixture>>,
    /// What lies on a Sheet, in drawing order; no other kind has any. It is
    /// the Setup's own, like its toolpaths: never inherited.
    pub artwork: Vec<Placed>,
    pub toolpaths: Vec<Toolpath>,
}

impl Setup {
    pub fn new(id: &str, name: &str) -> Setup {
        Setup {
            id: id.to_owned(),
            name: name.to_owned(),
            based_on: None,
            kind: None,
            material: None,
            work_offset: None,
            geometry: None,
            orientation: None,
            index_angle: None,
            stock: None,
            zero: None,
            sheet: None,
            cut_through: None,
            clearance: None,
            fixtures: None,
            artwork: Vec::new(),
            toolpaths: Vec::new(),
        }
    }

    pub fn toolpath(&self, id: &str) -> Option<&Toolpath> {
        self.toolpaths.iter().find(|t| t.id == id)
    }

    /// Where artwork `id` lies on this Sheet.
    pub fn placed(&self, id: &str) -> Option<&Placed> {
        self.artwork.iter().find(|x| x.artwork == id)
    }

    /// The first key set here that says how a model lies or what it is cut
    /// from. A Sheet has no model, so it has none of these (D19 §3.2).
    pub fn key_of_a_model(&self) -> Option<&'static str> {
        [
            ("geometry", self.geometry.is_some()),
            ("orientation", self.orientation.is_some()),
            ("index_angle", self.index_angle.is_some()),
            ("stock", self.stock.is_some()),
        ]
        .into_iter()
        .find_map(|(k, set)| set.then_some(k))
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Toolpath {
    pub id: String,
    pub name: String,
    /// `library#tool` or `library@version#tool` (spec 02 §2.1). Empty
    /// until a tool is chosen (the key is then not written); validation
    /// reports it.
    pub tool: String,
    pub enabled: Option<bool>,
    pub template: Option<String>,
    pub params: Params,
}

impl Toolpath {
    pub fn new(id: &str, name: &str, kind: ToolpathTypeId, tool: &str) -> Toolpath {
        Toolpath {
            id: id.to_owned(),
            name: name.to_owned(),
            tool: tool.to_owned(),
            enabled: None,
            template: None,
            params: Params::new(kind),
        }
    }

    pub fn kind(&self) -> ToolpathTypeId {
        self.params.kind()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }

    /// The tool reference, or `""` when none is set.
    pub fn tool_ref(&self) -> &str {
        &self.tool
    }

    /// The tools of a toolpath with a list of them, which is a plan
    /// (D19 §4.2): it is divided into a toolpath for each before anything
    /// is calculated. `None` for a toolpath with one tool.
    pub fn tool_list(&self) -> Option<&[ParamMap]> {
        let field = tool_list_field(self.kind())?;
        match self.params.get(field) {
            // Without tools for its flat areas `engrave` has its own only.
            Some(PValue::Tables(l)) if l.is_empty() && field == FLAT_TOOLS => None,
            Some(PValue::Tables(l)) => Some(l),
            _ => None,
        }
    }
}

/// The list of tools of `pocket_2d`, in the place of its one tool.
pub const TOOL_LIST: &str = "passes.tools";

/// The list of tools that clear the flat areas of `engrave`, before the tool
/// of the toolpath.
pub const FLAT_TOOLS: &str = "passes.flat_tools";

/// The field with the list of tools of a type that has one.
pub fn tool_list_field(kind: ToolpathTypeId) -> Option<&'static str> {
    match kind {
        ToolpathTypeId::Pocket2d => Some(TOOL_LIST),
        ToolpathTypeId::Engrave => Some(FLAT_TOOLS),
        _ => None,
    }
}

/// What stands between the id of a plan and the number of a part of it,
/// `t5~2`. No id in a file may have it.
pub const PART: char = '~';

/// The plan and the number, from 1, of the part `id`: `t5` and 2 for `t5~2`.
pub fn part_of(id: &str) -> Option<(&str, usize)> {
    let (plan, n) = id.split_once(PART)?;
    Some((plan, n.parse().ok()?))
}

/// The id of the toolpath in the project that `id` is, or is a part of.
pub fn plan_id(id: &str) -> &str {
    id.split_once(PART).map_or(id, |(plan, _)| plan)
}
