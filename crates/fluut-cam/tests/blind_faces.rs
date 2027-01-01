// SPDX-License-Identifier: MIT OR Apache-2.0

//! Faces whose edges do not say where they end (#165). The height queries
//! cannot see such a face, so every toolpath that asks for the height of
//! the tool must stop and name it. It cut through it before.
//!
//! The part is a plate, 60 × 45 × 4, with a round bar of radius 5 lying on
//! it along X, from x = 15 to 45. The side of the bar has an edge circle at
//! each end, or at one end only.

mod support;

use fluut_cam::cutter::synth::Builder;
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry, face_id};
use fluut_cam::{Generated, RotaryAxisInfo, RotaryInfo, StrategyInput, calculate};
use fluut_geom::{Affine, Curve3, Frame, Interval, Point3, Surface, Vec3};
use fluut_model::Diagnostic;
use fluut_model::project::{SetupKind, Toolpath};
use fluut_model::tools::{Tool, ToolLibrary};
use fluut_topo::{Lost, LostKind};
use std::f64::consts::TAU;
use support::blocks::along;
use support::cam::{LIB, Stock, codes, load, run, tp, wire_circle};
use support::prisms::{Prism, Prisms};
use support::step::{Profile, Writer};

const CODE: &str = "cam.geometry.face_unusable";
const BAR: &str = "f-bar.0";

/// The side of a bar of radius `r` along X from `x0` to `x1`, its axis
/// through `(y, z)`, with an edge circle at `ends` of its ends.
fn bar(x0: f64, x1: f64, (y, z): (f64, f64), r: f64, ends: usize) -> SetupBody {
    let frame = |x: f64| {
        Frame::new(
            Point3::new(x, y, z),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        )
        .unwrap()
    };
    let mut b = Builder::new("bar");
    let mut circle = |x: f64| {
        let c = Curve3::circle(frame(x), r).unwrap();
        let p = c.eval(0.0);
        b.edge(Some(c), Interval { lo: 0.0, hi: TAU }, p)
    };
    let mut loops = vec![vec![(circle(x0), true)]];
    if ends == 2 {
        loops.push(vec![(circle(x1), false)]);
    }
    let side = Surface::cylinder(frame(x0), r).unwrap();
    b.face(side, true, &loops);
    SetupBody {
        id: "b-bar".into(),
        geom: BodyGeom::Brep(b.build()),
    }
}

fn plate_and_bar(ends: usize) -> SetupGeometry {
    let mut g = Prisms(vec![Prism::block([30.0, 22.5], 60.0, 45.0, 0.0, 4.0)]).geometry();
    g.bodies.push(bar(15.0, 45.0, (22.5, 9.0), 5.0, ends));
    g
}

/// The tools of the other tests, a flat one with a holder low enough to meet
/// the bar, and one with nothing but its diameter.
fn tool(id: &str) -> Tool {
    if id == "f6-bare" {
        let lib = "format = \"fluut.tools/1\"\nid = \"lib\"\n[[tool]]\nid = \"f6-bare\"\n\
                   shape = \"flat\"\ndiameter = 6\n[[tool.preset]]\nmaterial = \"MDF\"\n\
                   rpm = 18000\nfeed = 2000\nplunge = 500\nstepover = 2\nstep_down = 4\n";
        return ToolLibrary::parse(lib).unwrap().0.tools.remove(0);
    }
    if id == "f6-short" {
        let lib = "format = \"fluut.tools/1\"\nid = \"lib\"\n[[tool]]\nid = \"f6-short\"\n\
                   shape = \"flat\"\ndiameter = 6\noverall_length = 9\nflute_length = 9\n\
                   holder = { diameter = 20, length = 40 }\n[[tool.preset]]\nmaterial = \"MDF\"\n\
                   rpm = 18000\nfeed = 2000\nplunge = 500\nstepover = 2\nstep_down = 4\n";
        return ToolLibrary::parse(lib).unwrap().0.tools.remove(0);
    }
    let tools = ToolLibrary::parse(LIB).unwrap().0.tools;
    tools.into_iter().find(|t| t.id == id).unwrap()
}

fn mill(g: &SetupGeometry, t: &Toolpath) -> Result<Generated, Vec<Diagnostic>> {
    let s = Stock::new([0.0; 3], [60.0, 45.0, 20.0]).model(0.0, 14.0);
    calculate(&StrategyInput {
        toolpath: t,
        geometry: g,
        tool: &tool(t.tool.split('#').nth(1).unwrap()),
        material: Some("MDF"),
        setup_kind: SetupKind::ThreeAxis,
        env: s.env(),
        stock: Some(s.aabb()),
        to_work: Affine::identity(),
        machine: None,
        post: None,
        in_process: None,
        flat_of: None,
        inlay: None,
        rotary: None,
        monitor: None,
    })
    .map_err(|e| e.diagnostics())
}

/// The lowest tip over the middle of the bar.
fn over_the_bar(r: &Generated) -> f64 {
    let mut low = f64::INFINITY;
    along(r, |p, _| {
        if (p.x() - 30.0).abs() < 5.0 && (p.y() - 22.5).abs() < 1.0 {
            low = low.min(p.z());
        }
    });
    low
}

/// `r` stops with one error about the bar's side, which names it and a
/// place on its edge.
fn assert_stops(what: &str, r: Result<Generated, Vec<Diagnostic>>) {
    let e = match r {
        Ok(r) => panic!(
            "{what}: calculated, down to {} over the bar",
            over_the_bar(&r)
        ),
        Err(e) => e,
    };
    let e: Vec<&Diagnostic> = e.iter().filter(|d| d.is_error()).collect();
    assert_eq!(e.len(), 1, "{what}: {e:?}");
    assert_eq!(e[0].code, CODE, "{what}: {e:?}");
    assert_eq!(e[0].toolpath.as_deref(), Some("t"), "{what}");
    assert!(e[0].message.contains(BAR), "{what}: {}", e[0].message);
    let at: Vec<f64> = e[0]
        .message
        .split_once('(')
        .and_then(|(_, m)| m.split_once(')'))
        .map(|(p, _)| p.split(',').map(|x| x.trim().parse().unwrap()).collect())
        .unwrap();
    let off = libm::hypot(at[1] - 22.5, at[2] - 9.0) - 5.0;
    assert!(
        (at[0] - 15.0).abs() < 1e-3 && off.abs() < 2e-3,
        "{what}: {at:?}"
    );
}

/// The 3-D types, each with a tool it takes.
const SURFACE: [(&str, &str, &str); 8] = [
    ("parallel", "b6", "[passes]\nstepover = 2\n"),
    ("contour", "f6", "[passes]\nstep_down = 3\n"),
    ("horizontal", "f6", "[passes]\nstepover = 3\n"),
    ("spiral", "b6", "[passes]\nstepover = 3\n"),
    ("scallop", "b6", "[passes]\nstepover = 3\n"),
    (
        "steep_and_shallow",
        "b6",
        "[passes]\nsteep = { step_down = 3 }\nshallow = { stepover = 2 }\n",
    ),
    ("pocket_3d", "f6", "[passes]\nstep_down = 4\n"),
    (
        "optimised_load_3d",
        "f6",
        "[passes]\noptimal_load = 1.5\nstep_down = 4\n",
    ),
];

#[test]
fn surface_types_stop_at_a_face_they_cannot_see() {
    let (sound, blind) = (plate_and_bar(2), plate_and_bar(1));
    for (kind, tool, passes) in SURFACE {
        let t = tp(kind, tool, passes);
        let r = mill(&sound, &t).unwrap_or_else(|e| panic!("{kind}: {e:?}"));
        assert!(over_the_bar(&r) > 13.9, "{kind}: {}", over_the_bar(&r));
        assert_stops(kind, mill(&blind, &t));
    }
}

/// The other types ask for the height of the tool in their links, leads and
/// checks, and the height of the model is that of its faces for all.
#[test]
fn flat_types_stop_at_a_face_they_cannot_see() {
    let [sound, blind] = [2, 1].map(|ends| {
        let mut g = plate_and_bar(ends);
        g.bodies.extend(wire_circle(5.0, 5.0, 4.0, 2.5).bodies);
        g
    });
    let border = "[geometry]\ndrive_curves = [{ face = \"f-0.1\" }]\n";
    let leads = "[linking]\nlead_in = { kind = \"arc\", radius = 2 }\n";
    for (what, kind, tool, groups) in [
        ("leads", "contour_2d", "f6", format!("{border}{leads}")),
        ("holder", "contour_2d", "f6-short", border.to_owned()),
        ("shank", "contour_2d", "f6", border.to_owned()),
        // Nothing asks here, but how high the moves must be is not known.
        ("heights", "contour_2d", "f6-bare", border.to_owned()),
        (
            "tip",
            "chamfer_2d",
            "v90",
            format!("{border}[passes]\nchamfer_width = 1\nside = \"outside\"\n"),
        ),
        (
            "links",
            "drill",
            "d5",
            "[geometry]\ndrive_curves = [{ body = \"b-w\" }]\n\
             [heights]\nbottom = { ref = \"selection\", offset = -4 }\n"
                .into(),
        ),
    ] {
        let t = tp(kind, tool, &groups);
        mill(&sound, &t).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_stops(what, mill(&blind, &t));
    }
}

/// A face the user leaves out is not asked for. Only the holder and shank keep
/// off it, and its edges are all they can be checked against.
#[test]
fn an_excluded_face_stops_nothing() {
    let g = plate_and_bar(1);
    let skip = format!("[geometry]\nexcluded_faces = [{{ face = \"{BAR}\" }}]\n");
    for (kind, tool, passes) in SURFACE.into_iter().take(6) {
        let t = tp(kind, tool, &format!("{skip}{passes}"));
        let r = mill(&g, &t).unwrap_or_else(|e| panic!("{kind}: {e:?}"));
        let d: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.message.contains(BAR))
            // What is lower beside a flat cannot be found out then.
            .filter(|d| kind != "horizontal" || d.code != "cam.geometry.edges_closed")
            .collect();
        assert_eq!(d.len(), 1, "{kind}: {:?}", r.diagnostics);
        assert_eq!(d[0].code, "cam.geometry.face_unchecked", "{kind}");
    }
    // A holder low enough to meet it stops the toolpath.
    let t = tp(
        "horizontal",
        "f6-short",
        &format!("{skip}[passes]\nstepover = 3\n"),
    );
    assert_stops("holder", mill(&g, &t));
}

/// The rotary types, each with a tool it takes.
const ROTARY: [(&str, &str, &str); 4] = [
    ("rotary_rough", "f6", "[passes]\nradial_step_down = 3\n"),
    ("rotary_along_x", "b6", "[passes]\nstepover_deg = 10\n"),
    ("rotary_around_a", "b6", "[passes]\nstepover_x = 4\n"),
    ("rotary_spiral", "b6", "[passes]\nadvance = 4\n"),
];

/// A thick bar with both its edges, and the bar on one side of it.
fn shaft_and_bar(ends: usize) -> SetupGeometry {
    SetupGeometry {
        bodies: vec![
            SetupBody {
                id: "b-0".into(),
                ..bar(0.0, 60.0, (0.0, 0.0), 10.0, 2)
            },
            bar(15.0, 45.0, (0.0, 10.0), 5.0, ends),
        ],
    }
}

fn turn(ends: usize, t: &Toolpath) -> Result<Generated, Vec<Diagnostic>> {
    turn_part(&shaft_and_bar(ends), t)
}

fn turn_part(g: &SetupGeometry, t: &Toolpath) -> Result<Generated, Vec<Diagnostic>> {
    calculate(&StrategyInput {
        toolpath: t,
        geometry: g,
        tool: &tool(t.tool.split('#').nth(1).unwrap()),
        material: Some("MDF"),
        setup_kind: SetupKind::Rotary,
        env: fluut_model::resolve::HeightEnv {
            setup_clearance: 25.0,
            stock_top: 17.0,
            stock_bottom: 0.0,
            model_top: 15.0,
            model_bottom: 10.0,
            selection: None,
            picked: Default::default(),
        },
        stock: None,
        to_work: Affine::identity(),
        machine: None,
        post: None,
        in_process: None,
        flat_of: None,
        inlay: None,
        rotary: Some(RotaryInfo {
            stock_radius: 17.0,
            stock_x: (-1.0, 61.0),
            model_x: (0.0, 60.0),
            machine_axis: Some(RotaryAxisInfo {
                continuous: true,
                unwind: false,
                reversed: false,
                limits_deg: None,
            }),
        }),
        monitor: None,
    })
    .map_err(|e| e.diagnostics())
}

#[test]
fn rotary_types_stop_at_a_face_they_cannot_see() {
    for (kind, tool, passes) in ROTARY {
        let t = tp(kind, tool, passes);
        turn(2, &t).unwrap_or_else(|e| panic!("{kind}: {e:?}"));
        let e = match turn(1, &t) {
            Ok(_) => panic!("{kind}: calculated"),
            Err(e) => e,
        };
        assert_eq!(e.len(), 1, "{kind}: {e:?}");
        assert_eq!(e[0].code, CODE, "{kind}: {e:?}");
        // The place is the part's own, not that of a turned part.
        let m = &e[0].message;
        assert!(m.contains(BAR) && m.contains("(15.000, "), "{kind}: {m}");
    }
}

/// A plate of 60 × 40 × 5 with a boss of 12 mm beside one of 20 mm, 4 mm
/// apart, and the walls of the low one.
fn two_bosses() -> (SetupGeometry, String) {
    let mut w = Writer::new([0.0; 3]);
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let a = Profile::rect(10.0, 10.0, 28.0, 30.0);
    let b = Profile::rect(32.0, 10.0, 50.0, 30.0);
    w.walls(&outer, 0.0, 5.0, true);
    w.walls(&a, 5.0, 12.0, true);
    w.walls(&b, 5.0, 20.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, &[a.clone(), b.clone()], 5.0, true);
    w.cap(&a, &[], 12.0, true);
    w.cap(&b, &[], 20.0, true);
    let mut g = load(&w.finish("part"));
    g.bodies[0].id = "b-1".into();
    let walls: Vec<String> = (4..8)
        .map(|f| format!("{{ face = \"{}\" }}", face_id("b-1", f)))
        .collect();
    (g, walls.join(", "))
}

/// Leaving out a damaged face takes nothing else from the check for cuts
/// into the model (#171). With leads it stops: they keep off every face.
#[test]
fn an_excluded_face_leaves_the_check_for_cuts_as_it_is() {
    let (mut g, walls) = two_bosses();
    let t = tp(
        "contour_2d",
        "f6",
        &format!(
            "[geometry]\nexcluded_faces = [{{ face = \"{BAR}\" }}]\ndrive_faces = [{walls}]\n\
             [linking]\nlead_in = {{ kind = \"none\" }}\nlead_out = {{ kind = \"none\" }}\n"
        ),
    );
    // The bar is far from both, whole at first and then damaged.
    for ends in [2, 1] {
        g.bodies.truncate(1);
        g.bodies.push(bar(100.0, 130.0, (22.5, 9.0), 5.0, ends));
        let r = run(&g, &t, Stock::new([0.0; 3], [60.0, 40.0, 20.0]));
        assert!(
            codes(&r).contains(&"cam.model.cut_into".into()),
            "{ends} ends: {:?}",
            r.diagnostics
        );
    }
}

/// The plate without the bar, which the importer could not read.
fn lost_bar(kind: LostKind) -> SetupGeometry {
    let mut g = plate_and_bar(2);
    g.bodies.pop();
    let BodyGeom::Brep(b) = &mut g.bodies[0].geom else {
        panic!()
    };
    b.lost.push(Lost {
        kind,
        number: 7,
        at: Some(Point3::new(15.0, 22.5, 14.0)),
        why: "unsupported".into(),
    });
    g
}

/// No type goes through the place of a part that the importer lost (#189),
/// and none can be told to but for a face.
#[test]
fn every_type_stops_where_the_importer_lost_a_part() {
    const LOST: &str = "cam.geometry.body_incomplete";
    let skip = "[geometry]\nexcluded_faces = [{ face = \"f-0.lost-7\" }]\n";
    let picks = "[geometry]\ndrive_curves = [{ face = \"f-0.1\" }]\n";
    let mut types: Vec<(&str, &str, String)> = SURFACE
        .iter()
        .map(|(k, t, p)| (*k, *t, (*p).to_owned()))
        .collect();
    types.push(("contour_2d", "f6-bare", picks.into()));
    types.push(("trace", "f6-bare", picks.into()));
    types.push(("face", "f6", String::new()));
    for (kind, tool, groups) in types {
        let t = tp(kind, tool, &groups);
        for lost in [
            LostKind::Face,
            LostKind::Shell,
            LostKind::Body,
            LostKind::Triangles,
        ] {
            let g = lost_bar(lost);
            assert_eq!(g.bodies[0].id, "b-0");
            let stops = |t: &Toolpath| {
                let e = match mill(&g, t) {
                    Ok(r) => panic!(
                        "{kind}, {lost:?}: calculated, down to {} over the bar",
                        over_the_bar(&r)
                    ),
                    Err(e) => e,
                };
                let e: Vec<_> = e.iter().filter(|d| d.is_error()).collect();
                assert_eq!(e.len(), 1, "{kind}: {e:?}");
                assert_eq!(e[0].code, LOST, "{kind}: {e:?}");
                assert_eq!(e[0].toolpath.as_deref(), Some("t"));
                let m = &e[0].message;
                assert!(m.contains("body `b-0`"), "{m}");
                assert!(m.contains("(15.000, 22.500, 14.000)"), "{m}");
            };
            stops(&t);
            if kind == "face" || groups.contains("[geometry]") {
                // They have no excluded faces.
                continue;
            }
            let t = tp(kind, tool, &format!("{skip}{groups}"));
            let whole = matches!(kind, "pocket_3d" | "optimised_load_3d");
            if lost != LostKind::Face {
                // Nothing of that name: the type says so, or the check does.
                assert!(mill(&g, &t).is_err(), "{kind}");
            } else if whole {
                stops(&t);
            } else {
                let r = mill(&g, &t).unwrap_or_else(|e| panic!("{kind}: {e:?}"));
                let d: Vec<_> = r
                    .diagnostics
                    .iter()
                    .filter(|d| d.message.contains("f-0.lost-7"))
                    .collect();
                assert_eq!(d.len(), 1, "{kind}: {:?}", r.diagnostics);
                assert_eq!(d[0].code, "cam.geometry.face_unchecked");
            }
        }
    }
}

/// The place in the message is the part's own at A = 0.
#[test]
fn rotary_types_stop_where_the_importer_lost_a_part() {
    for (kind, tool, passes) in ROTARY {
        let mut g = shaft_and_bar(2);
        g.bodies.pop();
        let BodyGeom::Brep(b) = &mut g.bodies[0].geom else {
            panic!()
        };
        b.lost.push(Lost {
            kind: LostKind::Face,
            number: 7,
            at: Some(Point3::new(15.0, 0.0, 15.0)),
            why: "unsupported".into(),
        });
        let t = tp(kind, tool, passes);
        let e = match turn_part(&g, &t) {
            Ok(_) => panic!("{kind}: calculated"),
            Err(e) => e,
        };
        assert_eq!(e.len(), 1, "{kind}: {e:?}");
        assert_eq!(e[0].code, "cam.geometry.body_incomplete", "{kind}");
        assert!(e[0].message.contains("(15.000, 0.000, 15.000)"), "{kind}");
    }
}
