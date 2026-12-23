// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::mesh::to_breps;
use crate::synth::{self, Tri, arc, cuboid, extrude, filleted, moved, sphere};

/// The one body of the triangles.
fn body(t: &[Tri]) -> BrepBody {
    let mut b = to_breps(&synth::mesh(t));
    assert_eq!(b.len(), 1);
    b.remove(0)
}

fn regions(t: &[Tri]) -> Regions {
    body(t).regions
}

/// Triangles of each region and whether it is flat, largest first.
fn sizes(r: &Regions) -> Vec<(usize, bool)> {
    let mut v: Vec<_> = (0..r.len() as u32)
        .map(|i| (r.faces(i).len(), r.is_flat(i)))
        .collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v
}

#[test]
fn a_pocket_has_its_floor_and_four_walls() {
    let b = body(&synth::pocket_block());
    assert!(b.shells[0].closed);
    // Six sides, the top a frame of eight cells, and the pocket.
    assert_eq!(
        sizes(&b.regions),
        [
            (18, true),
            (16, true),
            (6, true),
            (6, true),
            (6, true),
            (6, true),
            (2, true),
            (2, true),
            (2, true),
            (2, true),
            (2, true)
        ]
    );
}

/// The triangles turned about a slanted axis, so that no coordinate is
/// round.
fn tilted(t: &[Tri]) -> Vec<Tri> {
    let (s, c) = libm::sincos(0.7);
    let (s2, c2) = libm::sincos(0.4);
    let go = |p: Point3| {
        let (x, y) = (c * p.x() - s * p.y(), s * p.x() + c * p.y());
        Point3::new(x, c2 * y - s2 * p.z(), s2 * y + c2 * p.z())
    };
    t.iter().map(|x| x.map(go)).collect()
}

/// Cuts every triangle in four.
fn finer(t: &[Tri]) -> Vec<Tri> {
    t.iter()
        .flat_map(|&[a, b, c]| {
            let (x, y, z) = (a.lerp(b, 0.5), b.lerp(c, 0.5), c.lerp(a, 0.5));
            [[a, x, z], [x, b, y], [z, y, c], [x, y, z]]
        })
        .collect()
}

#[test]
fn a_block_has_its_six_flats() {
    let t = cuboid([0.0; 3], [40.0, 30.0, 20.0]);
    for (t, n) in [
        (t.clone(), 2),
        (finer(&finer(&t)), 32),
        (tilted(&finer(&t)), 8),
    ] {
        let r = regions(&t);
        assert_eq!(sizes(&r), vec![(n, true); 6]);
        // Every face is in the region that lists it.
        for i in 0..r.len() as u32 {
            assert!(r.faces(i).iter().all(|&f| r.of(f) == i));
            assert!(r.faces(i).is_sorted());
            assert_eq!(r.find(r.id(i)), Some(i));
        }
    }
}

#[test]
fn a_fillet_is_apart_from_the_flats_it_blends_into() {
    // Coarse, usual and fine meshes of a fillet.
    for (r, n) in [(4.0, 4), (4.0, 9), (4.0, 45), (0.5, 6), (10.0, 18)] {
        let t = extrude(&filleted(60.0, 40.0, r, n), 50.0);
        for t in [t.clone(), tilted(&t)] {
            let g = regions(&t);
            assert_eq!(g.len(), 7, "R {r} in {n}: {:?}", sizes(&g));
            let round: Vec<u32> = (0..7).filter(|&i| !g.is_flat(i)).collect();
            assert_eq!(round.len(), 1);
            assert_eq!(g.faces(round[0]).len(), 2 * n);
        }
    }
}

#[test]
fn a_slot_has_two_flats_between_its_round_ends() {
    let mut p = arc([30.0, 0.0], 5.0, -90.0, 90.0, 18);
    p.extend(arc([0.0, 0.0], 5.0, 90.0, 270.0, 18));
    let g = regions(&extrude(&p, 10.0));
    assert_eq!(
        sizes(&g),
        [
            (36, true),
            (36, true),
            (36, false),
            (36, false),
            (2, true),
            (2, true)
        ]
    );
}

#[test]
fn a_round_wall_is_one_region_from_fifteen_facets_up() {
    for n in [15, 16, 18, 24, 36, 72, 360] {
        let mut p = arc([0.0, 0.0], 8.0, 0.0, 360.0, n);
        p.pop();
        for t in [extrude(&p, 12.0), tilted(&extrude(&p, 12.0))] {
            let g = regions(&t);
            assert_eq!(g.len(), 3, "{n} facets: {:?}", sizes(&g));
            assert_eq!(sizes(&g)[0], (2 * n, false));
        }
    }
    // A hexagonal bar has six flats and two ends.
    let mut hex = arc([0.0, 0.0], 8.0, 0.0, 360.0, 6);
    hex.pop();
    assert_eq!(regions(&extrude(&hex, 12.0)).len(), 8);
}

#[test]
fn a_smooth_body_is_one_region() {
    for n in [16, 36, 90, 200] {
        let g = regions(&sphere(10.0, n));
        assert_eq!(g.len(), 1, "{n}");
        assert!(!g.is_flat(0));
        if n < 90 {
            continue; // too coarse at its ends to be smooth
        }
        // Stretched, so that the facets differ in size.
        let egg: Vec<Tri> = sphere(10.0, n)
            .iter()
            .map(|t| t.map(|p| Point3::new(4.0 * p.x(), 1.5 * p.y(), 0.8 * p.z())))
            .collect();
        assert_eq!(regions(&tilted(&egg)).len(), 1, "{n}");
    }
    // A bump: a height field on a grid, flat nowhere but at its top.
    let z = |i: i32, j: i32| 20.0 - 0.02 * f64::from(i * i + j * j);
    let p = |i: i32, j: i32| Point3::new(f64::from(i), f64::from(j), z(i, j));
    let mut t = Vec::new();
    for i in -15..15 {
        for j in -15..15 {
            t.push([p(i, j), p(i + 1, j), p(i + 1, j + 1)]);
            t.push([p(i, j), p(i + 1, j + 1), p(i, j + 1)]);
        }
    }
    assert_eq!(regions(&t).len(), 1);
}

/// A body of revolution about Z: `profile` in radius and Z from the bottom
/// up, `n` facets round, with flat ends.
fn turned(profile: &[[f64; 2]], n: usize) -> Vec<Tri> {
    let at = |k: usize, i: usize| {
        let a = arc([0.0, 0.0], profile[k][0], 0.0, 360.0, n)[i % n];
        Point3::new(a[0], a[1], profile[k][1])
    };
    let mut t = Vec::new();
    let last = profile.len() - 1;
    for k in 0..last {
        for i in 0..n {
            let (a, b) = (at(k, i), at(k, i + 1));
            let (c, d) = (at(k + 1, i + 1), at(k + 1, i));
            t.extend([[a, b, c], [a, c, d]]);
        }
    }
    for i in 1..n - 1 {
        t.push([at(0, 0), at(0, i + 1), at(0, i)]);
        t.push([at(last, 0), at(last, i), at(last, i + 1)]);
    }
    t
}

#[test]
fn a_flat_cap_at_a_pole_belongs_to_its_ball() {
    // As OpenSCAD meshes a ball: no point at the poles, a small polygon.
    for n in [12, 36, 90] {
        let half = 90.0 / f64::from(n);
        let p = arc([0.0, 0.0], 10.0, -90.0 + half, 90.0 - half, n as usize - 1);
        let g = regions(&turned(&p, 2 * n as usize));
        assert_eq!(g.len(), 1, "{n}: {:?}", sizes(&g));
    }
}

#[test]
fn a_low_band_between_fine_blends_does_not_fall_into_facets() {
    for band in [0.05, 0.2, 1.0, 5.0, 40.0] {
        let mut p = arc([19.8, 0.2], 0.2, -90.0, 0.0, 12);
        p.extend(arc([19.8, 0.2 + band], 0.2, 0.0, 90.0, 12));
        let g = regions(&turned(&p, 36));
        // The two ends, and the band with its blends.
        assert_eq!(g.len(), 3, "{band}: {:?}", sizes(&g));
    }
}

#[test]
fn blends_that_meet_without_a_crease_are_one_region() {
    // A round bar with a rounded end: the limit the module states.
    let mut p = vec![[10.0, 0.0], [10.0, 20.0]];
    p.extend(arc([7.0, 20.0], 3.0, 0.0, 90.0, 9).into_iter().skip(1));
    let t = turned(&p, 36);
    // The wall with its blend, the flat top apart from it, and the bottom.
    assert_eq!(
        sizes(&regions(&t)),
        [(2 * 36 * 10, false), (34, true), (34, true)]
    );
}

#[test]
fn slivers_and_split_edges_do_not_break_a_flat() {
    // The top of a block, cut along a diagonal with three triangles beyond
    // it that meet half a micron off it.
    let p = |x: f64, y: f64| Point3::new(x, y, 10.0);
    let mut t = cuboid([0.0; 3], [40.0, 30.0, 10.0]);
    t.retain(|x| !x.iter().all(|q| q.z() == 10.0));
    let thin = p(20.0, 15.0005);
    t.extend([
        [p(0.0, 0.0), p(40.0, 0.0), p(40.0, 30.0)],
        [p(0.0, 0.0), p(40.0, 30.0), thin],
        [p(0.0, 0.0), thin, p(0.0, 30.0)],
        [thin, p(40.0, 30.0), p(0.0, 30.0)],
    ]);
    assert_eq!(regions(&t).len(), 6);
    assert_eq!(regions(&tilted(&t)).len(), 6);
    // Now with a T-junction on the diagonal, as a dropped triangle of zero
    // area leaves it.
    t.truncate(t.len() - 3);
    let mid = p(20.0, 15.0);
    t.extend([
        [p(0.0, 0.0), mid, p(0.0, 30.0)],
        [mid, p(40.0, 30.0), p(0.0, 30.0)],
    ]);
    let b = body(&t);
    assert_eq!(b.regions.len(), 6);
    let r = b.regions.of(b.faces.len() as u32 - 1);
    assert_eq!(b.regions.faces(r).len(), 3);
    let o = outline(&b, b.regions.faces(r));
    assert_eq!(o.len(), 1, "{o:?}");
    assert_eq!(o[0].len(), 4, "{o:?}");
}

#[test]
fn open_meshes_and_touching_bodies_stop_at_their_borders() {
    // A box without its top: five flats.
    let mut t = cuboid([0.0; 3], [40.0, 30.0, 10.0]);
    t.retain(|x| !x.iter().all(|q| q.z() == 10.0));
    assert_eq!(sizes(&regions(&t)), vec![(2, true); 5]);
    // Two boxes that share an edge are one shell, but four triangles use
    // the edge: nothing joins across it.
    let a = cuboid([0.0; 3], [10.0, 10.0, 10.0]);
    let mut t = a.clone();
    t.extend(moved(&a, [10.0, 0.0, 10.0]));
    assert_eq!(sizes(&regions(&t)), vec![(2, true); 12]);
    // Two boxes apart are two bodies, each with its own regions.
    let mut t = a.clone();
    t.extend(moved(&a, [20.0, 0.0, 0.0]));
    let b = to_breps(&synth::mesh(&t));
    let n: Vec<usize> = b.iter().map(|b| b.regions.len()).collect();
    assert_eq!(n, [6, 6]);
}

/// The id and size of every region, sorted.
fn ids(t: &[Tri]) -> Vec<(u32, usize)> {
    let r = regions(t);
    let mut v: Vec<(u32, usize)> = (0..r.len() as u32)
        .map(|i| (r.id(i), r.faces(i).len()))
        .collect();
    v.sort_unstable();
    v
}

#[test]
fn ids_follow_the_geometry_and_not_the_order_of_the_file() {
    let t = extrude(&filleted(60.0, 40.0, 4.0, 9), 50.0);
    let before = ids(&t);
    assert_eq!(before, ids(&t));
    // Backwards, and each triangle from another corner.
    let mut back: Vec<Tri> = t.iter().map(|&[a, b, c]| [b, c, a]).collect();
    back.reverse();
    assert_eq!(before, ids(&back));
    // A part with the left wall moved: only the faces that changed have
    // new ids.
    let wider = |q: Point3| {
        let x = if q.x() == 0.0 { -5.0 } else { q.x() };
        Point3::new(x, q.y(), q.z())
    };
    let left: Vec<Tri> = t.iter().map(|x| x.map(wider)).collect();
    let after = ids(&left);
    let kept = before.iter().filter(|x| after.contains(x)).count();
    assert_eq!(kept, 2, "the fillet and the right wall");
}

#[test]
fn ids_are_the_same_on_every_platform() {
    // The numbers themselves: a change breaks the picks of saved projects.
    let r = regions(&cuboid([0.0; 3], [40.0, 30.0, 20.0]));
    let ids: Vec<u32> = (0..6).map(|i| r.id(i)).collect();
    assert_eq!(
        ids,
        [
            118_323_207,
            1_390_629_291,
            3_230_450_640,
            3_632_759_545,
            2_104_680_678,
            3_449_418_749
        ]
    );
}

#[test]
fn the_outline_of_a_flat_goes_round_it_and_its_holes() {
    let p = |i: usize, j: usize| Point3::new(10.0 * i as f64, 10.0 * j as f64, 5.0);
    // A sheet of 3 × 3 cells without some of them.
    let grid = |skip: &[(usize, usize)]| {
        let mut t = Vec::new();
        for i in 0..3 {
            for j in 0..3 {
                if !skip.contains(&(i, j)) {
                    t.push([p(i, j), p(i + 1, j), p(i + 1, j + 1)]);
                    t.push([p(i, j), p(i + 1, j + 1), p(i, j + 1)]);
                }
            }
        }
        body(&t)
    };
    let lens = |b: &BrepBody| {
        let mut v: Vec<usize> = outline(b, b.regions.faces(0))
            .iter()
            .map(Vec::len)
            .collect();
        v.sort_unstable();
        v
    };
    let b = grid(&[(1, 1)]);
    assert_eq!(b.regions.len(), 1);
    assert_eq!(lens(&b), [4, 4]);
    let (o, n) = plane(&b, b.regions.faces(0)).unwrap();
    assert_eq!((o.z(), n.get().z()), (5.0, 1.0));
    // A corner cell and the middle one, which touch at a point: the border
    // passes the point twice and keeps the cells on its left.
    let b = grid(&[(0, 0), (1, 1)]);
    assert_eq!(lens(&b), [10]);
}

#[test]
fn a_pick_is_a_face_of_an_exact_body_and_a_region_of_a_mesh() {
    let mut b = body(&extrude(&filleted(60.0, 40.0, 4.0, 9), 50.0));
    let picks: Vec<PickFace> = b.pick_faces().collect();
    assert_eq!(picks.len(), 7);
    let mut flats = 0;
    for p in &picks {
        assert_eq!(b.pick_face(p.id).as_ref(), Some(p));
        assert!(p.faces.iter().all(|&f| b.pick_id(f) == p.id));
        match b.pick_surface(p) {
            Some((s, sense)) => {
                assert!(matches!(*s, Surface::Plane { .. }) && sense);
                flats += 1;
            }
            None => assert_eq!(p.faces.len(), 18),
        }
    }
    assert_eq!(flats, 6);
    let none = (0..).find(|&i| b.pick_faces().all(|p| p.id != i)).unwrap();
    assert!(b.pick_face(none).is_none());
    // Without regions, each face is its own pick.
    b.regions = Regions::default();
    assert_eq!(b.pick_faces().count(), b.faces.len());
    assert_eq!(*b.pick_face(3).unwrap().faces, [3]);
    assert_eq!(b.pick_id(3), 3);
    assert!(b.pick_surface(&b.pick_face(3).unwrap()).is_some());
    assert!(b.pick_face(b.faces.len() as u32).is_none());
}

#[test]
fn a_border_that_does_not_close_is_told() {
    let p = |x: f64, y: f64| Point3::new(x, y, 0.0);
    let (a, b) = (p(0.0, 0.0), p(10.0, 0.0));
    // Two triangles on one side of the edge they share: it is run along twice
    // the same way, and only one of them gets its ring.
    let twice = body(&[[a, b, p(5.0, 8.0)], [a, b, p(5.0, 4.0)]]);
    let all: Vec<u32> = (0..twice.faces.len() as u32).collect();
    assert!(outline(&twice, &all).len() < 2);
    assert_eq!(loose_ends(&twice, &all), [a]);
    // Either on its own, and a sound flat, have none.
    assert!(loose_ends(&twice, &all[..1]).is_empty());
    let block = body(&cuboid([0.0; 3], [40.0, 30.0, 20.0]));
    for f in block.pick_faces() {
        assert_eq!(outline(&block, &f.faces).len(), 1);
        assert!(loose_ends(&block, &f.faces).is_empty());
    }
}
