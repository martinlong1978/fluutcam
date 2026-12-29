// SPDX-License-Identifier: MIT OR Apache-2.0

//! A pocket on a loop that is not at one height asks for the depth on the
//! Bottom row (#240).

use super::*;
use crate::jobs::CalcTargets;
use crate::session::ToolpathStatus;
use egui::accesskit::Role;
use std::fmt::Write as _;

/// A project whose drawing is a floor with a channel 6.35 mm deep running out
/// of it: the loop goes down round the end of the channel.
fn channel_project() -> PathBuf {
    let dir = temp("stepped-loop");
    std::fs::create_dir_all(dir.join("tools")).unwrap();
    let plate = project("plate");
    std::fs::copy(
        plate.with_file_name("tools").join("shop.toml"),
        dir.join("tools/shop.toml"),
    )
    .unwrap();
    let points: [[f64; 3]; 10] = [
        [0.0, 0.0, 0.0],
        [40.0, 0.0, 0.0],
        [40.0, 11.0, 0.0],
        [40.0, 12.5, -4.5],
        [40.0, 15.0, -6.35],
        [40.0, 17.5, -4.5],
        [40.0, 19.0, 0.0],
        [40.0, 30.0, 0.0],
        [0.0, 30.0, 0.0],
        [0.0, 0.0, 0.0],
    ];
    let mut dxf = String::from("0\nSECTION\n2\nENTITIES\n");
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        write!(
            dxf,
            "0\nLINE\n8\nLOOP\n10\n{}\n20\n{}\n30\n{}\n",
            a[0], a[1], a[2]
        )
        .unwrap();
        write!(dxf, "11\n{}\n21\n{}\n31\n{}\n", b[0], b[1], b[2]).unwrap();
    }
    dxf += "0\nENDSEC\n0\nEOF\n";
    std::fs::write(dir.join("loop.dxf"), dxf).unwrap();
    let text = r#"format  = "fluut.project/1"
name    = "Loop"
units   = "mm"
machine = "fluut/generic-3axis-router@1"

[[geometry]]
id   = "g1"
path = "loop.dxf"
kind = "dxf"
unit = "mm"

  [[geometry.body]]
  id   = "b-g1.1"
  name = "LOOP"

[[setup]]
id       = "s1"
name     = "Top"
kind     = "three_axis"
material = "MDF"
stock    = { kind = "block", margin = [5, 5, 0] }
zero     = { method = "stock_top_corner", corner = "front_left" }

  [[setup.toolpath]]
  id   = "t1"
  name = "Floor"
  type = "pocket_2d"
  tool = "shop#flat-6"

    [setup.toolpath.geometry]
    drive_curves = [{ body = "b-g1.1" }]
"#;
    let file = dir.join("loop.fluut");
    std::fs::write(&file, text).unwrap();
    file
}

#[test]
fn a_stepped_loop_asks_for_the_depth_on_the_bottom_row() {
    let mut h = harness();
    h.step();
    open(&mut h, channel_project());
    app(&mut h).ui.select_toolpath("t1");
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    app(&mut h).ui.inspector_tab = 2;
    h.run_steps(3);
    let s = snapshot(&mut h);
    assert_eq!(s.status("t1"), ToolpathStatus::Error);
    // Under the list of Bottom, the last row of the tab.
    let row = h.get_by_role_and_label(Role::ComboBox, "Bottom").rect();
    let said = (h.query_all_by_label_contains("-6.350 mm the lowest"))
        .find(|n| n.rect().left() > row.left() - 20.0 && n.rect().top() >= row.bottom());
    let said = said.expect("no message on the Bottom row").rect();
    let above = h
        .get_by_role_and_label(Role::ComboBox, "Start depth")
        .rect();
    assert!(said.top() > row.top() && row.top() > above.bottom());
    // The number of the message, typed as it stands, is what is cut to.
    let e = crate::change::height(
        &s,
        "t1",
        "heights.bottom",
        Some("model_top"),
        Some("-6.350 mm"),
    );
    app(&mut h).jobs.edit(e.unwrap());
    settle(&mut h);
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    let s = snapshot(&mut h);
    let status = s.status("t1");
    assert!(
        matches!(status, ToolpathStatus::Done | ToolpathStatus::Warning),
        "{status:?}: {:?}",
        s.diagnostics("t1")
    );
}

fn snapshot(h: &mut Harness<'static, State>) -> std::sync::Arc<crate::session::Snapshot> {
    app(h).jobs.snapshot.clone().unwrap()
}
