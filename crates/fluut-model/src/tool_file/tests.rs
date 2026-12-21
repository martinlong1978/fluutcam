// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::tools::ToolLibrary;

const LIB: &str = r#"# The shop's bits.
format  = "fluut.tools/1"
id      = "shop/bits"
name    = "Shop bits"
version = "2.1"

[[tool]]
id       = "flat-6"   # the workhorse
name     = "6 mm flat"
number   = 1
shape    = "flat"
diameter = 6
holder   = { diameter = 20, length = 40 }

  [[tool.preset]]
  material = "MDF"
  rpm      = 18000
  feed     = 2000

[[tool]]
id       = "ball-3"
shape    = "ball"
diameter = 3.0
"#;

fn read(text: &str) -> ToolLibrary {
    ToolLibrary::parse(text).unwrap().0
}

fn flat() -> Tool {
    read(LIB).tool("flat-6").unwrap().clone()
}

#[test]
fn a_changed_field_is_written_and_comments_and_other_tools_stay() {
    let mut t = flat();
    t.name = "6 mm router bit".into();
    t.diameter = 6.35;
    t.flute_length = Some(22.0);
    let out = write_tool(LIB, &t).unwrap();
    assert!(out.contains("# The shop's bits."), "{out}");
    assert!(out.contains("# the workhorse"), "{out}");
    let lib = read(&out);
    let w = lib.tool("flat-6").unwrap();
    assert_eq!(w.name, "6 mm router bit");
    assert_eq!(w.diameter, 6.35);
    assert_eq!(w.flute_length, Some(22.0));
    assert_eq!(lib.tool("ball-3"), read(LIB).tool("ball-3"));
    assert_eq!(lib.version, Some("2.1".into()));
}

#[test]
fn an_unchanged_tool_leaves_the_text_as_it_was() {
    assert_eq!(write_tool(LIB, &flat()).unwrap(), LIB);
}

#[test]
fn an_emptied_field_is_removed_and_the_holder_and_presets_are_written() {
    let mut t = flat();
    t.holder = None;
    t.presets[0].rpm = None;
    t.presets[0].plunge = Some(600.0);
    t.centre_cutting = false;
    let w = {
        let out = write_tool(LIB, &t).unwrap();
        read(&out).tool("flat-6").unwrap().clone()
    };
    assert_eq!(w.holder, None);
    assert_eq!(w.presets[0].rpm, None);
    assert_eq!(w.presets[0].plunge, Some(600.0));
    assert_eq!(w.presets[0].feed, Some(2000.0));
    assert!(!w.centre_cutting);
    // And back.
    let mut u = w.clone();
    u.holder = Some(Holder {
        diameter: 25.0,
        length: 30.0,
    });
    u.centre_cutting = true;
    let out = write_tool(&write_tool(LIB, &t).unwrap(), &u).unwrap();
    let r = read(&out).tool("flat-6").unwrap().clone();
    assert_eq!(r.holder, u.holder);
    assert!(r.centre_cutting);
}

#[test]
fn a_tool_is_added_and_removed() {
    let mut t = flat();
    t.id = "new".into();
    t.name = "New".into();
    let out = add_tool(LIB, &t).unwrap();
    assert_eq!(read(&out).tools.len(), 3);
    assert_eq!(read(&out).tool("new").unwrap().name, "New");
    assert!(add_tool(&out, &t).unwrap_err().contains("already"));
    let back = remove_tool(&out, "new").unwrap();
    assert_eq!(read(&back).tools.len(), 2);
    assert!(remove_tool(&back, "new").is_err());
    let first = remove_tool(LIB, "flat-6").unwrap();
    assert_eq!(read(&first).tools.len(), 1);
    assert!(first.contains("# The shop's bits."));
}

#[test]
fn a_library_is_copied_under_a_new_id() {
    let out = copy_library(LIB, "user/bits-copy", "Copy of Shop bits").unwrap();
    let lib = read(&out);
    assert_eq!(lib.id, "user/bits-copy");
    assert_eq!(lib.name, "Copy of Shop bits");
    assert_eq!(lib.version(), crate::defs::Version { major: 1, minor: 0 });
    assert_eq!(lib.tools, read(LIB).tools);
    assert!(out.contains("# The shop's bits."));
}

#[test]
fn a_file_that_does_not_parse_is_refused() {
    assert!(write_tool("id = ", &flat()).is_err());
}
