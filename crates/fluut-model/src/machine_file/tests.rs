// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::defs::{DefRef, MemStore};
use crate::machine::{BUILTIN_MACHINES, ChangerKind, Direction, Machine, RotaryAxis};

const COMMENTED: &str = r#"# My router, measured by hand.
format  = "fluut.machine/1"
id      = "shop/router"
version = "1.2"
name    = "Shop router"
post    = "fluut/linuxcnc@1"   # the post we use

[travel]                       # gauge line
x = [0, 1220]
y = [0, 2440]
z = [-150, 0]

[spindle]
rpm    = [6000, 24000]
ranges = [[6000, 12000]]       # low gear

[feed]
max_cut   = 10000              # mm/min
max_rapid = 15000

[tool_changer]
kind = "manual"

[post_overrides]
"words.F.decimals" = 0
"#;

fn store(texts: &[&str]) -> MemStore {
    let mut s = MemStore::new();
    for (_, t) in BUILTIN_MACHINES {
        s.insert_toml(t).unwrap();
    }
    for t in texts {
        s.insert_toml(t).unwrap();
    }
    s
}

fn machine(texts: &[&str], r: &str) -> Machine {
    Machine::resolve(&store(texts), &DefRef::parse(r).unwrap()).unwrap()
}

fn spec_of(text: &str, r: &str) -> MachineSpec {
    let m = machine(&[text], r);
    MachineSpec::from_fields(&m.id, &m.fields)
}

fn axis_a() -> RotaryAxis {
    RotaryAxis {
        name: "A".into(),
        parallel_to: "X".into(),
        centre: [0.0, 600.0, -75.0].map(Some),
        continuous: true,
        direction: Direction::RightHand,
        clamp: None,
        unclamp: None,
        limits_deg: Vec::new(),
        max_rpm: None,
        unwind: false,
    }
}

#[test]
fn a_spec_holds_the_resolved_fields() {
    let s = spec_of(COMMENTED, "shop/router@1");
    assert_eq!(s.id, "shop/router");
    assert_eq!(s.name, "Shop router");
    assert_eq!(s.post.as_deref(), Some("fluut/linuxcnc@1"));
    assert_eq!(
        s.travel,
        [
            Some([0.0, 1220.0]),
            Some([0.0, 2440.0]),
            Some([-150.0, 0.0])
        ]
    );
    assert_eq!(s.rpm, Some([6000.0, 24000.0]));
    assert_eq!((s.max_cut, s.max_rapid), (Some(10000.0), Some(15000.0)));
    assert_eq!((s.changer, s.slots), (ChangerKind::Manual, None));
    assert!(s.rotary.is_empty());
}

#[test]
fn writing_the_same_values_changes_nothing() {
    let s = spec_of(COMMENTED, "shop/router@1");
    assert_eq!(write(COMMENTED, &s, None).unwrap(), COMMENTED);
}

#[test]
fn a_changed_value_keeps_the_comments_and_the_other_keys() {
    let mut s = spec_of(COMMENTED, "shop/router@1");
    s.max_cut = Some(8000.0);
    s.travel[0] = Some([0.0, 1250.5]);
    s.post = Some("fluut/grbl@1".into());
    let out = write(COMMENTED, &s, None).unwrap();
    assert!(
        out.contains("max_cut   = 8000              # mm/min"),
        "{out}"
    );
    assert!(out.contains("x = [0, 1250.5]"), "{out}");
    assert!(
        out.contains(r#"post    = "fluut/grbl@1"   # the post we use"#),
        "{out}"
    );
    for kept in [
        "# My router, measured by hand.",
        "[travel]                       # gauge line",
        "ranges = [[6000, 12000]]       # low gear",
        "\"words.F.decimals\" = 0",
        "version = \"1.2\"",
    ] {
        assert!(out.contains(kept), "{kept} in {out}");
    }
    let again = spec_of(&out, "shop/router@1");
    assert_eq!(again, s);
}

#[test]
fn an_empty_value_is_removed_from_the_file() {
    let mut s = spec_of(COMMENTED, "shop/router@1");
    s.travel[2] = None;
    s.max_rapid = None;
    s.post = None;
    let out = write(COMMENTED, &s, None).unwrap();
    assert!(!out.contains("z = "), "{out}");
    assert!(!out.contains("max_rapid"), "{out}");
    assert!(!out.contains("post    ="), "{out}");
    assert_eq!(spec_of(&out, "shop/router@1"), s);
}

#[test]
fn slots_and_a_new_table_are_written() {
    let text = "format = \"fluut.machine/1\"\nid = \"user/m\"\nversion = \"1.0\"\nname = \"M\"\n";
    let mut s = spec_of(text, "user/m@1");
    s.changer = ChangerKind::Atc;
    s.slots = Some(8);
    s.rpm = Some([1000.0, 18000.0]);
    let out = write(text, &s, None).unwrap();
    assert!(out.contains("[tool_changer]"), "{out}");
    assert!(out.contains("kind = \"atc\""), "{out}");
    assert!(out.contains("slots = 8"), "{out}");
    assert_eq!(spec_of(&out, "user/m@1"), s);
}

#[test]
fn rotary_axes_are_written_added_and_removed() {
    let text = "format = \"fluut.machine/1\"\nid = \"user/m\"\nversion = \"1.0\"\nname = \"M\"\n";
    let mut s = spec_of(text, "user/m@1");
    let mut b = axis_a();
    b.name = "B".into();
    b.parallel_to = "Y".into();
    b.continuous = false;
    b.limits_deg = vec![-90.0, 90.0];
    b.direction = Direction::LeftHand;
    b.clamp = Some("M10".into());
    b.max_rpm = Some(20.0);
    b.unwind = true;
    b.unclamp = Some("M11".into());
    s.rotary = vec![axis_a(), b];
    let out = write(text, &s, None).unwrap();
    assert_eq!(out.matches("[[axis.rotary]]").count(), 2, "{out}");
    assert!(out.contains("limits_deg = [-90, 90]"), "{out}");
    assert!(out.contains("max_rpm = 20"), "{out}");
    assert!(out.contains("unwind = true"), "{out}");
    // The default is not written for an axis that never had the key.
    assert_eq!(out.matches("unwind").count(), 1, "{out}");
    assert!(out.contains("direction = \"left_hand\""), "{out}");
    assert_eq!(spec_of(&out, "user/m@1"), s);
    // One axis less, and the clamp codes of the first.
    s.rotary.truncate(1);
    s.rotary[0].clamp = Some("M10".into());
    s.rotary[0].unclamp = Some("M11".into());
    let out = write(&out, &s, None).unwrap();
    assert_eq!(out.matches("[[axis.rotary]]").count(), 1, "{out}");
    assert_eq!(spec_of(&out, "user/m@1"), s);
    // None left.
    s.rotary.clear();
    let out = write(&out, &s, None).unwrap();
    assert!(!out.contains("rotary"), "{out}");
    assert_eq!(spec_of(&out, "user/m@1"), s);
}

#[test]
fn a_comment_on_an_axis_survives_an_edit_of_that_axis() {
    let text = r#"format = "fluut.machine/1"
id = "user/m"
version = "1.0"
name = "M"

[[axis.rotary]]
name        = "A"
parallel_to = "X"
centre      = [0, 600, -75]   # measured with a dial gauge
continuous  = true
"#;
    let mut s = spec_of(text, "user/m@1");
    s.rotary[0].centre[1] = Some(601.0);
    let out = write(text, &s, None).unwrap();
    assert!(
        out.contains("centre      = [0, 601, -75]   # measured with a dial gauge"),
        "{out}"
    );
}

#[test]
fn an_extending_machine_writes_only_what_differs_from_its_parent() {
    let parent = machine(&[], "fluut/generic-3axis-router@1");
    let parent = MachineSpec::from_fields(&parent.id, &parent.fields);
    let text = new_extending("user/mine", "Mine", "fluut/generic-3axis-router@1");
    let mut s = spec_of(&text, "user/mine@1");
    assert_eq!(s.name, "Mine");
    // It takes the parent's values.
    assert_eq!(s.travel, parent.travel);
    assert_eq!(write(&text, &s, Some(&parent)).unwrap(), text);
    s.travel[1] = Some([0.0, 2440.0]);
    let out = write(&text, &s, Some(&parent)).unwrap();
    assert!(out.contains("y = [0, 2440]"), "{out}");
    assert!(!out.contains("x = "), "{out}");
    assert!(!out.contains("[spindle]"), "{out}");
    assert_eq!(spec_of(&out, "user/mine@1"), s);
    // Taking away the parent's rotary axis needs an empty list.
    let p4 = machine(&[], "fluut/generic-4axis-router@1");
    let p4 = MachineSpec::from_fields(&p4.id, &p4.fields);
    let text = new_extending("user/m4", "M4", "fluut/generic-4axis-router@1");
    let mut s = spec_of(&text, "user/m4@1");
    assert_eq!(s.rotary.len(), 1);
    s.rotary.clear();
    let out = write(&text, &s, Some(&p4)).unwrap();
    assert!(spec_of(&out, "user/m4@1").rotary.is_empty(), "{out}");
}

#[test]
fn a_copy_has_the_new_id_name_and_version_and_keeps_the_rest() {
    let out = copy_text(COMMENTED, "user/router-2", "Router 2").unwrap();
    assert!(out.contains("id      = \"user/router-2\""), "{out}");
    assert!(out.contains("name    = \"Router 2\""), "{out}");
    assert!(out.contains("version = \"1.0\""), "{out}");
    assert!(out.contains("# My router, measured by hand."), "{out}");
    assert!(
        out.contains("ranges = [[6000, 12000]]       # low gear"),
        "{out}"
    );
    let s = spec_of(&out, "user/router-2@1");
    assert_eq!(s.max_cut, Some(10000.0));
}

#[test]
fn a_new_extending_machine_is_a_valid_definition() {
    let text = new_extending("user/a \"b\"", "Say \"hi\"", "fluut/generic-3axis-router@1");
    let m = Def::from_toml(&text).unwrap();
    assert_eq!(m.id, "user/a \"b\"");
    assert_eq!(
        m.table["extends"].as_str(),
        Some("fluut/generic-3axis-router@1")
    );
    assert_eq!(
        m.table["format"].as_str(),
        Some(crate::machine::MACHINE_FORMAT)
    );
}

#[test]
fn a_file_that_is_not_toml_is_an_error() {
    let s = spec_of(COMMENTED, "shop/router@1");
    assert!(write("id = ", &s, None).is_err());
    assert!(copy_text("[[", "a", "b").is_err());
}

#[test]
fn numbers_are_written_as_integers_when_they_are_whole() {
    assert_eq!(number(3.0).to_string(), "3");
    assert_eq!(number(-0.5).to_string(), "-0.5");
    assert_eq!(number(48.0 * 25.4).to_string(), "1219.2");
    assert_eq!(number(0.1234567).to_string(), "0.1234567");
    assert_eq!(number(1e20).as_float(), Some(1e20));
    let text = "x = 10000.0 # kept\n";
    let mut doc: DocumentMut = text.parse().unwrap();
    set(doc.as_table_mut(), "x", number(10000.0));
    assert_eq!(doc.to_string(), text, "an equal value is left as written");
}

#[test]
fn a_machine_without_a_style_makes_one_file_per_tool() {
    use crate::machine::{ToolChangeStyle as S, ZProbe};
    let s = spec_of(COMMENTED, "shop/router@1");
    assert_eq!(s.style, S::OneFilePerTool);
    assert!(
        s.reprobe_z,
        "the re-probe is on unless the file turns it off"
    );
    assert_eq!(s.z_probe, ZProbe::Prompt);
    assert_eq!(s.touch_plate, None);
    assert!(!s.park_at_end);
    // The built-in machines post M6 with the tool table, as their posts
    // did before the setting.
    for (id, _) in BUILTIN_MACHINES {
        let m = machine(&[], &format!("{id}@1"));
        assert_eq!(m.fields.tool_changer.style, S::M6ToolTable, "{id}");
    }
}

#[test]
fn the_tool_change_style_is_read_and_written() {
    use crate::machine::ToolChangeStyle as S;
    let mut s = spec_of(COMMENTED, "shop/router@1");
    s.style = S::Pause;
    s.reprobe_z = false;
    let out = write(COMMENTED, &s, None).unwrap();
    assert!(out.contains("style = \"pause\""), "{out}");
    assert!(out.contains("reprobe_z = false"), "{out}");
    assert_eq!(spec_of(&out, "shop/router@1"), s);
    // Back to the defaults: the keys go.
    s.reprobe_z = true;
    s.style = S::OneFilePerTool;
    let back = write(&out, &s, None).unwrap();
    assert!(!back.contains("style"), "{back}");
    assert!(!back.contains("reprobe_z"), "{back}");
    for (style, id) in [
        (S::OneFilePerTool, "one_file_per_tool"),
        (S::Pause, "pause"),
        (S::M6TouchOff, "m6_touch_off"),
        (S::M6ToolTable, "m6_tool_table"),
    ] {
        assert_eq!(style.as_str(), id);
        assert_eq!(S::from_id(id), Some(style));
        s.style = style;
        let out = write(COMMENTED, &s, None).unwrap();
        assert_eq!(spec_of(&out, "shop/router@1").style, style);
    }
    assert_eq!(S::ALL.len(), 4);
}

/// Off where the file says nothing, and always on with a tool changer (#172).
#[test]
fn homed_is_read_and_written() {
    let mut s = spec_of(COMMENTED, "shop/router@1");
    assert!(!s.homed);
    s.homed = true;
    let out = write(COMMENTED, &s, None).unwrap();
    // A key of the machine itself, not of the table above it.
    let at = out.find("\nhomed = true\n").expect(&out);
    assert!(at < out.find("\n[").unwrap(), "{out}");
    assert_eq!(spec_of(&out, "shop/router@1"), s);
    s.homed = false;
    let back = write(&out, &s, None).unwrap();
    assert!(!back.contains("homed"), "{back}");

    let fields = |s: &MachineSpec| {
        let out = write(COMMENTED, s, None).unwrap();
        Machine::resolve(&store(&[&out]), &DefRef::parse("shop/router@1").unwrap())
            .unwrap()
            .fields
    };
    s.changer = ChangerKind::Manual;
    s.slots = None;
    assert!(!fields(&s).is_homed());
    s.changer = ChangerKind::Atc;
    s.slots = Some(4);
    assert!(fields(&s).is_homed() && !fields(&s).homed);
}

#[test]
fn the_touch_plate_and_park_at_end_are_read_and_written() {
    use crate::machine::{TouchPlate, ZProbe};
    let mut s = spec_of(COMMENTED, "shop/router@1");
    s.z_probe = ZProbe::TouchPlate;
    s.touch_plate = Some(TouchPlate {
        position: [10.0, 20.5],
        thickness: 15.0,
        probe_feed: 50.0,
        max_depth: 40.0,
    });
    s.park_at_end = true;
    let out = write(COMMENTED, &s, None).unwrap();
    for want in [
        "z_probe = \"touch_plate\"",
        "[touch_plate]",
        "position = [10, 20.5]",
        "thickness = 15",
        "probe_feed = 50",
        "max_depth = 40",
        "[park]",
        "at_end = true",
    ] {
        assert!(out.contains(want), "{want}: {out}");
    }
    assert_eq!(spec_of(&out, "shop/router@1"), s);
    // Back to the defaults: no plate table, no keys.
    s.z_probe = ZProbe::Prompt;
    s.touch_plate = None;
    s.park_at_end = false;
    let back = write(&out, &s, None).unwrap();
    for gone in ["z_probe", "touch_plate", "at_end"] {
        assert!(!back.contains(gone), "{gone}: {back}");
    }
    assert_eq!(spec_of(&back, "shop/router@1"), s);
    // A plate without all its values is an error.
    let half = format!("{COMMENTED}\n[touch_plate]\nthickness = 15\n");
    let r = Machine::resolve(&store(&[&half]), &DefRef::parse("shop/router@1").unwrap());
    assert!(r.is_err(), "{r:?}");
}

#[test]
fn a_new_machine_takes_its_parents_style() {
    let parent = machine(&[], "fluut/generic-3axis-router@1");
    let parent = MachineSpec::from_fields(&parent.id, &parent.fields);
    let text = new_extending("user/mine", "Mine", "fluut/generic-3axis-router@1");
    assert!(!text.contains("style"), "{text}");
    let s = spec_of(&text, "user/mine@1");
    assert_eq!(s.style, parent.style);
    assert_eq!(s.changer, parent.changer, "the rest comes from the parent");
    assert_eq!(write(&text, &s, Some(&parent)).unwrap(), text);
}

#[test]
fn an_unknown_style_is_an_error() {
    let text = COMMENTED.replace(
        "[tool_changer]\nkind = \"manual\"",
        "[tool_changer]\nkind = \"manual\"\nstyle = \"teleport\"",
    );
    let r = Machine::resolve(&store(&[&text]), &DefRef::parse("shop/router@1").unwrap());
    assert!(r.is_err(), "{r:?}");
}

// ---- Post options (#111) ----

const OPTIONS: &str = r#"format  = "fluut.machine/1"
id      = "shop/router"
version = "1.0"
name    = "Shop router"
post    = "fluut/linuxcnc@1"

[tool_changer]
kind = "manual"

[post_overrides]
# Our own macro.
"dialect.add_m_codes" = ["M110"]

# The spindle is slow to start.
"options.spindle_start_delay.value" = 3   # seconds
"options.blend_tolerance.max" = 1
"options.path_control.value" = "blend"
"#;

fn text(s: &str) -> toml::Value {
    toml::Value::String(s.into())
}

#[test]
fn option_values_are_read_however_the_path_is_written() {
    let s = spec_of(OPTIONS, "shop/router@1");
    assert_eq!(
        s.options.keys().collect::<Vec<_>>(),
        ["path_control", "spindle_start_delay"]
    );
    assert_eq!(s.options["path_control"], text("blend"));
    let head = OPTIONS.split("[post_overrides]").next().unwrap();
    for body in [
        "[post_overrides]\noptions.path_control.value = 'none'\n",
        "[post_overrides.options.path_control]\nvalue = 'none'\n",
        "[post_overrides]\n\"options.path_control\" = { value = 'none' }\n",
        "[post_overrides]\noptions = { \"path_control.value\" = 'none' }\n",
    ] {
        let t = format!("{head}{body}");
        let mut s = spec_of(&t, "shop/router@1");
        assert_eq!(s.options["path_control"], text("none"), "{body}");
        assert_eq!(write(&t, &s, None).unwrap(), t, "{body}");
        // The entry is changed where it is.
        s.options.insert("path_control".into(), text("blend"));
        let new = write(&t, &s, None).unwrap();
        assert_eq!(new, t.replace("'none'", "\"blend\""), "{body}");
        assert_eq!(spec_of(&new, "shop/router@1"), s);
        // And goes without a trace.
        s.options.clear();
        let new = write(&t, &s, None).unwrap();
        assert!(!new.contains("path_control"), "{body}: {new}");
        assert!(!new.contains("post_overrides"), "{body}: {new}");
        assert_eq!(spec_of(&new, "shop/router@1"), s);
    }
}

#[test]
fn an_option_value_is_changed_added_and_removed_and_the_rest_stays() {
    let mut s = spec_of(OPTIONS, "shop/router@1");
    assert_eq!(write(OPTIONS, &s, None).unwrap(), OPTIONS);
    s.options
        .insert("spindle_start_delay".into(), toml::Value::Float(4.5));
    s.options
        .insert("blend_tolerance".into(), toml::Value::Float(2.0));
    s.options.remove("path_control");
    let new = write(OPTIONS, &s, None).unwrap();
    let want = OPTIONS
        .replace("value\" = 3   # seconds", "value\" = 4.5   # seconds")
        .replace(
            "\"options.path_control.value\" = \"blend\"",
            "\"options.blend_tolerance.value\" = 2",
        );
    assert_eq!(new, want);
    // Back to the default: the comment right above the entry is about it.
    s.options.clear();
    let new = write(OPTIONS, &s, None).unwrap();
    assert!(
        new.ends_with(
            "[post_overrides]\n# Our own macro.\n\"dialect.add_m_codes\" = [\"M110\"]\n\
             \"options.blend_tolerance.max\" = 1\n"
        ),
        "{new}"
    );
}

#[test]
fn a_comment_that_is_not_about_the_option_is_kept() {
    let head = OPTIONS.split("[post_overrides]").next().unwrap();
    let with = |rest: &str| {
        format!(
            "{head}[post_overrides]\n# Set for the shop.\n\n# Slow spindle.\n\
             \"options.spindle_start_delay.value\" = 3\n{rest}"
        )
    };
    let mut s = spec_of(&with(""), "shop/router@1");
    s.options.clear();
    let new = write(&with("\"words.F.decimals\" = 0\n"), &s, None).unwrap();
    assert!(
        new.ends_with("[post_overrides]\n# Set for the shop.\n\n\"words.F.decimals\" = 0\n"),
        "{new}"
    );
    // The last entry of the table.
    let last = format!(
        "{head}[post_overrides]\n\"words.F.decimals\" = 0\n\n# Set for the shop.\n\n\
         \"options.spindle_start_delay.value\" = 3\n"
    );
    let new = write(&last, &s, None).unwrap();
    assert!(new.contains("# Set for the shop."), "{new}");
    assert!(!new.contains("spindle_start_delay"), "{new}");
    assert!(check(&new).is_ok(), "{new}");
    // The only entry: the heading stays to hold it.
    let new = write(&with(""), &s, None).unwrap();
    assert!(new.contains("[post_overrides]"), "{new}");
    assert!(new.contains("# Set for the shop."), "{new}");
    assert!(check(&new).is_ok(), "{new}");
}

#[test]
fn an_option_the_parent_sets_is_not_written_again() {
    let child = new_extending("shop/second", "Second", "shop/router@1");
    let parent = spec_of(OPTIONS, "shop/router@1");
    let m = machine(&[OPTIONS, &child], "shop/second@1");
    let mut s = MachineSpec::from_fields(&m.id, &m.fields);
    assert_eq!(s.options, parent.options);
    assert_eq!(write(&child, &s, Some(&parent)).unwrap(), child);
    s.options.insert("path_control".into(), text("none"));
    let new = write(&child, &s, Some(&parent)).unwrap();
    assert!(
        new.ends_with("[post_overrides]\n\"options.path_control.value\" = \"none\"\n"),
        "{new}"
    );
    assert!(!new.contains("spindle_start_delay"), "{new}");
    let m = machine(&[OPTIONS, &new], "shop/second@1");
    assert_eq!(m.fields.option_overrides().len(), 3);
    assert_eq!(MachineSpec::from_fields(&m.id, &m.fields), s);
}

/// A value no option takes is hand-written: it stays as it is.
#[test]
fn an_odd_option_value_is_not_touched() {
    let head = OPTIONS.split("[post_overrides]").next().unwrap();
    for v in ["[1, 2]", "{ a = 1 }", "2026-01-01", "10.0", "'x'"] {
        let t = format!("{head}[post_overrides]\n\"options.x.value\" = {v}  # odd\n");
        let s = spec_of(&t, "shop/router@1");
        assert!(s.options.contains_key("x"));
        assert_eq!(write(&t, &s, None).unwrap(), t);
    }
}

// ---- The position of a rotary axis (#215) ----

/// A machine `user/m` with a Z travel and an axis with `centre` (a line, or
/// nothing).
fn with_centre(centre: &str) -> String {
    format!(
        "format = \"fluut.machine/1\"\nid = \"user/m\"\nversion = \"1.0\"\nname = \"M\"\n\n\
         [travel]\nx = [0, 900]\ny = [0, 1000]\nz = [-150, 0]\n\n\
         [[axis.rotary]]\nname = \"A\"\nparallel_to = \"X\"\n{centre}\ncontinuous = true\n"
    )
}

fn centre_of(texts: &[&str], r: &str) -> [Option<f64>; 3] {
    machine(texts, r).fields.axis.rotary[0].centre
}

#[test]
fn no_built_in_machine_says_where_its_axis_stands() {
    let mut axes = 0;
    for (id, _) in BUILTIN_MACHINES {
        for a in &machine(&[], id).fields.axis.rotary {
            axes += 1;
            assert_eq!(a.centre, [None; 3], "{id}");
        }
    }
    assert!(axes > 0);
}

#[test]
fn a_position_is_read_as_a_list_or_by_coordinate() {
    for (line, want) in [
        ("", [None; 3]),
        ("centre = {}", [None; 3]),
        (
            "centre = [0, 600, -75]",
            [Some(0.0), Some(600.0), Some(-75.0)],
        ),
        ("centre = { z = -75 }", [None, None, Some(-75.0)]),
        ("centre = { y = 600.5 }", [None, Some(600.5), None]),
    ] {
        assert_eq!(centre_of(&[&with_centre(line)], "user/m"), want, "{line}");
    }
    for (line, why) in [
        ("centre = [600, -75]", "3"),
        ("centre = { w = 1 }", "w"),
        ("centre = \"middle\"", "a table with x, y or z"),
    ] {
        let text = with_centre(line);
        let e = Machine::resolve(&store(&[&text]), &DefRef::parse("user/m").unwrap()).unwrap_err();
        assert!(e.to_string().contains(why), "{line}: {e}");
    }
}

#[test]
fn a_position_is_written_as_far_as_it_is_known() {
    let write_as = |from: &str, to: [Option<f64>; 3]| {
        let text = with_centre(from);
        let mut s = spec_of(&text, "user/m");
        s.rotary[0].centre = to;
        let out = write(&text, &s, None).unwrap();
        assert_eq!(centre_of(&[&out], "user/m"), to, "{out}");
        let line = out.lines().find(|l| l.starts_with("centre"));
        line.unwrap_or_default().to_owned()
    };
    let (y, z) = (Some(600.0), Some(-75.0));
    assert_eq!(write_as("", [None; 3]), "");
    assert_eq!(write_as("", [None, y, z]), "centre = { y = 600, z = -75 }");
    assert_eq!(write_as("", [Some(0.0), y, z]), "centre = [0, 600, -75]");
    // A list that loses a coordinate; the comment stays.
    assert_eq!(
        write_as("centre = [0, 600, -75]  # by hand", [None, None, z]),
        "centre = { z = -75 }  # by hand"
    );
    // A table stays one.
    let table = "centre = { z = -75 }  # by hand";
    assert_eq!(write_as(table, [None, None, z]), table);
    assert_eq!(
        write_as(table, [Some(0.0), y, z]),
        "centre = { z = -75, x = 0, y = 600 }  # by hand"
    );
    // Cleared: the key goes.
    assert_eq!(write_as(table, [None; 3]), "");
    assert_eq!(write_as("centre = [0, 600, -75]", [None; 3]), "");
}

/// A machine that extends a measured one keeps the position only as long as
/// its travel is the measured machine's too.
#[test]
fn a_travel_of_its_own_ends_a_position_from_the_machine_it_extends() {
    let measured = with_centre("centre = [0, 600, -75]");
    let child = |own: &str| {
        let head = new_extending("user/child", "Child", "user/m@1");
        format!("{head}\n{own}\n")
    };
    let all = [0.0, 600.0, -75.0].map(Some);
    let of = |own: &str| centre_of(&[&measured, &child(own)], "user/child");
    assert_eq!(of(""), all);
    assert_eq!(of("[feed]\nmax_cut = 3000"), all);
    assert_eq!(of("[travel]\nz = [-100, 0]"), [all[0], all[1], None]);
    assert_eq!(of("[travel]\ny = [0, 700]"), [all[0], None, all[2]]);
    // Its own axis is its own word.
    let own = "[travel]\nz = [-100, 0]\n\n[[axis.rotary]]\nname = \"A\"\nparallel_to = \"X\"\n\
               centre = { z = -60 }";
    assert_eq!(of(own), [None, None, Some(-60.0)]);
    // And the same one step further on.
    let grandchild = new_extending("user/last", "Last", "user/child@1");
    let texts = [
        measured.as_str(),
        &child("[travel]\nz = [-100, 0]"),
        &grandchild,
    ];
    assert_eq!(centre_of(&texts, "user/last"), [all[0], all[1], None]);
}

/// What the form shows is what the machine has after it is saved: a position
/// that stays beside a new travel is written, and a cleared one is gone
/// although the parent has it.
#[test]
fn a_saved_position_does_not_depend_on_the_parent() {
    let measured = with_centre("centre = [0, 600, -75]");
    let parent = spec_of(&measured, "user/m");
    let text = new_extending("user/child", "Child", "user/m@1");
    let saved = |change: &dyn Fn(&mut MachineSpec)| {
        let m = machine(&[&measured, &text], "user/child");
        let mut s = MachineSpec::from_fields(&m.id, &m.fields);
        change(&mut s);
        let out = write(&text, &s, Some(&parent)).unwrap();
        let m = machine(&[&measured, &out], "user/child");
        assert_eq!(MachineSpec::from_fields(&m.id, &m.fields), s, "{out}");
        out
    };
    assert!(!saved(&|s| s.max_cut = Some(3000.0)).contains("axis"));
    let kept = saved(&|s| s.travel[2] = Some([-100.0, 0.0]));
    assert!(kept.contains("centre = [0, 600, -75]"), "{kept}");
    let cleared = saved(&|s| s.rotary[0].centre = [None; 3]);
    assert!(cleared.contains("[[axis.rotary]]") && !cleared.contains("centre"));
}
