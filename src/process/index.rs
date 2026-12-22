//! the index of a book: `#(line breaking)` marks a term, and `//index`
//! becomes the list of them with their pages. The pages are known only when
//! they are set (see `typeset`); a web page names the sections instead.

use crate::process::anchors::plain;
use crate::process::bibliography::sorting;
use crate::process::page_refs::entry;
use crate::syntax::{IndexEntry, IndexPlace, Tree};
use crate::{m_trc, Process};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Index {}

#[must_use]
pub fn new() -> Box<dyn Process> {
    Box::new(Index {})
}

/// `//index`
#[must_use]
pub fn index_command(line: &str) -> bool {
    line.split_whitespace().next() == Some("index")
}

/// one level of a term as it is sorted and told from others: as in a
/// dictionary, then without regard to case, which at the start of a sentence
/// means nothing
type Key = Vec<(String, String)>;

struct Term {
    text: Tree,
    /// as written, to choose between "Lines" and "lines"
    plain: String,
    places: Vec<IndexPlace>,
}

impl Process for Index {
    fn process(&mut self, mut exp: Tree) -> Tree {
        m_trc!("{:?}", self);
        let (mut marks, mut wanted) = (false, false);
        exp.each(|t| match t {
            Tree::IndexMark(..) => marks = true,
            Tree::PassThrough(line) => wanted |= index_command(line),
            _ => {}
        });
        if !marks && !wanted {
            return exp;
        }
        let mut terms: BTreeMap<Key, Term> = BTreeMap::new();
        let (mut section, mut n) = (None, 0);
        exp.each_in_order(|t| match t {
            Tree::Heading(text, ..) => section = Some(plain(text).trim().to_string()).filter(|s| !s.is_empty()),
            Tree::IndexMark(shown, levels) => {
                let shown = std::mem::replace(&mut **shown, Tree::Empty());
                let mut levels: Vec<Tree> = std::mem::take(levels).into_iter().map(|l| entry(&l.resolve())).collect();
                if levels.is_empty() {
                    levels.push(entry(&shown));
                }
                if !wanted {
                    *t = shown;
                    return;
                }
                n += 1;
                let anchor = format!("index:{n}");
                add(&mut terms, levels, IndexPlace { anchor: anchor.clone(), section: section.clone() });
                *t = shown.cat(Tree::Place(anchor));
            }
            _ => {}
        });
        // (one index, or its links would have two starts)
        let mut index = Some(list(terms));
        exp.each_in_order(|t| {
            if matches!(t, Tree::PassThrough(line) if index_command(line)) {
                *t = index.take().filter(|i| !i.is_empty()).map_or(Tree::Empty(), Tree::Index);
            }
        });
        exp
    }
}

/// adds a term at its place, and those above it
fn add(terms: &mut BTreeMap<Key, Term>, levels: Vec<Tree>, place: IndexPlace) {
    let mut key = Key::new();
    let mut last = None;
    for text in levels {
        let written = plain(&text).trim().to_string();
        key.push((sorting(&written), written.to_lowercase()));
        let term = terms.entry(key.clone()).or_insert_with(|| Term { text: Tree::Empty(), plain: String::new(), places: Vec::new() });
        let lower = |s: &str| s.starts_with(char::is_lowercase);
        if term.plain.is_empty() || lower(&written) && !lower(&term.plain) {
            term.text = text;
            term.plain = written;
        }
        last = Some(key.clone());
    }
    if let Some(term) = last.and_then(|k| terms.get_mut(&k)) {
        term.places.push(place);
    }
}

fn list(terms: BTreeMap<Key, Term>) -> Vec<IndexEntry> {
    let mut letter = None;
    terms
        .into_iter()
        .map(|(key, term)| {
            // signs and digits are one group
            let first = key[0].0.chars().next().filter(|c| c.is_alphabetic());
            let new_letter = letter.replace(first).is_some_and(|l| l != first);
            IndexEntry { level: u8::try_from(key.len() - 1).unwrap_or(u8::MAX), text: term.text, places: term.places, new_letter }
        })
        .collect()
}

/// what is wrong with the document's index: the line and the message
#[must_use]
pub fn check(tree: &mut Tree) -> Vec<(String, String)> {
    let (mut marks, mut lists) = (0, Vec::new());
    tree.each_in_order(|t| match t {
        Tree::IndexMark(..) => marks += 1,
        Tree::PassThrough(line) if index_command(line) => lists.push(format!("//{line}")),
        _ => {}
    });
    let mut out = Vec::new();
    match lists.first() {
        None if marks > 0 => out.push(("#(".to_string(), "terms marked for an index, but no line '//index' for it".to_string())),
        Some(at) if marks == 0 => out.push((at.clone(), "no terms marked for this index, as in '#(term)'".to_string())),
        Some(at) if lists.len() > 1 => out.push((at.clone(), format!("{} '//index' lines: only the first is an index, the others are left out", lists.len()))),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Parser;

    fn run(text: &str) -> Tree {
        new().process(Parser::parse(text).resolve())
    }

    fn text(text: &str) -> String {
        let Tree::Document(t) = run(text) else { panic!("no document") };
        plain(&t).trim().to_string()
    }

    /// the entries, `-` for each level, with their places
    fn index(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        run(text).each(|t| {
            if let Tree::Index(e) = t {
                out.extend(e.iter().map(|e| {
                    let places: Vec<&str> = e.places.iter().map(|p| p.anchor.strip_prefix("index:").unwrap()).collect();
                    format!("{}{}{} {}", if e.new_letter { "|" } else { "" }, "-".repeat(e.level.into()), plain(&e.text), places.join(",")).trim_end().to_string()
                }));
            }
        });
        out
    }

    #[test]
    fn terms_are_sorted_as_in_a_dictionary() {
        let text = "#(Zeile) #(Öffnung) #(ob) #(Zeile) #(= 3D) #(C++) #(C)\n\n//index\n";
        assert_eq!(index(text), ["3D 5", "|C 7", "C++ 6", "|ob 3", "Öffnung 2", "|Zeile 1,4"]);
    }

    #[test]
    fn a_capital_at_the_start_of_a_sentence_makes_no_other_term() {
        assert_eq!(index("#(Lines) and #(lines).\n\n//index\n"), ["lines 1,2"]);
        assert_eq!(index("#(lines) and #(Lines).\n\n//index\n"), ["lines 1,2"]);
    }

    #[test]
    fn terms_under_others() {
        let text = "#(Lines = line > breaking), x#(= line > *very* long)y #(= Knuth, Donald)\n\n//index\n";
        assert_eq!(index(text), ["Knuth, Donald 3", "|line", "-breaking 1", "-very long 2"]);
        assert_eq!(super::tests::text(text), "Lines, xy");
    }

    #[test]
    fn without_an_index_a_mark_is_its_text() {
        assert_eq!(format!("{:?}", run("a #(b) c")).matches("Place").count(), 0);
        assert_eq!(text("a #(b *c*) d#(= e)"), "a b c d");
        assert!(index("//index\n").is_empty());
    }

    #[test]
    fn what_is_no_mark() {
        for text in ["C#(x)", "#()", "#( )", "\\#(x)", "a #b (c)", "`#(x)`"] {
            let mut marks = 0;
            Parser::parse(text).each(|t| marks += usize::from(matches!(t, Tree::IndexMark(..))));
            assert_eq!(marks, 0, "{text}");
        }
    }

    #[test]
    fn what_is_wrong_with_an_index() {
        let of = |t: &str| check(&mut Parser::parse(t)).into_iter().map(|(at, m)| format!("{at}: {m}")).collect::<Vec<_>>();
        assert!(of("#(a)\n\n//index\n").is_empty() && of("text").is_empty());
        assert!(of("#(a)")[0].contains("no line"));
        assert!(of("//index\n")[0].contains("no terms"));
        assert!(of("#(a)\n\n//index\n\n//index\n")[0].contains("only the first"));
    }
}
