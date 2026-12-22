// SPDX-License-Identifier: MIT OR Apache-2.0

//! The ribbon's groups stand in one row at every width (#126): the pinned
//! Edit and Job groups as high as the others, nothing below the ribbon.

use super::*;
use crate::ui::ribbon::{group_rect_id, vm_for};

const STAGES: [&str; 6] = ["MODEL", "SETUP", "TOOLPATHS", "SIMULATE", "POST", "LIBRARY"];

#[test]
fn every_group_stands_in_one_row_inside_the_ribbon() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    for width in [900.0, 1100.0, 1280.0, 1600.0, 2200.0] {
        h.set_size(egui::vec2(width, 900.0));
        for tab in STAGES {
            stage(&mut h, tab);
            // The pinned groups' width is known from the frame before.
            h.run_steps(2);
            check(&mut h, width, tab);
        }
    }
}

fn check(h: &mut Harness<'static, State>, width: f32, tab: &str) {
    let ribbon = egui::PanelState::load(&h.ctx, egui::Id::new("ribbon"))
        .expect("the ribbon panel")
        .outer_rect;
    let a = app(h);
    let selection = a.ui.selection.clone();
    let groups = vm_for(&a.jobs, &a.ui, &selection).groups;
    let rects: Vec<_> = groups
        .iter()
        .map(|g| {
            let r = h
                .ctx
                .data(|d| d.get_temp::<egui::Rect>(group_rect_id(g.id)));
            (g.id, r.expect("every group is drawn"))
        })
        .collect();
    let (top, bottom) = (rects[0].1.top(), rects[0].1.bottom());
    for (id, r) in &rects {
        let at = format!("{id:?} on {tab} at {width}: {r:?} in {ribbon:?}");
        assert!((r.top() - top).abs() < 0.5, "top {top}, {at}");
        assert!((r.bottom() - bottom).abs() < 0.5, "bottom {bottom}, {at}");
        // The group's name is at its foot.
        assert!(r.bottom() <= ribbon.bottom(), "{at}");
        assert!(r.top() >= ribbon.top(), "{at}");
    }
    // Undo, Redo and Cancel are in view whatever the width (#27).
    for (id, r) in rects.iter().rev().take(2) {
        assert!(
            r.left() >= ribbon.left() && r.right() <= width,
            "{id:?} on {tab} at {width}: {r:?}"
        );
    }
}
