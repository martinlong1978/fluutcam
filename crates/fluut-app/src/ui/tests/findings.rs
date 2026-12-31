// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Findings list of the Simulation tab and the count in the status bar:
//! they hold every diagnostic of the simulation, not only the gouges, rapids
//! and touches of its checks (#152).

use super::lock::copy_of;
use super::*;

/// A copy of the project `id` with `edits` made in its file, simulated in
/// the window, on the Simulate stage.
pub(super) fn simulated(id: &str, name: &str, edits: &[(&str, &str)]) -> Harness<'static, State> {
    let file = copy_of(id, name);
    let mut text = std::fs::read_to_string(&file).unwrap();
    for (from, to) in edits {
        assert!(text.contains(from), "{from}");
        text = text.replacen(from, to, 1);
    }
    std::fs::write(&file, text).unwrap();
    // Tools with all their sizes, so that every part of them is checked.
    let tools = file.with_file_name("tools").join("shop.toml");
    let text = std::fs::read_to_string(&tools).unwrap();
    let sizes = "flute_length  = 25\noverall_length = 60\nholder = { diameter = 20, length = 40 }";
    assert!(text.contains("flute_length  = 25"));
    std::fs::write(&tools, text.replace("flute_length  = 25", sizes)).unwrap();
    let mut h = harness();
    h.step();
    open(&mut h, file);
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    app(&mut h).jobs.simulate("s1");
    settle(&mut h);
    stage(&mut h, "SIMULATE");
    // The Simulation tab, with room for its whole list.
    let a = app(&mut h);
    let tab = a.dock.find_tab(&Tab::Simulation).expect("a Simulation tab");
    let _ = a.dock.set_active_tab(tab);
    h.set_size(egui::vec2(1440.0, 1800.0));
    h.run_steps(3);
    h
}

/// The labels that hold `part`.
fn labels(h: &Harness<'static, State>, part: &str) -> Vec<String> {
    h.query_all_by_label_contains(part)
        .filter_map(|n| n.accesskit_node().label().or_else(|| n.value()))
        .collect()
}

const ZERO: &str = "zero        = { x = \"stock_left\" }";

/// The top pocket goes in on a helix through a thin clamp. The list names
/// the Setup, the toolpath and the clamp, the status bar counts it, and a
/// click goes there.
#[test]
fn a_toolpath_through_a_clamp_is_in_the_findings() {
    let clamp = |y: f64| {
        let (min, max) = (format!("[26, {y}, 0]"), format!("[27, {}, 8.7]", y + 1.0));
        format!("{ZERO}\nfixtures = [{{ kind = \"clamp\", min = {min}, max = {max} }}]")
    };
    let mut h = simulated("flipside", "findings_clamp", &[(ZERO, &clamp(3.0))]);
    let hits = labels(&h, "the tool meets the clamp");
    assert_eq!(hits.len(), 1, "{hits:?}");
    let hit = &hits[0];
    let place = "Setup \"Top\", toolpath \"Top pocket\": the tool meets the clamp at (";
    assert!(hit.starts_with(place), "{hit}");
    assert!(labels(&h, "No findings").is_empty());
    h.get_by_label("Simulated: 1 findings");
    // The place in the text is where the click goes.
    let at: Vec<f32> = hit[place.len()..]
        .split(')')
        .next()
        .unwrap()
        .split(", ")
        .map(|v| v.parse().unwrap())
        .collect();
    h.get_by_label(hit).click();
    h.run_steps(2);
    let focus = app(&mut h).ui.focus.expect("a place to look at");
    assert!((glam::Vec3::from(focus) - glam::Vec3::from_slice(&at)).length() < 1e-3);
    assert_eq!(app(&mut h).view.camera.target, glam::Vec3::from(focus));

    // The same clamp out of the way.
    let h = simulated("flipside", "findings_clear", &[(ZERO, &clamp(23.0))]);
    assert!(labels(&h, "the tool meets").is_empty());
    h.get_by_label("No findings.");
    h.get_by_label("Simulated: 0 findings");
}

/// A rotary Setup: the click goes to the clamp as the viewport draws it,
/// under the part at A = 0, not to where the machine meets it on top. A
/// warning on no toolpath names the Setup and has no place to go to.
#[test]
fn a_rotary_setup_lists_its_clamp_and_its_unchecked_faces() {
    const CLEAR: &str = "clearance   = { kind = \"cylinder\", radius = 25 }";
    let clamp = format!(
        "{CLEAR}\nfixtures = [{{ kind = \"clamp\", min = [10, -3, -22], max = [12, 3, -20] }}]"
    );
    let mut h = simulated(
        "shaft",
        "findings_rotary",
        &[(CLEAR, &clamp), ("length = 82", "length = 50")],
    );
    let faces = labels(&h, "are not checked for gouges and rest");
    assert_eq!(faces.len(), 1, "{faces:?}");
    assert!(faces[0].starts_with("Setup \"Turn\": "), "{faces:?}");
    let hits = labels(&h, "the tool meets the clamp");
    assert!(!hits.is_empty());
    let start = "Setup \"Turn\", toolpath \"Rotary rough\": ";
    assert!(hits[0].starts_with(start), "{hits:?}");
    assert!(labels(&h, "No findings").is_empty());
    let s = snapshot(&mut h);
    let v = &s.sims["s1"];
    assert_eq!(v.notes.len(), hits.len() + 1);
    let n = v.findings.len() + v.notes.len();
    h.get_by_label(&format!("Simulated: {n} findings"));
    h.get_by_label(&faces[0]).click();
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.focus, None);
    h.get_by_label(&hits[0]).click();
    h.run_steps(2);
    let [x, y, z] = app(&mut h).ui.focus.expect("a place to look at");
    // The tip under the part, the tool's side at the clamp.
    let near = (7.0..=15.0).contains(&x) && y.abs() <= 6.0 && z < -14.0;
    assert!(near, "({x}, {y}, {z}) for {}", hits[0]);
}

/// Flutes of 3 mm for steps of 4 mm (#248): the shank would go into the stock,
/// and moves are left out. The Browser and the inspector of each toolpath say
/// that material is left, that the flutes are the reason, and the length that
/// is needed. With flutes as long as the step the shank only touches the
/// walls, and nobody says anything.
#[test]
fn a_short_flute_length_is_told_in_the_browser_and_the_inspector() {
    let run = |flutes: &str| {
        let file = copy_of("block", &format!("short_flutes_{flutes}"));
        let tools = file.with_file_name("tools").join("shop.toml");
        let text = std::fs::read_to_string(&tools).unwrap();
        let (from, to) = ("flute_length  = 25", format!("flute_length  = {flutes}"));
        assert!(text.contains(from));
        std::fs::write(&tools, text.replace(from, &to)).unwrap();
        let mut h = harness();
        h.step();
        open(&mut h, file);
        app(&mut h).ui.selection = Selection::Toolpath("t1".into());
        app(&mut h).jobs.calculate(crate::jobs::CalcTargets::All);
        settle(&mut h);
        h.run_steps(3);
        h
    };
    let h = run("3");
    let told = labels(
        &h,
        "material is left there because the flutes are too short: a flute length of at least 4.0 mm",
    );
    let icon = |t: &&String| {
        t.starts_with("Calculated with warnings\n") && t.contains("\nthe tool above its flute")
    };
    // The icon of the row, and the message in the inspector and in the list of
    // findings.
    let of = |told: &[String]| {
        let icons = told.iter().filter(icon).count();
        (icons, told.len() - icons)
    };
    assert_eq!(of(&told), (1, 2), "{told:?}");
    // Most of the pocket is left out: that comes first (#268).
    let share = labels(
        &h,
        "70 % of the cutting is left out, because the tool above",
    );
    assert_eq!(of(&share), (1, 2), "{share:?}");
    // The raster of the floor goes into the 0.2 mm that the pocket leaves on
    // its walls, and says so; the pocket, which is selected, and the cut-out
    // have nothing to say.
    let h = run("5");
    let told = labels(&h, "too short");
    assert_eq!(of(&told), (1, 1), "{told:?}");
    assert!(
        told.iter().all(|t| t.contains("at least 8.0 mm")),
        "{told:?}"
    );
}
