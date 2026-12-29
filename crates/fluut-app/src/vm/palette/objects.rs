// SPDX-License-Identifier: MIT OR Apache-2.0

//! The palette's rows for the objects of the project: Setups, toolpaths,
//! fixtures, models, bodies and the tools of the libraries (#112).

use super::{Action, Entry, Row, words};
use crate::session::Snapshot;
use crate::text::{data, tr, tr_args};
use crate::vm::library_tools;
use crate::vm::ribbon::Stage;
use crate::vm::tree::half_name;
use fluut_model::project::{self, Half, half_id};
use std::collections::BTreeMap;
use std::path::Path;

/// The object a row goes to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Goto {
    Setup(String),
    Toolpath(String),
    /// A fixture, by the Setup that lists it.
    Fixture(String),
    Body(String),
    /// A model file.
    Model,
    /// A tool of a library, in the Tools window.
    Tool {
        library: String,
        tool: String,
    },
}

/// An object: its name, what and where it is, and more of where for when
/// two rows would read the same.
struct Object {
    to: Goto,
    stage: Stage,
    name: String,
    place: String,
    apart: String,
}

/// How often each text occurs.
fn counts<'a>(texts: impl Iterator<Item = &'a str>) -> BTreeMap<String, usize> {
    let mut n = BTreeMap::new();
    for t in texts {
        *n.entry(t.to_owned()).or_insert(0) += 1;
    }
    n
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_owned(), |f| f.to_string_lossy().into_owned())
}

fn objects(s: &Snapshot) -> Vec<Object> {
    let mut out = Vec::new();
    let project = &s.project;
    let setup_names = counts(project.setups.iter().map(|x| x.name.as_str()));
    for (i, setup) in project.setups.iter().enumerate() {
        let number = (i + 1).to_string();
        let position = tr_args("palette-number", &[("n", &number)]);
        // Where this Setup's things are, telling Setups of one name apart.
        let within = if setup_names[&setup.name] > 1 {
            tr_args(
                "palette-setup-of",
                &[("name", &data(&setup.name)), ("n", &number)],
            )
        } else {
            data(&setup.name)
        };
        out.push(Object {
            to: Goto::Setup(setup.id.clone()),
            stage: Stage::Setup,
            name: data(&setup.name),
            place: tr("palette-object-setup"),
            apart: position,
        });
        for (k, t) in setup.toolpaths.iter().enumerate() {
            out.push(Object {
                to: Goto::Toolpath(t.id.clone()),
                stage: Stage::Toolpaths,
                name: data(&t.name),
                place: tr_args("palette-object-toolpath", &[("setup", &within)]),
                apart: tr_args("palette-number", &[("n", &(k + 1).to_string())]),
            });
        }
        for (k, r) in project::rows(project, &setup.id).iter().enumerate() {
            if let project::Row::Half(i, h) = r {
                out.push(Object {
                    to: Goto::Toolpath(r.id()),
                    stage: Stage::Toolpaths,
                    name: half_name(i, *h),
                    place: tr_args("palette-object-inlay", &[("setup", &within)]),
                    apart: tr_args("palette-number", &[("n", &(k + 1).to_string())]),
                });
            }
        }
        // Its own list only: an inherited one is the parent's.
        for (k, f) in setup.fixtures.iter().flatten().enumerate() {
            let n = (k + 1).to_string();
            out.push(Object {
                to: Goto::Fixture(setup.id.clone()),
                stage: Stage::Setup,
                name: tr_args(&format!("fixture-{}", f.kind()), &[("n", &n)]),
                place: tr_args("palette-object-fixture", &[("setup", &within)]),
                apart: tr_args("palette-number", &[("n", &n)]),
            });
        }
    }
    for i in &project.inlays {
        for h in Half::ALL.into_iter().filter(|h| i.half(*h).setup.is_none()) {
            out.push(Object {
                to: Goto::Toolpath(half_id(&i.id, h)),
                stage: Stage::Toolpaths,
                name: half_name(i, h),
                place: tr("palette-object-inlay-nowhere"),
                apart: data(&i.id),
            });
        }
    }
    for g in &project.geometry {
        let file = data(file_name(&g.path));
        out.push(Object {
            to: Goto::Model,
            stage: Stage::Model,
            name: file.clone(),
            place: tr("palette-object-model"),
            apart: data(&g.path),
        });
        for b in &g.bodies {
            out.push(Object {
                to: Goto::Body(b.id.clone()),
                stage: Stage::Model,
                name: match &b.name {
                    Some(n) if !n.is_empty() => data(n),
                    _ => tr_args("browser-body", &[("id", &b.id)]),
                },
                place: tr_args("palette-object-body", &[("model", &file)]),
                apart: data(&b.id),
            });
        }
    }
    for library in library_tools::rows(&s.tool_entries) {
        // A nearer library replaces it: the project does not use it.
        if library.overridden {
            continue;
        }
        for t in &library.tools {
            out.push(Object {
                to: Goto::Tool {
                    library: library.key.clone(),
                    tool: t.id.clone(),
                },
                stage: Stage::Library,
                name: t.title(),
                place: tr_args("palette-object-tool", &[("library", &data(&library.name))]),
                apart: format!("{}, {}", data(&library.reference), t.summary()),
            });
        }
    }
    out
}

pub(super) fn rows(s: &Snapshot) -> Vec<Row> {
    let objects = objects(s);
    let same = |o: &Object| format!("{}\n{}", o.name, o.place);
    let keys: Vec<String> = objects.iter().map(same).collect();
    let n = counts(keys.iter().map(String::as_str));
    objects
        .into_iter()
        .map(|o| {
            let place = if n[&same(&o)] > 1 {
                format!("{}, {}", o.place, o.apart)
            } else {
                o.place
            };
            let label = tr_args("palette-goto", &[("name", &o.name)]);
            let mut other = words(&tr("palette-goto"));
            other.extend(words(&place));
            Row {
                label_words: words(&o.name),
                other_words: other,
                entry: Entry {
                    action: Action::GoTo(o.to),
                    stage: o.stage,
                    label,
                    place,
                    keys: None,
                    enabled: true,
                    checked: false,
                    reason: None,
                },
            }
        })
        .collect()
}
