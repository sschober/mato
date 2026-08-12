//! HTML rendering backend.
//!
//! Semantic HTML for prose (paragraphs, headings, bold/italic/code, lists,
//! links, footnotes, images), styled to broadly match the groff/PDF
//! backend's typography (same font choices, same justif.js Knuth-Plass +
//! hanging-punctuation library the PDF side's own K-P engine is modeled
//! after) -- including drop caps, the chapter-mark watermark letter, and
//! margin-note styling as CSS approximations of their troff-positioned
//! counterparts (see the DropCap/ChapterMark/RightSidenote match arms and
//! default.css) -- exact positioning isn't reproduced (HTML has no real
//! print-margin concept to place a note *in*), but the visual character is.
use std::fmt::Write as _;

use crate::config::Config;
use crate::{locate_and_load_preamble, syntax::DocType, Render, Tree};

const PREAMBLE_FILE_NAME: &str = "preamble.css";
const DEFAULT_CSS: &str = include_str!("default.css");

/// Justif (https://justif.lyall.co) -- Knuth-Plass justification and
/// hanging punctuation for the web, from the same author as the reference
/// site used when building the PDF side's own K-P optical margin
/// protrusion. `justify()` is called explicitly (rather than using the
/// `justif/auto` convenience script) so German hyphenation
/// (`justif/hyphenate/de`) can be wired in -- the diary is written in
/// German, and the auto-loader defaults to no hyphenation dictionary.
const JUSTIF_SCRIPT: &str = r#"<script type="module">
import { justify } from "https://cdn.jsdelivr.net/npm/justif@0.7.2/dist/index.js";
import { hyphenateDe } from "https://cdn.jsdelivr.net/npm/justif@0.7.2/dist/hyphenate/de.js";
document.fonts.ready.then(() => {
  justify(document.querySelectorAll("article p, article li, article blockquote"), {
    hyphenate: hyphenateDe,
  });
});
</script>"#;

pub struct Renderer<'a> {
    footnotes: Vec<String>,
    footnote_counter: usize,
    title: Option<String>,
    doc_type: DocType,
    config: &'a Config,
}

pub fn new(config: &Config) -> Renderer<'_> {
    Renderer {
        footnotes: Vec::new(),
        footnote_counter: 0,
        title: None,
        doc_type: DocType::DEFAULT,
        config,
    }
}

/// escapes text for safe placement in HTML text content (not attributes --
/// callers embedding into an attribute value additionally need to escape `"`).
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

/// Renders a Literal/PreformattedLiteral's raw text as safe HTML: escapes
/// the plain text, and separately reverses the canonicalize process step's
/// (process/canonicalize.rs) groff-specific old-style-figure escaping
/// (`\[one.oldstyle]` etc., baked into Literal text at the tree level,
/// before any renderer sees it) back to plain digits, wrapped in a span
/// that asks the font for the same old-style-figures OpenType feature via
/// CSS instead (Alegreya, the diary's body font, supports it) -- same
/// typographic intent, HTML's own mechanism for it rather than groff's.
fn render_literal_text(s: &str) -> String {
    const DIGITS: &[(&str, char)] = &[
        ("zero", '0'), ("one", '1'), ("two", '2'), ("three", '3'), ("four", '4'),
        ("five", '5'), ("six", '6'), ("seven", '7'), ("eight", '8'), ("nine", '9'),
    ];
    if !s.contains(".oldstyle]") {
        return escape_html(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let mut in_run = false;
    while let Some(start) = rest.find("\\[") {
        if start > 0 {
            if in_run {
                out.push_str("</span>");
                in_run = false;
            }
            out.push_str(&escape_html(&rest[..start]));
        }
        let Some(end) = rest[start..].find(']').map(|i| start + i) else {
            if in_run {
                out.push_str("</span>");
                in_run = false;
            }
            out.push_str(&escape_html(&rest[start..]));
            rest = "";
            break;
        };
        let name = &rest[start + 2..end];
        let digit = name
            .strip_suffix(".oldstyle")
            .and_then(|suffix| DIGITS.iter().find(|(n, _)| *n == suffix))
            .map(|(_, d)| *d);
        match digit {
            Some(d) => {
                if !in_run {
                    out.push_str("<span class=\"oldstyle-nums\">");
                    in_run = true;
                }
                out.push(d);
            }
            None => {
                if in_run {
                    out.push_str("</span>");
                    in_run = false;
                }
                out.push_str(&escape_html(&rest[start..=end]));
            }
        }
        rest = &rest[end + 1..];
    }
    if in_run {
        out.push_str("</span>");
    }
    out.push_str(&escape_html(rest));
    out
}

fn escape_attr(s: &str) -> String {
    escape_html(s).replace('"', "&quot;")
}

impl Renderer<'_> {
    fn render_inner(&mut self, exp: Tree) -> String {
        match exp {
            Tree::Document(dt, be) => {
                self.doc_type = dt;
                let body = self.render_inner(*be);
                self.wrap_document(&body)
            }
            Tree::Paragraph() => "</p>\n<p>".to_string(),
            // A single LineBreak is just where the *source* markdown was
            // word-wrapped for editing convenience (see the diary's own
            // rewrap-at-column-42 tooling) -- not an intentional hard break.
            // groff/mom's fill mode absorbs a bare "\n" the same way (joins
            // it back into the running line), which is why mom.rs also just
            // emits a literal "\n" here rather than a forced break; HTML's
            // default whitespace collapsing does the equivalent job. An
            // actual `<br>` here would fight justif.js's line breaking by
            // forcing breaks at the source's wrap column instead of letting
            // it choose breakpoints for the actual rendered width.
            Tree::LineBreak() => "\n".to_string(),
            Tree::Literal(s) => render_literal_text(&s),
            Tree::PreformattedLiteral(s) => escape_html(&s),
            Tree::EscapeLit(s) => escape_html(&s),
            Tree::Bold(b) => format!("<strong>{}</strong>", self.render_inner(*b)),
            Tree::Italic(b) => format!("<em>{}</em>", self.render_inner(*b)),
            Tree::BoldItalic(b) => format!("<strong><em>{}</em></strong>", self.render_inner(*b)),
            Tree::SmallCaps(b) => format!("<span class=\"smallcaps\">{}</span>", self.render_inner(*b)),
            Tree::CodeBlock(lang, code) => {
                let lang_str = self.render_inner(*lang);
                let class = if lang_str.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"language-{}\"", escape_attr(&lang_str))
                };
                format!("<pre><code{}>{}</code></pre>", class, self.render_inner(*code))
            }
            Tree::InlineCode(b) => format!("<code>{}</code>", self.render_inner(*b)),
            Tree::Heading(b, level, name) => {
                let tag = match level {
                    0 => "h1",
                    1 => "h2",
                    2 => "h3",
                    _ => "h4",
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
            // Color is not, structurally, "wrap this content in a color" --
            // like in mom.rs, it's a color *name* (e.g. from `\{mdg}`) that
            // appears as a Cat sibling immediately before whatever it's
            // meant to color (ChapterMark's letter, in the diary's case),
            // not as a parent wrapping it. Rendered to the same ".COLOR
            // name\n" marker convention mom.rs's own Tree::Color arm uses,
            // so ChapterMark below can find and strip it the same way
            // mom.rs's own ChapterMark arm does, then resolved to an actual
            // value by preamble.css via a `--mato-<name>` custom property --
            // same indirection as groff's `.NEWCOLOR name ...`, different
            // renderer.
            Tree::Color(b) => format!(".COLOR {}\n", self.render_inner(*b)),
            // mom.rs's own ChapterMark arm produces two visually distinct
            // things from this one node: a moderately-large colored letter
            // placed in the right margin (`.MN RIGHT .PT_SIZE +48`), and a
            // *separate*, huge, pale-grey watermark letter positioned lower
            // on the page via absolute troff motion escapes (always
            // lightgrey, regardless of the margin letter's own color).
            // Reproduced here as two elements too: the small colored badge
            // inline where the mark appears in the text, plus an
            // absolutely-positioned (CSS, not exact troff-motion-equivalent
            // -- see .chapter-watermark in default.css) large pale
            // watermark letter behind the entry's opening. `article` is
            // given `position: relative` as the positioning root for it.
            Tree::ChapterMark(b) => {
                let content = self.render_inner(*b);
                match content
                    .strip_prefix(".COLOR ")
                    .and_then(|rest| rest.split_once('\n'))
                {
                    Some((color_name, letter)) => format!(
                        "<span class=\"chapter-mark\" style=\"color:var(--mato-{name})\">{letter}</span>\
                         <span class=\"chapter-watermark\" aria-hidden=\"true\">{letter}</span>",
                        name = escape_attr(color_name),
                    ),
                    None => format!("<span class=\"chapter-mark\">{content}</span>"),
                }
            }
            // `lines` (the mom .DROPCAP macro's line-span parameter, 2 for
            // the diary's own single-`%` convention -- see parser.rs's
            // parse_drop_cap, level+1) scales the letter size, so a 3-line
            // drop cap actually reads as bigger than a 2-line one, the same
            // relative relationship the PDF has.
            // The glyph sits in an inner span so the visual top-alignment
            // nudge (a `transform` in the CSS) can be applied there instead
            // of on .dropcap itself -- .dropcap is the *floated* element,
            // and its box is what other engines use to decide how many
            // paragraph lines to indent alongside it. Keeping that box
            // free of any transform (even one that's supposed to be
            // layout-invisible per spec) means there's nothing for a
            // engine to disagree about; only .dropcap's stable `height`
            // governs the wrap, in every browser. See default.css for
            // why this split exists.
            Tree::DropCap(c, lines) => format!(
                "<span class=\"dropcap\" style=\"--dropcap-lines:{lines}\">\
                 <span class=\"dropcap-glyph\">{}</span></span>",
                escape_html(&(c as char).to_string())
            ),
            Tree::Quote(b) => format!("&ldquo;{}&rdquo;", self.render_inner(*b)),
            Tree::Footnote(b) => {
                self.footnote_counter += 1;
                let n = self.footnote_counter;
                let body = self.render_inner(*b);
                self.footnotes.push(body);
                format!(
                    "<sup class=\"footnote-ref\" id=\"fnref-{n}\"><a href=\"#fn-{n}\">{n}</a></sup>"
                )
            }
            Tree::RightSidenote(b) => format!("<aside class=\"sidenote\">{}</aside>", self.render_inner(*b)),
            Tree::HyperRef(text, url) => {
                let url_str = self.render_inner(*url);
                format!(
                    "<a href=\"{}\">{}</a>",
                    escape_attr(&url_str),
                    self.render_inner(*text)
                )
            }
            Tree::DocRef(target, text) => {
                format!(
                    "<a href=\"#{}\">{}</a>",
                    escape_attr(&target),
                    self.render_inner(*text)
                )
            }
            Tree::Cat(a, b) => format!("{}{}", self.render_inner(*a), self.render_inner(*b)),
            Tree::List(b, _level) => format!("<ul>{}</ul>", self.render_inner(*b)),
            Tree::ListItem(b, _level) => match *b {
                Tree::Empty() => String::new(),
                other => format!("<li>{}</li>", self.render_inner(other)),
            },
            Tree::MetaDataBlock(b) => {
                self.render_inner(*b);
                String::new()
            }
            Tree::MetaDataItem(key, value) => {
                if key.eq_ignore_ascii_case("title") {
                    self.title = Some(value);
                }
                String::new()
            }
            Tree::ImageSizeSpec(_, _) => String::new(), // not applied in HTML MVP -- see module doc comment
            Tree::Image(caption, path, _size) => {
                let path_str = self.render_inner(*path);
                let caption_html = self.render_inner(*caption);
                if caption_html.is_empty() {
                    format!("<figure><img src=\"{}\" alt=\"\"></figure>", escape_attr(&path_str))
                } else {
                    format!(
                        "<figure><img src=\"{}\" alt=\"{}\"><figcaption>{}</figcaption></figure>",
                        escape_attr(&path_str),
                        escape_attr(&caption_html),
                        caption_html
                    )
                }
            }
            Tree::VSpace() => "<div class=\"vspace\"></div>".to_string(),
            Tree::Empty() => String::new(),
            Tree::EmDash => "&mdash;".to_string(),
            Tree::EnDash => "&ndash;".to_string(),
        }
    }

    fn wrap_document(&mut self, body: &str) -> String {
        // Paragraphs arrive as bare text separated by `</p>\n<p>` markers
        // (see the Paragraph() match arm) rather than proper open/close
        // pairs, since the tree has no explicit "start of paragraph" node --
        // wrap the whole thing in one opening/closing tag pair to balance it.
        let article_body = format!("<p>{body}</p>");

        let preamble_css = if self.config.skip_preamble {
            String::new()
        } else {
            locate_and_load_preamble(self.config, PREAMBLE_FILE_NAME, "")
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
             <title>{title}</title>\n<style>\n{DEFAULT_CSS}\n</style>\n\
             <style>\n{preamble_css}\n</style>\n\
             {JUSTIF_SCRIPT}\n</head>\n<body>\n<article>\n{article_body}\n{footnotes_html}\n\
             </article>\n</body>\n</html>\n",
            title = escape_html(&title),
        )
    }
}

impl Render for Renderer<'_> {
    fn render(&mut self, exp: Tree) -> String {
        self.render_inner(exp)
    }
}
