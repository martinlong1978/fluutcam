// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where the parts of an assembly are (design D04 §4, #190).
//!
//! Every body belongs to a shape representation, which is a space with its own
//! zero. A part is put into an assembly by a relation between the space of the
//! part and that of the assembly, with an axis placement in each: the two are
//! the same place. The relation is a `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION`
//! for a `NEXT_ASSEMBLY_USAGE_OCCURRENCE`, or a `MAPPED_ITEM`. A space that is
//! in no other is the model's own. A part that is used more than once has more
//! than one place, and a place that cannot be read is an error, never a guess.

use super::{Mapper, R, reference};
use crate::parse::{Param, RawModel};
use crate::schema::{part, parts, units};
use fluut_geom::{Frame, Point3, Vec3};
use std::collections::{BTreeMap, BTreeSet};

/// Most places of one part.
const MOST: usize = 4096;
/// Deepest nesting of assemblies.
const DEEPEST: usize = 64;

/// A rigid motion, as the frame that the world frame goes to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Place {
    frame: Frame,
    /// A length in it is from a context without a unit (#191).
    pub(super) no_unit: bool,
}

impl Place {
    fn none() -> Place {
        Place::at(Frame::world_xy())
    }

    fn at(frame: Frame) -> Place {
        Place {
            frame,
            no_unit: false,
        }
    }

    /// The motion that takes `from` to `to`.
    fn between(from: &Frame, to: &Frame) -> Option<Place> {
        let turn = |v: Vec3| {
            let l = Vec3::new(
                v.dot(from.x.get()),
                v.dot(from.y().get()),
                v.dot(from.z.get()),
            );
            to.vec_to_world(l)
        };
        Frame::new(
            to.to_world(from.to_local(Point3::ORIGIN)),
            turn(Vec3::new(0.0, 0.0, 1.0)),
            turn(Vec3::new(1.0, 0.0, 0.0)),
        )
        .map(Place::at)
    }

    pub(super) fn point(&self, p: Point3) -> Point3 {
        self.frame.to_world(p)
    }

    pub(super) fn vec(&self, v: Vec3) -> Vec3 {
        self.frame.vec_to_world(v)
    }

    pub(super) fn frame(&self, f: &Frame) -> Option<Frame> {
        Frame::new(
            self.point(f.origin),
            self.vec(f.z.get()),
            self.vec(f.x.get()),
        )
    }

    fn then(&self, next: &Place) -> Option<Place> {
        Some(Place {
            frame: next.frame(&self.frame)?,
            no_unit: self.no_unit || next.no_unit,
        })
    }

    /// The same to within rounding.
    fn same(&self, o: &Place) -> bool {
        self.frame.origin.distance(o.frame.origin) < 1e-6
            && (self.frame.z.get() - o.frame.z.get()).length() < 1e-9
            && (self.frame.x.get() - o.frame.x.get()).length() < 1e-9
    }

    /// `None` for no motion at all, so that nothing is rounded for it.
    pub(super) fn moves(self) -> Option<Place> {
        (!self.same(&Place::none())).then_some(self)
    }
}

/// A shape representation: the items in it and its context.
struct Rep {
    items: BTreeSet<u64>,
    ctx: u64,
}

/// A use of a space in another one.
type Use = Result<(u64, Place), String>;

/// The spaces of a file, each known by one of its representations.
pub(super) struct Assembly<'a> {
    m: &'a RawModel,
    reps: BTreeMap<u64, Rep>,
    /// Representation → another one of the same space, or itself.
    same: BTreeMap<u64, u64>,
    uses: BTreeMap<u64, Vec<Use>>,
    /// The spaces that list each item.
    spaces: BTreeMap<u64, BTreeSet<u64>>,
}

/// `REPRESENTATION_RELATIONSHIP` in any of its forms: the two representations
/// and the transformation.
fn relation(m: &RawModel, id: u64) -> Option<(u64, u64, Option<u64>)> {
    let e = m.get(id)?;
    let all = parts(m, e);
    if !all.iter().any(|(n, _)| {
        matches!(
            *n,
            "REPRESENTATION_RELATIONSHIP"
                | "SHAPE_REPRESENTATION_RELATIONSHIP"
                | "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION"
        )
    }) {
        return None;
    }
    let (a, b) = all.iter().find_map(|(_, p)| match p {
        [_, _, Param::Ref(a), Param::Ref(b), ..] => Some((*a, *b)),
        _ => None,
    })?;
    let with = part(m, e, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION");
    let t = with.map(|p| match p.last() {
        Some(Param::Ref(t)) => *t,
        // Not a reference: an entity that is not there.
        _ => 0,
    });
    Some((a, b, t))
}

impl<'a> Assembly<'a> {
    pub(super) fn new(m: &'a RawModel) -> Assembly<'a> {
        let mut a = Assembly {
            m,
            reps: BTreeMap::new(),
            same: BTreeMap::new(),
            uses: BTreeMap::new(),
            spaces: BTreeMap::new(),
        };
        a.read_reps();
        a.read_relations();
        a.read_mapped();
        a.read_unplaced();
        a
    }

    /// Every entity with a part called `name`, and its params.
    fn all(&self, name: &str) -> Vec<(u64, &'a [Param])> {
        let m = self.m;
        (m.index.iter())
            .filter_map(|(&id, &i)| Some((id, part(m, &m.entities[i as usize], name)?)))
            .collect()
    }

    fn read_reps(&mut self) {
        let m = self.m;
        for (&id, &i) in &m.index {
            let all = parts(m, &m.entities[i as usize]);
            let shape = all.iter().any(|(n, _)| {
                n.ends_with("SHAPE_REPRESENTATION") || *n == "SHAPE_REPRESENTATION_WITH_PARAMETERS"
            });
            if !shape {
                continue;
            }
            for (_, p) in all {
                if let [_, Param::List(items), Param::Ref(ctx), ..] = p {
                    let items = items.iter().filter_map(|p| match p {
                        Param::Ref(r) => Some(*r),
                        _ => None,
                    });
                    let rep = Rep {
                        items: items.collect(),
                        ctx: *ctx,
                    };
                    self.reps.insert(id, rep);
                    self.same.insert(id, id);
                }
            }
        }
    }

    /// The representation that stands for the space of `rep`.
    fn space(&self, mut rep: u64) -> Option<u64> {
        loop {
            let up = *self.same.get(&rep)?;
            if up == rep {
                return Some(rep);
            }
            rep = up;
        }
    }

    /// The spaces of the product definition `pd`.
    fn spaces_of(&self, pd: u64, shapes: &BTreeMap<u64, Vec<u64>>) -> BTreeSet<u64> {
        (shapes.get(&pd).into_iter().flatten())
            .filter_map(|&r| self.space(r))
            .collect()
    }

    /// Product definition → its representations.
    fn shapes(&self) -> BTreeMap<u64, Vec<u64>> {
        let mut out: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for (_, p) in self.all("SHAPE_DEFINITION_REPRESENTATION") {
            if let [Param::Ref(d), Param::Ref(rep), ..] = p
                && let Some(of) = self.definition(*d)
            {
                out.entry(of).or_default().push(*rep);
            }
        }
        out
    }

    /// What the `PRODUCT_DEFINITION_SHAPE` `id` is the shape of.
    fn definition(&self, id: u64) -> Option<u64> {
        match part(self.m, self.m.get(id)?, "PRODUCT_DEFINITION_SHAPE")
            .or_else(|| part(self.m, self.m.get(id)?, "PROPERTY_DEFINITION"))?
        {
            [_, _, Param::Ref(of), ..] => Some(*of),
            _ => None,
        }
    }

    /// The assembly and the part of the `NEXT_ASSEMBLY_USAGE_OCCURRENCE` `id`.
    fn occurrence(&self, id: u64) -> Option<(u64, u64)> {
        let e = self.m.get(id)?;
        part(self.m, e, "NEXT_ASSEMBLY_USAGE_OCCURRENCE")?;
        parts(self.m, e).into_iter().find_map(|(_, p)| match p {
            [_, _, _, Param::Ref(whole), Param::Ref(part), ..] => Some((*whole, *part)),
            _ => None,
        })
    }

    fn read_relations(&mut self) {
        let m = self.m;
        // The relations that place a part, with the use they are for.
        let mut placed: BTreeMap<u64, Option<(u64, u64)>> = BTreeMap::new();
        for (_, p) in self.all("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") {
            if let [Param::Ref(rel), Param::Ref(shape), ..] = p {
                let of = self.definition(*shape).and_then(|d| self.occurrence(d));
                placed.insert(*rel, of);
            }
        }
        let mut moved = Vec::new();
        for &id in m.index.keys() {
            let Some((a, b, t)) = relation(m, id) else {
                continue;
            };
            let of = placed.get(&id).copied().flatten();
            if t.is_some() || of.is_some() {
                moved.push((id, a, b, t, of));
            } else if let (Some(a), Some(b)) = (self.space(a), self.space(b)) {
                // Two representations of one space.
                self.same.insert(a, b);
            }
        }
        for (&id, rep) in &self.reps {
            let Some(s) = self.space(id) else { continue };
            for &i in &rep.items {
                self.spaces.entry(i).or_default().insert(s);
            }
        }
        let shapes = self.shapes();
        for (id, a, b, t, of) in moved {
            let (Some(sa), Some(sb)) = (self.space(a), self.space(b)) else {
                // Not of shapes, or the use has no place: see `read_unplaced`.
                continue;
            };
            let (whole, part) = match of {
                Some((w, p)) => (self.spaces_of(w, &shapes), self.spaces_of(p, &shapes)),
                None => Default::default(),
            };
            // The first is the part, unless the product structure says that it
            // is the second.
            let fits = |p: u64, w: u64| u8::from(part.contains(&p)) + u8::from(whole.contains(&w));
            let first = fits(sa, sb) >= fits(sb, sa);
            let (p, w) = if first { (sa, sb) } else { (sb, sa) };
            let place = match t {
                None => Ok(Place::none()),
                Some(t) => self.item_defined(t, [a, b], first),
            };
            let place = place.map_err(|why| format!("its placement #{id} in an assembly: {why}"));
            self.uses.entry(p).or_default().push(place.map(|x| (w, x)));
        }
    }

    /// The motion of the `ITEM_DEFINED_TRANSFORMATION` `t` of a relation of
    /// `reps`, the first of which is the part if `first`.
    fn item_defined(&self, t: u64, reps: [u64; 2], first: bool) -> Result<Place, String> {
        let e = self.m.get(t).ok_or("it is not in the file")?;
        let Some([_, _, Param::Ref(i), Param::Ref(j), ..]) =
            part(self.m, e, "ITEM_DEFINED_TRANSFORMATION")
        else {
            let kind = parts(self.m, e).first().map_or("", |p| p.0);
            return Err(format!("{kind} is not supported"));
        };
        // The first item is in the first representation, unless the lists of
        // items say that it is the other way round.
        let has = |rep: u64, item: u64| {
            let of = self.spaces.get(&item).zip(self.space(rep));
            u8::from(of.is_some_and(|(all, s)| all.contains(&s)))
        };
        let [a, b] = reps;
        let straight = has(a, *i) + has(b, *j) >= has(a, *j) + has(b, *i);
        let (in_a, in_b) = if straight { (*i, *j) } else { (*j, *i) };
        let (fa, fb) = (self.frame(a, in_a)?, self.frame(b, in_b)?);
        let (from, to) = if first { (fa, fb) } else { (fb, fa) };
        self.between([a, b], &from, &to)
    }

    /// The motion between two axis placements of `reps`.
    fn between(&self, reps: [u64; 2], from: &Frame, to: &Frame) -> Result<Place, String> {
        let p = Place::between(from, to).ok_or("its axes make no frame")?;
        let no_unit = |r: u64| {
            let ctx = self.reps.get(&r).map_or(0, |r| r.ctx);
            units(self.m, ctx).assumed
        };
        Ok(Place {
            no_unit: reps.into_iter().any(no_unit),
            ..p
        })
    }

    /// The axis placement `id` in the unit of `rep`.
    fn frame(&self, rep: u64, id: u64) -> Result<Frame, String> {
        let ctx = self.reps.get(&rep).map_or(0, |r| r.ctx);
        let f: R<Frame> = Mapper::new(self.m, units(self.m, ctx)).frame(id);
        f.map_err(|e| format!("#{}: {}", e.id, e.msg))
    }

    fn read_mapped(&mut self) {
        let mut found = Vec::new();
        for (&whole, r) in &self.reps {
            for &item in &r.items {
                let Some(e) = self.m.get(item) else { continue };
                // The complex form has the map and the target in this part too.
                let p = match part(self.m, e, "MAPPED_ITEM") {
                    Some([_, map @ Param::Ref(_), to] | [map @ Param::Ref(_), to]) => [map, to],
                    _ => continue,
                };
                let Some((origin, rep)) = self.mapped(p[0]) else {
                    continue;
                };
                let (Some(part), Some(w)) = (self.space(rep), self.space(whole)) else {
                    continue;
                };
                let place = reference(item, Some(p[1]))
                    .map_err(|e| e.msg)
                    .and_then(|to| Ok((self.frame(rep, origin)?, self.frame(whole, to)?)))
                    .and_then(|(from, to)| self.between([rep, whole], &from, &to))
                    .map_err(|why| format!("its placement #{item} in an assembly: {why}"));
                found.push((part, place.map(|x| (w, x))));
            }
        }
        for (part, u) in found {
            self.uses.entry(part).or_default().push(u);
        }
    }

    /// The origin and the representation of a `REPRESENTATION_MAP`.
    fn mapped(&self, map: &Param) -> Option<(u64, u64)> {
        let Param::Ref(id) = map else { return None };
        match part(self.m, self.m.get(*id)?, "REPRESENTATION_MAP")? {
            [Param::Ref(origin), Param::Ref(rep)] => Some((*origin, *rep)),
            _ => None,
        }
    }

    /// Parts that the product structure puts into an assembly, and no relation
    /// says where.
    fn read_unplaced(&mut self) {
        let shapes = self.shapes();
        let mut said: BTreeSet<u64> = BTreeSet::new();
        for (_, p) in self.all("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") {
            if let [Param::Ref(rel), Param::Ref(shape), ..] = p
                && let Some((a, b, _)) = relation(self.m, *rel)
                && self.space(a).is_some()
                && self.space(b).is_some()
            {
                said.extend(self.definition(*shape));
            }
        }
        for (id, _) in self.all("NEXT_ASSEMBLY_USAGE_OCCURRENCE") {
            let Some((whole, part)) = self.occurrence(id) else {
                continue;
            };
            if said.contains(&id) {
                continue;
            }
            let (w, p) = (
                self.spaces_of(whole, &shapes),
                self.spaces_of(part, &shapes),
            );
            for s in p {
                let uses = self.uses.entry(s).or_default();
                let mapped = uses.iter().flatten().any(|(to, _)| w.contains(to));
                if !mapped && !w.contains(&s) {
                    uses.push(Err(format!(
                        "the file does not say where its use #{id} in an assembly is"
                    )));
                }
            }
        }
    }

    /// The names of the parts that an assembly uses and that have no shape in
    /// the file, nor parts of their own (#206): each once, in the order of
    /// the file.
    pub(super) fn parts_elsewhere(&self) -> Vec<String> {
        let uses: Vec<(u64, u64)> = (self.all("NEXT_ASSEMBLY_USAGE_OCCURRENCE").iter())
            .filter_map(|&(id, _)| self.occurrence(id))
            .collect();
        let wholes: BTreeSet<u64> = uses.iter().map(|u| u.0).collect();
        let shapes = self.shapes();
        // An axis placement alone says where a part is, not what it is.
        let shape = |item: &u64| {
            let e = self.m.get(*item);
            e.is_none_or(|e| part(self.m, e, "AXIS2_PLACEMENT_3D").is_none())
        };
        let has_shape = |pd: u64| {
            let of = self.spaces_of(pd, &shapes);
            (self.reps.iter()).any(|(&id, rep)| {
                self.space(id).is_some_and(|s| of.contains(&s)) && rep.items.iter().any(shape)
            })
        };
        let mut said = BTreeSet::new();
        (uses.iter().map(|u| u.1))
            .filter(|&p| said.insert(p) && !wholes.contains(&p) && !has_shape(p))
            .map(|p| self.product_name(p).unwrap_or_else(|| format!("#{p}")))
            .collect()
    }

    /// The name of the product of product definition `pd`, or else its id.
    fn product_name(&self, pd: u64) -> Option<String> {
        // Definition → formation → product, by their third parameter.
        let third = |id: u64| {
            parts(self.m, self.m.get(id)?)
                .into_iter()
                .find_map(|(_, p)| match p {
                    [_, _, Param::Ref(of), ..] => Some(*of),
                    _ => None,
                })
        };
        let product = self.m.get(third(third(pd)?)?)?;
        let [Param::Str(id), Param::Str(name), ..] = part(self.m, product, "PRODUCT")? else {
            return None;
        };
        let name = [name, id].into_iter().find(|n| !n.trim().is_empty())?;
        Some(name.trim().to_owned())
    }

    /// Every place where `body` is.
    ///
    /// # Errors
    /// Why one of them is not known.
    pub(super) fn places(&self, body: u64) -> Result<Vec<Place>, String> {
        let mut out: Vec<Place> = Vec::new();
        for &s in self.spaces.get(&body).into_iter().flatten() {
            for p in self.of_space(s, &mut Vec::new())? {
                // One use can be in the file in both ways.
                if !out.iter().any(|o| o.same(&p)) {
                    out.push(p);
                }
            }
        }
        if out.is_empty() {
            out.push(Place::none());
        }
        Ok(out)
    }

    fn of_space(&self, s: u64, below: &mut Vec<u64>) -> Result<Vec<Place>, String> {
        let Some(uses) = self.uses.get(&s).filter(|u| !u.is_empty()) else {
            return Ok(vec![Place::none()]);
        };
        if below.contains(&s) || below.len() >= DEEPEST {
            return Err("its assembly is a part of itself, or nested too deep".into());
        }
        below.push(s);
        let mut out = Vec::new();
        for u in uses {
            let (whole, place) = u.as_ref().map_err(Clone::clone)?;
            for up in self.of_space(*whole, below)? {
                let p = place.then(&up).ok_or("its axes make no frame")?;
                out.push(p);
                if out.len() > MOST {
                    return Err(format!("it is used more than {MOST} times"));
                }
            }
        }
        below.pop();
        Ok(out)
    }
}
