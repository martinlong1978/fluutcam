// SPDX-License-Identifier: MIT OR Apache-2.0

//! Setup inheritance (D06 §2, spec 03 §3.9.4).
//!
//! A field set in a Setup is local; an absent field comes from `based_on`,
//! or from the default for the Setup kind. [`resolve_setup`] gives every
//! field a value and records where it came from, for the "inherited from"
//! chips of the inspector (spec 08 §8.5).

use crate::diag::Diagnostic;
use crate::params::Num;
use crate::project::{
    AngleMode, AxisDir, AxisPick, AxisX, ClearanceSpec, Corner, Fixture, GeometrySel, Orientation,
    Project, Setup, SetupKind, SheetAt, SheetSize, SheetZ, StockSpec, ZeroSpec,
};
use std::collections::BTreeMap;

/// Where a resolved field came from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FieldOrigin {
    Local,
    /// From this Setup (the nearest ancestor that sets it).
    Inherited(String),
    /// The default for the Setup kind.
    Default,
}

/// The inheritable fields, in file order.
pub const INHERITED_FIELDS: [&str; 12] = [
    "kind",
    "material",
    "work_offset",
    "geometry",
    "orientation",
    "index_angle",
    "stock",
    "sheet",
    "zero",
    "cut_through",
    "clearance",
    "fixtures",
];

/// A Setup with every field concrete.
#[derive(Clone, PartialEq, Debug)]
pub struct ResolvedSetup {
    pub id: String,
    pub name: String,
    pub based_on: Option<String>,
    pub kind: SetupKind,
    /// The project's machine, `id@major`: every Setup uses it (#95). Not a
    /// Setup field; it is here so the Setup's hash and its users have it.
    pub machine: String,
    pub material: Option<String>,
    pub work_offset: String,
    pub geometry: GeometrySel,
    pub orientation: Orientation,
    /// Resolved rotary position in degrees; 0 unless indexed.
    pub index_angle: f64,
    /// `None` for a rotary or indexed root without stock, and for a Sheet,
    /// which has `sheet` instead.
    pub stock: Option<StockSpec>,
    /// For `stock = from_previous`: the nearest ancestor's own stock. Until
    /// in-process stock exists (D08 §7) frames use its outline.
    pub carried_stock: Option<StockSpec>,
    pub zero: ZeroSpec,
    /// The size of the sheet: only a Sheet has one, and `None` is an error
    /// there.
    pub sheet: Option<SheetSize>,
    /// How far a tool may go below the sheet, mm; 0 unless given.
    pub cut_through: Num,
    /// `None` only for a rotary or indexed root without a clearance.
    pub clearance: Option<ClearanceSpec>,
    /// What holds the part (empty when nothing is given).
    pub fixtures: Vec<Fixture>,
    pub origins: BTreeMap<&'static str, FieldOrigin>,
    /// Rule findings that do not stop resolution (`from_previous`, kinds).
    pub diagnostics: Vec<Diagnostic>,
}

impl ResolvedSetup {
    pub fn origin(&self, field: &str) -> &FieldOrigin {
        self.origins.get(field).unwrap_or(&FieldOrigin::Default)
    }

    /// The resolved values as a Setup whose every field is local, without
    /// toolpaths: the canonical text of this form is the Setup's hash input.
    pub fn to_setup(&self) -> Setup {
        let mut s = Setup::new(&self.id, &self.name);
        s.kind = Some(self.kind);
        s.material = self.material.clone();
        s.work_offset = Some(self.work_offset.clone());
        if self.kind == SetupKind::Sheet {
            s.sheet = self.sheet;
            s.cut_through = Some(self.cut_through);
        } else {
            s.geometry = Some(self.geometry.clone());
            s.orientation = Some(self.orientation.clone());
            s.index_angle = Some(crate::project::IndexAngle {
                mode: AngleMode::Absolute,
                value: Num::float(self.index_angle),
            });
            s.stock = match (&self.stock, &self.carried_stock) {
                (Some(StockSpec::FromPrevious), Some(c)) => Some(c.clone()),
                (st, _) => st.clone(),
            };
        }
        s.zero = Some(self.zero.clone());
        s.clearance = self.clearance.clone();
        s.fixtures = (!self.fixtures.is_empty()).then(|| self.fixtures.clone());
        s
    }
}

/// The orientation a Setup of `kind` has when none is given.
pub fn default_orientation(kind: SetupKind) -> Orientation {
    match kind {
        // Of a Sheet nobody asks: it lies as it is drawn.
        SetupKind::ThreeAxis | SetupKind::Sheet => Orientation::default(),
        SetupKind::Rotary | SetupKind::Indexed => Orientation::Rotary {
            rotary_axis: AxisPick::Axis(AxisDir::PosX),
            a_zero_toward: None,
        },
    }
}

/// The work zero a Setup of `kind` has when none is given.
pub fn default_zero(kind: SetupKind) -> ZeroSpec {
    match kind {
        SetupKind::ThreeAxis => ZeroSpec::default(),
        SetupKind::Rotary | SetupKind::Indexed => ZeroSpec::OnAxis {
            x: AxisX::StockLeft,
        },
        SetupKind::Sheet => ZeroSpec::Sheet {
            at: SheetAt::Corner(Corner::FrontLeft),
            z: SheetZ::Top,
        },
    }
}

/// Resolves Setup `id` and its `based_on` chain. Fails when the chain is
/// broken: a missing parent, or a parent that is not earlier in machining
/// order (which also rules out cycles).
pub fn resolve_setup(p: &Project, id: &str) -> Result<ResolvedSetup, Diagnostic> {
    let mut memo = BTreeMap::new();
    resolve_memo(p, id, &mut memo)
}

/// Resolves every Setup, in order; each chain is resolved once.
pub fn resolve_all(p: &Project) -> Vec<Result<ResolvedSetup, Diagnostic>> {
    let mut memo = BTreeMap::new();
    p.setups
        .iter()
        .map(|s| resolve_memo(p, &s.id, &mut memo))
        .collect()
}

type Memo = BTreeMap<String, Result<ResolvedSetup, Diagnostic>>;

fn resolve_memo(p: &Project, id: &str, memo: &mut Memo) -> Result<ResolvedSetup, Diagnostic> {
    if let Some(r) = memo.get(id) {
        return r.clone();
    }
    let r = resolve_one(p, id, memo);
    memo.insert(id.to_owned(), r.clone());
    r
}

fn resolve_one(p: &Project, id: &str, memo: &mut Memo) -> Result<ResolvedSetup, Diagnostic> {
    let Some(at) = p.setup_index(id) else {
        return Err(Diagnostic::error(
            "setup.missing",
            format!("Setup `{id}` is not in the project"),
        ));
    };
    let s = &p.setups[at];
    let parent = match &s.based_on {
        None => None,
        Some(pid) => {
            let Some(pi) = p.setup_index(pid) else {
                return Err(Diagnostic::error(
                    "setup.based_on.missing",
                    format!("Setup `{id}`: `based_on` names `{pid}`, which is not in the project"),
                )
                .at("based_on"));
            };
            if pi >= at {
                return Err(Diagnostic::error(
                    "setup.based_on.order",
                    format!(
                        "Setup `{id}`: its parent `{pid}` must come earlier in machining order"
                    ),
                )
                .at("based_on"));
            }
            Some(resolve_memo(p, pid, memo).map_err(|e| {
                Diagnostic::error(
                    &e.code,
                    format!("Setup `{id}`: parent `{pid}`: {}", e.message),
                )
                .at("based_on")
            })?)
        }
    };
    Ok(merge(s, parent.as_ref(), &p.machine))
}

/// Picks the local value, else the parent's, recording the origin.
struct Pick<'a> {
    parent: Option<&'a ResolvedSetup>,
    origins: BTreeMap<&'static str, FieldOrigin>,
}

impl Pick<'_> {
    fn take<T: Clone>(
        &mut self,
        field: &'static str,
        local: &Option<T>,
        inherited: impl Fn(&ResolvedSetup) -> Option<T>,
    ) -> Option<T> {
        if let Some(v) = local {
            self.origins.insert(field, FieldOrigin::Local);
            return Some(v.clone());
        }
        let p = self.parent?;
        let v = inherited(p)?;
        let from = match p.origin(field) {
            FieldOrigin::Inherited(a) => FieldOrigin::Inherited(a.clone()),
            FieldOrigin::Local => FieldOrigin::Inherited(p.id.clone()),
            FieldOrigin::Default => return Some(v),
        };
        self.origins.insert(field, from);
        Some(v)
    }
}

pub(crate) fn merge(
    s: &Setup,
    parent: Option<&ResolvedSetup>,
    project_machine: &str,
) -> ResolvedSetup {
    let mut pk = Pick {
        parent,
        origins: BTreeMap::new(),
    };
    let kind = pk
        .take("kind", &s.kind, |p| Some(p.kind))
        .unwrap_or(SetupKind::ThreeAxis);
    let machine = project_machine.to_owned();
    let material = pk.take("material", &s.material, |p| p.material.clone());
    let work_offset = pk
        .take("work_offset", &s.work_offset, |p| {
            Some(p.work_offset.clone())
        })
        .unwrap_or_else(|| "G54".to_owned());
    let geometry = pk
        .take("geometry", &s.geometry, |p| Some(p.geometry.clone()))
        .unwrap_or_default();
    let orientation = pk
        .take("orientation", &s.orientation, |p| {
            Some(p.orientation.clone())
        })
        .unwrap_or_else(|| default_orientation(kind));
    let stock = pk
        .take("stock", &s.stock, |p| p.stock.clone())
        .or_else(|| (kind == SetupKind::ThreeAxis).then(StockSpec::default));
    let zero = pk
        .take("zero", &s.zero, |p| Some(p.zero.clone()))
        .unwrap_or_else(|| default_zero(kind));
    let sheet = pk.take("sheet", &s.sheet, |p| p.sheet);
    let cut_through = pk
        .take("cut_through", &s.cut_through, |p| Some(p.cut_through))
        .unwrap_or(Num::int(0));
    let clearance = pk
        .take("clearance", &s.clearance, |p| p.clearance.clone())
        .or_else(|| {
            matches!(kind, SetupKind::ThreeAxis | SetupKind::Sheet)
                .then_some(ClearanceSpec::Plane { offset: None })
        });

    let fixtures = pk
        .take("fixtures", &s.fixtures, |p| Some(p.fixtures.clone()))
        .unwrap_or_default();

    // Index angle (spec 03 §3.9.5): an inherited angle is the parent's
    // resolved angle; a local relative angle adds to it (0 under a rotary
    // parent).
    let parent_angle = parent.map_or(0.0, |p| {
        if p.kind == SetupKind::Rotary {
            0.0
        } else {
            p.index_angle
        }
    });
    let index_angle = match &s.index_angle {
        Some(a) => {
            pk.origins.insert("index_angle", FieldOrigin::Local);
            match a.mode {
                AngleMode::Absolute => a.value.v,
                AngleMode::Relative => parent_angle + a.value.v,
            }
        }
        None => pk
            .take("index_angle", &None, |p| Some(p.index_angle))
            .unwrap_or(0.0),
    };

    let carried_stock = match (&stock, parent) {
        (Some(StockSpec::FromPrevious), Some(p)) => match &p.stock {
            Some(StockSpec::FromPrevious) => p.carried_stock.clone(),
            st => st.clone(),
        },
        _ => None,
    };

    let mut r = ResolvedSetup {
        id: s.id.clone(),
        name: s.name.clone(),
        based_on: s.based_on.clone(),
        kind,
        machine,
        material,
        work_offset,
        geometry,
        orientation,
        index_angle,
        stock,
        carried_stock,
        zero,
        sheet,
        cut_through,
        clearance,
        fixtures,
        origins: pk.origins,
        diagnostics: Vec::new(),
    };
    r.diagnostics = kind_of_parent(&r, parent)
        .into_iter()
        .chain(check_sheet(&r, s))
        .chain(if kind == SetupKind::Sheet {
            Vec::new()
        } else {
            check(&r, parent)
        })
        .collect();
    r
}

/// A Sheet and a Setup of another kind have nothing to give to each other:
/// what the one is cut from is no value of the other.
fn kind_of_parent(r: &ResolvedSetup, parent: Option<&ResolvedSetup>) -> Option<Diagnostic> {
    let p = parent?;
    ((r.kind == SetupKind::Sheet) != (p.kind == SetupKind::Sheet)).then(|| {
        Diagnostic::error(
            "setup.based_on.sheet",
            format!(
                "Setup `{}` ({}) is based on `{}` ({}): a Sheet can only be based on a Sheet, \
                 and only a Sheet on it",
                r.id, r.kind, p.id, p.kind
            ),
        )
        .at("based_on")
    })
}

/// The rules of a Sheet (D19 §3.2), and what only a Sheet may have. `s` is
/// the Setup as it is stored.
fn check_sheet(r: &ResolvedSetup, s: &Setup) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut e = |code: &str, field: &str, msg: String| {
        out.push(Diagnostic::error(code, format!("Setup `{}`: {msg}", r.id)).at(field));
    };
    if r.kind != SetupKind::Sheet {
        for (key, set) in [
            ("sheet", s.sheet.is_some()),
            ("cut_through", s.cut_through.is_some()),
            ("artwork", !s.artwork.is_empty()),
        ] {
            if set {
                e(
                    "setup.sheet.only",
                    key,
                    format!("only a Sheet has `{key}`, and this is a {} Setup", r.kind),
                );
            }
        }
        return out;
    }
    if let Some(k) = s.key_of_a_model() {
        e(
            "setup.sheet.key",
            k,
            format!("`{k}` cannot be used in a Sheet"),
        );
    }
    let missing = r.sheet.unwrap_or_default().missing();
    if !missing.is_empty() {
        let missing = missing.join(", ");
        e(
            "setup.sheet.size",
            "sheet",
            format!("the size of the sheet is not complete. Give its {missing}, above 0"),
        );
    }
    let through = r.cut_through.v;
    if !(through.is_finite() && through >= 0.0) {
        e(
            "setup.sheet.cut_through",
            "cut_through",
            "`cut_through` must be 0 or more".into(),
        );
    }
    if !matches!(r.zero, ZeroSpec::Sheet { .. }) {
        e(
            "setup.zero.kind",
            "zero",
            "the zero of a Sheet needs `method = \"sheet\"`, with `at` and `z`".into(),
        );
    }
    if !matches!(r.clearance, Some(ClearanceSpec::Plane { .. })) {
        e(
            "setup.sheet.clearance",
            "clearance",
            "a Sheet needs a clearance plane".into(),
        );
    }
    if r.fixtures.iter().any(|f| Fixture::needs_axis(f.kind())) {
        out.push(no_axis(r));
    }
    out
}

/// The warning for fixtures that need a rotary axis, where there is none.
fn no_axis(r: &ResolvedSetup) -> Diagnostic {
    Diagnostic::warning(
        "setup.fixtures.ignored",
        format!(
            "Setup `{}`: a {} Setup has no rotary axis, so its chuck and tailstock fixtures are \
             ignored",
            r.id, r.kind
        ),
    )
    .at("fixtures")
}

/// The rules of spec 03 §3.9.2–§3.9.4 that need the resolved values.
fn check(r: &ResolvedSetup, parent: Option<&ResolvedSetup>) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let rotary_or = matches!(r.orientation, Orientation::Rotary { .. });
    if r.kind.is_rotary() != rotary_or {
        out.push(
            Diagnostic::error(
                "setup.orientation.kind",
                format!(
                    "Setup `{}`: a {} Setup needs {} orientation",
                    r.id,
                    r.kind,
                    if r.kind.is_rotary() {
                        "a rotary_axis"
                    } else {
                        "a tool_axis and x_axis"
                    }
                ),
            )
            .at("orientation"),
        );
    }
    if r.kind.is_rotary() && !matches!(r.zero, ZeroSpec::OnAxis { .. }) {
        out.push(
            Diagnostic::error(
                "setup.zero.kind",
                format!(
                    "Setup `{}`: the zero of a {} Setup lies on the rotary axis; give only `x`",
                    r.id, r.kind
                ),
            )
            .at("zero"),
        );
    }
    if !r.kind.is_rotary() && matches!(r.zero, ZeroSpec::OnAxis { .. } | ZeroSpec::Sheet { .. }) {
        out.push(
            Diagnostic::error(
                "setup.zero.kind",
                format!(
                    "Setup `{}`: a three_axis zero needs a `method` for its stock",
                    r.id
                ),
            )
            .at("zero"),
        );
    }
    if !r.kind.is_rotary() && r.fixtures.iter().any(|f| Fixture::needs_axis(f.kind())) {
        out.push(no_axis(r));
    }
    if r.stock.is_none() {
        out.push(
            Diagnostic::error(
                "setup.stock.missing",
                format!("Setup `{}`: a {} Setup needs a stock", r.id, r.kind),
            )
            .at("stock"),
        );
    }
    if r.stock == Some(StockSpec::FromPrevious) {
        match parent {
            None => out.push(
                Diagnostic::error(
                    "setup.stock.from_previous.parent",
                    format!("Setup `{}`: stock = from_previous needs `based_on`", r.id),
                )
                .at("stock"),
            ),
            Some(p) => {
                let mut changed = Vec::new();
                if r.geometry != p.geometry {
                    changed.push("geometry");
                }
                if r.orientation != p.orientation {
                    changed.push("orientation");
                }
                if r.zero != p.zero {
                    changed.push("zero");
                }
                if !changed.is_empty() {
                    out.push(
                        Diagnostic::error(
                            "setup.stock.from_previous.changed",
                            format!(
                                "Setup `{}`: with stock = from_previous, {} must stay as in `{}`",
                                r.id,
                                changed.join(", "),
                                p.id
                            ),
                        )
                        .at(changed[0]),
                    );
                }
            }
        }
    }
    out
}
