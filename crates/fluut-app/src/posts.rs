// SPDX-License-Identifier: MIT OR Apache-2.0

//! The posts the ribbon offers: the built-in ones that load as a post
//! (mixins do not), with the extension of the files each writes.

use crate::text::{tr, tr_args};
use fluut_model::library::{DefKind, LayerKind, Library};
use fluut_model::machine::ToolChangeStyle;
use fluut_model::{Def, DefRef, DefStore, MemStore};
use fluut_post::builtin::{BUILTIN_POSTS, builtin_store};
use fluut_post::post::{LengthMethod, WorkOffsets};
use fluut_post::{Post, PostOption, RotaryLetter, Tested, resolve_post};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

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
    /// No one has run its programs on a machine: the lists mark it (#88).
    pub untested: bool,
    /// What has read its programs in a test, where only an interpreter has
    /// (#130).
    pub interpreted: Option<String>,
    /// The options the post declares, by name: the Machines window builds
    /// its form from them (#111).
    pub options: BTreeMap<String, PostOption>,
}

/// The built-in posts, ordered by id.
pub fn choices() -> &'static [PostChoice] {
    static CHOICES: OnceLock<Vec<PostChoice>> = OnceLock::new();
    CHOICES.get_or_init(|| from_store(&builtin_store(), BUILTIN_POSTS.iter().map(|(id, _)| *id)))
}

/// The posts of a library that load as a post (mixins do not), built-in and
/// the project's own, ordered by id: kept from one snapshot to the next,
/// since loading them costs more than the rest of one (#123).
#[derive(Debug, Default)]
pub struct LibraryPosts {
    /// The post definitions `choices` was made from; `None` before the
    /// first time.
    from: Option<Vec<(LayerKind, Arc<Def>)>>,
    choices: Vec<PostChoice>,
    /// Posts loaded, leaving out those of [`choices`].
    loaded: usize,
}

impl LibraryPosts {
    /// The choices of `library`. The built-in posts are loaded once in the
    /// program's life: no other layer can take their place, the `fluut/`
    /// namespace being theirs. All are loaded again while the user has
    /// changed one of their files (#226), for others may be made from it.
    /// Those of the user's and the project's folders are loaded again when a
    /// definition differs from last time.
    pub fn choices(&mut self, library: &Library) -> &[PostChoice] {
        let posts = library.entries().iter().filter(|e| e.kind == DefKind::Post);
        let from: Vec<_> = posts.map(|e| (e.layer, e.def.clone())).collect();
        if self.from.as_ref() != Some(&from) {
            self.choices = self.load(library, &from);
            self.from = Some(from);
        }
        &self.choices
    }

    /// How many posts of the libraries given have been loaded, in all.
    pub fn loaded(&self) -> usize {
        self.loaded
    }

    fn load(&mut self, library: &Library, from: &[(LayerKind, Arc<Def>)]) -> Vec<PostChoice> {
        let (built_in, own): (Vec<_>, Vec<_>) =
            from.iter().partition(|(l, _)| *l == LayerKind::BuiltIn);
        let as_shipped = built_in.iter().all(|(_, d)| d.changed.is_none());
        let (built_in, own) = if as_shipped {
            (built_in, own)
        } else {
            (Vec::new(), from.iter().collect())
        };
        let built_in: BTreeSet<&str> = built_in.iter().map(|(_, d)| d.id.as_str()).collect();
        let own: BTreeSet<&str> = own.iter().map(|(_, d)| d.id.as_str()).collect();
        let kept = choices()
            .iter()
            .filter(|c| built_in.contains(c.id.as_str()));
        let mut list: Vec<PostChoice> = kept.cloned().collect();
        if !own.is_empty() {
            self.loaded += own.len();
            let store = library.mem_store(DefKind::Post);
            list.extend(from_store(&store, own.into_iter()));
        }
        list.sort_by(|a, b| a.id.cmp(&b.id));
        list
    }
}

/// The post `r` of `store` as a choice, or why it does not load as a post
/// (text of the loader's message, with the line where the file says one).
pub fn choice(store: &MemStore, r: &DefRef) -> Result<PostChoice, String> {
    let def = store.lookup(r).map_err(|e| e.to_string())?;
    let major = def.version.major;
    // A statement that cannot be read is no claim.
    let tested = Tested::of(&def).unwrap_or_default();
    let resolved = resolve_post(store, r, None).map_err(|e| e.to_string())?;
    let loaded = Post::load(&resolved).map_err(|e| e.to_string())?;
    let p = loaded.post;
    let rotary = RotaryLetter::ALL.into_iter().filter(|l| p.turns(*l));
    Ok(PostChoice {
        rotary: rotary.collect(),
        untested: !tested.run_on_a_machine(),
        interpreted: tested.interpreted().map(str::to_owned),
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

/// The badge of a post no one has run on a machine, for the lists of posts
/// (#88);
/// `None` for a tested post and for one `posts` does not know.
pub fn badge(posts: &[PostChoice], reference: &str) -> Option<String> {
    find(posts, reference)?
        .untested
        .then(|| tr("post-untested"))
}

/// What the badge means, and the request for a report.
pub fn untested_note(posts: &[PostChoice], reference: &str) -> Option<String> {
    let p = find(posts, reference).filter(|p| p.untested)?;
    Some(match &p.interpreted {
        Some(with) => tr_args("post-interpreted-note", &[("post", &p.id), ("with", with)]),
        None => tr_args("post-untested-note", &[("post", &p.id)]),
    })
}

/// The line the Machines window shows below such a post.
pub fn untested_short(posts: &[PostChoice], reference: &str) -> Option<String> {
    let p = find(posts, reference).filter(|p| p.untested)?;
    let key = match p.interpreted {
        Some(_) => "post-interpreted-short",
        None => "post-untested-short",
    };
    Some(tr_args(key, &[("post", &p.id)]))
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

    /// Every post of `library`, loaded from nothing.
    fn all(library: &Library) -> Vec<PostChoice> {
        let posts = library.entries().iter().filter(|e| e.kind == DefKind::Post);
        let ids: BTreeSet<&str> = posts.map(|e| e.def.id.as_str()).collect();
        from_store(&library.mem_store(DefKind::Post), ids.into_iter())
    }

    /// The built-in library with the project's post `id`, which extends
    /// `fluut/gcode` and writes files of `extension`.
    fn with_post(id: &str, extension: &str) -> Library {
        let mut l = fluut_core::session::builtin_library();
        let text = format!(
            "format = 'fluut.post/1'\nid = '{id}'\nversion = '9.0'\n\
             extends = 'fluut/linuxcnc@1'\n[output]\nextension = '{extension}'\n"
        );
        l.add(DefKind::Post, LayerKind::Project, "own", &text)
            .unwrap();
        l
    }

    #[test]
    fn posts_are_loaded_again_only_when_a_definition_differs() {
        let mut kept = LibraryPosts::default();
        let built_in = fluut_core::session::builtin_library();
        assert_eq!(kept.choices(&built_in), all(&built_in));
        assert_eq!(kept.loaded(), 0);

        // The project's own post is loaded, once however often it is read.
        let own = with_post("test/own", "one");
        assert_eq!(kept.choices(&own), all(&own));
        assert_eq!(kept.choices(&with_post("test/own", "one")), all(&own));
        assert_eq!(kept.loaded(), 1);

        // Its file changed.
        let edited = with_post("test/own", "two");
        assert_eq!(extension_in(kept.choices(&edited), "test/own"), "two");
        assert_eq!(kept.loaded(), 2);
    }

    /// A built-in post whose file the user changed is read from the library,
    /// with those that extend it; one with an error cannot be chosen.
    #[test]
    fn a_changed_built_in_post_is_loaded_again() {
        let (id, text) = BUILTIN_POSTS[0];
        assert_eq!(id, "fluut/gcode");
        let changed = |text: &str, error: Option<&str>| {
            let mut l = fluut_core::session::builtin_library();
            let mut built_in = Library::new();
            for (i, t) in BUILTIN_POSTS.iter().filter(|(i, _)| *i != id) {
                built_in
                    .add(DefKind::Post, LayerKind::BuiltIn, i, t)
                    .unwrap();
            }
            let file = fluut_model::ChangedFile {
                id: id.to_owned(),
                file: "gcode.post.toml".to_owned(),
                text: text.to_owned(),
                newer_original: false,
                error: error.map(str::to_owned),
            };
            let v = fluut_model::Version { major: 1, minor: 0 };
            built_in.add_changed(DefKind::Post, v, file).unwrap();
            l.set_built_in(built_in);
            l
        };
        let mut kept = LibraryPosts::default();
        let mine = text.replacen("\"nc\"", "\"mine\"", 1);
        assert_ne!(mine, text);
        let list = kept.choices(&changed(&mine, None));
        assert_eq!(extension_in(list, "fluut/gcode"), "mine");
        assert_eq!(list.len(), choices().len());
        let list = kept.choices(&changed("", Some("gcode.post.toml:1: what")));
        assert!(!list.iter().any(|p| p.id == "fluut/gcode"));
        let built_in = fluut_core::session::builtin_library();
        assert_eq!(kept.choices(&built_in), choices());
    }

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
