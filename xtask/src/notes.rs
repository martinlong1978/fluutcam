// SPDX-License-Identifier: MIT OR Apache-2.0

//! The release notes of the next version, `docs/releases/next.md` (#278).
//!
//! Text between `<!-- clear:NAME -->` and `<!-- /clear -->` belongs to one
//! release and is taken out after it; the rest stays. The block `changes`
//! holds "What changed since" the last version. Branches add their lines
//! there (and to `summary`, `safety` and `tested`).

const CHANGED_HEADING: &str = "## What changed since ";
const OPEN: &str = "<!-- clear:";
const CLOSE: &str = "<!-- /clear -->";

/// A piece of the notes: text that stays, or a block that is cleared.
#[derive(Debug, PartialEq)]
enum Part {
    Fixed(Vec<String>),
    Block(String, Vec<String>),
}

fn parse(text: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut fixed = Vec::new();
    let mut block: Option<(String, Vec<String>)> = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix(OPEN).and_then(|r| r.strip_suffix("-->")) {
            if block.is_some() {
                return Err("release notes: a block opens inside a block".into());
            }
            parts.push(Part::Fixed(std::mem::take(&mut fixed)));
            block = Some((name.trim().to_owned(), Vec::new()));
        } else if t == CLOSE {
            let (name, lines) = block
                .take()
                .ok_or("release notes: a block closes that never opened")?;
            parts.push(Part::Block(name, lines));
        } else if let Some((_, lines)) = &mut block {
            lines.push(line.to_owned());
        } else {
            fixed.push(line.to_owned());
        }
    }
    if block.is_some() {
        return Err("release notes: a block is not closed".into());
    }
    parts.push(Part::Fixed(fixed));
    if !parts
        .iter()
        .any(|p| matches!(p, Part::Block(n, _) if n == "changes"))
    {
        return Err("release notes: no `changes` block".into());
    }
    Ok(parts)
}

/// No line twice empty, none empty at the start or the end.
fn tidy(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in lines {
        if !l.trim().is_empty() || out.last().is_some_and(|p| !p.trim().is_empty()) {
            out.push(l.clone());
        }
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out
}

/// A title from git as a line of the notes. An `@name` would notify someone.
fn bullet(title: &str) -> String {
    let words: Vec<String> = title
        .split_whitespace()
        .map(|w| {
            if w.contains('@') {
                format!("`{}`", w.replace('`', ""))
            } else {
                w.replace('<', "&lt;")
            }
        })
        .collect();
    format!("- {}", words.join(" "))
}

/// The notes as the release shows them: no markers. When no branch added a
/// line to `changes`, the titles say what changed.
pub fn render(text: &str, titles: &[String]) -> Result<String, String> {
    let mut lines = Vec::new();
    for part in parse(text)? {
        match part {
            Part::Fixed(l) => lines.extend(l),
            Part::Block(name, l) => {
                if name == "changes" && l.iter().all(|l| l.trim().is_empty()) {
                    if titles.is_empty() {
                        lines.push("- Small changes inside the program.".to_owned());
                    } else {
                        lines.extend(titles.iter().map(|t| bullet(t)));
                    }
                } else {
                    lines.extend(l);
                }
            }
        }
    }
    Ok(tidy(&lines).join("\n") + "\n")
}

fn is_heading(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('#') || (t.len() > 4 && t.starts_with("**") && t.ends_with("**"))
}

/// `current` without the lines of `released`; a heading that is left with
/// nothing under it goes too.
fn subtract(current: &[String], released: &[String]) -> Vec<String> {
    let mut gone: Vec<&str> = released.iter().map(|l| l.trim()).collect();
    let kept: Vec<&String> = current
        .iter()
        .filter(|l| {
            let t = l.trim();
            if t.is_empty() || is_heading(t) {
                return true;
            }
            match gone.iter().position(|g| *g == t) {
                Some(i) => {
                    gone.remove(i);
                    false
                }
                None => true,
            }
        })
        .collect();
    let mut out = Vec::new();
    for (i, l) in kept.iter().enumerate() {
        let empty_heading = is_heading(l)
            && kept[i + 1..]
                .iter()
                .find(|n| !n.trim().is_empty())
                .is_none_or(|n| is_heading(n));
        if !empty_heading {
            out.push((*l).clone());
        }
    }
    tidy(&out)
}

/// The notes on `main` after the release of `version`: what `released` (the
/// notes at the tag) held in its blocks is taken out. Lines that reached
/// `main` after the tag stay.
pub fn clear(current: &str, released: &str, version: &str) -> Result<String, String> {
    let released = parse(released)?;
    let mut out = Vec::new();
    for part in parse(current)? {
        match part {
            Part::Fixed(lines) => out.extend(lines.into_iter().map(|l| {
                if l.starts_with(CHANGED_HEADING) {
                    format!("{CHANGED_HEADING}{version}")
                } else {
                    l
                }
            })),
            Part::Block(name, lines) => {
                let old: Vec<String> = released
                    .iter()
                    .filter_map(|p| match p {
                        Part::Block(n, l) if *n == name => Some(l.clone()),
                        _ => None,
                    })
                    .flatten()
                    .collect();
                out.push(format!("{OPEN}{name} -->"));
                out.extend(subtract(&lines, &old));
                out.push(CLOSE.to_owned());
            }
        }
    }
    Ok(out.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: &str = "## Beta\n\nCare.\n\n<!-- clear:summary -->\nThe main change: a.\n<!-- /clear -->\n\n## Safety\n\n<!-- clear:safety -->\n- new danger\n<!-- /clear -->\n- old danger\n\n## What changed since 1.0.0-beta.1\n\n<!-- clear:changes -->\n**Pockets**\n\n- a\n- b\n<!-- /clear -->\n\n## Report\n\nHere.\n";

    #[test]
    fn markers_do_not_show() {
        let r = render(NOTES, &[]).unwrap();
        assert!(!r.contains("<!--"));
        assert!(r.contains("- new danger\n- old danger\n"));
        assert!(r.contains("**Pockets**\n\n- a\n- b\n"));
    }

    #[test]
    fn titles_stand_in_for_an_empty_part() {
        let empty = NOTES.replace("**Pockets**\n\n- a\n- b\n", "");
        let r = render(&empty, &["Merge x of @someone (#1)".into()]).unwrap();
        assert!(
            r.contains("beta.1\n\n- Merge x of `@someone` (#1)\n"),
            "{r}"
        );
        assert!(render(&empty, &[]).unwrap().contains("- Small changes"));
        // Not when a branch wrote something.
        assert!(!render(NOTES, &["T".into()]).unwrap().contains("- T"));
    }

    #[test]
    fn the_released_lines_are_cleared_and_the_rest_stays() {
        let c = clear(NOTES, NOTES, "1.0.0-beta.2").unwrap();
        assert!(
            c.contains(
                "## What changed since 1.0.0-beta.2\n\n<!-- clear:changes -->\n<!-- /clear -->\n"
            ),
            "{c}"
        );
        assert!(!c.contains("new danger") && !c.contains("main change"));
        assert!(c.contains("- old danger") && c.contains("Care.") && c.contains("Here."));
        // Cleared notes can be cleared and read again.
        assert_eq!(clear(&c, &c, "1.0.0-beta.2").unwrap(), c);
    }

    #[test]
    fn lines_that_came_after_the_tag_stay() {
        let main = NOTES.replace("- b\n", "- b\n- c\n\n**Linux**\n\n- d\n");
        let c = clear(&main, NOTES, "1.0.0-beta.2").unwrap();
        assert!(
            c.contains(
                "<!-- clear:changes -->\n**Pockets**\n\n- c\n\n**Linux**\n\n- d\n<!-- /clear -->"
            ),
            "{c}"
        );
    }

    #[test]
    fn broken_markers_are_refused() {
        assert!(render("<!-- clear:changes -->\n", &[]).is_err());
        assert!(render("<!-- /clear -->\n", &[]).is_err());
        assert!(render("no blocks\n", &[]).is_err());
    }

    #[test]
    fn the_notes_of_the_repository_are_well_formed() {
        let p = crate::util::workspace_root().join("docs/releases/next.md");
        let t = std::fs::read_to_string(p).unwrap();
        render(&t, &[]).unwrap();
        assert!(t.contains(CHANGED_HEADING));
    }
}
