// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::template::CompiledPost;
use crate::{Post, PostError, resolve_post};
use fluut_model::{DefRef, LayerId, MemStore};
use toml::Table;

const BASE: &str = r#"
id = "t"
version = "1.0"
[arcs]
enabled = false
[blocks.rapid]
lines = ["G0 [X][Y][Z]"]
[blocks.feed]
lines = ["G1 [X][Y][Z] F[F]"]
[blocks.program_end]
lines = ["M30"]
[dialect]
g_codes = ["G0", "G1", "G4"]
m_codes = ["M3", "M30", "M98"]
words = ["X", "Y", "Z", "F", "P", "S"]
[words.X]
prefix = "X"
[words.Y]
prefix = "Y"
[words.Z]
prefix = "Z"
[options.spindle_start_delay]
type    = "number"
default = 0
min     = 0
max     = 60
help    = "Seconds to wait after the spindle starts."
[options.dwell_units]
type    = "choice"
choices = ["seconds", "milliseconds"]
default = "seconds"
help    = "The unit of G4 P."
[options.g30_before_m6]
type    = "bool"
default = false
help    = "Go to the G30 position before a tool change."
[options.macro]
type    = "text"
default = "M98 P100"
help    = "The tool change macro call."
"#;

/// The base post with `child` on top, and the machine overrides `ov`.
fn resolved(child: &str, ov: &str) -> fluut_model::Resolved {
    let mut s = MemStore::new();
    s.insert_toml(BASE).unwrap();
    s.insert_toml(&format!(
        "id = 'c'\nversion = '1.0'\nextends = 't'\n{child}"
    ))
    .unwrap();
    let ov: Table = ov.parse().unwrap();
    let layer = LayerId("machine:user/router@1.0".into());
    let ov = (!ov.is_empty()).then_some((&ov, &layer));
    resolve_post(&s, &DefRef::parse("c").unwrap(), ov).unwrap()
}

fn loaded(child: &str, ov: &str) -> Result<crate::LoadedPost, PostError> {
    Post::load(&resolved(child, ov))
}

fn compiled(child: &str, ov: &str) -> CompiledPost {
    CompiledPost::compile(loaded(child, ov).unwrap()).unwrap()
}

fn errors(child: &str) -> Vec<String> {
    match loaded(child, "") {
        Err(PostError::Invalid(e)) => e,
        other => panic!("expected validation errors, got {other:?}"),
    }
}

#[test]
fn options_have_a_type_a_default_and_help() {
    let p = loaded("", "").unwrap().post;
    let o = &p.options["spindle_start_delay"];
    assert_eq!(o.ty, Some(OptionType::Number));
    assert_eq!(o.help, "Seconds to wait after the spindle starts.");
    assert_eq!(o.effective(), Some(OptionValue::Num(0.0)));
    let cp = compiled("", "");
    assert_eq!(
        cp.option("dwell_units"),
        Some(&OptionValue::Text("seconds".into()))
    );
    assert_eq!(cp.option("g30_before_m6"), Some(&OptionValue::Bool(false)));
    assert_eq!(cp.option("nope"), None);
}

#[test]
fn a_child_post_and_a_machine_override_the_value() {
    let cp = compiled("[options.spindle_start_delay]\nvalue = 2", "");
    assert_eq!(
        cp.option("spindle_start_delay"),
        Some(&OptionValue::Num(2.0))
    );
    // A child can also change the default; the help stays.
    let p = loaded("[options.dwell_units]\ndefault = 'milliseconds'", "")
        .unwrap()
        .post;
    assert_eq!(
        p.options["dwell_units"].effective(),
        Some(OptionValue::Text("milliseconds".into()))
    );
    assert_eq!(p.options["dwell_units"].help, "The unit of G4 P.");
    // The machine's post overrides come last.
    let cp = compiled(
        "[options.spindle_start_delay]\nvalue = 2",
        "'options.spindle_start_delay.value' = 4.5",
    );
    assert_eq!(
        cp.option("spindle_start_delay"),
        Some(&OptionValue::Num(4.5))
    );
}

#[test]
fn a_value_for_an_option_nobody_declares_is_ignored_with_a_warning() {
    let l = loaded("", "'options.tool_change_style.value' = 'pause'").unwrap();
    assert!(!l.post.options.contains_key("tool_change_style"));
    assert_eq!(
        l.warnings,
        [
            "option `tool_change_style` is set by machine:user/router@1.0, \
          but the post does not declare it; ignored"
        ]
    );
}

#[test]
fn option_errors() {
    let has = |child: &str, needle: &str| {
        let e = errors(child);
        assert!(e.iter().any(|m| m.contains(needle)), "{needle}: {e:?}");
    };
    has(
        "[options.x]\ndefault = 1\nhelp = 'h'",
        "options.x needs a `type`",
    );
    has(
        "[options.x]\ntype = 'number'\nhelp = 'h'",
        "options.x needs a `default`",
    );
    has(
        "[options.x]\ntype = 'number'\ndefault = 1",
        "options.x needs a `help`",
    );
    has(
        "[options.x]\ntype = 'number'\ndefault = 'one'\nhelp = 'h'",
        "options.x.default must be a number",
    );
    has(
        "[options.dwell_units]\nvalue = 'minutes'",
        "options.dwell_units.value must be one of seconds, milliseconds",
    );
    has(
        "[options.spindle_start_delay]\nvalue = 61",
        "options.spindle_start_delay.value must be at most 60",
    );
    has(
        "[options.spindle_start_delay]\nvalue = -1",
        "options.spindle_start_delay.value must be at least 0",
    );
    has(
        "[options.g30_before_m6]\nvalue = 1",
        "options.g30_before_m6.value must be true or false",
    );
    has(
        "[options.x]\ntype = 'choice'\ndefault = 'a'\nhelp = 'h'",
        "options.x needs `choices`",
    );
    has(
        "[options.Bad-Name]\ntype = 'text'\ndefault = ''\nhelp = 'h'",
        "option name",
    );
}

#[test]
fn a_machine_value_of_the_wrong_type_stops_posting() {
    match loaded("", "'options.spindle_start_delay.value' = 'two'") {
        Err(PostError::Invalid(e)) => {
            assert_eq!(e, ["options.spindle_start_delay.value must be a number"])
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn templates_read_options() {
    let cp = compiled(
        "[options.spindle_start_delay]\nvalue = 1.5\n\
         [blocks.spindle_on]\nlines = ['M3 S[S]', \
         { when = 'option.spindle_start_delay > 0', line = 'G4 P[option.spindle_start_delay]' }, \
         { when = \"option.dwell_units == 'milliseconds'\", line = '(ms)' }, \
         { when = 'option.g30_before_m6', line = 'G30' }, \
         '[option.macro]']",
        "",
    );
    let job = crate::reference::reference_job(
        crate::reference::SuiteOptions::default(),
        crate::Provenance::default(),
    );
    let out = crate::post(&job, &cp).unwrap();
    let text = &out.files[0];
    assert!(text.contains("G4 P1.5\n"), "{text}");
    assert!(text.contains("M98 P100\n"), "{text}");
    assert!(!text.contains("(ms)") && !text.contains("G30"), "{text}");
}

#[test]
fn template_errors_for_options() {
    let err = |line: &str| {
        let l = loaded(&format!("[blocks.spindle_on]\nlines = [\"{line}\"]"), "").unwrap();
        CompiledPost::compile(l).unwrap_err()[0].to_string()
    };
    assert!(err("G4 P[option.nope]").contains("unknown option `nope`"));
    assert!(err("[option.g30_before_m6]").contains("yes/no option"));
    let l = loaded(
        "[blocks.spindle_on]\nlines = [{ when = 'option.nope', line = 'M3' }]",
        "",
    )
    .unwrap();
    assert!(CompiledPost::compile(l).is_err());
}
