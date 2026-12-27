//! a man page, for `man` (groff and mandoc read it): `mato man`.
//!
//! The page is ordinary Markdown with a few conventions:
//! - `# name(1)` at the top names the page and its section; `##` and `###`
//!   are its sections and their parts,
//! - a list item whose first line ends in `\` is an option or a command
//!   with its description, any other one has a bullet,
//! - `code` is bold, as man pages show what is typed literally,
//! - `date`, `source` and `manual` in the meta data are what stands at the
//!   foot and the head of the page.
use crate::syntax::{Table, Tree};
use crate::{escapes, Render};

/// what a line of the output is, until `finish` has seen its neighbours: a
/// request to roff, or a line of code to be kept as it is. The rest is text.
const REQUEST: char = '\u{1}';
const VERBATIM: char = '\u{2}';

#[derive(Default)]
pub struct Renderer {
    title: Option<(String, String)>,
    date: String,
    source: String,
    manual: String,
    /// `\fB` and `\fI` do not nest: the font to go back to
    font: &'static str,
    /// inside so many list items
    items: usize,
    /// ... and quotations
    quoted: usize,
    /// in "NAME", which `whatis` reads: the dash must be a minus there
    in_name: bool,
    tables: bool,
}

/// `text` with mato's own escapes resolved (see `escapes`)
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let before = it.clone();
        let name: Option<String> = match it.next() {
            Some('[') => Some(it.by_ref().take_while(|&c| c != ']').collect()),
            Some('(') => Some(it.by_ref().take(2).collect()),
            _ => None,
        };
        if let Some(c) = name.as_deref().and_then(|n| escapes::char_of(n).or_else(|| escapes::oldstyle(n))) {
            out.push(c);
            continue;
        }
        it = before;
        match it.clone().next() {
            Some('~' | ' ') => out.push('\u{a0}'),
            Some('&' | ':' | '%') => {}
            Some('\\') => out.push('\\'),
            Some(c) if c.is_ascii_punctuation() => out.push(c),
            _ => {
                out.push('\\');
                continue;
            }
        }
        it.next();
    }
    out
}

/// for roff; `exact`: as it is typed, so that it can be copied (roff makes
/// a hyphen of `-` and curls the quotes)
fn escape(text: &str, exact: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\e"),
            '-' if exact => out.push_str("\\-"),
            '\'' if exact => out.push_str("\\(aq"),
            '`' => out.push_str("\\(ga"),
            '^' => out.push_str("\\(ha"),
            '~' => out.push_str("\\(ti"),
            '"' => out.push_str("\\(dq"),
            '\u{a0}' => out.push_str("\\ "),
            REQUEST | VERBATIM => {}
            _ => out.push(c),
        }
    }
    out
}

/// code for roff: exact, and no word of it hyphenated, since a path or an
/// option would not be one any more
fn escape_code(text: &str) -> String {
    let long = |w: &str| w.chars().filter(|c| c.is_alphabetic()).count() > 4;
    let words: Vec<String> =
        text.split([' ', '\n']).map(|w| format!("{}{}", if long(w) { "\\%" } else { "" }, escape(w, true))).collect();
    words.join(" ")
}

fn request(r: &str) -> String {
    format!("\n{REQUEST}{r}\n")
}

/// one line, for the argument of a request or a tag
fn line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Renderer {
    /// `source`: what stands at the foot of the page, unless its meta data
    /// says it ("mato 1.0"); `manual`: what stands at its head
    pub fn new(source: &str, manual: &str) -> Self {
        Self { source: source.into(), manual: manual.into(), font: "\\fR", ..Self::default() }
    }

    /// the whole page
    pub fn page(&mut self, tree: Tree) -> Result<String, String> {
        let body = self.tree(tree);
        let Some((name, section)) = &self.title else {
            return Err("a man page starts with its name and section, like '# name(1)'".into());
        };
        let arg = |s: &str| format!("\"{}\"", escape(s, true));
        Ok(format!(
            "{}.TH {} {} {} {} {}\n{}",
            if self.tables { "'\\\" t\n" } else { "" },
            arg(name),
            arg(section),
            arg(&self.date),
            arg(&self.source),
            arg(&self.manual),
            finish(&body)
        ))
    }

    fn in_font(&mut self, font: &'static str, t: Tree) -> String {
        let outer = std::mem::replace(&mut self.font, font);
        let text = self.tree(t);
        self.font = outer;
        if text.is_empty() { text } else { format!("{font}{text}{outer}") }
    }

    fn tree(&mut self, tree: Tree) -> String {
        let exact = self.font != "\\fR" || self.in_name;
        match tree {
            Tree::Document(t) | Tree::Source(t, _) | Tree::Titled(t, _) | Tree::Cite(t, _) | Tree::IndexMark(t, _) | Tree::Strike(t) | Tree::DocRef(_, t) => {
                self.tree(*t)
            }
            chain @ Tree::Cat(..) => chain.into_cat_parts().into_iter().map(|t| self.tree(t)).collect(),
            Tree::Literal(s) => escape(&plain(&s), exact),
            Tree::EscapeLit(s) | Tree::PreformattedLiteral(s) => escape(&s, exact),
            Tree::DropCap(c, _) => c.to_string(),
            Tree::Bold(t) => self.in_font(if self.font == "\\fI" { "\\f(BI" } else { "\\fB" }, *t),
            Tree::Italic(t) => self.in_font(if self.font == "\\fB" { "\\f(BI" } else { "\\fI" }, *t),
            Tree::BoldItalic(t) => self.in_font("\\f(BI", *t),
            Tree::InlineCode(t) => {
                let text = code(*t);
                // (a line must not end in it)
                let text = escape_code(&text);
                if self.font == "\\fB" { text } else { format!("\\fB{text}{}", self.font) }
            }
            Tree::Math(m) if m.display => format!("{}{}{}{}{}", request(".PP"), request(".RS 4"), escape(&line(&m.tex), exact), request(".RE"), request(".PP")),
            Tree::Math(m) => escape(&line(&m.tex), exact),
            Tree::SmallCaps(t) => text_of(*t).to_uppercase(),
            Tree::Quote(t) => {
                let (open, close) = if self.quoted % 2 == 0 { ("\\(lq", "\\(rq") } else { ("\\(oq", "\\(cq") };
                self.quoted += 1;
                let text = self.tree(*t);
                self.quoted -= 1;
                format!("{open}{text}{close}")
            }
            Tree::SingleQuote(opens) => if opens { "\\(oq" } else { "\\(cq" }.into(),
            Tree::EmDash => "\\(em".into(),
            Tree::EnDash => "\\(en".into(),
            Tree::LineBreak() => "\n".into(),
            Tree::HardBreak => request(".br"),
            Tree::Paragraph() => request(if self.items > 0 { ".IP" } else { ".PP" }),
            Tree::Heading(t, level, _) => self.heading(*t, level),
            Tree::CodeBlock(_, t) => {
                let mut out = format!("{}{}{}", request(".PP"), request(".RS 4"), request(".EX"));
                for l in code(*t).trim_end_matches('\n').split('\n') {
                    out.push(VERBATIM);
                    out.push_str(&escape(l, true));
                    out.push('\n');
                }
                out + &request(".EE") + &request(".RE") + &request(if self.items > 0 { ".IP" } else { ".PP" })
            }
            Tree::BlockQuote(None, t) => format!("{}{}{}{}", request(".RS 4"), self.tree(*t), request(".RE"), request(".PP")),
            Tree::BlockQuote(Some(a), t) => {
                let title = Tree::Bold(Box::new(Tree::Literal(a.title(crate::lang::Lang::En).into())));
                format!("{}{}{}{}{}{}", request(".PP"), self.tree(title), request(".RS 4"), self.tree(*t), request(".RE"), request(".PP"))
            }
            Tree::List(t, _) => self.list(*t, None),
            Tree::OrderedList(t, _, n) => self.list(*t, Some(n)),
            Tree::ListItem(t, _) => self.tree(*t),
            Tree::Checkbox(done) => if done { "[x] " } else { "[ ] " }.into(),
            Tree::Footnote(t) | Tree::RightSidenote(t) | Tree::LeftSidenote(t) => format!(" ({})", self.tree(*t).trim()),
            Tree::HyperRef(text, url) => {
                let url = text_of(*url);
                let text = self.tree(*text);
                // a link to another file leads nowhere here
                if !url.contains("://") || text == escape(&url, exact) { text } else { format!("{text} <{}>", escape(&url, true)) }
            }
            Tree::Image(caption, ..) => self.in_font("\\fI", *caption),
            Tree::Figure(f) => format!("{}{}{}{}", self.tree(f.body), request(".PP"), self.in_font("\\fI", f.caption), request(".PP")),
            Tree::Table(t) => self.table(*t),
            Tree::Bibliography(works) => {
                works.into_iter().map(|w| format!("{}{} {}", request(".PP"), w.label.unwrap_or_default(), self.tree(w.text))).collect()
            }
            Tree::MetaDataBlock(t) => self.tree(*t),
            Tree::MetaDataItem(key, value) => {
                match key.to_lowercase().as_str() {
                    "date" => self.date = value.trim().into(),
                    "source" => self.source = value.trim().into(),
                    "manual" => self.manual = value.trim().into(),
                    _ => {}
                }
                String::new()
            }
            Tree::Rule => request(".PP"),
            Tree::HeadingNumber(n, _) => format!("{n} "),
            Tree::Color(_) | Tree::ChapterMark(_) | Tree::Diagram(_) | Tree::ImageSizeSpec(..) | Tree::VSpace() | Tree::Empty()
            | Tree::PassThrough(_) | Tree::PageNumber(_) | Tree::Toc(_) | Tree::Place(_) | Tree::Index(_) => String::new(),
        }
    }

    fn heading(&mut self, t: Tree, level: u8) -> String {
        if level == 0 && self.title.is_none() {
            let title = text_of(t);
            let title = title.trim();
            self.title = title
                .strip_suffix(')')
                .and_then(|t| t.rsplit_once('('))
                .filter(|(name, section)| !name.trim().is_empty() && section.starts_with(|c: char| c.is_ascii_digit()))
                .map(|(name, section)| (name.trim().into(), section.into()));
            return String::new();
        }
        self.in_name = false;
        let text = line(&self.tree(t));
        self.in_name = text.eq_ignore_ascii_case("name");
        match level {
            0 | 1 => request(&format!(".SH {text}")),
            2 => request(&format!(".SS {text}")),
            _ => format!("{}\\fB{text}\\fR{}", request(".PP"), request(".br")),
        }
    }

    fn list(&mut self, items: Tree, mut number: Option<u32>) -> String {
        let nested = self.items > 0;
        let mut out = String::new();
        for t in items.into_cat_parts() {
            match t {
                Tree::ListItem(t, _) => {
                    if matches!(*t, Tree::Empty()) {
                        continue;
                    }
                    self.items += 1;
                    let mut parts = t.into_cat_parts();
                    let tag = match parts.iter().position(|t| matches!(t, Tree::HardBreak | Tree::LineBreak() | Tree::Paragraph())) {
                        Some(i) if matches!(parts[i], Tree::HardBreak) => {
                            let rest = parts.split_off(i + 1);
                            parts.pop();
                            let tag: String = std::mem::replace(&mut parts, rest).into_iter().map(|t| self.tree(t)).collect();
                            format!("{}{}\n", request(".TP"), line(&tag))
                        }
                        _ => match &mut number {
                            Some(n) => {
                                *n += 1;
                                request(&format!(".IP {}. 4", *n - 1))
                            }
                            None => request(".IP \\(bu 2"),
                        },
                    };
                    out.push_str(&tag);
                    for t in parts {
                        out.push_str(&self.tree(t));
                    }
                    self.items -= 1;
                }
                // a list in the item before it
                t @ (Tree::List(..) | Tree::OrderedList(..)) => {
                    self.items += 1;
                    out.push_str(&self.tree(t));
                    self.items -= 1;
                }
                _ => {}
            }
        }
        if nested {
            format!("{}{out}{}{}", request(".RS"), request(".RE"), request(".IP"))
        } else {
            out + &request(".PP")
        }
    }

    /// for tbl; the last column takes the room there is
    fn table(&mut self, t: Table) -> String {
        self.tables = true;
        let columns = |bold: &str| {
            let n = t.align.len();
            let c: Vec<String> = t
                .align
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let a = match a {
                        crate::syntax::Align::Left => "l",
                        crate::syntax::Align::Center => "c",
                        crate::syntax::Align::Right => "r",
                    };
                    format!("{a}{bold}{}", if i + 1 == n && a == "l" { "x" } else { "" })
                })
                .collect();
            c.join(" ")
        };
        // (cells over several need a line of the format for every row)
        let mut format = vec![columns("b"), columns("")];
        if !t.spans.is_empty() {
            let all = |r: usize| {
                let own = columns(if r == 0 { "b" } else { "" });
                let of = |(c, plain): (usize, &str)| match t.span(r, c) {
                    Some(_) => plain.to_string(),
                    None if t.spans.iter().any(|s| s[0] == r && s[1] < c && c < s[1] + s[3]) => "s".to_string(),
                    None => "^".to_string(),
                };
                own.split(' ').enumerate().map(of).collect::<Vec<_>>().join(" ")
            };
            format = (0..t.rows.len()).map(all).collect();
        }
        let covered: Vec<Vec<bool>> = (0..t.rows.len()).map(|r| (0..t.align.len()).map(|c| t.span(r, c).is_none()).collect()).collect();
        let format: Vec<String> = format.iter().map(|f| format!("{VERBATIM}{f}")).collect();
        let mut out = format!("{}{}{}.\n", request(".PP"), request(".TS"), format.join("\n"));
        for (i, row) in t.rows.into_iter().enumerate() {
            let n = row.len();
            let cells: Vec<String> = row
                .into_iter()
                .enumerate()
                .map(|(c, t)| {
                    let text = line(&self.tree(t)).replace([REQUEST, VERBATIM], "");
                    // text that may be broken into lines
                    if i > 0 && c + 1 == n && !text.is_empty() && !covered[i][c] { format!("T{{\n{VERBATIM}{}\n{VERBATIM}T}}", guard(&text)) } else { text }
                })
                .collect();
            out.push_str(&format!("{VERBATIM}{}\n", cells.join("\t")));
        }
        out + &request(".TE") + &request(".PP")
    }
}

/// a `.` or `'` at the start of a line is a request to roff
fn guard(l: &str) -> String {
    if l.starts_with(['.', '\'']) { format!("\\&{l}") } else { l.into() }
}

/// what is typed, without markup
fn code(t: Tree) -> String {
    escapes::code(&t).map_or_else(|| text_of(t), |s| plain(&s))
}

fn text_of(t: Tree) -> String {
    match t {
        chain @ Tree::Cat(..) => chain.into_cat_parts().into_iter().map(text_of).collect(),
        Tree::Literal(s) => plain(&s),
        Tree::EscapeLit(s) | Tree::PreformattedLiteral(s) => s,
        Tree::LineBreak() | Tree::HardBreak => "\n".into(),
        Tree::Math(m) => m.tex,
        Tree::EmDash => "\u{2014}".into(),
        Tree::EnDash => "\u{2013}".into(),
        Tree::SingleQuote(opens) => if opens { "\u{2018}" } else { "\u{2019}" }.into(),
        Tree::Quote(t) => format!("\u{201c}{}\u{201d}", text_of(*t)),
        Tree::Bold(t) | Tree::Italic(t) | Tree::BoldItalic(t) | Tree::SmallCaps(t) | Tree::InlineCode(t) | Tree::Source(t, _) | Tree::Titled(t, _) => text_of(*t),
        _ => String::new(),
    }
}

/// the lines as roff wants them: no empty ones, no space at their start
/// (either would show), and no paragraph where another request starts one
fn finish(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut paragraph: Option<&str> = None;
    // after a heading or the start of an item the text needs none
    let mut fresh = true;
    for l in body.split('\n') {
        if let Some(r) = l.strip_prefix(REQUEST) {
            let name = r.split(' ').next().unwrap_or("");
            match name {
                ".PP" => {
                    paragraph = Some(r);
                    continue;
                }
                ".IP" if r == ".IP" => {
                    paragraph = Some(r);
                    continue;
                }
                ".SH" | ".SS" | ".TP" | ".IP" => paragraph = None,
                // these end what there was; the text after them needs one
                ".RE" | ".EE" | ".TE" | ".br" => paragraph = None,
                _ => {
                    if let Some(p) = paragraph.take().filter(|_| !fresh) {
                        out.push_str(p);
                        out.push('\n');
                    }
                }
            }
            fresh = matches!(name, ".SH" | ".SS" | ".TP" | ".IP");
            // no line break where there is no line yet
            if name == ".br" && out.ends_with(".PP\n") {
                continue;
            }
            out.push_str(r);
        } else {
            let verbatim = l.strip_prefix(VERBATIM);
            let text = verbatim.unwrap_or_else(|| l.trim());
            if verbatim.is_none() && text.is_empty() {
                continue;
            }
            if let Some(p) = paragraph.take().filter(|_| !fresh) {
                out.push_str(p);
                out.push('\n');
            }
            fresh = false;
            out.push_str(&guard(text));
        }
        out.push('\n');
    }
    out
}

impl Render for Renderer {
    fn render(&mut self, tree: Tree) -> String {
        self.page(tree).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn man(text: &str) -> String {
        let config = crate::config::Config::default();
        let tree = crate::prepare(&mut crate::create_html_chain(&config, false), &config, text);
        let page = Renderer::new("x 1", "").page(tree).unwrap();
        page.split_once('\n').unwrap().1.to_string()
    }
    fn body(text: &str) -> String {
        man(&format!("# x(1)\n\n{text}\n"))
    }

    #[test]
    fn title_line() {
        let config = crate::config::Config::default();
        let page = |t: &str| Renderer::new("x 1", "").page(crate::prepare(&mut crate::create_html_chain(&config, false), &config, t));
        assert_eq!(page("# git-x(1)\n\n## NAME\n\ngit-x - does x\n").unwrap(), ".TH \"git\\-x\" \"1\" \"\" \"x 1\" \"\"\n.SH NAME\ngit\\-x \\- does x\n");
        assert!(page("---\ndate: 2026-01-02\nmanual: Tools\n---\n# x(5)\n").unwrap().starts_with(".TH \"x\" \"5\" \"2026\\-01\\-02\" \"x 1\" \"Tools\"\n"));
        assert!(page("# A document\n").is_err());
        assert!(page("no heading\n").is_err());
    }

    #[test]
    fn paragraphs_and_requests() {
        assert_eq!(body("one\ntwo\n\nthree"), "one\ntwo\n.PP\nthree\n");
        // text that looks like a request
        assert_eq!(body("a\n.dot\n'quote"), "a\n\\&.dot\n\\&'quote\n");
        assert_eq!(body("## A\n\ntext\n\n### B\n\nmore"), ".SH A\ntext\n.SS B\nmore\n");
    }

    #[test]
    fn fonts_and_signs() {
        assert_eq!(body("`-o` _FILE_ and **b _bi_ b**"), "\\fB\\-o\\fR \\fIFILE\\fR and \\fBb \\f(BIbi\\fB b\\fR\n");
        assert_eq!(body("`~/.config/a b`"), "\\fB\\%\\(ti/.config/a b\\fR\n");
        assert_eq!(body("`a\\b 'c' \"d\" ~ ^`"), "\\fBa\\eb \\(aqc\\(aq \\(dqd\\(dq \\(ti \\(ha\\fR\n");
    }

    #[test]
    fn options_and_bullets() {
        assert_eq!(body("- `-o`, `--out` _F_\\\n  writes F\n- `-w`\\\n  waits"), ".TP\n\\fB\\-o\\fR, \\fB\\-\\-out\\fR \\fIF\\fR\nwrites F\n.TP\n\\fB\\-w\\fR\nwaits\n");
        assert_eq!(body("- a\n- b\n\nafter"), ".IP \\(bu 2\na\n.IP \\(bu 2\nb\n.PP\nafter\n");
        assert_eq!(body("3. a\n4. b"), ".IP 3. 4\na\n.IP 4. 4\nb\n");
        assert_eq!(body("- `-x`\\\n  one\n\n  two"), ".TP\n\\fB\\-x\\fR\none\n.IP\ntwo\n");
        assert_eq!(body("- a\n  - b\n- c"), ".IP \\(bu 2\na\n.RS\n.IP \\(bu 2\nb\n.RE\n.IP \\(bu 2\nc\n");
    }

    #[test]
    fn code_blocks_and_tables() {
        assert_eq!(body("Do:\n\n```sh\n.a  b\n\n  c \\n\n```\n\nafter"), "Do:\n.PP\n.RS 4\n.EX\n\\&.a  b\n\n  c \\en\n.EE\n.RE\n.PP\nafter\n");
        let t = Renderer::new("", "").page({
            let config = crate::config::Config::default();
            crate::prepare(&mut crate::create_html_chain(&config, false), &config, "# x(1)\n\n| a | b |\n|---|---|\n| `x` | y z |\n")
        });
        assert_eq!(t.unwrap(), "'\\\" t\n.TH \"x\" \"1\" \"\" \"\" \"\"\n.TS\nlb lbx\nl lx.\na\tb\n\\fBx\\fR\tT{\ny z\nT}\n.TE\n");
    }

    #[test]
    fn alerts() {
        assert_eq!(body("a\n\n> [!TIP]\n> b"), "a\n.PP\n\\fBTip\\fR\n.RS 4\nb\n.RE\n");
    }

    #[test]
    fn links_keep_their_address() {
        assert_eq!(body("[docs](https://a.b/c-d) and [**y**(1)](y.md)."), "docs <https://a.b/c\\-d> and \\fBy\\fR(1).\n");
    }
}
