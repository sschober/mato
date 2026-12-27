//! checks on top of the parser's own diagnostics: things that parse fine
//! but will not come out as the author meant

use crate::parser::{Diagnostic, Included, Parsed, Parser};
use crate::process::{anchors, bibliography, figures, index, numbering, page_refs, placement};
use crate::typeset::PageStyle;
use std::rc::Rc;
use crate::syntax::Tree;
use std::collections::BTreeSet;

/// the names of the `//` commands
pub const COMMANDS: [&str; 10] = ["pagebreak", "space", "keep", "columns", "toc", "figures", "tables", "index", "bibliography", "include"];

/// ... and those they had once, which are read, too (`.hcode` has no effect)
const OLD_COMMANDS: [&str; 9] = [".NEWPAGE", ".bp", ".SP", ".sp", ".ALD", ".SPACE", ".ne", ".NEED", ".hcode"];

/// the keys mato reads in a document's meta data
pub const KEYS: [&str; 14] = ["title", "author", "lang", "style", "bibliography", "cover", "date", "source", "manual", "from", "to", "phone", "email", "info"];

/// all problems in `text`: parser diagnostics plus tree checks, by position
#[must_use]
pub fn lint(text: &str) -> Vec<Diagnostic> {
    lint_file(text, "")
}

/// like `lint`, for the text of the file `path`: its bibliography and the
/// files it includes are looked for from there
#[must_use]
pub fn lint_file(text: &str, path: &str) -> Vec<Diagnostic> {
    let Parsed { mut tree, diagnostics: mut diags, included } = if path.is_empty() {
        let (tree, diagnostics) = Parser::parse_with_diagnostics(text);
        Parsed { tree, diagnostics, included: Vec::new() }
    } else {
        Parser::parse_file(text, path)
    };
    let texts = Texts { text, included: &included };
    diags.extend(check_tree(&tree, texts));
    if !path.is_empty() {
        diags.extend(check_pictures(&tree, texts, path, true));
    }
    let setup = || crate::topdf::Job { input: path.into(), ..Default::default() }.setup_of(text).ok();
    diags.extend(check_citations(&mut tree, texts, path, || {
        // (the style sheet is read only if it matters)
        setup().is_some_and(|s| s.citations.in_notes())
    }));
    diags.extend(check_places(&tree, texts, || setup().map(|s| std::rc::Rc::new(s.style))));
    tree.dispose();
    sort(&mut diags, &included);
    diags
}

/// by position, those of the document first, then file by file
pub(crate) fn sort(diags: &mut [Diagnostic], included: &[Included]) {
    diags.sort_by_key(|d| (d.file.as_ref().map(|f| included.iter().position(|i| i.path == *f)), d.line, d.col));
}

/// the source of a document, for positions: its text, and those of the files
/// it includes
#[derive(Debug, Clone, Copy)]
pub struct Texts<'a> {
    pub text: &'a str,
    pub included: &'a [Included],
}

impl<'a> From<&'a str> for Texts<'a> {
    fn from(text: &'a str) -> Self {
        Texts { text, included: &[] }
    }
}

impl<'a> Texts<'a> {
    fn all(self) -> impl Iterator<Item = (Option<&'a str>, &'a str)> {
        std::iter::once((None, self.text)).chain(self.included.iter().map(|i| (Some(i.path.as_str()), i.text.as_str())))
    }

    /// a problem where `needle` is first (see `find`); if it is nowhere, at
    /// the document's beginning
    fn at(self, needle: &str, not_after: &str, message: String) -> Diagnostic {
        self.find(needle, not_after).map_or_else(
            || Diagnostic { line: 1, col: 1, message: message.clone(), file: None },
            |(file, line, col)| Diagnostic { line, col, message: message.clone(), file: file.map(Into::into) },
        )
    }

    /// a problem with a line that begins with `needle`
    fn at_line(self, needle: &str, message: String) -> Diagnostic {
        for (file, text) in self.all() {
            if let Some((n, l)) = text.lines().enumerate().find(|(_, l)| l.trim_start().starts_with(needle)) {
                return Diagnostic { line: n + 1, col: l.len() - l.trim_start().len() + 1, message, file: file.map(Into::into) };
            }
        }
        self.at(needle, "", message)
    }

    fn find(self, needle: &str, not_after: &str) -> Option<(Option<&'a str>, usize, usize)> {
        self.all().find_map(|(file, text)| find(text, needle, not_after).map(|(line, col)| (file, line, col)))
    }
}

/// citations of works that are not in the bibliography, what is wrong with
/// that, with a table of contents and an index; `in_notes`: do the works stand in
/// notes?
#[must_use]
pub fn check_citations(tree: &mut Tree, texts: Texts, path: &str, in_notes: impl FnOnce() -> bool) -> Vec<Diagnostic> {
    let mut found = bibliography::check(tree, path, in_notes);
    found.extend(page_refs::check(tree));
    found.extend(index::check(tree));
    found.into_iter().map(|(at, message)| texts.at(&at, "", message)).collect()
}

/// pictures, tables and diagrams that cannot go where they say; `page`: the
/// page they are set on, which is read only if there is one
#[must_use]
pub fn check_places(tree: &Tree, texts: Texts, page: impl FnOnce() -> Option<Rc<PageStyle>>) -> Vec<Diagnostic> {
    let placed = placement::placed(tree);
    if placed.is_empty() {
        return Vec::new();
    }
    let Some(page) = page() else { return Vec::new() };
    let mut written: Vec<_> = texts.all().flat_map(|(file, text)| placement::written(text).into_iter().map(move |w| (file, w))).collect();
    let mut out = Vec::new();
    for p in placed {
        // (the same one can be in a code block, too)
        let at = written.iter().position(|(_, w)| p.is(w)).map(|i| written.remove(i));
        if let Some(message) = p.problem(&page) {
            let (file, line, col) = at.map_or((None, 1, 1), |(file, w)| (file.map(Into::into), w.line, w.col));
            out.push(Diagnostic { line, col, message, file });
        }
    }
    out
}

/// pictures that are not there; `pdf`: or that mato cannot put into one, while a
/// browser may. `path`: the document, from where they are looked for
#[must_use]
pub fn check_pictures(tree: &Tree, texts: Texts, path: &str, pdf: bool) -> Vec<Diagnostic> {
    let mut w = Walk::default();
    w.walk(tree, false);
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for p in w.pictures.iter().filter(|p| seen.insert(p.as_str())) {
        let remote = p.contains("://") || p.starts_with("data:");
        if !pdf && (remote || p.starts_with('/')) {
            continue;
        }
        let file = crate::parent_dir(path).join(p);
        let lower = p.to_lowercase();
        let problem = if remote {
            "mato loads none from the web"
        } else if !file.exists() {
            "no such file"
        } else if pdf && !lower.ends_with(".pdf") && !lower.ends_with(".svg") && !crate::raster::is_raster(p) {
            "only PDF, SVG, PNG, JPEG, WebP and GIF can be embedded"
        } else {
            continue;
        };
        // (written in <>, in a reference's definition, or in an included
        // file, from where its path is another)
        let name = p.rsplit('/').next().unwrap_or(p);
        let ways = [format!("]({p}"), format!("](<{p}"), p.clone(), name.to_string()];
        let needle = ways.iter().find(|n| texts.find(n, "").is_some()).unwrap_or(&ways[0]);
        let mut d = texts.at(needle, "", format!("picture {p}: {problem}, {}", if pdf { "its space stays empty" } else { "left out by the browser" }));
        if needle.starts_with("](") {
            d.col += needle.len() - p.len();
        }
        out.push(d);
    }
    out
}

/// checks on a parsed tree; `texts` is its source, for positions
#[must_use]
pub fn check_tree(tree: &Tree, texts: Texts) -> Vec<Diagnostic> {
    let mut w = Walk::default();
    w.walk(tree, false);
    let mut diags = Vec::new();
    let mut anchors: BTreeSet<String> = anchors::names(&w.headings).into_iter().collect();
    for name in figures::names(tree) {
        if !anchors.insert(name.clone()) {
            let needles = [format!("/{name}/]"), format!("/{name}/|"), format!("/{name}/")];
            let needle = needles.iter().find(|n| texts.find(n, "").is_some()).unwrap_or(&needles[2]);
            diags.push(texts.at(needle, "", format!("a second '{name}': links lead to the first")));
        }
    }
    for target in &w.refs {
        if anchors::resolve(target, |n| anchors.contains(n)).is_none() {
            diags.push(texts.at(&format!("(#{target})"), "", format!("link to unknown anchor '#{target}' (a heading's is its text in lower case with hyphens, or as in '# Title/{target}/'; a figure's stands at the end of its caption, '![Caption/{target}/](…)')")));
        }
    }
    for line in &w.commands {
        let name = line.split_whitespace().next().unwrap_or("");
        if !COMMANDS.contains(&name) && !OLD_COMMANDS.contains(&name) {
            let hint = crate::suggest::nearest(name, COMMANDS).map_or_else(|| COMMANDS.join(", "), |k| format!("is '//{k}' meant?"));
            diags.push(texts.at_line(&format!("//{line}"), format!("'//{line}' is no command ({hint}), left out")));
        }
    }
    for (key, value) in &w.keys {
        let word = key.trim().to_lowercase();
        let value = value.trim().trim_matches(['"', '\'']).trim();
        let unknown = match word.as_str() {
            "lang" if !value.is_empty() && crate::lang::Lang::of(value).is_none() => Some(crate::topdf::unknown_language(value)),
            // (a style sheet is looked for next to the document, not here)
            "style" if !value.is_empty() && !value.ends_with(".css") && crate::styles::get(value).is_none() => Some(crate::styles::unknown(value)),
            _ => None,
        };
        diags.extend(unknown.map(|m| texts.at_line(&format!("{key}:"), m)));
        let meant = match word.as_str() {
            "language" | "sprache" | "langue" => Some("lang"),
            _ if KEYS.contains(&word.as_str()) => None,
            _ => crate::suggest::nearest(&word, KEYS.into_iter().filter(|k| k.len() > 2)),
        };
        if let Some(k) = meant {
            diags.push(texts.at_line(&format!("{key}:"), format!("mato does not know '{word}' (is '{k}' meant?)")));
        }
    }
    // diagrams Pikchr cannot draw: the position inside the block, counted
    // from the line of its opening fence
    if !w.diagrams.is_empty() {
        let mut fences = texts.fences();
        for src in &w.diagrams {
            // (each file's are in the order of the text, but not those of all)
            let at = fences.iter().position(|(.., below)| below.starts_with(src.trim_end())).map(|i| fences.remove(i));
            if let Err(e) = crate::diagram::svg(src) {
                let (file, line) = at.map_or((None, 1), |(file, line, _)| (file, line + e.line));
                diags.push(Diagnostic { line, col: e.col, message: format!("diagram: {}, shown as code", e.message), file: file.map(Into::into) });
            }
        }
    }
    for name in &w.stray_colors {
        diags.push(texts.at(
            &format!("\\{{{name}}}"),
            ">>(",
            format!("color '\\{{{name}}}' only works at the start of a chapter mark '>>(\\{{{name}}}X)' or a margin note '>(\\{{{name}}}…)'"),
        ));
    }
    diags
}

/// a heading of a document
#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    pub level: usize,
    pub text: String,
    /// what a link to it is, without the `#`; "" if there can be none
    pub anchor: String,
    /// the file it is in (None: the document), and its line there, from 1
    pub at: Option<(Option<String>, usize)>,
}

/// the headings of a document and the names of its figures, tables and
/// formulas: what a link can lead to
#[must_use]
pub fn targets(tree: &Tree, texts: Texts) -> (Vec<Heading>, Vec<String>) {
    let mut w = Walk::default();
    w.walk(tree, false);
    // the lines that are headings, by what they say
    let mut lines: Vec<(Option<&str>, usize, usize, (String, String))> = Vec::new();
    for (file, text) in texts.all() {
        let mut fence = false;
        for (n, l) in text.lines().enumerate() {
            fence ^= l.trim_start().starts_with("```");
            let level = l.bytes().take_while(|b| *b == b'#').count();
            if fence || level == 0 {
                continue;
            }
            let own = Parser::parse(l);
            let mut one = Walk::default();
            one.walk(&own, false);
            own.dispose();
            lines.extend(one.headings.pop().map(|h| (file, n + 1, level, h)));
        }
    }
    let names = anchors::names(&w.headings);
    let headings = w.headings.into_iter().zip(names).map(|(h, anchor)| {
        let found = lines.iter().position(|l| l.3 == h).map(|i| lines.remove(i));
        Heading { level: found.as_ref().map_or(1, |l| l.2), at: found.map(|l| (l.0.map(Into::into), l.1)), text: h.1, anchor }
    });
    (headings.collect(), figures::names(tree))
}

impl<'a> Texts<'a> {
    /// where the diagrams begin: the file, the line, and what is below it
    fn fences(self) -> Vec<(Option<&'a str>, usize, &'a str)> {
        let mut found = Vec::new();
        for (file, text) in self.all() {
            let mut rest = text;
            let mut n = 0;
            while let Some((line, below)) = rest.split_once('\n') {
                n += 1;
                if line.strip_prefix("```").is_some_and(|k| matches!(k.trim(), "pikchr" | "pic")) {
                    found.push((file, n, below));
                }
                rest = below;
            }
        }
        found
    }
}

#[derive(Default)]
struct Walk {
    /// the name written in each heading, and its text
    headings: Vec<(String, String)>,
    refs: Vec<String>,
    stray_colors: Vec<String>,
    /// the source of every diagram block, in order
    diagrams: Vec<String>,
    /// the `//` lines
    commands: Vec<String>,
    /// the keys and values of the meta data
    keys: Vec<(String, String)>,
    /// the paths of the pictures
    pictures: Vec<String>,
}

impl Walk {
    fn walk(&mut self, t: &Tree, in_mark: bool) {
        match t {
            Tree::Heading(b, _, name) => {
                self.headings.push((name.clone(), numbering::plain_heading(b)));
                self.walk(b, in_mark);
            }
            Tree::DocRef(target, b) => {
                self.refs.push(target.clone());
                self.walk(b, in_mark);
            }
            Tree::Color(b) => {
                if !in_mark {
                    if let Tree::Literal(name) = b.as_ref() {
                        self.stray_colors.push(name.clone());
                    }
                }
            }
            Tree::ChapterMark(b) | Tree::RightSidenote(b) | Tree::LeftSidenote(b) => self.walk(b, true),
            Tree::CodeBlock(kind, b) if crate::diagram::is_diagram(kind) => self.diagrams.push(crate::diagram::code_source(b)),
            Tree::Document(b) | Tree::Bold(b) | Tree::Italic(b) | Tree::BoldItalic(b) | Tree::SmallCaps(b)
            | Tree::InlineCode(b) | Tree::Quote(b) | Tree::Footnote(b) | Tree::List(b, _)
            | Tree::ListItem(b, _) | Tree::MetaDataBlock(b) | Tree::OrderedList(b, ..) | Tree::BlockQuote(_, b)
            | Tree::Strike(b) | Tree::Source(b, _) | Tree::Titled(b, _) | Tree::Cite(b, _) | Tree::IndexMark(b, _) => self.walk(b, in_mark),
            Tree::Table(t) => t.rows.iter().flatten().for_each(|c| self.walk(c, in_mark)),
            Tree::Cat(..) => {
                for p in t.cat_parts() {
                    self.walk(p, in_mark);
                }
            }
            Tree::HyperRef(a, b) | Tree::CodeBlock(a, b) | Tree::ImageSizeSpec(a, b) => {
                self.walk(a, in_mark);
                self.walk(b, in_mark);
            }
            Tree::PassThrough(line) => self.commands.push(line.clone()),
            Tree::MetaDataItem(key, value) => self.keys.push((key.clone(), value.clone())),
            Tree::Image(a, b, c) => {
                let path = if let Tree::Titled(p, _) = &**b { p } else { b };
                if let Tree::Literal(p) = &**path {
                    self.pictures.push(p.clone());
                }
                self.walk(a, in_mark);
                self.walk(b, in_mark);
                self.walk(c, in_mark);
            }
            _ => {}
        }
    }
}

/// 1-based line and column of the first `needle` in `text` not directly
/// preceded by `not_after`
fn find(text: &str, needle: &str, not_after: &str) -> Option<(usize, usize)> {
    let hit = text
        .match_indices(needle)
        .map(|(i, _)| i)
        .find(|&i| not_after.is_empty() || !text[..i].ends_with(not_after));
    let i = hit?;
    let before = &text[..i];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    Some((line, col))
}

#[cfg(test)]
mod tests {
    use super::lint;

    #[test]
    fn diagram_errors_point_into_the_block() {
        let d = lint("Text.\n\n```pikchr\nbox \"ok\"\nbox \"unclosed\n```\n");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!((d[0].line, d[0].col), (5, 5));
        assert!(lint("```pikchr\nbox \"fine\"; arrow\n```\n").is_empty());
    }

    #[test]
    fn a_formula_can_be_linked_to() {
        let formula = "$$\\begin{align}a &= b \\label{x}\\end{align}$$";
        assert!(lint(&format!("{formula}\n\nSee [there](#x).\n")).is_empty());
        assert_eq!(lint(&format!("{formula}\n\nSee [there](#y).\n")).len(), 1);
        assert_eq!(lint(&format!("{formula}\n\n![A/x/](a.png)\n")).len(), 1);
    }

    #[test]
    fn clean_text() {
        assert!(lint("# A/a/\n\n>>(\\{red}s)\nSee [there](#a), _fine_.\n").is_empty());
    }

    #[test]
    fn unknown_anchor() {
        let d = lint("# A/a/\n\nSee [x](#b).\n");
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].line, d[0].col), (3, 8));
    }

    #[test]
    fn anchors_made_of_the_heading() {
        assert!(lint("# Where to go\n\nSee [x](#where-to-go).\n").is_empty());
        assert_eq!(lint("# Where to go/where/\n\nSee [x](#where-to-go).\n").len(), 1);
    }

    #[test]
    fn anchors_of_figures() {
        let text = "# A\n\n[figure #](#f) [table #](#t)\n\n![F/f/](a.svg)\n\n| a |\n|---|\n| 1 |\n\n: T/t/\n";
        assert!(lint(text).is_empty(), "{:?}", lint(text));
        let d = lint(&text.replace("/f/", "/a/").replace("#f", "#a"));
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(d[0].line == 5 && d[0].message.starts_with("a second 'a'"));
    }

    #[test]
    fn color_outside_chapter_mark() {
        let d = lint(">>(\\{red}s)\ntext \\{red}more\n");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!((d[0].line, d[0].col), (2, 6));
    }

    #[test]
    fn unknown_language() {
        let d = lint("---\ntitle: x\nlang: xx\n---\n\na\n");
        assert_eq!(d.iter().map(|d| (d.line, d.message.as_str())).collect::<Vec<_>>(), [(3, "lang: en, de, fr, es, it or nl, not 'xx'")]);
        assert!(lint("---\nlang: de\n---\n\na\n").is_empty());
    }

    #[test]
    fn what_links_can_lead_to() {
        let text = "# Über uns\n\n```\n# no\n```\n\n## Zwei/b/\n\n![F/f/](a.svg)\n\n# Über uns\n";
        let (tree, _) = crate::parser::Parser::parse_with_diagnostics(text);
        let (h, f) = super::targets(&tree, text.into());
        let h: Vec<_> = h.into_iter().map(|h| (h.level, h.text, h.anchor, h.at.unwrap().1)).collect();
        let of = |l: usize, t: &str, a: &str, n: usize| (l, t.to_string(), a.to_string(), n);
        assert_eq!(h, [of(1, "Über uns", "über-uns", 1), of(2, "Zwei", "b", 7), of(1, "Über uns", "über-uns-1", 11)]);
        assert_eq!(f, ["f"]);
    }

    #[test]
    fn sorted_by_position() {
        let d = lint("x [y](#nope)\n\n_open\n\n*open\n");
        let lines: Vec<usize> = d.iter().map(|d| d.line).collect();
        assert_eq!(lines, vec![1, 3, 5]);
    }

    #[test]
    fn slips_and_what_is_not_there() {
        let d = |t: &str| super::lint_file(t, "x.md").iter().map(|d| format!("{}:{} {}", d.line, d.col, d.message)).collect::<Vec<_>>();
        assert_eq!(d("a\n\n//tocc\n"), ["3:1 '//tocc' is no command (is '//toc' meant?), left out"]);
        assert!(d("a\n\n//.ft B\n")[0].contains("(pagebreak, space,"));
        assert_eq!(d("---\nTitel: x\ndate: y\nsubject: z\n---\n\na\n"), ["2:1 mato does not know 'titel' (is 'title' meant?)"]);
        assert!(d("---\nstyle: lettre\n---\n\na\n")[0].starts_with("2:1 no style 'lettre'") && d("---\nstyle: letter\n---\n\na\n").is_empty());
        assert_eq!(d("a ![b](no.png) ![c](no.png)\n"), ["1:8 picture no.png: no such file, its space stays empty"]);
        assert!(d("![b](https://example.org/a.png)\n")[0].contains("none from the web"));
        assert!(d("a\n\n//space 2\n\n//.SP 1v\n\nb\n").is_empty());
    }
}
