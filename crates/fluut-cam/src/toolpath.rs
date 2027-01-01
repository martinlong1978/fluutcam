// SPDX-License-Identifier: MIT OR Apache-2.0

//! The strategy interface and registry (D08 §1, D09 §1).

use crate::blind::BlindFaces;
use crate::geometry::SetupGeometry;
use crate::monitor::{Cancelled, Monitor};
use crate::path2::Path2;
use crate::region::RegionFailure;
use crate::stock::{LayeredStock, StockFrame};
use crate::strategy::{
    Bore, Chamfer2d, Contour, Contour2d, Drill, Engrave, Face, FlatOf, Horizontal, InlayCut,
    ManualNc, OptimisedLoad2d, OptimisedLoad3d, Parallel, Pocket2d, Pocket3d, RotaryAlongX,
    RotaryAroundA, RotaryRough, RotarySpiral, Scallop, Spiral, SteepAndShallow, Trace,
};
use fluut_geom::{Aabb3, Affine, Point2, Point3};
use fluut_model::params::{FieldMeta, ToolpathTypeId};
use fluut_model::project::{SetupKind, Toolpath};
use fluut_model::resolve::{HeightEnv, ResolvedHeights, ResolvedParams, resolve};
use fluut_model::tools::Tool;
use fluut_model::validate::{MachineLimits, PostCaps, ValidateCx, validate};
use fluut_model::{Diagnostic, Severity};
use fluut_path::{PathError, ToolpathResult};
use std::fmt;

/// What a type is for (spec 03 §3.10.4).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Role {
    Rough,
    Finish,
    Hole,
    Utility,
}

/// Inputs of one toolpath calculation.
#[derive(Debug)]
pub struct StrategyInput<'a> {
    pub toolpath: &'a Toolpath,
    /// The Setup's bodies in the work frame W.
    pub geometry: &'a SetupGeometry,
    pub tool: &'a Tool,
    pub material: Option<&'a str>,
    pub setup_kind: SetupKind,
    /// Height references of the Setup; `selection` is filled by the type.
    pub env: HeightEnv,
    /// The Setup stock in W, when the Setup has one.
    pub stock: Option<Aabb3>,
    /// Model frame M → work frame W, for points stored in M.
    pub to_work: Affine,
    pub machine: Option<MachineLimits>,
    pub post: Option<PostCaps>,
    /// The in-process stock after the earlier enabled toolpaths of the
    /// Setup (D08 §7); set for toolpaths with `rest_from = "previous"`.
    pub in_process: Option<&'a LayeredStock>,
    /// Rotary data of a `rotary` Setup.
    pub rotary: Option<RotaryInfo>,
    /// The V-carving whose flat areas this `pocket_2d` clears (D19 §4.5):
    /// the shapes and the floor are those of its V tool.
    pub flat_of: Option<FlatOf<'a>>,
    /// The inlay that this toolpath is a part of (D19 §4.6): it makes the
    /// walls, and the region from the picked curves.
    pub inlay: Option<InlayCut>,
    /// Where the calculation reports progress and learns of a cancel
    /// (`None`: it runs to the end, quietly).
    pub monitor: Option<&'a dyn Monitor>,
}

/// The place on a path nearest to a point ([`StrategyInput::near`]).
pub(crate) type Near = fn(&Path2, Point2) -> (f64, f64);

/// What rotary types need of a `rotary` Setup (spec 03 §3.9). Heights in
/// `StrategyInput::env` are radii there (D15b §1.3).
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct RotaryInfo {
    /// Radius of the stock cylinder.
    pub stock_radius: f64,
    /// X of the stock cylinder ends.
    pub stock_x: (f64, f64),
    /// X extent of the Setup's bodies.
    pub model_x: (f64, f64),
    /// The rotary axis of the project's machine; `None` when the machine has
    /// none, which rotary types refuse.
    pub machine_axis: Option<RotaryAxisInfo>,
}

/// The machine's A axis (spec 02 §2.3).
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct RotaryAxisInfo {
    pub continuous: bool,
    /// The axis goes back after a toolpath that wound it up, though it turns
    /// without limit (#120): its cable or hose must not stay wound.
    pub unwind: bool,
    /// A positive A turns the part left-handed, so the program's A values
    /// have the other sign than the toolpath's (#69).
    pub reversed: bool,
    /// `[min, max]` in degrees, as the program writes A; `None` when
    /// unlimited.
    pub limits_deg: Option<(f64, f64)>,
}

impl StrategyInput<'_> {
    /// Reports `done` of `total` steps, and stops the calculation (see
    /// [`crate::monitor`]) if it was cancelled.
    pub fn step(&self, done: u64, total: u64) {
        crate::monitor::step(self.monitor, done, total);
    }

    /// Stops the calculation if it was cancelled.
    pub fn check(&self) {
        crate::monitor::check(self.monitor);
    }

    /// A shared count of `total` steps, for parallel work.
    pub fn steps(&self, total: u64) -> crate::monitor::Steps<'_> {
        crate::monitor::Steps::new(self.monitor, 0, total)
    }

    /// Whether the toolpath is on a Sheet, which has its own limit for the
    /// depth: `cam.sheet.below_limit`, on the finished path (D19 decision 11).
    pub(crate) fn on_sheet(&self) -> bool {
        self.setup_kind == SetupKind::Sheet
    }

    /// Where the way over the holes starts when their order is free: the
    /// work zero. On a Sheet it is a corner of the sheet, since a new work
    /// zero may change nothing there but the numbers (D19 decision 9).
    pub(crate) fn holes_from(&self) -> Point2 {
        match self.stock {
            Some(b) if self.on_sheet() => Point2::new(b.min.x(), b.min.y()),
            _ => Point2::new(0.0, 0.0),
        }
    }

    /// How a 2D type finds the place on a path that is nearest to a point,
    /// as a length along the path with the distance: the same place on a
    /// Sheet for every work zero.
    pub(crate) fn near(&self) -> Near {
        if self.on_sheet() {
            Path2::closest_first
        } else {
            Path2::closest
        }
    }

    /// A model-frame point in W, projected to XY.
    pub fn point_xy(&self, p: [f64; 3]) -> Point2 {
        let w = self.to_work.apply_point(Point3::new(p[0], p[1], p[2]));
        Point2::new(w.x(), w.y())
    }
}

/// A calculated toolpath and its warnings.
#[derive(Clone, Debug)]
pub struct Generated {
    pub result: ToolpathResult,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug)]
pub enum CamError {
    /// Validation or calculation errors (and the warnings found so far).
    Invalid(Vec<Diagnostic>),
    /// The type exists but cannot be calculated by this build.
    Unavailable(String),
    /// The result broke a path invariant (a bug).
    Path(PathError),
    /// The calculation was cancelled.
    Cancelled,
}

impl CamError {
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        match self {
            CamError::Invalid(d) => d.clone(),
            CamError::Unavailable(m) => vec![Diagnostic::error("cam.type.unavailable", m.clone())],
            CamError::Path(e) => vec![Diagnostic::error(
                "cam.internal.path",
                format!("internal error, the toolpath is invalid: {e}"),
            )],
            CamError::Cancelled => vec![Diagnostic::error(
                "cam.cancelled",
                "the calculation was cancelled",
            )],
        }
    }
}

impl fmt::Display for CamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let d = self.diagnostics();
        let msgs: Vec<String> = d.iter().map(ToString::to_string).collect();
        f.write_str(&msgs.join("; "))
    }
}

impl From<Diagnostic> for CamError {
    fn from(d: Diagnostic) -> Self {
        CamError::Invalid(vec![d])
    }
}

/// A toolpath type (D08 §1). Strategies supply their drive pattern; the
/// framework does validation, heights, linking and output.
pub trait ToolpathType: Send + Sync + fmt::Debug {
    fn id(&self) -> ToolpathTypeId;
    fn role(&self) -> Role;
    /// The rule is in the project model, for the window and the validation
    /// too ([`ToolpathTypeId::allowed_setups`]).
    fn allowed_setups(&self) -> &'static [SetupKind] {
        self.id().allowed_setups()
    }
    fn fields(&self) -> &'static [FieldMeta] {
        self.id().fields()
    }
    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError>;
}

static CONTOUR_2D: Contour2d = Contour2d;
static POCKET_2D: Pocket2d = Pocket2d;
static PARALLEL: Parallel = Parallel;
static FACE: Face = Face;
static TRACE: Trace = Trace;
static CHAMFER_2D: Chamfer2d = Chamfer2d;
static BORE: Bore = Bore;
static DRILL: Drill = Drill;
static OPTIMISED_LOAD_2D: OptimisedLoad2d = OptimisedLoad2d;
static ENGRAVE: Engrave = Engrave;
static CONTOUR: Contour = Contour;
static HORIZONTAL: Horizontal = Horizontal;
static SPIRAL: Spiral = Spiral;
static SCALLOP: Scallop = Scallop;
static STEEP_AND_SHALLOW: SteepAndShallow = SteepAndShallow;
static OPTIMISED_LOAD_3D: OptimisedLoad3d = OptimisedLoad3d;
static POCKET_3D: Pocket3d = Pocket3d;
static ROTARY_ROUGH: RotaryRough = RotaryRough;
static ROTARY_ALONG_X: RotaryAlongX = RotaryAlongX;
static ROTARY_AROUND_A: RotaryAroundA = RotaryAroundA;
static ROTARY_SPIRAL: RotarySpiral = RotarySpiral;
static MANUAL_NC: ManualNc = ManualNc;
static REGISTRY: [&dyn ToolpathType; 22] = [
    &CONTOUR_2D,
    &POCKET_2D,
    &PARALLEL,
    &FACE,
    &TRACE,
    &CHAMFER_2D,
    &BORE,
    &DRILL,
    &OPTIMISED_LOAD_2D,
    &ENGRAVE,
    &CONTOUR,
    &HORIZONTAL,
    &SPIRAL,
    &SCALLOP,
    &STEEP_AND_SHALLOW,
    &OPTIMISED_LOAD_3D,
    &POCKET_3D,
    &ROTARY_ROUGH,
    &ROTARY_ALONG_X,
    &ROTARY_AROUND_A,
    &ROTARY_SPIRAL,
    &MANUAL_NC,
];

/// Every type of this build (D09 §1).
pub fn registry() -> &'static [&'static dyn ToolpathType] {
    &REGISTRY
}

pub fn find(id: ToolpathTypeId) -> &'static dyn ToolpathType {
    match id {
        ToolpathTypeId::Contour2d => &CONTOUR_2D,
        ToolpathTypeId::Pocket2d => &POCKET_2D,
        ToolpathTypeId::Parallel => &PARALLEL,
        ToolpathTypeId::Face => &FACE,
        ToolpathTypeId::Trace => &TRACE,
        ToolpathTypeId::Chamfer2d => &CHAMFER_2D,
        ToolpathTypeId::Bore => &BORE,
        ToolpathTypeId::Drill => &DRILL,
        ToolpathTypeId::OptimisedLoad2d => &OPTIMISED_LOAD_2D,
        ToolpathTypeId::Engrave => &ENGRAVE,
        ToolpathTypeId::Contour => &CONTOUR,
        ToolpathTypeId::Horizontal => &HORIZONTAL,
        ToolpathTypeId::Spiral => &SPIRAL,
        ToolpathTypeId::Scallop => &SCALLOP,
        ToolpathTypeId::SteepAndShallow => &STEEP_AND_SHALLOW,
        ToolpathTypeId::OptimisedLoad3d => &OPTIMISED_LOAD_3D,
        ToolpathTypeId::Pocket3d => &POCKET_3D,
        ToolpathTypeId::RotaryRough => &ROTARY_ROUGH,
        ToolpathTypeId::RotaryAlongX => &ROTARY_ALONG_X,
        ToolpathTypeId::RotaryAroundA => &ROTARY_AROUND_A,
        ToolpathTypeId::RotarySpiral => &ROTARY_SPIRAL,
        ToolpathTypeId::ManualNc => &MANUAL_NC,
    }
}

/// Calculates one toolpath with its type. Every type's result is then
/// checked against the parts of the tool that do not cut, and trimmed where
/// they would meet the model (spec 04 §4.14, [`crate::collision`]).
///
/// No type is calculated on a model with a face that no height query can see
/// (#165), or that the importer could not read (#189), so that none can
/// forget to ask. Only the faces the user left out may be such, with a
/// warning. Curves that are picked twice get their warning here too.
pub fn calculate(input: &StrategyInput) -> Result<Generated, CamError> {
    guarded(input.toolpath, || {
        let left_out = left_out(input)?;
        let mut g = generate(input)?;
        let left_out = left_out.iter().flat_map(BlindFaces::unchecked);
        g.diagnostics.extend(left_out);
        // The V tool of the same carving says it.
        if input.flat_of.is_none() {
            let copies = crate::copies::warnings(input);
            g.diagnostics.extend(tag(copies, input.toolpath));
        }
        Ok(g)
    })
}

/// The faces the user left out that cannot be seen.
///
/// # Errors
/// The other faces that cannot be seen.
fn left_out(input: &StrategyInput) -> Result<Option<BlindFaces>, BlindFaces> {
    if input.toolpath.kind() == ToolpathTypeId::ManualNc {
        // It has no geometry.
        return Ok(None);
    }
    let Err(blind) = crate::blind::check(input.geometry) else {
        return Ok(None);
    };
    let params = resolve(&input.toolpath.params, input.tool, input.material);
    // The type itself reports a face that is not there.
    let sels = &params.geometry.excluded_faces;
    let excluded =
        crate::drive::faces(input.geometry, sels, &[], crate::drive::EXCLUDED).unwrap_or_default();
    let named = |id: &str| sels.iter().any(|s| s.id() == id);
    match blind.split(|id| named(id) || excluded.iter().any(|f| f.2 == id)) {
        [_, Some(needed)] => Err(needed),
        [left_out, None] => Ok(left_out),
    }
}

/// The type's result, checked against the parts of the tool.
fn generate(input: &StrategyInput) -> Result<Generated, CamError> {
    let ty = find(input.toolpath.kind());
    let Some(check) = crate::collision::Check::new(input) else {
        return ty.generate(input);
    };
    // The type fills 90 % of the progress, the check the rest.
    let head = input.monitor.map(crate::collision::Head);
    let inner = StrategyInput {
        monitor: head.as_ref().map(|h| h as &dyn Monitor),
        env: input.env.clone(),
        ..*input
    };
    let g = ty.generate(&inner)?;
    let g = check.apply(g, input.monitor)?;
    if g.diagnostics.iter().any(Diagnostic::is_error) {
        return Err(CamError::Invalid(tag(g.diagnostics, input.toolpath)));
    }
    Ok(g)
}

/// Runs `f`, turning a [`RegionFailure`] or [`BlindFaces`] raised in it (also
/// on a `rayon` thread, which passes the payload on) into an error on toolpath
/// `tp`, and a cancel ([`Cancelled`]) into [`CamError::Cancelled`]. Other panics
/// are bugs and are not caught.
fn guarded(
    tp: &Toolpath,
    f: impl FnOnce() -> Result<Generated, CamError>,
) -> Result<Generated, CamError> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r.map_err(|e| match e {
            CamError::Invalid(d) => CamError::Invalid(tag(d, tp)),
            e => e,
        }),
        Err(e) if e.is::<Cancelled>() => Err(CamError::Cancelled),
        Err(e) => {
            let e = match e.downcast::<BlindFaces>() {
                Ok(b) => return Err(CamError::Invalid(tag(b.diagnostics(), tp))),
                Err(e) => e,
            };
            match e.downcast::<RegionFailure>() {
                Ok(fail) => Err(CamError::Invalid(vec![
                    Diagnostic::error(fail.code(), region_failed(&tp.name, &fail)).on(&tp.id),
                ])),
                Err(e) => std::panic::resume_unwind(e),
            }
        }
    }
}

/// What to tell the operator of toolpath `name` about `fail`, with the
/// internal text at the end for a bug report.
fn region_failed(name: &str, fail: &RegionFailure) -> String {
    let to_try = if fail.z.is_some() {
        "Another step-down or machining tolerance may get round it, and flat floors can be cut \
         with 2D pocket instead"
    } else {
        "Another stepover, machining tolerance or stock to leave may get round it"
    };
    format!(
        "toolpath \"{name}\" could not be calculated{}. The fault is in FluutCAM, not in the \
         model or the settings. {to_try}. Please report it, with this detail: {fail}",
        fail.place()
    )
}

impl From<BlindFaces> for CamError {
    fn from(b: BlindFaces) -> Self {
        CamError::Invalid(b.diagnostics())
    }
}

/// Resolved parameters and heights after validation, and the warnings.
#[derive(Debug)]
pub struct Prepared {
    pub params: ResolvedParams,
    pub heights: ResolvedHeights,
    pub warnings: Vec<Diagnostic>,
}

/// Resolves the parameters and heights (with the drive selection's Z range)
/// and runs every parameter rule. Errors stop the calculation.
pub fn prepare(input: &StrategyInput, selection: Option<(f64, f64)>) -> Result<Prepared, CamError> {
    let tp = input.toolpath;
    let params = resolve(&tp.params, input.tool, input.material);
    let env = HeightEnv {
        selection,
        ..input.env.clone()
    };
    let heights = params.heights.resolve(&env).ok();
    let cx = ValidateCx {
        tool: Some(input.tool),
        tool_problem: None,
        material: input.material,
        setup_kind: input.setup_kind,
        heights: heights.as_ref(),
        stock_bottom: Some(input.env.stock_bottom),
        machine: input.machine.as_ref(),
        post: input.post.as_ref(),
    };
    let diags = validate(tp, &cx);
    if diags.iter().any(|d| d.severity == Severity::Error) {
        return Err(CamError::Invalid(diags));
    }
    let Some(mut heights) = heights else {
        let e = params.heights.resolve(&env).err().into_iter();
        return Err(CamError::Invalid(diags.into_iter().chain(e).collect()));
    };
    // Toolpaths start and end at the clearance height, so the way from one
    // to the next may be over any of the material (#177).
    let mut warnings = diags;
    let top = material_top(input);
    if tp.kind() != ToolpathTypeId::ManualNc && heights.clearance <= top + 1e-9 {
        let up = top + params.linking.safety_distance;
        let z = if tp.kind().is_rotary() { "radius" } else { "Z" };
        warnings.push(
            Diagnostic::warning(
                "cam.linking.clearance.raised",
                format!(
                    "the clearance height ({z} {:.3}) is not above the material, whose top is at \
                     {z} {top:.3}: the toolpath starts and ends at {z} {up:.3}. Raise the \
                     clearance height",
                    heights.clearance
                ),
            )
            .at("heights.clearance"),
        );
        heights.clearance = up;
    }
    Ok(Prepared {
        params,
        heights,
        warnings,
    })
}

/// The top of the material when the toolpath starts, a radius in rotary
/// types: of the in-process stock when it is known, else of the stock.
pub(crate) fn material_top(input: &StrategyInput) -> f64 {
    let frame = if input.toolpath.kind().is_rotary() {
        StockFrame::Cylindrical
    } else {
        StockFrame::Planar
    };
    match input.in_process.filter(|s| s.frame == frame) {
        None => input.env.stock_top,
        Some(s) => s.highest().unwrap_or(f64::NEG_INFINITY),
    }
}

/// Tags diagnostics with the toolpath id.
pub fn tag(diags: Vec<Diagnostic>, tp: &Toolpath) -> Vec<Diagnostic> {
    diags
        .into_iter()
        .map(|d| {
            if d.toolpath.is_some() {
                d
            } else {
                d.on(&tp.id)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region::{Region2, fault};
    use rayon::prelude::*;

    /// Forces region failures on this thread until dropped.
    struct Forced;

    impl Forced {
        fn on() -> Forced {
            fault::set(true);
            Forced
        }
    }

    impl Drop for Forced {
        fn drop(&mut self) {
            fault::set(false);
        }
    }

    fn toolpath() -> Toolpath {
        Toolpath::new("t7", "Roughing", ToolpathTypeId::Pocket2d, "lib#f6")
    }

    fn codes(r: Result<Generated, CamError>) -> Vec<(String, Option<String>)> {
        match r {
            Ok(_) => panic!("expected an error"),
            Err(e) => e
                .diagnostics()
                .into_iter()
                .map(|d| (d.code, d.toolpath))
                .collect(),
        }
    }

    #[test]
    fn a_region_failure_is_an_error_on_the_toolpath() {
        let square = Region2::rect(0.0, 0.0, 10.0, 10.0);
        let t = toolpath();
        let on_t7 = |code: &str| vec![(code.to_owned(), Some("t7".to_owned()))];
        let r = guarded(&t, || {
            let _f = Forced::on();
            square.offset(-1.0);
            unreachable!()
        });
        assert_eq!(codes(r), on_t7("cam.region.offset_failed"));
        let r = guarded(&t, || {
            let _f = Forced::on();
            square.subtract(&Region2::rect(2.0, 2.0, 4.0, 4.0));
            unreachable!()
        });
        assert_eq!(codes(r), on_t7("cam.region.boolean_failed"));
        // From a `rayon` worker too.
        let r = guarded(&t, || {
            let areas: Vec<f64> = (0..4)
                .into_par_iter()
                .map(|i| {
                    let _f = (i == 3).then(Forced::on);
                    square.offset(-f64::from(i)).area()
                })
                .collect();
            unreachable!("{areas:?}")
        });
        assert_eq!(codes(r), on_t7("cam.region.offset_failed"));
        // Without the failure, nothing changes.
        let r = guarded(&t, || {
            square.offset(-1.0);
            Err(CamError::Unavailable("x".into()))
        });
        assert_eq!(codes(r), vec![("cam.type.unavailable".to_owned(), None)]);
    }

    #[test]
    fn a_region_failure_says_where_and_what_to_try() {
        use crate::region::{RegionFailure, RegionOp, at_height};
        let t = toolpath();
        let said = |fail: RegionFailure, z: Option<f64>| {
            let r = guarded(&t, || match z {
                Some(z) => at_height(z, || fail.raise()),
                None => fail.raise(),
            });
            r.unwrap_err().diagnostics()[0].message.clone()
        };
        let mut fail = RegionFailure::new(RegionOp::Offset, "why");
        let m = said(fail.clone(), None);
        assert!(
            m.starts_with(
                "toolpath \"Roughing\" could not be calculated. The fault is in FluutCAM"
            ),
            "{m}"
        );
        assert!(m.ends_with("a 2-D region offset failed (why)"), "{m}");
        fail.place = Some(fluut_geom::Point2::new(1.0, -2.0));
        let m = said(fail, Some(-17.5));
        assert!(
            m.contains("calculated at Z -17.500 near X 1.000 Y -2.000. The"),
            "{m}"
        );
        assert!(m.contains("2D pocket"), "{m}");
    }

    #[test]
    fn other_panics_are_not_caught() {
        let e = std::panic::catch_unwind(|| guarded(&toolpath(), || panic!("a bug"))).unwrap_err();
        assert_eq!(e.downcast_ref::<&str>(), Some(&"a bug"));
    }
}
