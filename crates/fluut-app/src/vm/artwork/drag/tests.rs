// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::jobs::Jobs;
use crate::session::tests::{opened, temp};
use crate::ui::tests::lock::copy_of;
use crate::vm::artwork::edit::{Act, act};
use crate::vm::artwork::snap::Kind;
use fluut_cam::geometry::BodyGeom;
use fluut_geom::Point3;
use fluut_model::project::SheetAt;
use fluut_topo::WireCurve;

/// Knuth's generator: the same cases on every machine.
struct Rng(u64);

impl Rng {
    /// From 0 to 1.
    fn part(&mut self) -> f64 {
        self.0 = (self.0)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % 1_000_001) as f64 / 1e6
    }

    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.part()
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[(self.part() * 0.999 * all.len() as f64) as usize]
    }
}

/// The sample Sheet with one more artwork, `a4`, of all kinds of curves.
fn with_curves(name: &str) -> Jobs {
    // A drawing that is placed is copied to the project.
    let mut j = Jobs::start(|| {});
    j.open(copy_of("sheet", &format!("{name}-project")));
    j.wait();
    let file = temp(name).join("curves.svg");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40" fill="none" stroke="black">
<path d="M5 30 C 12 -6, 30 44, 41 11 S 55 20 57 36"/>
<path d="M4 4 A 9 9 0 0 1 20 7"/>
<ellipse cx="30" cy="22" rx="11" ry="5" transform="rotate(20 30 22)"/>
<circle cx="50" cy="8" r="6"/>
<rect x="8" y="12" width="9" height="13"/>
</svg>"#;
    std::fs::write(&file, svg).unwrap();
    j.place_artwork(file, Some("mm".into()), "s1");
    j.wait();
    let s = j.snapshot.clone().unwrap();
    assert!(s.project.setup("s1").unwrap().placed("a4").is_some());
    j
}

/// How far `p` is from the curve `c`.
fn off(c: &WireCurve, p: P2) -> f64 {
    let far = |k: f64| {
        let q = c.curve.eval(c.range.at(k.clamp(0.0, 1.0)));
        let d = [q.x() - p[0], q.y() - p[1]];
        d[0] * d[0] + d[1] * d[1]
    };
    // Down from the best of many places, and from both ends: a closed curve has
    // them at one place.
    let n = 64;
    let at = |i: &i32| f64::from(*i) / f64::from(n);
    let best = (0..=n).min_by(|a, b| far(at(a)).total_cmp(&far(at(b))));
    let down = |mut k: f64| {
        let mut step = 1.0 / f64::from(n);
        while step > 1e-10 {
            for to in [k - step, k + step] {
                if far(to) < far(k) {
                    k = to.clamp(0.0, 1.0);
                }
            }
            step *= 0.6;
        }
        far(k).sqrt()
    };
    let all = [at(&best.unwrap()), 0.0, 1.0].map(down);
    all.into_iter().fold(f64::INFINITY, f64::min)
}

/// All curves of `id` on the sheet, where the engine cuts them.
fn cut(s: &Snapshot, id: &str) -> Vec<WireCurve> {
    let l = s.lying["s1"].iter().find(|l| l.artwork == id).unwrap();
    let wires = l.bodies.iter().filter_map(|b| match &b.geom {
        BodyGeom::Wire(w) => Some(w.curves.clone()),
        BodyGeom::Brep(_) => None,
    });
    wires.flatten().collect()
}

/// The points that the view draws the curves of `id` through.
fn drawn(s: &Snapshot, id: &str) -> Vec<Vec<P2>> {
    let scene = &s.scenes["s1"];
    let r = scene.plane.piece(id).unwrap().edges.clone();
    r.map(|i| crate::plane::lines_of(scene, i).flatten().collect())
        .collect()
}

/// One drag of the user, with numbers as the pointer or a typed one gives
/// them.
fn some_drag(rng: &mut Rng, f: &Frame) -> Drag {
    match rng.one_of(&[0, 1, 1, 2, 2, 2]) {
        0 => Drag::Move {
            by: [0, 1].map(|_| stepped(rng.between(-90.0, 90.0), 0.001)),
        },
        1 => Drag::Turn {
            about: f.centre,
            degrees: stepped(rng.between(-180.0, 180.0), 0.1),
        },
        _ => {
            let h = [rng.one_of(&[-1.0, 1.0]), rng.one_of(&[-1.0, 0.0, 1.0])];
            let x = rng.between(0.3, 2.5);
            let y = if f.free { rng.between(0.3, 2.5) } else { x };
            Drag::Size {
                about: f.at(h),
                frame: f.turn,
                by: [x, y],
            }
        }
    }
}

/// The view maps the lines that it has, and the engine makes the curves again
/// from the numbers in the project: they agree to a thousandth of a
/// millimetre, for any place and any drag.
#[test]
fn the_view_shows_during_a_drag_what_the_engine_cuts_after_it() {
    let mut j = with_curves("art-drag-exact");
    let mut rng = Rng(138);
    let mut worst: f64 = 0.0;
    let all = ["a1", "a2", "a3", "a4"];
    for case in 0..160 {
        let s = j.snapshot.clone().unwrap();
        // Any place to begin with.
        let id = rng.one_of(&all);
        let turn = if rng.part() < 0.5 {
            90.0 * (rng.part() * 4.0).floor()
        } else {
            rng.between(0.0, 360.0)
        };
        let anchor = rng.one_of(&SheetAt::ALL);
        let mut x = s.project.setup("s1").unwrap().placed(id).unwrap().clone();
        x.anchor = anchor;
        x.at = [0, 1].map(|_| num(rng.between(-40.0, 40.0)));
        x.turn = num(turn);
        let k = rng.between(0.5, 1.6);
        let other = if rng.part() < 0.5 {
            k
        } else {
            rng.between(0.5, 1.6)
        };
        x.scale = [num(k), num(other)];
        x.mirror = rng.part() < 0.5;
        j.edit(crate::jobs::Edit::Model(place_edit(&x)));
        let s = j.wait_snapshot().unwrap();

        let mut ids = vec![id];
        if rng.part() < 0.4 {
            let more = rng.one_of(&all);
            if more != id {
                ids.push(more);
            }
        }
        let f = Frame::of(&s, "s1", &ids, &[]).unwrap();
        let drag = some_drag(&mut rng, &f);
        // As the graphics card has it: in the frame of the scene, single
        // precision.
        let zero = s.scenes["s1"].stock.unwrap().min;
        let zero = [f64::from(zero[0]), f64::from(zero[1])];
        let map = Map2::from(&drag.affine()).from_origin([-zero[0], -zero[1]]);
        let single = |p: P2| p.map(|v| f64::from(v as f32));
        let map = Map2 {
            x: single(map.x),
            y: single(map.y),
            o: single(map.o),
        };
        let before: Vec<_> = ids.iter().map(|id| drawn(&s, id)).collect();

        let e = act(&s, "s1", &ids, Act::Drag(drag)).unwrap();
        j.edit(e.unwrap());
        let s = j.wait_snapshot().unwrap();
        for (id, before) in ids.iter().zip(before) {
            let curves = cut(&s, id);
            let after = drawn(&s, id);
            assert_eq!(before.len(), curves.len());
            for (i, c) in curves.iter().enumerate() {
                let shown = before[i].iter().map(|p| map.apply(*p));
                for p in shown.chain(after[i].iter().copied()) {
                    let on = [p[0] - zero[0], p[1] - zero[1]];
                    let d = off(c, on);
                    worst = worst.max(d);
                    assert!(d < 1e-3, "case {case}: {id}, curve {i}: {d} mm, {drag:?}");
                }
            }
        }
        // One step to undo.
        assert_eq!(
            s.project.setup("s1").unwrap().placed(id).unwrap().anchor,
            anchor
        );
        j.undo();
        j.wait();
        let s = j.snapshot.clone().unwrap();
        assert_eq!(s.project.setup("s1").unwrap().placed(id).unwrap(), &x);
    }
    println!("the furthest that the view and the engine are apart: {worst:.6} mm");
}

fn place_edit(x: &Placed) -> fluut_model::edit::Edit {
    use fluut_model::edit::{ArtworkEdit, Edit, placed_field_text};
    let one = |key: &str| {
        Edit::Artwork(ArtworkEdit::SetPlace {
            setup: "s1".into(),
            artwork: x.artwork.clone(),
            key: key.into(),
            value: placed_field_text(x, key),
        })
    };
    Edit::Group {
        label: "place".into(),
        edits: ["anchor", "at", "turn", "scale", "mirror"].map(one).into(),
    }
}

fn frame(turn: f64, free: bool) -> Frame {
    Frame {
        ids: vec!["a1".into()],
        centre: [50.0, 40.0],
        turn,
        size: [40.0, 20.0],
        free,
        outline: [30.0, 30.0, 70.0, 50.0],
    }
}

fn pull(to: P2, shift: bool) -> Pull<'static> {
    Pull {
        to,
        shift,
        step: 0.1,
        units: DisplayUnit::Mm,
        catch: None,
    }
}

fn values(d: &Dragging) -> Vec<f64> {
    d.fields.iter().map(|f| f.value).collect()
}

#[test]
fn a_move_goes_with_the_pointer_and_shift_keeps_its_direction() {
    let mut d = Dragging::new(Grip::Move, frame(0.0, true), [31.0, 30.0], [31.0, 30.0]);
    d.update(&pull([43.03, 25.98], false));
    assert_eq!(d.drag, Drag::Move { by: [12.0, -4.0] });
    d.update(&pull([43.03, 25.98], true));
    assert_eq!(d.drag, Drag::Move { by: [12.0, 0.0] });
    d.update(&pull([32.0, 12.0], true));
    assert_eq!(d.drag, Drag::Move { by: [0.0, -18.0] });
    assert_eq!(values(&d), [0.0, -18.0]);
}

#[test]
fn a_typed_number_goes_before_the_pointer() {
    let mut d = Dragging::new(Grip::Move, frame(0.0, true), [0.0; 2], [0.0; 2]);
    let to = pull([5.0, 6.0], false);
    d.write("12");
    d.write(".5");
    d.update(&to);
    assert_eq!(d.drag, Drag::Move { by: [12.5, 6.0] });
    // Tab goes to the next one, and round again.
    d.next_field(false);
    d.write("-1/2in");
    d.update(&to);
    assert_eq!(d.drag, Drag::Move { by: [12.5, -12.7] });
    d.next_field(false);
    assert_eq!(d.at, 0);
    d.next_field(true);
    assert_eq!(d.at, 1);
    // What is no number is marked, and the pointer gives the number again.
    for _ in 0..5 {
        d.rub_out();
    }
    d.write("x");
    d.update(&to);
    assert!(d.is_bad() && d.fields[1].bad && !d.fields[0].bad);
    d.rub_out();
    d.rub_out();
    d.update(&to);
    assert!(!d.is_bad());
    assert_eq!(d.drag, Drag::Move { by: [12.5, 6.0] });
    // The project's unit.
    let mut d = Dragging::new(Grip::Move, frame(0.0, true), [0.0; 2], [0.0; 2]);
    d.write("2");
    let inch = Pull {
        units: DisplayUnit::Inch,
        ..pull([5.0, 6.0], false)
    };
    d.update(&inch);
    assert_eq!(values(&d), [50.8, 6.0]);
}

#[test]
fn a_turn_has_steps_of_15_degrees_with_shift() {
    let mut d = Dragging::new(Grip::Turn, frame(20.0, true), [60.0, 40.0], [0.0; 2]);
    // From the right of the centre to 33.7 degrees.
    let (s, c) = libm::sincos(33.72f64.to_radians());
    let to = [50.0 + 30.0 * c, 40.0 + 30.0 * s];
    d.update(&pull(to, false));
    assert_eq!(values(&d), [33.7]);
    // The artwork lies at 20 now, and goes to a whole step.
    d.update(&pull(to, true));
    assert_eq!(values(&d), [40.0]);
    d.update(&pull([50.0, 10.0], false));
    let about = [50.0, 40.0];
    assert_eq!(
        d.drag,
        Drag::Turn {
            about,
            degrees: -90.0
        }
    );
    d.write("7.25");
    d.update(&pull(to, true));
    assert_eq!(values(&d), [7.25], "a typed number has no steps");
}

#[test]
fn a_corner_sizes_from_the_other_corner() {
    let corner = Grip::Size([1, 1]);
    let start = [70.0, 50.0];
    let mut d = Dragging::new(corner, frame(0.0, true), start, start);
    d.update(&pull([90.0, 55.0], false));
    assert_eq!(values(&d), [60.0, 25.0]);
    let Drag::Size { about, by, .. } = d.drag else {
        panic!()
    };
    assert_eq!((about, by), ([30.0, 30.0], [1.5, 1.25]));
    // Shift keeps the proportions.
    d.update(&pull([90.0, 60.0], true));
    assert_eq!(values(&d), [60.0, 30.0]);
    // Several artworks of which one is askew have no other way.
    let mut d = Dragging::new(corner, frame(0.0, false), start, start);
    d.update(&pull([90.0, 60.0], false));
    assert_eq!(values(&d), [60.0, 30.0]);
    // One typed size takes the other along then.
    d.next_field(false);
    d.write("10");
    d.update(&pull([90.0, 60.0], false));
    assert_eq!(values(&d), [20.0, 10.0]);
    // It never turns inside out.
    let mut d = Dragging::new(corner, frame(0.0, true), start, start);
    d.update(&pull([-90.0, 20.0], false));
    assert!(values(&d).iter().all(|v| *v > 0.0));
    d.write("-5");
    d.update(&pull([90.0, 60.0], false));
    assert!(d.is_bad(), "no size is below zero");
}

#[test]
fn a_side_of_turned_artwork_goes_along_its_own_axis() {
    let f = frame(90.0, true);
    // Its own X goes up now, so its right side is at the top.
    let top = f.at([1.0, 0.0]);
    assert!((top[0] - 50.0).abs() < 1e-9 && (top[1] - 60.0).abs() < 1e-9);
    let mut d = Dragging::new(Grip::Size([1, 0]), f, top, top);
    d.update(&pull([53.0, 70.0], false));
    assert_eq!(d.fields.len(), 1);
    assert_eq!((d.fields[0].label, values(&d)[0]), ("drag-width", 50.0));
    let Drag::Size { by, frame, .. } = d.drag else {
        panic!()
    };
    assert_eq!((by, frame), ([1.25, 1.0], 90.0));
}

#[test]
fn the_frame_goes_round_several_artworks() {
    let j = opened("sheet");
    let s = j.snapshot.clone().unwrap();
    let one = Frame::of(&s, "s1", &["a1"], &[]).unwrap();
    assert_eq!(one.size, [100.0, 60.0]);
    let two = Frame::of(&s, "s1", &["a1", "a2"], &[]).unwrap();
    assert!(two.free && two.outline == one.outline);
    assert_eq!(two.ids, ["a1", "a2"]);
    assert_eq!(Frame::of(&s, "s1", &["a9"], &[]), None);
    // A drag that the worker has not made yet counts.
    let landed = |drag| Landed {
        edit: 1,
        sheet: "s1".into(),
        ids: vec!["a1".into()],
        drag,
    };
    let turn = landed(Drag::Turn {
        about: one.centre,
        degrees: 30.0,
    });
    let by = landed(Drag::Move { by: [5.0, 0.0] });
    let f = Frame::of(&s, "s1", &["a1"], &[turn.clone(), by]).unwrap();
    assert_eq!(f.turn, 30.0);
    assert!((f.size[0] - 100.0).abs() < 1e-9 && (f.size[1] - 60.0).abs() < 1e-9);
    assert!((f.centre[0] - one.centre[0] - 5.0).abs() < 1e-9);
    let two = Frame::of(&s, "s1", &["a1", "a2"], &[turn]).unwrap();
    assert!(!two.free, "one is askew");
    assert_eq!(grips(&two).len(), 5);
    assert_eq!(grips(&one).len(), 9);
}

/// The worker makes the edit from the project as it is by then (#131).
#[test]
fn a_drag_adds_to_what_happened_in_the_meantime() {
    let mut j = opened("sheet");
    let s = j.snapshot.clone().unwrap();
    let by = |x| Act::Drag(Drag::Move { by: [x, 0.0] });
    // Both from what the window shows.
    let first = act(&s, "s1", &["a2"], by(3.0)).unwrap().unwrap();
    let second = act(&s, "s1", &["a2"], by(4.0)).unwrap().unwrap();
    j.edit(first);
    j.edit(second);
    j.wait_snapshot();
    let s = j.wait_snapshot().unwrap();
    let x = s.project.setup("s1").unwrap().placed("a2").unwrap();
    assert_eq!(x.at[0].v, 7.0);
    let e = act(&s, "s1", &["a2"], by(0.0)).unwrap().unwrap();
    let n = s.project.clone();
    j.edit(e);
    assert_eq!(j.wait_snapshot().unwrap().project, n, "no empty step");
}

/// Artwork that is askew cannot be sized along the axes of the sheet with two
/// factors: it would be bent.
#[test]
fn askew_artwork_keeps_its_shape() {
    let j = opened("sheet");
    let s = j.snapshot.clone().unwrap();
    let l = s.lying["s1"].iter().find(|l| l.artwork == "a2").unwrap();
    let mut x = s.project.setup("s1").unwrap().placed("a2").unwrap().clone();
    x.turn = num(30.0);
    let size = |by| Drag::Size {
        about: [0.0; 2],
        frame: 0.0,
        by,
    };
    let none = Affine::identity();
    let go = |x: &Placed, by| dragged(x, (l, &none), &size(by), [120.0, 80.0]);
    assert!(go(&x, [2.0, 1.0]).is_err());
    assert!(go(&x, [2.0, 2.0]).is_ok());
    // A quarter turn exchanges width and height.
    x.turn = num(90.0);
    let y = go(&x, [2.0, 3.0]).unwrap();
    assert_eq!([y.scale[0].v, y.scale[1].v], [3.0, 2.0]);
}

/// What catches gives exact places.
#[test]
fn a_drag_catches_at_the_sheet_and_at_other_artwork() {
    let j = opened("sheet");
    let s = j.snapshot.clone().unwrap();
    let plane = &s.scenes["s1"].plane;
    let sheet = plane.sheet.unwrap();
    let zero = [sheet[0], sheet[1]];
    let f = Frame::of(&s, "s1", &["a2"], &[]).unwrap().moved(zero);
    let pieces: Vec<Option<Map2>> = (plane.pieces.iter())
        .map(|p| (p.artwork != "a2").then(Map2::default))
        .collect();
    let c = Catcher::new(plane, &pieces, None, 1.5).unwrap();
    let go = |from: P2, by: P2, shift: bool, c: Option<&Catcher<'_>>| {
        let mut d = Dragging::new(Grip::Move, f.clone(), from, from);
        let to = [from[0] + by[0], from[1] + by[1]];
        d.update(&Pull {
            catch: c,
            ..pull(to, shift)
        });
        d
    };
    // Its left side to the left edge of the sheet.
    let out = sheet[0] - f.outline[0];
    let from = [f.outline[0] + 3.0, f.outline[1]];
    let d = go(from, [out + 0.8, 11.0], false, Some(&c));
    let Drag::Move { by } = d.drag else { panic!() };
    assert_eq!(by[0], near(out, 1e6));
    assert_eq!(d.found[0].kind, Kind::SheetEdge);
    // Not without a catcher: Alt is held, or it is switched off.
    let d = go(from, [out + 0.8, 11.0], false, None);
    assert_eq!(values(&d)[0], stepped(out + 0.8, 0.1));
    assert!(d.found.is_empty());
    // A corner of it that the user holds goes to the centre of a hole.
    let hole = plane
        .spots
        .iter()
        .find(|x| x.1 == crate::plane::Spot::Centre);
    let hole = hole.unwrap().0;
    let corner = [f.outline[0], f.outline[1]];
    let by = [hole[0] - corner[0] + 0.7, hole[1] - corner[1] - 0.6];
    let d = go(corner, by, false, Some(&c));
    assert_eq!(d.found[0].kind, Kind::Centre);
    let Drag::Move { by } = d.drag else { panic!() };
    for i in 0..2 {
        assert!((corner[i] + by[i] - hole[i]).abs() < 1e-6);
    }
}

#[test]
fn the_engine_and_the_drag_turn_the_same_way() {
    let d = Drag::Turn {
        about: [10.0, 0.0],
        degrees: 90.0,
    };
    let p = d.affine().apply_point(Point3::new(12.0, 0.0, 0.0));
    assert_eq!([p.x(), p.y()], [10.0, 2.0]);
    let moved = d.from_origin([1.0, 1.0]);
    let q = moved.affine().apply_point(Point3::new(11.0, -1.0, 0.0));
    assert_eq!([q.x() + 1.0, q.y() + 1.0], [10.0, 2.0]);
}
