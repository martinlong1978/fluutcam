// SPDX-License-Identifier: MIT OR Apache-2.0

//! Built-in posts (spec 05 §5.2.1, D10 §7), embedded in the binary.
//!
//! The integrity of these originals is covered by the signed binary, so no
//! separate hash check is needed at load (spec 05 §5.9). `fluut-core` writes
//! them as files that the user may change (D06 §4.1a).

use fluut_model::MemStore;

/// `(id, file text)` of every built-in post.
pub const BUILTIN_POSTS: [(&str, &str); 28] = [
    (
        "fluut/gcode",
        include_str!("../posts/fluut/gcode.post.toml"),
    ),
    ("fluut/grbl", include_str!("../posts/fluut/grbl.post.toml")),
    (
        "fluut/grblhal",
        include_str!("../posts/fluut/grblhal.post.toml"),
    ),
    (
        "fluut/grblhal-4x",
        include_str!("../posts/fluut/grblhal-4x.post.toml"),
    ),
    (
        "fluut/centroid",
        include_str!("../posts/fluut/centroid.post.toml"),
    ),
    (
        "fluut/centroid-4x",
        include_str!("../posts/fluut/centroid-4x.post.toml"),
    ),
    (
        "fluut/fluidnc",
        include_str!("../posts/fluut/fluidnc.post.toml"),
    ),
    (
        "fluut/fluidnc-4x",
        include_str!("../posts/fluut/fluidnc-4x.post.toml"),
    ),
    (
        "fluut/linuxcnc",
        include_str!("../posts/fluut/linuxcnc.post.toml"),
    ),
    (
        "fluut/linuxcnc-4x",
        include_str!("../posts/fluut/linuxcnc-4x.post.toml"),
    ),
    (
        "fluut/mach3",
        include_str!("../posts/fluut/mach3.post.toml"),
    ),
    (
        "fluut/mach3-4x",
        include_str!("../posts/fluut/mach3-4x.post.toml"),
    ),
    (
        "fluut/mach4",
        include_str!("../posts/fluut/mach4.post.toml"),
    ),
    (
        "fluut/mach4-4x",
        include_str!("../posts/fluut/mach4-4x.post.toml"),
    ),
    (
        "fluut/marlin",
        include_str!("../posts/fluut/marlin.post.toml"),
    ),
    (
        "fluut/masso",
        include_str!("../posts/fluut/masso.post.toml"),
    ),
    (
        "fluut/masso-4x",
        include_str!("../posts/fluut/masso-4x.post.toml"),
    ),
    (
        "fluut/pathpilot",
        include_str!("../posts/fluut/pathpilot.post.toml"),
    ),
    (
        "fluut/pathpilot-4x",
        include_str!("../posts/fluut/pathpilot-4x.post.toml"),
    ),
    (
        "fluut/planetcnc",
        include_str!("../posts/fluut/planetcnc.post.toml"),
    ),
    (
        "fluut/reprap",
        include_str!("../posts/fluut/reprap.post.toml"),
    ),
    (
        "fluut/reprap-4x",
        include_str!("../posts/fluut/reprap-4x.post.toml"),
    ),
    (
        "fluut/uccnc",
        include_str!("../posts/fluut/uccnc.post.toml"),
    ),
    (
        "fluut/uccnc-4x",
        include_str!("../posts/fluut/uccnc-4x.post.toml"),
    ),
    (
        "fluut/mixin/inch",
        include_str!("../posts/fluut/mixin/inch.post.toml"),
    ),
    (
        "fluut/mixin/rotary-a",
        include_str!("../posts/fluut/mixin/rotary-a.post.toml"),
    ),
    (
        "fluut/mixin/rotary-b",
        include_str!("../posts/fluut/mixin/rotary-b.post.toml"),
    ),
    (
        "fluut/mixin/rotary-c",
        include_str!("../posts/fluut/mixin/rotary-c.post.toml"),
    ),
];

/// A store holding every built-in post.
pub fn builtin_store() -> MemStore {
    let mut s = MemStore::new();
    for (id, src) in BUILTIN_POSTS {
        s.insert_toml(src)
            .unwrap_or_else(|e| panic!("built-in post {id} does not parse: {e}"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CompiledPost, Post, resolve_post};
    use fluut_model::{DefRef, DefStore};

    #[test]
    fn every_builtin_loads_and_compiles() {
        let s = builtin_store();
        for (id, _) in BUILTIN_POSTS {
            let def = s.lookup(&DefRef::parse(id).unwrap()).unwrap();
            assert_eq!(def.id, id);
            if id.contains("/mixin/") {
                continue;
            }
            let r = resolve_post(&s, &DefRef::parse(id).unwrap(), None).unwrap();
            let loaded = Post::load(&r).unwrap();
            assert!(loaded.warnings.is_empty(), "{id}: {:?}", loaded.warnings);
            CompiledPost::compile(loaded).unwrap();
        }
    }
}
