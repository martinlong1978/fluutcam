// SPDX-License-Identifier: MIT OR Apache-2.0

//! A chamfer of all edges of a plate with the side `auto` (D20 §6), held by
//! the simulation against the part as it should be afterwards.

#[allow(dead_code, unused_imports)]
#[path = "../../fluut-cam/tests/support/mod.rs"]
mod support;

use fluut_cam::calculate;
use fluut_cam::geometry::SetupGeometry;
use fluut_core::fluut_sim::{
    Against, Check, Feeds, Kinematics, Program, Quiet, Settings, Simulation, Stock as Block,
};
use fluut_core::sim::{DropPart, assembly};
use fluut_geom::Point3;
use fluut_path::ToolpathResult;
use support::cam::{Stock, input_of, tool, tp};
use support::chamfered::Plate;
use support::parts::Rng;

fn simulate(result: &ToolpathResult, block: Block, part: &SetupGeometry) -> Simulation {
    let (part, blind) = DropPart::new(part);
    assert!(blind.is_none());
    let programs = [Program {
        id: "chamfer".into(),
        way: None,
        result,
        tool: assembly(&tool("v90")).unwrap(),
        feeds: Feeds::all(1000.0),
    }];
    let settings = Settings {
        res: 0.25,
        rotary: false,
        kinematics: Kinematics::default(),
        tol: 0.05,
    };
    let against = Some(Against::Top(&part));
    Simulation::run_against(block, None, &programs, &settings, against, &Quiet).unwrap()
}

/// `nx` × `ny` shapes, half raised and half openings: one pick of them all
/// and of the outline, no side set.
fn plate(seed: u64, nx: usize, ny: usize) {
    let p = Plate::random(&mut Rng::new(seed), nx, ny);
    let (sharp, cut) = (p.sharp(), p.chamfered(1.0));
    let walls: Vec<String> = (0..p.shapes.len())
        .map(Some)
        .chain([None])
        .flat_map(|i| p.walls(i))
        .map(|w| format!("{{ face = \"{w}\" }}"))
        .collect();
    let t = tp(
        "chamfer_2d",
        "v90",
        &format!("[geometry]\ndrive_faces = [{}]\n", walls.join(", ")),
    );
    let (min, max) = ([0.0; 3], [p.size[0], p.size[1], 13.0]);
    let tool = tool("v90");
    let input = input_of(&sharp, &t, &tool, Stock::new(min, max), None);
    let r = calculate(&input).unwrap().result;

    let gouges = |s: &Simulation| {
        (s.findings.iter())
            .filter(|f| f.check == Check::Gouge)
            .count()
    };
    let block = || Block::Box {
        min: Point3::new(min[0], min[1], min[2]),
        max: Point3::new(max[0], max[1], max[2]),
    };
    let s = simulate(&r, block(), &cut);
    assert!(s.findings.is_empty(), "seed {seed}: {:?}", s.findings);
    // The simulation does see these cuts: the part with sharp edges is less
    // by the chamfers.
    let s = simulate(&r, block(), &sharp);
    assert!(gouges(&s) > 0, "seed {seed}");
}

#[test]
fn simulate_finds_no_gouge_in_a_plate_of_a_hundred_shapes() {
    plate(1, 10, 10);
}

#[test]
fn simulate_finds_no_gouge_in_random_plates() {
    for seed in 2..6 {
        plate(seed, 4, 3);
    }
}
