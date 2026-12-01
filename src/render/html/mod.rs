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
/// The chain prepares code for groff before any renderer runs: `\\` for a
/// backslash, `\&` in front of a period at a line start, `\[ha]` for `^`
/// (and the parser `\[ga]` for a backtick). HTML wants the characters back.
fn unescape_groff(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains('\\') {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let (text, len) = if tail.starts_with("\\\\") {
            ("\\", 2)
        } else if tail.starts_with("\\&") {
            ("", 2)
        } else if tail.starts_with("\\[ha]") {
            ("^", 5)
        } else if tail.starts_with("\\[ga]") {
            ("`", 5)
        } else {
            ("\\", 1)
        };
        out.push_str(text);
        rest = &tail[len..];
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

fn render_literal_text(s: &str) -> String {
    const DIGITS: &[(&str, char)] = &[
        ("zero", '0'), ("one", '1'), ("two", '2'), ("three", '3'), ("four", '4'),
        ("five", '5'), ("six", '6'), ("seven", '7'), ("eight", '8'), ("nine", '9'),
    ];
    if !s.contains(".oldstyle]") && !s.contains(".sc]") {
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
                // `\[a.sc]` (small caps, also from canonicalize): the plain
                // letter; the surrounding span.smallcaps does the rest
                let mut sc = name.strip_suffix(".sc").map(str::chars);
                match sc.as_mut().map(|c| (c.next(), c.next())) {
                    Some((Some(c), None)) => out.push_str(&escape_html(&c.to_string())),
                    _ => out.push_str(&escape_html(&rest[start..=end])),
                }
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
            // the parser's straight backtick (unclosed, or inside a code block)
            Tree::Literal(s) if s == "\\[ga]" => "`".to_string(),
            Tree::Literal(s) => render_literal_text(&s),
            Tree::PreformattedLiteral(s) => escape_html(&unescape_groff(&s)),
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
            Tree::Diagram(svg) => format!("<figure class=\"diagram\">{}</figure>", crate::diagram::for_html(&svg)),
            // Level 3 (####) is not a heading at all in mom's own rendering
            // -- `.MN LEFT` (see mom.rs's identical `3 == level` special
            // case) floats it as a small label in the left margin beside
            // the paragraph that follows, with none of a real heading's
            // vertical spacing. Treating it as a generic <h4> here (as a
            // uniform level 0..=3 -> h1..=h4 mapping would) introduced
            // exactly the spacing mom never has, and none of the margin
            // positioning it does have (reported: "using #### headers
            // would not introduce a vertical space... but only a new
            // paragraph but with a left sidenote"). mom's `3 == level`
            // branch also never uses `name` (no NAMED id support for this
            // level there either) -- dropped here to match.
            Tree::Heading(b, 3, _) => {
                format!("<span class=\"left-label\">{}</span>", self.render_inner(*b))
            }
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
            // relative relationship the PDF has. See .dropcap in
            // default.css for why this is a single plain span, not split
            // across an outer float + inner glyph span (that split was a
            // dead end -- reverted).
            Tree::DropCap(c, lines) => format!(
                "<span class=\"dropcap\" style=\"--dropcap-lines:{lines}\">{}</span>",
                escape_html(&c.to_string())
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
            // parse_right_sidenote (parser.rs) deliberately eats one space
            // following the sidenote's closing `)`, *when there is one* --
            // needed on the groff side (a literal space there would land
            // right after mom's `.MN OFF\n` line and produce a spurious
            // leading space/indent in troff output). The tree carries no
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
            Tree::RightSidenote(b) => {
                let content = self.render_inner(*b);
                match content.strip_prefix(".COLOR ").and_then(|rest| rest.split_once('\n')) {
                    Some((name, text)) => format!(
                        "<span class=\"sidenote\" style=\"color:var(--mato-{})\">{text}</span>",
                        escape_attr(name)
                    ),
                    None => format!("<span class=\"sidenote\">{content}</span>"),
                }
            }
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
            // groff requests mean nothing in HTML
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
    /// Also marks (but doesn't need to hoist -- it's already correctly
    /// positioned as a preceding sibling straight out of the renderer,
    /// see the Heading match arm's `level == 3` case) whichever paragraph
    /// follows a `.left-label`: the exact same justif blindness applies
    /// to a float on either side (see JUSTIF_SCRIPT's `.has-sidenote`
    /// exclusion for why this matters, and the gap it silently left
    /// otherwise).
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
        const ASIDE_OPEN: &str = "<span class=\"sidenote\">";
        const ASIDE_CLOSE: &str = "</span>";
        const LABEL_OPEN: &str = "<span class=\"left-label\">";
        const LABEL_CLOSE: &str = "</span>";
        const VSPACE: &str = "<span class=\"vspace\"></span>";
        const P_OPEN: &str = "<p>";
        const P_OPEN_SIDENOTE: &str = "<p class=\"has-sidenote\">";
        // Also excludes text-indent (preamble.css) -- unlike a right
        // sidenote (which can land mid-paragraph anywhere, indent status
        // unaffected), a paragraph right after a #### label is always a
        // section-opener the same way one right after a real heading is,
        // and mom never indents those either.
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
        // written marked up front (because a .left-label preceded it --
        // see pending_label below), as opposed to plain P_OPEN needing a
        // later replace_range if a sidenote also lands in it. Guards that
        // replace_range: it hardcodes P_OPEN.len() as the byte range to
        // replace, which would corrupt an already-longer marked tag if a
        // paragraph gets marked both ways (a rare but real case -- a
        // labeled paragraph that also contains a sidenote).
        let mut cur_p_already_marked = false;
        // Holds a .left-label's markup (plus an immediately-following
        // .vspace, if present) between being found and being emitted.
        // Unlike a sidenote, which is found *inside* the paragraph it
        // gets hoisted backward out of, a label is found still sitting
        // inside the *previous* paragraph: the parser only emits a
        // paragraph break *after* a heading, never before one (see the
        // Heading match arm in mod.rs / parse_heading in parser.rs), so
        // in the flat markup a label immediately follows the prior
        // paragraph's last sentence with no "</p>\n<p>" between them at
        // all. It has to be pulled out of there and held until the next
        // "<p>" this loop opens -- the paragraph it actually labels --
        // not just copied through in place (an earlier version of this
        // did exactly that, on the mistaken assumption the label was
        // already correctly positioned; a user report and a look at the
        // actual generated markup proved otherwise: the label rendered
        // floated a full line too high, aligned with the wrong
        // paragraph, because it genuinely was inside the wrong one).
        let mut pending_label: Option<String> = None;
        let mut rest = html;

        loop {
            let next_p = rest.find(P_OPEN);
            let next_aside = rest.find(ASIDE_OPEN);
            let next_label = rest.find(LABEL_OPEN);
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
                if let Some(label) = pending_label.take() {
                    out.push_str(P_OPEN_LABEL);
                    out.push_str(&label);
                    cur_p_already_marked = true;
                } else {
                    out.push_str(P_OPEN);
                    cur_p_already_marked = false;
                }
                insert_at = Some(out.len());
                rest = &rest[pos + P_OPEN.len()..];
            } else if kind == 2 {
                // .left-label: pull it (and a directly-following .vspace,
                // if present -- the parser inserts one after every
                // heading unconditionally; harmless to carry along since
                // it has no CSS height of its own, cleaner than leaving
                // an orphaned empty div behind in the wrong paragraph)
                // out of its current position entirely, and hold it for
                // the next paragraph this loop opens.
                let after = &rest[pos..];
                let Some(close_rel) = after.find(LABEL_CLOSE) else {
                    out.push_str(after);
                    break;
                };
                let mut end = close_rel + LABEL_CLOSE.len();
                if after[end..].starts_with(VSPACE) {
                    end += VSPACE.len();
                }
                pending_label = Some(after[..end].to_string());
                rest = &after[end..];
            } else {
                let after = &rest[pos..];
                let Some(close_rel) = after.find(ASIDE_CLOSE) else {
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
                // the groff side (a literal space there would land right
                // after mom's `.MN OFF\n` line and produce a spurious
                // leading space/indent in troff output) -- but the tree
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
        // A label with no following paragraph at all (shouldn't happen --
        // wrap_document always closes with a final "</p>" -- but don't
        // silently drop real content if it somehow does).
        if let Some(label) = pending_label {
            out.push_str(&label);
        }
        out
    }

    fn wrap_document(&mut self, body: &str) -> String {
        // Paragraphs arrive as bare text separated by `</p>\n<p>` markers
        // (see the Paragraph() match arm) rather than proper open/close
        // pairs, since the tree has no explicit "start of paragraph" node --
        // wrap the whole thing in one opening/closing tag pair to balance it.
        let article_body = Self::hoist_sidenotes(&format!("<p>{body}</p>"));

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
        strip_color_markers(&self.render_inner(exp))
    }
}

/// the page without the `.COLOR name` markers no chapter mark or note took
/// up (a color anywhere else colors nothing in HTML; matolint warns)
fn strip_color_markers(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find(".COLOR ") {
        let after = &rest[i + 7..];
        let name_len = after.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).unwrap_or(after.len());
        if name_len > 0 && after[name_len..].starts_with('\n') {
            out.push_str(&rest[..i]);
            rest = &after[name_len + 1..];
        } else {
            out.push_str(&rest[..i + 7]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn stray_color_markers_go() {
        assert_eq!(super::strip_color_markers("<p>.COLOR mato_dark_blue\nd</p> .COLOR x"), "<p>d</p> .COLOR x");
    }
    #[test]
    fn code_gets_its_characters_back() {
        assert_eq!(super::unescape_groff("a\\\\b \\[ha](x)\n\\&.PP \\[ga]"), "a\\b ^(x)\n.PP `");
    }
    #[test]
    fn small_caps_escapes_become_letters() {
        assert_eq!(super::render_literal_text("\\[K.sc]\\[a.sc]p & x"), "Kap &amp; x");
    }
}
