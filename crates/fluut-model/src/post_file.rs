// SPDX-License-Identifier: MIT OR Apache-2.0

//! Post files changed by the Posts window: a copy under a new id and a new
//! display name. Files are edited with `toml_edit`, so comments, key order
//! and layout survive.
//!
//! A post is edited as text, in the user's own editor; nothing here reads
//! the post's blocks.

use toml_edit::{DocumentMut, Item, Table, Value};

fn parse(src: &str) -> Result<DocumentMut, String> {
    src.parse::<DocumentMut>().map_err(|e| e.to_string())
}

fn set(t: &mut Table, key: &str, v: &str) {
    match t.get_mut(key) {
        Some(Item::Value(old)) => {
            let decor = old.decor().clone();
            *old = Value::from(v);
            *old.decor_mut() = decor;
        }
        _ => {
            t.insert(key, Item::Value(Value::from(v)));
        }
    }
}

/// A copy of the post file `src` as post `id` named `name`, version 1.0.
/// Everything else is kept, comments included, except that the copy says no
/// one has tested it: its `[tested]` table says `by = "none"`.
pub fn copy_text(src: &str, id: &str, name: &str) -> Result<String, String> {
    let mut doc = parse(src)?;
    let root = doc.as_table_mut();
    set(root, "id", id);
    set(root, "version", "1.0");
    set(root, "name", name);
    if root.contains_key("tested") {
        let mut t = Table::new();
        t.insert("by", Item::Value(Value::from("none")));
        root.insert("tested", Item::Table(t));
    }
    Ok(doc.to_string())
}

/// `src` with another display name; the id and the file stay, so machines
/// that name the post still find it.
pub fn set_name(src: &str, name: &str) -> Result<String, String> {
    let mut doc = parse(src)?;
    set(doc.as_table_mut(), "name", name);
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const POST: &str = "# A shop post.\nformat = \"fluut.post/1\"\nid = \"shop/mine\"\nversion = \"1.3\"\nname = \"Mine\" # shown\nextends = \"fluut/gcode@1\"\n\n[tested]\nby = \"tester\"\nwith = \"LinuxCNC 2.9\"\n";

    #[test]
    fn a_copy_has_its_own_id_name_and_version_and_claims_no_testing() {
        let out = copy_text(POST, "user/mine-copy", "Copy of Mine").unwrap();
        assert!(out.contains("# A shop post."));
        assert!(out.contains("id = \"user/mine-copy\""), "{out}");
        assert!(out.contains("version = \"1.0\""), "{out}");
        assert!(out.contains("name = \"Copy of Mine\" # shown"), "{out}");
        assert!(out.contains("extends = \"fluut/gcode@1\""));
        assert!(
            out.contains("by = \"none\"") && !out.contains("LinuxCNC"),
            "{out}"
        );
    }

    #[test]
    fn a_post_without_a_tested_table_stays_without() {
        let out = copy_text("id = \"a\"\n", "user/b", "B").unwrap();
        assert!(!out.contains("tested"));
        assert!(out.contains("name = \"B\""));
    }

    #[test]
    fn a_rename_changes_the_name_only() {
        let out = set_name(POST, "Better").unwrap();
        assert!(out.contains("name = \"Better\" # shown"), "{out}");
        assert!(out.contains("id = \"shop/mine\"") && out.contains("version = \"1.3\""));
        let added = set_name("id = \"a\"\n", "Named").unwrap();
        assert!(added.contains("name = \"Named\""));
        assert!(set_name("id = ", "x").is_err());
    }
}
