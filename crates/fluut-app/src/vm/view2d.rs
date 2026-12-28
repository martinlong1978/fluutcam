// SPDX-License-Identifier: MIT OR Apache-2.0

//! The 2D view of a Sheet (D19 §5.1): whether the window shows it, and the
//! steps of its grid and rulers. Nothing here is saved in a project.

use crate::vm::artwork::draw::Tool;
use fluut_model::project::DisplayUnit;

/// What the user chose for the view of a Sheet, in this window.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct View2d {
    /// The Sheet shows flat, from above. Other Setups never do.
    pub flat: bool,
    /// The grid shows in the 2D view.
    pub grid: bool,
    /// A drag catches at places of the artwork, at the sheet and at the grid.
    pub snap: bool,
    /// The tool that draws, while one is on (#139).
    pub draw: Option<Tool>,
    /// The window has shown a Sheet.
    met: bool,
}

impl Default for View2d {
    fn default() -> View2d {
        View2d {
            flat: false,
            grid: true,
            snap: true,
            draw: None,
            met: false,
        }
    }
}

impl View2d {
    /// The window shows a Setup, `sheet` when it is a Sheet: the first Sheet
    /// opens the 2D view, and after that the choice of the user stays.
    /// Returns whether the view is flat now.
    pub fn shows(&mut self, sheet: bool) -> bool {
        if sheet && !self.met {
            self.met = true;
            self.flat = true;
        }
        sheet && self.flat
    }

    /// The user chose the 2D or the 3D view.
    pub fn choose(&mut self, flat: bool) {
        self.met = true;
        self.flat = flat;
    }
}

/// The distances between the lines of the grid and the marks of the rulers,
/// mm.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Steps {
    /// Marks with a number.
    pub major: f64,
    /// Marks without one, and the lines that the grid catches at.
    pub minor: f64,
}

/// The least distance between two numbers of a ruler, points.
const NUMBER_ROOM: f64 = 64.0;

impl Steps {
    /// Round steps in the unit of the project, for a view where a point is
    /// `mm_per_pt`: 1, 2 or 5 and tens of them; below an inch halves, down to
    /// 1/64.
    pub fn new(mm_per_pt: f64, unit: DisplayUnit) -> Steps {
        let least = (mm_per_pt * NUMBER_ROOM / unit.mm()).clamp(1e-6, 1e9);
        let (major, parts) = if unit == DisplayUnit::Inch && least <= 1.0 {
            let mut v = 1.0;
            while v / 2.0 >= least && v > 1.0 / 64.0 {
                v /= 2.0;
            }
            (v, 4.0)
        } else {
            let mut ten = 1e-6;
            while ten * 10.0 <= least {
                ten *= 10.0;
            }
            // 1 and 5 have five parts, 2 has four.
            let all = [(1.0, 5.0), (2.0, 4.0), (5.0, 5.0), (10.0, 5.0)];
            let fits = |(m, _): &(f64, f64)| m * ten >= least * (1.0 - 1e-9);
            let (m, parts) = all.into_iter().find(fits).unwrap_or((10.0, 5.0));
            (m * ten, parts)
        };
        Steps {
            major: major * unit.mm(),
            minor: major * unit.mm() / parts,
        }
    }
}

/// Every `step` between `from` and `to`, counted from 0: its number and its
/// place. None when there would be more than a screen can show.
pub fn marks(from: f64, to: f64, step: f64) -> impl Iterator<Item = (i64, f64)> {
    let (a, b) = ((from / step).ceil(), (to / step).floor());
    let all = if a <= b && b - a < 5000.0 {
        a as i64..b as i64 + 1
    } else {
        0..0
    };
    all.map(move |k| (k, k as f64 * step))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_sheet_opens_the_flat_view_and_then_the_user_decides() {
        let mut v = View2d::default();
        assert!(!v.shows(false));
        assert!(!v.flat, "another Setup changes nothing");
        assert!(v.shows(true));
        assert!(!v.shows(false), "only a Sheet is flat");
        v.choose(false);
        assert!(!v.shows(true));
        assert!(!v.shows(true));
        v.choose(true);
        assert!(v.shows(true));
    }

    #[test]
    fn a_choice_before_the_first_sheet_counts() {
        let mut v = View2d::default();
        v.choose(false);
        assert!(!v.shows(true));
    }

    #[test]
    fn the_steps_are_round_and_far_enough_apart() {
        for k in 0..200 {
            let mm_per_pt = 0.001 * 1.1f64.powi(k);
            let s = Steps::new(mm_per_pt, DisplayUnit::Mm);
            let room = s.major / mm_per_pt;
            assert!((63.9..=160.1).contains(&room), "{mm_per_pt}: {s:?}");
            let lead: String = (s.major * 1e9).round().to_string();
            assert!(
                ["1", "2", "5"].contains(&lead.trim_end_matches('0')),
                "{s:?}"
            );
            let parts = s.major / s.minor;
            assert!((parts - parts.round()).abs() < 1e-9);
        }
        let s = Steps::new(1.0, DisplayUnit::Mm);
        assert!((s.major - 100.0).abs() < 1e-9 && (s.minor - 20.0).abs() < 1e-9);
    }

    #[test]
    fn an_inch_has_halves_and_inches_have_tens() {
        let step = |per_pt: f64| Steps::new(per_pt * 25.4, DisplayUnit::Inch).major / 25.4;
        for (per_pt, want) in [
            (0.0001, 1.0 / 64.0),
            (0.003, 0.25),
            (0.007, 0.5),
            (0.014, 1.0),
            (0.02, 2.0),
            (0.1, 10.0),
        ] {
            assert!(
                (step(per_pt) - want).abs() < 1e-9,
                "{per_pt}: {}",
                step(per_pt)
            );
        }
    }

    #[test]
    fn the_marks_lie_between_the_ends() {
        let all: Vec<_> = marks(-25.0, 41.0, 20.0).collect();
        assert_eq!(all, [(-1, -20.0), (0, 0.0), (1, 20.0), (2, 40.0)]);
        assert_eq!(marks(0.0, 1e9, 0.1).count(), 0);
        assert_eq!(marks(1.0, 2.0, 5.0).count(), 0);
    }
}
