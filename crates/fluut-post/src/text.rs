// SPDX-License-Identifier: MIT OR Apache-2.0

//! The program text form (issue #84, D18 gap 7): the characters a
//! controller reads, its comment forms and its longest line.
//!
//! **User text** is text FluutCAM did not make: the names of tools,
//! toolpaths, Setups and the machine, the file notes, the text of a manual
//! NC comment, the date and time ([`USER_TEXT`]), and, in the engine's own
//! comments, the project's file name. Before user text goes into a line:
//!
//! 1. the post's own replacements (`output.substitute_values`) apply;
//! 2. each character the controller does not read (`output.characters`)
//!    is replaced ([`map_chars`]); a character with no replacement is kept,
//!    and the dialect check stops the post on it;
//! 3. inside a comment in parentheses, a parenthesis that would end or nest
//!    the comment becomes a square bracket ([`in_parentheses`]);
//! 4. inside text in double quotes, a quote or an apostrophe is written
//!    twice ([`in_quotes`]), and reads as one.
//!
//! Steps 2 and 3 warn. A finished line longer than `output.max_line_length`
//! has its comments shortened, or left out where that is not enough
//! ([`fit`]); a line of codes that is still too long stops the post. The
//! engine's own comment lines are wrapped onto more lines instead
//! ([`wrap`]), so nothing of them is lost.

use crate::post::{Characters, CommentStyle, Comments};

#[cfg(test)]
mod tests;

/// The placeholders that write user text.
pub const USER_TEXT: [&str; 8] = [
    "TOOLNAME",
    "TOOLPATH_NAME",
    "SETUP_NAME",
    "MACHINE_NAME",
    "FILE_NOTES",
    "COMMENT",
    "DATE",
    "TIME",
];

/// Replacements for characters outside printable ASCII: letters with
/// marks by the letter alone, typographic punctuation by its plain form,
/// and common signs by letters. Blanks (a line break, a tab, a no-break
/// space) become a space without this table.
pub const REPLACEMENTS: &[(char, &str)] = &[
    ('¡', "!"),
    ('¢', "c"),
    ('£', "GBP"),
    ('¥', "JPY"),
    ('§', "S"),
    ('©', "C"),
    ('«', "<<"),
    ('®', "R"),
    ('°', "deg"),
    ('±', "+/-"),
    ('²', "2"),
    ('³', "3"),
    ('µ', "u"),
    ('·', "."),
    ('¹', "1"),
    ('»', ">>"),
    ('¼', "1/4"),
    ('½', "1/2"),
    ('¾', "3/4"),
    ('¿', "?"),
    ('À', "A"),
    ('Á', "A"),
    ('Â', "A"),
    ('Ã', "A"),
    ('Ä', "A"),
    ('Å', "A"),
    ('Æ', "AE"),
    ('Ç', "C"),
    ('È', "E"),
    ('É', "E"),
    ('Ê', "E"),
    ('Ë', "E"),
    ('Ì', "I"),
    ('Í', "I"),
    ('Î', "I"),
    ('Ï', "I"),
    ('Ð', "D"),
    ('Ñ', "N"),
    ('Ò', "O"),
    ('Ó', "O"),
    ('Ô', "O"),
    ('Õ', "O"),
    ('Ö', "O"),
    ('×', "x"),
    ('Ø', "O"),
    ('Ù', "U"),
    ('Ú', "U"),
    ('Û', "U"),
    ('Ü', "U"),
    ('Ý', "Y"),
    ('Þ', "TH"),
    ('ß', "ss"),
    ('à', "a"),
    ('á', "a"),
    ('â', "a"),
    ('ã', "a"),
    ('ä', "a"),
    ('å', "a"),
    ('æ', "ae"),
    ('ç', "c"),
    ('è', "e"),
    ('é', "e"),
    ('ê', "e"),
    ('ë', "e"),
    ('ì', "i"),
    ('í', "i"),
    ('î', "i"),
    ('ï', "i"),
    ('ð', "d"),
    ('ñ', "n"),
    ('ò', "o"),
    ('ó', "o"),
    ('ô', "o"),
    ('õ', "o"),
    ('ö', "o"),
    ('÷', "/"),
    ('ø', "o"),
    ('ù', "u"),
    ('ú', "u"),
    ('û', "u"),
    ('ü', "u"),
    ('ý', "y"),
    ('þ', "th"),
    ('ÿ', "y"),
    ('Ā', "A"),
    ('ā', "a"),
    ('Ă', "A"),
    ('ă', "a"),
    ('Ą', "A"),
    ('ą', "a"),
    ('Ć', "C"),
    ('ć', "c"),
    ('Č', "C"),
    ('č', "c"),
    ('Ď', "D"),
    ('ď', "d"),
    ('Đ', "D"),
    ('đ', "d"),
    ('Ē', "E"),
    ('ē', "e"),
    ('Ė', "E"),
    ('ė', "e"),
    ('Ę', "E"),
    ('ę', "e"),
    ('Ě', "E"),
    ('ě', "e"),
    ('Ğ', "G"),
    ('ğ', "g"),
    ('Ī', "I"),
    ('ī', "i"),
    ('Į', "I"),
    ('į', "i"),
    ('İ', "I"),
    ('ı', "i"),
    ('Ł', "L"),
    ('ł', "l"),
    ('Ń', "N"),
    ('ń', "n"),
    ('Ň', "N"),
    ('ň', "n"),
    ('Ō', "O"),
    ('ō', "o"),
    ('Ő', "O"),
    ('ő', "o"),
    ('Œ', "OE"),
    ('œ', "oe"),
    ('Ř', "R"),
    ('ř', "r"),
    ('Ś', "S"),
    ('ś', "s"),
    ('Ş', "S"),
    ('ş', "s"),
    ('Š', "S"),
    ('š', "s"),
    ('Ţ', "T"),
    ('ţ', "t"),
    ('Ť', "T"),
    ('ť', "t"),
    ('Ū', "U"),
    ('ū', "u"),
    ('Ů', "U"),
    ('ů', "u"),
    ('Ű', "U"),
    ('ű', "u"),
    ('Ų', "U"),
    ('ų', "u"),
    ('Ÿ', "Y"),
    ('Ź', "Z"),
    ('ź', "z"),
    ('Ż', "Z"),
    ('ż', "z"),
    ('Ž', "Z"),
    ('ž', "z"),
    ('μ', "u"),
    ('‐', "-"),
    ('‑', "-"),
    ('‒', "-"),
    ('–', "-"),
    ('—', "-"),
    ('―', "-"),
    ('‘', "'"),
    ('’', "'"),
    ('‚', ","),
    ('‛', "'"),
    ('“', "\""),
    ('”', "\""),
    ('„', "\""),
    ('•', "*"),
    ('…', "..."),
    ('′', "'"),
    ('″', "\""),
    ('€', "EUR"),
    ('™', "TM"),
    ('→', "->"),
    ('−', "-"),
    ('≈', "~"),
    ('≤', "<="),
    ('≥', ">="),
    ('⌀', "D"),
];

/// The replacement of `c`, where the table has one.
pub fn replacement(c: char) -> Option<&'static str> {
    REPLACEMENTS.iter().find(|(x, _)| *x == c).map(|(_, r)| *r)
}

/// `s` with each character the controller does not read replaced: a blank
/// by a space, others from [`REPLACEMENTS`] (for ASCII). A character with
/// no replacement stays. The flag says something changed.
pub fn map_chars(s: &str, chars: Characters) -> (String, bool) {
    let mut out = String::with_capacity(s.len());
    let mut changed = false;
    for c in s.chars() {
        if chars.allows(c) {
            out.push(c);
            continue;
        }
        let r = if c.is_whitespace() {
            Some(" ")
        } else if chars == Characters::Ascii {
            replacement(c)
        } else {
            None
        };
        match r {
            Some(r) => {
                out.push_str(r);
                changed = true;
            }
            None => out.push(c),
        }
    }
    (out, changed)
}

/// Where a value goes in a line, from the text before it.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Context {
    /// Among the codes.
    Code,
    /// Inside a comment in parentheses.
    Parentheses,
    /// Inside text in double quotes, the value of a word (`P"text"`).
    Quoted,
    /// Inside a comment that runs to the end of the line (`;`, `'`, or a
    /// line that starts with `:`).
    ToEnd,
}

/// The context at the end of `text`, read with every comment form, so a
/// name goes into the form its line opens.
pub fn context_after(text: &str, nesting: bool) -> Context {
    let first = text.char_indices().find(|(_, c)| !c.is_whitespace());
    let mut depth = 0u32;
    let mut quoted = false;
    for (i, c) in text.char_indices() {
        if quoted {
            quoted = c != '"';
            continue;
        }
        if depth > 0 {
            match c {
                '(' if nesting => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '(' => depth = 1,
            ';' | '\'' => return Context::ToEnd,
            ':' if first.is_some_and(|(f, _)| f == i) => return Context::ToEnd,
            _ => {}
        }
    }
    if quoted {
        Context::Quoted
    } else if depth > 0 {
        Context::Parentheses
    } else {
        Context::Code
    }
}

/// `s` made safe inside a comment in parentheses: without `nesting`, every
/// parenthesis becomes a square bracket; with it, parentheses in pairs stay
/// and a lone one becomes a bracket. The flag says something changed.
pub fn in_parentheses(s: &str, nesting: bool) -> (String, bool) {
    let chars: Vec<char> = s.chars().collect();
    let mut out = chars.clone();
    if nesting {
        let mut open = Vec::new();
        for (i, c) in chars.iter().enumerate() {
            match c {
                '(' => open.push(i),
                ')' if open.pop().is_none() => out[i] = ']',
                _ => {}
            }
        }
        for i in open {
            out[i] = '[';
        }
    } else {
        for c in &mut out {
            *c = match *c {
                '(' => '[',
                ')' => ']',
                x => x,
            };
        }
    }
    let changed = out != chars;
    (out.into_iter().collect(), changed)
}

/// `s` as it is written inside text in double quotes (#39): a quote or an
/// apostrophe is written twice, and reads as one. Alone, a quote would end
/// the text, and RepRapFirmware takes an apostrophe as a sign that makes the
/// next letter small.
pub fn in_quotes(s: &str) -> String {
    s.replace('"', "\"\"").replace('\'', "''")
}

/// A comment in a line, by character index: from `start` to `end`
/// (exclusive), with `open` and `close` characters of form around its text.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
struct Span {
    start: usize,
    end: usize,
    open: usize,
    close: usize,
}

/// The comments of a line in the forms the post declares. A comment in
/// parentheses left open is not one: the dialect check refuses the line.
fn spans(chars: &[char], comments: &Comments) -> Vec<Span> {
    let has = |s: CommentStyle| comments.styles.contains(&s);
    let first = chars.iter().position(|c| !c.is_whitespace());
    let mut out = Vec::new();
    let mut quoted = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // Text in double quotes holds no comment (#39).
        quoted ^= c == '"';
        if quoted {
            i += 1;
            continue;
        }
        if c == '(' && has(CommentStyle::Parentheses) {
            let mut depth = 1;
            let mut j = i + 1;
            while j < chars.len() {
                match chars[j] {
                    '(' if comments.nesting => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if j == chars.len() {
                break;
            }
            out.push(Span {
                start: i,
                end: j + 1,
                open: 1,
                close: 1,
            });
            i = j + 1;
            continue;
        }
        let to_end = (c == ';' && has(CommentStyle::Semicolon))
            || (c == '\'' && has(CommentStyle::Apostrophe))
            || (c == ':' && first == Some(i) && has(CommentStyle::ColonLine));
        if to_end {
            out.push(Span {
                start: i,
                end: chars.len(),
                open: 1,
                close: 0,
            });
            break;
        }
        i += 1;
    }
    out
}

/// A line made to fit, and what was done to its comments.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fit {
    /// The line, or `None` when it was only comments and all were left out.
    pub text: Option<String>,
    pub shortened: usize,
    pub dropped: usize,
}

/// `line` within `max` characters (0 for no limit): the comments are
/// shortened from the last one back, and one that cannot keep a character
/// is left out with the blanks before it. A line whose codes alone are too
/// long is returned as it is, for the dialect check to refuse.
pub fn fit(line: &str, max: usize, comments: &Comments) -> Fit {
    let keep = |shortened, dropped| Fit {
        text: Some(line.to_owned()),
        shortened,
        dropped,
    };
    let chars: Vec<char> = line.chars().collect();
    if max == 0 || chars.len() <= max {
        return keep(0, 0);
    }
    let spans = spans(&chars, comments);
    let code: String = chars
        .iter()
        .enumerate()
        .filter(|(i, _)| !spans.iter().any(|s| s.start <= *i && *i < s.end))
        .map(|(_, c)| *c)
        .collect();
    if code.trim().chars().count() > max {
        return keep(0, 0);
    }
    let mut out = chars.clone();
    let mut excess = chars.len() - max;
    let (mut shortened, mut dropped) = (0, 0);
    for s in spans.iter().rev() {
        let body = s.end - s.start - s.open - s.close;
        if body > excess {
            let cut = s.end - s.close;
            out.drain(cut - excess..cut);
            let mut k = cut - excess;
            while k > s.start + s.open && out[k - 1] == ' ' {
                out.remove(k - 1);
                k -= 1;
            }
            shortened += 1;
            break;
        }
        let mut start = s.start;
        while start > 0 && out[start - 1].is_whitespace() {
            start -= 1;
        }
        out.drain(start..s.end);
        dropped += 1;
        excess = excess.saturating_sub(s.end - start);
        if excess == 0 {
            break;
        }
    }
    let text: String = out.into_iter().collect();
    let text = text.trim();
    Fit {
        text: (!text.is_empty()).then(|| text.to_owned()),
        shortened,
        dropped,
    }
}

/// `body` as comment lines of `style`, each within `room` characters (0
/// for no limit), broken at blanks, and inside a word longer than a line.
/// Where not even one character fits, it is one line, which [`fit`] then
/// leaves out.
pub fn wrap(body: &str, style: CommentStyle, room: usize) -> Vec<String> {
    let form = 1 + usize::from(style.close().is_some());
    if room == 0 || body.chars().count() + form <= room || room <= form {
        return vec![style.wrap(body)];
    }
    let width = room - form;
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in body.split(' ').filter(|w| !w.is_empty()) {
        let mut w: Vec<char> = word.chars().collect();
        while w.len() > width {
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            lines.push(w.drain(..width).collect());
        }
        if w.is_empty() {
            continue;
        }
        let w: String = w.into_iter().collect();
        if cur.is_empty() {
            cur = w;
        } else if cur.chars().count() + 1 + w.chars().count() <= width {
            cur.push(' ');
            cur.push_str(&w);
        } else {
            lines.push(std::mem::replace(&mut cur, w));
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines.iter().map(|l| style.wrap(l)).collect()
}
