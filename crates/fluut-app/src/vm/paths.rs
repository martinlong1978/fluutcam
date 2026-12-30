// SPDX-License-Identifier: MIT OR Apache-2.0

//! Toolpaths that the viewport does not draw (#247). It is a view state, as
//! that of bodies is: a hidden toolpath is still calculated, simulated and
//! posted. A toolpath goes by the id of its row, which a half of a V inlay
//! has too; the tools of one with several go with it.

use super::{Display, Selection};
use crate::session::Snapshot;
use fluut_model::project::{Half, half_id};

impl Display {
    /// Whether the viewport draws the row `id`: the switch is on and its eye
    /// is open.
    pub fn draws_row(&self, id: &str) -> bool {
        !self.paths_off && !self.hidden_paths.contains(id)
    }

    /// Whether the viewport draws `run`: a toolpath, or the part of one that
    /// one of its tools cuts.
    pub fn draws(&self, run: &str) -> bool {
        let row = Selection::of_toolpath(run).row_id();
        row.is_some_and(|id| self.draws_row(&id))
    }
}

/// The ids of all rows of toolpaths: every toolpath, and both halves of
/// every inlay.
pub fn all(s: &Snapshot) -> Vec<String> {
    let toolpaths = s.project.setups.iter().flat_map(|st| &st.toolpaths);
    let halves = (s.project.inlays.iter()).flat_map(|i| Half::ALL.map(|h| half_id(&i.id, h)));
    toolpaths.map(|t| t.id.clone()).chain(halves).collect()
}

/// Shuts every eye but that of `id`, and switches the toolpaths on.
pub fn isolate(d: &mut Display, all: &[String], id: &str) {
    d.paths_off = false;
    d.hidden_paths = all.iter().filter(|x| *x != id).cloned().collect();
}

/// Hides the row `id` if it is drawn, else shows it. With the switch off no
/// toolpath is on the screen, so showing one shows that one alone.
pub fn toggle(d: &mut Display, all: &[String], id: &str) {
    if d.draws_row(id) {
        d.hidden_paths.insert(id.to_owned());
    } else if d.paths_off {
        isolate(d, all, id);
    } else {
        d.hidden_paths.remove(id);
    }
}

/// Whether some toolpath other than `id` is drawn, so Isolate would hide it.
pub fn others_shown(d: &Display, all: &[String], id: &str) -> bool {
    all.iter().any(|x| x != id && d.draws_row(x))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn eyes_and_switch() {
        let all = ids(&["t1", "t2", "i1~plug"]);
        let mut d = Display::default();
        assert!(d.draws("t1") && d.draws("i1~plug"));
        toggle(&mut d, &all, "t1");
        assert!(!d.draws("t1") && d.draws("t2"));
        // The tools of a toolpath, or of a half, go with it.
        assert!(!d.draws("t1~2") && d.draws("t2~1"));
        toggle(&mut d, &all, "i1~plug");
        assert!(!d.draws("i1~plug~2"));
        toggle(&mut d, &all, "i1~plug");
        toggle(&mut d, &all, "t1");
        assert!(d.hidden_paths.is_empty());

        d.paths_off = true;
        assert!(!d.draws("t2") && !others_shown(&d, &all, "t1"));
        // Showing one while all are off shows that one alone.
        toggle(&mut d, &all, "t2");
        assert!(!d.paths_off && d.draws("t2") && !d.draws("t1") && !d.draws("i1~plug"));
        assert!(!others_shown(&d, &all, "t2"));
        assert!(others_shown(&d, &all, "t1"));
        isolate(&mut d, &all, "t1");
        assert!(d.draws("t1") && !d.draws("t2"));
    }
}
