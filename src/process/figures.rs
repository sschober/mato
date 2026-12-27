//! numbered figures and tables. A picture with a name at the end of its
//! caption, `![A page/page/](page.svg)`, is "Figure 1: A page", and
//! `[figure #](#page)` leads to it (see `page_refs`). A table and a
//! diagram get their caption from a paragraph below them that starts with
//! a colon: `: Prices/prices/`. Without a name there is no number. Behind it
//! may stand where it goes, `: Prices/prices/|top`.

use crate::config::Config;
use crate::diagram;
use crate::lang::Lang;
use crate::parser::split_heading_anchor;
use crate::process::image_converter::{caption_place, Place};
use crate::process::page_refs::merged;
use crate::syntax::{lit, Figure, Tree};
use crate::{m_trc, Process};
use std::collections::VecDeque;

#[derive(Debug)]
pub struct Figures {
    lang: Lang,
    figures: u32,
    tables: u32,
    equations: u32,
    /// "2." where the chapters have numbers
    chapter: String,
}

pub fn new(config: &Config) -> Box<dyn Process> {
    Box::new(Figures { lang: Lang::of(&config.lang).unwrap_or_default(), figures: 0, tables: 0, equations: 0, chapter: String::new() })
}

/// the names that a document's figures, tables and formulas will have, in
/// order: what [`Figures`] finds, from the tree as it was parsed
#[must_use]
pub fn names(tree: &Tree) -> Vec<String> {
    let mut out = Vec::new();
    figure_names(tree, &mut out);
    out
}

/// (goes where [`Figures::walk`] goes)
fn figure_names(t: &Tree, out: &mut Vec<String>) {
    match t.meant() {
        Tree::Document(b) | Tree::List(b, _) | Tree::OrderedList(b, ..) | Tree::ListItem(b, _) | Tree::BlockQuote(_, b) => figure_names(b, out),
        t @ Tree::Cat(..) => {
            let parts = t.meant_parts();
            let mut i = 0;
            while i < parts.len() {
                let p = parts[i];
                i += 1;
                let found = if takes_caption(p) { caption_after(parts.len() - i, |k| parts[i + k]) } else { None };
                let Some((from, to)) = found else {
                    figure_names(p, out);
                    continue;
                };
                let caption = &parts[i + from..i + to];
                out.extend(name_at_end(caption, true));
                label_names(p, out);
                caption.iter().for_each(|c| label_names(c, out));
                i += to;
            }
        }
        // (a picture that is a link)
        Tree::HyperRef(b, _) if matches!(b.meant(), Tree::Image(..)) => figure_names(b, out),
        Tree::Image(caption, path, size) => {
            out.extend(name_at_end(&caption.meant_parts(), false));
            [caption, path, size].into_iter().for_each(|t| label_names(t, out));
        }
        t => label_names(t, out),
    }
}

/// the names of the formulas in `t`
fn label_names(t: &Tree, out: &mut Vec<String>) {
    let mut stack = vec![t];
    while let Some(t) = stack.pop() {
        if let Tree::Math(m) = t {
            out.extend(m.labels.iter().filter(|l| !l.name.is_empty()).map(|l| l.name.clone()));
        }
        stack.extend(t.children().into_iter().rev());
    }
}

/// the name that [`split_name`] finds in a caption; `colon`: one below a table,
/// which starts with that
fn name_at_end(caption: &[&Tree], colon: bool) -> Option<String> {
    // the text at the end, and whether there was some before it
    let (mut end, mut first, mut texts) = (None::<String>, true, 0);
    for p in caption {
        match only_text(p) {
            Some(s) => match &mut end {
                Some(e) => e.push_str(&s),
                None => {
                    texts += 1;
                    first = texts == 1;
                    end = Some(s);
                }
            },
            None => end = None,
        }
    }
    let end = end?;
    let end = if colon && first { end.trim_start_matches(':').trim_start() } else { &end };
    let end = caption_place(end).filter(|_| colon).map_or(end, |(text, _)| text);
    let (_, name) = split_heading_anchor(end.trim_end());
    (!name.is_empty()).then(|| name.to_string())
}

/// the text of a part of a caption if it is nothing else
pub(super) fn only_text(t: &Tree) -> Option<String> {
    match t.meant() {
        Tree::Literal(s) => Some(s.clone()),
        Tree::LineBreak() => Some(" ".into()),
        t @ Tree::Cat(..) => t.meant_parts().into_iter().map(only_text).collect(),
        _ => None,
    }
}

impl Process for Figures {
    fn process(&mut self, exp: Tree) -> Tree {
        m_trc!("{:?}", self);
        (self.figures, self.tables, self.equations) = (0, 0, 0);
        self.chapter.clear();
        self.walk(exp)
    }
}

impl Figures {
    fn walk(&mut self, t: Tree) -> Tree {
        match t {
            Tree::Document(b) => Tree::Document(Box::new(self.walk(*b))),
            Tree::Cat(..) => self.chain(t),
            Tree::List(b, l) => Tree::List(Box::new(self.walk(*b)), l),
            Tree::OrderedList(b, l, n) => Tree::OrderedList(Box::new(self.walk(*b)), l, n),
            Tree::ListItem(b, l) => Tree::ListItem(Box::new(self.walk(*b)), l),
            Tree::BlockQuote(k, b) => Tree::BlockQuote(k, Box::new(self.walk(*b))),
            Tree::Math(mut m) if !m.labels.is_empty() => {
                for l in m.labels.iter_mut().filter(|l| l.number.is_empty()) {
                    self.equations += 1;
                    l.number = format!("{}{}", self.chapter, self.equations);
                }
                Tree::Math(m)
            }
            Tree::HyperRef(b, url) if matches!(b.meant(), Tree::Image(..)) => Tree::HyperRef(Box::new(self.walk(*b)), url),
            Tree::Image(caption, path, size) => self.image(*caption, path, size),
            Tree::Heading(b, l, n) => {
                if let Tree::HeadingNumber(number, label) = b.cat_parts()[0] {
                    if !label.is_empty() {
                        (self.figures, self.tables, self.equations) = (0, 0, 0);
                        self.chapter = format!("{number}.");
                    }
                }
                Tree::Heading(b, l, n)
            }
            t => t,
        }
    }

    #[inline(never)]
    fn chain(&mut self, t: Tree) -> Tree {
        let mut parts: VecDeque<Tree> = t.into_cat_parts().into();
        let mut out = Vec::with_capacity(parts.len());
        while let Some(p) = parts.pop_front() {
            let found = if takes_caption(&p) { caption_after(parts.len(), |i| &parts[i]) } else { None };
            let Some((from, to)) = found else {
                out.push(self.walk(p));
                continue;
            };
            let text = joined(parts.drain(..to).skip(from));
            out.push(self.captioned(p, text));
        }
        joined(out.into_iter())
    }

    /// a picture whose caption ends with a name; its caption has the number
    #[inline(never)]
    fn image(&mut self, caption: Tree, path: Box<Tree>, size: Box<Tree>) -> Tree {
        let (caption, name) = split_name(merged(on_one_line(caption)));
        if name.is_empty() {
            return Tree::Image(Box::new(caption), path, size);
        }
        let (number, label) = self.number(false);
        let caption = labelled(&label, caption);
        Tree::Figure(Box::new(Figure { body: Tree::Image(Box::new(caption), path, size), caption: Tree::Empty(), name, number, label, place: Place::Flow }))
    }

    #[inline(never)]
    fn captioned(&mut self, body: Tree, text: Tree) -> Tree {
        let (caption, place) = split_place(without_colon(merged(on_one_line(text))));
        let (mut caption, name) = split_name(caption);
        let (mut number, mut label) = (String::new(), String::new());
        if !name.is_empty() {
            (number, label) = self.number(matches!(body, Tree::Table(_)));
            caption = labelled(&label, caption);
        }
        Tree::Figure(Box::new(Figure { body, caption, name, number, label, place }))
    }

    /// the next number, and what it is called
    fn number(&mut self, table: bool) -> (String, String) {
        let (count, word) = if table {
            (&mut self.tables, self.lang.pick(["Table", "Tabelle", "Tableau", "Tabla", "Tabella", "Tabel"]))
        } else {
            (&mut self.figures, self.lang.pick(["Figure", "Abbildung", "Figure", "Figura", "Figura", "Figuur"]))
        };
        *count += 1;
        let number = format!("{}{count}", self.chapter);
        let label = format!("{word}\u{a0}{number}");
        (number, label)
    }
}

fn joined(mut parts: impl Iterator<Item = Tree>) -> Tree {
    let first = parts.next().unwrap_or(Tree::Empty());
    parts.fold(first, Tree::cat)
}

/// the ends of the source's lines are spaces in a caption
fn on_one_line(mut t: Tree) -> Tree {
    t.each(|t| {
        if matches!(t, Tree::LineBreak()) {
            *t = lit(" ");
        }
    });
    t
}

fn labelled(label: &str, caption: Tree) -> Tree {
    if matches!(&caption, Tree::Empty()) {
        lit(label)
    } else {
        lit(&format!("{label}: ")).cat(caption)
    }
}

pub(super) fn takes_caption(t: &Tree) -> bool {
    match t {
        Tree::Table(_) | Tree::Diagram(_) => true,
        Tree::CodeBlock(kind, _) => diagram::is_diagram(kind),
        _ => false,
    }
}

/// the paragraph right after a table when it is its caption: where it
/// starts and ends, among the `n` parts behind the table, which `part` gives
pub(super) fn caption_after<'a>(n: usize, part: impl Fn(usize) -> &'a Tree) -> Option<(usize, usize)> {
    let from = (0..n).position(|i| !is_gap(part(i)))?;
    let Tree::Literal(s) = part(from).meant() else { return None };
    if !s.starts_with(": ") {
        return None;
    }
    let mut to = (from..n).find(|i| ends_paragraph(part(*i))).unwrap_or(n);
    while is_gap(part(to - 1)) {
        to -= 1;
    }
    Some((from, to))
}

/// nothing but line ends
fn is_gap(t: &Tree) -> bool {
    match t.meant() {
        Tree::LineBreak() | Tree::Paragraph() | Tree::Empty() => true,
        t @ Tree::Cat(..) => t.meant_parts().into_iter().all(is_gap),
        _ => false,
    }
}

fn ends_paragraph(t: &Tree) -> bool {
    match t.meant() {
        t @ Tree::Cat(..) => t.meant_parts().into_iter().any(ends_paragraph),
        Tree::Paragraph() | Tree::Heading(..) | Tree::List(..) | Tree::OrderedList(..) | Tree::BlockQuote(..) | Tree::Table(_)
        | Tree::CodeBlock(..) | Tree::Diagram(_) | Tree::Image(..) | Tree::PassThrough(_) | Tree::Rule => true,
        _ => false,
    }
}

fn without_colon(t: Tree) -> Tree {
    let mut first = true;
    t.map_cat_parts(|p| match p {
        Tree::Literal(s) if std::mem::take(&mut first) => match s.trim_start_matches(':').trim_start() {
            "" => Tree::Empty(),
            s => lit(s),
        },
        p => p,
    })
}

/// a caption and the name at its end, as headings have it
fn split_name(t: Tree) -> (Tree, String) {
    split_end(t, |s| Some(split_heading_anchor(s.trim_end())).filter(|(_, n)| !n.is_empty()).map(|(text, n)| (text, n.to_string())))
}

/// a caption and the place behind it, `Prices/prices/|top`
fn split_place(t: Tree) -> (Tree, Place) {
    split_end(t, caption_place)
}

/// a caption without what `end` finds at the end of its text
fn split_end<T: Default>(t: Tree, end: impl Fn(&str) -> Option<(&str, T)>) -> (Tree, T) {
    let mut parts = t.into_cat_parts();
    let mut found = T::default();
    if let Some(Tree::Literal(s)) = parts.last_mut() {
        if let Some((text, f)) = end(s) {
            found = f;
            let text = text.trim_end().to_string();
            if text.is_empty() {
                parts.pop();
            } else {
                *s = text;
            }
        }
    }
    (joined(parts.into_iter()), found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Parser;
    use crate::process::anchors::plain;

    #[test]
    fn numbers_start_again_in_each_chapter() {
        let config = Config { numbering: crate::config::Numbering::Chapters, lang: "en".into(), ..Config::default() };
        let text = "![a/a/](a.png)\n\n# One\n\n![b/b/](a.png)\n\n![c/c/](a.png)\n\n# Two\n\n## Part\n\n![d/d/](a.png)\n\n| x |\n|---|\n| y |\n\n: T/t/\n";
        let mut t = crate::process::numbering::new(&config).process(Parser::parse(text).resolve());
        t = new(&config).process(t);
        let mut out = Vec::new();
        t.each_in_order(|t| {
            if let Tree::Figure(f) = t {
                out.push(f.label.replace('\u{a0}', " "));
            }
        });
        t.dispose();
        assert_eq!(out, ["Figure 1", "Figure 1.1", "Figure 1.2", "Figure 2.1", "Table 2.1"]);
    }

    /// each figure as "label|name|caption"
    fn of(text: &str, german: bool) -> Vec<String> {
        let mut t = Figures { lang: if german { Lang::De } else { Lang::En }, figures: 0, tables: 0, equations: 0, chapter: String::new() }.process(Parser::parse(text).resolve());
        let mut out = Vec::new();
        t.each_in_order(|t| {
            if let Tree::Figure(f) = t {
                let caption = if let Tree::Image(c, ..) = &f.body { plain(c) } else { plain(&f.caption) };
                out.push(format!("{}|{}|{caption}", f.label, f.name).replace('\u{a0}', "~"));
            }
        });
        out
    }

    /// the names as the numbered figures have them
    fn names_when_numbered(text: &str) -> Vec<String> {
        let mut tree = Figures { lang: Lang::En, figures: 0, tables: 0, equations: 0, chapter: String::new() }.process(Parser::parse(text).resolve());
        let mut out = Vec::new();
        tree.each_in_order(|t| match t {
            Tree::Figure(f) if !f.name.is_empty() => out.push(f.name.clone()),
            Tree::Math(m) => out.extend(m.labels.iter().filter(|l| !l.name.is_empty()).map(|l| l.name.clone())),
            _ => {}
        });
        tree.dispose();
        out
    }

    #[test]
    fn names_are_those_of_the_numbered_figures() {
        let captions = [
            "A/a/", "*A*/a/", "A *b/a/*", "/a/", ": /a/", ":/a/", "A\nb/a/", "*A*\n/a/", "A\n*b*", "A /a/ b", "A/a b/", "A \\& b/a/", "A `x`/a/", "`x/a/`", "[l](#x)/a/",
            "A $x$/a/", "$$x \\label{m}$$/a/", "A^[note]/a/", "A/a/ ", "Ä/ä/", "", "A -- b.../a/", "\"A\"/a/", "~~A~~/a/", "A/b/c/", "a: *b*: :/c/", "*b*: /c/",
        ];
        let mut found = 0;
        for c in captions {
            for text in [
                format!("![{c}](p.png)\n\nText.\n"),
                format!("- one\n- ![{c}](p.png)\n\n> ![{c}](p.png)\n"),
                format!("Text ![{c}](p.png) and *![{c}](p.png)*.\n"),
                format!("{TABLE}\n: {c}\n\nText.\n"),
                format!("{TABLE}: {c}\n\n{TABLE}\n\n\n: {c}\n# T/t/\n"),
                format!("```pikchr\nbox\n```\n\n: {c}\n\n![B/b/](p.png)\n"),
                format!("> {TABLE}\n: {c}\n\n$$x \\label{{n}}$$\n"),
                format!("| $$x \\label{{n}}$$ |\n|---|\n| 1 |\n\n: {c}\n"),
            ] {
                let tree = Parser::parse(&text);
                let names = names(&tree);
                assert_eq!(names, names_when_numbered(&text), "{text}");
                found += names.len();
            }
        }
        assert!(found > 200, "{found}");
        for text in [include_str!("../../docs/syntax.md"), include_str!("../../docs/showcase.md")] {
            assert_eq!(names(&Parser::parse(text)), names_when_numbered(text));
        }
    }

    const TABLE: &str = "| a |\n|---|\n| 1 |\n";

    #[test]
    fn pictures_with_a_name_are_numbered() {
        let text = "![One *thing*/one/](a.svg)\n\n![No name](b.svg)\n\n- ![Two a_b/two-2/|20x20](c.svg)\n\n![/three/](d.svg)\n";
        assert_eq!(of(text, false), ["Figure~1|one|Figure~1: One thing", "Figure~2|two-2|Figure~2: Two a_b", "Figure~3|three|Figure~3"]);
        assert_eq!(of("![Eins/e/](a.svg)", true), ["Abbildung~1|e|Abbildung~1: Eins"]);
    }

    #[test]
    fn tables_and_diagrams_have_a_caption_below() {
        assert_eq!(of(&format!("{TABLE}\n: The *prices*\nof today/prices/\n\nText.\n"), false).len(), 1);
        assert_eq!(of(&format!("{TABLE}: Prices/p/\n\n{TABLE}\n: Plain\n\n{TABLE}\n: More/m/"), false), ["Table~1|p|Table~1: Prices", "||Plain", "Table~2|m|Table~2: More"]);
        assert_eq!(of(&format!("```pikchr\nbox\n```\n\n: A box/b/\n\n{TABLE}\n: T/t/\n"), true), ["Abbildung~1|b|Abbildung~1: A box", "Tabelle~1|t|Tabelle~1: T"]);
    }

    #[test]
    fn a_place_is_no_part_of_the_caption() {
        let places = |text: &str| {
            let mut t = Figures { lang: Lang::En, figures: 0, tables: 0, equations: 0, chapter: String::new() }.process(Parser::parse(text).resolve());
            let mut out = Vec::new();
            t.each_in_order(|t| if let Tree::Figure(f) = t { out.push(format!("{}|{}|{}", f.place.name(), f.name, plain(&f.caption)).replace('\u{a0}', "~")) });
            out
        };
        assert_eq!(places(&format!("{TABLE}\n: The *prices*/p/|top\n")), ["top|p|Table~1: The prices"]);
        assert_eq!(places(&format!("{TABLE}: Prices | bottom\n")), ["bottom||Prices"]);
        assert_eq!(places(&format!("{TABLE}\n: *Prices*|page\n\n{TABLE}\n: |here\n")), ["page||Prices", "here||"]);
        assert_eq!(places(&format!("{TABLE}\n: a|b\n\n{TABLE}\n: a\\|top\n")), ["||a|b", "||a|top"]);
        assert_eq!(places("```pikchr\nbox\n```\n\n: B/b/|bottom\n"), ["bottom|b|Figure~1: B"]);
        assert_eq!(names(&Parser::parse(&format!("{TABLE}\n: A/a/|top\n"))), ["a"]);
    }

    #[test]
    fn a_caption_goes_on_in_the_next_line() {
        assert_eq!(of("![One *two\nthree*\nfour/f/](a.svg)", false), ["Figure~1|f|Figure~1: One two three four"]);
        assert_eq!(of(&format!("{TABLE}\n: One *two\nthree*\nfour/t/\n"), false), ["Table~1|t|Table~1: One two three four"]);
    }

    #[test]
    fn other_paragraphs_are_text() {
        for text in [format!("{TABLE}\nText: x/y/\n"), format!("{TABLE}\nText.\n\n: a/b/\n"), "Text\n\n: a/b/\n".into(), format!("{TABLE}\n:-) a/b/\n")] {
            assert!(of(&text, false).is_empty(), "{text}");
        }
    }

    #[test]
    fn the_text_after_a_caption_stays() {
        let mut t = Figures { lang: Lang::En, figures: 0, tables: 0, equations: 0, chapter: String::new() }.process(Parser::parse(&format!("{TABLE}\n: Cap/c/\n\nAfter.\n")).resolve());
        let mut seen = false;
        t.each(|t| seen |= matches!(t, Tree::Literal(s) if s == "After."));
        assert!(seen);
    }
}
