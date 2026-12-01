//! groff rendering backend
use std::collections::HashMap;
use std::fmt::Display;

use crate::config::Config;
use crate::{locate_and_load_preamble, m_dbg, Render};
use crate::{syntax::DocType, Tree};

/// empty struct to attach Renderer implementation on
pub struct Renderer<'a> {
    ctx: HashMap<String, String>,
    document_started: bool,
    /// the last node was a link: mom's PDF_*LINK macros end the output
    /// line, and a following input line that starts with a space would
    /// break the output line, so the next literal drops its leading space
    after_link: bool,
    doc_type: DocType,
    default_preamble: String,
    config: &'a Config,
    /// the preamble's `.FAMILY`, for the labels of diagrams
    family: String,
}

/// a diagram as mom's PDF_IMAGE. Kept out of the renderer's big match,
/// which recurses once per node: its stack frame stays small
#[inline(never)]
fn diagram_image(svg: &str, family: &str) -> String {
    let (w, h) = crate::diagram::size_pt(svg);
    match crate::diagram::pdf(&crate::diagram::with_font(svg, family)) {
        Ok(path) => format!(".PDF_IMAGE {} {w:.2}p {h:.2}p", path.display()),
        Err(e) => {
            eprintln!("mato: diagram: {e}");
            String::new()
        }
    }
}

/// mom's link macros end with a space, so punctuation right after a link
/// came out detached ("caps ."). It goes into the macro's SUFFIX instead.
fn link_punctuation(body: String) -> String {
    if !body.contains(".PDF_WWW_LINK ") && !body.contains(".PDF_LINK ") {
        return body;
    }
    let lines: Vec<&str> = body.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let is_link = (line.starts_with(".PDF_WWW_LINK ") || line.starts_with(".PDF_LINK ")) && line.ends_with("\"\\c");
        if let (true, Some(next)) = (is_link, lines.get(i + 1)) {
            // a line starting with `.` is a request, a period as text comes as `\&.`
            let rest = if next.starts_with('.') { "" } else { next.strip_prefix("\\&").unwrap_or(next) };
            let n = rest.find(|c: char| !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')')).unwrap_or(rest.len());
            if let (true, Some(q)) = (n > 0, line.find(" \"")) {
                out.push(format!("{} SUFFIX {}{}", &line[..q], &rest[..n], &line[q..]));
                // the macro sets a space after the suffix, and an input
                // line that starts with one would break the output line
                let tail = rest[n..].trim_start();
                if !tail.is_empty() {
                    out.push(guard_apostrophe(if tail.starts_with('.') { format!("\\&{tail}") } else { tail.to_string() }));
                }
                i += 2;
                continue;
            }
        }
        out.push(line.to_string());
        i += 1;
    }
    out.join("\n")
}

/// mom starts paragraph counting at the first `.PP`: text before it is not
/// a paragraph, and the `.PP` after it does not break the line, so a
/// document that begins with text ran its first two paragraphs together.
/// It gets a `.PP` of its own (a heading or drop cap first needs none).
fn first_paragraph(body: &str) -> &'static str {
    match body.lines().find(|l| !l.trim().is_empty()) {
        Some(l) if !l.starts_with('.') => ".PP\n",
        _ => "",
    }
}

/// troff can only set small caps glyphs that have a groff name in the font
/// file (Alegreya's have none) and drops the others with a warning. For
/// every small caps letter the document uses, define a stand-in the font
/// lacks it: the capital itself, and for lowercase letters a capital two
/// points smaller.
fn small_caps_fallback(body: &str) -> String {
    let mut letters: Vec<char> = body
        .match_indices(".sc]")
        .filter_map(|(i, _)| {
            let name = body[..i].strip_suffix(|c: char| c.is_ascii_alphabetic())?;
            name.ends_with("\\[").then(|| body[i - 1..i].chars().next()).flatten()
        })
        .collect();
    letters.sort_unstable();
    letters.dedup();
    letters
        .iter()
        .map(|&c| {
            let glyph = if c.is_ascii_uppercase() {
                c.to_string()
            } else {
                format!("\\s-2{}\\s+2", c.to_ascii_uppercase())
            };
            format!(".if !c\\[{c}.sc] .char \\[{c}.sc] {glyph}\n")
        })
        .collect()
}

/// mom's DROPCAP backs up one line (`.sp -1`) in TYPESET style, which a
/// heading's `.SP 1v` before the `.PP` makes up for. A drop cap paragraph
/// after an ordinary paragraph has no such space, and its first line was
/// set over the last line of the paragraph before, so it gets the same
/// `.SP 1v`.
fn space_before_drop_caps(body: String) -> String {
    const PP_DROPCAP: &str = "\n.PP\n\n.DROPCAP ";
    if !body.contains(PP_DROPCAP) {
        return body;
    }
    let mut out = String::with_capacity(body.len() + 32);
    let mut rest = body.as_str();
    while let Some(i) = rest.find(PP_DROPCAP) {
        out.push_str(&rest[..i]);
        if !out.ends_with("\n.SP 1v") {
            out.push_str("\n.SP 1v");
        }
        out.push_str(PP_DROPCAP);
        rest = &rest[i + PP_DROPCAP.len()..];
    }
    out.push_str(rest);
    out
}

/// A `####` heading (a left margin note) moves up a line (`.SPACE -1v`),
/// sets the note a line lower (`.ALD 1v`) and then comes down again with
/// the blank line after it (`.SP 1v`): no space at all. After a paragraph
/// with a drop cap troff does not move up, which left a blank line before
/// the next paragraph. There the note is set where it stands and the blank
/// line dropped (unless another drop cap follows, which needs both), which
/// is what grout does.
fn margin_headings_after_drop_caps(body: String) -> String {
    const HEAD: &str = "\n.SPACE -1v\n.MN LEFT\n\\!.ALD 1v\n";
    const TAIL: &str = "\n.MN OFF\n.SP 1v\n";
    if !body.contains(HEAD) || !body.contains(".DROPCAP ") {
        return body;
    }
    let mut out = String::with_capacity(body.len());
    let mut rest = body.as_str();
    while let Some(i) = rest.find(HEAD) {
        out.push_str(&rest[..i]);
        // the paragraph before: from its .PP to here
        let para_start = out.rfind("\n.PP\n").unwrap_or(0);
        let after = &rest[i + HEAD.len()..];
        match after.find("\n.MN OFF\n") {
            // a drop cap after the note backs up a line, which the blank
            // line makes up for (see space_before_drop_caps): leave it
            Some(j)
                if out[para_start..].contains("\n.DROPCAP ")
                    && after[j..].starts_with(TAIL)
                    && !after[j + TAIL.len()..].starts_with(".PP\n\n.DROPCAP ") =>
            {
                out.push_str("\n.SPACE -1v\n.MN LEFT\n");
                out.push_str(&after[..j]);
                out.push_str("\n.MN OFF\n");
                rest = &after[j + TAIL.len()..];
            }
            _ => {
                out.push_str(HEAD);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// a `'` at the start of an input line is troff's no-break control
/// character: the line would vanish as an unknown request. `\&` (zero
/// width) in front is harmless anywhere else in a line.
fn guard_apostrophe(s: String) -> String {
    if s.starts_with('\'') {
        format!("\\&{s}")
    } else {
        s
    }
}

pub fn new(config: &Config) -> Renderer<'_> {
    let default_mom_preamble = include_str!("default-preamble.mom").to_string();

    Renderer {
        ctx: HashMap::new(),
        document_started: false,
        after_link: false,
        doc_type: DocType::DEFAULT,
        default_preamble: default_mom_preamble,
        config,
        family: "Alegreya".into(),
    }
}

const PREAMBLE_FILE_NAME: &str = "preamble.mom";

fn hyphenation_setup(lang: &str) -> &'static str {
    match lang {
        "den" => ".hla den\n.hpf hyphen.den\n.hym 0\n.hy 1\n.kp 1\n",
        "en"  => ".hla en\n.hpf hyphen.en\n.hym 0\n.hy 1\n.kp 1\n",
        _     => ".hym 0\n.hy 1\n.kp 1\n",
    }
}

impl Display for DocType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!(".DOCTYPE {:?}{}", self, match self {
            DocType::SLIDES => " HEADER \"\\*[$TITLE]\" \"\" \"\" FOOTER \"\\*[$AUTHOR]\" \"\" \"\\*S[+2]\\*[SLIDE#]\\*S[-2]\"",
            DocType::CHAPTER => " HEADER \"\\*[$TITLE]\" \"\" \"\" FOOTER \"\\*[$AUTHOR]\" \"\" \"\"",
            _ =>""
        }))
    }
}

impl Renderer<'_> {
    /// groff does not support nested formattings, because it has no
    /// stackable way of switching back to the previous style. we
    /// need to emulate this by passing in the parent style as a
    /// parameter, `parent_format`.
    fn render_with_parent_format(&mut self, exp: Tree, parent_format: &str) -> String {
        // abbreviates call to self.render_with_default_format(...)
        macro_rules! rnd {
            ($( $args:expr ), *) => {
                self.render_with_default_format($( $args ),*)
            }
        }

        // abbreviates call to self.render_with_parent_format(...)
        macro_rules! rnd_pf {
            ($( $args:expr ), *) => {
                self.render_with_parent_format($( $args ),*)
            }
        }

        match exp {
            Tree::Document(dt, be) => {
                self.doc_type = dt.clone();
                let mut result = format!("{dt}");

                if !self.config.skip_preamble {
                    result = format!(
                        "{}\n{}",
                        result,
                        locate_and_load_preamble(
                            self.config,
                            PREAMBLE_FILE_NAME,
                            &self.default_preamble
                        )
                    );
                }
                if let Some(f) = result.lines().rev().find_map(|l| l.strip_prefix(".FAMILY ")) {
                    self.family = f.trim().trim_matches('"').to_string();
                }

                for (key, value) in self.ctx.clone().into_iter() {
                    let key = key.replace(' ', "_");
                    m_dbg!("key: {} = {}", key.clone(), value.clone());
                    result = format!("{}.{} {}\n", result, key.to_uppercase(), value);
                }
                if !self.ctx.is_empty() && !self.ctx.contains_key("pdf title") {
                    result = format!("{result}.PDF_TITLE \"\\*[$TITLE]\"\n")
                }
                // Whether .kp 1 (Knuth-Plass) got enabled below for this doc type —
                // used after rendering the body to decide whether the trailing-.br
                // workaround (see below) is needed.
                let kp_enabled = !matches!(dt, DocType::CHAPTER | DocType::SLIDES);
                match dt {
                    DocType::CHAPTER | DocType::SLIDES => (),
                    _ => {
                        // only insert new line char, if preamble does not
                        // end alread with one
                        let new_line = if result.ends_with("\n") { "" } else { "\n" };
                        // eprintln!("new_line: '{}'", new_line);
                        // mom's HY_SET inside .START resets hym to 36pt and hy to 14.
                        // Re-apply sensible defaults after .START:
                        //   .hla/.hpf — load language-specific hyphenation patterns
                        //   .hym 0    — don't skip hyphenation based on remaining space
                        //   .hy 1     — enable hyphenation without the 2-char prefix/suffix blocks
                        result = format!("{result}{new_line}.START\n{}", hyphenation_setup(&self.config.lang));
                    }
                }
                let body = link_punctuation(margin_headings_after_drop_caps(space_before_drop_caps(rnd_pf!(*be, parent_format))));
                let body = format!("{}{}{body}", small_caps_fallback(&body), first_paragraph(&body));
                // K-P paragraph-break processes a whole paragraph's lines in one
                // troff call, without returning control to top-level input
                // processing between lines. If the document's very last paragraph
                // straddles a page boundary, that page-bottom trap fires while
                // still nested inside troff's own end-of-input trap (mom's
                // TERMINATE macro, itself entered via `.em`), so the normal
                // end-of-trap flush is skipped and the tail of the paragraph is
                // silently dropped — the PDF just ends early with no error.
                // A trailing, explicit `.kp_final_br` (a groff-kp primitive,
                // see env.cpp) forces that flush to happen during ordinary
                // (non-nested) input processing instead, before TERMINATE
                // ever runs, sidestepping the nested-trap case entirely.
                // Unlike a plain `.br`, it also marks the resulting page
                // transition (if any) as eligible for troff's existing
                // "don't commit a trailing page with nothing on it" check
                // (div.cpp's begin_page(), is_final_flush_underway), so a
                // page-bottom trap firing as a direct result of this flush
                // doesn't leave a spurious blank page at the end of the
                // document. Harmless no-op when there's nothing left to
                // flush.
                let trailer = if kp_enabled {
                    let sep = if body.ends_with('\n') { "" } else { "\n" };
                    format!("{sep}.kp_final_br\n")
                } else {
                    String::new()
                };
                format!("{}{}{}", result, body, trailer)
            }
            Tree::Paragraph() => ".PP\n".to_string(),
            // the link macro line already ends the input line: a second
            // newline would be an empty line, which troff sets as a break
            // and a blank line
            Tree::LineBreak() if self.after_link => String::new(),
            Tree::LineBreak() => "\n".to_string(),
            Tree::Literal(s) if std::mem::take(&mut self.after_link) => {
                guard_apostrophe(s.strip_prefix(' ').map_or(s.clone(), str::to_string))
            }
            Tree::Literal(s) => guard_apostrophe(s),
            Tree::PreformattedLiteral(s) => s,
            Tree::EscapeLit(s) => {
                // text after a link: the next line break is a real one
                // again (a period right after a link ate the newline
                // before `.PP`, giving `SUFFIX ..` and a printed "PP")
                self.after_link = false;
                match s.as_str() {
                    "." => "\\&.".to_string(),
                    "`" => "\\[ga]".to_string(),
                    _ => s,
                }
            }
            Tree::Bold(b_exp) => {
                format!("\\*[BD]{}\\*[{}]", rnd_pf!(*b_exp, "BD"), parent_format)
            }
            Tree::SmallCaps(be) => rnd_pf!(*be, parent_format),
            Tree::Italic(b_exp) => {
                format!("\\*[IT]{}\\*[{}]", rnd_pf!(*b_exp, "IT"), parent_format)
            }
            Tree::BoldItalic(be) => {
                format!("\\*[BDI]{}\\*[{}]", rnd_pf!(*be, "BDI"), parent_format)
            }
            // Currently there seems to be a bug: https://savannah.gnu.org/bugs/index.php?64561
            // Exp::CodeBlock(b_exp) => format!(".QUOTE_STYLE INDENT 1\n.QUOTE\n.CODE\n.BOX OUTLINED black INSET 18p\n{}.BOX OFF\n.QUOTE OFF", self.render(*b_exp)),
            Tree::CodeBlock(_b1, b2) => format!(
                ".QUOTE_STYLE INDENT 1\n.QUOTE\n.CODE\n{}.QUOTE OFF",
                rnd!(*b2)
            ),
            Tree::InlineCode(b_exp) => format!("\\*[CODE]{}\\*[CODE OFF]", rnd!(*b_exp)),
            Tree::Heading(b_exp, level, name) => {
                let heading_out = match self.doc_type {
                    DocType::CHAPTER => {
                        if level == 0 {
                            format!(
                                "{}.CHAPTER_TITLE \"{}\"\n.START\n",
                                if self.document_started {
                                    ".COLLATE\n"
                                } else {
                                    self.document_started = true;
                                    ""
                                },
                                rnd!(*b_exp)
                            )
                        } else {
                            format!(
                                ".SPACE -.7v\n.EW 2\n.HEADING {} \"{}\"\n.EW 0\n",
                                level + 2,
                                rnd!(*b_exp)
                            )
                        }
                    }
                    DocType::SLIDES => {
                        if level == 0 {
                            format!(
                                ".{}\n.HEADING {} \"{}\"\n",
                                if self.document_started {
                                    "NEWSLIDE"
                                } else {
                                    self.document_started = true;
                                    "START"
                                },
                                level + 1,
                                rnd!(*b_exp)
                            )
                        } else {
                            format!(
                                ".SPACE -.7v\n.EW 2\n.HEADING {} \"{}\"\n.EW 0\n",
                                level + 1,
                                rnd!(*b_exp)
                            )
                        }
                    }
                    _ => {
                        let name_string = if !name.is_empty() {
                            format!(" NAMED {name}")
                        } else {
                            "".to_string()
                        };
                        // all other doc types
                        if 3 == level {
                            format!(
                                ".SPACE -1v\n.MN LEFT\n\\!.ALD 1v\n{}\n.MN OFF",
                                rnd!(*b_exp)
                            )
                        } else if 0 == level {
                            format!(
                                ".FT B\n.EW 2\n.HEADING {}{} \"{}\"\n.EW 0\n.FT R\n.DRH",
                                level + 1,
                                name_string,
                                &rnd!(*b_exp)
                            )
                        } else if 1 == level {
                            // .EW spaces the letters (track kerning on
                            // font B, which only HEADING_STYLE 2 uses);
                            // .WS doubles the word space to match
                            format!(
                                ".FT B\n.EW 2\n.WS +12\n.HEADING {}{} \"{}\"\n.WS -12\n.EW 0\n.FT R",
                                level + 1,
                                name_string,
                                &rnd!(*b_exp)
                            )
                        } else {
                            // no .EW here: it would track the current font
                            // (roman), not the heading's italic, and the
                            // tracking stuck to the page number below
                            format!(
                                ".HEADING {}{} \"{}\"",
                                level + 1,
                                name_string,
                                rnd!(*b_exp)
                            )
                        }
                    }
                };
                heading_out
            }
            Tree::Color(b_exp) => {
                format!(".COLOR {}\n", rnd!(*b_exp))
            }
            Tree::ChapterMark(b_exp) => {
                let content = rnd!(*b_exp);
                let watermark_content = if let Some(stripped) = content.strip_prefix(".COLOR ") {
                    stripped.splitn(2, '\n').nth(1).unwrap_or("").to_string()
                } else {
                    content.clone()
                };
                format!(
                    ".MN RIGHT\n.PT_SIZE +48\n{}\n.MN OFF\n.COLOR lightgrey\n\\Z'\\v'15c'\\s[500]{}\\s[0]'\n.COLOR black",
                    content, watermark_content
                )
            }
            Tree::RightSidenote(b_exp) => {
                format!("\n.MN RIGHT\n.PT_SIZE -2\n{}\n.MN OFF\n", rnd!(*b_exp))
            }
            Tree::Quote(b_exp) => format!("\"{}\"", rnd!(*b_exp)),
            Tree::Footnote(b_exp) => {
                format!("\\c\n.FOOTNOTE\n{}\n.FOOTNOTE END\n", rnd!(*b_exp))
            }
            Tree::HyperRef(b_exp1, b_exp2) => {
                let out = format!(
                    "\\c\n.PDF_WWW_LINK {} \"{}\"\\c\n",
                    rnd!(*b_exp2),
                    rnd!(*b_exp1)
                );
                self.after_link = true;
                out
            }
            Tree::DocRef(target, link_text) => {
                let out = format!("\\c\n.PDF_LINK {} \"{}\"\\c\n", target, rnd!(*link_text));
                self.after_link = true;
                out
            }
            // down the chain in a loop (see Tree::cat_parts)
            chain @ Tree::Cat(..) => {
                let mut parts = chain.into_cat_parts().into_iter();
                let mut left = rnd_pf!(parts.next().expect("a chain has a first part"), parent_format);
                // where the output's last line starts, kept as it grows:
                // looking for it from the end every time made a long line
                // quadratic
                let mut line_start = left.rfind('\n').map_or(0, |i| i + 1);
                for p in parts {
                    let right = rnd_pf!(p, parent_format);
                    // a request line that is not ended yet (a chapter mark
                    // ends with `.COLOR black`) must not swallow the next
                    // request: `>>(x)` directly followed by a heading gave
                    // `.COLOR black.FT B`, so troff never switched to bold
                    let open_request = !left.ends_with('\n') && left[line_start..].starts_with('.');
                    if open_request && right.starts_with('.') {
                        left.push('\n');
                        line_start = left.len();
                    }
                    if let Some(i) = right.rfind('\n') {
                        line_start = left.len() + i + 1;
                    }
                    left.push_str(&right);
                }
                left
            }
            Tree::Empty() => String::new(),
            // list items are paragraphs without a first-line indent; the
            // outermost list restores the document's indent afterwards,
            // or every later paragraph and code block would lose it
            Tree::List(b_exp, 0) => format!(
                ".nr mato-pp-indent \\n[#PP_INDENT]\n.LIST\n.SHIFT_LIST 18p\n.PARA_INDENT 0\n{}.LIST OFF\n.PARA_INDENT \\n[mato-pp-indent]u\n",
                rnd!(*b_exp)
            ),
            Tree::List(b_exp, _) => {
                format!(".LIST\n.SHIFT_LIST 18p\n.PARA_INDENT 0\n{}.LIST OFF\n", rnd!(*b_exp))
            }
            Tree::ListItem(b_exp, _) => match *b_exp {
                Tree::Empty() => String::new(),
                _ => format!(".ITEM\n.PP\n{}\n", rnd!(*b_exp)),
            },
            Tree::MetaDataBlock(b_exp) => rnd!(*b_exp),
            Tree::MetaDataItem(key, value) => {
                // quoted, or mom takes every word as an argument of its own
                // (`.AUTHOR A. Writer` made two authors, "A., Writer,")
                let quoted = format!("\"{}\"", value.trim().replace('"', "\\(dq"));
                let macro_name = key.to_uppercase().replace(' ', "_");
                // the title also goes into the PDF's document info
                let pdf_title = if macro_name == "TITLE" { format!(".PDF_TITLE {quoted}\n") } else { String::new() };
                format!(".{macro_name} {quoted}\n{pdf_title}")
            }
            Tree::ImageSizeSpec(b_exp1, b_exp2) => {
                format!("{}p {}p", rnd!(*b_exp1), rnd!(*b_exp2))
            }
            Tree::Image(b_exp, path, size_spec) => {
                format!(
                    ".PDF_IMAGE {} {} LABEL \"{}\"",
                    rnd!(*path),
                    rnd!(*size_spec),
                    rnd!(*b_exp)
                )
            }
            Tree::VSpace() => "\n.SP 1v".to_owned(),
            Tree::DropCap(c, l) => format!("\n.DROPCAP {c} {l}\n"),
            Tree::EmDash => "\\(em".to_owned(),
            Tree::EnDash => "\\(en".to_owned(),
            Tree::PassThrough(s) => s,
            // drawn as a PDF image, like the SVG images, at Pikchr's scale
            Tree::Diagram(svg) => diagram_image(&svg, &self.family),
        }
    }
    fn render_with_default_format(&mut self, exp: Tree) -> String {
        self.render_with_parent_format(exp, "ROM")
    }
}

impl Render for Renderer<'_> {
    fn render(&mut self, exp: Tree) -> String {
        self.render_with_default_format(exp)
    }
}
