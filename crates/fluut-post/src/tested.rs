// SPDX-License-Identifier: MIT OR Apache-2.0

//! Who has run a post's programs (issue #88, spec 02 §2.2).
//!
//! `[tested]` in a post's own file says whether an interpreter in the tests
//! of this repository reads its output, or a tester ran it on a machine. A
//! post without it is untested, and the window and the command line say so.
//! The statement is about one post: a child writes other programs than its
//! parent, so it does not inherit it (`fluut_model::defs` leaves the table
//! out of the merge, and out of the post hash).

use fluut_model::defs::Def;
use serde::Deserialize;

/// Who ran the programs of a post.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TestedBy {
    /// A controller's own interpreter, in a test of this repository.
    Interpreter,
    /// A person, on a machine or on the controller's simulator.
    Tester,
    /// No one yet.
    #[default]
    None,
}

/// The `[tested]` table of a post.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tested {
    pub by: TestedBy,
    /// What ran the programs, such as `"LinuxCNC 2.9 rs274"`.
    #[serde(default)]
    pub with: String,
}

impl Tested {
    /// What the post `def` says of itself, not of its parents. Without the
    /// table it is untested; a table that cannot be read is an error.
    pub fn of(def: &Def) -> Result<Tested, String> {
        let Some(v) = def.table.get("tested") else {
            return Ok(Tested::default());
        };
        let t: Tested = v
            .clone()
            .try_into()
            .map_err(|e: toml::de::Error| format!("tested: {}", e.message()))?;
        if t.by != TestedBy::None && t.with.trim().is_empty() {
            return Err(
                "tested.with: say what ran the programs, such as \"LinuxCNC 2.9\"".to_owned(),
            );
        }
        Ok(t)
    }

    /// Nothing and no one has run the post's programs.
    pub fn is_untested(&self) -> bool {
        self.by == TestedBy::None
    }

    /// A person has run the programs, on a machine or the controller's own
    /// simulator. An interpreter in a test is not such a run (#130).
    pub fn run_on_a_machine(&self) -> bool {
        self.by == TestedBy::Tester
    }

    /// What ran the programs, where only an interpreter has.
    pub fn interpreted(&self) -> Option<&str> {
        (self.by == TestedBy::Interpreter).then_some(self.with.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin::{BUILTIN_POSTS, builtin_store};
    use crate::resolve_post;
    use fluut_model::{DefRef, DefStore, MemStore};

    fn of(tested: &str) -> Result<Tested, String> {
        let table = toml::from_str(&format!("id = 'p'\nversion = '1.0'\n{tested}")).unwrap();
        Tested::of(&Def::from_table(table).unwrap())
    }

    #[test]
    fn a_post_says_who_ran_it() {
        assert!(of("").unwrap().is_untested());
        assert!(of("[tested]\nby = 'none'").unwrap().is_untested());
        let t = of("[tested]\nby = 'tester'\nwith = 'grblHAL 1.1f'").unwrap();
        assert_eq!((t.by, t.with.as_str()), (TestedBy::Tester, "grblHAL 1.1f"));
        let t = of("[tested]\nby = 'interpreter'\nwith = 'rs274'").unwrap();
        assert!(!t.is_untested());
        // An interpreter is not a machine: the window still asks for a run.
        assert!(!t.run_on_a_machine());
        assert_eq!(t.interpreted(), Some("rs274"));
        let t = of("[tested]\nby = 'tester'\nwith = 'x'").unwrap();
        assert!(t.run_on_a_machine() && t.interpreted().is_none());
        assert!(!of("").unwrap().run_on_a_machine());
        // A claim that says nothing, or cannot be read, is none.
        for bad in [
            "[tested]\nby = 'tester'",
            "[tested]\nby = 'interpreter'\nwith = ' '",
            "[tested]\nby = 'me'",
            "[tested]\nwith = 'x'",
            "[tested]\nby = 'none'\nwhen = 'x'",
            "tested = true",
        ] {
            assert!(of(bad).unwrap_err().starts_with("tested"), "{bad}");
        }
    }

    /// A child writes other programs than its parent: it starts untested,
    /// and the statement changes neither the post nor its hash.
    #[test]
    fn a_child_does_not_inherit_the_statement() {
        let mut s = MemStore::new();
        s.insert_toml("id = 'a'\nversion = '1.0'\n[tested]\nby = 'tester'\nwith = 'x'")
            .unwrap();
        s.insert_toml("id = 'b'\nversion = '1.0'\nextends = 'a@1'")
            .unwrap();
        let b = DefRef::parse("b").unwrap();
        assert!(Tested::of(&s.lookup(&b).unwrap()).unwrap().is_untested());
        let r = resolve_post(&s, &b, None).unwrap();
        assert!(!r.table.contains_key("tested"));
    }

    /// The posts `tests/interpreters.rs` runs through an interpreter say so,
    /// and those a person ran on a machine say that, and no more. Change this
    /// test with the test, or the report, that the new claim rests on.
    #[test]
    fn the_builtin_posts_claim_what_was_run_and_no_more() {
        // Rotary, 3-axis and sheet parts cut by the maintainer (#286).
        const ON_A_MACHINE: [&str; 1] = ["fluut/linuxcnc-4x"];
        const INTERPRETED: [&str; 7] = [
            "fluut/gcode",
            "fluut/linuxcnc",
            "fluut/pathpilot",
            "fluut/pathpilot-4x",
            "fluut/grbl",
            "fluut/grblhal",
            "fluut/grblhal-4x",
        ];
        let s = builtin_store();
        for (id, text) in BUILTIN_POSTS {
            let def = s.lookup(&DefRef::parse(id).unwrap()).unwrap();
            assert_eq!(
                def.table.contains_key("tested"),
                !id.contains("/mixin/"),
                "{id}"
            );
            let tested = Tested::of(&def).unwrap();
            let bare = id.split('@').next().unwrap_or(id);
            assert_eq!(
                tested.run_on_a_machine(),
                ON_A_MACHINE.contains(&bare),
                "{id}: {text}"
            );
            assert_eq!(
                tested.interpreted().is_some(),
                INTERPRETED.contains(&bare),
                "{id}"
            );
        }
    }
}
