// SPDX-License-Identifier: MIT OR Apache-2.0

//! Moving, turning and sizing artwork with the pointer (D19 §5.1).
//!
//! A [`Drag`] is a map of the plane with round numbers. The view shows the
//! artwork through it while the user drags; at the end the worker makes the
//! new places from the same map ([`dragged`]), so what the user saw is what
//! the project gets. The box round the artwork, which its anchor lies on,
//! comes from the engine.
//!
//! Nothing here knows of a camera: places are in the plane, in mm.

use super::edit::{num, turn_to};
use super::snap::{Catcher, Found};
use crate::plane::{Box2, Map2, P2};
use crate::session::Snapshot;
use crate::text::tr;
use crate::vm::entry::{EntryUnit, evaluate};
use crate::vm::inlay::plug_place;
use fluut_core::artwork::{Lying, at_of, box_after, turned};
use fluut_geom::{Affine, Vec3};
use fluut_model::FieldKind;
use fluut_model::project::{DisplayUnit, Placed, half_of};
use std::sync::Arc;

/// What a drag does to the plane.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Drag {
    Move {
        by: P2,
    },
    Turn {
        about: P2,
        /// Counter-clockwise.
        degrees: f64,
    },
    /// Larger or smaller along two axes that are turned by `frame` degrees,
    /// seen from `about`, which stays.
    Size {
        about: P2,
        frame: f64,
        by: [f64; 2],
    },
}

impl Drag {
    pub fn affine(&self) -> Affine {
        let shift = |p: P2| Affine::translation(Vec3::new(p[0], p[1], 0.0));
        let about = |o: P2, m: Affine| shift([-o[0], -o[1]]).then(&m).then(&shift(o));
        match *self {
            Drag::Move { by } => shift(by),
            Drag::Turn { about: o, degrees } => about(o, turned(degrees)),
            Drag::Size {
                about: o,
                frame,
                by,
            } => {
                let size = Affine::scale(by[0], by[1], 1.0);
                about(o, turned(-frame).then(&size).then(&turned(frame)))
            }
        }
    }

    /// Whether it leaves everything as it is.
    pub fn is_nothing(&self) -> bool {
        match *self {
            Drag::Move { by } => by == [0.0; 2],
            Drag::Turn { degrees, .. } => degrees.rem_euclid(360.0) == 0.0,
            Drag::Size { by, .. } => by == [1.0; 2],
        }
    }

    /// The same drag for places that count from `o`.
    #[must_use]
    pub fn from_origin(mut self, o: P2) -> Drag {
        match &mut self {
            Drag::Move { .. } => {}
            Drag::Turn { about, .. } | Drag::Size { about, .. } => {
                *about = [about[0] - o[0], about[1] - o[1]];
            }
        }
        self
    }
}

/// `v` to the nearest of `parts` parts of a millimetre, so that no bits of a
/// sum get into the project.
fn near(v: f64, parts: f64) -> f64 {
    (v * parts).round() / parts
}

/// How the turn `t` of an artwork lies in axes turned by `frame`: along them,
/// or across. `None` for one that is askew.
fn quarters(t: f64, frame: f64) -> Option<bool> {
    let d = (t - frame).rem_euclid(180.0);
    let is = |v: f64| (d - v).abs() < 1e-9;
    if is(0.0) || is(180.0) {
        Some(false)
    } else {
        is(90.0).then_some(true)
    }
}

/// The place `x` after `drag`, which counts from the front left corner of the
/// sheet. `l` is the artwork as it lay before `was`, and `sheet` the size of
/// the sheet.
///
/// # Errors
///
/// A message, when the artwork is askew to the axes that it is sized along.
pub fn dragged(
    x: &Placed,
    (l, was): (&Lying, &Affine),
    drag: &Drag,
    sheet: [f64; 2],
) -> Result<Placed, String> {
    let mut x = x.clone();
    match *drag {
        Drag::Move { by } => {
            for (at, by) in x.at.iter_mut().zip(by) {
                if by != 0.0 {
                    *at = num(near(at.v + by, 1e9));
                }
            }
            return Ok(x);
        }
        Drag::Turn { degrees, .. } => {
            let to = near(x.turn.v + degrees, 1e9);
            turn_to(&mut x, to);
        }
        Drag::Size { frame, by, .. } => {
            let across = match quarters(x.turn.v, frame) {
                Some(across) => across,
                None if by[0] == by[1] => false,
                None => return Err(tr("change-artwork-askew")),
            };
            for (i, v) in x.scale.iter_mut().enumerate() {
                let by = by[if across { 1 - i } else { i }];
                *v = num(v.v * by);
            }
        }
    }
    // Its box has another shape now, and its anchor is a place of the box.
    if let Some(b) = box_after(l, &was.then(&drag.affine())) {
        x.at = at_of(x.anchor, b, sheet).map(|v| num(near(v, 1e4)));
    }
    Ok(x)
}

/// A drag that has ended and whose edit the worker has not made yet.
#[derive(Clone, PartialEq, Debug)]
pub struct Landed {
    /// The number of the edit.
    pub edit: u64,
    pub sheet: String,
    pub ids: Vec<String>,
    /// From the front left corner of the sheet.
    pub drag: Drag,
}

/// What the drags in `landed` do to artwork `id`, from the corner of the
/// sheet.
pub fn landed_on(landed: &[Landed], sheet: &str, id: &str) -> Affine {
    let on = |l: &&Landed| l.sheet == sheet && l.ids.iter().any(|x| x == id);
    let all = landed.iter().filter(on);
    all.fold(Affine::identity(), |a, l| a.then(&l.drag.affine()))
}

/// The frame round the selected artwork, which the handles are on.
#[derive(Clone, PartialEq, Debug)]
pub struct Frame {
    pub ids: Vec<String>,
    pub centre: P2,
    /// Its axes, degrees: those of one artwork, or of the sheet for several.
    pub turn: f64,
    /// Along its axes, mm.
    pub size: [f64; 2],
    /// Width and height can change apart.
    pub free: bool,
    /// The box round the artwork along the axes of the sheet.
    pub outline: Box2,
}

impl Frame {
    /// The frame of the artwork `ids` on `sheet` after the drags in `landed`.
    /// Its places count from the front left corner of the sheet. Artwork that
    /// is hidden or has no curves is not in it; `None` when nothing is left.
    pub fn of(s: &Snapshot, sheet: &str, ids: &[&str], landed: &[Landed]) -> Option<Frame> {
        let setup = s.project.setup(sheet)?;
        let lying: &[Arc<Lying>] = s.lying.get(sheet)?;
        let mut on = Vec::new();
        for id in ids {
            // The outline of a plug is no artwork of the project.
            let plug = half_of(id).and_then(|(i, _)| s.project.inlay(i));
            let x = match plug {
                Some(i) => Some(plug_place(i)).filter(|_| i.plug.setup.as_deref() == Some(sheet)),
                None => setup.placed(id).filter(|x| !x.hidden).cloned(),
            };
            let l = lying.iter().find(|l| l.artwork == *id);
            if let (Some(x), Some(l)) = (x, l) {
                let map = landed_on(landed, sheet, id);
                let turns: f64 = (landed.iter())
                    .filter(|l| l.sheet == sheet && l.ids.iter().any(|x| x == id))
                    .map(|l| match l.drag {
                        Drag::Turn { degrees, .. } => degrees,
                        _ => 0.0,
                    })
                    .sum();
                if let Some(b) = box_after(l, &map) {
                    on.push((*id, near(x.turn.v + turns, 1e9), l, map, b));
                }
            }
        }
        let outline = (on.iter().map(|x| x.4)).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })?;
        let ids = on.iter().map(|x| x.0.to_owned()).collect();
        let middle = |b: Box2| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let size = |b: Box2| [b[2] - b[0], b[3] - b[1]];
        if let [(_, turn, l, map, _)] = &on[..] {
            // In its own axes, as the inspector counts width and height.
            let b = box_after(l, &map.then(&turned(-turn)))?;
            return Some(Frame {
                ids,
                centre: Map2::from(&turned(*turn)).apply(middle(b)),
                turn: *turn,
                size: size(b),
                free: true,
                outline,
            });
        }
        Some(Frame {
            ids,
            centre: middle(outline),
            turn: 0.0,
            size: size(outline),
            free: on.iter().all(|x| quarters(x.1, 0.0).is_some()),
            outline,
        })
    }

    /// The same frame, moved by `o`.
    #[must_use]
    pub fn moved(mut self, o: P2) -> Frame {
        self.centre = [self.centre[0] + o[0], self.centre[1] + o[1]];
        for (i, v) in self.outline.iter_mut().enumerate() {
            *v += o[i % 2];
        }
        self
    }

    /// The place `h` of it: -1 and 1 are its sides, 0 its middle.
    pub fn at(&self, h: [f64; 2]) -> P2 {
        let p = [0, 1].map(|i| h[i] * self.size[i] / 2.0);
        let q = Map2::from(&turned(self.turn)).apply(p);
        [self.centre[0] + q[0], self.centre[1] + q[1]]
    }
}

/// What the user holds.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Grip {
    /// The artwork itself.
    Move,
    Turn,
    /// A corner or a side of the frame: -1, 0 or 1 along each axis.
    Size([i8; 2]),
}

/// The grips on a frame that has a size along `axes`.
pub fn grips(f: &Frame) -> Vec<Grip> {
    let has = f.size.map(|v| v > SMALLEST);
    let mut out = vec![Grip::Turn];
    // A plug has the size of its pocket.
    if f.ids.iter().any(|id| half_of(id).is_some()) {
        return out;
    }
    if has[0] && has[1] {
        for (x, y) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
            out.push(Grip::Size([x, y]));
        }
    }
    if f.free && has[0] {
        out.extend([Grip::Size([-1, 0]), Grip::Size([1, 0])]);
    }
    if f.free && has[1] {
        out.extend([Grip::Size([0, -1]), Grip::Size([0, 1])]);
    }
    out
}

/// No artwork gets smaller than this by a drag, mm.
const SMALLEST: f64 = 0.01;
/// Steps of a turn, degrees: without Shift, and with it.
const TURN_STEP: f64 = 0.1;
const SHIFT_STEP: f64 = 15.0;

/// A number that can be typed while a drag runs.
#[derive(Clone, PartialEq, Debug)]
pub struct Field {
    /// The message with its name.
    pub label: &'static str,
    pub kind: FieldKind,
    /// The number as it is now, mm or degrees.
    pub value: f64,
    /// What the user typed; empty while the pointer gives the number.
    pub text: String,
    /// The text is not a number that will do.
    pub bad: bool,
}

/// A drag that runs.
#[derive(Clone, PartialEq, Debug)]
pub struct Dragging {
    pub grip: Grip,
    pub frame: Frame,
    /// Where it began.
    from: P2,
    /// The place of the artwork that catches at others.
    hold: P2,
    pub fields: Vec<Field>,
    /// The field that takes what is typed.
    pub at: usize,
    pub drag: Drag,
    /// What it has caught.
    pub found: Vec<Found>,
}

/// What the pointer does, and how.
#[derive(Debug)]
pub struct Pull<'a> {
    pub to: P2,
    pub shift: bool,
    /// The step of numbers that catch at nothing, mm.
    pub step: f64,
    pub units: DisplayUnit,
    /// `None` while nothing is to catch.
    pub catch: Option<&'a Catcher<'a>>,
}

/// `v` to a whole number of `step`.
fn stepped(v: f64, step: f64) -> f64 {
    near((v / step).round() * step, 1e9)
}

impl Dragging {
    /// A drag of `frame` by `grip`, from the pointer at `from`. `hold` is the
    /// place of the artwork that catches at others.
    pub fn new(grip: Grip, frame: Frame, from: P2, hold: P2) -> Dragging {
        let field = |label, kind| Field {
            label,
            kind,
            value: 0.0,
            text: String::new(),
            bad: false,
        };
        let length = |label| field(label, FieldKind::Length);
        let (wide, high) = (length("drag-width"), length("drag-height"));
        let fields = match grip {
            Grip::Move => vec![length("drag-x"), length("drag-y")],
            Grip::Turn => vec![field("drag-turn", FieldKind::Angle)],
            Grip::Size([_, 0]) => vec![wide],
            Grip::Size([0, _]) => vec![high],
            Grip::Size(_) => vec![wide, high],
        };
        Dragging {
            grip,
            frame,
            from,
            hold,
            fields,
            at: 0,
            drag: Drag::Move { by: [0.0; 2] },
            found: Vec::new(),
        }
    }

    /// The user typed `text`.
    pub fn write(&mut self, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if let Some(f) = self.fields.get_mut(self.at) {
            f.text.push_str(&text);
        }
    }

    pub fn rub_out(&mut self) {
        if let Some(f) = self.fields.get_mut(self.at) {
            f.text.pop();
        }
    }

    /// To the next field, or the one before.
    pub fn next_field(&mut self, back: bool) {
        let n = self.fields.len();
        self.at = (self.at + if back { n - 1 } else { 1 }) % n;
    }

    /// Whether a text is no number that will do.
    pub fn is_bad(&self) -> bool {
        self.fields.iter().any(|f| f.bad)
    }

    /// The typed number of field `i`.
    fn typed(&mut self, i: usize, units: DisplayUnit) -> Option<f64> {
        let size = matches!(self.grip, Grip::Size(_));
        let f = &mut self.fields[i];
        f.bad = false;
        if f.text.trim().is_empty() {
            return None;
        }
        let v = evaluate(&f.text, EntryUnit::of(f.kind, units), None).ok();
        let v = v.filter(|v| !size || *v >= SMALLEST);
        f.bad = v.is_none();
        v
    }

    /// Follows the pointer, and what is typed.
    pub fn update(&mut self, p: &Pull<'_>) {
        self.found.clear();
        let by = [p.to[0] - self.from[0], p.to[1] - self.from[1]];
        let typed: Vec<Option<f64>> = (0..self.fields.len())
            .map(|i| self.typed(i, p.units))
            .collect();
        match self.grip {
            Grip::Move => self.pull_move(by, &typed, p),
            Grip::Turn => {
                let v = typed[0].unwrap_or_else(|| self.angle(p));
                self.fields[0].value = v;
                self.drag = Drag::Turn {
                    about: self.frame.centre,
                    degrees: v,
                };
            }
            Grip::Size(h) => self.pull_size(h, by, &typed, p),
        }
    }

    fn angle(&self, p: &Pull<'_>) -> f64 {
        let o = self.frame.centre;
        let of = |q: P2| libm::atan2(q[1] - o[1], q[0] - o[0]).to_degrees();
        let free = of(p.to) - of(self.from);
        let v = if p.shift {
            // The artwork lies at a whole step then, not only the turn.
            let to = ((self.frame.turn + free) / SHIFT_STEP).round() * SHIFT_STEP;
            to - self.frame.turn
        } else {
            (free / TURN_STEP).round() * TURN_STEP
        };
        let v = v.rem_euclid(360.0);
        near(if v > 180.0 { v - 360.0 } else { v }, 1e9)
    }

    fn pull_move(&mut self, mut by: P2, typed: &[Option<f64>], p: &Pull<'_>) {
        // With Shift it goes along one axis only.
        let mut free = [true; 2];
        if p.shift {
            let i = usize::from(by[0].abs() >= by[1].abs());
            free[i] = false;
            by[i] = 0.0;
        }
        let mut caught = [false; 2];
        if let Some(c) = p.catch {
            let whole = free == [true; 2] && typed.iter().all(Option::is_none);
            let hold = [self.hold[0] + by[0], self.hold[1] + by[1]];
            if let Some(f) = c.point(hold).filter(|_| whole) {
                by = [0, 1].map(|i| f.at[i] - self.hold[i]);
                caught = [true; 2];
                self.found.push(f);
            } else {
                let b = self.frame.outline;
                let on = [b[0] + by[0], b[1] + by[1], b[2] + by[0], b[3] + by[1]];
                for i in 0..2 {
                    if free[i]
                        && typed[i].is_none()
                        && let Some((d, f)) = c.along(i, on)
                    {
                        by[i] += d;
                        caught[i] = true;
                        self.found.push(f);
                    }
                }
            }
        }
        for i in 0..2 {
            by[i] = match typed[i] {
                Some(v) => v,
                None if caught[i] => near(by[i], 1e6),
                None => stepped(by[i], p.step),
            };
            self.fields[i].value = by[i];
        }
        self.drag = Drag::Move { by };
    }

    fn pull_size(&mut self, h: [i8; 2], by: P2, typed: &[Option<f64>], p: &Pull<'_>) {
        let f = &self.frame;
        let h = h.map(f64::from);
        let corner = h[0] != 0.0 && h[1] != 0.0;
        // Both sizes have one factor.
        let both = corner && typed.iter().all(Option::is_some) && f.free;
        let equal = !both && (p.shift || !f.free);
        let about = f.at([-h[0], -h[1]]);
        let start = f.at(h);
        let own = Map2::from(&turned(-f.turn));
        // The new size along the axes of the frame, for the handle at `q`.
        let size_at = |q: P2| {
            let d = own.apply([q[0] - about[0], q[1] - about[1]]);
            [0, 1].map(|i| {
                if h[i] == 0.0 {
                    f.size[i]
                } else {
                    (d[i] * h[i]).max(SMALLEST)
                }
            })
        };
        let factor = |new: [f64; 2]| {
            let on = |i: usize| if h[i] == 0.0 { 0.0 } else { f.size[i] };
            (new[0] * on(0) + new[1] * on(1)) / (on(0) * on(0) + on(1) * on(1))
        };
        let mut q = [start[0] + by[0], start[1] + by[1]];
        let mut new = size_at(q);
        let mut caught = [false; 2];
        let mut found = Vec::new();
        let straight = quarters(f.turn, 0.0);
        if let Some(c) = p.catch.filter(|_| typed.iter().all(Option::is_none)) {
            if equal {
                // The handle goes along the line from the corner that stays.
                let k = factor(new);
                q = [0, 1].map(|i| about[i] + k * (start[i] - about[i]));
                let one = (0..2).filter_map(|i| {
                    let reach = start[i] - about[i];
                    let side = straight.is_some() && reach.abs() > SMALLEST;
                    let (d, f) = c.side(i, q).filter(|_| side)?;
                    Some((d.abs(), (q[i] + d - about[i]) / reach, f))
                });
                let one = one.filter(|x| x.1 > 0.0).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, k, f)) = one {
                    new = [0, 1].map(|i| k * self.frame.size[i]);
                    caught = [true; 2];
                    found.push(f);
                }
            } else if let Some(x) = c.point(q).filter(|_| corner) {
                new = size_at(x.at);
                caught = [true; 2];
                found.push(x);
            } else if let Some(across) = straight {
                for i in 0..2 {
                    // The axis of the frame that lies along axis `i`.
                    let k = if across { 1 - i } else { i };
                    if h[k] != 0.0
                        && let Some((d, f)) = c.side(i, q)
                    {
                        q[i] += d;
                        caught[k] = true;
                        found.push(f);
                    }
                }
                new = size_at(q);
            }
        }
        let f = &self.frame;
        let step = |i: usize, v: f64| {
            if caught[i] || h[i] == 0.0 {
                v
            } else {
                stepped(v, p.step).max(p.step.min(f.size[i]).max(SMALLEST))
            }
        };
        let mut k = [0, 1].map(|i| {
            let to = step(i, new[i]);
            if f.size[i] > SMALLEST {
                to / f.size[i]
            } else {
                1.0
            }
        });
        // The axis of each field.
        let axes: &[usize] = match (h[0] != 0.0, h[1] != 0.0) {
            (true, true) => &[0, 1],
            (true, false) => &[0],
            _ => &[1],
        };
        if equal {
            let named = (axes.iter().zip(typed)).find_map(|(i, v)| Some((*i, (*v)?)));
            let i = usize::from(axes[0] == 1 || (corner && f.size[1] > f.size[0]));
            let one = match named {
                Some((i, v)) => v / f.size[i],
                None if caught[0] => factor(new),
                None => step(i, factor(new) * f.size[i]) / f.size[i],
            };
            k = [one; 2];
        } else {
            for (i, v) in axes.iter().zip(typed) {
                if let Some(v) = v {
                    k[*i] = v / f.size[*i];
                }
            }
        }
        let drag = Drag::Size {
            about,
            frame: f.turn,
            by: k,
        };
        let sizes = f.size;
        for (field, i) in self.fields.iter_mut().zip(axes) {
            field.value = k[*i] * sizes[*i];
        }
        self.drag = drag;
        self.found = found;
    }
}

#[cfg(test)]
mod tests;
