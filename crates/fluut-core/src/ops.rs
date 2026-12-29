// SPDX-License-Identifier: MIT OR Apache-2.0

//! Project operations for the application (plan 2026-11-04-app-project-ops):
//! start a project, save it elsewhere, import a model, add a Setup and add a
//! toolpath, each with the defaults of spec 03 §3.9 and D15.
//!
//! Every operation that changes the project is one undo step. None of them
//! asks anything: the caller supplies paths, kinds and names.

use crate::session::Session;
use crate::store::{LoadedSource, ModelStore};
use fluut_cam::geometry::{BodyGeom, SetupGeometry};
use fluut_model::defs::DefRef;
use fluut_model::edit::{Edit, InlayEdit};
use fluut_model::hash::sha256_hex;
use fluut_model::journal::{file_hash, journal_path};
use fluut_model::library::{DefKind, check_tool_ref, resolve_tool_ref, tool_ref_for};
use fluut_model::params::{Num, ToolpathTypeId};
use fluut_model::persist;
use fluut_model::project::{
    AxisX, BodyEntry, ClearanceSpec, DisplayUnit, GeometrySource, Half, HalfSpec, Inlay, Link,
    Project, Setup, SetupKind, SourceKind, StockSpec, Toolpath, ZeroSpec, half_id,
};
use fluut_model::setup::{default_zero, resolve_setup};
use fluut_model::tools::{Tool, ToolShape, ToolStore};
use fluut_model::{Diagnostic, PValue, Sel, Severity};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// Margin of a new three_axis block stock: both X sides, both Y sides and
/// the top, mm (spec 02 §2.1 example).
pub const DEFAULT_STOCK_MARGIN: [i64; 3] = [2, 2, 1];

/// Material of a new Setup: the one the starter tools have cutting data for.
pub const DEFAULT_MATERIAL: &str = "MDF";

/// Machine of a new project (#95): the generic 3-axis router.
pub const MACHINE_THREE_AXIS: &str = fluut_model::machine::DEFAULT_MACHINE;

/// The built-in machine with a rotary axis.
pub const MACHINE_ROTARY: &str = "fluut/generic-4axis-router@1";

/// Extra radius and length of a new cylinder stock around the model, mm.
const CYLINDER_ALLOWANCE: f64 = 1.0;

/// Clearance of a new rotary Setup beyond the stock radius, mm.
const CYLINDER_CLEARANCE: f64 = 10.0;

/// A machine the project can be on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MachineChoice {
    /// `id@major`, as the project's `machine` holds it.
    pub reference: String,
    pub name: String,
    /// It has a rotary axis.
    pub rotary: bool,
    /// Its rotary axes, in the order of the machine file.
    pub rotary_axes: Vec<RotaryAxisName>,
    /// How it changes tools (#80).
    pub tool_change: fluut_model::machine::ToolChangeStyle,
}

/// A rotary axis of a machine as a Setup names it (spec 02 §2.3).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RotaryAxisName {
    /// `A`, `B`, ...
    pub name: String,
    /// The linear axis it turns about, upper case: `X` or `Y`.
    pub parallel_to: String,
}

/// What an import added.
#[derive(Clone, PartialEq, Debug)]
pub struct ImportReport {
    /// The new source's id.
    pub source: String,
    /// Its body ids.
    pub bodies: Vec<String>,
    /// The file was copied into the project folder.
    pub copied: bool,
    /// Load warnings and notes (an assumed unit).
    pub diagnostics: Vec<Diagnostic>,
}

/// The unit that a DXF file names for itself. It is a suggestion only.
pub(crate) fn declared_unit(kind: SourceKind, bytes: &[u8]) -> Option<&'static str> {
    if kind != SourceKind::Dxf {
        return None;
    }
    let read = fluut_io_2d::read_dxf(bytes, &fluut_io_2d::Options::default()).ok()?;
    read.report.unit.map(|u| u.as_str())
}

/// A file that was read to be imported.
#[derive(Debug)]
pub(crate) struct ReadImport {
    file: PathBuf,
    bytes: Vec<u8>,
    pub(crate) src: GeometrySource,
    pub(crate) loaded: LoadedSource,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

pub(crate) fn fail<T>(code: &str, msg: impl Into<String>) -> Result<T, Vec<Diagnostic>> {
    Err(vec![Diagnostic::error(code, msg)])
}

fn abs(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// The path with symbolic links and `..` resolved when it exists.
fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| abs(p))
}

/// The first `prefix<n>` that is not an id of the project.
fn free_id(p: &Project, prefix: &str) -> String {
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| !p.ids().any(|x| x == id))
        .unwrap_or_default()
}

/// The first `prefix<n>` that is not taken.
pub(crate) fn next_id(taken: &BTreeSet<String>, prefix: &str) -> String {
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| !taken.contains(id))
        .unwrap_or_default()
}

/// `a/b/c.step` with `/` separators.
fn slashed(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Copies a folder tree, leaving files that exist at the destination alone.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let dest = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &dest)?;
        } else if !dest.exists() {
            std::fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}

fn io_diag(code: &str, what: &str, e: &std::io::Error) -> Diagnostic {
    Diagnostic::error(code, format!("{what}: {e}"))
}

/// The geometry kind of a file, from its extension.
pub fn source_kind(path: &Path) -> Option<SourceKind> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    Some(match ext.as_str() {
        "step" | "stp" => SourceKind::Step,
        "craftx" => SourceKind::Craftx,
        "stl" => SourceKind::Stl,
        "dxf" => SourceKind::Dxf,
        "svg" => SourceKind::Svg,
        _ => return None,
    })
}

/// The built-in tool a new toolpath of `kind` starts with (plan decision 5).
pub fn default_tool(kind: ToolpathTypeId) -> &'static str {
    use ToolpathTypeId as T;
    match kind {
        T::ManualNc => "",
        T::Face => "fluut/starter#flat-12",
        T::Chamfer2d | T::Engrave => "fluut/starter#vbit-60",
        T::Drill => "fluut/starter#drill-5",
        T::Parallel
        | T::Contour
        | T::Spiral
        | T::Scallop
        | T::SteepAndShallow
        | T::RotaryAlongX
        | T::RotaryAroundA
        | T::RotarySpiral => "fluut/starter#ball-6",
        _ => "fluut/starter#flat-6",
    }
}

impl Session {
    /// Every machine of the library that resolves, once per id and major
    /// version, in id order.
    pub fn machine_choices(&self) -> Vec<MachineChoice> {
        let mut seen = BTreeSet::new();
        for e in self.library.entries() {
            if e.kind == DefKind::Machine {
                seen.insert((e.def.id.clone(), e.def.version.major));
            }
        }
        seen.into_iter()
            .filter_map(|(id, major)| {
                let reference = format!("{id}@{major}");
                let m = self
                    .library
                    .machine(&DefRef::parse(&reference).ok()?)
                    .ok()?;
                Some(MachineChoice {
                    name: if m.fields.name.is_empty() {
                        id
                    } else {
                        m.fields.name.clone()
                    },
                    rotary: m.has_rotary(),
                    rotary_axes: m
                        .fields
                        .axis
                        .rotary
                        .iter()
                        .map(|a| RotaryAxisName {
                            name: a.name.clone(),
                            parallel_to: a.parallel_to.to_ascii_uppercase(),
                        })
                        .collect(),
                    tool_change: m.fields.tool_changer.style,
                    reference,
                })
            })
            .collect()
    }

    /// The machines a new project at `path` can be on: the built-in ones,
    /// those of the user folder `user_dir` and those in the `machines` folder
    /// beside it, in id order.
    pub fn new_project_machines_in(path: &Path, user_dir: Option<&Path>) -> Vec<MachineChoice> {
        let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        Session::start(Project::new("", ""), Some(dir), user_dir).machine_choices()
    }

    /// [`Session::new_project_machines_in`] without a user folder.
    pub fn new_project_machines(path: &Path) -> Vec<MachineChoice> {
        Session::new_project_machines_in(path, None)
    }

    /// Starts a project at `path` (`.fluut` is added when there is no
    /// extension) on `machine` (`id@major`, #95) and writes it, so the file
    /// exists and is valid. The name is the file name; the definitions of the
    /// user folder `user_dir` and those beside the file are loaded. A machine
    /// they do not have is an error.
    pub fn new_project_in(
        path: &Path,
        units: DisplayUnit,
        machine: &str,
        user_dir: Option<&Path>,
    ) -> Result<Session, Vec<Diagnostic>> {
        let mut path = path.to_path_buf();
        if path.extension().is_none() {
            path.set_extension("fluut");
        }
        let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            return fail(
                "model.project.save",
                format!("{} is not a file name", path.display()),
            );
        };
        let mut project = Project::new(&stem, machine);
        project.units = units;
        let dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        let mut s = Session::start(project, Some(dir), user_dir);
        let unknown = s.machine_errors();
        if !unknown.is_empty() {
            return Err(unknown);
        }
        s.path = Some(path);
        s.save().map_err(|d| vec![d])?;
        Ok(s)
    }

    /// [`Session::new_project_in`] without a user folder.
    pub fn new_project(
        path: &Path,
        units: DisplayUnit,
        machine: &str,
    ) -> Result<Session, Vec<Diagnostic>> {
        Session::new_project_in(path, units, machine, None)
    }

    /// Whether the project differs from the last save (or from the file as
    /// opened). Undoing back to the saved state makes it clean again.
    pub fn is_dirty(&self) -> bool {
        self.project != self.saved
    }

    /// Saves the project as `path` and makes that its file. In another
    /// folder, the geometry files and the project-layer definition folders
    /// are copied there first, so paths stay as they are; a geometry path
    /// that leaves the project folder is changed to a copy beside the new
    /// file (which restarts the undo history). A linked model is not
    /// copied: its path is rewritten to name the same file. The undo history is kept
    /// otherwise.
    pub fn save_as(&mut self, path: &Path) -> Result<(), Diagnostic> {
        let mut path = path.to_path_buf();
        if path.extension().is_none() {
            path.set_extension("fluut");
        }
        let new_dir = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        // Another file is another project: its lock first (spec 01 §1.9).
        let same = self.path.as_deref().is_some_and(|p| real(p) == real(&path));
        let new_lock = self.lock_for_save_as(&path, same)?;
        let moved = real(&new_dir) != real(&self.dir);
        if moved {
            self.copy_beside(&new_dir)?;
        }
        if moved {
            self.rebase_tool_references(&new_dir);
        }
        let saved = persist::save(&path, &self.project_for_file()).map_err(|e| {
            Diagnostic::error("model.project.save", format!("{}: {e}", path.display()))
        })?;
        self.path = Some(path.clone());
        self.dir = new_dir;
        self.saved = self.project.clone();
        self.saved_as(&path, new_lock);
        // The journal follows the project file: empty, beside the new file.
        if let Some(j) = self.doc_journal_mut() {
            let target = journal_path(&path);
            j.move_to(&target, &file_hash(&saved.bytes)).map_err(|e| {
                Diagnostic::error("model.journal.reset", format!("{}: {e}", target.display()))
            })?;
        }
        Ok(())
    }

    /// Rewrites the relative tool library references to name the same
    /// files from `new_dir`. The libraries themselves stay where they are:
    /// they are shared, not part of the project folder (D06 §7.2.1).
    fn rebase_tool_references(&mut self, new_dir: &Path) {
        let old = self.dir.clone();
        for r in &mut self.project.tool_libraries {
            if check_tool_ref(r).is_ok() && !Path::new(r.as_str()).is_absolute() {
                *r = tool_ref_for(new_dir, &resolve_tool_ref(&old, r));
            }
        }
        self.tool_refs = self.project.tool_libraries.clone();
    }

    /// Copies what the project needs from its folder to `new_dir`.
    fn copy_beside(&mut self, new_dir: &Path) -> Result<(), Diagnostic> {
        let err = |what: String, e: &std::io::Error| io_diag("model.project.save", &what, e);
        std::fs::create_dir_all(new_dir).map_err(|e| err(new_dir.display().to_string(), &e))?;
        for i in 0..self.project.geometry.len() {
            let g = &self.project.geometry[i];
            let rel = PathBuf::from(&g.path);
            let from = self.dir.join(&rel);
            if g.kind == SourceKind::Craftx {
                // A linked model stays where its design writes it: the new
                // project refers to the same file.
                let to = tool_ref_for(new_dir, &from);
                self.project.geometry[i].path = to;
                continue;
            }
            let escapes =
                rel.is_absolute() || rel.components().any(|c| matches!(c, Component::ParentDir));
            let dest_rel = if escapes {
                unique_name(new_dir, &from)
            } else {
                rel.clone()
            };
            let dest = new_dir.join(&dest_rel);
            if from.is_file() && !dest.exists() {
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| err(parent.display().to_string(), &e))?;
                }
                std::fs::copy(&from, &dest).map_err(|e| err(dest.display().to_string(), &e))?;
            }
            if escapes {
                self.project.geometry[i].path = slashed(&dest_rel);
            }
        }
        for folder in ["tools", "machines", "posts", "templates"] {
            let from = self.dir.join(folder);
            if from.is_dir() {
                copy_tree(&from, &new_dir.join(folder))
                    .map_err(|e| err(from.display().to_string(), &e))?;
            }
        }
        Ok(())
    }

    /// Adds the geometry file `file` as a new source, with the unit assumed
    /// for STL, DXF and SVG files (the project's). See
    /// [`Session::import_model_unit`].
    pub fn import_model(&mut self, file: &Path) -> Result<ImportReport, Vec<Diagnostic>> {
        self.import_model_unit(file, None)
    }

    /// Adds the geometry file `file` (STEP, craft exchange, STL, DXF or SVG
    /// by extension) as a new source, one undo step. The file is read
    /// first; nothing changes unless it gives bodies. A file inside the
    /// project folder is referenced where it is, any other is copied into
    /// the folder (plan decision 1), except a linked model (`.craftx`),
    /// which is always referenced where it is. `unit` (`mm`, `in`, …) is the unit of an STL or DXF
    /// file; `None` assumes the project's.
    pub fn import_model_unit(
        &mut self,
        file: &Path,
        unit: Option<&str>,
    ) -> Result<ImportReport, Vec<Diagnostic>> {
        let read = self.read_import(file, unit)?;
        self.add_import(read, |_, add| add)
    }

    /// Reads `file` as a new source. Nothing changes.
    pub(crate) fn read_import(
        &self,
        file: &Path,
        unit: Option<&str>,
    ) -> Result<ReadImport, Vec<Diagnostic>> {
        if self.path.is_none() {
            return fail(
                "model.import.no_project",
                "save the project first: geometry paths are stored relative to its folder",
            );
        }
        let Some(kind) = source_kind(file) else {
            return fail(
                "model.import.kind",
                format!(
                    "{}: not a STEP, craft exchange, STL, DXF or SVG file",
                    file.display()
                ),
            );
        };
        let file = abs(file);
        let bytes = std::fs::read(&file).map_err(|e| {
            vec![io_diag(
                "model.import.read",
                &format!("cannot read {}", file.display()),
                &e,
            )]
        })?;
        let mut notes = Vec::new();
        let unit = match kind {
            SourceKind::Stl | SourceKind::Dxf => Some(unit.map_or_else(
                || {
                    let u = match self.project.units {
                        DisplayUnit::Mm => "mm",
                        DisplayUnit::Inch => "in",
                    };
                    let says = declared_unit(kind, &bytes).map_or_else(String::new, |d| {
                        format!(" (the file says `{d}`, which many programs write unasked)")
                    });
                    notes.push(Diagnostic::warning(
                        "model.import.unit_assumed",
                        format!(
                            "{} carries no reliable unit{says}; assuming {u}, the project unit",
                            file.display()
                        ),
                    ));
                    u.to_owned()
                },
                str::to_owned,
            )),
            _ => unit.map(str::to_owned),
        };
        let id = free_id(&self.project, "g");
        let src = GeometrySource {
            id: id.clone(),
            // Absolute for the trial load: `dir.join` keeps an absolute path.
            path: file.to_string_lossy().into_owned(),
            kind,
            hash: None,
            unit,
            bodies: Vec::new(),
            link: None,
        };
        let mut fresh = ModelStore::new();
        let diags = fresh.load(&src, &self.dir);
        if diags.iter().any(|d| d.severity == Severity::Error) {
            return Err(diags);
        }
        let Some(loaded) = fresh.source(&id).cloned() else {
            return fail(
                "model.import.empty",
                format!("{} gave no geometry", file.display()),
            );
        };
        if !loaded.bodies.iter().any(crate::store::has_shape) {
            let mut d = diags;
            d.push(Diagnostic::error(
                "model.import.empty",
                format!(
                    "{} has no {} to machine",
                    file.display(),
                    if kind == SourceKind::Stl {
                        "triangles"
                    } else {
                        "solids or curves"
                    }
                ),
            ));
            return Err(d);
        }
        for b in &loaded.bodies {
            if let Some(other) = self
                .project
                .geometry
                .iter()
                .find(|g| g.bodies.iter().any(|e| e.id == b.id))
            {
                return fail(
                    "model.import.body_ids",
                    format!(
                        "body `{}` of {} has the id of a body of `{}`; two sources with the \
                         same body ids are not supported yet",
                        b.id,
                        file.display(),
                        other.id
                    ),
                );
            }
        }
        notes.extend(diags);
        Ok(ReadImport {
            file,
            bytes,
            src,
            loaded,
            diagnostics: notes,
        })
    }

    /// Adds a source that was read. `edit` gets its id and the edit that adds
    /// it, and gives the edit to make: the one undo step of the import.
    pub(crate) fn add_import(
        &mut self,
        read: ReadImport,
        edit: impl FnOnce(&str, Edit) -> Edit,
    ) -> Result<ImportReport, Vec<Diagnostic>> {
        let ReadImport {
            file,
            bytes,
            mut src,
            loaded,
            diagnostics,
        } = read;
        let (id, kind) = (src.id.clone(), src.kind);
        // Place the file: referenced inside the project folder, else copied.
        // A linked model is always referenced where it is, so its design's
        // next save is seen (spec 02 §2.6.4).
        let dir_real = real(&self.dir);
        let (rel, copied) = match real(&file).strip_prefix(&dir_real) {
            Ok(r) => (slashed(r), false),
            Err(_) if kind == SourceKind::Craftx => (tool_ref_for(&self.dir, &file), false),
            Err(_) => {
                let (name, existed) = copy_name(&self.dir, &file, &bytes);
                if !existed {
                    std::fs::write(self.dir.join(&name), &bytes).map_err(|e| {
                        vec![io_diag(
                            "model.import.copy",
                            &format!("cannot copy into {}", self.dir.display()),
                            &e,
                        )]
                    })?;
                }
                (name, !existed)
            }
        };
        src.path = rel.clone();
        src.hash = Some(loaded.hash.clone());
        src.link = loaded.link.as_ref().map(|l| Link {
            source_id: l.source_id.clone(),
            revision: l.revision.clone(),
        });
        src.bodies = loaded
            .bodies
            .iter()
            .map(|b| {
                let name = match &b.geom {
                    BodyGeom::Brep(x) => x.name.clone(),
                    BodyGeom::Wire(w) => w.name.clone(),
                };
                BodyEntry {
                    id: b.id.clone(),
                    name: (!name.is_empty()).then_some(name),
                }
            })
            .collect();
        let bodies: Vec<String> = src.bodies.iter().map(|b| b.id.clone()).collect();
        if let Err(e) = self.apply(edit(&id, Edit::add_geometry(None, &src))) {
            if copied {
                let _ = std::fs::remove_file(self.dir.join(&rel));
            }
            return fail("model.import.apply", e.to_string());
        }
        self.store.insert(&id, loaded);
        Ok(ImportReport {
            source: id,
            bodies,
            copied,
            diagnostics,
        })
    }

    /// Adds a Setup named `name` with the defaults of plan decision 4, one
    /// undo step. With `based_on`, the Setup inherits everything but its
    /// kind (spec 03 §3.9.4) and takes the parent's stock as `from_previous`.
    /// Returns the new Setup's id.
    pub fn add_setup(
        &mut self,
        kind: SetupKind,
        based_on: Option<&str>,
        name: &str,
    ) -> Result<String, Diagnostic> {
        let id = free_id(&self.project, "s");
        let mut s = Setup::new(&id, name);
        match based_on {
            Some(parent) => {
                let p = resolve_setup(&self.project, parent)?;
                if (p.kind == SetupKind::Sheet) != (kind == SetupKind::Sheet) {
                    return Err(Diagnostic::error(
                        "setup.add.kind",
                        format!(
                            "a {kind} Setup cannot be based on the {} Setup `{parent}`: a Sheet \
                             can only be based on a Sheet, and only a Sheet on it",
                            p.kind
                        ),
                    ));
                }
                if p.kind.is_rotary() != kind.is_rotary() {
                    return Err(Diagnostic::error(
                        "setup.add.kind",
                        format!(
                            "a {kind} Setup cannot be based on the {} Setup `{parent}`: \
                             orientation and zero could not be inherited",
                            p.kind
                        ),
                    ));
                }
                s.based_on = Some(parent.to_owned());
                if p.kind != kind {
                    s.kind = Some(kind);
                }
                // A Sheet starts with a full sheet of the size of its parent.
                if kind != SetupKind::Sheet {
                    s.stock = Some(StockSpec::FromPrevious);
                }
            }
            None => {
                s.kind = Some(kind);
                s.material = Some(DEFAULT_MATERIAL.to_owned());
                // Every Setup uses the project's machine (#95): a rotary
                // or indexed Setup needs a rotary axis on it.
                if kind.is_rotary() {
                    let rotary = self
                        .resolve_machine(&self.project.machine)
                        .is_ok_and(|m| m.has_rotary());
                    if !rotary {
                        return Err(Diagnostic::error(
                            "setup.add.machine",
                            format!(
                                "a {kind} Setup needs a machine with a rotary axis, and the \
                                 project's machine `{}` has none: change the project machine \
                                 first",
                                self.project.machine
                            ),
                        ));
                    }
                    self.rotary_defaults(&mut s)?;
                } else if kind == SetupKind::Sheet {
                    // No size: a guess would be cut. The Setup asks for it.
                    s.zero = Some(default_zero(kind));
                } else {
                    s.stock = Some(StockSpec::Block {
                        margin: Some(DEFAULT_STOCK_MARGIN.map(Num::int)),
                        size: None,
                    });
                    s.zero = Some(ZeroSpec::default());
                }
            }
        }
        self.apply(Edit::add_setup(None, &s))
            .map_err(|e| Diagnostic::error("setup.add", e.to_string()))?;
        Ok(id)
    }

    /// Cylinder stock, zero and clearance for a rotary or indexed Setup,
    /// from the bounds of the model about the +X axis (the default
    /// orientation).
    fn rotary_defaults(&self, s: &mut Setup) -> Result<(), Diagnostic> {
        let g = SetupGeometry {
            bodies: self.store.bodies().cloned().collect(),
        };
        let b = g.bounds(1e-3);
        if g.bodies.is_empty() || b.is_empty() {
            return Err(Diagnostic::error(
                "setup.add.no_model",
                "import a model before adding a rotary or indexed Setup: its stock is sized from it",
            ));
        }
        let (y0, y1, z0, z1) = (b.min.y(), b.max.y(), b.min.z(), b.max.z());
        let r = [y0, y1]
            .iter()
            .flat_map(|y| [z0, z1].map(|z| libm::hypot(*y, z)))
            .fold(0.0, f64::max);
        let radius = r + CYLINDER_ALLOWANCE;
        let length = b.max.x() - b.min.x() + 2.0 * CYLINDER_ALLOWANCE;
        s.stock = Some(StockSpec::Cylinder {
            radius: Num::float(radius),
            length: Num::float(length),
        });
        s.zero = Some(ZeroSpec::OnAxis {
            x: AxisX::StockLeft,
        });
        s.clearance = Some(ClearanceSpec::Cylinder {
            radius: Num::float(radius + CYLINDER_CLEARANCE),
        });
        Ok(())
    }

    /// Adds a toolpath of `kind` named `name` at the end of `setup`, with
    /// the default tool ([`default_tool`]) and every parameter at its D15
    /// default, one undo step. On a Sheet a contour cuts through the sheet
    /// ([`fluut_model::sheet::new_toolpath`]). Returns the new toolpath's id.
    pub fn add_toolpath(
        &mut self,
        setup: &str,
        kind: ToolpathTypeId,
        name: &str,
    ) -> Result<String, Diagnostic> {
        self.add_toolpath_with(setup, kind, name, None)
    }

    /// [`Session::add_toolpath`] with something picked already: `pick` is
    /// a selection field of the type and what goes into it (#72).
    pub fn add_toolpath_with(
        &mut self,
        setup: &str,
        kind: ToolpathTypeId,
        name: &str,
        pick: Option<(&str, Vec<Sel>)>,
    ) -> Result<String, Diagnostic> {
        if self.project.setup(setup).is_none() {
            return Err(Diagnostic::error(
                "setup.missing",
                format!("Setup `{setup}` is not in the project"),
            ));
        }
        let setup_kind = resolve_setup(&self.project, setup).map(|r| r.kind);
        let id = next_id(&self.taken_ids(), "t");
        let tool = default_tool(kind);
        let tool = if self.tools.get(tool).is_some() {
            tool
        } else {
            ""
        };
        let mut t = Toolpath::new(&id, name, kind, tool);
        if let Some((path, sel)) = pick {
            t.params
                .set(path, Some(PValue::Selection(sel)))
                .map_err(|e| Diagnostic::error("toolpath.add", e))?;
        }
        if let Ok(kind) = setup_kind {
            fluut_model::sheet::new_toolpath(&mut t, kind);
        }
        self.apply(Edit::add_toolpath(setup, None, &t))
            .map_err(|e| Diagnostic::error("toolpath.add", e.to_string()))?;
        Ok(id)
    }
}

impl Session {
    /// Adds the inlay `new` with a free id, each half at the end of its Sheet
    /// (D19 §3.9): one undo step. Its own id is not used, and without a V
    /// tool it gets the usual one. A Setup that is no Sheet, artwork that is
    /// not in the project and numbers that cannot be are errors, and change
    /// nothing. The depth of the pocket may be given later. Returns the id.
    pub fn add_inlay(&mut self, new: Inlay) -> Result<String, Diagnostic> {
        let id = next_id(&self.taken_ids(), "i");
        let mut i = Inlay { id, ..new };
        if self.project.artwork(&i.artwork).is_none() {
            return Err(Diagnostic::error(
                "inlay.artwork.missing",
                format!("artwork `{}` is not in the project", i.artwork),
            ));
        }
        for half in Half::ALL {
            let Some(s) = &i.half(half).setup else {
                continue;
            };
            if self.project.setup(s).is_none() {
                return Err(Diagnostic::error(
                    "setup.missing",
                    format!("Setup `{s}` is not in the project"),
                ));
            }
            if !self.is_sheet(s) {
                return Err(no_sheet(s));
            }
        }
        let wrong = crate::inlay::numbers(&i).into_iter();
        let mut wrong = wrong.filter(|d| d.code != "inlay.pocket_depth.missing");
        if let Some(d) = wrong.next() {
            return Err(d);
        }
        let tool = default_tool(ToolpathTypeId::Engrave);
        if i.tool.is_empty() && self.tools.get(tool).is_some() {
            i.tool = tool.to_owned();
        }
        self.apply(Edit::Inlay(InlayEdit::add(None, &i)))
            .map_err(|e| Diagnostic::error("inlay.add", e.to_string()))?;
        Ok(i.id)
    }
}

fn no_sheet(setup: &str) -> Diagnostic {
    Diagnostic::error(
        "inlay.setup.kind",
        format!("Setup `{setup}` is no Sheet: an inlay is cut from sheets"),
    )
}

/// Where the plugs of new inlays go.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PlugSheet {
    On(String),
    /// A new Sheet with this name, like that of the pocket: its size, its
    /// material and its zero, and nothing on it.
    New(String),
}

/// The V tool of a new inlay: the usual one of a V-carving, or else the first
/// in the loaded libraries that an inlay can have.
pub fn usual_v_tool(tools: &ToolStore) -> Option<String> {
    let usual = default_tool(ToolpathTypeId::Engrave);
    let fits = |t: &Tool| t.shape == ToolShape::V && t.v_angle().is_some();
    if tools.get(usual).is_some_and(fits) {
        return Some(usual.to_owned());
    }
    let all = tools.libraries();
    all.flat_map(|l| l.tools.iter().map(move |t| (l, t)))
        .find(|(_, t)| fits(t))
        .map(|(l, t)| format!("{}#{}", l.id, t.id))
}

/// The edit that makes an inlay of each of the `artworks` that lie on the
/// Sheet `sheet`, with its pocket there, and the ids of the new inlays: one
/// undo step, a new Sheet for the plugs included. A plug is in the middle of
/// its Sheet; those of several lie as their artworks do. The depth of the
/// pockets is to be given later. No new id is one of `taken`.
pub fn inlays_edit(
    p: &Project,
    tools: &ToolStore,
    mut taken: BTreeSet<String>,
    sheet: &str,
    artworks: &[String],
    plugs: &PlugSheet,
) -> Result<(Edit, Vec<String>), Diagnostic> {
    let sheet_of = |id: &str| {
        let s = p.setup(id).ok_or_else(|| {
            Diagnostic::error(
                "setup.missing",
                format!("Setup `{id}` is not in the project"),
            )
        })?;
        let r = resolve_setup(p, id)?;
        if r.kind == SetupKind::Sheet {
            Ok((s, r))
        } else {
            Err(no_sheet(id))
        }
    };
    let (on, like) = sheet_of(sheet)?;
    let mut edits = Vec::new();
    let plug_on = match plugs {
        PlugSheet::On(id) => sheet_of(id)?.1.id,
        PlugSheet::New(name) => {
            let mut s = Setup::new(&free_id(p, "s"), name);
            s.kind = Some(SetupKind::Sheet);
            s.material = like.material;
            s.zero = Some(like.zero);
            s.sheet = like.sheet;
            s.clearance = like.clearance;
            edits.push(Edit::add_setup(None, &s));
            s.id
        }
    };
    let tool = usual_v_tool(tools).unwrap_or_default();
    let mut ids = Vec::new();
    for a in artworks {
        let (Some(art), Some(lies)) = (p.artwork(a), on.placed(a)) else {
            return Err(Diagnostic::error(
                "inlay.artwork.unplaced",
                format!("artwork `{a}` is not on the Sheet `{sheet}`"),
            ));
        };
        let id = next_id(&taken, "i");
        taken.insert(id.clone());
        // Without a name it shows its id.
        let mut i = Inlay::new(&id, &art.name, a, &tool);
        i.pocket = HalfSpec::on(Some(sheet));
        i.plug = HalfSpec::on(Some(&plug_on));
        if artworks.len() > 1 {
            i.plug.anchor = lies.anchor;
            i.plug.at = lies.at;
        }
        edits.push(Edit::Inlay(InlayEdit::add(None, &i)));
        ids.push(id);
    }
    let label = "Add V inlay".to_owned();
    Ok((Edit::Group { label, edits }, ids))
}

/// The edit that copies the inlay `id`, each half to just after itself, and
/// the id of the copy. The copy has the same artwork, so its pocket is in the
/// same place until it gets another.
pub fn copy_inlay_edit(
    p: &Project,
    taken: &BTreeSet<String>,
    id: &str,
    name: &str,
) -> Result<(Edit, String), Diagnostic> {
    let Some(k) = p.inlays.iter().position(|i| i.id == id) else {
        return Err(Diagnostic::error(
            "inlay.missing",
            format!("inlay `{id}` is not in the project"),
        ));
    };
    let mut copy = p.inlays[k].clone();
    copy.id = next_id(taken, "i");
    copy.name = name.to_owned();
    for h in Half::ALL {
        if copy.half(h).setup.is_some() {
            copy.half_mut(h).after = Some(half_id(id, h));
        }
    }
    let label = format!("Duplicate {id}");
    let edits = vec![Edit::Inlay(InlayEdit::add(Some(k + 1), &copy))];
    Ok((Edit::Group { label, edits }, copy.id))
}

impl Session {
    /// Does [`inlays_edit`]; returns the ids of the new inlays.
    pub fn make_inlays(
        &mut self,
        sheet: &str,
        artworks: &[String],
        plugs: &PlugSheet,
    ) -> Result<Vec<String>, Diagnostic> {
        let taken = self.taken_ids();
        let (e, ids) = inlays_edit(&self.project, &self.tools, taken, sheet, artworks, plugs)?;
        self.apply(e)
            .map_err(|e| Diagnostic::error("inlay.add", e.to_string()))?;
        Ok(ids)
    }

    /// Does [`copy_inlay_edit`]; returns the id of the copy.
    pub fn duplicate_inlay(&mut self, id: &str, name: &str) -> Result<String, Diagnostic> {
        let (e, new) = copy_inlay_edit(&self.project, &self.taken_ids(), id, name)?;
        self.apply(e)
            .map_err(|e| Diagnostic::error("inlay.duplicate", e.to_string()))?;
        Ok(new)
    }
}

/// What a template is applied to (#54).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum TemplateTarget<'a> {
    /// A new Setup named `name`, at the end.
    Setup { name: &'a str },
    /// A new toolpath named `name` at the end of Setup `setup`.
    Toolpath { setup: &'a str, name: &'a str },
}

impl Session {
    /// Applies template `template` (a reference such as `user/mdf@1`, from
    /// any layer) to make a new Setup or toolpath, one undo step. A toolpath
    /// template takes the default tool of its type; the toolpaths of a Setup
    /// template keep the tools the template names. Returns the new id.
    ///
    /// Later changes to the template do not reach what it made.
    pub fn apply_template(
        &mut self,
        template: &str,
        target: TemplateTarget<'_>,
    ) -> Result<String, Diagnostic> {
        let bad = |m: String| Diagnostic::error("template.apply", m);
        let r = DefRef::parse(template).map_err(|e| bad(format!("`{template}`: {e}")))?;
        let t = self.library.template(&r).map_err(|e| bad(e.to_string()))?;
        let mut taken = self.taken_ids();
        let fresh = |prefix: &str, taken: &mut BTreeSet<String>| {
            let id = next_id(taken, prefix);
            taken.insert(id.clone());
            id
        };
        let (id, target) = match target {
            TemplateTarget::Setup { name } => {
                let id = fresh("s", &mut taken);
                let name = name.to_owned();
                (
                    id.clone(),
                    fluut_model::template::Target::Setup {
                        at: None,
                        id,
                        name: Some(name),
                        tool: String::new(),
                    },
                )
            }
            TemplateTarget::Toolpath { setup, name } => {
                if self.project.setup(setup).is_none() {
                    return Err(Diagnostic::error(
                        "setup.missing",
                        format!("Setup `{setup}` is not in the project"),
                    ));
                }
                let kind = t
                    .resolved
                    .table
                    .get("toolpath")
                    .and_then(|x| x.get("type"))
                    .and_then(|x| x.as_str())
                    .and_then(ToolpathTypeId::parse);
                let tool = kind.map_or("", default_tool);
                let tool = if self.tools.get(tool).is_some() {
                    tool
                } else {
                    ""
                };
                let id = fresh("t", &mut taken);
                (
                    id.clone(),
                    fluut_model::template::Target::Toolpath {
                        setup: setup.to_owned(),
                        at: None,
                        id,
                        name: Some(name.to_owned()),
                        tool: tool.to_owned(),
                    },
                )
            }
        };
        let edit = self
            .library
            .apply_template(&r, &target, &self.tools, &mut || fresh("t", &mut taken))
            .map_err(|e| bad(e.to_string()))?;
        self.apply(edit).map_err(|e| bad(e.to_string()))?;
        Ok(id)
    }
}

impl Session {
    /// Copies toolpath `id` to just after itself, named `name`, one undo
    /// step. Returns the copy's id.
    pub fn duplicate_toolpath(&mut self, id: &str, name: &str) -> Result<String, Diagnostic> {
        let new_id = next_id(&self.taken_ids(), "t");
        let Some((_, t)) = self.project.toolpath(id) else {
            return Err(Diagnostic::error(
                "toolpath.missing",
                format!("toolpath `{id}` is not in the project"),
            ));
        };
        let quoted = PValue::Enum(name.to_owned()).to_toml();
        let edit = Edit::Group {
            label: format!("Duplicate {id}"),
            edits: vec![
                Edit::DuplicateAs {
                    toolpath: id.to_owned(),
                    new_id: new_id.clone(),
                    new_type: t.kind().as_str().to_owned(),
                },
                Edit::set_toolpath_field(&new_id, "name", Some(&quoted)),
            ],
        };
        self.apply(edit)
            .map_err(|e| Diagnostic::error("toolpath.duplicate", e.to_string()))?;
        Ok(new_id)
    }
}

impl Session {
    /// Copies Setup `id` and its toolpaths to just after itself, named
    /// `name`, one undo step. The copy has the same parent; Setups based
    /// on the original stay with it. Returns the copy's id.
    pub fn duplicate_setup(&mut self, id: &str, name: &str) -> Result<String, Diagnostic> {
        let Some(at) = self.project.setup_index(id) else {
            return Err(Diagnostic::error(
                "setup.missing",
                format!("Setup `{id}` is not in the project"),
            ));
        };
        let mut copy: Setup = (*self.project.setups[at]).clone();
        copy.id = free_id(&self.project, "s");
        copy.name = name.to_owned();
        let taken = self.taken_ids();
        let free = (1..)
            .map(|n| format!("t{n}"))
            .filter(|t| !taken.contains(t));
        for (t, new_id) in copy.toolpaths.iter_mut().zip(free) {
            t.id = new_id;
        }
        let edit = Edit::Group {
            label: format!("Duplicate {id}"),
            edits: vec![Edit::add_setup(Some(at + 1), &copy)],
        };
        self.apply(edit)
            .map_err(|e| Diagnostic::error("setup.duplicate", e.to_string()))?;
        Ok(copy.id)
    }
}

/// A file name for a copy of `from` in `dir` that nothing uses.
fn unique_name(dir: &Path, from: &Path) -> PathBuf {
    let stem = from
        .file_stem()
        .map_or_else(|| "file".to_owned(), |s| s.to_string_lossy().into_owned());
    let ext = from
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut name = format!("{stem}{ext}");
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("{stem}-{n}{ext}");
        n += 1;
    }
    PathBuf::from(name)
}

/// The name for a copy of `file` in `dir`, and whether a file with the same
/// content is already there under it.
fn copy_name(dir: &Path, file: &Path, bytes: &[u8]) -> (String, bool) {
    let hash = sha256_hex(bytes);
    let stem = file
        .file_stem()
        .map_or_else(|| "model".to_owned(), |s| s.to_string_lossy().into_owned());
    let ext = file
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut name = format!("{stem}{ext}");
    let mut n = 2;
    loop {
        match std::fs::read(dir.join(&name)) {
            Err(_) => return (name, false),
            Ok(b) if sha256_hex(&b) == hash => return (name, true),
            Ok(_) => {
                name = format!("{stem}-{n}{ext}");
                n += 1;
            }
        }
    }
}
