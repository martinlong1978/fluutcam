// SPDX-License-Identifier: MIT OR Apache-2.0

//! The viewport (D13 §5): orbit camera and `wgpu` renderer. The widget that
//! shows it is in `ui::viewport`.

pub mod bias;
pub mod camera;
pub mod cube;
pub mod render;

pub use camera::Camera;
pub use render::{FrameState, Pick, PickMask, Renderer, Tints};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::CalcTargets;
    use crate::session::tests::opened;

    /// Renders the boss project headless and picks a face and the background.
    /// Skips when the machine has no `wgpu` adapter.
    #[test]
    fn render_and_pick() {
        let Some((device, queue)) = render::headless() else {
            eprintln!("no wgpu adapter: render_and_pick skipped");
            return;
        };
        let mut j = opened("boss");
        j.calculate(CalcTargets::All);
        j.wait();
        let s = j.snapshot.clone().unwrap();
        let scene = &s.scenes["s1"];
        let mut r = Renderer::new(&device);
        r.set_scene(&device, &scene.mesh, &scene.edges, scene.stock.as_ref());
        r.set_toolpaths(&device, &[s.paths.get("t1").map(|p| &p.lines)]);
        let (w, h) = (320, 240);
        assert!(r.ensure_size(&device, w, h));
        assert!(!r.ensure_size(&device, w, h));
        // Frame the model only, so the middle of the view is a face.
        let mut b = crate::scene::Bounds::EMPTY;
        for p in &scene.mesh.positions {
            b.add(*p);
        }
        let mut camera = Camera::fit(Some(&b));
        camera.yaw = 0.3;
        camera.pitch = 1.2;
        let f = FrameState {
            camera,
            dark: true,
            face: None,
            toolpath: None,
            stock_colour: Default::default(),
            section: None,
        };
        r.render(&device, &queue, &f);
        let centre = r.pick(&device, &queue, &f, w / 2, h / 2);
        assert!(
            matches!(centre, Pick::Face(_) | Pick::Toolpath(0)),
            "{centre:?}"
        );
        assert_eq!(r.pick(&device, &queue, &f, 0, 0), Pick::None);
        assert_eq!(r.pick(&device, &queue, &f, w + 5, 0), Pick::None);
        // With the simulated stock shown the faces are hidden and not
        // pickable; the toolpath still is.
        j.simulate("s1");
        j.wait();
        while j.frame.is_none() {
            assert!(j.wait_event());
        }
        let blocks = j.frame.clone().unwrap().blocks.clone().unwrap();
        assert_eq!(r.set_stock(&device, Some(&blocks)), blocks.len());
        // The same blocks again: nothing to upload.
        assert_eq!(r.set_stock(&device, Some(&blocks)), 0);
        r.render(&device, &queue, &f);
        let centre = r.pick(&device, &queue, &f, w / 2, h / 2);
        assert!(!matches!(centre, Pick::Face(_)), "{centre:?}");
        assert_eq!(r.set_stock(&device, None), 1);
    }

    /// What is split over many small buffers (#231) is drawn and picked as
    /// from one: faces, edges, hidden and tinted ones, toolpaths, the
    /// section outline and the simulated stock.
    #[test]
    fn small_buffers_give_the_same_pictures_and_picks() {
        let Some((device, queue)) = render::headless() else {
            eprintln!("no wgpu adapter: small_buffers skipped");
            return;
        };
        let mut j = opened("boss");
        j.calculate(CalcTargets::All);
        j.wait();
        j.simulate("s1");
        j.wait();
        while j.frame.is_none() {
            assert!(j.wait_event());
        }
        let blocks = j.frame.clone().unwrap().blocks.clone().unwrap();
        let s = j.snapshot.clone().unwrap();
        let scene = &s.scenes["s1"];
        let (w, h) = (320, 240);
        let mut camera = Camera::fit(scene.bounds.as_ref());
        camera.pitch = 0.9;
        let f = FrameState {
            camera,
            dark: true,
            face: None,
            toolpath: None,
            stock_colour: Default::default(),
            section: None,
        };
        // Every buffer takes 64 KiB or more on some graphics cards, and the
        // stock is some megabytes: its buffers are not cut as small.
        const STOCK: u64 = 16 * 1024;
        let large = blocks.iter().filter(|b| b.indices.len() as u64 * 4 > STOCK);
        assert!(large.count() > 1);
        let shots = |limit: u64| {
            let mut r = Renderer::new(&device);
            r.limit_buffers(&device, limit);
            r.set_scene(&device, &scene.mesh, &scene.edges, scene.stock.as_ref());
            r.set_toolpaths(&device, &[s.paths.get("t1").map(|p| &p.lines)]);
            r.set_section_lines(&device, &scene.edges.points[..200]);
            r.ensure_size(&device, w, h);
            let mut out = Vec::new();
            let mut picks = Vec::new();
            let mut shoot = |r: &mut Renderer| {
                r.render(&device, &queue, &f);
                out.push(r.read_pixels(&device, &queue).unwrap());
                for y in (20..h).step_by(20) {
                    for x in (20..w).step_by(20) {
                        picks.push(r.pick_masked(&device, &queue, &f, x, y, PickMask::SHEET));
                    }
                }
            };
            shoot(&mut r);
            let hide = |n: usize| (0..n).map(|i| i % 3 == 1).collect();
            r.set_hidden(hide(scene.faces.len()), hide(scene.edge_ids.len()));
            r.set_tints(Tints {
                faces: (0..scene.faces.len() as u32).step_by(3).collect(),
                edges: (0..scene.edge_ids.len() as u32).step_by(2).collect(),
                hover_face: Some(2),
                hover_edges: vec![3, 5],
            });
            shoot(&mut r);
            r.limit_buffers(&device, limit.max(STOCK));
            r.set_stock(&device, Some(&blocks));
            shoot(&mut r);
            (out, picks)
        };
        let whole = shots(u64::MAX);
        assert!(whole.1.iter().any(|p| matches!(p, Pick::Face(_))));
        assert!(whole.1.iter().any(|p| matches!(p, Pick::Edge(_))));
        for limit in [1024, 4096] {
            let cut = shots(limit);
            for (k, (a, b)) in whole.0.iter().zip(&cut.0).enumerate() {
                assert!(a == b, "picture {k} with buffers of {limit} bytes");
            }
            assert_eq!(whole.1, cut.1, "picks with buffers of {limit} bytes");
        }
    }

    /// An out of date toolpath (#109) is drawn fainter than a current one,
    /// in both themes, selected or not, and can still be picked.
    #[test]
    fn stale_toolpaths_are_faded() {
        let Some((device, queue)) = render::headless() else {
            eprintln!("no wgpu adapter: stale_toolpaths_are_faded skipped");
            return;
        };
        let mut j = opened("boss");
        j.calculate(CalcTargets::All);
        j.wait();
        let s = j.snapshot.clone().unwrap();
        let path = &s.paths["t1"];
        let mut r = Renderer::new(&device);
        let (w, h) = (320, 240);
        r.ensure_size(&device, w, h);
        let mut camera = Camera::fit(path.bounds.as_ref());
        camera.pitch = 1.5;
        for dark in [true, false] {
            let f = |toolpath| FrameState {
                camera,
                dark,
                face: None,
                toolpath,
                stock_colour: Default::default(),
                section: None,
            };
            // How far the picture is from the empty background, in all.
            let contrast = |r: &mut Renderer, stale: Option<bool>, sel: Option<(u32, u32)>| {
                r.set_toolpaths(&device, &[]);
                r.render(&device, &queue, &f(None));
                let empty = r.read_pixels(&device, &queue).unwrap();
                r.set_toolpaths(&device, &[Some(&path.lines)]);
                r.set_stale(stale.into_iter().collect());
                r.render(&device, &queue, &f(sel));
                let px = r.read_pixels(&device, &queue).unwrap();
                px.iter()
                    .zip(&empty)
                    .flat_map(|(a, b)| (0..3).map(|i| u64::from(a[i].abs_diff(b[i]))))
                    .sum::<u64>()
            };
            let current = contrast(&mut r, None, None);
            assert_eq!(contrast(&mut r, Some(false), None), current);
            let stale = contrast(&mut r, Some(true), None);
            let selected = contrast(&mut r, Some(true), Some((0, 1)));
            assert!(stale > 0, "still drawn");
            assert!(stale * 10 < current * 7, "{dark}: {stale} of {current}");
            assert!(
                stale < selected && selected < current,
                "{dark}: {stale} {selected} {current}"
            );
            let hit = (0..h)
                .step_by(2)
                .flat_map(|y| (0..w).step_by(2).map(move |x| (x, y)))
                .any(|(x, y)| r.pick(&device, &queue, &f(None), x, y) == Pick::Toolpath(0));
            assert!(hit, "picked");
        }
    }

    /// Picks an edge and a face of the boss from above, then tints them:
    /// the tinted pixels appear without an upload. Skips without an adapter.
    #[test]
    fn edges_pick_by_id_and_highlights_tint() {
        let Some((device, queue)) = render::headless() else {
            eprintln!("no wgpu adapter: edges_pick_by_id_and_highlights_tint skipped");
            return;
        };
        let j = opened("boss");
        let s = j.snapshot.clone().unwrap();
        let scene = &s.scenes["s1"];
        let mut r = Renderer::new(&device);
        r.set_scene(&device, &scene.mesh, &scene.edges, None);
        let (w, h) = (320, 240);
        r.ensure_size(&device, w, h);
        let mut camera = Camera::fit(scene.bounds.as_ref());
        camera.pitch = 1.5;
        let f = FrameState {
            camera,
            dark: true,
            face: None,
            toolpath: None,
            stock_colour: Default::default(),
            section: None,
        };
        r.render(&device, &queue, &f);
        let orange = |r: &Renderer| {
            r.read_pixels(&device, &queue)
                .unwrap()
                .iter()
                .filter(|p| i32::from(p[0]) > i32::from(p[2]) + 60)
                .count()
        };
        assert_eq!(orange(&r), 0);
        // Sweep the view for a face and for an edge.
        let (mut face, mut edge) = (None, None);
        let all = PickMask {
            faces: true,
            edges: true,
            toolpaths: false,
        };
        for y in (0..h).step_by(6) {
            for x in (0..w).step_by(6) {
                match r.pick_masked(&device, &queue, &f, x, y, all) {
                    Pick::Face(i) => face = face.or(Some(i)),
                    Pick::Edge(i) => edge = edge.or(Some(i)),
                    _ => {}
                }
            }
        }
        let (face, edge) = (face.expect("a face"), edge.expect("an edge"));
        assert!((edge as usize) < scene.edge_ids.len());
        assert!(r.set_tints(Tints {
            faces: vec![face],
            edges: Vec::new(),
            ..Tints::default()
        }));
        r.render(&device, &queue, &f);
        let tinted = orange(&r);
        assert!(tinted > 50, "{tinted}");
        assert!(r.set_tints(Tints {
            edges: vec![edge],
            ..Tints::default()
        }));
        assert!(!r.set_tints(Tints {
            edges: vec![edge],
            ..Tints::default()
        }));
        r.render(&device, &queue, &f);
        assert!(orange(&r) > 0);
        // The view pick still ignores edges.
        let p = r.pick(&device, &queue, &f, w / 2, h / 2);
        assert!(!matches!(p, Pick::Edge(_)), "{p:?}");
    }

    /// Renders the simulated stock of `plate2d` from above, plain and by
    /// rest class. After the first toolpath the uncut stock shows blue
    /// (above tolerance); at the end the score line and chamfer, which the
    /// flat model does not have, show vermillion (gouge). Plain stock has
    /// neither. Skips without a `wgpu` adapter.
    #[test]
    fn stock_coloured_by_rest_material() {
        use crate::vm::playback::StockColour;
        let Some((device, queue)) = render::headless() else {
            eprintln!("no wgpu adapter: stock_coloured_by_rest_material skipped");
            return;
        };
        let mut j = opened("plate2d");
        j.simulate("s1");
        j.wait();
        while j.frame.is_none() {
            assert!(j.wait_event());
        }
        let s = j.snapshot.clone().unwrap();
        let scene = &s.scenes["s1"];
        let end = j.frame.clone().unwrap().blocks.clone().unwrap();
        j.scrub("s1", s.sims["s1"].clips[0].end);
        while j.scrubbing > 0 {
            assert!(j.wait_event());
        }
        let first = j.frame.clone().unwrap().blocks.clone().unwrap();
        let mut r = Renderer::new(&device);
        r.set_scene(&device, &scene.mesh, &scene.edges, None);
        let (w, h) = (320, 240);
        r.ensure_size(&device, w, h);
        let mut camera = Camera::fit(scene.bounds.as_ref());
        camera.pitch = 1.5;
        let count = |r: &mut Renderer, colour| {
            let f = FrameState {
                camera,
                dark: true,
                face: None,
                toolpath: None,
                stock_colour: colour,
                section: None,
            };
            r.render(&device, &queue, &f);
            let px = r.read_pixels(&device, &queue).unwrap();
            let blue = px
                .iter()
                .filter(|p| i32::from(p[2]) > i32::from(p[0]) + 60 && p[2] > p[1])
                .count();
            let red = px
                .iter()
                .filter(|p| i32::from(p[0]) > i32::from(p[2]) + 60 && p[0] > p[1])
                .count();
            (blue, red)
        };
        r.set_stock(&device, Some(&first));
        let (blue, _) = count(&mut r, StockColour::Rest);
        assert!(blue > 500, "after the first toolpath: {blue} blue");
        r.set_stock(&device, Some(&end));
        let (_, red) = count(&mut r, StockColour::Rest);
        assert!(red > 20, "at the end: {red} red");
        let (blue, red) = count(&mut r, StockColour::Plain);
        assert!(blue == 0 && red == 0, "plain: {blue} blue, {red} red");
    }

    /// A rotary toolpath picks where it is drawn (#44): a point of its
    /// wrapped drawing below the rotary axis picks it, and the same pixel
    /// misses its machine drawing, which stays above the axis. Skips
    /// without an adapter.
    #[test]
    fn rotary_toolpaths_pick_where_they_are_drawn() {
        use crate::scene::{Lines, Mesh, PathFrame};
        let Some((device, queue)) = render::headless() else {
            eprintln!("no wgpu adapter: rotary_toolpaths_pick_where_they_are_drawn skipped");
            return;
        };
        let mut j = opened("shaft");
        j.calculate(CalcTargets::Toolpaths(vec!["t3".into()]));
        j.wait();
        let s = j.snapshot.clone().unwrap();
        let path = &s.paths["t3"];
        let mut r = Renderer::new(&device);
        r.set_scene(&device, &Mesh::default(), &Lines::default(), None);
        let (w, h) = (320, 240);
        r.ensure_size(&device, w, h);
        // Look from the front (-Y), so Z is up on the screen.
        let mut camera = Camera::fit(path.bounds.as_ref());
        camera.yaw = -std::f32::consts::FRAC_PI_2;
        camera.pitch = 0.0;
        let f = FrameState {
            camera,
            dark: true,
            face: None,
            toolpath: None,
            stock_colour: Default::default(),
            section: None,
        };
        // The lowest point of the wrapped drawing, under the axis.
        let low = path
            .lines
            .points
            .iter()
            .copied()
            .min_by(|a, b| a[2].total_cmp(&b[2]))
            .unwrap();
        assert!(low[2] < -5.0, "{low:?}");
        let size = glam::Vec2::new(w as f32, h as f32);
        let at = camera.project(glam::Vec3::from(low), size).unwrap();
        let near = |r: &mut Renderer| {
            let mut hit = false;
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let (x, y) = ((at.x as i32 + dx) as u32, (at.y as i32 + dy) as u32);
                    hit |= r.pick(&device, &queue, &f, x, y) == Pick::Toolpath(0);
                }
            }
            hit
        };
        r.set_toolpaths(&device, &[Some(path.get(PathFrame::Part))]);
        r.render(&device, &queue, &f);
        assert!(near(&mut r));
        r.set_toolpaths(&device, &[Some(path.get(PathFrame::Machine))]);
        r.render(&device, &queue, &f);
        assert!(!near(&mut r));
    }

    /// A section cuts the faces away on its side, so a pick goes through
    /// them, and shows the inside in the cap colour with an outline; a
    /// hidden body is neither drawn nor picked (#61). Skips without an
    /// adapter.
    #[test]
    fn sections_and_hidden_bodies_are_not_drawn_or_picked() {
        let Some((device, queue)) = render::headless() else {
            eprintln!(
                "no wgpu adapter: sections_and_hidden_bodies_are_not_drawn_or_picked skipped"
            );
            return;
        };
        let j = opened("block");
        let s = j.snapshot.clone().unwrap();
        let scene = &s.scenes["s1"];
        let mut r = Renderer::new(&device);
        r.set_scene(&device, &scene.mesh, &scene.edges, None);
        let (w, h) = (320, 240);
        r.ensure_size(&device, w, h);
        let b = crate::scene::Bounds::of(&scene.mesh.positions);
        let mut camera = Camera::fit(Some(&b));
        camera.pitch = 1.5;
        let mut f = FrameState {
            camera,
            dark: true,
            face: None,
            toolpath: None,
            stock_colour: Default::default(),
            section: None,
        };
        let top = r.pick(&device, &queue, &f, w / 2, h / 2);
        let Pick::Face(top) = top else {
            panic!("{top:?}");
        };
        // A plane just under the top: the top face is cut away, and what is
        // under the middle is another face or nothing.
        let z = b.max[2] - 0.5;
        f.section = Some([0.0, 0.0, 1.0, z]);
        r.render(&device, &queue, &f);
        let under = r.pick(&device, &queue, &f, w / 2, h / 2);
        assert_ne!(under, Pick::Face(top));
        // Inside, through the cut: the flat cap colour.
        let slate = r
            .read_pixels(&device, &queue)
            .unwrap()
            .iter()
            .filter(|p| {
                p[0].abs_diff(0x56) < 4 && p[1].abs_diff(0x5D) < 4 && p[2].abs_diff(0x68) < 4
            })
            .count();
        assert!(slate > 1000, "{slate} cap pixels");
        let mid = crate::vm::section::outline(&scene.mesh, &[], f.section.unwrap());
        assert!(!mid.is_empty());
        r.set_section_lines(&device, &mid);
        r.render(&device, &queue, &f);
        let amber = r
            .read_pixels(&device, &queue)
            .unwrap()
            .iter()
            .filter(|p| p[0] > 200 && p[1] > 130 && p[2] < 90)
            .count();
        assert!(amber > 20, "{amber} outline pixels");
        // Flipped: the top half stays.
        f.section = Some([0.0, 0.0, -1.0, -z]);
        assert_eq!(r.pick(&device, &queue, &f, w / 2, h / 2), Pick::Face(top));
        // The whole body hidden: nothing to pick, nothing drawn but the
        // background.
        f.section = None;
        let faces = vec![true; scene.faces.len()];
        let edges = vec![true; scene.edge_ids.len()];
        assert!(r.set_hidden(faces.clone(), edges.clone()));
        assert!(!r.set_hidden(faces, edges));
        r.set_section_lines(&device, &[]);
        assert_eq!(r.pick(&device, &queue, &f, w / 2, h / 2), Pick::None);
        assert!(r.set_hidden(Vec::new(), Vec::new()));
        assert_eq!(r.pick(&device, &queue, &f, w / 2, h / 2), Pick::Face(top));
    }

    /// A section cuts the simulated stock too, so the inside of a pocket
    /// shows after Simulate: from above, a plane through the middle of the
    /// stock shows its inside in the flat cap colour; flipped, the top of
    /// the stock is whole again (#61). Skips without an adapter.
    #[test]
    fn sections_cut_the_simulated_stock() {
        let Some((device, queue)) = render::headless() else {
            eprintln!("no wgpu adapter: sections_cut_the_simulated_stock skipped");
            return;
        };
        let mut j = opened("plate2d");
        j.simulate("s1");
        j.wait();
        while j.frame.is_none() {
            assert!(j.wait_event());
        }
        let s = j.snapshot.clone().unwrap();
        let scene = &s.scenes["s1"];
        let blocks = j.frame.clone().unwrap().blocks.clone().unwrap();
        let mut r = Renderer::new(&device);
        r.set_scene(&device, &scene.mesh, &scene.edges, None);
        r.set_stock(&device, Some(&blocks));
        let (w, h) = (320, 240);
        r.ensure_size(&device, w, h);
        let stock = scene.stock.expect("a stock box");
        let mut camera = Camera::fit(Some(&stock));
        camera.pitch = 1.5;
        let z = 0.5 * (stock.min[2] + stock.max[2]);
        let mut slate = |section| {
            let f = FrameState {
                camera,
                dark: true,
                face: None,
                toolpath: None,
                stock_colour: Default::default(),
                section,
            };
            r.render(&device, &queue, &f);
            r.read_pixels(&device, &queue)
                .unwrap()
                .iter()
                .filter(|p| {
                    p[0].abs_diff(0x56) < 4 && p[1].abs_diff(0x5D) < 4 && p[2].abs_diff(0x68) < 4
                })
                .count()
        };
        let whole = slate(None);
        assert!(whole < 300, "{whole} cap pixels with no section");
        let cut = slate(Some([0.0, 0.0, 1.0, z]));
        assert!(cut > 2000, "{cut} cap pixels through the cut stock");
        let flipped = slate(Some([0.0, 0.0, -1.0, -z]));
        assert!(flipped < 300, "{flipped} cap pixels with the top kept");
    }

    /// The flat view stays clear round what it draws, and shows a toolpath
    /// over the artwork that is above it. Skips without an adapter.
    #[test]
    fn the_flat_view_is_clear_and_has_the_toolpaths_on_top() {
        use crate::scene::{Bounds, Lines, Mesh};
        let Some((device, queue)) = render::headless() else {
            eprintln!("no wgpu adapter: the_flat_view_is_clear skipped");
            return;
        };
        let line = |z: f32| vec![[10.0, 24.83, z], [90.0, 24.83, z]];
        let mut wire = Lines::default();
        wire.edge(&line(0.0), 1);
        let path = Lines {
            points: line(-6.0),
            tag: vec![1; 2],
            ..Lines::default()
        };
        let sheet = Bounds {
            min: [0.0, 0.0, -18.0],
            max: [100.0, 50.0, 0.0],
        };
        let (w, h) = (300, 150);
        let size = glam::Vec2::new(300.0, 150.0);
        let mut f = FrameState {
            camera: Camera::fit_flat(Some(&sheet), size, 0.0),
            dark: true,
            face: None,
            toolpath: None,
            stock_colour: Default::default(),
            section: None,
        };
        let mut r = Renderer::new(&device);
        r.set_scene(&device, &Mesh::default(), &wire, None);
        r.set_toolpaths(&device, &[Some(&path)]);
        r.ensure_size(&device, w, h);
        let mask = PickMask::SHEET;
        let hit = |r: &mut Renderer, f: &FrameState| {
            r.pick_masked(&device, &queue, f, w / 2, h / 2, mask)
        };
        r.render(&device, &queue, &f);
        let all = r.read_pixels(&device, &queue).unwrap();
        assert_eq!(all[0], [0; 4]);
        assert!(all.iter().any(|p| p[3] > 250));
        // Orange, and no amber of the artwork (green 0xB1) on the line.
        let row = |y: u32| (0..w).map(move |x| (y * w + x) as usize);
        let greens = (h / 2 - 2..h / 2 + 2)
            .flat_map(row)
            .map(|i| all[i][1])
            .max();
        assert!(greens.is_some_and(|g| g < 0x80), "{greens:?}");
        assert_eq!(hit(&mut r, &f), Pick::Toolpath(0));
        // While the user draws, the artwork under it is what counts.
        let draw = r.pick_masked(&device, &queue, &f, w / 2, h / 2, PickMask::DRAW);
        assert_eq!(draw, Pick::Edge(0));
        // In 3D from the same side the artwork is in front.
        f.camera = f.camera.from_above();
        assert_eq!(hit(&mut r, &f), Pick::Edge(0));
    }
}
