// SPDX-License-Identifier: MIT OR Apache-2.0

//! Simulation of a Setup (D11): what `fluut-sim` needs, taken from the
//! project, the tools, the machine and the Setup frame.
//!
//! - **Stock:** the Setup frame's block, in the work frame W.
//! - **Tools:** flat, ball and bull as they are; V, taper and drill tools as
//!   cones (a taper's corner radius is left out). Flute length, a shank
//!   wider than the cutter and the holder become the probes of D11 §5; the
//!   holder starts at the tool's overall length.
//! - **Part:** the exact top of the Setup's bodies by a drop query (D07) of
//!   a 1 µm flat cutter; the distance to the part, for the rest colours, by
//!   a ball-nosed drop query of the tolerance as radius.
//! - **Machine:** cutting and rapid feed limits; machine definitions have no
//!   acceleration yet, so none is used.

mod faces;

use faces::ModelFaces;
use fluut_cam::blind::BlindFaces;
use fluut_cam::cutter::solve::SolveStats;
use fluut_cam::cutter::{BuildOptions, Cutter, DropOptions, QueryGeometry, Seeding, drop};
use fluut_cam::geometry::{BodyGeom, SetupGeometry};
use fluut_cam::radial::turn_x;
use fluut_model::Diagnostic;
use fluut_model::machine::Machine;
use fluut_model::project::Toolpath;
use fluut_model::resolve::{Compensation, resolve};
use fluut_model::tools::{Tool as ModelTool, ToolShape};
use fluut_sim::faces::PartFaces;
use fluut_sim::{
    Assembly, Check, Clearance, Feeds, Kinematics, Part, Simulation, Tool, TurnedPart,
};
use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;
use std::sync::{Arc, Mutex, PoisonError};

/// How fine a simulation is.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct SimSettings {
    /// Error target between rays, mm (D11 §2); the ray spacing is twice it.
    pub error: f64,
    /// Memory budget of the stock, bytes.
    pub budget: usize,
}

impl Default for SimSettings {
    /// 0.1 mm error, 0.2 mm rays: the interactive default of S5.
    fn default() -> Self {
        SimSettings {
            error: 0.1,
            budget: fluut_sim::run::DEFAULT_BUDGET,
        }
    }
}

impl SimSettings {
    /// Part of the simulation's cache key.
    pub fn text(&self) -> String {
        format!("error = {:?}\nbudget = {}\n", self.error, self.budget)
    }
}

/// A diagnostic of a simulation that is not one of its findings: a fixture
/// in the tool's way, a face that was not checked.
#[derive(Clone, Debug, PartialEq)]
pub struct SimNote {
    pub diagnostic: Diagnostic,
    /// Where it is in the Setup's work frame, where one place is known. On a
    /// rotary part it is the place on the part as it lies at A = 0, as for a
    /// finding.
    pub place: Option<[f64; 3]>,
}

impl SimNote {
    /// The note on a toolpath.
    pub(crate) fn on(mut self, toolpath: &str) -> SimNote {
        self.diagnostic = self.diagnostic.on(toolpath);
        self
    }
}

impl From<Diagnostic> for SimNote {
    fn from(diagnostic: Diagnostic) -> SimNote {
        SimNote {
            diagnostic,
            place: None,
        }
    }
}

/// A finished simulation of one Setup.
#[derive(Debug)]
pub struct SimResult {
    pub setup: String,
    pub sim: Simulation,
    /// What the simulation reports besides the findings of `sim`.
    pub notes: Vec<SimNote>,
    /// All of it: the findings as diagnostics on their toolpaths, then the
    /// notes.
    pub diagnostics: Vec<Diagnostic>,
    /// Gouge tolerance used, mm.
    pub tol: f64,
}

/// The simulated shape of a tool, or `None` when it has no usable size.
pub fn assembly(t: &ModelTool) -> Option<Assembly> {
    let r = t.radius();
    if !(r > 0.0 && r.is_finite()) {
        return None;
    }
    let tool = match t.shape {
        ToolShape::Flat => Tool::flat(r),
        ToolShape::Ball => Tool::ball(r),
        ToolShape::Bull => Tool::bull(r, t.corner_radius().clamp(0.0, r)),
        ToolShape::V | ToolShape::Taper => match t.v_angle() {
            Some(a) => Tool::cone(r, t.tip_radius().min(0.999 * r), a),
            None => Tool::flat(r),
        },
        ToolShape::Drill => {
            let half = (t.point_angle() / 2.0).to_radians();
            if half > 0.0 && half < FRAC_PI_2 {
                Tool::cone(r, 0.0, half)
            } else {
                Tool::flat(r)
            }
        }
    };
    // The same non-cutting parts that calculation avoids (spec 04 §4.14).
    let parts = t.parts();
    Some(Assembly {
        tool,
        flute_length: parts.flute_length,
        shank: parts.shank,
        holder: parts.holder,
    })
}

/// Feeds of a toolpath in mm/min, as the post resolves them.
pub fn feeds(params: &fluut_model::Params, tool: &ModelTool, material: Option<&str>) -> Feeds {
    let f = resolve(params, tool, material).tool.feed;
    Feeds {
        cut: f.cut.unwrap_or(0.0),
        plunge: f.plunge.unwrap_or(0.0),
        ramp: f.ramp.unwrap_or(0.0),
        lead_in: f.lead_in.unwrap_or(0.0),
        lead_out: f.lead_out.unwrap_or(0.0),
        transition: f.transition.unwrap_or(0.0),
    }
}

/// What the time estimate takes from a machine definition.
pub fn kinematics(m: &Machine) -> Kinematics {
    let mut k = Kinematics::default();
    if let Some(f) = m.fields.feed.max_cut.filter(|f| *f > 0.0) {
        k.max_feed = [f; 3];
    }
    if let Some(f) = m.fields.feed.max_rapid.filter(|f| *f > 0.0) {
        k.rapid = [f; 3];
    }
    k.max_rotary_rpm = m
        .turning_axis()
        .and_then(|a| a.max_rpm)
        .filter(|v| *v > 0.0);
    k.rotary_unwinds = m.turning_axis().is_some_and(|a| a.unwinds());
    k
}

/// The part's top by drop queries on its bodies.
#[derive(Debug)]
pub struct DropPart {
    bodies: Arc<[QueryGeometry<'static>]>,
    cutter: Cutter,
}

impl DropPart {
    /// Keeps its own copy of the Setup's bodies, so that the simulation can
    /// keep the part's distance query after the geometry is gone. With it come
    /// the faces it cannot see: a tool can cut through them and the simulation
    /// finds nothing, so the user must be told ([`blind`], #165).
    pub fn new(g: &SetupGeometry) -> (DropPart, Option<BlindFaces>) {
        let opts = BuildOptions::default();
        let mut blind = BlindFaces::lost(g);
        let mut bodies = Vec::new();
        for b in &g.bodies {
            let BodyGeom::Brep(body) = &b.geom else {
                continue;
            };
            let (q, found) = QueryGeometry::partial(body, &opts, |_| true);
            blind = BlindFaces::join(blind, BlindFaces::of(&b.id, body, found));
            bodies.push(q.into_owned());
        }
        let part = DropPart {
            bodies: bodies.into(),
            cutter: Cutter::flat(1e-3).expect("a valid cutter"),
        };
        (part, blind)
    }

    /// A part with no bodies.
    fn empty() -> DropPart {
        DropPart {
            bodies: Arc::from([]),
            cutter: Cutter::flat(1e-3).expect("a valid cutter"),
        }
    }
}

/// A rotary Setup's part turned to any angle about the rotary axis, for
/// the checks along the radius (D11 §5, #77): the Setup's bodies turned by
/// `R_x(θ)`, each angle with its own drop query, as the rotary toolpaths
/// turn them for their radial drops.
#[derive(Debug)]
pub struct TurningPart<'a> {
    geometry: &'a SetupGeometry,
    faces: ModelFaces<'a>,
    /// The faces a turned part could not see, by the lowest such angle, with
    /// places on the part at A = 0.
    blind: Mutex<BTreeMap<u64, BlindFaces>>,
}

impl<'a> TurningPart<'a> {
    /// `None` when the bodies cannot be turned.
    pub fn new(g: &'a SetupGeometry) -> Option<TurningPart<'a>> {
        SetupGeometry::transformed(&g.bodies, &turn_x(FRAC_PI_2)).ok()?;
        Some(TurningPart {
            geometry: g,
            faces: ModelFaces::new(g),
            blind: Mutex::default(),
        })
    }

    /// The faces the simulation could not see, once it has run ([`blind`]).
    pub fn blind(&self) -> Option<BlindFaces> {
        let turned = self.blind.lock().unwrap_or_else(PoisonError::into_inner);
        fluut_cam::blind::check(self.geometry)
            .err()
            .or_else(|| turned.values().next().cloned())
    }

    /// The warning `sim.face.unchecked` that names the faces `sim` did not
    /// check, and why (#128).
    pub fn unchecked(&self, sim: &Simulation) -> Option<Diagnostic> {
        self.faces.unchecked(sim.faces.as_ref()?)
    }
}

impl TurnedPart for TurningPart<'_> {
    fn turned(&self, theta: f64) -> Box<dyn Part + '_> {
        let (part, blind) = if theta == 0.0 {
            DropPart::new(self.geometry)
        } else {
            // `new` turned them once; a turn that fails now has no part.
            SetupGeometry::transformed(&self.geometry.bodies, &turn_x(theta))
                .map_or_else(|_| (DropPart::empty(), None), |g| DropPart::new(&g))
        };
        if let Some(b) = blind {
            // Angles are from 0 up: their bits are in the same order.
            self.blind
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(theta.to_bits())
                .or_insert_with(|| b.moved(&turn_x(-theta)));
        }
        Box::new(part)
    }

    fn faces(&self) -> &dyn PartFaces {
        &self.faces
    }
}

impl Part for DropPart {
    fn top(&self, x: f64, y: f64) -> Option<f64> {
        let mut st = SolveStats::default();
        self.bodies
            .iter()
            .filter_map(|q| drop(q, &self.cutter, x, y, &DropOptions::default(), &mut st))
            .map(|c| c.tau)
            .reduce(f64::max)
    }

    fn clearance(&self) -> Option<Arc<dyn Clearance>> {
        (!self.bodies.is_empty()).then(|| {
            Arc::new(BallClearance {
                bodies: self.bodies.clone(),
            }) as _
        })
    }
}

/// The part's distance to a point by a ball-nosed drop query on its exact
/// faces (D07): a ball of radius `r` rests on the part at the highest
/// position its centre can have over `(x, y)`, and a point is at least `r`
/// from the part exactly when it is at or above that centre. For a part a
/// three-axis tool reaches that is the closest-point distance; stock under
/// an overhang reads as near the part.
#[derive(Debug)]
struct BallClearance {
    bodies: Arc<[QueryGeometry<'static>]>,
}

impl Clearance for BallClearance {
    fn clear_height(&self, x: f64, y: f64, r: f64) -> Option<f64> {
        let ball = Cutter::ball(2.0 * r)?;
        let mut st = SolveStats::default();
        // Edges cover the part's boundary: the rim search is only a net for
        // model gaps, and is the slow part over holes.
        let opts = DropOptions {
            rims: false,
            seeding: Seeding {
                split_edges: true,
                ..Seeding::default()
            },
            ..DropOptions::default()
        };
        self.bodies
            .iter()
            .filter_map(|q| drop(q, &ball, x, y, &opts, &mut st))
            .map(|c| c.tau + r)
            .reduce(f64::max)
    }
}

/// The errors `sim.part.body_incomplete`, for what the importer lost of the
/// part (#189), and `sim.part.face_unusable`, for faces no query can see, each
/// at the first of its `faces`: the simulation is clean there whatever the
/// tools do.
pub fn blind(faces: &BlindFaces) -> Vec<SimNote> {
    let [lost, unseen] = faces.lost_and_seen();
    let note = |diagnostic: Diagnostic, faces: &BlindFaces| SimNote {
        diagnostic,
        place: faces
            .places()
            .find_map(|(_, p)| p)
            .map(|p| [p.x(), p.y(), p.z()]),
    };
    let lost = lost.map(|b| {
        let d = Diagnostic::error(
            "sim.part.body_incomplete",
            format!(
                "{b}, so the simulation cannot see it, and does not find a tool that cuts \
                 through its place: repair the model"
            ),
        );
        note(d, &b)
    });
    let unseen = unseen.map(|b| {
        let d = Diagnostic::error(
            "sim.part.face_unusable",
            format!(
                "{b}, so the simulation cannot see it, and does not find a tool that cuts \
                 through it: repair the model"
            ),
        );
        note(d, &b)
    });
    lost.into_iter().chain(unseen).collect()
}

/// The tool radius, if the control moves the tool to the side of the path of
/// `t` (`control` compensation). The simulation leaves it on the path.
pub fn control_radius(t: &Toolpath, tool: &ModelTool) -> Option<f64> {
    let p = resolve(&t.params, tool, None);
    let c = p.contour()?.compensation == Compensation::Control;
    c.then(|| tool.radius())
}

/// Says on toolpath `id` what the simulation does not show, since the
/// control moves the tool aside by `r` (#181).
pub fn control_note(id: &str, r: f64) -> SimNote {
    let d = Diagnostic::warning(
        "sim.control",
        format!(
            "with `control` compensation the machine moves the tool to the side of the path, by \
             {r} mm. The simulation leaves it on the path, so a gouge along the path is \
             expected, and the simulation does not show whether the tool cuts into the part. \
             The stock that it shows after this toolpath is not the real one either"
        ),
    );
    SimNote::from(d.on(id))
}

/// Places a grouped diagnostic lists (#32).
pub const GROUP_PLACES: usize = 3;

/// The findings as diagnostics: one per finding, except that the findings
/// of one check on one toolpath, when there are more than
/// [`GROUP_PLACES`] of them, are one diagnostic with their count and the
/// first places (a flute length check can fail on every segment). In the
/// order of each group's first finding. `control` has the toolpaths whose
/// tool the control moves aside, with the tool radius.
pub fn diagnostics(sim: &Simulation, control: &[(String, f64)]) -> Vec<Diagnostic> {
    let mut groups: Vec<Vec<&fluut_sim::Finding>> = Vec::new();
    for f in &sim.findings {
        match groups
            .iter_mut()
            .find(|g| g[0].toolpath == f.toolpath && g[0].check == f.check)
        {
            Some(g) => g.push(f),
            None => groups.push(vec![f]),
        }
    }
    groups
        .iter()
        .flat_map(|g| {
            if g.len() > GROUP_PLACES {
                vec![group_diagnostic(sim, control, g)]
            } else {
                g.iter()
                    .map(|f| group_diagnostic(sim, control, &[f]))
                    .collect()
            }
        })
        .collect()
}

/// One diagnostic for findings `fs` of one check on one toolpath.
fn group_diagnostic(
    sim: &Simulation,
    control: &[(String, f64)],
    fs: &[&fluut_sim::Finding],
) -> Diagnostic {
    let f = fs[0];
    let places: Vec<String> = fs
        .iter()
        .take(GROUP_PLACES)
        .map(|f| {
            let p = f.position;
            format!(
                "segment {} at ({:.3}, {:.3}, {:.3})",
                f.segment, p.x, p.y, p.z
            )
        })
        .collect();
    let mut msg = places.join("; ");
    if fs.len() > GROUP_PLACES {
        msg = format!(
            "{} places: {msg}; and {} more",
            fs.len(),
            fs.len() - GROUP_PLACES
        );
    }
    let code = format!("sim.{}", f.check.id());
    let depth = fs.iter().map(|f| f.depth).fold(0.0, f64::max);
    let by = if fs.len() > 1 { "by up to" } else { "by" };
    msg = match f.check {
        Check::Gouge => format!("gouges the part {by} {depth:.3} mm: {msg}"),
        Check::RapidInStock => format!("rapid move through stock: {msg}"),
        Check::Holder => format!("holder touches the stock: {msg}"),
        Check::Shank => format!("shank touches the stock: {msg}"),
        Check::FluteLength => format!("cuts above the flute length: {msg}"),
    };
    let id = sim.toolpaths.get(f.toolpath).map(|c| &c.id);
    if f.check == Check::Gouge
        && let Some((_, r)) = control.iter().find(|c| Some(&c.0) == id)
    {
        msg += &format!(
            ". This is expected along a path with `control` compensation: the machine moves the \
             tool {r} mm to the side, and the simulation does not"
        );
    }
    let d = if f.check.is_error() {
        Diagnostic::error(&code, msg)
    } else {
        Diagnostic::warning(&code, msg)
    };
    match id {
        Some(id) => d.on(id),
        None => d,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluut_model::{DefRef, MemStore};

    fn of(extra: &str) -> Kinematics {
        let mut s = MemStore::new();
        for (_, t) in fluut_model::machine::BUILTIN_MACHINES {
            s.insert_toml(t).unwrap();
        }
        s.insert_toml(&format!(
            "format = 'fluut.machine/1'\nid = 'user/m'\nversion = '1.0'\nname = 'M'\n\
             [[axis.rotary]]\nname = 'A'\nparallel_to = 'X'\ncentre = [0, 0, 0]\n\
             continuous = true\n{extra}"
        ))
        .unwrap();
        kinematics(&Machine::resolve(&s, &DefRef::parse("user/m@1").unwrap()).unwrap())
    }

    /// The estimate takes the axis speed from the machine (#118).
    #[test]
    fn the_estimate_takes_the_rotary_speed_of_the_machine() {
        assert_eq!(of("").max_rotary_rpm, None);
        assert_eq!(of("max_rpm = 12").max_rotary_rpm, Some(12.0));
    }

    /// The estimate counts the turn back after a toolpath only where the
    /// axis goes back (#120): it has limits, or the machine asks for it.
    #[test]
    fn the_estimate_knows_whether_the_axis_goes_back() {
        assert!(!of("").rotary_unwinds);
        assert!(of("unwind = true").rotary_unwinds);
    }
}
