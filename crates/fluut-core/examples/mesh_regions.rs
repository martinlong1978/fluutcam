// SPDX-License-Identifier: MIT OR Apache-2.0

//! How long a large STL takes to open, and how much of it is the grouping
//! of its triangles into selectable faces (D03 §1.2).
//!
//! `cargo run --release -p fluut-core --example mesh_regions [steps]`: a
//! ball of `steps` facets round (default 1000: about a million triangles),
//! and a block with a fillet whose faces are cut into as many.

use fluut_topo::region::Regions;
use fluut_topo::synth::{self, Tri, extrude, filleted, sphere};
use std::time::Instant;

/// Cuts every triangle in four, `n` times.
fn finer(mut t: Vec<Tri>, n: usize) -> Vec<Tri> {
    for _ in 0..n {
        t = t
            .iter()
            .flat_map(|&[a, b, c]| {
                let (x, y, z) = (a.lerp(b, 0.5), b.lerp(c, 0.5), c.lerp(a, 0.5));
                [[a, x, z], [x, b, y], [z, y, c], [x, y, z]]
            })
            .collect();
    }
    t
}

fn run(name: &str, t: &[Tri]) {
    let file = synth::stl(t);
    let opts = fluut_io_mesh::Options {
        scale: Some(1.0),
        tol_model: 1e-4,
        limits: fluut_io_mesh::Limits::default(),
    };
    let t0 = Instant::now();
    let m = match fluut_io_mesh::read_stl(&file, &opts) {
        Ok(m) => m.body,
        Err(e) => return eprintln!("{name}: {e}"),
    };
    let read = t0.elapsed();
    let t0 = Instant::now();
    let r = Regions::group(&m.positions, &m.tris);
    let group = t0.elapsed();
    let t0 = Instant::now();
    let mut bodies = fluut_topo::mesh::to_breps(&m);
    for b in &mut bodies {
        fluut_topo::pcurve::compute(b);
    }
    // `to_breps` groups too.
    let open = read + t0.elapsed();
    eprintln!(
        "{name}: {} triangles, {} faces to pick; grouping {:.2} s of {:.2} s to open ({:.0} %)",
        m.tris.len(),
        r.len(),
        group.as_secs_f64(),
        open.as_secs_f64(),
        100.0 * group.as_secs_f64() / open.as_secs_f64()
    );
}

fn main() {
    let steps = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(1000);
    run("ball", &sphere(50.0, steps));
    let block = extrude(&filleted(120.0, 60.0, 5.0, 18), 80.0);
    let mut cuts = 0;
    while block.len() << (2 * cuts) < steps * steps {
        cuts += 1;
    }
    run("block", &finer(block, cuts));
}
