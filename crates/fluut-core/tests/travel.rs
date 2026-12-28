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

// ---- The position of the rotary axis is known only when given (#215) ----

/// The codes that say where the rotary axis stands.
const ABOUT_THE_AXIS: [&str; 3] = [
    "setup.travel.outside",
    "setup.travel.stickout",
    "setup.clearance.index_travel",
];

/// Setups about the A axis on machine `machine` (the text of its file, whose
/// id is `shop/m`), with a tool 60 mm long. `project` is `flipside`, which
/// has indexed Setups, or `shaft`, which has a rotary one.
fn turned_on(name: &str, project: &str, machine: &str) -> Run {
    let d = tmp(name);
    copy_tree(&project_dir(project), &d);
    std::fs::write(d.join("machines/m.machine.toml"), machine).unwrap();
    let file = format!("{project}.fluut");
    let p = std::fs::read_to_string(d.join(&file)).unwrap();
    assert!(p.contains("shop/router-4x@1"));
    let p = p.replace("shop/router-4x@1", "shop/m@1");
    std::fs::write(d.join(&file), p).unwrap();
    let t = std::fs::read_to_string(d.join("tools/shop.toml"))
        .unwrap()
        .replace(
            "flute_length  = 25",
            "flute_length  = 25\noverall_length = 60",
        );
    std::fs::write(d.join("tools/shop.toml"), t).unwrap();
    post(&d, &file, "shop/linuxcnc-4x")
}

/// A machine that extends the built-in router with a rotary axis and gives
/// `own` TOML.
fn a_copy(own: &str) -> String {
    format!(
        "format = \"fluut.machine/1\"\nid = \"shop/m\"\nversion = \"1.0\"\nname = \"My router\"\n\
         extends = \"fluut/generic-4axis-router@1\"\n\n{own}\n"
    )
}

/// The rotary axis of a machine file, with `centre` (a line, or nothing).
fn axis_a(centre: &str) -> String {
    format!(
        "[[axis.rotary]]\nname = \"A\"\nparallel_to = \"X\"\ncontinuous = true\nmax_rpm = 20\n\
         {centre}\n"
    )
}

fn says_nothing_about_the_axis(r: &Run) {
    for d in &r.found {
        assert!(!ABOUT_THE_AXIS.contains(&d.code.as_str()), "{d:#?}");
        assert!(!d.message.contains("stands at"), "{d:#?}");
    }
}

#[test]
fn a_built_in_machine_says_nothing_about_where_its_axis_stands() {
    for project in ["flipside", "shaft"] {
        let r = turned_on(&format!("axis-builtin-{project}"), project, &a_copy(""));
        assert!(r.posted.is_some(), "{:#?}", r.found);
        says_nothing_about_the_axis(&r);
    }
}

/// The report of the issue: a copy that changes its travel only.
#[test]
fn a_copy_with_its_own_travel_is_told_where_the_zero_has_to_be() {
    let free = turned_on("axis-copy-free", "flipside", &a_copy(""));
    let (lo, hi) = z_words(free.posted.as_ref().unwrap());
    let z = (hi - lo) * 1.5;
    let own = a_copy(&format!("[travel]\ny = [0, 30]\nz = [{}, 0]", -z));
    let r = turned_on("axis-copy", "flipside", &own);
    assert!(r.posted.is_some(), "{:#?}", r.found);
    says_nothing_about_the_axis(&r);
    let t = r.travel();
    assert!(
        t.iter()
            .all(|d| d.code == "setup.travel.zero" && d.severity == Severity::Warning),
        "{t:#?}"
    );
    let m = &t
        .iter()
        .find(|d| d.message.contains("): Z goes from"))
        .unwrap_or_else(|| panic!("{t:#?}"))
        .message;
    for part in [
        format!("machine Z must read from {:.3} to {:.3}", -z - lo, 0.0 - hi),
        "`My router`".to_owned(),
        "the work zero is on the rotary axis".to_owned(),
        "Centre".to_owned(),
    ] {
        assert!(m.contains(&part), "no `{part}` in: {m}");
    }
}

/// Y has the same rule as Z, and the span is checked with no position.
#[test]
fn without_a_position_y_is_checked_as_in_other_setups() {
    let y = |to: f64| a_copy(&format!("[travel]\ny = [0, {to}]"));
    let r = turned_on("axis-y-narrow", "flipside", &y(1.0));
    assert!(r.posted.is_none());
    let t = r.travel();
    assert!(!t.is_empty());
    let d = t[0];
    assert_eq!(
        (d.code.as_str(), d.severity),
        ("setup.travel.span", Severity::Error)
    );
    // `... , 46.000 mm, and the Y travel ...`: both Setups are as wide.
    let end = d.message.find(" mm, and").unwrap();
    let width: f64 = d.message[..end]
        .rsplit(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let r = turned_on("axis-y-most", "flipside", &y(width * 1.05));
    assert!(r.posted.is_some(), "{:#?}", r.found);
    says_nothing_about_the_axis(&r);
    let m = r.one("setup.travel.zero", Severity::Warning);
    assert!(m.contains("): Y goes from"), "{m}");
    let r = turned_on("axis-y-wide", "flipside", &y(width * 2.0));
    assert!(r.travel().is_empty(), "{:#?}", r.travel());
}

#[test]
fn without_a_position_the_z_span_still_stops_the_post() {
    let r = turned_on("axis-z-span", "flipside", &a_copy("[travel]\nz = [-20, 0]"));
    assert!(r.posted.is_none());
    says_nothing_about_the_axis(&r);
    assert!(
        r.travel()
            .iter()
            .any(|d| d.code == "setup.travel.span" && d.severity == Severity::Error),
        "{:#?}",
        r.found
    );
}

/// One of Y and Z can be measured without the other, and each is used only
/// where it is known. The message says where the number comes from and why it
/// matters.
#[test]
fn a_measured_position_is_checked_and_names_its_field() {
    let far = "[travel]\nx = [-1000, 1000]\ny = [0, 400]\nz = [-200, 100]\n\n";
    // Z alone: the tool may stick out 100 less the height.
    let only_z = a_copy(&format!("{far}{}", axis_a("centre = { z = 20 }")));
    let r = turned_on("axis-only-z", "shaft", &only_z);
    assert!(r.posted.is_some(), "{:#?}", r.found);
    let t = r.travel();
    // One for each of the two tools.
    assert_eq!(t.len(), 2, "{t:#?}");
    for d in t {
        assert_eq!(
            (d.code.as_str(), d.severity),
            ("setup.travel.stickout", Severity::Warning)
        );
        for part in [
            "the rotary axis stands at machine Z 20.000",
            "field Centre",
            "machine `My router`",
            "it may stick out at most",
            "the spindle reaches the top of its travel",
        ] {
            assert!(d.message.contains(part), "no `{part}` in: {}", d.message);
        }
    }
    // Y alone.
    let only_y = a_copy(&format!("{far}{}", axis_a("centre = { y = 500 }")));
    let r = turned_on("axis-only-y", "flipside", &only_y);
    assert!(r.posted.is_none(), "{:#?}", r.found);
    let t = r.travel();
    for d in &t {
        assert_eq!(
            (d.code.as_str(), d.severity),
            ("setup.travel.outside", Severity::Error)
        );
        for part in [
            "stands at machine Y 500.000",
            "field Centre",
            "machine `My router`",
            "the spindle would reach the end of its travel",
        ] {
            assert!(d.message.contains(part), "no `{part}` in: {}", d.message);
        }
    }
    assert!(!t.is_empty());
    // The list of X, Y and Z of older files says the same.
    let list = a_copy(&format!("{far}{}", axis_a("centre = [0, 500, -50]")));
    let r = turned_on("axis-list", "flipside", &list);
    assert!(
        r.travel()
            .iter()
            .any(|d| d.message.contains("stands at machine Y 500.000")),
        "{:#?}",
        r.found
    );
}

/// The check before A turns to the next Setup: an error with a position that
/// leaves too little room, and no word without one. The turn height is
/// 41.321 and the tool 60 long.
#[test]
fn the_turn_between_setups_is_checked_only_with_a_position() {
    let on = |centre: &str| {
        a_copy(&format!(
            "[travel]\nx = [-1000, 1000]\ny = [-1000, 1000]\nz = [-300, 0]\n\n{}",
            axis_a(centre)
        ))
    };
    let turn = "setup.clearance.index_travel";
    let r = turned_on("turn-known", "flipside", &on("centre = { z = -100 }"));
    assert!(r.posted.is_none());
    let d = r
        .found
        .iter()
        .find(|d| d.code == turn)
        .unwrap_or_else(|| panic!("{:#?}", r.found));
    assert_eq!(d.severity, Severity::Error);
    for part in [
        "ends at Z 100.000",
        "stands at machine Z -100.000",
        "field Centre",
        "machine `My router`",
        "the spindle would reach the top of its travel",
    ] {
        assert!(d.message.contains(part), "no `{part}` in: {}", d.message);
    }
    let r = turned_on("turn-room", "flipside", &on("centre = { z = -200 }"));
    assert!(r.posted.is_some(), "{:#?}", r.found);
    // Unknown, or known in Y only.
    for (name, centre) in [("turn-unknown", ""), ("turn-y", "centre = { y = 0 }")] {
        let r = turned_on(name, "flipside", &on(centre));
        assert!(r.posted.is_some(), "{:#?}", r.found);
        says_nothing_about_the_axis(&r);
    }
}

/// The position is for the checks: no word of a program depends on it.
#[test]
fn the_position_of_the_axis_changes_no_word_of_a_program() {
    for project in ["flipside", "shaft"] {
        let program = |name: &str, centre: &str| {
            let travel = "[travel]\nx = [-5000, 5000]\ny = [-5000, 5000]\nz = [-5000, 5000]\n\n";
            let m = a_copy(&format!("homed = true\n{travel}{}", axis_a(centre)));
            let r = turned_on(&format!("same-{project}-{name}"), project, &m);
            r.posted.unwrap_or_else(|| panic!("{:#?}", r.found))
        };
        let unknown = program("unknown", "");
        assert!(unknown.contains('A'));
        for (name, centre) in [
            ("zero", "centre = [0, 0, 0]"),
            ("list", "centre = [12.5, 500, -100]"),
            ("z", "centre = { z = -321.5 }"),
        ] {
            assert_eq!(program(name, centre), unknown, "{project} {name}");
        }
    }
}

/// The `flipside` project with a last toolpath in the first Setup that finds
/// nothing left to cut, with a tool of its own (#224). Its tool, T2, is
/// `empty` long, and T1, which cuts, is `cutting` long. The axis stands at
/// machine Z -100 and the Z travel ends 100 above it, so the turn at 41.321
/// fits with a short tool in the spindle and not with a long one.
fn empty_last(name: &str, cutting: f64, empty: f64) -> PathBuf {
    let d = flipside_dir(
        name,
        "[0, 0, -100]",
        &format!("{FAR}z = [-1000, 0]"),
        "",
        &format!("overall_length = {cutting}"),
    );
    let tools = d.join("tools/shop.toml");
    let mut t = std::fs::read_to_string(&tools).unwrap();
    t.push_str(&format!(
        "\n[[tool]]\nid = \"rest-6\"\nname = \"6 mm for the rest\"\nnumber = 2\n\
         shape = \"flat\"\ndiameter = 6.0\nflute_length = 25\noverall_length = {empty}\n\n\
         [[tool.preset]]\nmaterial = \"MDF\"\nrpm = 18000\nfeed = 2000\nplunge = 600\n\
         stepover = 2.4\nstep_down = 4.0\n"
    ));
    std::fs::write(tools, t).unwrap();
    let project = d.join("flipside.fluut");
    let p = std::fs::read_to_string(&project).unwrap().replace('\r', "");
    let rest = "  [[setup.toolpath]]\n  id   = \"t9\"\n  name = \"Window, nothing left\"\n  \
                type = \"pocket_2d\"\n  tool = \"shop#rest-6\"\n\n    [setup.toolpath.geometry]\n    \
                drive_faces = [{ face = \"f-1142.14\" }]\n    rest_from   = \"previous\"\n\n";
    let p = p.replacen(
        "[[setup]]\nid          = \"s2\"",
        &format!("{rest}[[setup]]\nid          = \"s2\""),
        1,
    );
    assert!(p.contains("t9"));
    std::fs::write(project, p).unwrap();
    d
}

/// The tool number of the last tool change before A turns to 180 degrees.
fn tool_at_the_turn(program: &str) -> String {
    let turn = program
        .lines()
        .position(|l| l.split_whitespace().any(|w| w.starts_with("A180")))
        .unwrap_or_else(|| panic!("no turn in:\n{program}"));
    let changes = program.lines().take(turn).filter_map(|l| {
        let words: Vec<&str> = l.split_whitespace().collect();
        words
            .contains(&"M6")
            .then(|| words.iter().find(|w| w.starts_with('T')).copied())
            .flatten()
    });
    changes.last().expect("a tool change").to_owned()
}

/// The turn is checked with the tool that the program has in the spindle, not
/// with the one of a toolpath that cuts nothing (#224).
#[test]
fn the_turn_is_checked_with_the_tool_of_the_last_toolpath_that_cuts() {
    let turn = "setup.clearance.index_travel";
    let run = |d: &Path| post(d, "flipside.fluut", "shop/linuxcnc-4x");

    let r = run(&empty_last("empty-short", 100.0, 20.0));
    assert!(r.posted.is_none(), "the long tool is in the spindle");
    let d = r.found.iter().find(|d| d.code == turn);
    let d = d.unwrap_or_else(|| panic!("{:#?}", r.found));
    assert!(d.message.contains("tool `flat-6`"), "{}", d.message);

    let r = run(&empty_last("empty-long", 20.0, 100.0));
    let program = r.posted.unwrap_or_else(|| panic!("{:#?}", r.found));
    assert!(
        !program.contains("nothing left"),
        "t9 is not empty:\n{program}"
    );
    assert_eq!(tool_at_the_turn(&program), "T1");
    assert!(!program.split_whitespace().any(|w| w == "T2"), "{program}");
}

/// A Setup whose toolpaths all cut nothing leaves the tool of the Setup before
/// it in the spindle, and the Setup after it may be posted alone (#224).
#[test]
fn a_setup_that_cuts_nothing_leaves_the_tool_of_the_one_before() {
    let turn = "setup.clearance.index_travel";
    for (name, cutting, empty) in [("middle-short", 100.0, 20.0), ("middle-long", 20.0, 100.0)] {
        let d = empty_last(name, cutting, empty);
        // t9 goes into a Setup of its own between the two, after a disabled
        // toolpath with its tool.
        let project = d.join("flipside.fluut");
        let p = std::fs::read_to_string(&project).unwrap().replacen(
            "  [[setup.toolpath]]\n  id   = \"t9\"",
            "[[setup]]\nid          = \"s9\"\nname        = \"Nothing\"\nbased_on    = \"s1\"\n\
             stock       = { kind = \"from_previous\" }\n\n  [[setup.toolpath]]\n  id   = \"t9\"",
            1,
        );
        assert!(p.contains("s9"));
        std::fs::write(project, p).unwrap();
        for setups in [None, Some(vec!["s2".to_owned()])] {
            let r = post_of(&d, "flipside.fluut", "shop/linuxcnc-4x", setups.as_deref());
            if let Some(program) = &r.posted {
                assert!(!program.split_whitespace().any(|w| w == "T2"), "{program}");
            }
            let refused = r
                .found
                .iter()
                .any(|x| x.code == turn && x.message.starts_with("Setup `s2`"));
            assert_eq!(
                refused,
                cutting > empty,
                "{name} {setups:?}: {:#?}",
                r.found
            );
        }
    }
}

/// The tool of a toolpath that cuts nothing is not in the program, so its
/// number stands in the way of no other tool (#224).
#[test]
fn a_toolpath_that_cuts_nothing_shares_no_tool_number() {
    let d = empty_last("empty-number", 20.0, 30.0);
    let tools = d.join("tools/shop.toml");
    let t = std::fs::read_to_string(&tools).unwrap();
    std::fs::write(tools, t.replace("number = 2", "number = 1")).unwrap();
    let r = post(&d, "flipside.fluut", "shop/linuxcnc-4x");
    assert!(r.posted.is_some(), "{:#?}", r.found);
}
