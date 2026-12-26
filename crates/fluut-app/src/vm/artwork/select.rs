// SPDX-License-Identifier: MIT OR Apache-2.0

//! Selecting artwork (D19 §5.1). A click takes the artwork, a double click
//! goes inside it and takes one curve, Shift adds, Esc goes one level up.
//!
//! Nothing here knows of a camera or a picture: a view says which curve is
//! under the pointer, by the id that the scene of the Sheet gives it, and how
//! the user clicked. So every view of a Sheet selects by the same rules.

use crate::session::Snapshot;
use crate::vm::Selection;
use fluut_core::artwork::split;
use fluut_model::Sel;
use std::collections::BTreeSet;

/// The artwork that is selected. It is never empty.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ArtworkSel {
    /// The Sheet it lies on; `None` for artwork that is on no Sheet.
    pub sheet: Option<String>,
    pub what: What,
}

/// All of one or more artworks, or curves of one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum What {
    Whole(BTreeSet<String>),
    /// Inside `artwork`: the ids of its curves, as its drawing has them.
    Curves {
        artwork: String,
        curves: BTreeSet<String>,
    },
}

/// How the user clicked.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Click {
    One,
    /// With Shift: adds, or takes away what is selected.
    Add,
    /// The second click of a double click: goes inside.
    Into,
}

impl Click {
    pub fn of(double: bool, shift: bool) -> Click {
        match (double, shift) {
            (_, true) => Click::Add,
            (true, false) => Click::Into,
            (false, false) => Click::One,
        }
    }
}

impl ArtworkSel {
    pub fn whole(sheet: Option<&str>, artwork: &str) -> ArtworkSel {
        ArtworkSel::several(sheet, [artwork.to_owned()].into())
    }

    pub fn several(sheet: Option<&str>, artworks: BTreeSet<String>) -> ArtworkSel {
        ArtworkSel {
            sheet: sheet.map(str::to_owned),
            what: What::Whole(artworks),
        }
    }

    pub fn curves(sheet: Option<&str>, artwork: &str, curves: BTreeSet<String>) -> ArtworkSel {
        ArtworkSel {
            sheet: sheet.map(str::to_owned),
            what: What::Curves {
                artwork: artwork.to_owned(),
                curves,
            },
        }
    }

    /// The artworks, or the one that the curves are of.
    pub fn artworks(&self) -> Vec<&str> {
        match &self.what {
            What::Whole(a) => a.iter().map(String::as_str).collect(),
            What::Curves { artwork, .. } => vec![artwork],
        }
    }

    /// The only artwork.
    pub fn one(&self) -> Option<&str> {
        match self.artworks()[..] {
            [a] => Some(a),
            _ => None,
        }
    }

    /// The only artwork, all of it.
    pub fn whole_one(&self) -> Option<&str> {
        self.one().filter(|_| !self.is_inside())
    }

    /// Whether the selection is of curves, and not of whole artwork.
    pub fn is_inside(&self) -> bool {
        matches!(self.what, What::Curves { .. })
    }

    /// Whether all of `artwork` on `sheet` is selected.
    pub fn has(&self, sheet: Option<&str>, artwork: &str) -> bool {
        self.sheet.as_deref() == sheet
            && matches!(&self.what, What::Whole(a) if a.contains(artwork))
    }

    /// As picks of a toolpath.
    pub fn picks(&self) -> Vec<Sel> {
        match &self.what {
            What::Whole(a) => a.iter().map(|a| Sel::artwork(a, None)).collect(),
            What::Curves { artwork, curves } => {
                let one = |c: &String| Sel::artwork(artwork, Some(c));
                curves.iter().map(one).collect()
            }
        }
    }

    /// One level up: from the curves to their artwork, from artwork to its
    /// Sheet.
    pub fn up(&self) -> Selection {
        let sheet = self.sheet.as_deref();
        match (&self.what, sheet) {
            (What::Curves { artwork, .. }, _) => ArtworkSel::whole(sheet, artwork).into(),
            (What::Whole(_), Some(s)) => Selection::Setup(s.to_owned()),
            (What::Whole(_), None) => Selection::None,
        }
    }

    /// What is left of it in `s`: artwork that is gone, and curves that the
    /// view does not have any more, are selected no longer.
    pub fn kept(&self, s: &Snapshot) -> Selection {
        let sheet = self.sheet.as_deref();
        let there = |a: &str| match sheet {
            None => s.project.artwork(a).is_some(),
            Some(id) => (s.project.setup(id)).is_some_and(|st| st.placed(a).is_some()),
        };
        match &self.what {
            What::Whole(all) => {
                let left: BTreeSet<String> = all.iter().filter(|a| there(a)).cloned().collect();
                if left.is_empty() {
                    return match sheet.filter(|id| s.project.setup(id).is_some()) {
                        Some(id) => Selection::Setup(id.to_owned()),
                        None => Selection::None,
                    };
                }
                ArtworkSel::several(sheet, left).into()
            }
            What::Curves { artwork, .. } if !there(artwork) => {
                ArtworkSel::whole(sheet, artwork).kept(s)
            }
            What::Curves { artwork, curves } => {
                let known: BTreeSet<&str> = (sheet.and_then(|id| s.scenes.get(id)).into_iter())
                    .flat_map(|x| &x.edge_ids)
                    .filter_map(|e| split(e))
                    .filter(|(a, _)| a == artwork)
                    .map(|(_, c)| c)
                    .collect();
                let left: BTreeSet<String> = (curves.iter())
                    .filter(|c| known.contains(c.as_str()))
                    .cloned()
                    .collect();
                if left.is_empty() {
                    ArtworkSel::whole(sheet, artwork).into()
                } else {
                    ArtworkSel::curves(sheet, artwork, left).into()
                }
            }
        }
    }
}

impl From<ArtworkSel> for Selection {
    fn from(a: ArtworkSel) -> Selection {
        Selection::Artwork(a)
    }
}

/// Takes `x` in, or out when it is there.
fn toggle(set: &BTreeSet<String>, x: &str) -> BTreeSet<String> {
    let mut set = set.clone();
    if !set.remove(x) {
        set.insert(x.to_owned());
    }
    set
}

/// What is selected after a click in a view of the Sheet `sheet`. `hit` is
/// the id of the curve under the pointer in the scene of the Sheet
/// (`a1/e-g1.1.17`), `None` where there is none.
pub fn clicked(now: &Selection, sheet: &str, hit: Option<&str>, how: Click) -> Selection {
    let own = match now {
        Selection::Artwork(a) if a.sheet.as_deref() == Some(sheet) => Some(a),
        _ => None,
    };
    let Some((artwork, curve)) = hit.and_then(split) else {
        return match own {
            // Shift misses: what is there stays.
            Some(a) if how == Click::Add => a.clone().into(),
            _ => Selection::Setup(sheet.to_owned()),
        };
    };
    let on = Some(sheet);
    let inside = match own.map(|a| &a.what) {
        Some(What::Curves { artwork: a, curves }) if a == artwork => Some(curves),
        _ => None,
    };
    let curves = |c: BTreeSet<String>| {
        if c.is_empty() {
            ArtworkSel::whole(on, artwork).into()
        } else {
            ArtworkSel::curves(on, artwork, c).into()
        }
    };
    match (how, inside) {
        (Click::Into, _) | (Click::One, Some(_)) => curves([curve.to_owned()].into()),
        (Click::Add, Some(had)) => curves(toggle(had, curve)),
        (Click::One, None) => ArtworkSel::whole(on, artwork).into(),
        (Click::Add, None) => added(now, on, artwork),
    }
}

/// What a menu that opens over the curve `hit` is for: what is selected, when
/// the curve belongs to it, else the artwork of the curve.
pub fn menu_on(now: &Selection, sheet: &str, hit: &str) -> Selection {
    let Some((artwork, _)) = split(hit) else {
        return now.clone();
    };
    match now {
        Selection::Artwork(a)
            if a.sheet.as_deref() == Some(sheet) && a.artworks().contains(&artwork) =>
        {
            now.clone()
        }
        _ => ArtworkSel::whole(Some(sheet), artwork).into(),
    }
}

/// What is selected after a click with Shift on all of `artwork`: in a view,
/// or on its row in the Browser.
pub fn added(now: &Selection, sheet: Option<&str>, artwork: &str) -> Selection {
    if let Selection::Artwork(a) = now
        && let What::Whole(had) = &a.what
        && a.sheet.as_deref() == sheet
    {
        let left = toggle(had, artwork);
        if left.is_empty() {
            return a.up();
        }
        return ArtworkSel::several(sheet, left).into();
    }
    ArtworkSel::whole(sheet, artwork).into()
}
