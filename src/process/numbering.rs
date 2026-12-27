//! numbers for the headings, for `--numbering` in a style sheet: `chapters`
//! has "Chapter 1" above each heading of the highest level and 1.1, 1.1.1
//! before those below it, `sections` has 1, 1.1, 1.1.1. A heading that ends
//! with `{-}` has none, nor has one right above `//toc`, `//index` or
//! `//bibliography`.

use crate::lang::Lang;
use crate::config::{Config, Numbering};
use crate::process::anchors::plain;
use crate::syntax::Tree;
use crate::{m_trc, Process};

/// written behind a heading that is not to be numbered
const NONE: &str = "{-}";
/// levels with numbers
const DEPTH: usize = 3;

#[derive(Debug)]
pub struct Numbers {
    kind: Numbering,
    lang: Lang,
}

pub fn new(config: &Config) -> Box<dyn Process> {
    Box::new(Numbers { kind: config.numbering, lang: Lang::of(&config.lang).unwrap_or_default() })
}

impl Process for Numbers {
    fn process(&mut self, mut exp: Tree) -> Tree {
        m_trc!("{:?}", self);
        let mut wanted = self.kind != Numbering::None;
        if !wanted {
            exp.each(|t| wanted |= matches!(t, Tree::Heading(b, ..) if marked(b)));
        }
        if wanted { self.walk(exp) } else { exp }
    }
}

impl Numbers {
    fn walk(&self, exp: Tree) -> Tree {
        match exp {
            Tree::Document(b) => Tree::Document(Box::new(self.walk(*b))),
            t @ (Tree::Cat(..) | Tree::Heading(..)) => self.chain(t),
            t => t,
        }
    }

    /// the headings of the document itself, not those in its quotations
    fn chain(&self, t: Tree) -> Tree {
        let mut parts = Vec::new();
        flatten(t, &mut parts);
        // which headings: their place, level, and whether they have a number
        let mut found: Vec<(usize, usize, bool)> = Vec::new();
        for (i, p) in parts.iter_mut().enumerate() {
            match p {
                Tree::Heading(text, level, _) => {
                    let numbered = !take_mark(text);
                    found.push((i, usize::from(*level), numbered));
                }
                Tree::PassThrough(line) if makes_a_list(line) => {
                    if let Some(h) = found.last_mut().filter(|h| h.0 + 1 == i) {
                        h.2 = false;
                    }
                }
                // (what may stand between the two)
                Tree::LineBreak() | Tree::VSpace() | Tree::Paragraph() | Tree::Empty() => {
                    if let Some(h) = found.last_mut().filter(|h| h.0 + 1 == i) {
                        h.0 = i;
                    }
                }
                _ => {}
            }
        }
        if self.kind != Numbering::None {
            let mut numbers = self.numbers(&found).into_iter();
            for p in &mut parts {
                let Tree::Heading(text, ..) = p else { continue };
                if let Some((number, label)) = numbers.next().flatten() {
                    let inner = std::mem::replace(&mut **text, Tree::Empty());
                    **text = Tree::HeadingNumber(number, label).cat(inner);
                }
            }
        }
        let mut parts = parts.into_iter();
        let first = parts.next().unwrap_or(Tree::Empty());
        parts.fold(first, Tree::cat)
    }

    /// the number and the label of each heading
    fn numbers(&self, found: &[(usize, usize, bool)]) -> Vec<Option<(String, String)>> {
        let top = found.iter().filter(|h| h.2).map(|h| h.1).min().unwrap_or(0);
        let mut count = [0u32; DEPTH];
        // below a heading without a number there are none either
        let mut without: Option<usize> = None;
        found
            .iter()
            .map(|&(_, level, numbered)| {
                without = without.filter(|&w| level > w);
                if !numbered && level >= top {
                    without = without.or(Some(level));
                }
                if without.is_some() || !numbered || level - top >= DEPTH {
                    return None;
                }
                let depth = level - top;
                count[depth] += 1;
                count[depth + 1..].fill(0);
                let number = count[..=depth].iter().map(u32::to_string).collect::<Vec<_>>().join(".");
                let label = match (self.kind, depth) {
                    (Numbering::Chapters, 0) => format!("{}\u{a0}{number}", self.lang.pick(["Chapter", "Kapitel", "Chapitre", "Capítulo", "Capitolo", "Hoofdstuk"])),
                    _ => String::new(),
                };
                Some((number, label))
            })
            .collect()
    }
}

fn makes_a_list(line: &str) -> bool {
    matches!(line.split_whitespace().next(), Some("toc" | "figures" | "tables" | "index" | "bibliography"))
}

/// the parts of a chain, and those of the chains in it
fn flatten(t: Tree, out: &mut Vec<Tree>) {
    if matches!(t, Tree::Cat(..)) {
        t.into_cat_parts().into_iter().for_each(|p| flatten(p, out));
    } else {
        out.push(t);
    }
}

/// does a heading's text end with `{-}`?
fn marked(text: &Tree) -> bool {
    text.cat_parts().last().is_some_and(|t| matches!(t, Tree::Literal(s) if s.trim_end().ends_with(NONE)) || is_mark(t))
}

/// `{-}` read among other marks: small capitals
fn is_mark(t: &Tree) -> bool {
    matches!(t, Tree::SmallCaps(b) if plain(b) == "-")
}

/// takes the `{-}` off a heading's end, if it has one
fn take_mark(text: &mut Tree) -> bool {
    if !marked(text) {
        return false;
    }
    let mut parts = std::mem::replace(text, Tree::Empty()).into_cat_parts();
    if parts.last().is_some_and(is_mark) {
        parts.pop();
    }
    if let Some(Tree::Literal(s)) = parts.last_mut() {
        let t = s.trim_end();
        *s = t.strip_suffix(NONE).unwrap_or(t).trim_end().to_string();
    }
    let mut parts = parts.into_iter();
    let first = parts.next().unwrap_or(Tree::Empty());
    *text = parts.fold(first, Tree::cat);
    true
}

/// a heading's text for its anchor, without the `{-}`
#[must_use]
pub fn plain_heading(t: &Tree) -> String {
    let s = plain(t);
    let cut = if t.cat_parts().last().is_some_and(|t| is_mark(t)) { s.strip_suffix('-') } else { s.trim_end().strip_suffix(NONE) };
    cut.map_or(s.as_str(), str::trim_end).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Parser;

    /// each heading as "number|label|text"
    fn of(text: &str, kind: Numbering, german: bool) -> Vec<String> {
        let mut t = Numbers { kind, lang: if german { Lang::De } else { Lang::En } }.process(Parser::parse(text).resolve());
        let mut out = Vec::new();
        t.each_in_order(|t| {
            if let Tree::Heading(b, ..) = t {
                let (n, l) = match b.cat_parts()[0] {
                    Tree::HeadingNumber(n, l) => (n.clone(), l.replace('\u{a0}', "~")),
                    _ => Default::default(),
                };
                out.push(format!("{n}|{l}|{}", plain(b)));
            }
        });
        t.dispose();
        out
    }

    const TEXT: &str = "# Contents\n\n//toc\n\n# Preface {-}\n\nText.\n\n## In it\n\n# One\n\n## A\n### a\n#### deep\n## *B* {-}\n### none\n## C\n\n# Two\n\n## A\n\nText.\n\n# Works\n//bibliography\n\n> # Quoted\n";

    #[test]
    fn chapters_and_sections() {
        let want = ["||Contents", "||Preface", "||In it", "1|Chapter~1|One", "1.1||A", "1.1.1||a", "||deep", "||B", "||none", "1.2||C", "2|Chapter~2|Two", "2.1||A", "||Works", "||Quoted"];
        assert_eq!(of(TEXT, Numbering::Chapters, false), want);
        let sections = want.map(|s| s.replace("Chapter~1", "").replace("Chapter~2", ""));
        assert_eq!(of(TEXT, Numbering::Sections, false), sections);
        assert_eq!(of("# Eins\n", Numbering::Chapters, true), ["1|Kapitel~1|Eins"]);
    }

    #[test]
    fn without_numbering_only_the_mark_goes() {
        assert_eq!(of("# A {-}\n\n## B\n", Numbering::None, false), ["||A", "||B"]);
    }

    #[test]
    fn a_title_without_a_number_leaves_the_sections_theirs() {
        assert_eq!(of("# Title {-}\n\n## A\n\n### a\n\n## B\n", Numbering::Sections, false), ["||Title", "1||A", "1.1||a", "2||B"]);
    }

    #[test]
    fn text_before_a_list_leaves_the_number() {
        assert_eq!(of("# Index\n\nThe terms:\n\n//index\n", Numbering::Sections, false), ["1||Index"]);
    }

    #[test]
    fn the_anchor_has_no_mark() {
        for s in ["# On *two* {-}\n", "# On two {-}\n"] {
            let mut t = Parser::parse(s).resolve();
            t.each_in_order(|t| {
                if let Tree::Heading(b, ..) = t {
                    assert_eq!(plain_heading(b), "On two");
                }
            });
            t.dispose();
        }
    }
}
