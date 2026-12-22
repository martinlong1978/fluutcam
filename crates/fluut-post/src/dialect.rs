// SPDX-License-Identifier: MIT OR Apache-2.0

//! The dialect check (issue #87, D18 gap 15): posting stops on any code,
//! word or form the post's controller does not accept.
//!
//! What the controller accepts comes from the post's declarations, never
//! from a list kept here:
//!
//! - the `[dialect]` section lists the G and M codes and the word letters
//!   that no other section covers (`post::Dialect`);
//! - every other section that declares a controller feature adds the codes
//!   it covers, when it declares the feature: `arcs` G2 and G3,
//!   the `cycle_<kind>` blocks the cycle codes they write, `tool_change.styles` M6,
//!   `machine_moves.g53` G53, `work_offsets`
//!   G54 to G59.3 and G54.1, and so on
//!   ([`governed`]).
//!
//! A later issue that adds a declaration adds its codes to [`governed`] and
//! takes them out of the built-in posts' `[dialect]` lists; a test keeps the
//! two apart, so each code has one declaration.
//!
//! The check reads each output line as the controller would: comments in the
//! forms the post declares (`comments.styles`) are skipped, and the rest must
//! be words, a letter and a number each. It rejects a code or a letter the
//! controller does not accept, a decimal where it needs a whole number, a
//! number with more digits than it reads, and anything that is not a word (a
//! stray bracket, a letter with no number, a comment left open). It also
//! holds the program text form (#84): a comment in a form the post does not
//! declare, a parenthesis nested in a comment where the controller does not
//! nest them, a character the controller does not read
//! (`output.characters`) and a line longer than `output.max_line_length`.
//!
//! Three keys of `[dialect]` describe controllers that do not read a line as
//! RS-274/NGC words (#39): text in double quotes as the value of a word
//! (`quoted_strings`), a message after a code (`message_codes`), and one
//! code in each line (`one_code_per_line`).

use crate::capability::Capability;
use crate::options::OptionType;
use crate::post::{
    Characters, CommentStyle, Comments, CycleName, CycleReturn, Dialect, G28Meaning, G30Meaning,
    LengthMethod, O_NUMBER, PATH_CODES, Post, TapFeed, Units,
};
use crate::template::{Tok, tokenize_with, word_names};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[cfg(test)]
mod tests;

/// Something a declaration other than `[dialect]` covers.
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Item {
    /// A G code, normalised (`G0`, `G38.2`).
    G(String),
    /// An M code, normalised.
    M(String),
    /// A word letter.
    Letter(char),
    /// A line of `%` alone.
    Percent,
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Item::G(c) | Item::M(c) => f.write_str(c),
            Item::Letter(c) => write!(f, "{c}"),
            Item::Percent => f.write_str("%"),
        }
    }
}

/// A code, word or form a declaration covers, and whether this post's
/// declaration says the controller has it.
#[derive(Clone, PartialEq, Debug)]
pub struct Governed {
    pub item: Item,
    pub capability: Capability,
    /// The declaration, as a post key (one of the capability's
    /// `declared_by` keys).
    pub by: &'static str,
    pub accepted: bool,
}

/// What each declaration says about the codes it covers, for `post`.
pub fn governed(post: &Post) -> Vec<Governed> {
    let mut out = Vec::new();
    let mut add = |item: Item, capability: Capability, by: &'static str, accepted: bool| {
        out.push(Governed {
            item,
            capability,
            by,
            accepted,
        });
    };
    let g = |c: &str| Item::G(c.to_owned());
    let m = |c: &str| Item::M(c.to_owned());
    let arcs = post.arcs.enabled || post.helix.enabled;
    for c in ["G2", "G3"] {
        add(g(c), Capability::Arcs, "arcs.enabled", arcs);
    }
    // Canned cycles (#86): a cycle code is accepted where a cycle block
    // writes it, whichever the kind: controllers do not agree on the code.
    let written = cycle_codes(post);
    for (code, kind, by) in CYCLE_CODES {
        let cap = if kind == CycleName::Tap {
            Capability::Tapping
        } else {
            Capability::Cycles
        };
        add(g(code), cap, by, written.contains(code));
    }
    let any = CycleName::ALL.iter().any(|c| post.declares_cycle(*c));
    let returns = post.cycle_returns();
    for r in CycleReturn::ALL {
        add(
            g(r.code()),
            Capability::Cycles,
            "options.cycle_return",
            any && returns.contains(&r),
        );
    }
    add(
        g("G95"),
        Capability::Tapping,
        "cycles.tap_feed",
        post.declares_cycle(CycleName::Tap) && post.cycles.tap_feed == TapFeed::PerRevolution,
    );
    for (c, block) in [
        ("G41", "blocks.cutter_comp_left"),
        ("G42", "blocks.cutter_comp_right"),
    ] {
        let name = block.trim_start_matches("blocks.");
        add(
            g(c),
            Capability::CutterComp,
            block,
            post.declares_block(name),
        );
    }
    let method = post.tool_length.method;
    add(
        g("G43"),
        Capability::ToolLength,
        "tool_length.method",
        method == LengthMethod::G43H,
    );
    add(
        g("G43.1"),
        Capability::ToolLength,
        "tool_length.method",
        method == LengthMethod::G431,
    );
    add(
        g("G53"),
        Capability::MachineMoves,
        "machine_moves.g53",
        post.machine_moves.g53,
    );
    add(
        g("G28"),
        Capability::Park,
        "park.g28",
        post.park.g28 != G28Meaning::None,
    );
    add(
        g("G30"),
        Capability::Park,
        "park.g30",
        post.park.g30 == G30Meaning::Stored,
    );
    add(
        g("G38.2"),
        Capability::Probe,
        "probe.g38_2",
        post.probe.g38_2,
    );
    add(
        g("G93"),
        Capability::RotaryFeed,
        "feed.rotary_method",
        post.inverse_time(),
    );
    add(
        m("M6"),
        Capability::ToolChange,
        "tool_change.styles",
        post.tool_change.styles.iter().any(|s| s.is_m6()) && writes_m6(post),
    );
    // Work offsets (#82): the codes RS-274/NGC and its extensions use for
    // them, accepted where the post offers them, and any other G code its
    // offsets write. The letter of a numbered form (`P`, `E`) is a word
    // like any other, listed in `dialect.words`.
    let offsets = post.work_offsets.g_codes();
    for c in [
        "G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3", "G54.1",
    ] {
        add(
            g(c),
            Capability::WorkOffsets,
            "work_offsets.codes",
            offsets.iter().any(|w| w == c),
        );
    }
    for c in &offsets {
        add(g(c), Capability::WorkOffsets, "work_offsets.codes", true);
    }
    // The unit word (#88): only the post's own, since a program that sets
    // the other one is 25.4 times too large or too small.
    for u in [Units::Mm, Units::Inch] {
        add(
            g(u.code()),
            Capability::Units,
            "output.units",
            post.output.units == u,
        );
    }
    // Path control (#85).
    for c in PATH_CODES {
        add(
            g(c),
            Capability::PathControl,
            "path_control.codes",
            post.path_control.has(c),
        );
    }
    add(
        Item::Letter('O'),
        Capability::ProgramForm,
        "options.o_number",
        post.options.contains_key(O_NUMBER),
    );
    add(
        Item::Percent,
        Capability::ProgramForm,
        "program.percent",
        post.program.percent,
    );
    out
}

/// The codes controllers use for the canned cycles (#86, D18), the kind
/// each is for, and that kind's block.
const CYCLE_CODES: [(&str, CycleName, &str); 11] = [
    ("G81", CycleName::Drill, "blocks.cycle_drill"),
    ("G82", CycleName::Spot, "blocks.cycle_spot"),
    ("G83", CycleName::Peck, "blocks.cycle_peck"),
    ("G73", CycleName::ChipBreak, "blocks.cycle_chip_break"),
    ("G84", CycleName::Tap, "blocks.cycle_tap"),
    ("G84.2", CycleName::Tap, "blocks.cycle_tap"),
    ("G84.3", CycleName::Tap, "blocks.cycle_tap"),
    ("G74", CycleName::Tap, "blocks.cycle_tap"),
    ("G33.1", CycleName::Tap, "blocks.cycle_tap"),
    ("G85", CycleName::Ream, "blocks.cycle_ream"),
    ("G86", CycleName::Bore, "blocks.cycle_bore"),
];

/// The post's tool change writes M6. RepRapFirmware changes a tool with T
/// alone, and its M6 is not a code (#39).
fn writes_m6(post: &Post) -> bool {
    post.blocks.get("tool_change").is_some_and(|b| {
        b.lines
            .iter()
            .any(|l| codes_of('M', &l.line).iter().any(|c| c == "M6"))
    })
}

/// The codes the post's cycle blocks write.
fn cycle_codes(post: &Post) -> BTreeSet<String> {
    CycleName::ALL
        .iter()
        .filter_map(|c| post.blocks.get(c.block()))
        .flat_map(|b| &b.lines)
        .flat_map(|l| codes_in(&l.line))
        .collect()
}

/// The G codes a template line writes itself, normalised: not those in its
/// comments in parentheses, nor what its placeholders give.
pub(crate) fn codes_in(line: &str) -> Vec<String> {
    codes_of('G', line)
}

/// As [`codes_in`], for the codes of `letter`.
fn codes_of(letter: char, line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(i) = rest.find([letter, letter.to_ascii_lowercase(), '(', '[']) {
        let after = &rest[i + 1..];
        let close = match rest.as_bytes()[i] {
            b'(' => Some(')'),
            b'[' => Some(']'),
            _ => None,
        };
        if let Some(c) = close {
            rest = after.find(c).map_or("", |e| &after[e + 1..]);
            continue;
        }
        let n = after
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(after.len());
        out.extend(normalise_code(&rest[i..=i + n]));
        rest = &after[n..];
    }
    out
}

/// `G00` → `G0`, `g38.20` → `G38.2`; `None` when `s` is not a letter and
/// an unsigned number. The decimal separator may be `.` or `,`.
pub fn normalise_code(s: &str) -> Option<String> {
    let mut chars = s.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    if !letter.is_ascii_alphabetic() {
        return None;
    }
    let num: String = chars.collect();
    let (int, frac) = match num.find(['.', ',']) {
        Some(i) => (&num[..i], &num[i + 1..]),
        None => (num.as_str(), ""),
    };
    if int.is_empty() && frac.is_empty()
        || !int.chars().chain(frac.chars()).all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let int = int.trim_start_matches('0');
    let int = if int.is_empty() { "0" } else { int };
    let frac = frac.trim_end_matches('0');
    Some(if frac.is_empty() {
        format!("{letter}{int}")
    } else {
        format!("{letter}{int}.{frac}")
    })
}

/// The axis letters a post can list in `dialect.axes` (#88).
const AXES: [char; 6] = ['X', 'Y', 'Z', 'A', 'B', 'C'];

/// What is wrong with a `[dialect]` declaration.
pub fn declaration_errors(d: &Dialect) -> Vec<String> {
    let mut e = Vec::new();
    for (key, letter, list) in [("g_codes", 'G', &d.g_codes), ("m_codes", 'M', &d.m_codes)] {
        for c in list {
            let ok =
                normalise_code(c).is_some_and(|n| n.starts_with(letter) && c.starts_with([letter]));
            if !ok {
                e.push(format!(
                    "dialect.{key}: `{c}` is not a code: write it as `{letter}` and a number, \
                     such as `{letter}1`"
                ));
            } else if normalise_code(c).is_some_and(|n| n == "G20" || n == "G21") {
                e.push(format!(
                    "dialect.{key}: `{c}` is not listed: output.units says which unit word the \
                     program has, and [UNITS] writes it"
                ));
            }
        }
    }
    for c in &d.message_codes {
        let listed = normalise_code(c).is_some_and(|n| {
            n.starts_with('M')
                && d.m_codes
                    .iter()
                    .any(|m| normalise_code(m) == Some(n.clone()))
        });
        if !listed {
            e.push(format!(
                "dialect.message_codes: `{c}` is not one of dialect.m_codes"
            ));
        }
    }
    let axis = |a: &String| a.len() == 1 && a.starts_with(AXES);
    for a in d.axes.iter().filter(|a| !axis(a)) {
        e.push(format!(
            "dialect.axes: `{a}` is not an axis posts write: they are X, Y, Z, A, B and C"
        ));
    }
    let missing: Vec<&str> = ["X", "Y", "Z"]
        .into_iter()
        .filter(|l| !d.axes.iter().any(|a| a == l))
        .collect();
    if !missing.is_empty() {
        e.push(format!(
            "dialect.axes does not list {}: give the axes the controller has, such as \
             [\"X\", \"Y\", \"Z\"]",
            missing.join(", ")
        ));
    }
    if !(d.max_angle.is_finite() && d.max_angle >= 0.0) {
        e.push("dialect.max_angle must be 0 (no limit) or more, in degrees".to_owned());
    }
    if d.tool_numbers.is_some_and(|[first, last]| first > last) {
        e.push("dialect.tool_numbers must be the first and the last number".to_owned());
    }
    for (key, list) in [("words", &d.words), ("integer_words", &d.integer_words)] {
        for w in list {
            let mut cs = w.chars();
            let ok = matches!((cs.next(), cs.next()), (Some(c), None) if c.is_ascii_uppercase());
            if !ok {
                e.push(format!(
                    "dialect.{key}: `{w}` is not a word letter: write one capital letter, \
                     such as `X`"
                ));
            } else if key == "words" && w.starts_with(AXES) {
                e.push(format!(
                    "dialect.words: `{w}` is an axis: list it in dialect.axes"
                ));
            } else if key == "words" && (w == "G" || w == "M") {
                e.push(format!(
                    "dialect.words: `{w}` is not listed: G and M codes go in \
                     dialect.{}_codes",
                    w.to_ascii_lowercase()
                ));
            }
        }
    }
    e
}

/// Why a line cannot be posted: the code, word or text at fault and the
/// reason, which names it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fault {
    pub code: String,
    pub why: String,
}

/// The dialect check of one post.
#[derive(Clone, Debug)]
pub struct Checker {
    g: BTreeSet<String>,
    m: BTreeSet<String>,
    letters: BTreeSet<char>,
    integer: BTreeSet<char>,
    max_digits: u32,
    max_angle: f64,
    tool_numbers: Option<[u32; 2]>,
    percent: bool,
    quoted_strings: bool,
    /// The codes with a message after them, normalised.
    messages: BTreeSet<String>,
    one_code_per_line: bool,
    /// `G28 X Y`: G28 homes the axes named with no number (RepRapFirmware
    /// and Marlin), as the engine writes it for `park.g28 = "homing"`.
    bare_axes_on_g28: bool,
    /// Governed items the post does not declare, with their declaration.
    refused: BTreeMap<Item, &'static str>,
    comments: Comments,
    characters: Characters,
    /// The longest line, in characters; 0 for no limit.
    max_line_length: usize,
    decimal: char,
}

impl Checker {
    /// The check for `post`, from its `[dialect]` and its other
    /// declarations. A post without `[dialect]` accepts only what the other
    /// declarations cover (it does not load: `Post::validate`).
    pub fn new(post: &Post) -> Checker {
        let d = post.dialect.clone().unwrap_or_default();
        let codes = |list: &[String]| -> BTreeSet<String> {
            list.iter().filter_map(|c| normalise_code(c)).collect()
        };
        let letters = |list: &[String]| -> BTreeSet<char> {
            list.iter().filter_map(|w| w.chars().next()).collect()
        };
        let mut c = Checker {
            g: codes(&d.g_codes),
            m: codes(&d.m_codes),
            letters: letters(&d.words)
                .union(&letters(&d.axes))
                .copied()
                .collect(),
            integer: letters(&d.integer_words),
            max_digits: d.max_digits,
            max_angle: d.max_angle,
            tool_numbers: d.tool_numbers,
            percent: d.percent,
            quoted_strings: d.quoted_strings,
            messages: codes(&d.message_codes),
            one_code_per_line: d.one_code_per_line,
            bare_axes_on_g28: post.park.g28 == G28Meaning::Homing,
            refused: BTreeMap::new(),
            comments: post.comments.clone(),
            characters: post.output.characters,
            max_line_length: post.output.max_line_length,
            decimal: post.output.decimal_char.chars().next().unwrap_or('.'),
        };
        // The engine goes back to G94 after a rotary cut, which an imported
        // post may not list (#116).
        if post.inverse_time() {
            c.g.insert("G94".to_owned());
        }
        for gv in governed(post) {
            let listed = match &gv.item {
                Item::G(x) => c.g.contains(x),
                Item::M(x) => c.m.contains(x),
                Item::Letter(l) => c.letters.contains(l),
                Item::Percent => c.percent,
            };
            if listed {
                continue;
            }
            if gv.accepted {
                match gv.item {
                    Item::G(x) => {
                        c.g.insert(x);
                    }
                    Item::M(x) => {
                        c.m.insert(x);
                    }
                    Item::Letter(l) => {
                        c.letters.insert(l);
                    }
                    Item::Percent => c.percent = true,
                }
            } else {
                c.refused.entry(gv.item).or_insert(gv.by);
            }
        }
        // An item two declarations cover is refused only when neither
        // accepts it.
        let (g, m, letters, percent) = (&c.g, &c.m, &c.letters, c.percent);
        c.refused.retain(|item, _| match item {
            Item::G(x) => !g.contains(x),
            Item::M(x) => !m.contains(x),
            Item::Letter(l) => !letters.contains(l),
            Item::Percent => !percent,
        });
        c
    }

    /// Checks one output line.
    pub fn line(&self, text: &str) -> Result<(), Fault> {
        if let Some(c) = text.chars().find(|c| !self.characters.allows(*c)) {
            let what = if c.is_control() {
                format!("the control character U+{:04X}", u32::from(c))
            } else {
                format!("the character `{c}`")
            };
            return Err(Fault {
                code: c.to_string(),
                why: format!(
                    "{what} is not one the controller reads (output.characters = \"{}\"): \
                     rename what holds it, or give it a replacement in \
                     output.substitute_values",
                    self.characters.as_str()
                ),
            });
        }
        self.form(text)?;
        if self.max_line_length > 0 && text.chars().count() > self.max_line_length {
            return Err(Fault {
                code: text.to_owned(),
                why: format!(
                    "a line is longer than the {} characters the controller reads \
                     (output.max_line_length), with its comments shortened or left out",
                    self.max_line_length
                ),
            });
        }
        Ok(())
    }

    /// The codes, words and comment forms of a line.
    fn form(&self, text: &str) -> Result<(), Fault> {
        if text.trim() == "%" {
            return if self.percent {
                Ok(())
            } else {
                Err(Fault {
                    code: "%".into(),
                    why: self.not_declared(&Item::Percent, "a line of `%` alone"),
                })
            };
        }
        if let Some((code, message)) = self.message(text) {
            self.word(&code, false)?;
            return self.message_text(message);
        }
        let words = self.words(text, true)?;
        if self.one_code_per_line {
            let codes: Vec<&Word> = words
                .iter()
                .filter(|w| matches!(w.letter, 'G' | 'M'))
                .collect();
            let g53 = codes.first().is_some_and(|w| w.code == "G53");
            let moves = |w: &Word| matches!(normalise_code(&w.code).as_deref(), Some("G0" | "G1"));
            let second = if g53 && codes.get(1).is_some_and(|w| moves(w)) {
                codes.get(2)
            } else {
                codes.get(1)
            };
            if let Some(w) = second {
                return Err(Fault {
                    code: w.text.clone(),
                    why: "the controller reads one code in a line and takes the rest as its \
                          parameters (dialect.one_code_per_line): put each code in its own line"
                        .to_owned(),
                });
            }
        }
        let homing = self.bare_axes_on_g28
            && words
                .iter()
                .any(|w| w.letter == 'G' && normalise_code(&w.code).as_deref() == Some("G28"));
        for w in &words {
            self.word(w, homing)?;
        }
        Ok(())
    }

    /// The code and the message of a line that is a code of
    /// `dialect.message_codes` with text after it. A line whose code has
    /// words or nothing after it is read as words.
    fn message<'t>(&self, text: &'t str) -> Option<(Word, &'t str)> {
        if self.messages.is_empty() {
            return None;
        }
        let line = text.trim_start();
        let end = line
            .char_indices()
            .skip(1)
            .find(|(_, c)| !c.is_ascii_digit())
            .map_or(line.len(), |(i, _)| i);
        let code = normalise_code(&line[..end]).filter(|c| self.messages.contains(c))?;
        // A semicolon ends the message: the controller drops the comment.
        let rest = match line[end..].find(';') {
            Some(i) if self.comments.styles.contains(&CommentStyle::Semicolon) => {
                &line[end..end + i]
            }
            _ => &line[end..],
        };
        let message = rest.trim();
        let mut cs = message.chars();
        let letter = cs.next()?;
        if !letter.is_ascii_alphabetic() || self.number_len(cs.as_str().trim_start()) > 0 {
            return None;
        }
        let word = Word {
            end,
            joined: false,
            string: false,
            letter: 'M',
            text: line[..end].to_owned(),
            number: code[1..].to_owned(),
            code,
        };
        Some((word, message))
    }

    /// A message to the operator: it may hold no word the controller knows,
    /// since it looks for them there too.
    fn message_text(&self, message: &str) -> Result<(), Fault> {
        for (i, c) in message.char_indices() {
            if !self.letters.contains(&c) {
                continue;
            }
            let after = &message[i + 1..];
            let gap = after.len() - after.trim_start().len();
            let len = self.number_len(&after[gap..]);
            if len > 0 {
                let word = &message[i..=i + gap + len];
                return Err(Fault {
                    code: word.to_owned(),
                    why: format!(
                        "the message holds `{word}`, which the controller reads as a word of \
                         the code, not as text (dialect.message_codes): leave the number out, \
                         or put the text in a comment"
                    ),
                });
            }
        }
        Ok(())
    }

    /// Splits a line into words, skipping comments and blanks. Not
    /// `strict`, it skips what is not a word and stops at a comment left
    /// open.
    fn words(&self, text: &str, strict: bool) -> Result<Vec<Word>, Fault> {
        let mut out = Vec::new();
        let mut rest = text;
        let first = text.len() - text.trim_start().len();
        while let Some(c) = rest.chars().next() {
            if c.is_whitespace() {
                rest = &rest[c.len_utf8()..];
                continue;
            }
            let at_start = text.len() - rest.len() == first;
            match self.comment(rest, c, at_start, strict)? {
                Comment::None => {}
                Comment::ToEnd => break,
                Comment::Closed(len) => {
                    rest = &rest[len..];
                    continue;
                }
            }
            if !c.is_ascii_alphabetic() && !strict {
                rest = &rest[c.len_utf8()..];
                continue;
            }
            if !c.is_ascii_alphabetic() {
                let what = if c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | ',') {
                    "a number stands without a word letter".to_owned()
                } else {
                    format!("the character `{c}` is not part of a word or a comment")
                };
                return Err(Fault {
                    code: c.to_string(),
                    why: what,
                });
            }
            // Blanks may stand between a letter and its number (`H 1`), as
            // the controllers that document it allow.
            let after = &rest[1..];
            let letter = c.to_ascii_uppercase();
            if self.quoted_strings && strict && after.starts_with('"') {
                let Some(len) = quoted_len(after) else {
                    return Err(Fault {
                        code: rest.to_owned(),
                        why: "text in quotes is not closed with `\"`".to_owned(),
                    });
                };
                out.push(Word {
                    end: text.len() - rest.len() + 1 + len,
                    joined: false,
                    string: true,
                    letter,
                    text: rest[..=len].to_owned(),
                    code: letter.to_string(),
                    number: String::new(),
                });
                rest = &after[len..];
                continue;
            }
            let gap = after.len() - after.trim_start().len();
            let len = self.number_len(&after[gap..]);
            let gap = if len == 0 { 0 } else { gap };
            let number = after[gap..gap + len].to_owned();
            let joined = out
                .last()
                .is_some_and(|p: &Word| p.number.is_empty() && p.end == text.len() - rest.len());
            out.push(Word {
                end: text.len() - rest.len() + 1 + gap + len,
                joined,
                string: false,
                letter,
                text: rest[..1 + gap + len].to_owned(),
                code: format!("{letter}{number}"),
                number,
            });
            rest = &after[gap + len..];
        }
        Ok(out)
    }

    /// Whether `rest`, which starts with `c`, starts a comment in a form the
    /// post declares. Strict, a comment form the post does not declare, a
    /// parenthesis nested where the controller does not nest them and a
    /// comment left open are faults; not strict, they are not comments.
    fn comment(&self, rest: &str, c: char, at_start: bool, strict: bool) -> Result<Comment, Fault> {
        let style = match c {
            '(' => CommentStyle::Parentheses,
            ';' => CommentStyle::Semicolon,
            '\'' => CommentStyle::Apostrophe,
            ':' if at_start => CommentStyle::ColonLine,
            _ => return Ok(Comment::None),
        };
        if !self.comments.styles.contains(&style) {
            if !strict {
                return Ok(Comment::None);
            }
            let form = match style {
                CommentStyle::Parentheses => "in parentheses",
                CommentStyle::Semicolon => "after a semicolon",
                CommentStyle::ColonLine => "on a line that starts with a colon",
                CommentStyle::Apostrophe => "after an apostrophe",
            };
            return Err(Fault {
                code: c.to_string(),
                why: format!(
                    "the controller does not take comments {form}: comments.styles does not \
                     list \"{}\"",
                    style.as_str()
                ),
            });
        }
        if style.close().is_none() {
            return Ok(Comment::ToEnd);
        }
        let mut depth = 1;
        for (i, ch) in rest.char_indices().skip(1) {
            match ch {
                '(' if self.comments.nesting => depth += 1,
                '(' if strict => {
                    return Err(Fault {
                        code: rest.to_owned(),
                        why: "a comment holds a parenthesis: the controller does not nest \
                              comments (comments.nesting = false)"
                            .to_owned(),
                    });
                }
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(Comment::Closed(i + 1));
                    }
                }
                _ => {}
            }
        }
        if strict {
            Err(Fault {
                code: rest.to_owned(),
                why: "a comment is not closed with `)`".to_owned(),
            })
        } else {
            Ok(Comment::ToEnd)
        }
    }

    /// The length of the number at the start of `s`: a sign, digits and one
    /// decimal separator.
    fn number_len(&self, s: &str) -> usize {
        let mut n = 0;
        let mut point = false;
        for (i, c) in s.char_indices() {
            let ok = c.is_ascii_digit()
                || (i == 0 && matches!(c, '+' | '-'))
                || (!point && (c == '.' || c == self.decimal) && {
                    point = true;
                    true
                });
            if !ok {
                break;
            }
            n = i + c.len_utf8();
        }
        n
    }

    fn word(&self, w: &Word, homing: bool) -> Result<(), Fault> {
        let fault = |why: String| {
            Err(Fault {
                code: w.text.clone(),
                why,
            })
        };
        let digits = w.number.chars().filter(char::is_ascii_digit).count();
        if digits == 0 && !(w.string && !matches!(w.letter, 'G' | 'M')) {
            if homing && AXES.contains(&w.letter) {
                return Ok(());
            }
            return fault(format!("the word `{}` has no number", w.text));
        }
        match w.letter {
            'G' | 'M' => {
                let code = normalise_code(&w.code);
                let (set, key) = if w.letter == 'G' {
                    (&self.g, "g_codes")
                } else {
                    (&self.m, "m_codes")
                };
                match code {
                    Some(c) if set.contains(&c) => {}
                    Some(c) => {
                        let item = if w.letter == 'G' {
                            Item::G(c.clone())
                        } else {
                            Item::M(c.clone())
                        };
                        return fault(match self.refused.get(&item) {
                            Some(_) => self.not_declared(&item, &c),
                            None => format!(
                                "the controller does not accept {c}: it is not in the \
                                 post's dialect.{key}"
                            ),
                        });
                    }
                    None => {
                        return fault(format!("`{}` is not a {} code", w.text, w.letter));
                    }
                }
            }
            l => {
                if !self.letters.contains(&l) {
                    let item = Item::Letter(l);
                    return fault(if self.refused.contains_key(&item) {
                        self.not_declared(&item, &l.to_string())
                    } else if AXES.contains(&l) {
                        format!(
                            "the controller has no {l} axis: {l} is not in the post's \
                             dialect.axes"
                        )
                    } else if matches!(l, 'U' | 'V' | 'W') {
                        format!("the controller has no {l} axis: {l} is not in dialect.words")
                    } else {
                        format!(
                            "the controller does not accept the word {l}: it is not in the \
                             post's dialect.words"
                        )
                    });
                }
            }
        }
        if self.integer.contains(&w.letter) && w.number.contains(['.', self.decimal]) {
            return fault(format!("{} needs a whole number", w.letter));
        }
        if self.max_digits > 0 && digits > self.max_digits as usize {
            return fault(format!(
                "a number has more than {} digits, the most the controller reads \
                 (dialect.max_digits)",
                self.max_digits
            ));
        }
        if let Some([first, last]) = self.tool_numbers
            && w.letter == 'T'
            && w.number
                .parse::<u32>()
                .is_ok_and(|t| !(first..=last).contains(&t))
        {
            return fault(format!(
                "the controller's tools for the spindle are T{first} to T{last} \
                 (dialect.tool_numbers): give the tool another number"
            ));
        }
        if self.max_angle > 0.0 && matches!(w.letter, 'A' | 'B' | 'C') {
            let number = w.number.replace(self.decimal, ".");
            if number
                .parse::<f64>()
                .is_ok_and(|a| a.abs() > self.max_angle)
            {
                return fault(format!(
                    "{} turns beyond {} degrees, the most the controller is known to read \
                     (dialect.max_angle)",
                    w.letter, self.max_angle
                ));
            }
        }
        Ok(())
    }

    /// The reason for an item whose declaration this post does not make.
    fn not_declared(&self, item: &Item, what: &str) -> String {
        let by = self.refused.get(item).copied().unwrap_or("dialect");
        if by == "output.units" {
            let (other, own) = if what == Units::Inch.code() {
                ("inches", "mm")
            } else {
                ("mm", "inches")
            };
            return format!(
                "{what} sets the controller to {other}, but the post writes {own} \
                 (output.units): every move would have the wrong size"
            );
        }
        let how = match by {
            "arcs.enabled" => "arcs (arcs.enabled or helix.enabled)",
            "options.cycle_return" => {
                "that return plane of canned cycles (the cycle blocks and options.cycle_return)"
            }
            "cycles.tap_feed" => {
                "tapping in feed per revolution (blocks.cycle_tap and cycles.tap_feed)"
            }
            b if b.starts_with("blocks.cycle_") => {
                return format!(
                    "the post does not declare that canned cycle (no {b} block writes it), so \
                     the controller does not accept {what}"
                );
            }
            "blocks.cutter_comp_left" | "blocks.cutter_comp_right" => {
                "cutter compensation (the cutter_comp blocks)"
            }
            "tool_length.method" => "that tool length offset (tool_length.method)",
            "machine_moves.g53" => "machine-coordinate moves (machine_moves.g53)",
            "park.g28" | "park.g30" => "that park (park.g28, park.g30)",
            "probe.g38_2" => "a probing cycle (probe.g38_2)",
            "feed.rotary_method" => "inverse time feed (feed.rotary_method)",
            "tool_change.styles" => "an M6 tool change (tool_change.styles)",
            "path_control.codes" => "that path control (path_control.codes)",
            "options.o_number" => "a program number (options.o_number)",
            "program.percent" => "`%` lines (program.percent or dialect.percent)",
            "work_offsets.codes" | "work_offsets.numbered" => "that work offset (work_offsets)",
            _ => "it",
        };
        format!("the post does not declare {how}, so the controller does not accept {what}")
    }
}

/// What starts at a point of a line.
enum Comment {
    /// Not a comment.
    None,
    /// A comment to the end of the line.
    ToEnd,
    /// A comment of this many bytes.
    Closed(usize),
}

/// The bytes of the text in double quotes at the start of `s`, with its
/// quotes; a quote written twice is part of the text.
fn quoted_len(s: &str) -> Option<usize> {
    let mut i = 1;
    loop {
        i += s[i..].find('"')? + 1;
        if !s[i..].starts_with('"') {
            return Some(i);
        }
        i += 1;
    }
}

/// One word of a line: its letter (upper case), the text as written, the
/// letter and number without blanks, and the number.
struct Word {
    /// Where the word ends in the line, in bytes.
    end: usize,
    /// It follows a letter with no number and no blank (`RPM18000`): part
    /// of a text word, not a code.
    joined: bool,
    /// Its value is text in double quotes, not a number.
    string: bool,
    letter: char,
    text: String,
    code: String,
    number: String,
}

/// One block line written with sample values (see [`sample`]).
struct SampleLine<'a> {
    block: &'a str,
    template: &'a str,
    text: String,
    /// Where a value makes a code's number (`M[S]`): the byte offset of the
    /// value in `text`, and the code letter.
    value_codes: Vec<(usize, char)>,
}

/// Every block line of `post`, written with sample values.
fn sample_lines(post: &Post) -> Vec<SampleLine<'_>> {
    let names = word_names(post);
    let options: BTreeMap<String, OptionType> = post
        .options
        .iter()
        .filter_map(|(k, o)| o.ty.map(|t| (k.clone(), t)))
        .collect();
    let mut out = Vec::new();
    for (block, b) in &post.blocks {
        for l in &b.lines {
            let Ok(toks) = tokenize_with(&l.line, &names, &options) else {
                continue;
            };
            let mut text = String::new();
            let mut value_codes = Vec::new();
            for t in toks {
                let value = match t {
                    Tok::Lit(s) => {
                        text.push_str(&s);
                        continue;
                    }
                    Tok::Word(k) => {
                        text.push_str(post.words.get(&k).map_or("", |w| w.prefix.as_str()));
                        "1"
                    }
                    Tok::Placeholder(p) if p == "UNITS" => post.output.units.code(),
                    Tok::Placeholder(p) => sample(&p),
                    Tok::Option(_) => continue,
                };
                if !value.is_empty()
                    && let Some(letter) = code_letter_before(&text)
                {
                    value_codes.push((text.len(), letter));
                }
                text.push_str(value);
            }
            out.push(SampleLine {
                block,
                template: &l.line,
                text,
                value_codes,
            });
        }
    }
    out
}

/// The `[dialect]` a post's own templates make: every G and M code and word
/// letter its block lines write, with `%` where a line writes it. A code
/// whose number a value makes (`M[S]`) is not listed, nor is text that does
/// not read as words: [`template_faults`] names those lines. No letter is
/// held to whole numbers: the source's number formats are the
/// controller's. The post importer declares an imported post's dialect with
/// it: an imported post accepts what its source writes.
pub fn of_templates(post: &Post) -> Dialect {
    let mut scan = Checker::new(&Post {
        dialect: None,
        ..Post::default()
    });
    scan.comments = post.comments.clone();
    scan.decimal = post.output.decimal_char.chars().next().unwrap_or('.');
    let (mut g, mut m, mut letters) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut percent = false;
    for l in sample_lines(post) {
        if l.text.trim() == "%" {
            percent = true;
            continue;
        }
        if let Ok(ws) = scan.words(&l.text, false) {
            let ws: Vec<Word> = ws
                .into_iter()
                .filter(|w| {
                    let start = w.end - w.text.len();
                    !l.value_codes
                        .iter()
                        .any(|(at, _)| start < *at && *at <= w.end)
                })
                .collect();
            collect(&ws, &mut g, &mut m, &mut letters);
        }
    }
    // Every program moves X, Y and Z; a rotary axis is one the post writes.
    let axes = AXES
        .into_iter()
        .filter(|a| matches!(a, 'X' | 'Y' | 'Z') || letters.contains(a));
    Dialect {
        // The unit word is `output.units`' to accept: the source's own line
        // is refused when it sets the other unit.
        g_codes: by_number(g)
            .into_iter()
            .filter(|c| c != "G20" && c != "G21")
            .collect(),
        m_codes: by_number(m),
        axes: axes.map(String::from).collect(),
        words: letters
            .iter()
            .filter(|l| !AXES.contains(l))
            .map(|l| String::from(*l))
            .collect(),
        integer_words: Vec::new(),
        max_digits: 0,
        max_angle: 0.0,
        tool_numbers: None,
        percent,
        ..Dialect::default()
    }
}

/// A block line the post's own check refuses whatever the values: text that
/// does not read as words, or a code whose number a value makes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TemplateFault {
    /// The block, such as `header`.
    pub block: String,
    /// The line as the post writes it, with its placeholders.
    pub line: String,
    pub why: String,
}

/// The block lines of `post` that its dialect check refuses, read with
/// sample values. The post importer warns of them: posting with such a post
/// stops at the line.
pub fn template_faults(post: &Post) -> Vec<TemplateFault> {
    let check = Checker::new(post);
    let mut out = Vec::new();
    for l in sample_lines(post) {
        let why = if let Some((_, letter)) = l.value_codes.first() {
            format!(
                "a value makes the number of the {letter} code, so the post's dialect cannot list it"
            )
        } else {
            match check.line(&l.text) {
                Ok(()) => continue,
                Err(f) => f.why,
            }
        };
        out.push(TemplateFault {
            block: l.block.to_owned(),
            line: l.template.to_owned(),
            why,
        });
    }
    out
}

/// The code letter `text` ends with, perhaps with digits after it, so the
/// value written next makes the code's number (`M[S]`, a `G0` prefix).
fn code_letter_before(text: &str) -> Option<char> {
    let t = text.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ' || c == '.');
    let letter = t.chars().last()?.to_ascii_uppercase();
    (matches!(letter, 'G' | 'M') && !t[..t.len() - 1].ends_with(|c: char| c.is_ascii_alphabetic()))
        .then_some(letter)
}

/// Normalised codes in number order: `G2`, `G3`, `G17`, `G38.2`.
fn by_number(codes: BTreeSet<String>) -> Vec<String> {
    let key = |c: &String| {
        let (int, frac) = c[1..].split_once('.').unwrap_or((&c[1..], ""));
        (int.len(), int.to_owned(), frac.to_owned())
    };
    let mut v: Vec<String> = codes.into_iter().collect();
    v.sort_by_key(key);
    v
}

fn collect(
    ws: &[Word],
    g: &mut BTreeSet<String>,
    m: &mut BTreeSet<String>,
    letters: &mut BTreeSet<char>,
) {
    for w in ws
        .iter()
        .filter(|w| !w.joined && w.number.chars().any(|c| c.is_ascii_digit()))
    {
        match (w.letter, normalise_code(&w.code)) {
            ('G', Some(c)) => {
                g.insert(c);
            }
            ('M', Some(c)) => {
                m.insert(c);
            }
            ('G' | 'M', None) => {}
            (l, _) => {
                letters.insert(l);
            }
        }
    }
}

/// A sample of what a placeholder writes, for [`of_templates`] and
/// [`template_faults`]: a number, the plane codes, the brackets the engine
/// writes, a word of text for a name or a note, and nothing for the work
/// offset (the Setup's text, checked when it is posted).
fn sample(p: &str) -> &'static str {
    match p {
        "PLANE" => "G17 G18 G19",
        "LBRACKET" => "[",
        "RBRACKET" => "]",
        "WORK_OFFSET" => "",
        "DATE" | "TIME" | "FILE_NOTES" | "MACHINE_NAME" | "POST_ID" | "FLUUT_VERSION"
        | "SETUP_NAME" | "TOOLNAME" | "TOOLPATH_NAME" | "COMMENT" => "Text",
        _ => "1",
    }
}
