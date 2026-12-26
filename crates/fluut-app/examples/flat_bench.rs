// SPDX-License-Identifier: MIT OR Apache-2.0

//! The 2D view with a big drawing, against the goals of D19 §5.1: a drag at
//! 60 frames a second and a pick under 10 ms with 5,000 curves.
//!
//! ```text
//! cargo run --release -p fluut-app --example flat_bench -- <sheet.fluut> <work folder> [curves]
//! ```
//!
//! Copies the project to the work folder, places a drawing with `curves`
//! curves on its first Sheet and prints the time of each part of a drag and of
//! a pick. Then it drags the drawing in the real window, without a screen, and
//! prints the time of a whole frame.

use eframe::egui::{Event, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
use fluut_app::FluutApp;
use fluut_app::plane::{Map2, Plane, hit};
use fluut_app::viewport::render::{PickMask, Renderer};
use fluut_app::viewport::{Camera, FrameState};
use fluut_app::vm::Selection;
use fluut_app::vm::artwork::drag::{Dragging, Frame, Grip, Pull};
use fluut_app::vm::artwork::select::{ArtworkSel, Swept, What, swept};
use fluut_app::vm::artwork::snap::Catcher;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type State = Option<FluutApp>;

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn stats(mut v: Vec<Duration>) -> String {
    v.sort();
    let n = v.len();
    let pct = |p: f64| ms(v[((n - 1) as f64 * p).round() as usize]);
    let (half, most, worst) = (pct(0.5), pct(0.95), pct(1.0));
    format!("n={n} p50_ms={half:.3} p95_ms={most:.3} max_ms={worst:.3}")
}

/// The times of `n` runs of `f`.
fn time<T>(n: usize, mut f: impl FnMut(usize) -> T) -> String {
    let one = |i| {
        let t = Instant::now();
        std::hint::black_box(f(i));
        t.elapsed()
    };
    stats((0..n).map(one).collect())
}

/// A drawing of 100 × 60 mm with `n` curves: lines, arcs and splines.
fn drawing(n: usize) -> String {
    // A shape of eight curves in each field.
    let shapes = n.div_ceil(8);
    let columns = ((shapes as f64) * 100.0 / 60.0).sqrt().ceil() as usize;
    let rows = shapes.div_ceil(columns);
    let (w, h) = (100.0 / columns as f64, 60.0 / rows as f64);
    let mut out = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100mm\" height=\"60mm\" \
         viewBox=\"0 0 100 60\" fill=\"none\" stroke=\"black\">\n",
    );
    for k in 0..shapes {
        let (x, y) = ((k % columns) as f64 * w, (k / columns) as f64 * h);
        let at = |u: f64, v: f64| format!("{:.4} {:.4}", x + u * w, y + v * h);
        let r = 0.1 * w;
        out += &format!(
            "<path d=\"M{} L{} A{r:.4} {r:.4} 0 0 1 {} L{} C{} {} {} L{} L{} C{} {} {} Z\"/>\n",
            at(0.1, 0.1),
            at(0.8, 0.1),
            at(0.9, 0.2),
            at(0.9, 0.6),
            at(0.9, 0.8),
            at(0.7, 0.7),
            at(0.6, 0.9),
            at(0.4, 0.9),
            at(0.3, 0.7),
            at(0.2, 0.6),
            at(0.3, 0.5),
            at(0.1, 0.4),
        );
    }
    out + "</svg>\n"
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the work folder");
    for e in std::fs::read_dir(from).expect("the project") {
        let e = e.expect("the project");
        let to = to.join(e.file_name());
        if e.path().is_dir() {
            copy(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).expect("copy");
        }
    }
}

fn app<'a>(h: &'a mut Harness<'static, State>) -> &'a mut FluutApp {
    h.state_mut().as_mut().expect("the window")
}

fn settle(h: &mut Harness<'static, State>) {
    loop {
        h.step();
        let j = &app(h).jobs;
        if !j.is_busy() && !j.has_waiting_edits() && j.snapshot.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(4);
}

fn main() {
    let usage = "usage: flat_bench <sheet.fluut> <work folder> [curves]";
    let mut args = std::env::args().skip(1);
    let project = PathBuf::from(args.next().expect(usage));
    let work = PathBuf::from(args.next().expect(usage)).join("flat_bench");
    let curves: usize = args.next().map_or(5_000, |s| s.parse().expect("curves"));
    copy(project.parent().expect("a folder"), &work);
    let file = work.join("many.svg");
    std::fs::write(&file, drawing(curves)).expect("the drawing");

    // The graphics card, where the tests of the window take software.
    let mut setup = default_wgpu_setup();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(c) = &mut setup {
        c.instance_descriptor.backends = eframe::wgpu::Backends::PRIMARY;
        c.power_preference = eframe::wgpu::PowerPreference::HighPerformance;
        c.native_adapter_selector = None;
    }
    let state = create_render_state(setup, eframe::egui_wgpu::RendererOptions::PREDICTABLE);
    let (device, queue) = (state.device.clone(), state.queue.clone());
    println!("adapter: {}", state.adapter.get_info().name);
    let shared = state.clone();
    let mut h: Harness<'static, State> = Harness::builder()
        .with_size(vec2(1280.0, 880.0))
        .renderer(WgpuTestRenderer::from_render_state(state))
        .build_ui_state(
            move |ui, app: &mut State| {
                app.get_or_insert_with(|| {
                    FluutApp::new(ui.ctx(), Some(shared.clone()), None, Instant::now())
                })
                .frame(ui);
            },
            None,
        );
    h.step();
    let name = project.file_name().expect("a file");
    app(&mut h).jobs.open(work.join(name));
    settle(&mut h);
    let before = app(&mut h).jobs.snapshot.clone().expect("open");
    let sheet = (before.project.setups.iter())
        .find(|s| before.lying.contains_key(&s.id))
        .expect("a Sheet")
        .id
        .clone();
    let t = Instant::now();
    app(&mut h)
        .jobs
        .place_artwork(file, Some("mm".into()), &sheet);
    settle(&mut h);
    let snap = app(&mut h).jobs.snapshot.clone().expect("open");
    let scene = &snap.scenes[&sheet];
    let plane = &scene.plane;
    let (k, piece) = (plane.pieces.iter().enumerate())
        .max_by_key(|(_, p)| p.edges.len())
        .expect("artwork");
    let id = piece.artwork.clone();
    println!(
        "curves={} lines={} place_ms={:.0}",
        piece.edges.len(),
        plane.cells.segs().len(),
        ms(t.elapsed())
    );
    println!(
        "plane (once a scene)      {}",
        time(10, |_| Plane::new(scene))
    );

    // The parts of a drag and of a pick, without the window.
    let c = plane.sheet.expect("a sheet");
    let at = |i: usize| {
        let u = (i * 37 % 101) as f64 / 101.0;
        let v = (i * 53 % 103) as f64 / 103.0;
        [c[0] + u * (c[2] - c[0]), c[1] + v * (c[3] - c[1])]
    };
    let still = vec![Map2::default(); plane.pieces.len()];
    let mut moved = still.clone();
    moved[k] = Map2 {
        o: [3.0, 2.0],
        ..Map2::default()
    };
    println!(
        "pick, all still           {}",
        time(500, |i| hit(scene, &still, at(i), 1.0))
    );
    println!(
        "pick, big one just moved  {}",
        time(500, |i| hit(scene, &moved, at(i), 1.0))
    );
    let by = Swept {
        area: c,
        touches: false,
        add: false,
    };
    let none = Selection::None;
    println!(
        "select by a box           {}",
        time(50, |_| swept(&none, &sheet, (scene, &still), &by))
    );
    let frame = || Frame::of(&snap, &sheet, &[&id], &[]).expect("a frame");
    println!("frame (once a selection)  {}", time(20, |_| frame()));
    // A small one is dragged over the big one, which gives the most to find.
    let small = usize::from(k == 0);
    let small_id = plane.pieces[small].artwork.clone();
    let f = Frame::of(&snap, &sheet, &[&small_id], &[]).expect("a frame");
    let f = f.moved([c[0], c[1]]);
    let others: Vec<Option<Map2>> = (0..plane.pieces.len())
        .map(|i| (i != small).then(Map2::default))
        .collect();
    let mut d = Dragging::new(Grip::Move, f.clone(), f.centre, f.centre);
    println!(
        "drag step with snap       {}",
        time(500, |i| {
            let catcher = Catcher::new(plane, &others, Some(1.0), 1.0);
            d.update(&Pull {
                to: at(i),
                shift: false,
                step: 0.1,
                units: snap.project.units,
                catch: catcher.as_ref(),
            });
        })
    );

    // The graphics card alone, waiting for it each time.
    let mut r = Renderer::new(&device);
    r.set_scene(&device, &scene.mesh, &scene.edges, scene.stock.as_ref());
    r.ensure_size(&device, 1280, 800);
    let size = glam::Vec2::new(1280.0, 800.0);
    let state = FrameState {
        camera: Camera::fit_flat(scene.bounds.as_ref(), size, 20.0),
        dark: true,
        face: None,
        toolpath: None,
        stock_colour: Default::default(),
        section: None,
    };
    let mut draw = |i: usize| {
        let map = Map2 {
            o: [i as f64 * 0.1, 0.0],
            ..Map2::default()
        };
        r.set_moved(vec![(piece.edges.clone(), map)]);
        r.render(&device, &queue, &state);
        let _ = device.poll(eframe::wgpu::PollType::wait_indefinitely());
    };
    draw(0);
    println!("frame on the card         {}", time(100, &mut draw));
    let all = PickMask {
        faces: true,
        edges: true,
        toolpaths: true,
    };
    println!(
        "pick on the card          {}",
        time(50, |i| {
            r.pick_masked(&device, &queue, &state, 400 + i as u32, 400, all)
        })
    );

    // The real window: the big drawing goes round with the pointer.
    app(&mut h).ui.selection = Selection::Artwork(ArtworkSel {
        sheet: Some(sheet.clone()),
        what: What::Whole([id.clone()].into()),
    });
    h.run_steps(5);
    let rect = h.ctx.content_rect();
    let from = Pos2::new(rect.width() * 0.45, rect.height() * 0.48);
    h.event(Event::PointerMoved(from));
    h.step();
    let button = |button, pressed, pos| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    println!("window, nothing happens   {}", time(100, |_| h.step()));
    let mut to = from;
    let mut step = |h: &mut Harness<'static, State>, i: usize| {
        let a = i as f32 * 0.1;
        to = from + 60.0 * vec2(a.cos(), a.sin());
        h.event(Event::PointerMoved(to));
        let t = Instant::now();
        h.step();
        let cpu = t.elapsed();
        let _ = device.poll(eframe::wgpu::PollType::wait_indefinitely());
        (cpu, t.elapsed())
    };
    for (what, b) in [
        ("the view is panned", PointerButton::Secondary),
        ("a step of a drag", PointerButton::Primary),
    ] {
        h.event(button(b, true, from));
        h.step();
        step(&mut h, 0);
        let all: Vec<_> = (0..200).map(|i| step(&mut h, i)).collect();
        let cpu = stats(all.iter().map(|x| x.0).collect());
        println!("window, {what:<18} {cpu}");
        let both = stats(all.iter().map(|x| x.1).collect());
        println!("  and until it is drawn   {both}");
        if b == PointerButton::Secondary {
            h.event(button(b, false, from));
            h.step();
        }
    }
    let t = Instant::now();
    h.event(button(PointerButton::Primary, false, to));
    h.step();
    println!("window, the drag ends     ms={:.1}", ms(t.elapsed()));
    let t = Instant::now();
    settle(&mut h);
    println!("the worker's edit         ms={:.0}", ms(t.elapsed()));
    let after = app(&mut h).jobs.snapshot.clone().expect("open");
    let place = |s: &fluut_app::session::Snapshot| {
        let p = s.project.setup(&sheet).and_then(|s| s.placed(&id));
        p.map(|p| [p.at[0].v, p.at[1].v])
    };
    println!("dragged from {:?} to {:?}", place(&snap), place(&after));
}
