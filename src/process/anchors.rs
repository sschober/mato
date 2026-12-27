//! gives every heading an anchor: the one written in it (`# Title/name/`),
//! else one made of its text as GitHub makes it, so that
//! `[there](#where-to-go)` finds `## Where to go`.

use crate::escapes;
use crate::syntax::Tree;
use crate::{m_trc, Process};
use std::collections::{HashMap, HashSet};

#[derive(Debug)]
pub struct Anchors {}

impl Process for Anchors {
    fn process(&mut self, mut exp: Tree) -> Tree {
        m_trc!("{:?}", self);
        let mut headings = Vec::new();
        exp.each_in_order(|t| {
            if let Tree::Heading(text, _, name) = t {
                headings.push((name.clone(), plain(text)));
            }
        });
        if headings.is_empty() {
            return exp;
        }
        let names = names(&headings);
        let known: HashSet<&str> = names.iter().map(String::as_str).collect();
        let mut next = names.iter();
        exp.each_in_order(|t| match t {
            Tree::Heading(_, _, name) => name.clone_from(next.next().expect("a name for each heading")),
            Tree::DocRef(target, _) => {
                if let Some(name) = resolve(target, |n| known.contains(n)) {
                    *target = name;
                }
            }
            _ => {}
        });
        exp
    }
}

pub fn new() -> Box<dyn Process> {
    Box::new(Anchors {})
}

/// the anchors of a document's headings, given in order as the name written
/// in the heading (or "") and its text. A written name is kept, and no made
/// one takes it; of equal made ones the second gets `-1`, the third `-2`.
/// A heading without a letter or digit has none ("").
#[must_use]
pub fn names(headings: &[(String, String)]) -> Vec<String> {
    let mut used: HashSet<String> = headings.iter().map(|(name, _)| name.clone()).filter(|n| !n.is_empty()).collect();
    let mut count: HashMap<String, u32> = HashMap::new();
    headings
        .iter()
        .map(|(name, text)| {
            if !name.is_empty() {
                return name.clone();
            }
            let base = slug(text);
            if !base.contains(char::is_alphanumeric) {
                return String::new();
            }
            let n = count.entry(base.clone()).or_insert(0);
            let mut made = base.clone();
            while !used.insert(made.clone()) {
                *n += 1;
                made = format!("{base}-{n}");
            }
            made
        })
        .collect()
}

/// the anchor a link's target means: itself, or what its `%C3%BC` stand for
/// (as in an address copied from a browser)
pub fn resolve(target: &str, known: impl Fn(&str) -> bool) -> Option<String> {
    if known(target) {
        return Some(target.to_string());
    }
    let decoded = percent_decoded(target)?;
    known(&decoded).then_some(decoded)
}

fn percent_decoded(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut rest = s.as_bytes();
    while let [c, tail @ ..] = rest {
        rest = tail;
        if *c != b'%' {
            out.push(*c);
            continue;
        }
        let [a, b, tail @ ..] = rest else { return None };
        let digit = |c: &u8| char::from(*c).to_digit(16);
        out.push(u8::try_from(digit(a)? * 16 + digit(b)?).ok()?);
        rest = tail;
    }
    String::from_utf8(out).ok()
}

/// GitHub's rule: lower case, a hyphen for each space, and of the rest only
/// letters, digits, `-` and `_`
fn slug(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() || is_mark(c) => Some(c),
            _ => None,
        })
        .collect()
}

/// a combining accent (`u` and U+0308, as macOS writes file names)
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36F}')
}

/// a heading's text without its markup, dashes as they were typed
#[must_use]
pub fn plain(t: &Tree) -> String {
    let mut out = String::new();
    push_plain(t, &mut out);
    out
}

fn push_plain(t: &Tree, out: &mut String) {
    match t {
        Tree::Cat(..) => t.cat_parts().into_iter().for_each(|p| push_plain(p, out)),
        Tree::Literal(s) | Tree::EscapeLit(s) => push_literal(s, out),
        Tree::PreformattedLiteral(s) => out.push_str(s),
        Tree::InlineCode(b) => match escapes::code(b) {
            Some(s) => push_literal(&s, out),
            None => push_plain(b, out),
        },
        Tree::Bold(b) | Tree::Italic(b) | Tree::BoldItalic(b) | Tree::SmallCaps(b) | Tree::Strike(b) | Tree::Quote(b)
        | Tree::Source(b, _) | Tree::Cite(b, _) | Tree::DocRef(_, b) | Tree::HyperRef(b, _) | Tree::IndexMark(b, _) => push_plain(b, out),
        Tree::Math(m) => out.push_str(&m.tex),
        Tree::EnDash => out.push_str("--"),
        Tree::SingleQuote(_) => out.push('\''),
        Tree::EmDash => out.push_str("---"),
        _ => {}
    }
}

/// a literal with mato's escapes (see `escapes`) taken for what they mean
fn push_literal(s: &str, out: &mut String) {
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let name: String = match it.next() {
            Some('[') => it.by_ref().take_while(|&c| c != ']').collect(),
            Some('(') => it.by_ref().take(2).collect(),
            Some('%' | '&' | ':') => continue,
            Some('~' | ' ') => {
                out.push(' ');
                continue;
            }
            Some(o) => {
                out.push(o);
                continue;
            }
            None => continue,
        };
        out.extend(escapes::char_of(&name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Parser;

    /// the headings' anchors and the links' targets, in order
    fn of(text: &str) -> (Vec<String>, Vec<String>) {
        let mut tree = Anchors {}.process(Parser::parse(text));
        let (mut anchors, mut targets) = (Vec::new(), Vec::new());
        tree.each_in_order(|t| match t {
            Tree::Heading(_, _, n) => anchors.push(n.clone()),
            Tree::DocRef(n, _) => targets.push(n.clone()),
            _ => {}
        });
        (anchors, targets)
    }

    #[test]
    fn as_github_makes_them() {
        for (heading, anchor) in [
            ("Where to go", "where-to-go"),
            ("CI / CD", "ci--cd"),
            ("What's new?", "whats-new"),
            ("Version 0.8.0", "version-080"),
            ("Über Größe", "über-größe"),
            ("The `mato fmt` *command*", "the-mato-fmt-command"),
            ("snake_case and kebab-case", "snake_case-and-kebab-case"),
            ("See [the docs](https://example.com)", "see-the-docs"),
            ("One -- two", "one----two"),
            ("\"Quoted\" & more", "quoted--more"),
            ("Привет", "привет"),
        ] {
            assert_eq!(of(&format!("## {heading}\n\ntext\n")).0, [anchor], "{heading}");
        }
    }

    #[test]
    fn equal_headings_are_numbered_in_order() {
        assert_eq!(of("# Notes\n\n## Notes\n\n## Notes\n\n# Notes 1\n").0, ["notes", "notes-1", "notes-2", "notes-1-1"]);
    }

    #[test]
    fn written_names_stay_and_come_first() {
        assert_eq!(of("# Go\n\n# Elsewhere/go/\n").0, ["go-1", "go"]);
    }

    #[test]
    fn nothing_to_make_a_name_of() {
        assert_eq!(of("# \u{1F680}\n\n# ???\n").0, ["", ""]);
    }

    #[test]
    fn targets_from_a_browser() {
        assert_eq!(of("# Über uns\n\n[a](#%C3%BCber-uns) [b](#über-uns) [c](#%zz)\n").1, ["über-uns", "über-uns", "%zz"]);
    }

    #[test]
    fn headings_in_quotations_count() {
        assert_eq!(of("> # In\n\n# In\n").0, ["in", "in-1"]);
    }
}
