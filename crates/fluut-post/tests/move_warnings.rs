// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every move written differently from the toolpath gives a grouped warning
//! (#91), checked on the reference suite with the built-in posts.

use fluut_geom::{BSplineCurve3, Point3, UnitVec3, Vec3};
use fluut_model::DefRef;
use fluut_path::{
    AxisPos, CycleKind, CycleParams, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment,
    ToolpathResult,
};
use fluut_post::builtin::{BUILTIN_POSTS, builtin_store};
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{
    CompiledPost, Post, PostJob, PostWarning, Provenance, SetupKind, ToolpathJob, WarningKind,
    post, resolve_post,
};
use std::sync::Arc;

/// `fluut/linuxcnc` with `extra` on top.
fn linuxcnc(extra: &str) -> (CompiledPost, PostJob) {
    let mut store = builtin_store();
    store
        .insert_toml(&format!(
            "id = 'test/p'\nversion = '1.0'\nextends = 'fluut/linuxcnc@1'\n{extra}"
        ))
        .unwrap();
    let r = resolve_post(&store, &DefRef::parse("test/p").unwrap(), None).unwrap();
    let cp = CompiledPost::compile(Post::load(&r).unwrap()).unwrap();
    let job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, "test/p"));
    (cp, job)
}

fn at(x: f64, y: f64, z: f64) -> AxisPos {
    AxisPos::xyz(Point3::new(x, y, z))
}

fn info(motion: Motion, feed: FeedRef) -> MotionInfo {
    MotionInfo::new(motion, feed, 0.01)
}

/// `segs` with a rapid wherever they do not join, and no empty moves.
fn joined(segs: Vec<Segment>) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    for s in segs {
        if let (Some(&from), Some(&to)) = (out.last().and_then(Segment::end), s.start())
            && from != to
        {
            out.push(Segment::Line {
                a: from,
                b: to,
                m: info(Motion::Rapid, FeedRef::Rapid),
            });
        }
        if matches!(&s, Segment::Line { a, b, .. } if a == b) {
            continue;
        }
        out.push(s);
    }
    out
}

/// A toolpath of the reference job's first, with `segs` instead.
fn extra(job: &PostJob, name: &str, segs: Vec<Segment>) -> ToolpathJob {
    ToolpathJob {
        name: name.into(),
        result: Arc::new(
            ToolpathResult::new(vec![Pass::new(PassKind::Cut, joined(segs))]).unwrap(),
        ),
        ..job.setups[0].toolpaths[0].clone()
    }
}

fn spline() -> Segment {
    let p = |x, y| Point3::new(x, y, 0.0);
    let curve = BSplineCurve3::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![p(0.0, 0.0), p(5.0, 5.0), p(10.0, 0.0)],
        None,
    )
    .unwrap();
    Segment::Spline {
        a: at(0.0, 0.0, 0.0),
        b: at(10.0, 0.0, 0.0),
        curve: curve.into(),
        m: info(Motion::Cut, FeedRef::Cut),
    }
}

/// A quarter turn about the origin in the plane of `normal`, from `a`.
fn quarter(a: [f64; 3], normal: [f64; 3], rise: f64, m: MotionInfo) -> Segment {
    let n = UnitVec3::new(Vec3::new(normal[0], normal[1], normal[2])).unwrap();
    let r = Vec3::new(a[0], a[1], a[2]);
    let b = n.get().cross(r) + n.get() * rise;
    let (a, b) = (at(a[0], a[1], a[2]), at(b.x(), b.y(), b.z()));
    let (centre, sweep) = (Point3::new(0.0, 0.0, 0.0), std::f64::consts::FRAC_PI_2);
    if rise == 0.0 {
        Segment::Arc {
            a,
            b,
            centre,
            normal: n,
            sweep,
            m,
        }
    } else {
        Segment::Helix {
            a,
            b,
            centre,
            normal: n,
            sweep,
            m,
        }
    }
}

fn tilted(rise: f64) -> Segment {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    quarter(
        [10.0 * s, -10.0 * s, 0.0],
        [s, s, 0.0],
        rise,
        info(Motion::Cut, FeedRef::Cut),
    )
}

fn rapid_arc() -> Segment {
    quarter(
        [10.0, 0.0, 5.0],
        [0.0, 0.0, 1.0],
        0.0,
        info(Motion::Rapid, FeedRef::Rapid),
    )
}

fn of(w: &[PostWarning], kind: WarningKind) -> &PostWarning {
    w.iter()
        .find(|w| w.kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} in {w:?}"))
}

#[test]
fn the_reference_suite_is_written_as_it_is() {
    for id in BUILTIN_POSTS.iter().map(|(id, _)| *id) {
        let r = resolve_post(&builtin_store(), &DefRef::parse(id).unwrap(), None);
        let Ok(r) = r else { panic!("{id}") };
        // Mixins and roots without every block are not posts to post with.
        let Ok(p) = Post::load(&r) else { continue };
        let cp = CompiledPost::compile(p).unwrap();
        let job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, id));
        let w = post(&job, &cp).map(|o| o.warnings);
        if let Ok(w) = w {
            // A post without arcs or cycles warns for those alone.
            assert!(
                w.iter().all(|w| matches!(
                    w.kind,
                    WarningKind::ArcsAsLines | WarningKind::HelixesAsLines
                )),
                "{id}: {w:?}"
            );
        }
    }
}

#[test]
fn splines_tilted_arcs_and_rapid_arcs_warn_grouped_per_kind() {
    let (cp, mut job) = linuxcnc("");
    assert!(post(&job, &cp).unwrap().warnings.is_empty());
    let a = extra(&job, "Curves", vec![spline(), spline()]);
    let b = extra(&job, "Tilted", vec![tilted(0.0), tilted(1.0), spline()]);
    let c = extra(&job, "Rapid", vec![rapid_arc()]);
    job.setups[0].toolpaths.extend([a, b, c]);
    let w = post(&job, &cp).unwrap().warnings;
    // One warning per kind, which is what the status bar counts.
    assert_eq!(w.len(), 3, "{w:?}");
    let s = of(&w, WarningKind::SplinesAsLines);
    assert_eq!(
        s.summary,
        "splines written as lines: 3 moves in 2 toolpaths"
    );
    assert_eq!(
        s.details[0],
        "Setup \"Top\", toolpath \"Curves\": 2 moves; FluutCAM writes no spline codes"
    );
    let arcs = of(&w, WarningKind::ArcsAsLines);
    assert_eq!(
        arcs.summary,
        "arcs written as lines: 2 moves in 2 toolpaths"
    );
    assert_eq!(
        arcs.details,
        [
            "Setup \"Top\", toolpath \"Tilted\": 1 move; \
             the arc is in a tilted plane, which G2 and G3 cannot write",
            "Setup \"Top\", toolpath \"Rapid\": 1 move; \
             it is a rapid move, and G2 and G3 move only at a feed",
        ]
    );
    let helix = of(&w, WarningKind::HelixesAsLines);
    assert_eq!(
        helix.summary,
        "helixes written as lines: 1 move in 1 toolpath"
    );
}

#[test]
fn arcs_that_fail_the_radius_check_after_rounding_warn_once_per_move() {
    // Whole millimetres and almost no tolerance: few rounded arcs survive.
    let (cp, job) = linuxcnc(
        "[arcs]\nradius_tolerance = 1e-12\n[words.X]\ndecimals = 0\n[words.Y]\ndecimals = 0\n\
         [words.I]\ndecimals = 0\n[words.J]\ndecimals = 0",
    );
    let w = post(&job, &cp).unwrap().warnings;
    let arcs = of(&w, WarningKind::ArcsAsLines);
    assert!(
        arcs.details.iter().any(|d| d.ends_with(
            "rounded to the post's decimals, it fails the radius check \
             (arcs.radius_tolerance)"
        )),
        "{arcs:?}"
    );
    // The two-turn helix is split into several arcs but is one move.
    if let Some(h) = w.iter().find(|w| w.kind == WarningKind::HelixesAsLines) {
        assert_eq!(h.summary, "helixes written as lines: 1 move in 1 toolpath");
    }
}

#[test]
fn an_arc_too_short_for_the_decimals_warns() {
    let (cp, mut job) = linuxcnc("");
    let r = 0.2;
    let (s, c) = (libm::sin(0.001), libm::cos(0.001));
    let tiny = Segment::Arc {
        a: at(r, 0.0, 0.0),
        b: at(r * c, r * s, 0.0),
        centre: Point3::new(0.0, 0.0, 0.0),
        normal: UnitVec3::Z,
        sweep: 0.001,
        m: info(Motion::Cut, FeedRef::Cut),
    };
    let t = extra(&job, "Tiny", vec![tiny]);
    job.setups[0].toolpaths.push(t);
    let w = post(&job, &cp).unwrap().warnings;
    assert_eq!(
        of(&w, WarningKind::ArcsAsLines).details,
        ["Setup \"Top\", toolpath \"Tiny\": 1 move; it is too short for the post's decimals"]
    );
}

/// Two holes with the link between them at `z`; the R plane is Z2.
fn two_holes(z: f64) -> Vec<Segment> {
    let cycle = CycleParams {
        kind: CycleKind::Drill,
        top_z: 0.0,
        depth_z: -5.0,
        retract_z: 2.0,
        peck: None,
        dwell_s: None,
    };
    let rapid = |a, b| Segment::Line {
        a,
        b,
        m: info(Motion::Rapid, FeedRef::Rapid),
    };
    let hole = |x| Segment::Cycle {
        at: at(x, 0.0, 2.0),
        cycle,
        m: info(Motion::Plunge, FeedRef::Plunge),
    };
    vec![
        rapid(at(0.0, 0.0, 10.0), at(0.0, 0.0, 2.0)),
        hole(0.0),
        rapid(at(0.0, 0.0, 2.0), at(0.0, 0.0, z)),
        rapid(at(0.0, 0.0, z), at(10.0, 0.0, z)),
        rapid(at(10.0, 0.0, z), at(10.0, 0.0, 2.0)),
        hole(10.0),
    ]
}

#[test]
fn a_canned_cycle_that_lowers_a_link_warns() {
    let (cp, mut job) = linuxcnc("");
    let t = extra(&job, "Low", two_holes(2.0));
    job.setups[0].toolpaths.push(t);
    assert!(post(&job, &cp).unwrap().warnings.is_empty());
    let t = extra(&job, "High", two_holes(8.0));
    job.setups[0].toolpaths.push(t);
    let w = post(&job, &cp).unwrap().warnings;
    let l = of(&w, WarningKind::CycleLinksLowered);
    assert_eq!(
        l.summary,
        "links between holes lowered to the R plane: 1 link in 1 toolpath"
    );
}

#[test]
fn an_index_turn_the_post_cannot_make_warns() {
    let (cp, mut job) = linuxcnc("");
    let mut side = job.setups[0].clone();
    side.name = "Side".into();
    side.kind = SetupKind::Indexed;
    side.index_a = Some(90.0);
    job.setups.push(side);
    let w = post(&job, &cp).unwrap().warnings;
    let t = of(&w, WarningKind::IndexTurnsDropped);
    assert_eq!(t.summary, "index turns left out: 1 turn");
    assert_eq!(
        t.details,
        [
            "Setup \"Side\": 1 turn; the post has no rotary axis (rotary.enabled) and no \
          `rotary_index` block, so nothing turns the part"
        ]
    );
}
