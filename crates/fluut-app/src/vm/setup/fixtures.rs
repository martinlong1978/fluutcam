// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Fixtures group of the Setup inspector (spec 03 §3.9.8): the chucks,
//! tailstocks, clamps and vises of a Setup, one block of rows each, with
//! Add and Remove. A 3-axis Setup has clamps and vises only. The list is
//! inherited as a whole, so editing any row of an inherited list writes the
//! whole list to the Setup.

use super::{GroupVm, NO_FIELD, OriginVm, ResolvedSetup, RowVm, RowWidget, Snapshot};
use crate::text::{tr, tr_args};
use fluut_model::edit::{Edit, setup_field_text};
use fluut_model::params::Num;
use fluut_model::project::{DisplayUnit, Fixture, Opens, Setup, SetupKind};

const AXES: [&str; 3] = ["X", "Y", "Z"];

/// Smallest width of a default fixture, mm.
const MIN_DEFAULT: f64 = 10.0;

/// How high the jaws of a new vise are, how thick, and how deep they hold
/// the stock at most, mm.
const JAW: (f64, f64, f64) = (40.0, 20.0, 10.0);

/// A kind of fixture (S 03 §3.9.8).
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum FixtureKind {
    Chuck,
    Tailstock,
    Clamp,
    Vise,
}

impl FixtureKind {
    pub const ALL: [FixtureKind; 4] = [
        FixtureKind::Chuck,
        FixtureKind::Tailstock,
        FixtureKind::Clamp,
        FixtureKind::Vise,
    ];

    /// Its name in the project file.
    pub fn as_str(self) -> &'static str {
        match self {
            FixtureKind::Chuck => "chuck",
            FixtureKind::Tailstock => "tailstock",
            FixtureKind::Clamp => "clamp",
            FixtureKind::Vise => "vise",
        }
    }

    /// Whether a Setup of kind `setup` can have it.
    pub fn fits(self, setup: SetupKind) -> bool {
        setup.is_rotary() || !Fixture::needs_axis(self.as_str())
    }
}

fn row(key: String, label: String, widget: RowWidget, value: String) -> RowVm {
    RowVm {
        key,
        label,
        widget,
        value,
        origin: OriginVm::default(),
        pick: None,
        help: None,
    }
}

fn button(key: String, label: String, caption: String) -> RowVm {
    row(key, label, RowWidget::Action, caption)
}

fn number(key: String, label: String, mm: Option<f64>, unit: DisplayUnit) -> RowVm {
    super::length_row(key, label, mm, unit)
}

fn title(f: &Fixture, n: usize) -> String {
    tr_args(
        &format!("fixture-{}", f.kind()),
        &[("n", &(n + 1).to_string())],
    )
}

/// The group. Its first row says where the list comes from and resets it.
pub(super) fn group(r: &ResolvedSetup, unit: DisplayUnit) -> GroupVm {
    let list = &r.fixtures;
    let summary = match list.len() {
        0 => tr("fixtures-none"),
        1 => tr("fixtures-one"),
        n => tr_args("fixtures-count", &[("n", &n.to_string())]),
    };
    let head = row(
        "fixtures".to_owned(),
        tr("fixtures-in-use"),
        RowWidget::ReadOnly,
        summary,
    );
    let inherited = matches!(
        r.origin("fixtures"),
        fluut_model::setup::FieldOrigin::Inherited(_)
    );
    let mut rows = vec![head];
    if inherited && !list.is_empty() {
        rows.push(button(
            "fixtures.local".to_owned(),
            String::new(),
            tr("fixtures-local"),
        ));
    }
    // Add and Remove all come first: the list below can be long.
    rows.push(row(
        "fixtures.add".to_owned(),
        tr("fixtures-add"),
        RowWidget::Choice(
            std::iter::once((String::new(), tr("fixtures-add-prompt")))
                .chain(
                    FixtureKind::ALL
                        .into_iter()
                        .filter(|k| k.fits(r.kind))
                        .map(FixtureKind::as_str)
                        .map(|k| (k.to_owned(), tr(&format!("fixture-kind-{k}")))),
                )
                .collect(),
        ),
        String::new(),
    ));
    if !list.is_empty() {
        rows.push(button(
            "fixtures.clear".to_owned(),
            String::new(),
            tr("fixtures-clear"),
        ));
    }
    for (i, f) in list.iter().enumerate() {
        rows.push(button(
            format!("fixtures.{i}.remove"),
            title(f, i),
            tr("fixtures-remove"),
        ));
        let at = |field: &str| format!("fixtures.{i}.{field}");
        match f {
            Fixture::Chuck { diameter, length } => {
                rows.push(number(
                    at("diameter"),
                    tr("fixture-diameter"),
                    Some(diameter.v),
                    unit,
                ));
                rows.push(number(
                    at("length"),
                    tr("fixture-length"),
                    Some(length.v),
                    unit,
                ));
            }
            Fixture::Tailstock {
                diameter,
                length,
                tip_diameter,
            } => {
                rows.push(number(
                    at("diameter"),
                    tr("fixture-diameter"),
                    Some(diameter.v),
                    unit,
                ));
                rows.push(number(
                    at("length"),
                    tr("fixture-length"),
                    Some(length.v),
                    unit,
                ));
                rows.push(number(
                    at("tip_diameter"),
                    tr("fixture-tip-diameter"),
                    tip_diameter.map(|t| t.v),
                    unit,
                ));
            }
            Fixture::Clamp { min, max, .. } => {
                for (what, p) in [("min", min), ("max", max)] {
                    for (a, name) in AXES.iter().enumerate() {
                        rows.push(number(
                            format!("fixtures.{i}.{what}.{a}"),
                            tr_args(&format!("fixture-{what}"), &[("axis", name)]),
                            Some(p[a].v),
                            unit,
                        ));
                    }
                }
            }
            Fixture::Vise {
                opens,
                width,
                height,
                thickness,
                depth,
                opening,
                ..
            } => {
                let ways = Opens::ALL.map(|o| {
                    let way = tr_args("fixture-opens-along", &[("axis", o)]);
                    (o.to_owned(), way)
                });
                rows.push(row(
                    at("opens"),
                    tr("fixture-opens"),
                    RowWidget::Choice(ways.into()),
                    opens.as_str().to_owned(),
                ));
                for (field, v) in [
                    ("opening", opening.as_ref()),
                    ("width", Some(width)),
                    ("height", Some(height)),
                    ("thickness", Some(thickness)),
                    ("depth", Some(depth)),
                ] {
                    let label = tr(&format!("fixture-{field}"));
                    rows.push(number(at(field), label, v.map(|v| v.v), unit));
                }
            }
        }
        // A chuck and a tailstock always turn with A.
        if r.kind.is_rotary() && !Fixture::needs_axis(f.kind()) {
            let on = f.turns();
            rows.push(super::check_row(at("turns"), tr("fixture-turns"), on, None));
        }
    }
    GroupVm {
        id: "setup-fixtures",
        label: tr("setup-fixtures"),
        rows,
    }
}

/// A new vise for the stock from `lo` to `hi`: it closes on the two sides
/// that are nearest to each other, with jaws as wide as those sides, and
/// holds the lower part of the stock.
fn new_vise(lo: [f64; 3], hi: [f64; 3], turns: bool) -> Fixture {
    let size = [0, 1, 2].map(|a| (hi[a] - lo[a]).max(0.1));
    let (opens, wide) = if size[0] < size[1] {
        (Opens::X, size[1])
    } else {
        (Opens::Y, size[0])
    };
    let (height, thickness, deepest) = JAW;
    Fixture::Vise {
        opens,
        width: rounded(wide.max(MIN_DEFAULT)),
        height: rounded(height),
        thickness: rounded(thickness),
        depth: rounded(deepest.min(size[2] * 0.5).max(0.1)),
        opening: None,
        turns,
    }
}

/// `mm` to a tenth.
fn rounded(mm: f64) -> Num {
    Num::float((mm * 10.0).round() / 10.0)
}

/// A new fixture of `kind` beside the stock of Setup `r`: sizes follow the
/// stock's, so it is visible and does not reach into the stock. A vise
/// stands on the table; a clamp turns with the part where there is an A
/// axis.
fn new_fixture(snap: &Snapshot, r: &ResolvedSetup, kind: &str) -> Option<Fixture> {
    let kind = FixtureKind::ALL.into_iter().find(|k| k.as_str() == kind)?;
    if !kind.fits(r.kind) {
        return None;
    }
    let b = snap.scenes.get(&r.id).and_then(|c| c.stock);
    let (lo, hi) = if r.kind == SetupKind::Sheet {
        // Its clamps are measured from the front left corner of the sheet,
        // on the top, wherever the work zero is (D19 §3.10).
        let [w, l, t] = (r.sheet.and_then(|s| s.mm())).unwrap_or([50.0, 50.0, 10.0]);
        ([0.0, 0.0, -t], [w, l, 0.0])
    } else {
        b.map_or(([0.0; 3], [50.0, 50.0, 10.0]), |b| {
            (b.min.map(f64::from), b.max.map(f64::from))
        })
    };
    if kind == FixtureKind::Vise {
        return Some(new_vise(lo, hi, !r.kind.is_rotary()));
    }
    if !r.kind.is_rotary() {
        // A block against the +Y side of the stock, as high as it and a
        // fifth of its length wide.
        let mid = 0.5 * (lo[0] + hi[0]);
        let w = ((hi[0] - lo[0]) * 0.1).max(MIN_DEFAULT * 0.5);
        return Some(Fixture::Clamp {
            min: [mid - w, hi[1], lo[2]].map(rounded),
            max: [mid + w, hi[1] + MIN_DEFAULT * 2.0, hi[2]].map(rounded),
            turns: true,
        });
    }
    let (x0, x1, radius) = b.map_or((0.0, 50.0, 25.0), |b| {
        let r = [b.min[1], b.max[1], b.min[2], b.max[2]]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        (f64::from(b.min[0]), f64::from(b.max[0]), f64::from(r))
    });
    let radius = radius.max(MIN_DEFAULT * 0.5);
    let round = rounded;
    Some(match kind {
        FixtureKind::Chuck => Fixture::Chuck {
            diameter: round(3.0 * radius),
            length: round(((x1 - x0) * 0.4).max(MIN_DEFAULT)),
        },
        FixtureKind::Tailstock => Fixture::Tailstock {
            diameter: round(radius),
            length: round(((x1 - x0) * 0.3).max(MIN_DEFAULT)),
            tip_diameter: None,
        },
        FixtureKind::Clamp => {
            // A block against the +Y side of the stock, a fifth of its
            // length wide, at A = 0.
            let mid = 0.5 * (x0 + x1);
            let w = ((x1 - x0) * 0.1).max(MIN_DEFAULT * 0.5);
            Fixture::Clamp {
                min: [round(mid - w), round(radius), round(-radius * 0.5)],
                max: [
                    round(mid + w),
                    round(radius + MIN_DEFAULT * 2.0),
                    round(radius * 0.5),
                ],
                turns: true,
            }
        }
        FixtureKind::Vise => return None,
    })
}

/// The edit of the `fixtures.…` row `key`, with `text` the entry (or the
/// option chosen). `length` reads the entry as a length in mm.
///
/// # Errors
///
/// A message for display under the row; the rules are those of the
/// project file.
pub(super) fn edit(
    snap: &Snapshot,
    r: &ResolvedSetup,
    key: &str,
    text: &str,
    length: &dyn Fn() -> Result<Num, String>,
) -> Result<Edit, String> {
    let rest = key.strip_prefix("fixtures.").ok_or(NO_FIELD)?;
    let mut list = r.fixtures.clone();
    match rest {
        // The same list, written to this Setup: replaces the inherited one.
        "local" => {}
        "clear" => list.clear(),
        "add" => list.push(new_fixture(snap, r, text).ok_or(NO_FIELD)?),
        _ => {
            let mut parts = rest.split('.');
            let i: usize = parts
                .next()
                .and_then(|i| i.parse().ok())
                .filter(|i| *i < list.len())
                .ok_or(NO_FIELD)?;
            let field = parts.next().ok_or(NO_FIELD)?;
            let axis = parts.next();
            if field == "remove" {
                list.remove(i);
            } else {
                if field == "turns" && !r.kind.is_rotary() {
                    return Err(NO_FIELD.to_owned());
                }
                change(&mut list[i], field, axis, text, length)?;
            }
        }
    }
    let mut t = Setup::new(&r.id, "");
    t.fixtures = Some(list.clone());
    // An empty list on a Setup with nothing to override is no field.
    let value = (!list.is_empty() || r.based_on.is_some())
        .then(|| setup_field_text(&t, "fixtures"))
        .flatten();
    Ok(Edit::set_setup_field(&r.id, "fixtures", value.as_deref()))
}

/// Sets `field` (and `axis` of a clamp corner) of `f`, with the checks the
/// project file reader makes.
fn change(
    f: &mut Fixture,
    field: &str,
    axis: Option<&str>,
    text: &str,
    length: &dyn Fn() -> Result<Num, String>,
) -> Result<(), String> {
    let positive = || -> Result<Num, String> {
        let v = length()?;
        if v.v > 0.0 {
            Ok(v)
        } else {
            Err(tr("setup-entry-positive"))
        }
    };
    match (f, field) {
        (Fixture::Chuck { diameter, .. } | Fixture::Tailstock { diameter, .. }, "diameter") => {
            *diameter = positive()?;
        }
        (Fixture::Chuck { length: l, .. } | Fixture::Tailstock { length: l, .. }, "length") => {
            *l = positive()?;
        }
        (Fixture::Tailstock { tip_diameter, .. }, "tip_diameter") => {
            // Empty is the plain cylinder; 0 is a point.
            *tip_diameter = if text.is_empty() {
                None
            } else {
                let v = length()?;
                if v.v < 0.0 {
                    return Err(tr("setup-entry-not-negative"));
                }
                Some(v)
            };
        }
        (Fixture::Vise { opens, .. }, "opens") => {
            *opens = Opens::parse(text).ok_or(NO_FIELD)?;
        }
        (Fixture::Vise { width, .. }, "width") => *width = positive()?,
        (Fixture::Vise { height, .. }, "height") => *height = positive()?,
        (Fixture::Vise { thickness, .. }, "thickness") => *thickness = positive()?,
        (Fixture::Vise { depth, .. }, "depth") => *depth = positive()?,
        (Fixture::Vise { opening, .. }, "opening") => {
            // Empty is as wide as the stock.
            *opening = if text.is_empty() {
                None
            } else {
                Some(positive()?)
            };
        }
        (Fixture::Clamp { turns, .. } | Fixture::Vise { turns, .. }, "turns") => {
            *turns = text == "true";
        }
        (Fixture::Clamp { min, max, .. }, "min" | "max") => {
            let a: usize = axis
                .and_then(|a| a.parse().ok())
                .filter(|a| *a < 3)
                .ok_or(NO_FIELD)?;
            let v = length()?;
            let (mut lo, mut hi) = (*min, *max);
            if field == "min" {
                lo[a] = v;
            } else {
                hi[a] = v;
            }
            if hi[a].v <= lo[a].v {
                return Err(tr("fixture-clamp-order"));
            }
            (*min, *max) = (lo, hi);
        }
        _ => return Err(NO_FIELD.to_owned()),
    }
    Ok(())
}
