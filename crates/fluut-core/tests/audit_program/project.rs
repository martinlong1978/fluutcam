// SPDX-License-Identifier: MIT OR Apache-2.0

//! Random projects whose fixtures, part and stock are known in the work
//! frame of the program.

use crate::solid::{Body, Fix};
use crate::support::parts::Rng;
use crate::support::step::{Kind, Profile, Writer};
use fluut_core::{PostOptions, Session, SimSettings, Targets};
use fluut_model::library::DefKind;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// A tool: its cutter, its shank from the flutes up, and its holder.
#[derive(Clone, Debug)]
pub struct Tl {
    pub shape: &'static str,
    pub d: f64,
    pub corner: f64,
    pub flute: f64,
    pub shank: f64,
    pub length: f64,
    /// Diameter and length.
    pub holder: (f64, f64),
}

#[derive(Clone, Debug)]
pub struct SetupOf {
    pub head: String,
    pub fixtures: Vec<Fix>,
    pub fixtures_text: String,
}

#[derive(Clone, Debug)]
pub struct PathOf {
    pub setup: usize,
    pub tool: usize,
    pub kind: &'static str,
    pub groups: String,
    pub what: String,
    /// With `control` compensation the tool is its radius beside the path.
    pub aside: bool,
}

/// A pocket (`z` below the top) or a boss, with rounded corners.
#[derive(Clone, Debug)]
pub struct Feat {
    pub c: [f64; 2],
    /// Half sizes.
    pub h: [f64; 2],
    pub r: f64,
    pub z: f64,
    pub faces: Vec<usize>,
    pub cap: Option<usize>,
}

impl Feat {
    fn profile(&self) -> Profile {
        let ([x, y], [w, d]) = (self.c, self.h);
        if self.r >= w.min(d) {
            Profile::circle(x, y, self.r)
        } else {
            Profile::rounded_rect(x - w, y - d, x + w, y + d, self.r)
        }
    }

    /// Distance to the outline, below 0 inside.
    pub fn distance(&self, x: f64, y: f64) -> f64 {
        let q = [
            (x - self.c[0]).abs() - self.h[0] + self.r,
            (y - self.c[1]).abs() - self.h[1] + self.r,
        ];
        libm::hypot(q[0].max(0.0), q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - self.r
    }
}

/// A block with pockets, through holes and bosses, from Z 0 to `top`, in
/// the model's frame.
#[derive(Clone, Debug)]
pub struct Part {
    pub size: [f64; 2],
    pub top: f64,
    pub feats: Vec<Feat>,
}

impl Part {
    /// How deep an upright cylinder of radius `r` with its lower end at
    /// `z`, about `(x, y)`, is in the part: how far it would have to be
    /// thinner, or higher, to be clear.
    pub fn depth(&self, x: f64, y: f64, r: f64, z: f64) -> f64 {
        let out = |v: f64, s: f64| (-v).max(v - s).max(0.0);
        let away = libm::hypot(out(x, self.size[0]), out(y, self.size[1]));
        let mut beside = r - away;
        let mut deep = f64::NEG_INFINITY;
        for f in &self.feats {
            let d = f.distance(x, y);
            if d < 0.0 {
                beside = beside.min(r + d);
            }
            deep = deep.max((r - d.max(0.0)).min(f.z - z));
        }
        deep.max(beside.min(self.top - z))
    }

    /// The height of the part at `(x, y)`.
    pub fn height(&self, x: f64, y: f64) -> f64 {
        (self.feats.iter())
            .find(|f| f.distance(x, y) < 0.0)
            .map_or(self.top, |f| f.z)
    }
}

pub struct Job {
    /// Points on a turned part, in the work frame at A = 0.
    pub points: Vec<[f64; 3]>,
    pub case: u64,
    pub part: Option<Part>,
    /// The stock in the work frame at A = 0.
    pub stock: ([f64; 3], [f64; 3]),
    /// From the model's frame to the work frame.
    pub shift: [f64; 3],
    pub step: String,
    pub four: bool,
    pub tools: Vec<Tl>,
    pub setups: Vec<SetupOf>,
    pub paths: Vec<PathOf>,
}

fn body_id(step: &str) -> String {
    let at = step.find("=MANIFOLD").unwrap();
    step[..at].rsplit('#').next().unwrap().to_owned()
}

impl Job {
    /// The project without the toolpaths of `off`.
    pub fn text(&self, off: Option<&BTreeSet<usize>>) -> String {
        let machine = if self.four {
            "shop/four@1"
        } else {
            "shop/three@1"
        };
        let mut s = format!(
            "format = \"fluut.project/1\"\nname = \"Audit\"\nunits = \"mm\"\nmachine = \"{machine}\"\n\
             [[geometry]]\nid = \"g1\"\npath = \"p.step\"\nkind = \"step\"\n"
        );
        for (i, u) in self.setups.iter().enumerate() {
            let _ = write!(
                s,
                "[[setup]]\nid = \"s{i}\"\nname = \"S{i}\"\nmaterial = \"MDF\"\n{}fixtures = [{}]\n",
                u.head, u.fixtures_text
            );
            for (k, p) in self.paths.iter().enumerate() {
                if p.setup != i || off.is_some_and(|o| o.contains(&k)) {
                    continue;
                }
                let _ = write!(
                    s,
                    "[[setup.toolpath]]\nid = \"t{k}\"\nname = \"T{k} {}\"\ntype = \"{}\"\n\
                     tool = \"shop#t{}\"\n{}",
                    p.kind.replace('_', " "),
                    p.kind,
                    p.tool,
                    p.groups.replace("\n[", "\n[setup.toolpath.")
                );
            }
        }
        s
    }

    fn library(&self) -> String {
        let mut s = String::from("format = \"fluut.tools/1\"\nid = \"shop\"\nname = \"Shop\"\n");
        for (i, t) in self.tools.iter().enumerate() {
            let own = match t.shape {
                "bull" => format!("corner_radius = {}\n", t.corner),
                "v" => "half_angle_deg = 45\ntip_diameter = 0\n".to_owned(),
                _ => String::new(),
            };
            let _ = write!(
                s,
                "[[tool]]\nid = \"t{i}\"\nname = \"Tool {i}\"\nnumber = {}\nshape = \"{}\"\n\
                 diameter = {}\n{own}flute_length = {}\nshank_diameter = {}\noverall_length = {}\n\
                 holder = {{ diameter = {}, length = {} }}\n[[tool.preset]]\nmaterial = \"MDF\"\n\
                 rpm = 10000\nfeed = 1000\nplunge = 300\nstepover = {}\nstep_down = 3\n",
                i + 1,
                t.shape,
                t.d,
                t.flute,
                t.shank,
                t.length,
                t.holder.0,
                t.holder.1,
                0.4 * t.d
            );
        }
        s
    }

    /// A new folder with the files of the project, without the project.
    fn files(&self, name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("audit_program")
            .join(format!("{}-{}", name.replace(' ', "_"), self.case));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["tools", "machines", "posts"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let write = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        write("p.step", &self.step);
        write("tools/shop.toml", &self.library());
        let own = "[spindle]\nrpm = [100, 60000]\n[feed]\nmax_cut = 10000\nmax_rapid = 15000\n\
                   [tool_changer]\nkind = \"manual\"\nstyle = \"m6_tool_table\"\n";
        write(
            "machines/three.machine.toml",
            &format!(
                "format = \"fluut.machine/1\"\nid = \"shop/three\"\nversion = \"1.0\"\n\
                 name = \"Three\"\nextends = \"fluut/generic-3axis-router@1\"\n\
                 post = \"fluut/linuxcnc@1\"\n{own}"
            ),
        );
        write(
            "machines/four.machine.toml",
            &format!(
                "format = \"fluut.machine/1\"\nid = \"shop/four\"\nversion = \"1.0\"\n\
                 name = \"Four\"\npost = \"shop/lcnc@1\"\n{own}[[axis.rotary]]\nname = \"A\"\n\
                 parallel_to = \"X\"\ncentre = [0, 0, 0]\ncontinuous = true\n"
            ),
        );
        write(
            "posts/lcnc.post.toml",
            "format = \"fluut.post/1\"\nid = \"shop/lcnc\"\nversion = \"1.0\"\nname = \"L\"\n\
             extends = \"fluut/linuxcnc@1\"\nmixins = [\"fluut/mixin/rotary-a\"]\n",
        );
        dir
    }

    /// The codes of what Simulate finds in the first Setup.
    pub fn findings(&self, name: &str) -> Vec<String> {
        let dir = self.files(name);
        std::fs::write(dir.join("p.fluut"), self.text(None)).unwrap();
        let mut s = Session::open(&dir.join("p.fluut"), &[]).unwrap();
        s.calculate(&Targets::All);
        let settings = SimSettings::default();
        let r = s.simulate("s0", &settings, &fluut_core::fluut_sim::Quiet);
        let _ = std::fs::remove_dir_all(&dir);
        let r = r.unwrap_or_else(|e| panic!("{e:?}"));
        r.diagnostics
            .iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect()
    }

    /// Calculates and posts the project. Toolpaths with an error are left
    /// out. The program, and the codes of the warnings of each toolpath.
    pub fn program(
        &mut self,
        name: &str,
        refused: &mut BTreeMap<String, usize>,
    ) -> Option<(String, Vec<Vec<String>>)> {
        let dir = self.files(name);
        let write = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        let mut off = BTreeSet::new();
        let out = loop {
            write("p.fluut", &self.text(Some(&off)));
            let mut s = match Session::open(&dir.join("p.fluut"), &[]) {
                Ok(s) => s,
                Err(e) => panic!("case {}: {e:?}\n{}", self.case, self.text(Some(&off))),
            };
            assert!(
                s.warnings.is_empty(),
                "case {}: {:?}",
                self.case,
                s.warnings
            );
            let mut told = vec![Vec::new(); self.paths.len()];
            let mut more = false;
            for r in s.calculate(&Targets::All) {
                let Some(k) = r.toolpath.strip_prefix('t').and_then(|k| k.parse().ok()) else {
                    continue;
                };
                let k: usize = k;
                if let Some(e) = r.diagnostics.iter().find(|d| d.is_error()) {
                    let kind = self.paths[k].kind;
                    *refused.entry(format!("{kind} {}", e.code)).or_default() += 1;
                    more |= off.insert(k);
                }
                told[k].extend(r.diagnostics.into_iter().map(|d| d.code));
            }
            if more {
                continue;
            }
            if off.len() == self.paths.len() {
                break None;
            }
            let id = if self.four {
                "shop/lcnc"
            } else {
                "fluut/linuxcnc"
            };
            let store = s.library.mem_store(DefKind::Post);
            let opts = PostOptions {
                date: "2026-12-24".into(),
                time: "12:00:00".into(),
                notes: String::new(),
            };
            break match s.post_setups(id, &store, &opts, None) {
                Ok((o, _)) => {
                    let files: Vec<&str> = o.files.iter().map(|f| f.as_str()).collect();
                    assert_eq!(files.len(), 1);
                    Some((files[0].to_owned(), told))
                }
                Err(e) => {
                    *refused.entry(format!("post {}", e[0].code)).or_default() += 1;
                    if std::env::var("AUDIT_SHOW").is_ok() {
                        eprintln!("case {}: {e:#?}", self.case);
                    }
                    None
                }
            };
        };
        let _ = std::fs::remove_dir_all(&dir);
        out
    }
}

// --- what is random ---------------------------------------------------------

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// A cutter of one of `shapes`, with a shank and a holder that are near.
pub fn cutter(rng: &mut Rng, shapes: &[&'static str], lo: f64, hi: f64) -> Tl {
    let d = rng.size(lo, hi);
    let shape = rng.of(shapes);
    let flute = rng.size(d.max(4.0), 30.0);
    Tl {
        shape,
        d,
        corner: match shape {
            "bull" => round3(rng.at(0.05, 0.48) * d),
            "ball" => 0.5 * d,
            _ => 0.0,
        },
        flute,
        shank: round3(d * rng.of(&[1.0, 1.0, 1.5, 2.5, 0.7])),
        length: flute + rng.of(&[0.0, 1.0, 5.0, 20.0]),
        holder: (rng.size(14.0, 50.0), rng.of(&[10.0, 40.0])),
    }
}

fn lead(rng: &mut Rng, d: f64, must: bool) -> String {
    match rng.pick(3) {
        _ if must => format!(
            "{{ kind = \"arc\", radius = {:.3}, length = {:.3} }}",
            rng.at(0.55, 1.2) * d,
            rng.at(0.55, 1.2) * d
        ),
        0 => "{ kind = \"none\" }".into(),
        2 => format!(
            "{{ kind = \"linear\", length = {:.3} }}",
            rng.at(0.5, 2.0) * d
        ),
        _ => format!(
            "{{ kind = \"arc\", radius = {:.3}, length = {:.3} }}",
            rng.at(0.55, 1.2) * d,
            rng.of(&[0.0, 0.6, 1.0]) * d
        ),
    }
}

/// Linking, and heights that can be low.
fn linking(rng: &mut Rng, kind: &str, d: f64, ramps: &[&str], must: bool) -> String {
    if kind == "drill" {
        return String::new();
    }
    let mut s = format!(
        "[linking]\nretract = \"{}\"\nsafety_distance = {}\n",
        rng.of(&["full", "minimum", "stay_down"]),
        rng.of(&["1", "0.2", "3"])
    );
    if kind != "engrave" && (must || rng.chance(0.4)) {
        let (i, o) = (lead(rng, d, must), lead(rng, d, must));
        s += &format!("lead_in = {i}\nlead_out = {o}\n");
    }
    if !ramps.is_empty() {
        s += &format!(
            "ramp = {{ kind = \"{}\", angle_deg = {:.2}, radius = {:.3} }}\n",
            rng.of(ramps),
            rng.of(&[1.0, 3.0, 10.0, 45.0]),
            rng.at(0.1, 1.5) * d
        );
    }
    s
}

fn heights(rng: &mut Rng) -> String {
    if rng.chance(0.5) {
        return String::new();
    }
    let feed = rng.at(0.2, 2.0);
    let retract = feed + rng.at(0.0, 3.0);
    let clearance = retract + rng.at(0.0, 6.0);
    format!(
        "[heights]\nclearance = {{ ref = \"stock_top\", offset = {clearance:.2} }}\n\
         retract = {{ ref = \"stock_top\", offset = {retract:.2} }}\n\
         feed = {{ ref = \"stock_top\", offset = {feed:.2} }}\n"
    )
}

const THREE: [&str; 17] = [
    "face",
    "pocket_3d",
    "optimised_load_3d",
    "parallel",
    "contour",
    "scallop",
    "spiral",
    "steep_and_shallow",
    "horizontal",
    "pocket_2d",
    "optimised_load_2d",
    "contour_2d",
    "bore",
    "drill",
    "trace",
    "chamfer_2d",
    "engrave",
];

#[allow(clippy::type_complexity)]
/// A toolpath of `kind`, and its tool.
pub fn toolpath(
    rng: &mut Rng,
    kind: &'static str,
    part: &Part,
    id: &str,
    cut: &mut dyn FnMut(&mut Rng, &[&'static str], f64, f64) -> Tl,
) -> Option<(Tl, String, bool)> {
    let shapes: &[&'static str] = match kind {
        "drill" => &["drill"],
        "engrave" | "chamfer_2d" => &["v"],
        "optimised_load_2d" | "optimised_load_3d" | "face" => &["flat", "bull"],
        _ => &["flat", "ball", "bull"],
    };
    let feat = part.feats[rng.pick(part.feats.len())].clone();
    let pocket = feat.z < part.top;
    let width = 2.0 * feat.h[0].min(feat.h[1]);
    let round = feat.r * 2.0 >= width;
    let hi = match kind {
        "pocket_2d" | "optimised_load_2d" | "bore" if pocket => (0.7 * width).min(12.0),
        _ => 14.0,
    };
    let mut t = cut(rng, shapes, 2.0, hi.max(2.5));
    let face = |k: usize| format!("{{ face = \"f-{id}.{k}\" }}");
    let faces = |v: &[usize]| v.iter().map(|&k| face(k)).collect::<Vec<_>>().join(", ");
    let two = |r: &mut Rng| r.of(&["climb", "conventional"]);
    let three = |r: &mut Rng| r.of(&["zigzag", "climb", "conventional"]);
    let d = t.d;
    let (step, over) = (rng.at(1.0, 8.0), rng.at(0.25, 0.8) * d);
    let fine = rng.at(1.0, 4.0);
    let mut ramps: &[&str] = &[];
    let mut geo = String::new();
    let mut must = false;
    let mut aside = false;
    let mut p = String::new();
    let angle = rng.of(&[0.0, 90.0, 37.0]);
    match kind {
        "face" => {
            p = format!(
                "stepover = {over:.3}\ndirection = \"{}\"\npass_angle_deg = {angle}\n",
                three(rng)
            );
        }
        "pocket_3d" | "pocket_2d" => {
            ramps = &["plunge", "zigzag", "helix", "profile"];
            p = format!(
                "step_down = {step:.3}\nstepover = {over:.3}\npattern = \"{}\"\ndirection = \"{}\"\n",
                rng.of(&["offset", "raster"]),
                two(rng)
            );
        }
        "optimised_load_2d" | "optimised_load_3d" => {
            ramps = &["plunge", "helix"];
            p = format!(
                "step_down = {step:.3}\noptimal_load = {:.3}\n",
                rng.at(0.15, 0.4) * d
            );
        }
        "contour_2d" => {
            ramps = &["plunge", "profile"];
            let comp = rng.of(&["computer", "computer", "control", "control", "wear"]);
            must = comp != "computer";
            aside = comp == "control";
            if must {
                ramps = &["plunge"];
                // Moves cannot be left out for the holder here.
                (t.length, t.flute) = (part.top + 12.0 + t.length - t.flute, part.top + 12.0);
                t.shank = t.d;
            }
            let outer = rng.chance(0.4);
            let (list, side) = if outer {
                (faces(&[0, 1, 2, 3]), "outside")
            } else {
                (
                    faces(&feat.faces),
                    if pocket { "inside" } else { "outside" },
                )
            };
            geo = format!("drive_faces = [{list}]\n");
            p = format!(
                "side = \"{side}\"\nstep_down = {step:.3}\ndirection = \"{}\"\ncompensation = \"{comp}\"\n\
                 finishing_pass_count = {}\n",
                two(rng),
                rng.of(&[0, 0, 1])
            );
            if rng.chance(0.3) && !must {
                p += "tabs = { mode = \"count\", count = 3, width = 5, height = 2 }\n";
            }
        }
        "bore" => {
            if !round {
                return None;
            }
            geo = format!("drive_faces = [{}]\n", faces(&feat.faces));
            p = format!(
                "pitch = {:.3}\nfinishing_pass = {}\n",
                rng.at(0.3, 2.0),
                rng.chance(0.5)
            );
        }
        "drill" => {
            if !round || !pocket {
                return None;
            }
            t.d = round3(2.0 * feat.r);
            t.shank = t.d;
            geo = "hole_diameter = { min = 1, max = 100 }\n".into();
            p = format!(
                "cycle = \"{}\"\nretract_mode = \"{}\"\n",
                rng.of(&["drill", "peck", "chip_break", "ream", "dwell"]),
                rng.of(&["retract", "feed"])
            );
        }
        "trace" | "engrave" | "chamfer_2d" => {
            let k = feat.cap?;
            geo = format!("drive_curves = [{}]\n", face(k));
            if kind == "trace" {
                p = format!("side_offset = {:.2}\n", rng.of(&[0.0, 0.0, 1.5]) * d);
            }
        }
        "parallel" | "horizontal" => {
            p = format!(
                "stepover = {:.3}\npass_angle_deg = {angle}\n",
                if kind == "parallel" { fine } else { over }
            );
        }
        "contour" => p = format!("step_down = {fine:.3}\ndirection = \"{}\"\n", two(rng)),
        "scallop" => {
            p = format!("stepover = {fine:.3}\ncontinuous = {}\n", rng.chance(0.4));
        }
        "spiral" => p = format!("stepover = {fine:.3}\n"),
        "steep_and_shallow" => {
            p = format!(
                "threshold_deg = 45\nsteep = {{ step_down = {fine:.3} }}\n\
                 shallow = {{ pattern = \"{}\", stepover = {fine:.3} }}\n",
                rng.of(&["parallel", "scallop"])
            );
        }
        _ => unreachable!(),
    }
    if kind == "pocket_2d" || kind == "optimised_load_2d" {
        geo = format!("drive_faces = [{}]\n", face(feat.cap?));
    }
    let l = linking(rng, kind, d, ramps, must);
    let mut h = heights(rng);
    if kind == "trace" {
        if h.is_empty() {
            h = "[heights]\n".into();
        }
        let _ = writeln!(
            h,
            "bottom = {{ ref = \"selection\", offset = {:.2} }}",
            rng.at(-3.0, 0.0)
        );
    }
    let geo = if geo.is_empty() {
        geo
    } else {
        format!("[geometry]\n{geo}")
    };
    Some((t, format!("\n{geo}[passes]\n{p}{l}{h}"), aside))
}

/// A block with a pocket, a hole or a boss in each of a few cells, its
/// lower corner at `at`: the part, the file and the body's number.
pub fn part(rng: &mut Rng, at: [f64; 3]) -> (Part, String, String) {
    let n = rng.of(&[[2, 1], [2, 2], [3, 1], [3, 2]]);
    let size = [
        n[0] as f64 * rng.size(18.0, 34.0),
        n[1] as f64 * rng.size(20.0, 36.0),
    ];
    let top = rng.size(8.0, 24.0);
    let mut feats = Vec::new();
    for i in 0..n[0] {
        for j in 0..n[1] {
            let cell = [size[0] / n[0] as f64, size[1] / n[1] as f64];
            let c = [(i as f64 + 0.5) * cell[0], (j as f64 + 0.5) * cell[1]];
            let round = rng.chance(0.45);
            let mut h = [rng.at(0.15, 0.4) * cell[0], rng.at(0.15, 0.4) * cell[1]];
            let mut r = rng.at(0.1, 0.8) * h[0].min(h[1]);
            if round {
                let m = h[0].min(h[1]);
                (h, r) = ([m, m], m);
            }
            let z = match rng.pick(4) {
                0 => 0.0,
                1 => top + rng.at(1.0, 12.0),
                _ => top * rng.at(0.1, 0.9),
            };
            feats.push(Feat {
                c: c.map(round3),
                h: h.map(round3),
                r: round3(r),
                z: round3(z),
                faces: vec![],
                cap: None,
            });
        }
    }
    let mut w = Writer::new(at);
    let outer = Profile::rect(0.0, 0.0, size[0], size[1]);
    w.walls(&outer, 0.0, top, true);
    let mut k = 4;
    let (mut above, mut below) = (Vec::new(), Vec::new());
    for f in &mut feats {
        let p = f.profile();
        let up = f.z > top;
        w.walls(&p, f.z.min(top), f.z.max(top), up);
        f.faces = (k..k + p.pts.len()).collect();
        k += p.pts.len();
        if f.z > 0.0 {
            w.cap(&p, &[], f.z, true);
            f.cap = Some(k);
            k += 1;
        } else {
            below.push(p.clone());
        }
        above.push(p);
    }
    w.cap(&outer, &below, 0.0, false);
    w.cap(&outer, &above, top, true);
    let step = w.finish("part");
    let id = body_id(&step);
    (Part { size, top, feats }, step, id)
}

fn list(v: [f64; 3]) -> String {
    format!("[{}, {}, {}]", v[0], v[1], v[2])
}

/// A clamp somewhere on the outline of the stock `s`, that can reach over it.
fn clamp(rng: &mut Rng, s: ([f64; 3], [f64; 3]), axis: bool) -> (Fix, String) {
    let half = [0, 1].map(|_| rng.at(2.0, 12.0));
    let mut c = [0, 1].map(|i| rng.at(s.0[i], s.1[i]));
    let i = rng.pick(2);
    let out = rng.at(-0.5, 1.2) * half[i];
    c[i] = if rng.chance(0.5) {
        s.0[i] - out
    } else {
        s.1[i] + out
    };
    let top = s.1[2] + rng.at(-6.0, 14.0);
    let low = if rng.chance(0.5) {
        s.0[2] - 3.0
    } else {
        top - rng.at(2.0, 12.0)
    };
    let min = [c[0] - half[0], c[1] - half[1], low.min(top - 1.0)].map(round3);
    let max = [c[0] + half[0], c[1] + half[1], top].map(round3);
    let turns = !axis || rng.chance(0.8);
    let text = format!(
        "{{ kind = \"clamp\", min = {}, max = {}, turns = {turns} }}",
        list(min),
        list(max)
    );
    let turns = turns && axis;
    (
        Fix {
            kind: "clamp",
            body: Body::Block { min, max, turns },
        },
        text,
    )
}

/// The two jaws of a vise on the stock `s`.
fn vise(rng: &mut Rng, s: ([f64; 3], [f64; 3]), turns: bool, axis: bool) -> (Vec<Fix>, String) {
    let o = rng.pick(2);
    let w = 1 - o;
    let depth = round3(rng.at(0.1, 1.2) * (s.1[2] - s.0[2]));
    let (width, height, thick) = (
        rng.size(10.0, 90.0),
        rng.size(5.0, 40.0),
        rng.size(4.0, 20.0),
    );
    let gap = s.1[o] - s.0[o];
    let open = rng.chance(0.3).then(|| round3(gap + rng.at(0.0, 4.0)));
    let text = format!(
        "{{ kind = \"vise\", opens = \"{}\", width = {width}, height = {height}, thickness = {thick}, \
         depth = {depth}{}, turns = {turns} }}",
        ["X", "Y"][o],
        open.map_or(String::new(), |g| format!(", opening = {g}"))
    );
    let mid = |i: usize| 0.5 * (s.0[i] + s.1[i]);
    let half = 0.5 * open.unwrap_or(gap);
    let jaw = |from: f64| {
        let (mut min, mut max) = ([0.0; 3], [0.0; 3]);
        (min[o], max[o]) = (from, from + thick);
        (min[w], max[w]) = (mid(w) - 0.5 * width, mid(w) + 0.5 * width);
        (min[2], max[2]) = (s.0[2] + depth - height, s.0[2] + depth);
        Fix {
            kind: "vise",
            body: Body::Block {
                min,
                max,
                turns: turns && axis,
            },
        }
    };
    (vec![jaw(mid(o) - half - thick), jaw(mid(o) + half)], text)
}

/// One to three toolpaths of any type for each Setup.
fn paths(rng: &mut Rng, job: &mut Job, id: &str, part: &Part, kinds: &[&'static str]) {
    for setup in 0..job.setups.len() {
        let bare = job.setups[setup].fixtures.is_empty();
        for _ in 0..usize::from(bare) + 1 + rng.pick(3) {
            let kind = kinds[rng.pick(kinds.len())];
            let mut cut = |r: &mut Rng, s: &[&'static str], lo: f64, hi: f64| cutter(r, s, lo, hi);
            let Some((t, groups, aside)) = toolpath(rng, kind, part, id, &mut cut) else {
                continue;
            };
            let what = format!("{kind} {t:?} {}", groups.replace('\n', "; "));
            job.tools.push(t);
            job.paths.push(PathOf {
                setup,
                tool: job.tools.len() - 1,
                kind,
                groups,
                what,
                aside,
            });
        }
    }
}

pub fn three_axis(rng: &mut Rng, case: u64) -> Job {
    flat(rng, case, false)
}

/// One Setup with no fixtures, and two to four toolpaths after each other.
pub fn work(rng: &mut Rng, case: u64) -> Job {
    flat(rng, case, true)
}

fn flat(rng: &mut Rng, case: u64, free: bool) -> Job {
    let (part, step, id) = part(rng, [0.0; 3]);
    let peak = part.feats.iter().map(|f| f.z).fold(part.top, f64::max);
    let m = [
        rng.of(&[0.0, 1.0, 5.0]),
        rng.of(&[0.0, 2.0]),
        rng.of(&[0.0, 0.0, 1.5]),
    ];
    let size = [
        part.size[0] + 2.0 * m[0],
        part.size[1] + 2.0 * m[1],
        peak + m[2],
    ];
    let stock = ([0.0, 0.0, -size[2]], [size[0], size[1], 0.0]);
    let mut setups = Vec::new();
    for _ in 0..if free { 1 } else { rng.of(&[1, 1, 2]) } {
        let (mut fixtures, mut texts) = (Vec::new(), Vec::new());
        if !free && rng.chance(0.4) {
            let (f, t) = vise(rng, stock, true, false);
            fixtures.extend(f);
            texts.push(t);
        }
        for _ in 0..if free { 0 } else { rng.pick(4) } {
            let (f, t) = clamp(rng, stock, false);
            fixtures.push(f);
            texts.push(t);
        }
        setups.push(SetupOf {
            head: format!(
                "kind = \"three_axis\"\nstock = {{ kind = \"block\", margin = {} }}\n\
                 zero = {{ method = \"stock_top_corner\", corner = \"front_left\" }}\n",
                list(m)
            ),
            fixtures,
            fixtures_text: texts.join(", "),
        });
    }
    let mut job = Job {
        points: vec![],
        case,
        stock,
        shift: [m[0], m[1], -size[2]],
        part: Some(part.clone()),
        step,
        four: false,
        tools: vec![],
        setups,
        paths: vec![],
    };
    paths(rng, &mut job, &id, &part, &THREE);
    job
}

/// A chuck and a tailstock at the ends of a stock from X 0 to `length`.
fn ends(rng: &mut Rng, length: f64, r: f64) -> (Vec<Fix>, Vec<String>) {
    let (mut fixtures, mut texts) = (Vec::new(), Vec::new());
    if rng.chance(0.6) {
        let (d, l) = (rng.size(r, 4.0 * r), rng.size(5.0, 40.0));
        texts.push(format!(
            "{{ kind = \"chuck\", diameter = {d}, length = {l} }}"
        ));
        fixtures.push(Fix {
            kind: "chuck",
            body: Body::Round {
                x: (-l, 0.0),
                r: (0.5 * d, 0.5 * d),
            },
        });
    }
    if rng.chance(0.6) {
        let (d, l) = (rng.size(0.5 * r, 3.0 * r), rng.size(5.0, 40.0));
        let tip = rng.chance(0.6).then(|| round3(d * rng.at(0.05, 0.9)));
        texts.push(format!(
            "{{ kind = \"tailstock\", diameter = {d}, length = {l}{} }}",
            tip.map_or(String::new(), |t| format!(", tip_diameter = {t}"))
        ));
        fixtures.push(Fix {
            kind: "tailstock",
            body: Body::Round {
                x: (length, length + l),
                r: (0.5 * tip.unwrap_or(d), 0.5 * d),
            },
        });
    }
    (fixtures, texts)
}

pub fn indexed(rng: &mut Rng, case: u64) -> Job {
    // The part is made at the origin; its place in the file is on the axis.
    let mut probe = Rng::new(case);
    let (first, _, _) = part(&mut probe, [0.0; 3]);
    let peak = first.feats.iter().map(|f| f.z).fold(first.top, f64::max);
    let at = [0.0, -0.5 * first.size[1], -0.5 * peak];
    let mut again = Rng::new(case);
    let (part, step, id) = part(&mut again, at);
    let m = [
        rng.of(&[0.0, 1.0, 5.0]),
        rng.of(&[0.0, 2.0]),
        rng.of(&[0.0, 1.5]),
    ];
    let length = part.size[0] + 2.0 * m[0];
    let hi = [length, 0.5 * part.size[1] + m[1], 0.5 * peak + m[2]];
    let stock = ([0.0, -hi[1], -hi[2]], hi);
    let r = libm::hypot(hi[1], hi[2]);
    let (mut fixtures, mut texts) = ends(rng, length, r);
    for _ in 0..rng.pick(3) {
        let (f, t) = clamp(rng, stock, true);
        fixtures.push(f);
        texts.push(t);
    }
    if rng.chance(0.3) {
        let (f, t) = vise(rng, stock, true, true);
        fixtures.extend(f);
        texts.push(t);
    }
    let n = 1 + rng.pick(3);
    // Roughing between leaning walls takes minutes.
    let leans = rng.chance(0.3);
    let angles: &[f64] = if leans {
        &[30.0, 45.0, 200.0]
    } else {
        &[0.0, 0.0, 90.0, 180.0, 270.0]
    };
    let setups = (0..n)
        .map(|_| SetupOf {
            head: format!(
                "kind = \"indexed\"\norientation = {{ rotary_axis = \"+X\" }}\n\
                 index_angle = {{ mode = \"absolute\", value = {} }}\n\
                 stock = {{ kind = \"block\", margin = {} }}\nzero = {{ x = \"stock_left\" }}\n",
                rng.of(angles),
                list(m)
            ),
            fixtures: fixtures.clone(),
            fixtures_text: texts.join(", "),
        })
        .collect();
    let mut job = Job {
        points: vec![],
        case,
        stock,
        shift: [m[0], at[1], at[2]],
        part: Some(part.clone()),
        step,
        four: true,
        tools: vec![],
        setups,
        paths: vec![],
    };
    let kinds: Vec<&'static str> = (THREE.iter().copied())
        .filter(|k| !leans || !k.ends_with("_3d"))
        .collect();
    paths(rng, &mut job, &id, &part, &kinds);
    job
}

/// A shaft of three lengths, round or square, about the Z of the file.
pub fn rotary(rng: &mut Rng, case: u64) -> Job {
    shaft(rng, case, false)
}

/// A shaft in its stock, with no fixtures.
pub fn turned_work(rng: &mut Rng, case: u64) -> Job {
    shaft(rng, case, true)
}

/// Points on the walls of `p` from `x` to `x + len` and on the shoulder at
/// `x`, about the X axis.
fn on_shaft(p: &Profile, size: f64, x: f64, len: f64, out: &mut Vec<[f64; 3]>) {
    const GAP: f64 = 0.4;
    let mut ring = Vec::new();
    if p.pts.len() == 2 {
        let n = (8.0 * size / GAP).ceil() as usize;
        for i in 0..n {
            let (s, c) = libm::sincos(std::f64::consts::TAU * i as f64 / n as f64);
            ring.push([size * c, size * s]);
        }
    } else {
        for (i, a) in p.pts.iter().enumerate() {
            let b = p.pts[(i + 1) % p.pts.len()];
            let n = (libm::hypot(b[0] - a[0], b[1] - a[1]) / GAP).ceil() as usize;
            for j in 0..n {
                let t = j as f64 / n as f64;
                // X of the file is Z of the work frame at A = 0.
                ring.push([-(a[1] + (b[1] - a[1]) * t), a[0] + (b[0] - a[0]) * t]);
            }
        }
    }
    let k = (len / GAP).ceil() as usize;
    for i in 0..=k {
        let at = x + len * i as f64 / k as f64;
        out.extend(ring.iter().map(|q| [at, q[0], q[1]]));
    }
    // The faces at both ends.
    for t in 1..8 {
        let f = f64::from(t) / 8.0;
        for at in [x, x + len] {
            out.extend(ring.iter().map(|q| [at, q[0] * f, q[1] * f]));
        }
    }
}

fn shaft(rng: &mut Rng, case: u64, free: bool) -> Job {
    let mut points = Vec::new();
    let mut w = Writer::new([0.0; 3]);
    let mut z = 0.0;
    let mut last: Option<Profile> = None;
    let mut size = f64::INFINITY;
    let mut far = 0.0;
    // Now and then the first length is an arm to one side, as of a crank.
    let arm = free && rng.chance(0.5);
    for n in 0..3 {
        let len = rng.size(8.0, 25.0);
        // Each length is within the one before it.
        size = rng.at(2.0, 18.0_f64.min(0.69 * size));
        let p = if arm && n == 0 {
            size = rng.at(3.0, 12.0);
            Profile::rect(-size, -size, size + rng.at(8.0, 30.0), size)
        } else if rng.chance(0.6) {
            Profile::circle(0.0, 0.0, size)
        } else {
            Profile::rect(-size, -size, size, size)
        };
        if far == 0.0 {
            far = (p.pts.iter())
                .map(|q| libm::hypot(q[0], q[1]))
                .fold(0.0, f64::max);
        }
        on_shaft(&p, size, z, len, &mut points);
        w.walls(&p, z, z + len, true);
        match &last {
            None => w.cap(&p, &[], z, false),
            Some(q) => w.cap(q, std::slice::from_ref(&p), z, true),
        }
        last = Some(p);
        z += len;
    }
    w.cap(&last.unwrap(), &[], z, true);
    let step = w.finish("shaft");
    let r = round3(far + rng.of(&[0.1, 1.0, 3.0]));
    let length = round3(z + if free { 0.0 } else { rng.of(&[0.0, 0.0, 6.0]) });
    let stock = ([0.0, -r, -r], [length, r, r]);
    let (mut fixtures, mut texts) = ends(rng, length, r);
    for _ in 0..rng.pick(3) {
        let (f, t) = clamp(rng, stock, true);
        fixtures.push(f);
        texts.push(t);
    }
    if free {
        fixtures.clear();
        texts.clear();
    }
    let clearance = if rng.chance(0.8) {
        let high = fixtures.iter().map(Fix::far).fold(r, f64::max);
        format!(
            "clearance = {{ kind = \"cylinder\", radius = {:.2} }}\n",
            high + rng.at(5.1, 15.0)
        )
    } else {
        String::new()
    };
    let setups = vec![SetupOf {
        head: format!(
            "kind = \"rotary\"\norientation = {{ rotary_axis = \"+Z\", a_zero_toward = \"+X\" }}\n\
             stock = {{ kind = \"cylinder\", radius = {r}, length = {length} }}\n\
             zero = {{ x = \"stock_left\" }}\n{clearance}",
        ),
        fixtures,
        fixtures_text: texts.join(", "),
    }];
    let mut job = Job {
        points,
        case,
        stock,
        shift: [0.0; 3],
        part: None,
        step,
        four: true,
        tools: vec![],
        setups,
        paths: vec![],
    };
    for _ in 0..1 + rng.pick(3) {
        let kind = rng.of(&[
            "rotary_rough",
            "rotary_along_x",
            "rotary_around_a",
            "rotary_spiral",
        ]);
        let t = cutter(rng, &["flat", "ball", "bull"], 3.0, 12.0);
        let step = rng.at(0.2, 0.8) * t.d;
        let p = match kind {
            "rotary_rough" => format!(
                "radial_step_down = {:.3}\nstepover_x = {step:.3}\ndirection = \"{}\"\n",
                rng.at(1.0, 6.0),
                rng.of(&["zigzag", "climb", "conventional"])
            ),
            "rotary_along_x" => format!(
                "stepover_deg = {:.2}\ndirection = \"{}\"\n",
                rng.at(6.0, 30.0),
                rng.of(&["zigzag", "climb"])
            ),
            "rotary_around_a" => format!(
                "stepover_x = {step:.3}\ndirection = \"{}\"\nring_link = \"{}\"\n",
                rng.of(&["zigzag", "climb"]),
                rng.of(&["step", "helical"])
            ),
            _ => format!("advance = {step:.3}\n"),
        };
        let mut groups = String::from("\n");
        if rng.chance(0.5) {
            let (a, b) = (rng.at(-3.0, 0.3 * z), rng.at(0.6 * z, z + 3.0));
            let _ = write!(
                groups,
                "[geometry]\nx_start = {{ ref = \"model_left\", offset = {a:.2} }}\n\
                 x_end = {{ ref = \"model_left\", offset = {b:.2} }}\n"
            );
        }
        let _ = write!(
            groups,
            "[passes]\n{p}[linking]\nretract = \"{}\"\nsafety_distance = {}\n",
            rng.of(&["full", "minimum", "minimum", "stay_down"]),
            rng.of(&["1", "0.2", "3"])
        );
        let what = format!("{kind} {t:?} {}", groups.replace('\n', "; "));
        job.tools.push(t);
        job.paths.push(PathOf {
            setup: 0,
            tool: job.tools.len() - 1,
            kind,
            groups,
            what,
            aside: false,
        });
    }
    job
}

/// A block with a through hole of 8 mm in its middle, 20 mm deep, and a
/// drill that stands out of its holder by `length`.
pub fn drilled(length: f64) -> Job {
    let part = Part {
        size: [60.0, 40.0],
        top: 20.0,
        feats: vec![Feat {
            c: [30.0, 20.0],
            h: [4.0, 4.0],
            r: 4.0,
            z: 0.0,
            faces: vec![4, 5],
            cap: None,
        }],
    };
    let mut w = Writer::new([0.0; 3]);
    let (outer, hole) = (Profile::rect(0.0, 0.0, 60.0, 40.0), part.feats[0].profile());
    w.walls(&outer, 0.0, 20.0, true);
    w.walls(&hole, 0.0, 20.0, false);
    w.cap(&outer, std::slice::from_ref(&hole), 0.0, false);
    w.cap(&outer, std::slice::from_ref(&hole), 20.0, true);
    let groups = "\n[geometry]\nhole_diameter = { min = 1, max = 100 }\n\
                  [passes]\ncycle = \"drill\"\n";
    Job {
        points: vec![],
        case: 0,
        stock: ([0.0, 0.0, -20.0], [60.0, 40.0, 0.0]),
        shift: [0.0, 0.0, -20.0],
        part: Some(part),
        step: w.finish("drilled"),
        four: false,
        tools: vec![Tl {
            shape: "drill",
            d: 8.0,
            corner: 0.0,
            flute: length,
            shank: 8.0,
            length,
            holder: (30.0, 40.0),
        }],
        setups: vec![SetupOf {
            head: "kind = \"three_axis\"\nstock = { kind = \"block\", margin = [0, 0, 0] }\n\
                   zero = { method = \"stock_top_corner\", corner = \"front_left\" }\n"
                .into(),
            fixtures: vec![],
            fixtures_text: String::new(),
        }],
        paths: vec![PathOf {
            setup: 0,
            tool: 0,
            kind: "drill",
            groups: groups.into(),
            what: "drill".into(),
            aside: false,
        }],
    }
}

/// A round bar of radius `bar`, 40 mm long, with an arm `wide` mm to both
/// sides and out to `reach`, 15 mm long, at its start, `turn` degrees round; a cylinder as
/// stock, roughed with a long tool, and one more toolpath along the bar,
/// from 5 mm beside the arm, with `tool`.
pub fn crank(
    bar: f64,
    [wide, reach, turn]: [f64; 3],
    (kind, passes): (&'static str, &str),
    tool: Tl,
) -> Job {
    let mut w = Writer::new([0.0; 3]);
    let mut arm = Profile::rect(-4.0, -wide, reach, wide);
    let (s, c) = libm::sincos(turn.to_radians());
    for p in &mut arm.pts {
        *p = [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
    }
    let round = Profile::circle(0.0, 0.0, bar);
    let mut points = Vec::new();
    on_shaft(&arm, wide, 0.0, 15.0, &mut points);
    on_shaft(&round, bar, 15.0, 40.0, &mut points);
    w.walls(&arm, 0.0, 15.0, true);
    w.cap(&arm, &[], 0.0, false);
    w.walls(&round, 15.0, 55.0, true);
    w.cap(&arm, std::slice::from_ref(&round), 15.0, true);
    w.cap(&round, &[], 55.0, true);
    let r = round3(libm::hypot(reach, wide) + 0.1);
    Job {
        points,
        case: 0,
        stock: ([0.0, -r, -r], [55.0, r, r]),
        shift: [0.0; 3],
        part: None,
        step: w.finish("crank"),
        four: true,
        tools: vec![
            Tl {
                shape: "flat",
                d: 6.0,
                corner: 0.0,
                flute: 90.0,
                shank: 6.0,
                length: 90.0,
                holder: (30.0, 40.0),
            },
            tool,
        ],
        setups: vec![SetupOf {
            head: format!(
                "kind = \"rotary\"\norientation = {{ rotary_axis = \"+Z\", a_zero_toward = \"+X\" }}\n\
                 stock = {{ kind = \"cylinder\", radius = {r}, length = 55 }}\n\
                 zero = {{ x = \"stock_left\" }}\n"
            ),
            fixtures: vec![],
            fixtures_text: String::new(),
        }],
        paths: vec![
            PathOf {
                setup: 0,
                tool: 0,
                kind: "rotary_rough",
                groups: "\n[passes]\nradial_step_down = 5\nstepover_x = 4\n".into(),
                what: "rough".into(),
                aside: false,
            },
            PathOf {
                setup: 0,
                tool: 1,
                kind,
                groups: format!(
                    "\n[geometry]\nx_start = {{ ref = \"model_left\", offset = 21 }}\n\
                     [passes]\n{passes}"
                ),
                what: kind.into(),
                aside: false,
            },
        ],
    }
}

/// The parts of #217 as [`links`] takes them: round, with two flats, square,
/// and with an arm to one side. Each length is within the one before it.
pub fn lengths(name: &str) -> Vec<(Profile, f64, f64)> {
    let square = |h: f64| Profile::rect(-h, -h, h, h);
    match name {
        "round" => vec![
            (Profile::circle(0.0, 0.0, 12.0), 12.0, 18.0),
            (Profile::circle(0.0, 0.0, 8.0), 8.0, 20.0),
        ],
        // Ø24 cut off at ±6: the corners at 10.392 are on the circle.
        "flats" => {
            let y = (144.0_f64 - 36.0).sqrt();
            let arc = Kind::Arc {
                centre: [0.0, 0.0],
                ccw: true,
            };
            let flat = Profile {
                pts: vec![[6.0, -y], [6.0, y], [-6.0, y], [-6.0, -y]],
                kinds: vec![Kind::Line, arc, Kind::Line, arc],
            };
            vec![(flat, 12.0, 24.0), (square(4.0), 4.0, 8.0)]
        }
        "square" => vec![(square(8.0), 8.0, 30.0)],
        "arm" => vec![
            (Profile::rect(-4.0, -4.0, 18.0, 4.0), 18.0, 8.0),
            (square(3.9), 3.9, 14.0),
        ],
        _ => unreachable!(),
    }
}

/// A rough of a part made of `lengths` in a cylinder 2 mm larger, with a
/// 6 mm tool that stands out of its holder by `length`, and with a chuck at
/// the start of the stock that is `chuck` mm in diameter.
pub fn links(
    lengths: &[(Profile, f64, f64)],
    groups: &str,
    length: f64,
    chuck: Option<f64>,
    case: u64,
) -> Job {
    let mut w = Writer::new([0.0; 3]);
    let (mut points, mut z, mut far) = (Vec::new(), 0.0, 0.0f64);
    let mut last: Option<&Profile> = None;
    for (p, size, len) in lengths {
        far = (p.pts.iter())
            .map(|q| libm::hypot(q[0], q[1]))
            .fold(far, f64::max);
        // The arcs are left out of the points: the flats are the test.
        on_shaft(p, *size, z, *len, &mut points);
        w.walls(p, z, z + len, true);
        match last {
            None => w.cap(p, &[], z, false),
            Some(q) => w.cap(q, std::slice::from_ref(p), z, true),
        }
        last = Some(p);
        z += len;
    }
    w.cap(last.unwrap(), &[], z, true);
    let r = round3(far + 2.0);
    let (mut fixtures, mut text) = (Vec::new(), String::new());
    if let Some(d) = chuck {
        text = format!("{{ kind = \"chuck\", diameter = {d}, length = 20 }}");
        fixtures.push(Fix {
            kind: "chuck",
            body: Body::Round {
                x: (-20.0, 0.0),
                r: (0.5 * d, 0.5 * d),
            },
        });
    }
    let high = r.max(chuck.unwrap_or(0.0) * 0.5) + 8.0;
    Job {
        points,
        case,
        stock: ([0.0, -r, -r], [z, r, r]),
        shift: [0.0; 3],
        part: None,
        step: w.finish("links"),
        four: true,
        tools: vec![Tl {
            shape: "flat",
            d: 6.0,
            corner: 0.0,
            flute: length,
            shank: 6.0,
            length,
            holder: (24.0, 30.0),
        }],
        setups: vec![SetupOf {
            head: format!(
                "kind = \"rotary\"\norientation = {{ rotary_axis = \"+Z\", a_zero_toward = \"+X\" }}\n\
                 stock = {{ kind = \"cylinder\", radius = {r}, length = {z} }}\n\
                 zero = {{ x = \"stock_left\" }}\n\
                 clearance = {{ kind = \"cylinder\", radius = {high} }}\n"
            ),
            fixtures,
            fixtures_text: text,
        }],
        paths: vec![PathOf {
            setup: 0,
            tool: 0,
            kind: "rotary_rough",
            groups: groups.into(),
            what: "rotary_rough".into(),
            aside: false,
        }],
    }
}
