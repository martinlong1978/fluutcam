// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every move written differently from the toolpath gives a grouped warning
//! (#91), checked on the reference suite with the built-in posts. Links
//! between holes (#99) and index turns (#100) are never written lower or
//! left out: they are written as the toolpath has them, or refused.

use fluut_geom::{BSplineCurve3, Point3, UnitVec3, Vec3};
use fluut_model::DefRef;
use fluut_path::{
    AxisPos, CycleKind, CycleParams, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment,
    ToolpathResult,
};
use fluut_post::builtin::{BUILTIN_POSTS, builtin_store};
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{
    Capability, CompiledPost, EmitError, Post, PostJob, PostWarning, Provenance, SetupKind,
    ToolpathJob, WarningKind, post, resolve_post,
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
    let mut job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, "test/p"));
    // Without the warning that the machine must be homed (#172).
    job.machine.homed = false;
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
            // A post without arcs or cycles warns for those alone, and grbl
            // for the mist coolant and the optional stop it has not (#83).
            assert!(
                w.iter().all(|w| matches!(
                    w.kind,
                    WarningKind::ArcsAsLines
                        | WarningKind::HelixesAsLines
                        | WarningKind::CoolantDropped
                        | WarningKind::OptionalStopsAsStops
                        // Between work offsets, for the posts that need the
                        // machine's Z travel (#195): it gives none.
                        | WarningKind::RetractsInWorkCoordinates
                        // The reference machine is homed (#172).
                        | WarningKind::MachineCoordinates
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
        s.summary(),
        "splines written as lines: 3 moves in 2 toolpaths"
    );
    assert_eq!(
        s.details()[0],
        "Setup \"Top\", toolpath \"Curves\": 2 moves; FluutCAM writes no spline codes"
    );
    let arcs = of(&w, WarningKind::ArcsAsLines);
    assert_eq!(
        arcs.summary(),
        "arcs written as lines: 2 moves in 2 toolpaths"
    );
    assert_eq!(
        arcs.details(),
        [
            "Setup \"Top\", toolpath \"Tilted\": 1 move; \
             the arc is in a tilted plane, which G2 and G3 cannot write",
            "Setup \"Top\", toolpath \"Rapid\": 1 move; \
             it is a rapid move, and G2 and G3 move only at a feed",
        ]
    );
    let helix = of(&w, WarningKind::HelixesAsLines);
    assert_eq!(
        helix.summary(),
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
        arcs.details().iter().any(|d| d.ends_with(
            "rounded to the post's decimals, it fails the radius check \
             (arcs.radius_tolerance)"
        )),
        "{arcs:?}"
    );
    // The two-turn helix is split into several arcs but is one move.
    if let Some(h) = w.iter().find(|w| w.kind == WarningKind::HelixesAsLines) {
        assert_eq!(
            h.summary(),
            "helixes written as lines: 1 move in 1 toolpath"
        );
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
        of(&w, WarningKind::ArcsAsLines).details(),
        ["Setup \"Top\", toolpath \"Tiny\": 1 move; it is too short for the post's decimals"]
    );
}

/// Two holes, at X0 and X10, with the link between them through `via`;
/// the R plane is Z2.
fn two_holes(via: &[[f64; 3]]) -> Vec<Segment> {
    let cycle = CycleParams {
        kind: CycleKind::Drill,
        top_z: 0.0,
        depth_z: -5.0,
        retract_z: 2.0,
        peck: None,
        dwell_s: None,
    };
    let hole = |x| Segment::Cycle {
        at: at(x, 0.0, 2.0),
        cycle,
        m: info(Motion::Plunge, FeedRef::Plunge),
    };
    let rapid = |p: [f64; 3]| Segment::Line {
        a: at(p[0], p[1], p[2]),
        b: at(p[0], p[1], p[2]),
        m: info(Motion::Rapid, FeedRef::Rapid),
    };
    let mut segs = vec![rapid([0.0, 0.0, 10.0]), hole(0.0)];
    segs.extend(via.iter().map(|&p| rapid(p)));
    segs.extend([rapid([10.0, 0.0, 2.0]), hole(10.0)]);
    segs
}

/// The lines of the first file from toolpath `name`'s comment to the
/// cycle's end.
fn holes_text(job: &PostJob, cp: &CompiledPost, name: &str) -> Vec<String> {
    let out = post(job, cp).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let lines: Vec<String> = out.files[0].lines().map(str::to_owned).collect();
    let from = lines
        .iter()
        .position(|l| l == &format!("({name})"))
        .unwrap();
    let to = from + lines[from..].iter().rposition(|l| l == "G80").unwrap();
    lines[from + 1..=to].to_vec()
}

#[test]
fn a_canned_cycle_goes_between_holes_at_the_r_plane_only_when_the_toolpath_does() {
    let (cp, mut job) = linuxcnc("");
    let t = extra(&job, "Low", two_holes(&[[0.0, 0.0, 2.0], [5.0, 0.0, 2.0]]));
    job.setups[0].toolpaths = vec![t];
    let low = holes_text(&job, &cp, "Low");
    assert_eq!(&low[low.len() - 2..], ["X10", "G80"], "{low:?}");
}

#[test]
fn a_canned_cycle_keeps_a_higher_link_between_holes() {
    let (cp, mut job) = linuxcnc("");
    let t = extra(
        &job,
        "High",
        two_holes(&[[0.0, 0.0, 8.0], [10.0, 0.0, 8.0]]),
    );
    job.setups[0].toolpaths = vec![t];
    let high = holes_text(&job, &cp, "High");
    // The cycle ends, the link is written as it is, and a new cycle starts.
    let n = high.len();
    assert_eq!(high[n - 6], "G80", "{high:?}");
    assert_eq!(high[n - 5], "G0 X0 Y0 Z8", "{high:?}");
    assert_eq!(high[n - 4], "G0 X10", "{high:?}");
    assert_eq!(high[n - 3], "G0 Z2", "{high:?}");
    assert!(high[n - 2].starts_with("G99 G81 Z-5 R2"), "{high:?}");
    assert_eq!(high[n - 1], "G80", "{high:?}");
}

#[test]
fn a_canned_cycle_keeps_a_link_at_the_r_plane_that_goes_round_something() {
    let (cp, mut job) = linuxcnc("");
    // At the R plane, but not straight from hole to hole.
    let t = extra(
        &job,
        "Round",
        two_holes(&[[0.0, 0.0, 2.0], [5.0, 5.0, 2.0]]),
    );
    job.setups[0].toolpaths = vec![t];
    let round = holes_text(&job, &cp, "Round");
    let n = round.len();
    assert_eq!(round[n - 5], "G80", "{round:?}");
    assert_eq!(round[n - 4], "G0 X5 Y5 Z2", "{round:?}");
    assert_eq!(round[n - 3], "G0 X10 Y0", "{round:?}");
    assert!(round[n - 2].starts_with("G99 G81 Z-5 R2"), "{round:?}");
}

/// The reference job with an indexed Setup "Side" at `a` degrees added.
fn with_side(job: &mut PostJob, a: f64) {
    let mut side = job.setups[0].clone();
    side.name = "Side".into();
    side.kind = SetupKind::Indexed;
    side.index_a = Some(a);
    job.setups.push(side);
}

#[test]
fn an_index_turn_the_post_cannot_make_is_refused() {
    let (cp, mut job) = linuxcnc("");
    with_side(&mut job, 90.0);
    let e = post(&job, &cp).unwrap_err();
    let EmitError::Refused {
        setup,
        toolpath,
        capability,
        ..
    } = &e
    else {
        panic!("{e:?}")
    };
    assert_eq!(
        (setup.as_str(), toolpath, *capability),
        ("Side", &None, Capability::Rotary)
    );
    assert_eq!(
        e.to_string(),
        "Setup \"Side\": cannot post: the Setup is turned to A90, and the post test/p \
         has no A axis (its axes: X, Y, Z); choose a post with a rotary A axis"
    );
}

#[test]
fn an_indexed_setup_that_needs_no_turn_posts_on_a_post_with_no_rotary_axis() {
    for a in [0.0, 360.0, -360.0] {
        let (cp, mut job) = linuxcnc("");
        with_side(&mut job, a);
        let out = post(&job, &cp).unwrap();
        assert!(out.warnings.is_empty(), "{a}: {:?}", out.warnings);
        assert!(!out.files[0].contains(" A"), "{a}");
    }
}
