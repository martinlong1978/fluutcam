// SPDX-License-Identifier: MIT OR Apache-2.0

//! The heights of a program against the travel of the machine (#163, D08 §7).

use fluut_core::{PostOptions, Session};
use fluut_model::{Diagnostic, Severity};
use std::path::{Path, PathBuf};

fn project_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects/")
        .join(name)
}

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("travel-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            // Kept results are not part of the project.
            if e.file_name() != ".fluut" {
                copy_tree(&e.path(), &t);
            }
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// What a post gives: every diagnostic of a refusal, or those of the reports,
/// and the program.
struct Run {
    posted: Option<String>,
    found: Vec<Diagnostic>,
}

impl Run {
    fn travel(&self) -> Vec<&Diagnostic> {
        self.found
            .iter()
            .filter(|d| d.code.starts_with("setup.travel."))
            .collect()
    }

    fn one(&self, code: &str, severity: Severity) -> &str {
        let f: Vec<_> = self.travel();
        assert_eq!(f.len(), 1, "{f:#?}");
        assert_eq!(
            (f[0].code.as_str(), f[0].severity),
            (code, severity),
            "{f:#?}"
        );
        &f[0].message
    }
}

fn post(dir: &Path, project: &str, post_id: &str) -> Run {
    post_of(dir, project, post_id, None)
}

fn post_of(dir: &Path, project: &str, post_id: &str, setups: Option<&[String]>) -> Run {
    let mut s = Session::open(&dir.join(project), &[]).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let store = s.library.mem_store(fluut_model::library::DefKind::Post);
    let opts = PostOptions {
        date: "2026-11-01".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    match s.post_setups(post_id, &store, &opts, setups) {
        Ok((out, reports)) => Run {
            posted: Some(out.files.concat()),
            found: reports.into_iter().flat_map(|r| r.diagnostics).collect(),
        },
        Err(found) => Run {
            posted: None,
            found,
        },
    }
}

/// The `block` project (3-axis, one tool) on a machine with `travel`, and
/// `extra` TOML in the machine file.
fn block(name: &str, travel: &str, extra: &str) -> Run {
    let d = tmp(name);
    copy_tree(&project_dir("block"), &d);
    std::fs::create_dir_all(d.join("machines")).unwrap();
    let m = format!(
        "format = \"fluut.machine/1\"\nid = \"shop/m\"\nversion = \"1.0\"\nname = \"Shop router\"\n\
         post = \"fluut/gcode@1\"\nhomed = true\n\n[travel]\n{travel}\n\n[tool_changer]\nkind = \"manual\"\n\
         style = \"m6_tool_table\"\n{extra}\n"
    );
    std::fs::write(d.join("machines/m.machine.toml"), m).unwrap();
    let p = std::fs::read_to_string(d.join("block.fluut"))
        .unwrap()
        .replace("fluut/generic-3axis-router@1", "shop/m@1");
    std::fs::write(d.join("block.fluut"), p).unwrap();
    post(&d, "block.fluut", "fluut/gcode")
}

/// Travels of X and Y that nothing here comes near the ends of.
const FAR: &str = "x = [-1000, 1000]\ny = [-1000, 1000]\n";

/// The lowest and highest Z word of a program.
fn z_words(text: &str) -> (f64, f64) {
    let zs = text
        .lines()
        .filter(|l| !l.starts_with('(') && !l.contains("G53"))
        .flat_map(|l| l.split_whitespace())
        .filter_map(|w| w.strip_prefix('Z').and_then(|v| v.parse::<f64>().ok()));
    zs.fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(z), b.max(z)))
}

/// Without a travel the program is not compared with it, which the user must
/// be told: once, with the axes (#179).
#[test]
fn a_machine_without_travel_is_named_once_with_its_axes() {
    for (name, travel, axes) in [
        ("none", "", "X, Y and Z"),
        ("only-z", "z = [-150, 0]", "X and Y"),
        ("no-y", "x = [0, 1000]\nz = [-150, 0]", "Y"),
    ] {
        let r = block(name, travel, "");
        assert!(r.posted.is_some(), "{:#?}", r.found);
        let m = r.one("setup.travel.missing", Severity::Warning);
        let head = format!("machine `Shop router` has no travel for {axes}:");
        assert!(m.starts_with(&head), "{m}");
        let d = r.travel()[0].clone();
        assert_eq!(d.toolpath.as_deref(), Some("t1"));
        // In the window that Post shows before it saves.
        assert!(fluut_core::session::is_machine_risk(&d.code));
    }
}

/// On a machine that is not homed the tool goes to the highest safe Z of the
/// program before another work offset (#195), so that height must be within
/// the travel in the Setup before too.
#[test]
fn the_rise_before_another_work_offset_counts_for_the_setup_before() {
    let d = tmp("other-offset");
    copy_tree(&project_dir("block"), &d);
    std::fs::create_dir_all(d.join("machines")).unwrap();
    let m = "format = \"fluut.machine/1\"\nid = \"shop/m\"\nversion = \"1.0\"\nname = \"Shop \
             router\"\npost = \"fluut/gcode@1\"\n\n[travel]\nz = [-60, 0]\n\n[tool_changer]\n\
             kind = \"manual\"\nstyle = \"m6_tool_table\"\n";
    std::fs::write(d.join("machines/m.machine.toml"), m).unwrap();
    let p = std::fs::read_to_string(d.join("block.fluut"))
        .unwrap()
        .replace("fluut/generic-3axis-router@1", "shop/m@1");
    let toolpath = &p[p.find("  [[setup.toolpath]]").unwrap()..];
    for (offset, wide) in [("G54", 1), ("G55", 2)] {
        let second = toolpath.replace("id   = \"t", "id   = \"u");
        let text = format!(
            "{p}\n[[setup]]\nid = \"s2\"\nname = \"High\"\nbased_on = \"s1\"\nwork_offset = \
             \"{offset}\"\nclearance = {{ kind = \"plane\", offset = 70 }}\n\n{second}"
        );
        std::fs::write(d.join("block.fluut"), text).unwrap();
        let r = post(&d, "block.fluut", "fluut/gcode");
        let found = r.travel();
        assert!(found.iter().all(|d| d.code == "setup.travel.span"));
        assert_eq!(found.len(), wide, "{offset}: {found:#?}");
    }
}

#[test]
fn an_ordinary_program_on_an_ordinary_machine_says_nothing() {
    let r = block(
        "ordinary",
        "x = [0, 1000]\ny = [0, 1000]\nz = [-150, 0]",
        "",
    );
    assert!(r.posted.is_some(), "{:#?}", r.found);
    assert!(r.travel().is_empty(), "{:#?}", r.travel());
}

#[test]
fn heights_further_apart_than_the_z_travel_stop_the_post() {
    let free = block("span-free", "", "");
    let (lo, hi) = z_words(free.posted.as_ref().unwrap());
    let travel = hi - lo - 1.0;
    let r = block("span", &format!("z = [{}, 0]", -travel), "");
    assert!(r.posted.is_none());
    let m = r.one("setup.travel.span", Severity::Error);
    for part in [
        "Setup `Top`".to_owned(),
        "tool `flat-6`".to_owned(),
        format!("{lo:.3}"),
        format!("{hi:.3}"),
        format!("{travel:.3}"),
    ] {
        assert!(m.contains(&part), "no `{part}` in: {m}");
    }
}

#[test]
fn heights_that_need_most_of_the_z_travel_are_a_warning_with_the_numbers() {
    let free = block("most-free", "", "");
    let (lo, hi) = z_words(free.posted.as_ref().unwrap());
    let travel = (hi - lo) * 1.5;
    let r = block("most", &format!("{FAR}z = [{}, 0]", -travel), "");
    assert!(r.posted.is_some(), "{:#?}", r.found);
    let m = r.one("setup.travel.zero", Severity::Warning);
    // The machine Z the spindle may stand at with the tool tip at Z zero.
    for part in [
        format!("{:.3}", -travel - lo),
        format!("{:.3}", 0.0 - hi),
        "G54".to_owned(),
    ] {
        assert!(m.contains(&part), "no `{part}` in: {m}");
    }
}

#[test]
fn a_program_wider_than_the_x_or_y_travel_stops_the_post() {
    let r = block("x", "x = [0, 20]", "");
    assert!(r.posted.is_none());
    assert!(
        r.one("setup.travel.span", Severity::Error)
            .contains("20.000")
    );
    let r = block("y", "y = [0, 20]", "");
    assert!(r.posted.is_none());
    assert!(
        r.one("setup.travel.span", Severity::Error)
            .contains("20.000")
    );
}

/// The two-sided `flipside` project (indexed, about the A axis) with the
/// axis of the machine at `centre`, `travel`, `rotary` TOML in the axis and
/// `tool` TOML in the tool.
fn flipside(name: &str, centre: &str, travel: &str, rotary: &str, tool: &str) -> Run {
    let d = flipside_dir(name, centre, travel, rotary, tool);
    post(&d, "flipside.fluut", "shop/linuxcnc-4x")
}

fn flipside_dir(name: &str, centre: &str, travel: &str, rotary: &str, tool: &str) -> PathBuf {
    let d = tmp(name);
    copy_tree(&project_dir("flipside"), &d);
    let path = d.join("machines/router-4x.machine.toml");
    let m = std::fs::read_to_string(&path)
        .unwrap()
        .replace(
            "centre      = [0, 0, 0]",
            &format!("centre = {centre}\n{rotary}"),
        )
        .replace("[spindle]", &format!("[travel]\n{travel}\n\n[spindle]"));
    let m = if rotary.contains("limits_deg") {
        m.replace("continuous  = true", "continuous = false")
    } else {
        m
    };
    std::fs::write(&path, m).unwrap();
    let t = std::fs::read_to_string(d.join("tools/shop.toml"))
        .unwrap()
        .replace("flute_length  = 25", &format!("flute_length  = 25\n{tool}"));
    std::fs::write(d.join("tools/shop.toml"), t).unwrap();
    d
}

#[test]
fn a_rotary_height_below_the_z_travel_stops_the_post() {
    // The axis stands at machine Z -100; the part is cut down to a few mm
    // under it, and the travel ends at -90. With a tool 5 long the gauge
    // line cannot be higher than 5 above the tip.
    let r = flipside(
        "low",
        "[0, 0, -100]",
        "z = [-90, 200]",
        "",
        "overall_length = 5",
    );
    assert!(r.posted.is_none(), "{:#?}", r.travel());
    let m = r.travel();
    assert!(
        m.iter().any(|d| d.severity == Severity::Error
            && d.code == "setup.travel.outside"
            && d.message.contains("-90.000")),
        "{m:#?}"
    );
}

#[test]
fn a_rotary_height_that_only_the_tool_length_takes_past_the_travel_is_a_warning() {
    // The first Setup alone, so that no turn is made with the tool in the
    // spindle. The gauge line is 100 above the tip, the axis at Z 0 and the
    // travel ends at 100: a tool sticks out less than its overall length,
    // so the heights above the axis may still be reached.
    let d = flipside_dir(
        "long",
        "[0, 0, 0]",
        &format!("{FAR}z = [-200, 100]"),
        "",
        "overall_length = 100",
    );
    let r = post_of(
        &d,
        "flipside.fluut",
        "shop/linuxcnc-4x",
        Some(&["s1".to_owned()]),
    );
    assert!(r.posted.is_some(), "{:#?}", r.found);
    let m = r.one("setup.travel.stickout", Severity::Warning);
    assert!(
        m.contains("stick out at most") && m.contains("100.000"),
        "{m}"
    );
}

/// The program's first turn rises to the turn height too (#170): 41.321 above
/// the axis, with a tool that cannot stick out more than 5 mm.
#[test]
fn the_first_turn_of_a_program_needs_its_height() {
    for (top, fits) in [(20, false), (200, true)] {
        let d = flipside_dir(
            &format!("first-turn-{top}"),
            "[0, 0, 0]",
            &format!("z = [-200, {top}]"),
            "",
            "overall_length = 5",
        );
        let only = Some(["s1".to_owned()]);
        let only = only.as_ref().map(|s| &s[..]);
        let r = post_of(&d, "flipside.fluut", "shop/linuxcnc-4x", only);
        assert_eq!(r.posted.is_some(), fits, "{:#?}", r.found);
    }
}

#[test]
fn a_rotary_y_outside_the_travel_stops_the_post() {
    let r = flipside("y-axis", "[0, 500, 0]", "y = [0, 400]", "", "");
    assert!(r.posted.is_none(), "{:#?}", r.found);
    let m = r.travel();
    assert!(
        !m.is_empty()
            && m.iter().all(|d| d.severity == Severity::Error
                && d.code == "setup.travel.outside"
                && d.message.contains("400.000")),
        "{m:#?}"
    );
}

#[test]
fn an_index_angle_beyond_the_axis_limits_stops_the_post() {
    let r = flipside("index", "[0, 0, 0]", "", "limits_deg = [-90, 90]", "");
    assert!(r.posted.is_none(), "{:#?}", r.found);
    let m = r.one("setup.travel.angle", Severity::Error);
    assert!(m.contains("180") && m.contains("Bottom"), "{m}");
}

/// A turning axis that is not continuous and has no limits is compared with
/// nothing (#199).
#[test]
fn a_turning_axis_without_limits_is_named_once() {
    let run = |name: &str, project: &str, from: &str, to: &str| {
        let d = tmp(name);
        copy_tree(&project_dir(project), &d);
        let path = d.join("machines/router-4x.machine.toml");
        let m = std::fs::read_to_string(&path).unwrap();
        assert!(m.contains(from));
        let travel = format!("[travel]\n{FAR}z = [-1000, 1000]\n\n[spindle]");
        let m = m.replace(from, to).replace("[spindle]", &travel);
        std::fs::write(&path, m).unwrap();
        post(&d, &format!("{project}.fluut"), "shop/linuxcnc-4x")
    };
    let all = "continuous  = true";
    let limits = "continuous = false\nlimits_deg = [-100000, 100000]";
    // Indexed Setups, and a rotary one.
    for project in ["flipside", "shaft"] {
        let r = run(
            &format!("free-{project}"),
            project,
            all,
            "continuous = false",
        );
        assert!(r.posted.is_some(), "{:#?}", r.found);
        let m = r.one("setup.travel.limits_missing", Severity::Warning);
        assert!(
            m.starts_with("axis A of machine `Router with rotary axis`"),
            "{m}"
        );
        for (name, to) in [("limits", limits), ("endless", all)] {
            let r = run(&format!("{name}-{project}"), project, all, to);
            assert!(r.posted.is_some(), "{:#?}", r.found);
            assert!(r.travel().is_empty(), "{:#?}", r.travel());
        }
    }
    // A machine with such an axis that nothing turns.
    let axis = "[[axis.rotary]]\nname = \"A\"\nparallel_to = \"X\"\ncentre = [0, 0, 0]";
    let r = block("no-turn", &format!("{FAR}z = [-1000, 1000]"), axis);
    assert!(r.posted.is_some(), "{:#?}", r.found);
    assert!(r.travel().is_empty(), "{:#?}", r.travel());
}

#[test]
fn a_park_position_outside_the_travel_stops_the_post() {
    let r = block(
        "park",
        "x = [100, 1000]",
        "[park]\nat_end = true\n\n[post_overrides]\n\"park.method\" = \"g53\"\n\"park.position\" = [0, 0]",
    );
    assert!(r.posted.is_none(), "{:#?}", r.found);
    assert!(
        r.one("setup.travel.outside", Severity::Error)
            .contains("park")
    );
}

#[test]
fn two_setups_of_one_work_offset_that_need_more_than_the_travel_are_a_warning() {
    // The second Setup zeroes at the other end of the stock: each Setup by
    // itself is as wide as the first, and both on one zero twice that. The
    // operator sets the zero again at the stop between them (#194), so it is
    // no error.
    let d = tmp("two-zeros");
    copy_tree(&project_dir("block"), &d);
    std::fs::create_dir_all(d.join("machines")).unwrap();
    let p = std::fs::read_to_string(d.join("block.fluut")).unwrap();
    let second = p[p.find("[[setup]]").unwrap()..]
        .replace("\"s1\"", "\"s2\"")
        .replace("\"Top\"", "\"Again\"")
        .replace("front_left", "back_right")
        .replace("\"t1\"", "\"t4\"")
        .replace("\"t2\"", "\"t5\"")
        .replace("\"t3\"", "\"t6\"")
        .replacen(
            "  [[setup.toolpath]]",
            "  [[setup.toolpath]]\n  id = \"m1\"\n  name = \"New zero\"\n  type = \"manual_nc\"\n\
             \n    [setup.toolpath.passes]\n    kind = \"stop\"\n\n  [[setup.toolpath]]",
            1,
        );
    let p = format!("{p}\n{second}").replace("fluut/generic-3axis-router@1", "shop/m@1");
    std::fs::write(d.join("block.fluut"), p).unwrap();
    let machine = |x: f64| {
        let m = format!(
            "format = \"fluut.machine/1\"\nid = \"shop/m\"\nversion = \"1.0\"\n\
             name = \"Shop router\"\npost = \"fluut/gcode@1\"\n\n[travel]\nx = [0, {x}]\n\
             y = [-1000, 1000]\nz = [-150, 0]\n"
        );
        std::fs::write(d.join("machines/m.machine.toml"), m).unwrap();
    };
    let width = {
        machine(1.0);
        let r = post(&d, "block.fluut", "fluut/gcode");
        // `... , 80.000 mm, and the X travel ...`
        let m = &r.travel()[0].message;
        let end = m.find(" mm, and").unwrap();
        m[..end].rsplit(' ').next().unwrap().parse::<f64>().unwrap()
    };
    machine(width * 1.5);
    let r = post(&d, "block.fluut", "fluut/gcode");
    assert!(r.posted.is_some(), "{:#?}", r.found);
    let m = r.one("setup.travel.zero", Severity::Warning);
    assert!(
        m.contains("`Top`, `Again`") && m.contains("set again"),
        "{m}"
    );
}

#[test]
fn a_calculation_shows_the_warnings_too() {
    // The window shows the messages of calculations, not those of a post.
    let free = block("calc-free", "", "");
    let (lo, hi) = z_words(free.posted.as_ref().unwrap());
    let travel = (hi - lo) * 1.5;
    block("calc", &format!("{FAR}z = [{}, 0]", -travel), "");
    let project = Path::new(env!("CARGO_TARGET_TMPDIR")).join("travel-calc/block.fluut");
    let warnings = |reports: Vec<fluut_core::JobReport>| {
        reports
            .into_iter()
            .flat_map(|r| r.diagnostics)
            .filter(|d| d.code.starts_with("setup.travel."))
            .count()
    };
    let mut s = Session::open(&project, &[]).unwrap();
    assert_eq!(warnings(s.calculate(&fluut_core::Targets::All)), 1);
}

/// `flipside` on a machine that lists an axis along Y, centred at machine Z
/// `other`, before its A axis at Z 0 (#164). The Z travel ends at `top`; the
/// turn height is 41.321 above A, and the gauge line 100 above the tip.
fn flipside_two_axes(name: &str, other: f64, top: f64) -> Run {
    let tool = "overall_length = 60\nholder = { diameter = 20, length = 40 }";
    let d = flipside_dir(name, "[0, 0, 0]", &format!("z = [-200, {top}]"), "", tool);
    let path = d.join("machines/router-4x.machine.toml");
    let m = std::fs::read_to_string(&path).unwrap().replacen(
        "[[axis.rotary]]",
        &format!(
            "[[axis.rotary]]\nname = \"B\"\nparallel_to = \"Y\"\ncentre = [0, 0, {other}]\n\n\
             [[axis.rotary]]"
        ),
        1,
    );
    std::fs::write(&path, m).unwrap();
    post(&d, "flipside.fluut", "shop/linuxcnc-4x")
}

#[test]
fn the_turn_is_checked_about_the_axis_that_turns_the_part() {
    // From A the travel ends 80 above: too little for the spindle. From the
    // other axis it would be 180.
    let r = flipside_two_axes("turn-passed", -100.0, 80.0);
    assert!(r.posted.is_none(), "{:#?}", r.found);
    let d = r
        .found
        .iter()
        .find(|d| d.code == "setup.clearance.index_travel")
        .unwrap_or_else(|| panic!("{:#?}", r.found));
    assert!(d.message.contains("ends at Z 80.000"), "{}", d.message);
    assert!(!d.message.contains("  "), "{}", d.message);
}

#[test]
fn an_axis_that_does_not_turn_the_part_does_not_stop_the_turn() {
    // From A there is room, 150; from the other axis there would be 50.
    let r = flipside_two_axes("turn-refused", 100.0, 150.0);
    assert!(r.posted.is_some(), "{:#?}", r.found);
}
