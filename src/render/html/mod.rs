//! HTML rendering backend.
//!
//! Semantic HTML for prose (paragraphs, headings, bold/italic/code, lists,
//! links, footnotes, images), styled by the same style sheet as the PDF
//! where that has rules for the screen, else by default.css, with justif.js
//! for Knuth-Plass line breaking and hanging punctuation. Drop caps, the
//! chapter mark's watermark letter and margin notes are approximated in
//! CSS: HTML has no page margin to place a note in.
use std::fmt::Write as _;

use crate::lang::Lang;
use crate::process::image_converter::{spec, Place, Side, Spec};
use crate::highlight;
use crate::config::Config;
use crate::syntax::Align;
use crate::{css, escapes, locate, Render, Tree};

const DEFAULT_CSS: &str = include_str!("default.css");

/// What `mato html --justif` adds; without it a page loads nothing from
/// anywhere, and the browser justifies.
///
/// Justif (https://justif.lyall.co) -- Knuth-Plass justification and
/// hanging punctuation for the web, from the same author as the reference
/// site used when building the PDF side's own K-P optical margin
/// protrusion. `justify()` is called explicitly (rather than using the
/// `justif/auto` convenience script) so German hyphenation
/// (`justif/hyphenate/de`) can be wired in -- the diary is written in
/// German, and the auto-loader defaults to no hyphenation dictionary.
// justif measures each candidate's line width from its own box, blind to
// a floated sidenote/left-label (see hoist_sidenotes below) narrowing the
// lines beside it. Its computed lines assume the full box width
// regardless, so the browser's real float-avoidance layout can't fit them
// beside the float and pushes the whole element down below it instead --
// an empty gap (reported visually: "the text body skips as much white
// space as the side note is long").
//
// hoist_sidenotes's `.has-sidenote` class only marks the ONE paragraph a
// float actually lands in (or, for a left-label, the one right after it) --
// but a float taller than that paragraph keeps running into whichever
// paragraphs follow it too, and those are plain `<p>`s with no marker to
// exclude them. A second, unmarked paragraph hit the exact same gap bug
// this way (reported: sidenote in paragraph 1, three source lines; gap
// before paragraph 2, which starts nowhere near .has-sidenote).
//
// So exclusion is decided here at runtime instead, from actual geometry:
// take every float's bounding box BEFORE justify() runs, while
// default.css's plain `text-align: justify` (native browser layout) still
// governs every candidate -- that layout already wraps correctly beside a
// float, so its rects are ground truth for "is this candidate still
// beside a float, however many paragraphs down". Anything whose box
// vertically overlaps a float's is left on native justification instead
// of being handed to justify(); losing K-P optical justification for
// those few paragraphs is a far smaller cost than losing their vertical
// space to a blank gap.
const JUSTIF_SCRIPT: &str = r#"<script type="module">
import { justify } from "https://cdn.jsdelivr.net/npm/justif@0.9.1/dist/index.js";
import { hyphenateDe } from "https://cdn.jsdelivr.net/npm/justif@0.9.1/dist/hyphenate/de.js";
document.fonts.ready.then(() => {
  const floatRects = [...document.querySelectorAll("article .sidenote, article .left-label")]
    .map((el) => el.getBoundingClientRect());
  const besideFloat = (el) => {
    const r = el.getBoundingClientRect();
    return floatRects.some((f) => r.top < f.bottom && r.bottom > f.top);
  };
  const candidates = [...document.querySelectorAll("article p, article li, article blockquote")]
    .filter((el) => !besideFloat(el));
  justify(candidates, {
    hyphenate: hyphenateDe,
  });
});
</script>"#;

pub struct Renderer<'a> {
    footnotes: Vec<String>,
    footnote_counter: usize,
    /// inside so many quotations
    quoted: usize,
    title: Option<String>,
    author: Option<String>,
    /// the other keys of the meta data
    meta: Vec<(String, String)>,
    config: &'a Config,
    /// inside `<strong>`, inside `<em>`
    bold: bool,
    italic: bool,
}

pub fn new(config: &Config) -> Renderer<'_> {
    Renderer {
        footnotes: Vec::new(),
        footnote_counter: 0,
        quoted: 0,
        title: None,
        author: None,
        meta: Vec::new(),
        config,
        bold: false,
        italic: false,
    }
}

/// Paragraphs with only text in them. What the tree gives has headings, lists
/// and the like in `<p>`, where a browser ends it, and leaves the text after them
/// without one: that gets its own, and the empty ones go.
fn own_paragraphs(html: &str) -> String {
    /// an element that holds others: the `<p>` open in it as it was written,
    /// and whether it is in the page yet
    #[derive(Default)]
    struct Within<'a> {
        p: Option<&'a str>,
        shown: bool,
        /// links and the like that are open: a paragraph does not end in one
        inline: usize,
    }
    impl Within<'_> {
        fn show(&mut self, out: &mut String) {
            if let (Some(tag), false) = (self.p, self.shown) {
                out.push_str(tag);
                self.shown = true;
            }
        }
        fn end(&mut self, out: &mut String) {
            if self.inline > 0 && self.shown {
                return;
            }
            if std::mem::take(&mut self.shown) {
                out.push_str("</p>");
            }
        }
    }
    const VSPACE: &str = "<span class=\"vspace\"></span>";
    let mut out = String::with_capacity(html.len() + html.len() / 16);
    let mut open = vec![Within::default()];
    let mut rest = html;
    while !rest.is_empty() {
        let last = open.len() - 1;
        let here = &mut open[last];
        let text = &rest[..rest.find('<').unwrap_or(rest.len())];
        if !text.is_empty() {
            // (a space that does not break is text)
            let words = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
            out.push_str(&text[..text.len() - words.len()]);
            if !words.is_empty() {
                here.show(&mut out);
            }
            out.push_str(words);
            rest = &rest[text.len()..];
            continue;
        }
        if let Some(after) = rest.strip_prefix(VSPACE) {
            out.push_str(VSPACE);
            rest = after;
            continue;
        }
        // to the `>` that is not in an attribute
        let mut quoted = false;
        let n = rest.bytes().position(|c| {
            quoted ^= c == b'"';
            c == b'>' && !quoted
        });
        let tag = &rest[..n.map_or(rest.len(), |n| n + 1)];
        rest = &rest[tag.len()..];
        let name = tag.trim_start_matches(['<', '/']).split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
        let ends = tag.starts_with("</");
        match name {
            "p" => {
                here.inline = 0;
                here.end(&mut out);
                here.p = if ends { None } else { Some(tag) };
            }
            "hr" => {
                here.end(&mut out);
                here.p = here.p.map(|_| "<p>");
                out.push_str(tag);
            }
            // (nothing in them is a paragraph)
            "pre" | "svg" if !ends => {
                if name == "pre" {
                    here.end(&mut out);
                    here.p = here.p.map(|_| "<p>");
                } else {
                    here.show(&mut out);
                }
                let close = if name == "pre" { "</pre>" } else { "</svg>" };
                let n = rest.find(close).map_or(rest.len(), |n| n + close.len());
                out.push_str(tag);
                out.push_str(&rest[..n]);
                rest = &rest[n..];
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "li" | "table" | "thead" | "tbody" | "tr" | "td" | "th" | "caption" | "figure" | "figcaption" | "blockquote" | "div" | "section" | "header" | "nav" => {
                here.end(&mut out);
                if ends {
                    if last > 0 {
                        open.pop();
                    }
                } else {
                    here.p = here.p.map(|_| "<p>");
                    open.push(Within::default());
                }
                out.push_str(tag);
            }
            _ => {
                here.show(&mut out);
                if ends {
                    here.inline = here.inline.saturating_sub(1);
                } else if !matches!(name, "br" | "img" | "input" | "wbr") {
                    here.inline += 1;
                }
                out.push_str(tag);
            }
        }
    }
    for w in open.iter_mut().rev() {
        w.inline = 0;
        w.end(&mut out);
    }
    out
}

/// an address, and its title as an attribute
fn with_title(url: Tree) -> (Tree, String) {
    match url {
        Tree::Titled(url, title) => (*url, format!(" title=\"{}\"", escape_attr(&title))),
        url => (url, String::new()),
    }
}

/// what an address may not hold as it is
fn in_address(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        if c.is_ascii_graphic() && !matches!(c, '"' | '\\' | '`') {
            out.push(c);
        } else {
            c.encode_utf8(&mut [0; 4]).bytes().for_each(|b| out.push_str(&format!("%{b:02X}")));
        }
    }
    out
}

/// escapes text for safe placement in HTML text content (not attributes --
/// callers embedding into an attribute value additionally need to escape `"`).
/// code with its parts and the lines that stand out in elements of their own,
/// each within its line
fn colored(src: &str, marks: &[(std::ops::Range<usize>, highlight::Kind)], stand_out: &[std::ops::RangeInclusive<usize>], numbers: Option<usize>) -> String {
    let mut out = String::with_capacity(2 * src.len());
    let mut marks = marks.iter().peekable();
    let mut at = 0;
    for (i, line) in src.split_inclusive('\n').enumerate() {
        let marked = stand_out.iter().any(|r| r.contains(&(i + 1)));
        if marked {
            out.push_str("<span class=\"marked\">");
        }
        if let Some(n) = numbers {
            // (the style sheet shows it, so it is not copied with the code)
            let _ = write!(out, "<span class=\"n\" data-n=\"{}\"></span>", n + i);
        }
        let end = at + line.len();
        while let Some((r, kind)) = marks.peek() {
            if r.start >= end {
                break;
            }
            let (from, to) = (r.start.max(at), r.end.min(end));
            let text = src[from..to].trim_end_matches('\n');
            out.push_str(&escape_html(&src[at..from]));
            if !text.is_empty() {
                let _ = write!(out, "<span class=\"{}\">{}</span>", highlight::NAMES[*kind as usize], escape_html(text));
            }
            at = from + text.len();
            if r.end > end {
                break;
            }
            marks.next();
        }
        out.push_str(&escape_html(&src[at..end]));
        at = end;
        if marked {
            out.push_str("</span>");
        }
    }
    out
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// running text as HTML, with mato's escapes resolved: `\(en` and
/// `\[u2192]` become their characters, the old style figures the
/// canonicalizer marks (`\[one.oldstyle]`) digits in a span that asks the
/// font for them, small caps (`\[a.sc]`) plain letters: the span around
/// them does the rest
fn render_literal_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_figures = false;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        let (c, figure) = if c != '\\' {
            (Some(c), false)
        } else {
            let before = it.clone();
            let name: Option<String> = match it.next() {
                Some('[') => Some(it.by_ref().take_while(|&c| c != ']').collect()),
                Some('(') => Some(it.by_ref().take(2).collect()),
                _ => None,
            };
            let small_cap = |n: &str| n.strip_suffix(".sc").filter(|b| b.chars().count() == 1).and_then(|b| b.chars().next());
            match name.as_deref() {
                Some(n) if escapes::oldstyle(n).is_some() => (escapes::oldstyle(n), true),
                Some(n) if small_cap(n).is_some() || escapes::char_of(n).is_some() => (small_cap(n).or_else(|| escapes::char_of(n)), false),
                _ => {
                    // the others mean what they do on paper
                    it = before;
                    match it.next() {
                        Some('~' | ' ') => (Some('\u{a0}'), false),
                        Some('%') => (Some('\u{ad}'), false),
                        Some('-') => (Some('\u{2212}'), false),
                        Some('&' | ':') => (None, false),
                        Some('e' | '\\') | None => (Some('\\'), false),
                        Some(c) if c.is_ascii_punctuation() => (Some(c), false),
                        Some(c) => {
                            out.push_str(if in_figures { "</span>\\" } else { "\\" });
                            in_figures = false;
                            (Some(c), false)
                        }
                    }
                }
            }
        };
        if figure != in_figures {
            out.push_str(if figure { "<span class=\"oldstyle-nums\">" } else { "</span>" });
            in_figures = figure;
        }
        out.extend(c.map(|c| escape_html(c.encode_utf8(&mut [0; 4]))));
    }
    if in_figures {
        out.push_str("</span>");
    }
    out
}

/// where the `</span>` of the span `html` starts with is: a note may hold
/// spans of its own (figures, small caps)
fn span_close(html: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut at = 0;
    while let Some(i) = html[at..].find('<') {
        at += i;
        if html[at..].starts_with("<span") {
            depth += 1;
        } else if html[at..].starts_with("</span>") {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(at);
            }
        }
        at += 1;
    }
    None
}

/// the text of rendered HTML, for an attribute
fn without_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            '"' if !in_tag => out.push_str("&quot;"),
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// how many columns a `//columns N` line asks for
pub(crate) fn columns_command(line: &str) -> Option<u8> {
    let mut words = line.split_whitespace();
    let n = words.next().filter(|w| *w == "columns").map(|_| words.next())?;
    n.map_or(Some(2), |n| n.parse().ok()).filter(|n| (1..=6).contains(n))
}

fn escape_attr(s: &str) -> String {
    escape_html(s).replace('"', "&quot;")
}

fn has_paragraphs(t: &Tree) -> bool {
    match t {
        Tree::Paragraph() => true,
        Tree::Cat(..) => t.cat_parts().into_iter().any(has_paragraphs),
        _ => false,
    }
}

/// what a picture's `|…` says to a browser: the width where it has a unit,
/// and the text that goes on beside it. Returns the figure's attributes and
/// the image's.
fn placed(size: &Tree) -> (String, String) {
    let Tree::ImageSizeSpec(w, h) = size else { return Default::default() };
    let Spec { place, w: across, h: up } = spec(size);
    let beside = place.beside();
    // (a size in points alone is for the page; beside text it counts)
    let unit = |t: &Tree| beside || matches!(t, Tree::Literal(s) if !s.ends_with(|c: char| c.is_ascii_digit()));
    let mut css = Vec::new();
    css.extend(across.filter(|_| unit(w)).map(|w| format!("width:{}", css_side(w))));
    css.extend(up.filter(|_| unit(h)).map(|h| format!("height:{}", css_side(h))));
    let style = if css.is_empty() { String::new() } else { format!(" style=\"{}\"", css.join(";")) };
    if !beside {
        return (String::new(), style);
    }
    let class = if place == Place::Left { "left" } else { "right" };
    // (the figure has the width, for its caption)
    match across {
        Some(w) => (format!(" class=\"{class}\" style=\"width:{}\"", css_side(w)), up.map_or_else(String::new, |h| format!(" style=\"height:{}\"", css_side(h)))),
        None => (format!(" class=\"{class}\" style=\"max-width:40%\""), style),
    }
}

/// a heading, a table or code begins below a picture that has text beside
/// it, as on paper; `beside`: is there one on the left, on the right?
fn below(html: String, beside: &mut [bool; 2]) -> String {
    let Some(tag) = html.strip_prefix('<') else { return html };
    if tag.starts_with("figure") {
        let start = &tag[..tag.find('>').unwrap_or(tag.len())];
        beside[0] |= start.contains(" class=\"left\"");
        beside[1] |= start.contains(" class=\"right\"");
        return html;
    }
    let name = &tag[..tag.find([' ', '>']).unwrap_or(0)];
    if *beside == [false; 2] || !matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "table" | "pre") {
        return html;
    }
    let side = match std::mem::take(beside) {
        [true, true] => "both",
        [true, _] => "left",
        _ => "right",
    };
    format!("<{name} style=\"clear:{side}\"{}", &tag[name.len()..])
}

fn css_side(s: Side) -> String {
    match s {
        Side::Points(n) => format!("{}pt", (n * 100.0).round() / 100.0),
        Side::Percent(n) => format!("{n}%"),
    }
}

impl Renderer<'_> {
    /// the pictures side by side among the parts of `t`: the first part, how
    /// many parts, and the style of each picture. They are as high as each
    /// other, as in the PDF, where mato can read how large they are.
    fn rows(&self, t: &Tree) -> Vec<(usize, usize, Vec<String>)> {
        let parts = t.cat_parts();
        let mut out = Vec::new();
        let mut i = 0;
        while i < parts.len() {
            let (pictures, n) = crate::typeset::side_by_side(&parts[i..]);
            if pictures.len() > 1 {
                let dir = crate::parent_dir(&self.config.source_file);
                let shapes: Vec<Option<(f64, f64)>> = pictures.iter().map(|p| match p.path {
                    Tree::Literal(p) => crate::raster::size(&dir.join(p)),
                    Tree::Titled(p, _) => if let Tree::Literal(p) = &**p { crate::raster::size(&dir.join(p)) } else { None },
                    _ => None,
                }).collect();
                let high = shapes.iter().flatten().map(|s| s.1).fold(0.0, f64::max);
                let round = |v: f64| (v * 1000.0).round() / 1000.0;
                let style = |(p, shape): (&crate::typeset::Picture, &Option<(f64, f64)>)| {
                    let ratio = shape.map(|(w, h)| w / h);
                    let Spec { w, h, .. } = spec(p.size);
                    let width = w.or_else(|| match (h?, ratio?) {
                        (Side::Points(h), r) => Some(Side::Points(h * r)),
                        _ => None,
                    });
                    if let Some(w) = width {
                        return format!("flex:0 1 calc({} - 1em)", css_side(w));
                    }
                    match ratio {
                        Some(r) => format!("flex:{0} 1 {1}em;max-width:{2}px", round(r), round(r * 6.0), (r * high).round()),
                        None => "flex:1 1 6em".into(),
                    }
                };
                out.push((i, n, pictures.iter().zip(&shapes).map(style).collect()));
            }
            i += n;
        }
        out
    }

    /// pictures side by side, each in its style
    fn row(&mut self, parts: impl Iterator<Item = Tree>, styles: Vec<String>) -> String {
        let mut out = String::from("<div class=\"pictures\">");
        let mut styles = styles.into_iter();
        for p in parts {
            // (between them are only spaces)
            let figure = self.render_inner(p);
            if figure.starts_with("<figure") {
                let style = styles.next().unwrap_or_default();
                out.push_str(&figure.replacen("<figure", &format!("<figure style=\"{style}\""), 1));
            }
        }
        out + "</div>"
    }

    /// a list's items: a list below one goes into it, and items that stand
    /// apart, or hold paragraphs, are paragraphs
    fn list_items(&mut self, items: Tree) -> String {
        let parts = items.into_cat_parts();
        let apart = parts.iter().any(|t| matches!(t, Tree::Paragraph()) || matches!(t, Tree::ListItem(b, _) if has_paragraphs(b)));
        let mut out = String::new();
        for t in parts {
            match t {
                Tree::Paragraph() | Tree::Empty() => {}
                Tree::ListItem(b, _) => {
                    let text = self.render_inner(*b);
                    let text = text.trim_end();
                    if apart {
                        out.push_str(&format!("<li><p>{}</p></li>", text.replace("\n</p>", "</p>")).replace("<p></p>", ""));
                    } else {
                        out.push_str(&format!("<li>{text}</li>"));
                    }
                }
                list => {
                    let list = self.render_inner(list);
                    if out.ends_with("</li>") {
                        out.truncate(out.len() - "</li>".len());
                        out.push_str(&list);
                        out.push_str("</li>");
                    } else {
                        out.push_str(&list);
                    }
                }
            }
        }
        out
    }

    fn in_font(&mut self, bold: bool, italic: bool, t: Tree) -> String {
        let outer = (self.bold, self.italic);
        self.bold |= bold;
        self.italic |= italic;
        let text = self.render_inner(t);
        (self.bold, self.italic) = outer;
        let text = if bold { format!("<strong>{text}</strong>") } else { text };
        if italic { format!("<em>{text}</em>") } else { text }
    }

    /// a text of its own within another, such as a note: what is quoted
    /// there is not within the quotation around it
    fn apart(&mut self, t: Tree) -> String {
        let quoted = std::mem::take(&mut self.quoted);
        let text = self.render_inner(t);
        self.quoted = quoted;
        text
    }

    fn render_inner(&mut self, exp: Tree) -> String {
        match exp {
            Tree::Document(be) => {
                let mut body = String::new();
                let mut columns = false;
                // the pictures on the left and the right with text beside them
                let mut beside = [false; 2];
                let mut rows = self.rows(&be).into_iter().peekable();
                let mut parts = be.into_cat_parts().into_iter().enumerate();
                while let Some((i, part)) = parts.next() {
                    if let Some((_, n, styles)) = rows.next_if(|(at, ..)| *at == i) {
                        let row = std::iter::once(part).chain(parts.by_ref().take(n - 1).map(|(_, p)| p));
                        body.push_str(&self.row(row, styles));
                        continue;
                    }
                    // the text after `//columns N` up to the next one or the
                    // end; one column, too, for a page that has several
                    match &part {
                        Tree::PassThrough(line) => {
                            let Some(n) = columns_command(line) else { continue };
                            if columns {
                                body.push_str("</p>\n</div>\n<p>");
                            }
                            columns = true;
                            let _ = write!(body, "</p>\n<div class=\"columns\" style=\"--columns: {n}\">\n<p>");
                        }
                        _ => {
                            let html = self.render_inner(part);
                            body.push_str(&below(html, &mut beside));
                        }
                    }
                }
                if columns {
                    body.push_str("</p>\n</div>\n<p>");
                }
                self.wrap_document(&body)
            }
            Tree::Paragraph() => "</p>\n<p>".to_string(),
            // A single LineBreak is just where the *source* markdown was
            // word-wrapped for editing convenience (see the diary's own
            // rewrap-at-column-42 tooling) -- not an intentional hard break.
            // HTML's whitespace collapsing joins the lines again. An
            // actual `<br>` here would fight justif.js's line breaking by
            // forcing breaks at the source's wrap column instead of letting
            // it choose breakpoints for the actual rendered width.
            Tree::LineBreak() => "\n".to_string(),
            Tree::Literal(s) => render_literal_text(&s),
            Tree::PreformattedLiteral(s) => escape_html(&s),
            Tree::EscapeLit(s) => escape_html(&s),
            Tree::Bold(b) => self.in_font(true, false, *b),
            Tree::Italic(b) => self.in_font(false, true, *b),
            // in bold text only the italics are new
            Tree::BoldItalic(b) => match (self.bold, self.italic) {
                (true, _) => self.in_font(false, true, *b),
                (_, true) => self.in_font(true, false, *b),
                _ => self.in_font(true, true, *b),
            },
            Tree::SmallCaps(b) => format!("<span class=\"smallcaps\">{}</span>", self.render_inner(*b)),
            Tree::CodeBlock(lang, code) => {
                let info = crate::diagram::code_source(&lang);
                let stand_out = highlight::lines(&info);
                let numbers = highlight::numbers(&info);
                let lang_str = self.render_inner(*lang);
                let lang_str = highlight::language(&lang_str);
                let src = crate::diagram::code_source(&code);
                let marks = if self.config.code_colors { highlight::marks(lang_str, &src) } else { Vec::new() };
                let code = if marks.is_empty() && stand_out.is_empty() && numbers.is_none() { self.render_inner(*code) } else { colored(&src, &marks, &stand_out, numbers) };
                let class = if lang_str.is_empty() {
                    String::new()
                } else {
                    // (what follows the language is for other programs)
                    format!(" class=\"language-{}\"", lang_str.replace('"', "&quot;"))
                };
                format!("<pre><code{class}>{code}</code></pre>")
            }
            Tree::InlineCode(b) => {
                let s = escapes::code(&b).map_or_else(|| self.render_inner(*b), |s| render_literal_text(&s));
                format!("<code>{s}</code>")
            }
            Tree::Math(m) => {
                let set = crate::math::mathml(&m.node, &m.tex, m.display, &m.labels);
                if !m.display {
                    return set;
                }
                let whole = m.labels.iter().find(|l| l.row.is_none());
                let id = whole.filter(|l| !l.name.is_empty()).map_or_else(String::new, |l| format!(" id=\"{}\"", escape_attr(&l.name)));
                let number = whole.map_or_else(String::new, |l| format!("<span class=\"number\">{}</span>", escape_attr(&l.shown())));
                format!("<div class=\"formula\"{id}>{set}{number}</div>")
            }
            Tree::Diagram(svg) => format!("<figure class=\"diagram\">{}</figure>", crate::diagram::for_html(&svg)),
            Tree::Heading(b, level, name) => {
                let tag = match level {
                    0 => "h1",
                    1 => "h2",
                    2 => "h3",
                    3 => "h4",
                    4 => "h5",
                    _ => "h6",
                };
                let id = if name.is_empty() {
                    String::new()
                } else {
                    format!(" id=\"{}\"", escape_attr(&name))
                };
                format!(
                    "<{tag} class=\"heading-{}\"{id}>{}</{tag}>",
                    level + 1,
                    self.render_inner(*b)
                )
            }
            // a color is a name (`\{mdg}`) before what it colors, not a
            // parent of it; the chapter mark and the margin note read it
            // with `leading_color` and resolve it through the style sheet's
            // `--<name>`. Anywhere
            // else it colors nothing (`mato lint` warns).
            Tree::Color(_) => String::new(),
            // two elements, as in the PDF: a fairly large colored letter in
            // the margin, and a huge pale watermark letter lower on the
            // page, always light grey (.chapter-watermark in default.css).
            // `article` is `position: relative` as their root.
            Tree::ChapterMark(b) => {
                let color = leading_color(&b);
                let letter = self.render_inner(*b);
                match color {
                    Some(color_name) => format!(
                        "<span class=\"chapter-mark\" style=\"color:var(--{name})\">{letter}</span>\
                         <span class=\"chapter-watermark\" aria-hidden=\"true\">{letter}</span>",
                        name = escape_attr(&color_name),
                    ),
                    None => format!("<span class=\"chapter-mark\">{letter}</span>"),
                }
            }
            // `lines` (how many lines the letter spans, 2 for a single `%` -- see parser.rs's
            // parse_drop_cap, level+1) scales the letter size, so a 3-line
            // drop cap actually reads as bigger than a 2-line one, the same
            // relative relationship the PDF has. See .dropcap in
            // default.css for why this is a single plain span, not split
            // across an outer float + inner glyph span (that split was a
            // dead end -- reverted).
            Tree::DropCap(c, lines) => format!(
                "<span class=\"dropcap\" style=\"--dropcap-lines:{lines}\">{}</span>",
                escape_html(&c.to_string())
            ),
            Tree::Quote(b) => {
                let (open, close) = match self.config.quotes {
                    Lang::En if self.quoted == 0 => ("&ldquo;", "&rdquo;"),
                    Lang::De if self.quoted == 0 => ("&bdquo;", "&ldquo;"),
                    l => l.quotes_at(self.quoted),
                };
                self.quoted += 1;
                let text = self.render_inner(*b);
                self.quoted -= 1;
                format!("{open}{text}{close}")
            }
            Tree::Footnote(b) => {
                self.footnote_counter += 1;
                let n = self.footnote_counter;
                let body = self.apart(*b);
                self.footnotes.push(body);
                format!(
                    "<sup class=\"footnote-ref\" id=\"fnref-{n}\"><a href=\"#fn-{n}\">{n}</a></sup>"
                )
            }
            // parse_right_sidenote (parser.rs) deliberately eats one space
            // following the sidenote's closing `)`, *when there is one* --
            // the note's own text is set elsewhere. The tree carries no
            // record of whether a space was actually eaten, so this can't
            // just always add one back (a sidenote directly followed by
            // punctuation, e.g. "haben>(...). Das", never had a space to
            // eat in the first place -- unconditionally adding one here
            // produced "haben . Das", a spurious space before the period).
            // hoist_sidenotes (below) restores it conditionally instead,
            // by checking what character actually follows in the rendered
            // output once the aside is spliced out.
            //
            // <span>, deliberately not <aside>: hoist_sidenotes splices
            // this into a <p> as a child, and HTML5 has "aside" (like
            // "div") on its list of tags that implicitly close a <p> --
            // real browsers silently split the paragraph in half right
            // there regardless of what the source markup intended,
            // orphaning the rest of the paragraph's text as bare,
            // unwrapped nodes with none of the CSS a real <p> child gets
            // (found by checking the *parsed* DOM, not just the generated
            // markup string, after a user report -- .closest('p') on the
            // sidenote returned null; its actual parent was <article>).
            // <span> is inline, never triggers this, and CSS `float`
            // computes an element's display to block regardless of its
            // tag either way, so it renders identically.
            // a color at the start of a note colors it, as in the PDF
            Tree::LeftSidenote(b) => {
                format!("<span class=\"note left-label\">{}</span>", self.apart(*b))
            }
            Tree::RightSidenote(b) => {
                let color = leading_color(&b);
                let content = self.apart(*b);
                match color {
                    Some(name) => format!(
                        "<span class=\"note sidenote\" style=\"color:var(--{})\">{content}</span>",
                        escape_attr(&name)
                    ),
                    None => format!("<span class=\"note sidenote\">{content}</span>"),
                }
            }
            Tree::HyperRef(text, url) => {
                let (url, title) = with_title(*url);
                // (rendering has escaped the rest)
                let url = in_address(&self.render_inner(url));
                let text = self.render_inner(*text);
                let link = format!("<a href=\"{url}\"{title}>");
                let figure = text.strip_prefix("<figure").and_then(|t| t.split_once('>'));
                match figure.and_then(|(of, t)| t.split_once('>').map(|(img, rest)| (of, img, rest))) {
                    // an image: the link is in its figure
                    Some((of, img, rest)) if rest.find("</figure>") == Some(rest.len() - "</figure>".len()) => format!("<figure{of}>{link}{img}></a>{rest}"),
                    _ => format!("{link}{text}</a>"),
                }
            }
            Tree::DocRef(target, text) => {
                format!(
                    "<a href=\"#{}\">{}</a>",
                    escape_attr(&target),
                    self.render_inner(*text)
                )
            }
            chain @ Tree::Cat(..) => {
                let mut rows = self.rows(&chain).into_iter().peekable();
                let mut out = String::new();
                let mut parts = chain.into_cat_parts().into_iter().enumerate();
                while let Some((i, p)) = parts.next() {
                    match rows.next_if(|(at, ..)| *at == i) {
                        Some((_, n, styles)) => out.push_str(&self.row(std::iter::once(p).chain(parts.by_ref().take(n - 1).map(|(_, p)| p)), styles)),
                        None => out.push_str(&self.render_inner(p)),
                    }
                }
                out
            }
            Tree::List(b, _level) => format!("<ul>{}</ul>", self.list_items(*b)),
            Tree::ListItem(b, _level) => match *b {
                Tree::Empty() => String::new(),
                other => format!("<li>{}</li>", self.render_inner(other)),
            },
            Tree::OrderedList(b, _, n) => {
                let start = if n == 1 { String::new() } else { format!(" start=\"{n}\"") };
                format!("<ol{start}>{}</ol>", self.list_items(*b))
            }
            Tree::Checkbox(done) => format!("<input type=\"checkbox\" disabled{}> ", if done { " checked" } else { "" }),
            // between paragraphs, not in one: the text after it starts its own
            Tree::BlockQuote(Some(a), b) => format!(
                "</p>\n<div class=\"alert alert-{}\" role=\"note\"><p class=\"alert-title\">{}</p><p>{}</p></div>\n<p>",
                a.name(),
                a.title(self.config.quotes),
                self.render_inner(*b)
            ),
            Tree::BlockQuote(None, b) => format!("</p>\n<blockquote><p>{}</p></blockquote>\n<p>", self.render_inner(*b)),
            Tree::Rule => "<hr>".to_string(),
            Tree::HardBreak => "<br>\n".to_string(),
            Tree::Titled(b, _) => self.render_inner(*b),
            Tree::Strike(b) => format!("<del>{}</del>", self.render_inner(*b)),
            Tree::Source(b, _) | Tree::Cite(b, _) => self.render_inner(*b),
            Tree::IndexMark(b, _) => self.render_inner(*b),
            Tree::Place(name) => format!("<span id=\"{}\"></span>", escape_attr(&name)),
            Tree::Index(entries) => {
                let mut out = String::from("<nav class=\"index\"><ul>");
                for e in entries {
                    let letter = if e.new_letter { " index-letter" } else { "" };
                    let _ = write!(out, "<li class=\"index-{}{letter}\">{}", e.level + 1, self.render_inner(e.text));
                    // a section once, and where there is none a number
                    let mut seen: Vec<String> = Vec::new();
                    for (i, p) in e.places.into_iter().enumerate() {
                        let name = p.section.unwrap_or_else(|| (i + 1).to_string());
                        if !seen.contains(&name) {
                            let _ = write!(out, ", <a href=\"#{}\">{}</a>", escape_attr(&p.anchor), escape_html(&name));
                            seen.push(name);
                        }
                    }
                    out.push_str("</li>");
                }
                out + "</ul></nav>"
            }
            // (there are none: `page_refs` names the heading)
            Tree::PageNumber(_) => String::new(),
            Tree::HeadingNumber(n, label) if label.is_empty() => format!("<span class=\"number\">{n}</span> "),
            Tree::HeadingNumber(_, label) => format!("<span class=\"number chapter\">{label}</span> "),
            Tree::Toc(mut entries) => {
                // (a list of figures has no level 0)
                let top = entries.iter().map(|e| e.level).min().unwrap_or(0);
                let figures = top > 0;
                entries.iter_mut().for_each(|e| e.level -= top);
                let numbered = entries.iter().any(|e| !e.number.is_empty());
                let mut out = format!("<nav class=\"toc{}\"><ul>", if figures { " figures" } else if numbered { " numbered" } else { "" });
                for e in entries {
                    let number = if e.number.is_empty() { String::new() } else { format!("<span class=\"number\">{}</span> ", e.number) };
                    let _ = write!(out, "<li class=\"toc-{}\"><a href=\"#{}\">{number}{}</a></li>", e.level + 1, escape_attr(&e.anchor), self.render_inner(e.text));
                }
                out + "</ul></nav>"
            }
            Tree::Figure(f) => {
                let id = if f.name.is_empty() { String::new() } else { format!(" id=\"{}\"", escape_attr(&f.name)) };
                let body = self.render_inner(f.body);
                let caption = self.render_inner(f.caption);
                if let Some(rest) = body.strip_prefix("<table") {
                    let caption = if caption.is_empty() { caption } else { format!("<caption>{caption}</caption>") };
                    format!("<table{id}{}", rest.replacen('>', &format!(">{caption}"), 1))
                } else if let Some(rest) = body.strip_prefix("<figure") {
                    let caption = if caption.is_empty() { caption } else { format!("<figcaption>{caption}</figcaption>") };
                    let rest = rest.strip_suffix("</figure>").unwrap_or(rest);
                    format!("<figure{id}{rest}{caption}</figure>")
                } else {
                    // (a diagram shown as code)
                    format!("{body}<span class=\"caption\"{id}>{caption}</span>")
                }
            }
            Tree::Bibliography(works) => {
                let mut out = String::from("<ul class=\"bibliography\">");
                for w in works {
                    let label = w.label.map_or_else(String::new, |l| format!("<span class=\"label\">{}</span> ", escape_html(&l)));
                    let _ = write!(out, "<li id=\"{}\">{label}{}</li>", escape_attr(&w.anchor), self.render_inner(w.text));
                }
                out + "</ul>"
            }
            Tree::Table(t) => {
                let rows = t.rows.len();
                let spans: Vec<Vec<_>> = (0..rows).map(|r| (0..t.align.len()).map(|c| t.span(r, c)).collect()).collect();
                let mut out = String::from("<table>");
                for (i, row) in t.rows.into_iter().enumerate() {
                    let tag = if i == 0 { "th" } else { "td" };
                    out.push_str(["<thead><tr>", "<tbody><tr>", "<tr>"][i.min(2)]);
                    for ((cell, a), span) in row.into_iter().zip(&t.align).zip(&spans[i]) {
                        let Some((high, wide)) = *span else { continue };
                        let mut over = String::new();
                        for (name, n) in [("colspan", wide), ("rowspan", high)] {
                            if n > 1 {
                                let _ = write!(over, " {name}=\"{n}\"");
                            }
                        }
                        let align = match a {
                            Align::Left => "",
                            Align::Center => " style=\"text-align:center\"",
                            Align::Right => " style=\"text-align:right\"",
                        };
                        let _ = write!(out, "<{tag}{over}{align}>{}</{tag}>", self.render_inner(cell));
                    }
                    out.push_str(if i == 0 { "</tr></thead>" } else { "</tr>" });
                    if i > 0 && i + 1 == rows {
                        out.push_str("</tbody>");
                    }
                }
                out + "</table>"
            }
            Tree::MetaDataBlock(b) => {
                self.render_inner(*b);
                String::new()
            }
            Tree::MetaDataItem(key, value) => {
                if key.eq_ignore_ascii_case("title") {
                    self.title = Some(value);
                } else if key.eq_ignore_ascii_case("author") {
                    self.author = Some(value);
                } else {
                    self.meta.push((key.to_lowercase(), value));
                }
                String::new()
            }
            Tree::ImageSizeSpec(_, _) => String::new(), // (part of the image)
            Tree::Image(caption, path, size) => {
                let (figure, style) = placed(&size);
                let (path, title) = with_title(*path);
                let path_str = self.render_inner(path).replace('"', "&quot;");
                let caption_html = self.render_inner(*caption);
                if caption_html.is_empty() {
                    format!("<figure{figure}><img src=\"{path_str}\" alt=\"\"{title}{style}></figure>")
                } else {
                    format!(
                        "<figure{figure}><img src=\"{}\" alt=\"{}\"{title}{style}><figcaption>{}</figcaption></figure>",
                        path_str,
                        without_tags(&caption_html),
                        caption_html
                    )
                }
            }
            // <span>, not <div> -- normally a sibling at the top level
            // (harmless either way there), but hoist_sidenotes carries a
            // .left-label's trailing VSpace along into a <p> as a child,
            // and "div" implicitly closes a <p> in every real browser
            // (see the RightSidenote match arm above for the fuller
            // story). Currently has zero CSS of its own either way, so
            // nothing else depends on the tag name.
            Tree::VSpace() => "<span class=\"vspace\"></span>".to_string(),
            Tree::Empty() => String::new(),
            Tree::EmDash => "&mdash;".to_string(),
            Tree::EnDash => "&ndash;".to_string(),
            Tree::SingleQuote(opens) => self.config.quotes.single_quote(opens).to_string(),
            // a page has no page breaks
            Tree::PassThrough(_) => String::new(),
        }
    }

    /// justif.js only supports a float as a paragraph's *first* child, and
    /// only a single one -- per its own docs, it "leaves paragraphs on
    /// native layout" if they contain "floats, except a single one as the
    /// paragraph's first child." RightSidenote renders as a `float:right`
    /// `<aside>` wherever it falls in the source text, almost always
    /// mid-paragraph -- and justif's fallback for that unsupported case
    /// doesn't cleanly skip the paragraph, it corrupts the markup (closes
    /// the `<p>` early, leaves the rest of the sentence as bare text
    /// outside any paragraph at all -- found by inspecting the post-justif
    /// DOM after a user report that sidenotes were breaking
    /// justification).
    ///
    /// Splices each sidenote to be a preceding SIBLING of its enclosing
    /// `<p>`, not a child of it (an earlier version of this hoisted it to
    /// be the first child instead -- broke again, differently, on a
    /// paragraph that also opens with a `.dropcap` float: two floats in
    /// one paragraph is still over justif's "a SINGLE one" limit even
    /// when both are technically at/near the front). A float doesn't need
    /// to be a literal child of the paragraph it visually sits beside --
    /// CSS float layout affects any subsequent inline content in the same
    /// block formatting context, not just literal DOM children -- so
    /// pulling it out entirely keeps every paragraph's own float count at
    /// zero or one (just its own drop cap, if any) regardless of whether
    /// it also carries a sidenote.
    ///
    /// A `.left-label` moves to the start of its paragraph, too, whose tag
    /// then says so (see JUSTIF_SCRIPT's `.has-sidenote` exclusion).
    ///
    /// Has to be a plain string splice done on the fully-rendered body,
    /// not a tree restructure -- the flat `</p>\n<p>`-marker paragraph
    /// model here (see wrap_document below) has no tree node representing
    /// "a paragraph" to hoist content within. Costs the sidenote its exact
    /// source-position anchor (it now visually sits at the top of its
    /// paragraph rather than beside the sentence it originally followed)
    /// -- an acceptable trade for a floated margin note, and it's what
    /// keeps justif's own justification from breaking instead.
    fn hoist_sidenotes(html: &str) -> String {
        const ASIDE_OPEN: &str = "<span class=\"note sidenote\">";
        const ASIDE_CLOSE: &str = "</span>";
        const LABEL_OPEN: &str = "<span class=\"note left-label\">";
        const LABEL_CLOSE: &str = "</span>";
        const P_OPEN: &str = "<p>";
        const P_OPEN_SIDENOTE: &str = "<p class=\"has-sidenote\">";
        // Also excludes text-indent (preamble.css) -- unlike a right
        // sidenote (which can land mid-paragraph anywhere, indent status
        // unaffected), a paragraph with a left label is always a
        // section-opener the same way one right after a real heading is,
        // and the PDF does not indent those either.
        const P_OPEN_LABEL: &str = "<p class=\"has-sidenote after-label\">";

        let mut out = String::with_capacity(html.len());
        let mut insert_at: Option<usize> = None;
        // Which paragraph tag is currently open, and whether a sidenote
        // has actually landed in it -- finalized (upgraded to carry the
        // has-sidenote marker JUSTIF_SCRIPT excludes from justif, see
        // above) whenever a new "<p>" starts or input runs out, since
        // that's the only point this function knows for certain no more
        // asides can land in the one before it.
        let mut cur_p_start: Option<usize> = None;
        let mut cur_p_has_sidenote = false;
        // True when the currently-open paragraph's tag was already
        // marked because of a .left-label in it, as opposed to plain P_OPEN needing a
        // later replace_range if a sidenote also lands in it. Guards that
        // replace_range: it hardcodes P_OPEN.len() as the byte range to
        // replace, which would corrupt an already-longer marked tag if a
        // paragraph gets marked both ways (a rare but real case -- a
        // labeled paragraph that also contains a sidenote).
        let mut cur_p_already_marked = false;
        let mut rest = html;
        // Where each marker next occurs in `html` (usize::MAX: no more),
        // searched again only once the loop has passed it. Searching the
        // rest for all three every round made a document of many
        // paragraphs without margin notes quadratic.
        const MARKERS: [&str; 3] = [P_OPEN, ASIDE_OPEN, LABEL_OPEN];
        let mut next = [0usize; 3];
        let mut searched = false;

        loop {
            let off = html.len() - rest.len();
            for (n, m) in next.iter_mut().zip(MARKERS) {
                if !searched || (*n != usize::MAX && *n < off) {
                    *n = rest.find(m).map_or(usize::MAX, |p| off + p);
                }
            }
            searched = true;
            let [next_p, next_aside, next_label] = next.map(|n| (n != usize::MAX).then(|| n - off));
            // Whichever of the three markers comes first in the remaining
            // text wins this iteration.
            let mut candidates = [
                (0u8, next_p),
                (1u8, next_aside),
                (2u8, next_label),
            ];
            candidates.sort_by_key(|&(_, p)| p.unwrap_or(usize::MAX));
            let (kind, pos) = match candidates[0] {
                (_, None) => {
                    out.push_str(rest);
                    break;
                }
                (k, Some(p)) => (k, p),
            };
            out.push_str(&rest[..pos]);

            if kind == 0 {
                if cur_p_has_sidenote && !cur_p_already_marked {
                    if let Some(start) = cur_p_start {
                        out.replace_range(start..start + P_OPEN.len(), P_OPEN_SIDENOTE);
                    }
                }
                // Record the position BEFORE "<p>" (not after) -- hoisted
                // asides land as preceding siblings of the paragraph, kept
                // entirely out of its own float count. Stable even after
                // later insert_str calls below shift everything *after*
                // it -- inserting at a later byte offset never moves an
                // earlier one.
                cur_p_start = Some(out.len());
                cur_p_has_sidenote = false;
                out.push_str(P_OPEN);
                cur_p_already_marked = false;
                insert_at = Some(out.len());
                rest = &rest[pos + P_OPEN.len()..];
            } else if kind == 2 {
                let after = &rest[pos..];
                let (Some(end), Some(start)) = (span_close(after), cur_p_start) else {
                    out.push_str(after);
                    break;
                };
                // to the paragraph's start, whose tag says so
                let label = after[..end + LABEL_CLOSE.len()].to_string();
                // text after a heading, a list … has no paragraph of its
                // own yet: the note opens one, not to stand beside the one before
                let since = &out[start..];
                let block_end = ["</h1>", "</h2>", "</h3>", "</h4>", "</h5>", "</h6>", "</ul>", "</ol>", "</pre>", "</table>", "</figure>", "<hr>"]
                    .iter()
                    .filter_map(|t| since.rfind(t).map(|i| i + t.len()))
                    .max()
                    .filter(|_| since.matches("<li>").count() == since.matches("</li>").count());
                if let Some(i) = block_end {
                    let mut at = start + i;
                    // a chapter mark between the two stays with the heading
                    let between = out[at..].replace("<span class=\"vspace\"></span>", "");
                    let between = between.trim();
                    if between.is_empty() || between.starts_with("<span class=\"chapter-mark\"") && between.ends_with("</span>") && between.matches("<span").count() <= 2 {
                        at = out.len();
                    }
                    let text = out.split_off(at);
                    out.push_str("\n</p>\n");
                    cur_p_start = Some(out.len());
                    out.push_str(P_OPEN_LABEL);
                    out.push_str(&label);
                    insert_at = Some(out.len());
                    cur_p_already_marked = true;
                    out.push_str(text.trim_start());
                    rest = after[end + LABEL_CLOSE.len()..].trim_start_matches(if text.trim().is_empty() { [' ', '\n'] } else { ['\0'; 2] });
                    continue;
                }
                if !cur_p_already_marked {
                    out.replace_range(start..start + P_OPEN.len(), P_OPEN_LABEL);
                    cur_p_already_marked = true;
                    insert_at = insert_at.map(|i| i + P_OPEN_LABEL.len() - P_OPEN.len());
                }
                let at = insert_at.unwrap_or(out.len());
                out.insert_str(at, &label);
                insert_at = Some(at + label.len());
                rest = after[end + LABEL_CLOSE.len()..].trim_start_matches(if out.ends_with(&label) { [' ', '\n'] } else { ['\0'; 2] });
            } else {
                let after = &rest[pos..];
                let Some(close_rel) = span_close(after) else {
                    // Unterminated -- shouldn't happen from our own
                    // renderer, but don't lose data if it somehow does.
                    out.push_str(after);
                    break;
                };
                let end = close_rel + ASIDE_CLOSE.len();
                let aside = &after[..end];
                match insert_at {
                    // Insert right after whatever was last hoisted into
                    // this paragraph too, so multiple sidenotes in one
                    // paragraph still land in their original relative
                    // order rather than reversed.
                    Some(idx) => {
                        out.insert_str(idx, aside);
                        insert_at = Some(idx + aside.len());
                        cur_p_has_sidenote = true;
                    }
                    None => out.push_str(aside), // no enclosing <p> yet -- shouldn't happen
                }
                rest = &after[end..];

                // parse_right_sidenote (parser.rs) eats one space after the
                // sidenote's closing `)`, *when there is one* -- needed on
                // the paper's side -- but the tree
                // carries no record of whether it actually ate one, so it
                // can't just always be added back here: a sidenote directly
                // followed by punctuation (e.g. "haben>(...). Das") never
                // had a space to eat, and blindly restoring one produced
                // "haben . Das" instead. Infer it from what actually
                // follows in THIS rendering instead: prose always has a
                // space before the next word, so if a letter/digit is what
                // immediately continues the sentence, a space was eaten and
                // belongs here (at the aside's original position -- `out`'s
                // current tail, since the aside's own text was spliced in
                // earlier via insert_str, never appended here); if it's
                // punctuation, whitespace, or a tag, nothing was eaten.
                if rest.chars().next().is_some_and(char::is_alphanumeric) {
                    out.push(' ');
                }
            }
        }
        // Finalize the last paragraph too -- the loop exits via the
        // (None, None) arm above without another "<p>" to trigger it.
        if cur_p_has_sidenote && !cur_p_already_marked {
            if let Some(start) = cur_p_start {
                out.replace_range(start..start + P_OPEN.len(), P_OPEN_SIDENOTE);
            }
        }
        out
    }

    fn wrap_document(&mut self, body: &str) -> String {
        // Paragraphs arrive as bare text separated by `</p>\n<p>` markers
        // (see the Paragraph() match arm) rather than proper open/close
        // pairs, since the tree has no explicit "start of paragraph" node --
        // wrap the whole thing in one opening/closing tag pair to balance it.
        let mut body = format!("<p>{body}</p>");
        if body.contains("<div class=\"columns\"") {
            // no empty paragraphs around them
            for (empty, none) in [("<p></p>\n<div class=\"columns\"", "<div class=\"columns\""), ("<p>\n</p>\n<div class=\"columns\"", "<div class=\"columns\""), ("<p></p>\n</div>", "</div>"), ("<p>\n</p>\n</div>", "</div>"), ("\">\n<p></p>", "\">"), ("\">\n<p>\n</p>", "\">"), ("</div>\n<p></p>", "</div>"), ("</div>\n<p>\n</p>", "</div>")] {
                body = body.replace(empty, none);
            }
        }
        if body.contains("<blockquote>") {
            for (empty, none) in [("<p></p>\n<blockquote>", "<blockquote>"), ("</blockquote>\n<p></p>", "</blockquote>"), ("</blockquote>\n<p>\n</p>", "</blockquote>"), ("</blockquote>\n<p>\n", "</blockquote>\n<p>")] {
                body = body.replace(empty, none);
            }
        }
        if body.contains("<div class=\"alert ") {
            for (empty, none) in [("<p></p>\n<div class=\"alert ", "<div class=\"alert "), ("</div>\n<p></p>", "</div>"), ("</div>\n<p>\n</p>", "</div>"), ("</div>\n<p>\n", "</div>\n<p>")] {
                body = body.replace(empty, none);
            }
        }
        let article_body = Self::hoist_sidenotes(&body);

        let preamble_css = if let Some(css) = &self.config.css {
            css.clone()
        } else if self.config.skip_preamble {
            String::new()
        } else {
            // the PDF's style sheet; `preamble.css` is its name from when the
            // PDF had none
            ["style.css", "preamble.css"]
                .iter()
                .find_map(|n| locate(&self.config.source_file, n))
                .map(|p| css::Sheet::file(&p).and_then(|s| css::inline_imports(&s)).unwrap_or_else(|e| {
                    eprintln!("mato: {e}");
                    String::new()
                }))
                .unwrap_or_default()
        };

        let footnotes_html = if self.footnotes.is_empty() {
            String::new()
        } else {
            let mut items = String::new();
            for (i, note) in self.footnotes.iter().enumerate() {
                let n = i + 1;
                let _ = write!(
                    items,
                    "<li id=\"fn-{n}\">{note} <a href=\"#fnref-{n}\">&#8617;</a></li>\n"
                );
            }
            format!("<section class=\"footnotes\"><ol>{items}</ol></section>")
        };

        // shown when the style sheet says `.title-page { display: block }`
        let title_page = self.title.as_ref().map_or_else(String::new, |t| {
            let author = self.author.as_ref().map_or_else(String::new, |a| format!("<p>{}</p>", escape_html(a)));
            format!("<header class=\"title-page\"><p>{}</p>{author}</header>\n", escape_html(t))
        });
        let head = self.letter_head();
        let letter_css = if head.is_empty() { "" } else { LETTER_CSS };
        let title_page = title_page + &head;
        let title = self.title.clone().unwrap_or_else(|| "mato document".to_string());
        // mato's -l/--lang values ("den", "en", ...) aren't valid HTML lang
        // attribute values -- map the ones actually in use, fall back to
        // passing the raw code through for anything else.
        let html_lang = match self.config.lang.as_str() {
            "den" => "de",
            "" => "en",
            other => other,
        };

        format!(
            "<!doctype html>\n<html lang=\"{html_lang}\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <title>{title}</title>\n<style>\n{DEFAULT_CSS}\n{letter_css}{code_css}</style>\n\
             <style>\n{preamble_css}\n</style>\n\
             {script}</head>\n<body>\n{title_page}<article>\n{article_body}\n{footnotes_html}\n\
             </article>\n</body>\n</html>\n",
            article_body = own_paragraphs(&article_body),
            title = escape_html(&title),
            code_css = self.config.code_css,
            script = match self.config.justif {
                // (its hyphenation is German)
                true if self.config.quotes != Lang::De && self.config.quotes != Lang::En => format!("{}\n", JUSTIF_SCRIPT.replace("    hyphenate: hyphenateDe,\n", "")),
                true => format!("{JUSTIF_SCRIPT}\n"),
                false => String::new(),
            },
        )
    }
}

const LETTER_CSS: &str = ".letter p { text-align: left; text-indent: 0; margin: 0 0 1em; hyphens: none; }\n.letter .from, .letter .about { text-align: right; }\n";

impl Renderer<'_> {
    /// what a letter has at its beginning; nothing for a document without `to`
    fn letter_head(&self) -> String {
        let mut meta = self.meta.clone();
        meta.extend(self.title.clone().map(|t| ("title".to_string(), t)));
        let Some(l) = crate::typeset::letter::Letter::of(&meta) else { return String::new() };
        let part = |class: &str, lines: &[String]| match lines {
            [] => String::new(),
            l => format!("<p class=\"{class}\">{}</p>\n", l.iter().map(|l| escape_html(l)).collect::<Vec<_>>().join("<br>\n")),
        };
        let subject = l.subject.map_or_else(String::new, |s| format!("<p class=\"subject\"><strong>{}</strong></p>\n", escape_html(&s)));
        let about: Vec<String> = l.about.into_iter().chain(l.date).collect();
        format!("<header class=\"letter\">\n{}{}{}{subject}</header>\n", part("from", &l.from), part("to", &l.to), part("about", &about))
    }
}

impl Render for Renderer<'_> {
    fn render(&mut self, exp: Tree) -> String {
        self.render_inner(exp)
    }
}

/// the color name at the start of a chapter mark or margin note
fn leading_color(t: &Tree) -> Option<String> {
    match t {
        Tree::Color(c) => match c.as_ref() {
            Tree::Literal(name) => Some(name.trim().to_string()),
            _ => None,
        },
        Tree::Cat(..) => leading_color(t.cat_parts()[0]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_no_text_begins_below_a_picture_beside_it() {
        use super::{new, Config};
        use crate::Render;
        let html = |text: &str| {
            let config = Config::default();
            let mut render: Box<dyn Render + '_> = Box::new(new(&config));
            crate::transform(&mut render, &mut crate::create_html_chain(&config, true), &config, text)
        };
        let out = html("![a|right 30%](a.png)\n\nText.\n\n## One\n\n## Two\n");
        assert_eq!(out.matches("style=\"clear:right\"").count(), 1, "{out}");
        assert!(out.find("style=\"clear:right") < out.find(">One<"), "{out}");
        assert!(html("![a/n/|left 30%](a.png)\n\nText.\n\n| a |\n|---|\n| b |\n").contains("<table style=\"clear:left\">"));
        assert!(html("![a|left](a.png)\n\n![a|right](a.png)\n\n# One\n").contains("clear:both"));
        assert!(!html("![a|30%](a.png)\n\nText.\n\n# One\n").contains("style=\"clear:"));
    }

    #[test]
    fn code_in_colors_keeps_its_text() {
        let config = crate::config::Config::default();
        let page = |md: &str| {
            let html = crate::Render::render(&mut super::new(&config), crate::parser::Parser::parse(md));
            html.split_once("<article>").unwrap().1.split_once("</article>").unwrap().0.trim().to_owned()
        };
        assert_eq!(page("```js {2}\nif (a<b)\n`x\ny`\n```"), "<pre><code class=\"language-js\"><span class=\"keyword\">if</span> (a&lt;b)\n<span class=\"marked\"><span class=\"string\">`x</span>\n</span><span class=\"string\">y`</span>\n</code></pre>");
        assert_eq!(page("```\nif 1\n```"), "<pre><code>if 1\n</code></pre>");
        assert_eq!(page("```x {2,numbers=9}\na\nb\n```"), "<pre><code class=\"language-x\"><span class=\"n\" data-n=\"9\"></span>a\n<span class=\"marked\"><span class=\"n\" data-n=\"10\"></span>b\n</span></code></pre>");
        assert_eq!(page("| a | b |\n|---|---|\n| c ||\n| d | e |\n| ^^ | f |"), "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td colspan=\"2\">c</td></tr><tr><td rowspan=\"2\">d</td><td>e</td></tr><tr><td>f</td></tr></tbody></table>");
        assert_eq!(page("``` {1}\n\n```"), "<pre><code><span class=\"marked\">\n</span></code></pre>");
        for (lang, src) in [("rust", "/* a\n\nb */ 'x' \"é\n🍅\" 1\n"), ("html", "<a b=\"c\nd\">&amp;</a>\n"), ("diff", "+\n-\n\n@@\n")] {
            let html = page(&format!("```{lang} {{1,3}}\n{src}```"));
            let text = super::without_tags(&html).replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&");
            assert_eq!(text.trim(), src.trim(), "{html}");
        }
    }

    #[test]
    fn text_has_paragraphs_of_its_own() {
        for (html, own) in [
            ("<p>a</p>\n<p></p>", "<p>a</p>\n"),
            ("<p><h1>a</h1><span class=\"vspace\"></span>\nb</p>", "<h1>a</h1><span class=\"vspace\"></span>\n<p>b</p>"),
            ("<p>\u{a0}</p>", "<p>\u{a0}</p>"),
            ("<p>a<hr>b <em>c</em></p>", "<p>a</p><hr><p>b <em>c</em></p>"),
            ("<p class=\"x\">a<pre><p>b</p></pre></p>", "<p class=\"x\">a</p><pre><p>b</p></pre>"),
            ("<p><ul><li>a<ul><li><p>b</p></li></ul></li></ul></p>", "<ul><li>a<ul><li><p>b</p></li></ul></li></ul>"),
            ("<ul><li></p>\n<blockquote><p>a</p></blockquote>\n<p></li></ul>", "<ul><li>\n<blockquote><p>a</p></blockquote>\n</li></ul>"),
            ("<p>a <em>b<figure><img></figure>c</em> d</p>", "<p>a <em>b<figure><img></figure>c</em> d</p>"),
            ("<p><a title=\"<p>\" href=\"\">b</a></p>", "<p><a title=\"<p>\" href=\"\">b</a></p>"),
        ] {
            assert_eq!(super::own_paragraphs(html), own);
        }
    }

    #[test]
    fn code_gets_its_characters_back() {
        assert_eq!(super::render_literal_text("10 \\(en 12 \\[u2192] a\\~b < c"), "10 \u{2013} 12 \u{2192} a\u{a0}b &lt; c");
    }
    #[test]
    fn small_caps_escapes_become_letters() {
        assert_eq!(super::render_literal_text("\\[K.sc]\\[a.sc]p & x"), "Kap &amp; x");
    }

    #[test]
    fn quotation_marks_of_the_language() {
        let mut config = crate::config::Config::default();
        for (german, want) in [(false, "&ldquo;Ja&rdquo;"), (true, "&bdquo;Ja&ldquo;")] {
            config.quotes = if german { crate::lang::Lang::De } else { crate::lang::Lang::En };
            let mut r: Box<dyn crate::Render + '_> = Box::new(super::new(&config));
            let html = crate::transform(&mut r, &mut crate::process::code_block::CodeBlockProcessor {}, &config, "Er sagte \"Ja\" dazu.");
            assert!(html.contains(want), "{html}");
        }
    }

    #[test]
    fn addresses_are_escaped_once() {
        let config = crate::config::Config::default();
        let mut r: Box<dyn crate::Render + '_> = Box::new(super::new(&config));
        let html = crate::transform(&mut r, &mut crate::process::code_block::CodeBlockProcessor {}, &config, "[x](u?a=1&b=2) <https://v.w/?a=1&b=2> ![y](p&q.png \"T\")");
        for part in ["href=\"u?a=1&amp;b=2\"", "href=\"https://v.w/?a=1&amp;b=2\"", "src=\"p&amp;q.png\""] {
            assert!(html.contains(part), "{part}: {html}");
        }
    }

    #[test]
    fn left_notes_stand_beside_their_own_paragraph() {
        let config = crate::config::Config::default();
        let page = |md: &str| {
            let mut r: Box<dyn crate::Render + '_> = Box::new(super::new(&config));
            let html = crate::transform(&mut r, &mut crate::process::code_block::CodeBlockProcessor {}, &config, md);
            html[html.find("<article>").unwrap()..].to_string()
        };
        let label = |t: &str| format!("<p class=\"has-sidenote after-label\"><span class=\"note left-label\">{t}</span>");
        assert!(page("a\n\n<(n)\nb").contains(&format!("{}b", label("n"))));
        let html = page("<(the `x` {Sc} _i_ 12) b");
        assert!(html.contains("<code>x</code>") && html.contains("<em>i</em>") && html.contains("</span>b"), "{html}");
        // the right one ends where it ends, too
        let html = page("a >({Sc} 12 `x` end) b");
        assert!(html.contains("end</span>a"), "{html}");
        for before in ["## h", "## h\n>>(V)", "- x", "> q", "| a |\n|---|\n| b |"] {
            let html = page(&format!("a\n\n{before}\n\n<(n)\nb"));
            assert!(html.contains(&format!("{}b", label("n"))), "{before}: {html}");
        }
    }
}
