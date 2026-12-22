// SPDX-License-Identifier: MIT OR Apache-2.0

//! Block templates (D10 §3.1) and the compiled post.
//!
//! Each block line is split into literal text, words (`[X]` resolving to a
//! `[words.X]` entry, formatted per §5.3), built-in placeholders (spec 05
//! §5.4.2, formatted by the emitter) and post options (`[option.NAME]`,
//! issue #78). Unknown names are compile errors.

use crate::expr::{self, Expr, Schema, Ty};
use crate::options::{OptionType, OptionValue};
use crate::post::{Block, LoadedPost, Post};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// Built-in placeholders (spec 05 §5.4.2, D10 §5), used when no word of the
/// same name is defined.
pub const PLACEHOLDERS: [&str; 73] = [
    "X",
    "Y",
    "Z",
    "A",
    "B",
    "C",
    "I",
    "J",
    "K",
    "IA",
    "JA",
    "KA",
    "R",
    "F",
    "FP",
    "FC",
    "FI",
    "S",
    "T",
    "TP",
    "N",
    "TOOLNAME",
    "TDIA",
    "SAFEZ",
    "XH",
    "YH",
    "ZH",
    "XMIN",
    "YMIN",
    "ZMIN",
    "XMAX",
    "YMAX",
    "ZMAX",
    "DATE",
    "TIME",
    "TOOLPATH_NAME",
    "FILE_NOTES",
    "Radius",
    "PLANE",
    "MACHINE_NAME",
    "SETUP_NAME",
    "WORK_OFFSET",
    "INDEX_A",
    "INDEX_B",
    "INDEX_C",
    "CLAMP_CODE",
    "UNCLAMP_CODE",
    "POST_ID",
    "FLUUT_VERSION",
    "CYCLE_X",
    "CYCLE_Y",
    "CYCLE_Z",
    "CYCLE_R",
    "CYCLE_Q",
    "CYCLE_P",
    "CYCLE_P_MS",
    "CYCLE_F",
    "CYCLE_GAP",
    "CYCLE_PITCH",
    "CYCLE_RETURN",
    "COMMENT",
    "DWELL",
    "DWELL_MS",
    "PROBE_X",
    "PROBE_Y",
    "PROBE_DEPTH",
    "PROBE_FEED",
    "PLATE_THICKNESS",
    "EXACT_STOP",
    "BLEND_TOLERANCE",
    "LBRACKET",
    "RBRACKET",
    "UNITS",
];

#[derive(Clone, PartialEq, Debug)]
pub enum Tok {
    Lit(String),
    /// Key of a `[words.*]` entry.
    Word(String),
    /// A built-in placeholder name.
    Placeholder(String),
    /// A post option (`[option.NAME]`), by name.
    Option(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct CompiledLine {
    pub id: Option<String>,
    pub toks: Vec<Tok>,
    pub when: Option<Expr>,
    pub layer: Option<String>,
}

impl CompiledLine {
    /// The line writes one of the words or placeholders `names`.
    pub fn writes(&self, names: &[&str]) -> bool {
        self.toks
            .iter()
            .any(|t| matches!(t, Tok::Word(k) | Tok::Placeholder(k) if names.contains(&k.as_str())))
    }
}

#[derive(Clone, PartialEq, Debug, thiserror::Error)]
#[error("blocks.{block} line {line}: {msg}")]
pub struct TemplateError {
    pub block: String,
    /// 1-based line number in the merged block.
    pub line: usize,
    pub msg: String,
}

/// Placeholder name → word key, from each word's `placeholder` (default:
/// its key).
pub fn word_names(post: &Post) -> BTreeMap<String, String> {
    post.words
        .iter()
        .map(|(k, w)| {
            (
                w.placeholder.clone().unwrap_or_else(|| k.clone()),
                k.clone(),
            )
        })
        .collect()
}

/// Splits a template line into tokens. `[NAME]` with `NAME` made of ASCII
/// letters, digits and `_` is a word or placeholder; any other bracket is
/// literal text.
pub fn tokenize(line: &str, words: &BTreeMap<String, String>) -> Result<Vec<Tok>, String> {
    tokenize_with(line, words, &BTreeMap::new())
}

/// As [`tokenize`], with the post's options by type: `[option.NAME]` is an
/// option.
pub fn tokenize_with(
    line: &str,
    words: &BTreeMap<String, String>,
    options: &BTreeMap<String, OptionType>,
) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let (prefix, body) = match after.strip_prefix("option.") {
            Some(b) => ("option.".len(), b),
            None => (0, after),
        };
        let name_len = body
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(body.len());
        if name_len == 0 || !body[name_len..].starts_with(']') {
            lit.push_str(&rest[..=open]);
            rest = after;
            continue;
        }
        let name = &body[..name_len];
        lit.push_str(&rest[..open]);
        if !lit.is_empty() {
            out.push(Tok::Lit(std::mem::take(&mut lit)));
        }
        if prefix > 0 {
            match options.get(name) {
                None => return Err(format!("unknown option `{name}` in `[option.{name}]`")),
                Some(OptionType::Bool) => {
                    return Err(format!(
                        "`[option.{name}]` is a yes/no option: test it in `when` instead"
                    ));
                }
                Some(_) => out.push(Tok::Option(name.to_owned())),
            }
        } else if let Some(key) = words.get(name) {
            out.push(Tok::Word(key.clone()));
        } else if PLACEHOLDERS.contains(&name) {
            out.push(Tok::Placeholder(name.to_owned()));
        } else {
            return Err(format!("unknown placeholder `[{name}]`"));
        }
        rest = &after[prefix + name_len + 1..];
    }
    lit.push_str(rest);
    if !lit.is_empty() {
        out.push(Tok::Lit(lit));
    }
    Ok(out)
}

pub fn compile_block(
    name: &str,
    block: &Block,
    words: &BTreeMap<String, String>,
    schema: &Schema,
) -> Result<Vec<CompiledLine>, TemplateError> {
    compile_block_with(name, block, words, &BTreeMap::new(), schema)
}

/// As [`compile_block`], with the post's options by type.
pub fn compile_block_with(
    name: &str,
    block: &Block,
    words: &BTreeMap<String, String>,
    options: &BTreeMap<String, OptionType>,
    schema: &Schema,
) -> Result<Vec<CompiledLine>, TemplateError> {
    block
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let err = |msg: String| TemplateError {
                block: name.to_owned(),
                line: i + 1,
                msg,
            };
            let when = l
                .when
                .as_deref()
                .map(|w| expr::compile_condition(w, schema).map_err(|e| err(format!("when: {e}"))))
                .transpose()?;
            Ok(CompiledLine {
                id: l.id.clone(),
                toks: tokenize_with(&l.line, words, options).map_err(err)?,
                when,
                layer: l.layer.clone(),
            })
        })
        .collect()
}

/// A post ready for the emitter: typed, validated and with every block
/// compiled.
#[derive(Clone, PartialEq, Debug)]
pub struct CompiledPost {
    pub post: Post,
    pub blocks: BTreeMap<String, Vec<CompiledLine>>,
    /// The value in use of every option.
    pub options: BTreeMap<String, OptionValue>,
    pub warnings: Vec<String>,
}

impl CompiledPost {
    /// The value in use of option `name`, if the post declares it.
    pub fn option(&self, name: &str) -> Option<&OptionValue> {
        self.options.get(name)
    }

    /// Compiles every block; all template errors are reported together.
    pub fn compile(loaded: LoadedPost) -> Result<CompiledPost, Vec<TemplateError>> {
        let types: BTreeMap<String, OptionType> = loaded
            .post
            .options
            .iter()
            .filter_map(|(k, o)| Some((k.clone(), o.ty?)))
            .collect();
        let schema = types.iter().fold(Schema::post(), |s, (k, t)| {
            let ty = match t {
                OptionType::Number => Ty::Num,
                OptionType::Text | OptionType::Choice => Ty::Str,
                OptionType::Bool => Ty::Bool,
            };
            s.with(&format!("option.{k}"), ty)
        });
        let options = loaded
            .post
            .options
            .iter()
            .filter_map(|(k, o)| Some((k.clone(), o.effective()?)))
            .collect();
        let words = word_names(&loaded.post);
        let mut blocks = BTreeMap::new();
        let mut errors = Vec::new();
        let mut warnings = loaded.warnings;
        for (name, b) in &loaded.post.blocks {
            match compile_block_with(name, b, &words, &types, &schema) {
                Ok(lines) => {
                    for (i, l) in lines.iter().enumerate() {
                        for w in l.when.iter().flat_map(|e| &e.warnings) {
                            warnings.push(format!("blocks.{name} line {}: {w}", i + 1));
                        }
                    }
                    blocks.insert(name.clone(), lines);
                }
                Err(e) => errors.push(e),
            }
        }
        if errors.is_empty() {
            Ok(CompiledPost {
                post: loaded.post,
                blocks,
                options,
                warnings,
            })
        } else {
            Err(errors)
        }
    }
}
