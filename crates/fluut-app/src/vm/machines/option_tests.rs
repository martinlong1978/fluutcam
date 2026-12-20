// SPDX-License-Identifier: MIT OR Apache-2.0

//! Post options in the Machines window (#111).

use super::options::*;
use super::tests::{defs, folder};
use super::*;
use fluut_post::OptionType;
use toml::Value;

const OPEN: &str = r#"format  = "fluut.machine/1"
id      = "shop/router"
version = "1.0"
name    = "Shop router"
post    = "POST"

[tool_changer]
kind = "manual"
"#;

/// An option of each type.
const AIR: &str = r#"
[air_seconds]
type    = "number"
default = 2
min     = 0
max     = 60
unit    = "s"
label   = "Air build-up"
help    = "Seconds to wait at the start."
[lift]
type    = "number"
default = 5
min     = 1
unit    = "mm"
help    = "How far to lift."
[macro]
type    = "text"
default = "M98 P100"
help    = "The tool change macro."
[dust]
type    = "bool"
default = false
help    = "Dust collection <b>on</b>."
[o_number]
type    = "number"
default = 0
help    = "The program number."
[coolant_flood_code]
type    = "choice"
choices = ["M8", "M50"]
default = "M8"
choice_labels = { M50 = "M50, the second relay" }
help    = "Flood."
"#;

/// The built-in posts, and `user/air` with the options above.
fn posts() -> Vec<PostChoice> {
    let mut v = crate::posts::choices().to_vec();
    let mut air = v[0].clone();
    air.id = "user/air".into();
    air.options = toml::from_str(AIR).unwrap();
    v.push(air);
    v
}

struct Bench {
    dir: PathBuf,
    posts: Vec<PostChoice>,
    e: MachineEditor,
}

impl Bench {
    fn new(name: &str, post: &str, overrides: &str, unit: DisplayUnit) -> Bench {
        let mut text = OPEN.replace("POST", post);
        if !overrides.is_empty() {
            text += &format!("\n[post_overrides]\n{overrides}");
        }
        let dir = folder(name, &[("router.machine.toml", &text)]);
        Bench::open(dir, "shop/router", unit)
    }

    fn open(dir: PathBuf, id: &str, unit: DisplayUnit) -> Bench {
        let (d, posts) = (defs(&dir), posts());
        let rows = rows(&d, &Project::new("P", "fluut/generic-3axis-router@1"));
        let row = rows.iter().find(|r| r.id == id).unwrap();
        let e = MachineEditor::open(row, &d, &posts, unit).unwrap();
        Bench { dir, posts, e }
    }

    fn at(&self, name: &str) -> usize {
        let rows = self.e.options(&self.posts);
        rows.iter().position(|r| r.name == name).expect(name)
    }

    fn row(&self, name: &str) -> OptionRow {
        self.e.options(&self.posts).swap_remove(self.at(name))
    }

    fn type_in(&mut self, name: &str, text: &str) {
        let i = self.at(name);
        self.e.type_option(&self.posts, i, text);
    }

    fn choose(&mut self, name: &str, v: Option<Value>) {
        let i = self.at(name);
        self.e.choose_option(&self.posts, i, v);
    }

    fn post(&mut self, post: &str) {
        self.e.edit(Field::Post, |f| f.post = post.into());
    }

    fn error(&self, name: &str) -> Option<String> {
        self.e
            .errors(&[], &self.posts)
            .remove(&Field::Option(self.at(name)))
    }

    fn save(&mut self) -> String {
        let d = defs(&self.dir);
        let file = self.e.save(&d, &self.posts, &[]).unwrap();
        std::fs::read_to_string(file).unwrap()
    }

    fn dropped(&self) -> Vec<String> {
        let d = self.e.dropped(&self.posts);
        d.into_iter().map(|d| d.text).collect()
    }
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

#[test]
fn the_form_is_the_option_table_of_the_default_post() {
    let mut b = Bench::new("opt-table", "fluut/linuxcnc@1", "", DisplayUnit::Mm);
    let shown = |b: &Bench| -> Vec<(String, String)> {
        let rows = b.e.options(&b.posts);
        rows.iter().map(|r| (r.label(), r.note())).collect()
    };
    let want = [
        ("Drilling cycles return to", ""),
        ("Flood coolant code", ""),
        ("Mist coolant code", ""),
        ("Path control", ""),
        (
            "Path control: blend tolerance",
            "Default: 0.01. Allowed: 0 or more.",
        ),
        ("Spindle start delay", "Default: 0. Allowed: 0 or more."),
        ("Tapping", ""),
    ];
    assert_eq!(shown(&b), want.map(|(a, b)| (a.to_owned(), b.to_owned())));
    assert!(b.row("path_control").help().contains("Exact stop"));
    // Grbl has no drilling cycles, so nothing to return to (#115).
    b.post("fluut/grbl@1");
    let want = [
        want[1],
        want[2],
        want[3],
        (
            "Path control: blend tolerance",
            "Default: 0. Allowed: 0 or more.",
        ),
        want[5],
    ];
    assert_eq!(shown(&b), want.map(|(a, b)| (a.to_owned(), b.to_owned())));
    // Another post, with nothing new here: its options, each by its type.
    b.post("user/air@1");
    let names: Vec<String> = b.e.options(&b.posts).into_iter().map(|r| r.name).collect();
    assert_eq!(
        names,
        [
            "air_seconds",
            "coolant_flood_code",
            "dust",
            "lift",
            "macro",
            "o_number"
        ]
    );
    let air = b.row("air_seconds");
    assert_eq!(air.note(), "Default: 2. Allowed: 0 to 60.");
    assert_eq!((air.hint().as_str(), air.text().as_str()), ("2", ""));
    // Without a label, the option's name; the help is plain text.
    let dust = b.row("dust");
    assert_eq!(
        (dust.label().as_str(), dust.ty()),
        ("dust", OptionType::Bool)
    );
    assert_eq!(dust.help(), "Dust collection <b>on</b>.");
    assert_eq!(dust.default_choice(), "Default (No)");
    let names: Vec<String> = dust.choices().into_iter().map(|c| c.1).collect();
    assert_eq!(names, ["Yes", "No"]);
    let flood = b.row("coolant_flood_code");
    let names: Vec<String> = flood.choices().into_iter().map(|c| c.1).collect();
    assert_eq!(names, ["M8", "M50, the second relay"]);
    // No post, or one that is gone: no options.
    for p in ["", "shop/gone@1"] {
        b.post(p);
        assert!(b.e.options(&b.posts).is_empty(), "{p}");
    }
}

#[test]
fn a_changed_option_is_saved_and_use_default_takes_it_out() {
    let mut b = Bench::new("opt-save", "fluut/linuxcnc@1", "", DisplayUnit::Mm);
    let before = std::fs::read_to_string(b.dir.join("machines/router.machine.toml")).unwrap();
    b.choose("path_control", Some(text("exact_stop")));
    b.type_in("spindle_start_delay", "1");
    b.type_in("spindle_start_delay", "1.5");
    // The default as a value: stored, so the machine keeps it.
    b.type_in("blend_tolerance", "0.01");
    assert_eq!(b.row("path_control").text(), "Exact stop");
    assert_eq!(b.row("path_control").note(), "Default: Blend.");
    let saved = b.save();
    assert_eq!(
        saved,
        format!(
            "{before}\n[post_overrides]\n\
             \"options.blend_tolerance.value\" = 0.01\n\
             \"options.path_control.value\" = \"exact_stop\"\n\
             \"options.spindle_start_delay.value\" = 1.5\n"
        )
    );
    assert!(!b.e.is_dirty());
    // Back to the defaults: an emptied number, or the list's first entry.
    b.type_in("spindle_start_delay", "");
    b.choose("path_control", None);
    b.choose("blend_tolerance", None);
    assert_eq!(b.save(), before);
    // The undo steps are the window's: a typed number is one.
    b.e.undo();
    b.e.undo();
    b.e.undo();
    assert_eq!(b.row("spindle_start_delay").text(), "1.5");
    b.e.undo();
    b.e.undo();
    assert_eq!(b.row("spindle_start_delay").entry, None);
    assert_eq!(b.row("path_control").text(), "Exact stop");
}

#[test]
fn every_type_is_checked_with_its_reason() {
    let mut b = Bench::new("opt-check", "user/air@1", "", DisplayUnit::Mm);
    for (name, typed, why) in [
        ("air_seconds", "soon", "Not a number."),
        ("air_seconds", "-1", "Must be 0 or more."),
        ("air_seconds", "61", "Must be 60 or less."),
        ("lift", "0.5", "Must be 1 or more."),
        ("o_number", "1.5", "Must be a whole number."),
        ("o_number", "-2", "Must be 0 or more."),
    ] {
        b.type_in(name, typed);
        assert_eq!(b.error(name).as_deref(), Some(why), "{name}: {typed}");
        assert_eq!(b.row(name).text(), typed);
        let d = defs(&b.dir);
        assert!(matches!(
            b.e.save(&d, &b.posts, &[]),
            Err(SaveError::Invalid(_))
        ));
        b.choose(name, None);
        assert_eq!(b.error(name), None);
    }
    b.type_in("air_seconds", "2*3");
    b.type_in("macro", "");
    b.choose("dust", Some(Value::Boolean(true)));
    let saved = b.save();
    for want in [
        "\"options.air_seconds.value\" = 6\n",
        "\"options.dust.value\" = true\n",
        // An empty text is a value: the default is not empty.
        "\"options.macro.value\" = \"\"\n",
    ] {
        assert!(saved.contains(want), "{want}: {saved}");
    }
}

#[test]
fn a_value_the_post_does_not_accept_is_shown_with_its_reason() {
    let odd = "\"options.air_seconds.value\" = \"soon\"   # by hand\n\
               \"options.lift.value\" = 0.2\n\
               \"options.coolant_flood_code.value\" = \"M9\"\n\
               \"options.dust.value\" = \"on\"\n\
               \"options.macro.value\" = 5\n";
    let mut b = Bench::new("opt-odd", "user/air@1", odd, DisplayUnit::Mm);
    let file = b.dir.join("machines/router.machine.toml");
    let before = std::fs::read_to_string(&file).unwrap();
    for (name, shown, why) in [
        ("air_seconds", "\"soon\"", "Not a number."),
        ("lift", "0.2", "Must be 1 or more."),
        (
            "coolant_flood_code",
            "M9",
            "Must be one of: M8, M50, the second relay.",
        ),
        ("dust", "\"on\"", "Must be yes or no."),
        ("macro", "5", "Must be text."),
    ] {
        assert_eq!(b.row(name).text(), shown);
        assert_eq!(b.error(name).as_deref(), Some(why));
    }
    assert!(!b.e.is_dirty());
    // The same characters, typed, are a text.
    b.type_in("macro", "5 ");
    b.type_in("macro", "5");
    assert_eq!(b.error("macro"), None);
    // Nothing is written until each is put right.
    let d = defs(&b.dir);
    assert!(b.e.save(&d, &b.posts, &[]).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    b.type_in("air_seconds", "3");
    for n in ["lift", "coolant_flood_code", "dust"] {
        b.choose(n, None);
    }
    let saved = b.save();
    assert!(
        saved.ends_with(
            "[post_overrides]\n\"options.air_seconds.value\" = 3   # by hand\n\
             \"options.macro.value\" = \"5\"\n"
        ),
        "{saved}"
    );
}

#[test]
fn lengths_are_in_the_projects_unit_and_an_unchanged_one_is_not_rounded() {
    let ov = "\"options.blend_tolerance.value\" = 0.0173\n\
              \"options.spindle_start_delay.value\" = 2\n";
    let mut b = Bench::new("opt-inch", "fluut/linuxcnc@1", ov, DisplayUnit::Inch);
    let tol = b.row("blend_tolerance");
    assert_eq!(
        (tol.text().as_str(), tol.unit_label().as_str()),
        ("0.000681", "in")
    );
    assert_eq!(tol.note(), "Default: 0.000394. Allowed: 0 or more.");
    // Seconds are seconds.
    let delay = b.row("spindle_start_delay");
    assert_eq!(
        (delay.text().as_str(), delay.unit_label().as_str()),
        ("2", "s")
    );
    b.type_in("spindle_start_delay", "3");
    // Typed and put back: still the file's value.
    b.type_in("blend_tolerance", "0.1");
    b.type_in("blend_tolerance", "0.000681");
    let saved = b.save();
    assert!(
        saved.contains("blend_tolerance.value\" = 0.0173\n"),
        "{saved}"
    );
    assert!(
        saved.contains("spindle_start_delay.value\" = 3\n"),
        "{saved}"
    );
    b.type_in("blend_tolerance", "0.002");
    let saved = b.save();
    assert!(
        saved.contains("blend_tolerance.value\" = 0.0508\n"),
        "{saved}"
    );
    // A unit may be typed.
    b.type_in("blend_tolerance", "0.05mm");
    let saved = b.save();
    assert!(
        saved.contains("blend_tolerance.value\" = 0.05\n"),
        "{saved}"
    );
}

#[test]
fn another_post_keeps_the_values_it_has_and_names_the_ones_it_drops() {
    let ov = "\"words.F.decimals\" = 0   # ours\n\
              \"options.coolant_flood_code.value\" = \"M8\"\n\
              \"options.spindle_start_delay.value\" = 3\n\
              \"options.laser_power.value\" = 50   # for another post\n";
    let mut b = Bench::new("opt-post", "fluut/linuxcnc@1", ov, DisplayUnit::Mm);
    assert!(b.dropped().is_empty());
    assert_eq!(b.e.ignored(&b.posts), ["laser_power"]);
    b.choose("path_control", Some(text("none")));
    b.post("user/air@1");
    assert_eq!(b.row("coolant_flood_code").text(), "M8");
    assert_eq!(
        b.dropped(),
        [
            "Path control (As the controller is set)",
            "Spindle start delay (3 s)"
        ]
    );
    // Back before saving: nothing is lost.
    b.post("fluut/linuxcnc@1");
    assert!(b.dropped().is_empty());
    assert_eq!(b.row("spindle_start_delay").text(), "3");
    // No post, or an unknown one: the options cannot be shown, and stay.
    for p in ["", "shop/gone@1"] {
        b.post(p);
        assert!(b.dropped().is_empty(), "{p}");
        let spec = b.e.spec(&[], &b.posts).unwrap();
        assert_eq!(spec.options.len(), 4, "{p}");
    }
    b.post("user/air@1");
    let saved = b.save();
    assert!(
        saved.ends_with(
            "[post_overrides]\n\"words.F.decimals\" = 0   # ours\n\
             \"options.coolant_flood_code.value\" = \"M8\"\n\
             \"options.laser_power.value\" = 50   # for another post\n"
        ),
        "{saved}"
    );
    // Said once: they are gone from the file. Undo brings them back.
    assert!(b.dropped().is_empty() && !b.e.is_dirty());
    b.post("fluut/linuxcnc@1");
    assert_eq!(b.row("spindle_start_delay").entry, None);
    while b.e.can_undo() {
        b.e.undo();
    }
    assert_eq!(b.row("spindle_start_delay").text(), "3");
}

#[test]
fn a_value_the_new_post_does_not_accept_says_so() {
    let ov = "\"options.coolant_flood_code.value\" = \"M7\"\n";
    let mut b = Bench::new("opt-narrow", "fluut/linuxcnc@1", ov, DisplayUnit::Mm);
    assert_eq!(b.error("coolant_flood_code"), None);
    b.post("user/air@1");
    assert_eq!(b.row("coolant_flood_code").text(), "M7");
    assert_eq!(
        b.error("coolant_flood_code").as_deref(),
        Some("Must be one of: M8, M50, the second relay.")
    );
}

#[test]
fn a_machine_that_extends_another_shows_and_keeps_its_parents_values() {
    let parent = OPEN.replace("POST", "fluut/linuxcnc@1")
        + "\n[post_overrides]\n\"options.spindle_start_delay.value\" = 3\n";
    let child = machine_file::new_extending("shop/child", "Child", "shop/router@1");
    let dir = folder(
        "opt-parent",
        &[
            ("router.machine.toml", &parent),
            ("child.machine.toml", &child),
        ],
    );
    let mut b = Bench::open(dir, "shop/child", DisplayUnit::Mm);
    let row = b.row("spindle_start_delay");
    assert_eq!(row.text(), "3");
    assert_eq!(
        row.note(),
        "From the machine it extends: 3. Allowed: 0 or more."
    );
    b.choose("path_control", Some(text("none")));
    let saved = b.save();
    assert!(!saved.contains("spindle_start_delay"), "{saved}");
    // Emptied: the parent's value, not the post's default.
    b.type_in("spindle_start_delay", "0");
    assert!(b.save().contains("spindle_start_delay.value\" = 0\n"));
    b.choose("spindle_start_delay", None);
    assert_eq!(b.row("spindle_start_delay").hint(), "3");
    assert!(!b.save().contains("spindle_start_delay"));
    // A post without the option: the parent's value is not this file's to
    // drop.
    b.type_in("spindle_start_delay", "3");
    b.post("user/air@1");
    assert_eq!(b.dropped(), ["Path control (As the controller is set)"]);
}

#[test]
fn a_built_in_machine_shows_the_defaults_and_stays_as_it_is() {
    let dir = folder("opt-builtin", &[]);
    let mut b = Bench::open(dir, "fluut/generic-3axis-router", DisplayUnit::Mm);
    assert_eq!(
        b.row("path_control").default_choice(),
        "Default (As the controller is set)"
    );
    b.type_in("spindle_start_delay", "3");
    b.choose("path_control", Some(text("blend")));
    assert!(!b.e.is_dirty() && !b.e.can_undo());
}

#[test]
fn what_the_machine_changes_in_an_option_is_shown() {
    let ov = "\"options.air_seconds.max\" = 5\n\"options.air_seconds.default\" = 1\n";
    let mut b = Bench::new("opt-keys", "user/air@1", ov, DisplayUnit::Mm);
    assert_eq!(b.row("air_seconds").note(), "Default: 1. Allowed: 0 to 5.");
    b.type_in("air_seconds", "6");
    assert!(b.error("air_seconds").is_some());
    b.type_in("air_seconds", "4");
    let saved = b.save();
    assert!(saved.contains(ov), "{saved}");
    assert!(
        saved.contains("\"options.air_seconds.value\" = 4\n"),
        "{saved}"
    );
}
