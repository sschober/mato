//! page numbers in links, `[page #](#name)`, those of figures and tables,
//! `[figure #](#name)`, and the table of contents,
//! `//toc`, with the lists of figures and tables, `//figures` and
//! `//tables`. The numbers are known only when the pages are set (see
//! `typeset`); a web page has none, there the link names the heading.

use crate::process::anchors::plain;
use crate::syntax::{lit, Tree, TocEntry};
use crate::{m_trc, Process};
use std::collections::HashMap;

#[derive(Debug)]
pub struct PageRefs {
    web: bool,
}

/// what a link leads to
enum Target {
    /// a heading: its number, or "", and its text
    Heading(String, String),
    /// a figure: its number, and "Figure 1"
    Figure(String, String),
}

/// `web`: for a page without page numbers
pub fn new(web: bool) -> Box<dyn Process> {
    Box::new(PageRefs { web })
}

/// the levels a table of contents has unless it says
const DEPTH: u8 = 3;

/// `toc` or `toc 2`: how many levels of headings it lists
#[must_use]
pub fn toc_command(line: &str) -> Option<Result<u8, String>> {
    match line.split_whitespace().collect::<Vec<_>>()[..] {
        ["toc"] => Some(Ok(DEPTH)),
        ["toc", n] => Some(match n.parse() {
            Ok(n @ 1..=6) => Ok(n),
            _ => Err(format!("'//toc {n}': the levels of headings to list are a number from 1 to 6")),
        }),
        ["toc", ..] => Some(Err(format!("'//{line}': only the number of levels can follow"))),
        _ => None,
    }
}

/// `figures` or `tables`: the list of those with a number
fn list_command(line: &str) -> Option<bool> {
    match line.trim() {
        "figures" => Some(false),
        "tables" => Some(true),
        _ => None,
    }
}

/// what stands in the list of figures: the caption without "Figure 1: "
fn listed(f: &crate::syntax::Figure) -> TocEntry {
    let caption = match &f.body {
        Tree::Image(own, ..) if matches!(f.caption, Tree::Empty()) => own,
        _ => &f.caption,
    };
    let mut text = merged(entry(caption));
    let mut first = true;
    text.each_in_order(|t| {
        if let Tree::Literal(s) = t {
            if std::mem::take(&mut first) {
                let rest = s.strip_prefix(f.label.as_str()).map(|r| r.trim_start_matches(':').trim_start().to_string());
                *s = rest.unwrap_or_else(|| s.clone());
            }
        }
    });
    // (not level 0: these are no chapters)
    TocEntry { anchor: f.name.clone(), level: 1, text, number: f.number.clone() }
}

impl Process for PageRefs {
    fn process(&mut self, mut exp: Tree) -> Tree {
        m_trc!("{:?}", self);
        let (mut wanted, mut toc, mut lists) = (false, false, false);
        exp.each(|t| match t {
            Tree::DocRef(_, text) => wanted |= has_mark(text),
            Tree::PassThrough(line) => {
                toc |= toc_command(line).is_some();
                lists |= list_command(line).is_some();
            }
            _ => {}
        });
        if !wanted && !toc && !lists {
            return exp;
        }
        let mut titles: HashMap<String, Target> = HashMap::new();
        // those after the table (there is one: the first)
        let mut headings: Vec<TocEntry> = Vec::new();
        // figures, tables
        let mut listing = [Vec::new(), Vec::new()];
        let (mut begun, mut nameless) = (false, 0);
        exp.each_in_order(|t| match t {
            Tree::Heading(text, level, name) => {
                if toc && name.is_empty() {
                    nameless += 1;
                    *name = format!("heading:{nameless}");
                }
                titles.entry(name.clone()).or_insert_with(|| Target::Heading(number_of(text), plain(text).trim().to_string()));
                if begun {
                    headings.push(TocEntry { anchor: name.clone(), level: *level, text: entry(text), number: number_of(text) });
                }
            }
            Tree::Figure(f) if !f.name.is_empty() => {
                titles.entry(f.name.clone()).or_insert_with(|| Target::Figure(f.number.clone(), f.label.clone()));
                if lists {
                    listing[usize::from(matches!(f.body, Tree::Table(_)))].push(listed(f));
                }
            }
            Tree::Math(m) => {
                for l in m.labels.iter().filter(|l| !l.name.is_empty()) {
                    titles.entry(l.name.clone()).or_insert_with(|| Target::Figure(l.number.clone(), l.number.clone()));
                }
            }
            Tree::PassThrough(line) if toc_command(line).is_some() => begun = true,
            _ => {}
        });
        let mut headings = Some(headings);
        exp.each_in_order(|t| match t {
            Tree::DocRef(target, text) => {
                if let Some(to) = titles.get(target.as_str()).filter(|_| has_mark(text)) {
                    **text = merged(std::mem::replace(text, Tree::Empty()));
                    number(text, target, to, self.web);
                }
            }
            Tree::PassThrough(line) => {
                if let Some(depth) = toc_command(line) {
                    *t = headings.take().map_or(Tree::Empty(), |h| contents(h, depth.unwrap_or(DEPTH)));
                } else if let Some(tables) = list_command(line) {
                    let list = std::mem::take(&mut listing[usize::from(tables)]);
                    *t = if list.is_empty() { Tree::Empty() } else { Tree::Toc(list) };
                }
            }
            _ => {}
        });
        exp
    }
}

/// a heading's number
fn number_of(text: &Tree) -> String {
    match text.cat_parts()[0] {
        Tree::HeadingNumber(n, _) => n.clone(),
        _ => String::new(),
    }
}

/// the table of these headings, its levels counted from the highest there
/// is
fn contents(mut headings: Vec<TocEntry>, depth: u8) -> Tree {
    headings.retain(|e| e.level < depth);
    let Some(top) = headings.iter().map(|e| e.level).min() else { return Tree::Empty() };
    headings.iter_mut().for_each(|e| e.level -= top);
    Tree::Toc(headings)
}

/// a heading's text as it stands in the table: its emphasis, but no notes,
/// marks and links of its own
pub fn entry(t: &Tree) -> Tree {
    let inner = |b: &Tree| Box::new(entry(b));
    match t {
        Tree::Cat(..) => {
            let mut parts = t.cat_parts().into_iter().map(entry);
            let first = parts.next().expect("a chain has a first part");
            parts.fold(first, Tree::cat)
        }
        Tree::Literal(s) => Tree::Literal(s.clone()),
        Tree::EscapeLit(s) => Tree::EscapeLit(s.clone()),
        Tree::PreformattedLiteral(s) => Tree::PreformattedLiteral(s.clone()),
        Tree::Bold(b) => Tree::Bold(inner(b)),
        Tree::Italic(b) => Tree::Italic(inner(b)),
        Tree::BoldItalic(b) => Tree::BoldItalic(inner(b)),
        Tree::SmallCaps(b) => Tree::SmallCaps(inner(b)),
        Tree::InlineCode(b) => Tree::InlineCode(inner(b)),
        Tree::Quote(b) => Tree::Quote(inner(b)),
        Tree::Strike(b) => Tree::Strike(inner(b)),
        Tree::DocRef(_, b) | Tree::HyperRef(b, _) | Tree::Source(b, _) => entry(b),
        Tree::EmDash => Tree::EmDash,
        Tree::Math(m) => Tree::Math(m.clone()),
        Tree::EnDash => Tree::EnDash,
        Tree::SingleQuote(o) => Tree::SingleQuote(*o),
        Tree::LineBreak() | Tree::HardBreak => lit(" "),
        _ => Tree::Empty(),
    }
}

/// where in a piece of text a `#` stands by itself
fn mark(s: &str) -> Option<usize> {
    s.match_indices('#').map(|(i, _)| i).find(|&i| {
        let before = s[..i].chars().next_back();
        let after = s[i + 1..].chars().next();
        before.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '\u{2013}'))
            && after.is_none_or(|c| c.is_whitespace() || matches!(c, ')' | ']' | '.' | ',' | ';' | ':' | '!' | '?'))
    })
}

/// is there such a `#` in a link's text (the parser leaves it as a literal
/// of its own)
fn has_mark(text: &Tree) -> bool {
    match text {
        Tree::Literal(s) => mark(s).is_some(),
        Tree::Cat(..) => {
            let mut run = String::new();
            for p in text.cat_parts() {
                if let Tree::Literal(s) = p {
                    run.push_str(s);
                } else if mark(&run).is_some() || has_mark(p) {
                    return true;
                } else {
                    run.clear();
                }
            }
            mark(&run).is_some()
        }
        Tree::Bold(b) | Tree::Italic(b) | Tree::BoldItalic(b) | Tree::Quote(b) => has_mark(b),
        _ => false,
    }
}

/// the literals next to each other made one
pub fn merged(t: Tree) -> Tree {
    let inner = |b: Box<Tree>| Box::new(merged(*b));
    match t {
        Tree::Cat(..) => {
            let mut parts: Vec<Tree> = Vec::new();
            for p in t.into_cat_parts() {
                match (parts.last_mut(), merged(p)) {
                    (Some(Tree::Literal(a)), Tree::Literal(b)) => a.push_str(&b),
                    (_, p) => parts.push(p),
                }
            }
            let mut parts = parts.into_iter();
            let first = parts.next().expect("a chain has a first part");
            parts.fold(first, Tree::cat)
        }
        Tree::Bold(b) => Tree::Bold(inner(b)),
        Tree::Italic(b) => Tree::Italic(inner(b)),
        Tree::BoldItalic(b) => Tree::BoldItalic(inner(b)),
        Tree::Quote(b) => Tree::Quote(inner(b)),
        t => t,
    }
}

/// puts the number, or on the web the heading, in place of the first mark
/// in a link's text
fn number(text: &mut Tree, target: &str, to: &Target, web: bool) {
    let title = match to {
        Target::Heading(_, title) | Target::Figure(_, title) => title.as_str(),
    };
    let (Target::Heading(own, _) | Target::Figure(own, _)) = to;
    let named = web && !title.is_empty() && plain(text).to_lowercase().contains(&title.to_lowercase());
    let mut done = false;
    text.each_in_order(|t| {
        let Tree::Literal(s) = t else { return };
        let Some(at) = mark(s).filter(|_| !done) else { return };
        done = true;
        let (before, after) = (&s[..at], &s[at + 1..]);
        let of_page = without_word(before).len() < before.len();
        *t = if !own.is_empty() && !of_page {
            // the same on paper and on the web
            let before = before.strip_suffix(' ').filter(|b| !b.is_empty()).map_or(before.to_string(), |b| format!("{b}\u{a0}"));
            lit(&format!("{before}{own}{after}"))
        } else if !web {
            // the number stays with the word before it
            let before = match before.strip_suffix(' ') {
                Some(b) if !b.is_empty() => format!("{b}\u{a0}"),
                _ => before.to_string(),
            };
            join(&before, Tree::PageNumber(target.to_string()), after)
        } else if named {
            // "Fonts (p. #)" already says where
            let before = without_word(before).trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | '[' | ';' | ':'));
            lit(&format!("{before}{}", after.trim_start_matches([')', ']'])))
        } else if let Target::Figure(_, label) = to {
            lit(&format!("{}{label}{after}", without_word(before)))
        } else {
            join(without_word(before), Tree::Quote(Box::new(lit(title))), after)
        };
    });
}

fn join(before: &str, mid: Tree, after: &str) -> Tree {
    let head = if before.is_empty() { mid } else { lit(before).cat(mid) };
    if after.is_empty() { head } else { head.cat(lit(after)) }
}

/// without the word for a page at the end
fn without_word(s: &str) -> &str {
    let t = s.trim_end();
    let start = t.rfind(|c: char| c.is_whitespace() || c == '(').map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8));
    if matches!(t[start..].to_lowercase().as_str(), "page" | "p." | "pg." | "seite" | "s.") {
        &t[..start]
    } else {
        s
    }
}

/// what is wrong with the document's table of contents: the line and the
/// message
#[must_use]
pub fn check(tree: &mut Tree) -> Vec<(String, String)> {
    let mut out = Vec::new();
    // the table, until there is a heading for it
    let mut open: Option<(String, u8)> = None;
    let (mut tables, mut again) = (0, None);
    tree.each_in_order(|t| match t {
        Tree::PassThrough(line) => {
            let Some(depth) = toc_command(line) else { return };
            tables += 1;
            if tables > 1 {
                again.get_or_insert_with(|| format!("//{line}"));
                return;
            }
            open = Some((format!("//{line}"), *depth.as_ref().unwrap_or(&DEPTH)));
            if let Err(message) = depth {
                out.push((format!("//{line}"), message));
            }
        }
        Tree::Heading(_, level, _) => {
            open.take_if(|(_, depth)| *level < *depth);
        }
        _ => {}
    });
    out.extend(open.map(|(line, _)| (line, "no headings after this table of contents to list in it".to_string())));
    out.extend(again.map(|line| (line, format!("{tables} '//toc' lines: only the first is a table of contents, the others are left out"))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Parser;

    fn show(t: &Tree) -> String {
        match t {
            Tree::Document(b) | Tree::Source(b, _) => show(b),
            Tree::Cat(..) => t.cat_parts().into_iter().map(show).collect(),
            Tree::Literal(s) | Tree::EscapeLit(s) => s.replace('\u{a0}', "~"),
            Tree::Italic(b) => format!("_{}_", show(b)),
            Tree::InlineCode(b) => format!("`{}`", show(b)),
            Tree::Quote(b) => format!("“{}”", show(b)),
            Tree::DocRef(_, b) => format!("{{{}}}", show(b)),
            Tree::PageNumber(n) => format!("<{n}>"),
            Tree::Toc(e) => e.iter().map(|e| format!("|{}{} {}", "-".repeat(e.level.into()), show(&e.text), e.anchor)).collect(),
            _ => String::new(),
        }
    }

    fn run(text: &str, web: bool) -> String {
        let t = crate::process::anchors::new().process(Parser::parse(text).resolve());
        show(&PageRefs { web }.process(t))
    }

    /// a link's text to the heading "The Fonts"
    fn link(text: &str, web: bool) -> String {
        let all = run(&format!("{text}\n\n# The Fonts/f/\n"), web);
        all.trim().to_string()
    }

    #[test]
    fn the_number_of_a_page() {
        assert_eq!(link("See [page #](#f).", false), "See {page~<f>}.");
        assert_eq!(link("[#](#f)", false), "{<f>}");
        assert_eq!(link("[The Fonts (S. #)](#f)", false), "{The Fonts (S.~<f>)}");
        assert_eq!(link("[*see* page #, there](#f)", false), "{_see_ page~<f>, there}");
    }

    #[test]
    fn other_signs_stay() {
        for text in ["[issue #3](#f)", "[C# here](#f)", "[page #](#nowhere)", "[page #](https://example.org)"] {
            assert!(!link(text, false).contains('<'), "{text}");
        }
        assert!(!link("[page \\#](#f)", false).contains('<'));
    }

    #[test]
    fn on_the_web_the_heading() {
        assert_eq!(link("See [page #](#f).", true), "See {“The Fonts”}.");
        assert_eq!(link("[see p. # there](#f)", true), "{see “The Fonts” there}");
        assert_eq!(link("[The Fonts (S. #)](#f)", true), "{The Fonts}");
        assert_eq!(link("[the fonts, page #](#f)", true), "{the fonts}");
        assert_eq!(link("[#](#f)", true), "{“The Fonts”}");
    }

    #[test]
    fn the_number_of_a_figure() {
        let show = |text: &str, web| {
            let config = crate::config::Config::default();
            let t = crate::process::figures::new(&config).process(Parser::parse(&format!("{text}\n\n![A/a/](a.svg)\n\n![B/b/](b.svg)\n")).resolve());
            show(&PageRefs { web }.process(t)).split("\n").next().unwrap().trim().to_string()
        };
        for web in [false, true] {
            assert_eq!(show("See [fig. #](#b) and [#](#a).", web), "See {fig.~2} and {1}.");
        }
        assert_eq!(show("[figure # on page #](#b)", false), "{figure~2 on page #}");
        assert_eq!(show("On [page #](#b).", false), "On {page~<b>}.");
        assert_eq!(show("On [page #](#b).", true).replace("Abbildung", "Figure"), "On {Figure~2}.");
    }

    #[test]
    fn a_table_of_what_follows() {
        let text = "# Book\n\n//toc\n\n## One *two*^(Note.)\n\n### `code`\n\n#### Deep\n\n## [Link](https://example.org)\n";
        assert!(run(text, false).contains("|One _two_ one-two|-`code` code|Link link"), "{}", run(text, false));
        assert!(!run(text, false).contains("|Book") && !run(text, false).contains("-Deep"));
        let text = text.replace("//toc", "//toc 2");
        assert!(run(&text, false).contains("|One _two_ one-two|Link link"), "{}", run(&text, false));
    }

    #[test]
    fn a_heading_without_a_name_gets_one() {
        assert!(run("//toc\n\n# ???\n", false).contains("|??? heading:1"));
    }

    #[test]
    fn what_is_wrong() {
        let of = |t: &str| check(&mut Parser::parse(t)).into_iter().map(|(at, m)| format!("{at}: {m}")).collect::<Vec<_>>();
        assert!(of("//toc\n\n# A\n").is_empty());
        assert!(of("# A\n\n//toc\n")[0].starts_with("//toc: no headings after"));
        assert!(of("//toc 1\n\n## A\n")[0].starts_with("//toc 1: no headings after"));
        assert!(of("//toc all\n\n# A\n")[0].contains("from 1 to 6"));
        assert!(of("//toc\n\n# A\n\n//toc\n\n# B\n")[0].contains("only the first"));
        assert_eq!(run("//toc\n\n# A\n\n//toc\n\n# B\n", false).matches('|').count(), 2);
    }
}
