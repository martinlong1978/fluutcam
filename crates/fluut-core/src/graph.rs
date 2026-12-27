// SPDX-License-Identifier: MIT OR Apache-2.0

//! The invalidation graph (D01 §4): every computed artefact is a node keyed
//! by a hash of its inputs. A node whose hash is not in the cache is stale.

use crate::ALGORITHM_VERSION;
use crate::plan::Divided;
use crate::store::ModelStore;
use fluut_model::hash::{setup_text, sha256_hex, toolpath_p_text, toolpath_r_text};
use fluut_model::params::ToolpathTypeId;
use fluut_model::project::{GeometrySource, Project, SetupKind, StockSpec, Toolpath};
use fluut_model::setup::{ResolvedSetup, resolve_all};
use fluut_model::tools::{Tool, ToolStore};
use std::collections::BTreeMap;

/// Whether the result of `t` with `tool` depends on the in-process stock
/// (D08 §7): its type reads it (rest machining, links over it), or its tool
/// has a part the holder and shank check keeps off the stock (#46, #47).
pub fn uses_stock(t: &Toolpath, tool: Option<&Tool>) -> bool {
    t.kind() != ToolpathTypeId::ManualNc
        && (t.params.reads_stock()
            || tool.is_some_and(|tl| !fluut_cam::collision::parts(tl).is_empty()))
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum NodeId {
    /// A geometry source file.
    Geometry(String),
    /// A Setup frame: bodies in W, stock, zero. Of a Sheet: all but its
    /// artwork.
    Setup(String),
    /// A Sheet with everything that lies on it, for its picture. No result
    /// depends on it: each has the artwork that its toolpath picks.
    Artwork(String),
    /// A toolpath's `ToolpathResult`.
    Result(String),
    /// A toolpath's post output (feeds, speed, names).
    Post(String),
    /// A Setup's simulation (D11): its enabled toolpaths' results and
    /// feeds, and their tools.
    Simulation(String),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Node {
    pub hash: String,
    pub deps: Vec<NodeId>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Graph {
    pub nodes: BTreeMap<NodeId, Node>,
}

/// Sources holding the Setup's bodies (all sources when the Setup names
/// none), by id. Of a Sheet: those of the artwork on it.
fn setup_sources<'a>(s: &ResolvedSetup, p: &'a Project, store: &ModelStore) -> Vec<&'a str> {
    let on = |g: &GeometrySource| {
        let placed = p.setup(&s.id).into_iter().flat_map(|x| &x.artwork);
        let mut art = placed.filter_map(|x| p.artwork(&x.artwork));
        art.any(|a| a.source() == g.id)
    };
    p.geometry
        .iter()
        .filter(|g| match &s.geometry.bodies {
            _ if s.kind == SetupKind::Sheet => on(g),
            None => true,
            Some(ids) => store
                .source(&g.id)
                .is_some_and(|src| src.bodies.iter().any(|b| ids.contains(&b.id))),
        })
        .map(|g| g.id.as_str())
        .collect()
}

impl Graph {
    /// The graph of the project `d`, whose plans are divided: each part has
    /// its own result. `machine` is the text of the project's machine as
    /// resolved now (its limits and axes change results); it goes into
    /// every Setup's hash.
    pub fn build(d: &Divided, store: &ModelStore, tools: &ToolStore, machine: &str) -> Graph {
        let p = d.project();
        let mut nodes = BTreeMap::new();
        for g in &p.geometry {
            // The same file read in another unit is another model.
            let hash = store.source(&g.id).map_or_else(
                || "missing".to_owned(),
                |s| format!("{} {:?}", s.hash, g.unit),
            );
            nodes.insert(
                NodeId::Geometry(g.id.clone()),
                Node {
                    hash,
                    deps: Vec::new(),
                },
            );
        }
        // The stock text and dependencies of each Setup's final in-process
        // stock, for `from_previous` children (spec 03 §3.9.6).
        let mut finals: BTreeMap<String, (String, Vec<NodeId>)> = BTreeMap::new();
        // The Setups so far with their toolpaths, and whether one of them has
        // fixtures: a simulation looks at what the program does before its
        // Setup (D11 §5).
        let mut before = String::new();
        let mut before_deps: Vec<NodeId> = Vec::new();
        let mut fixtures = false;
        for (s, r) in p.setups.iter().zip(resolve_all(p)) {
            // A Setup whose chain is broken hashes its error, so it is
            // stale until fixed.
            let (srcs, body) = match &r {
                Ok(r) => (setup_sources(r, p, store), setup_text(r)),
                Err(d) => (Vec::new(), format!("error = {}\n", d.code)),
            };
            let material = r.as_ref().ok().and_then(|r| r.material.clone());
            let mut text = format!("{ALGORITHM_VERSION}\n{body}machine.def = {machine}\n");
            let mut deps = Vec::new();
            let mut sources = String::new();
            for id in srcs {
                let d = NodeId::Geometry(id.to_owned());
                sources.push_str(&format!("geometry {id} = {}\n", nodes[&d].hash));
                deps.push(d);
            }
            let setup = NodeId::Setup(s.id.clone());
            // The artwork of a Sheet is not in the hash of the Setup but in
            // those of the toolpaths that pick it (D19 §3.7).
            let sheet = r.as_ref().ok().filter(|r| r.kind == SetupKind::Sheet);
            let lying = sheet.map(|r| crate::artwork::on_sheet(p, store, r));
            if lying.is_none() {
                text.push_str(&sources);
            }
            let setup_hash = sha256_hex(text.as_bytes());
            if lying.is_some() {
                let art = format!("{setup_hash}\n{:?}\n{:?}\n{sources}", p.artwork, s.artwork);
                deps.push(setup.clone());
                nodes.insert(
                    NodeId::Artwork(s.id.clone()),
                    Node {
                        hash: sha256_hex(art.as_bytes()),
                        deps: std::mem::take(&mut deps),
                    },
                );
            }
            nodes.insert(
                setup.clone(),
                Node {
                    hash: setup_hash.clone(),
                    deps,
                },
            );
            let mut sim = format!("{ALGORITHM_VERSION} sim\n{setup_hash}\n");
            let mut sim_deps = vec![setup.clone()];
            // A `from_previous` Setup's simulation starts from its parent's.
            if let Ok(r) = &r
                && r.stock == Some(StockSpec::FromPrevious)
                && let Some(pid) = &r.based_on
                && let Some(h) = nodes.get(&NodeId::Simulation(pid.clone()))
            {
                sim.push_str(&format!("from {pid} = {}\n", h.hash));
                sim_deps.push(NodeId::Simulation(pid.clone()));
            }
            fixtures |= r.as_ref().is_ok_and(|r| !r.fixtures.is_empty());
            if fixtures {
                sim.push_str(&format!("before:\n{before}"));
                sim_deps.extend(before_deps.iter().cloned());
            }
            before.push_str(&format!("{} {setup_hash}\n", s.id));
            before_deps.push(setup.clone());
            // Earlier toolpaths that change the in-process stock: a
            // toolpath that reads it depends on their results (D15 §1.8).
            let mut stock_text = String::new();
            let mut stock_deps = Vec::new();
            if let Ok(r) = &r
                && r.stock == Some(StockSpec::FromPrevious)
                && let Some(pid) = &r.based_on
                && let Some((text, deps)) = finals.get(pid)
            {
                stock_text = format!("from {pid}:\n{text}");
                stock_deps = deps.clone();
            }
            for t in &s.toolpaths {
                let tool = tools.get(t.tool_ref());
                let m = material.as_deref();
                let mut text = format!("{setup_hash}\n{}", toolpath_r_text(t, tool, m));
                // What the calculation of a part says of the whole plan.
                if let Some(part) = d.part(&t.id) {
                    let (left, last) = (part.says_left, part.is_last());
                    text.push_str(&format!("part = {left} {last}\n"));
                }
                let mut deps = vec![setup.clone()];
                // All that the calculation gets of the artwork.
                if let Some(on) = &lying {
                    let taken = crate::artwork::picked(on, t).text;
                    text.push_str(&format!("artwork:\n{taken}"));
                }
                if uses_stock(t, tool) {
                    text.push_str(&format!("in_process:\n{stock_text}"));
                    deps.extend(stock_deps.iter().cloned());
                }
                let r = sha256_hex(text.as_bytes());
                let rid = NodeId::Result(t.id.clone());
                if t.kind().updates_stock() {
                    stock_text.push_str(&format!("{} {} {r}\n", t.id, t.is_enabled()));
                    stock_deps.push(rid.clone());
                }
                let post = sha256_hex(format!("{r}\n{}", toolpath_p_text(t, tool, m)).as_bytes());
                nodes.insert(rid.clone(), Node { hash: r, deps });
                if t.is_enabled() {
                    // The whole tool: flute length, shank and holder are
                    // checked, and they need not change the result.
                    sim.push_str(&format!("{} = {post}\n{tool:?}\n", t.id));
                    sim_deps.push(NodeId::Post(t.id.clone()));
                    before.push_str(&format!("{} {post}\n", t.id));
                    before_deps.push(NodeId::Post(t.id.clone()));
                }
                nodes.insert(
                    NodeId::Post(t.id.clone()),
                    Node {
                        hash: post,
                        deps: vec![rid],
                    },
                );
            }
            // The stock a child starts from is this one's final stock
            // turned by the difference of their angles: it depends on this
            // Setup's frame and stock as well as on its toolpaths (#55).
            stock_deps.push(setup.clone());
            finals.insert(
                s.id.clone(),
                (
                    format!("setup {} = {setup_hash}\n{stock_text}", s.id),
                    stock_deps,
                ),
            );
            nodes.insert(
                NodeId::Simulation(s.id.clone()),
                Node {
                    hash: sha256_hex(sim.as_bytes()),
                    deps: sim_deps,
                },
            );
        }
        Graph { nodes }
    }

    pub fn hash(&self, id: &NodeId) -> Option<&str> {
        self.nodes.get(id).map(|n| n.hash.as_str())
    }

    /// Nodes whose hash differs from `other` (edited or newly added).
    pub fn changed(&self, other: &Graph) -> Vec<NodeId> {
        self.nodes
            .iter()
            .filter(|(k, n)| other.nodes.get(*k).is_none_or(|o| o.hash != n.hash))
            .map(|(k, _)| k.clone())
            .collect()
    }
}
