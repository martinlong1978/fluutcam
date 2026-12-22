// SPDX-License-Identifier: MIT OR Apache-2.0

//! The posts the ribbon offers: the built-in ones that load as a post
//! (mixins do not), with the extension of the files each writes.

use crate::text::{tr, tr_args};
use fluut_model::library::{DefKind, Library};
use fluut_model::machine::ToolChangeStyle;
use fluut_model::{DefRef, DefStore, MemStore};
use fluut_post::builtin::{BUILTIN_POSTS, builtin_store};
use fluut_post::post::{LengthMethod, WorkOffsets};
use fluut_post::{Post, PostOption, RotaryLetter, Tested, resolve_post};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// A post to choose.
#[derive(Clone, Debug, PartialEq)]
pub struct PostChoice {
    pub id: String,
    /// Major version, for a reference such as `fluut/gcode@1`.
    pub major: u32,
    /// File extension without the dot.
    pub extension: String,
    /// The tool change styles the post can write (#80).
    pub styles: Vec<ToolChangeStyle>,
    /// Shown beside the Machines window's setting with an M6 style.
    pub m6_note: String,
    /// The controller has a tool length offset: a pause may leave out the
    /// Z re-probe.
    pub length_offset: bool,
    /// The post has a probing cycle for a touch plate re-probe.
    pub probe: bool,
    /// The work offsets the post can write: a Setup offers them (#82).
    pub work_offsets: WorkOffsets,
    /// The rotary axes the post writes (#88).
    pub rotary: Vec<RotaryLetter>,
    /// Nothing and no one has run its programs: the lists mark it (#88).
    pub untested: bool,
    /// The options the post declares, by name: the Machines window builds
    /// its form from them (#111).
    pub options: BTreeMap<String, PostOption>,
}

/// The built-in posts, ordered by id.
pub fn choices() -> &'static [PostChoice] {
    static CHOICES: OnceLock<Vec<PostChoice>> = OnceLock::new();
    CHOICES.get_or_init(|| from_store(&builtin_store(), BUILTIN_POSTS.iter().map(|(id, _)| *id)))
}

/// The posts of `library` that load as a post (mixins do not), built-in and
/// the project's own, ordered by id.
pub fn library_choices(library: &Library) -> Vec<PostChoice> {
    let store = library.mem_store(DefKind::Post);
    let ids: BTreeSet<&str> = library
        .entries()
        .iter()
        .filter(|e| e.kind == DefKind::Post)
        .map(|e| e.def.id.as_str())
        .collect();
    from_store(&store, ids.into_iter())
}

/// The post `r` of `store` as a choice, or why it does not load as a post
/// (text of the loader's message, with the line where the file says one).
pub fn choice(store: &MemStore, r: &DefRef) -> Result<PostChoice, String> {
    let def = store.lookup(r).map_err(|e| e.to_string())?;
    let major = def.version.major;
    // A statement that cannot be read is no claim.
    let untested = Tested::of(&def).unwrap_or_default().is_untested();
    let resolved = resolve_post(store, r, None).map_err(|e| e.to_string())?;
    let loaded = Post::load(&resolved).map_err(|e| e.to_string())?;
    let p = loaded.post;
    let rotary = RotaryLetter::ALL.into_iter().filter(|l| p.turns(*l));
    Ok(PostChoice {
        rotary: rotary.collect(),
        untested,
        id: r.id.clone(),
        major,
        extension: p.output.extension,
        styles: p.tool_change.styles,
        m6_note: p.tool_change.m6_note,
        length_offset: p.tool_length.method != LengthMethod::None,
        probe: p.probe.g38_2,
        work_offsets: p.work_offsets,
        options: p.options,
    })
}

fn from_store<'a>(store: &MemStore, ids: impl Iterator<Item = &'a str>) -> Vec<PostChoice> {
    let mut v: Vec<PostChoice> = ids
        .filter_map(|id| choice(store, &DefRef::parse(id).ok()?).ok())
        .collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v.dedup_by(|a, b| a.id == b.id);
    v
}

/// The badge of a post no one has run, for the lists of posts (#88);
/// `None` for a tested post and for one `posts` does not know.
pub fn badge(posts: &[PostChoice], reference: &str) -> Option<String> {
    find(posts, reference)?
        .untested
        .then(|| tr("post-untested"))
}

/// What the badge means, and the request for a report.
pub fn untested_note(posts: &[PostChoice], reference: &str) -> Option<String> {
    let p = find(posts, reference).filter(|p| p.untested)?;
    Some(tr_args("post-untested-note", &[("post", &p.id)]))
}

fn find<'a>(posts: &'a [PostChoice], reference: &str) -> Option<&'a PostChoice> {
    let id = reference.split('@').next().unwrap_or(reference);
    posts.iter().find(|p| p.id == id)
}

/// The extension of the files post `id` writes, among `posts`; `nc` for an
/// unknown post.
pub fn extension_in(posts: &[PostChoice], id: &str) -> String {
    posts
        .iter()
        .find(|c| c.id == id)
        .map_or_else(|| "nc".to_owned(), |c| c.extension.clone())
}

/// The extension of the files built-in post `id` writes; `nc` for an
/// unknown post.
pub fn extension(id: &str) -> &'static str {
    choices()
        .iter()
        .find(|c| c.id == id)
        .map_or("nc", |c| c.extension.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_are_the_posts_and_not_the_mixins() {
        let ids: Vec<_> = choices().iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "fluut/centroid",
                "fluut/centroid-4x",
                "fluut/fluidnc",
                "fluut/fluidnc-4x",
                "fluut/gcode",
                "fluut/grbl",
                "fluut/grblhal",
                "fluut/grblhal-4x",
                "fluut/linuxcnc",
                "fluut/linuxcnc-4x",
                "fluut/mach3",
                "fluut/mach3-4x",
                "fluut/mach4",
                "fluut/mach4-4x",
                "fluut/marlin",
                "fluut/masso",
                "fluut/masso-4x",
                "fluut/pathpilot",
                "fluut/pathpilot-4x",
                "fluut/planetcnc",
                "fluut/reprap",
                "fluut/reprap-4x",
                "fluut/uccnc",
                "fluut/uccnc-4x"
            ]
        );
    }

    #[test]
    fn the_extension_comes_from_the_post() {
        assert_eq!(extension("fluut/linuxcnc"), "ngc");
        assert_eq!(extension("fluut/grbl"), "gcode");
        assert_eq!(extension("fluut/gcode"), "nc");
        assert_eq!(extension("fluut/linuxcnc-4x"), "ngc");
        assert_eq!(extension("no/such"), "nc");
    }
}
