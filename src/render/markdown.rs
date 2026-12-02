use crate::syntax::Tree;

use crate::Render;

pub struct Renderer {
    char_index: usize,
    /// the last thing set was a heading (maybe followed by line ends)
    after_heading: bool,
    /// ... and the parser took the line end after it, as it does before
    /// a heading of two or more `#` (no VSpace follows then)
    heading_took_line_end: bool,
    /// line ends set since the last heading or text
    breaks: u8,
    /// the column to wrap text at; `usize::MAX` for none (link targets,
    /// headings, list items rendered on their own)
    col: usize,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

/// a word that means something else at the start of a line: a list item
/// (`-`, `*`), a drop cap (`%`), a meta data block or em dash (`---`), a
/// heading (`#`). The text is never broken right before one.
fn starts_a_construct(word: &str) -> bool {
    word == "-" || word == "*" || word.starts_with('%') || word.starts_with("---") || word.starts_with('#')
}

impl Renderer {
    pub fn new() -> Self {
        Self { char_index: 0, col: 68, after_heading: false, heading_took_line_end: false, breaks: 0 }
    }

    /// a part rendered without wrapping, e.g. a link's text
    fn unwrapped(tree: Tree) -> String {
        Renderer { char_index: 0, col: usize::MAX, after_heading: false, heading_took_line_end: false, breaks: 0 }.render(tree)
    }

    /// `s` with its lines broken at spaces before column `col`. The
    /// lines of `s` stay as they are; a break only ever replaces a space,
    /// so text glued to what came before (no space) stays glued, and
    /// spaces at the ends of `s` are kept, as they separate it from its
    /// neighbours.
    fn wrap_at(&mut self, s: &str, col: usize) -> String {
        let mut out = String::with_capacity(s.len());
        for (li, line) in s.split('\n').enumerate() {
            if li > 0 {
                out.push('\n');
                self.char_index = 0;
            }
            let mut spaces = 0;
            for (wi, word) in line.split(' ').enumerate() {
                if wi > 0 {
                    spaces += 1;
                }
                if word.is_empty() {
                    continue;
                }
                // appended in place: copying the result for every word
                // made a long text quadratic
                let w = word.chars().count();
                if spaces > 0
                    && self.char_index > 0
                    && self.char_index.saturating_add(spaces + w) > col
                    && !starts_a_construct(word)
                {
                    out.push('\n');
                    self.char_index = 0;
                    spaces = 0;
                }
                for _ in 0..spaces {
                    out.push(' ');
                }
                out.push_str(word);
                self.char_index += spaces + w;
                spaces = 0;
            }
            for _ in 0..spaces {
                out.push(' ');
            }
            self.char_index += spaces;
        }
        out
    }

    /// counts a part set on the current line
    fn put(&mut self, s: String) -> String {
        match s.rfind('\n') {
            Some(i) => self.char_index = s[i + 1..].chars().count(),
            None => self.char_index += s.chars().count(),
        }
        s
    }
}

/// the finished file: no spaces at the ends of lines (but in code)
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut code = false;
    for (i, line) in s.split('\n').enumerate() {
        let fence = line.starts_with("```");
        if code {
            // a code block keeps its lines as they are
            if i > 0 {
                out.push('\n');
            }
            out.push_str(line);
            code = !fence;
            continue;
        }
        code = fence;
        let line = line.trim_end_matches(' ');
        if i > 0 {
            out.push('\n');
        }
        out.push_str(line);
    }
    // matofmt prints it with a line end
    out.truncate(out.trim_end_matches('\n').len());
    out
}

impl Render for Renderer {
    fn render(&mut self, exp: crate::syntax::Tree) -> String {
        match &exp {
            Tree::LineBreak() => self.breaks = self.breaks.saturating_add(1),
            Tree::VSpace() => self.heading_took_line_end = false,
            Tree::Heading(..) | Tree::Empty() | Tree::Cat(..) | Tree::Document(..) => {}
            _ => {
                self.after_heading = false;
                self.breaks = 0;
            }
        }
        match exp {
            Tree::Literal(s) => {
                let col = self.col;
                // a line end inside the text counts as one set
                if s.ends_with('\n') {
                    self.breaks = 1;
                }
                self.wrap_at(&s, col)
            }
            Tree::EscapeLit(s) => s,
            Tree::PreformattedLiteral(s) => s,
            Tree::Bold(b_exp) => {
                let mut bold_text = self.render(*b_exp);
                // nothing in bold shows nothing; `**` would open a bold
                // run of its own
                if bold_text.is_empty() {
                    return String::new();
                }
                // if the text between the * chars would immediately
                // start with a newline, we break the opening * onto
                // the newline instead.
                if bold_text.starts_with('\n') {
                    bold_text.remove(0);
                    self.char_index += 1;
                    format!("\n*{bold_text}*")
                } else {
                    format!("*{bold_text}*")
                }
            }
            Tree::Italic(b_exp) => format!("_{}_", self.render(*b_exp)),
            Tree::BoldItalic(b_exp) => format!("_**{}**_", self.render(*b_exp)),
            Tree::SmallCaps(be) => format!("{{{}}}", self.render(*be)),
            // the parser reads a backquote inside code as `\[ga]`
            Tree::CodeBlock(b1, b2) => {
                let lang = Self::unwrapped(*b1);
                let body = Self::unwrapped(*b2).replace("\\[ga]", "`");
                self.char_index = 0;
                format!("```{lang}\n{body}```")
            }
            Tree::InlineCode(b_exp) => {
                let s = format!("`{}`", Self::unwrapped(*b_exp).replace("\\[ga]", "`"));
                self.put(s)
            }
            // never wrapped: a heading is one line
            Tree::Heading(b_exp, level, name) => {
                let prefix = "#".repeat(usize::from(level) + 1);
                let anchor = if name.is_empty() { String::new() } else { format!("/{name}/") };
                // a heading right after another one: the parser took the
                // line end between them
                // the parser takes a heading's line end when a line of
                // `#` follows (no VSpace then): give it one to take; after
                // a line end in text a blank line, which reads the same
                let lead = if self.after_heading {
                    if self.heading_took_line_end || self.breaks == 0 { "\n" } else { "" }
                } else if self.char_index > 0 {
                    // a `#` in the middle of a line: the heading gets a
                    // line of its own, after a blank line as below
                    "\n\n"
                } else if self.breaks == 1 {
                    "\n"
                } else {
                    ""
                };
                self.after_heading = true;
                self.heading_took_line_end = true;
                self.breaks = 0;
                let line = format!("{prefix} {}{anchor}", Self::unwrapped(*b_exp));
                self.char_index = line.chars().count();
                format!("{lead}{line}")
            }
            Tree::Quote(b_exp) => format!("\"{}\"", self.render(*b_exp)),
            // the parser takes the line end after a chapter mark, and a
            // space after a margin note, with the mark
            Tree::ChapterMark(b_exp) => {
                let out = format!(">>({})\n", Self::unwrapped(*b_exp));
                self.char_index = 0;
                // its line end is the mark's: no blank line to add before
                // a heading
                self.breaks = 2;
                out
            }
            Tree::RightSidenote(b_exp) => {
                let inner = self.render(*b_exp);
                self.put(format!(">({inner}) "))
            }
            Tree::Footnote(b_exp) => format!("^({})", self.render(*b_exp)),
            // a link is not broken: its target cannot be
            Tree::HyperRef(b1, b2) => {
                let s = format!("[{}]({})", Self::unwrapped(*b1), Self::unwrapped(*b2));
                self.put(s)
            }
            chain @ Tree::Cat(..) => {
                let mut out = String::new();
                for p in chain.into_cat_parts() {
                    out.push_str(&self.render(p));
                }
                out
            }
            Tree::Empty() => String::new(),
            Tree::Paragraph() => {
                self.char_index = 0;
                "\n".to_string()
            }
            Tree::LineBreak() => {
                self.char_index = 0;
                "\n".to_string()
            }
            Tree::Document(_, be) => {
                let out = self.render(*be);
                tidy(&out)
            }
            // each item on its line(s): `- `, the text, further lines
            // indented under it; the parser takes the line ends
            Tree::List(b_exp, _) => {
                self.char_index = 0;
                self.render(*b_exp)
            }
            Tree::ListItem(b_exp, level) => {
                let indent = "  ".repeat(usize::from(level));
                let text = Self::unwrapped(*b_exp);
                let mut out = String::new();
                for (i, line) in text.split('\n').enumerate() {
                    if i == 0 {
                        out.push_str(&format!("{indent}- {line}\n"));
                    } else {
                        out.push_str(&format!("{indent}  {}\n", line.trim_start()));
                    }
                }
                self.char_index = 0;
                out
            }
            Tree::MetaDataBlock(b_exp) => format!("---\n{}---\n\n", self.render(*b_exp)),
            Tree::MetaDataItem(key, value) => format!("{key}: {value}\n"),
            Tree::Image(b1, b2, b3) => {
                let s = format!("![{}|{}]({})", Self::unwrapped(*b1), Self::unwrapped(*b3), Self::unwrapped(*b2));
                self.put(s)
            }
            Tree::Color(b_exp) => format!("\\{{{}}}", self.render(*b_exp)),
            Tree::ImageSizeSpec(b1, b2) => format!("{}x{}", self.render(*b1), self.render(*b2)),
            Tree::VSpace() => String::new(),
            // `%I` drops one line (level 2), `%%I` two, ...
            Tree::DropCap(c, level) => format!("{}{c}", "%".repeat(usize::from(level.max(2) - 1))),
            Tree::DocRef(target, text) => {
                let s = format!("[{}](#{target})", Self::unwrapped(*text));
                self.put(s)
            }
            // as written: a typed dash is another character to the parser
            Tree::EmDash => self.put("---".to_owned()),
            Tree::EnDash => self.put("--".to_owned()),
            Tree::PassThrough(s) => format!("//{s}"),
            // only the renderers' chain draws diagrams; matofmt keeps the block
            Tree::Diagram(_) => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::*;
    use crate::Render;

    fn fmt(src: &str) -> String {
        // as matofmt prints it, with a line end
        let tree = crate::parser::Parser::parse(src);
        Renderer::new().render(tree) + "\n"
    }

    /// the parse tree of `src` without the line ends and spaces a
    /// formatter may move: what must survive formatting
    fn content(src: &str) -> String {
        let t = format!("{:?}", crate::parser::Parser::parse(src));
        t.replace("LineBreak, ", "").replace(", LineBreak", "").split_whitespace().collect()
    }

    #[test]
    fn formatting_keeps_the_content() {
        for src in [
            "# 02.12.2026\n>>(K)\n\n## Mittwoch\n\n### Nacht\n\n%Ich bin nicht. >(Später.) Wir sahen\nin der Karte.\n",
            "## Dienstag\n### Nacht und Schlaf\n\nText.\n",
            "## Where to read more/more/\n\nA [link](https://example.org/a_(b)) and [back](#more).\n",
            "A list:\n\n- apples\n- pears, which take\n  a second line\n  - nested\n- plums\n",
            "gemeinsam\n- Ravioli und 1990--1999, a dash---like this.\n",
            "```\n`code` und \n```\n",
        ] {
            let once = fmt(src);
            assert_eq!(content(&once), content(src), "{src:?} became {once:?}");
            assert_eq!(fmt(&once), once, "a second run changes {once:?}");
        }
    }

    #[test]
    fn wrapping_never_glues_or_starts_a_construct() {
        // "bezahl" and "-" are two literals without a space between them;
        // "- " at a line start would begin a list
        let src = format!("{} bezahl- und mehr - noch mehr\n", "x".repeat(60));
        let out = fmt(&src);
        assert!(out.contains("bezahl-"), "{out:?}");
        assert!(!out.lines().any(|l| l.starts_with("- ")), "{out:?}");
        assert!(out.lines().all(|l| l.chars().count() <= 70), "{out:?}");
    }

    fn render(exp: Tree) -> String {
        Renderer::new().render(exp)
    }

    // --- Primitive nodes ---

    #[test]
    fn literal() {
        assert_eq!(render(lit("hello")), "hello");
    }

    #[test]
    fn escape_lit_renders_as_is() {
        assert_eq!(render(crate::syntax::escape_lit("&")), "&");
    }

    #[test]
    fn preformatted_literal() {
        assert_eq!(render(prelit("code")), "code");
    }

    #[test]
    fn empty_node() {
        assert_eq!(render(empty()), "");
    }

    #[test]
    fn line_break() {
        assert_eq!(render(Tree::LineBreak()), "\n");
    }

    #[test]
    fn paragraph() {
        assert_eq!(render(Tree::Paragraph()), "\n");
    }

    #[test]
    fn vspace() {
        assert_eq!(render(Tree::VSpace()), "");
    }

    #[test]
    fn em_dash() {
        assert_eq!(render(Tree::EmDash), "---");
    }

    #[test]
    fn en_dash() {
        assert_eq!(render(Tree::EnDash), "--");
    }

    // --- Inline formatting ---

    #[test]
    fn bold_node() {
        assert_eq!(render(Tree::Bold(Box::new(lit("text")))), "*text*");
    }

    #[test]
    fn bold_starting_with_newline_moves_star_to_newline() {
        // If bold content starts with \n, the opening * is moved to the newline
        let exp = Tree::Bold(Box::new(Tree::LineBreak().cat(lit("text"))));
        assert_eq!(render(exp), "\n*text*");
    }

    #[test]
    fn italic_node() {
        assert_eq!(render(Tree::Italic(Box::new(lit("text")))), "_text_");
    }

    #[test]
    fn bold_italic_node() {
        assert_eq!(
            render(Tree::BoldItalic(Box::new(lit("text")))),
            "_**text**_"
        );
    }

    #[test]
    fn small_caps_node() {
        assert_eq!(render(Tree::SmallCaps(Box::new(lit("sc")))), "{sc}");
    }

    #[test]
    fn inline_code_node() {
        assert_eq!(render(Tree::InlineCode(Box::new(lit("x")))), "`x`");
    }

    #[test]
    fn quote_node() {
        assert_eq!(render(Tree::Quote(Box::new(lit("q")))), "\"q\"");
    }

    // --- Block-level nodes ---

    #[test]
    fn heading_level_1() {
        assert_eq!(render(heading(lit("Title"), 0, "")), "# Title");
    }

    #[test]
    fn heading_level_2() {
        assert_eq!(render(heading(lit("Sub"), 1, "")), "## Sub");
    }

    #[test]
    fn code_block_plain() {
        assert_eq!(
            render(Tree::CodeBlock(Box::new(empty()), Box::new(prelit("code\n")))),
            "```\ncode\n```"
        );
    }

    #[test]
    fn code_block_with_type() {
        assert_eq!(
            render(Tree::CodeBlock(
                Box::new(lit("rust")),
                Box::new(prelit("fn f() {}\n"))
            )),
            "```rust\nfn f() {}\n```"
        );
    }

    #[test]
    fn footnote_node() {
        assert_eq!(render(Tree::Footnote(Box::new(lit("note")))), "^(note)");
    }

    #[test]
    fn right_sidenote_node() {
        assert_eq!(
            render(Tree::RightSidenote(Box::new(lit("side")))),
            ">(side) "
        );
    }

    #[test]
    fn chapter_mark_node() {
        assert_eq!(render(Tree::ChapterMark(Box::new(lit("1")))), ">>(1)\n");
    }

    #[test]
    fn hyperref_node() {
        assert_eq!(
            render(hyperref(lit("text"), lit("http://example.com"))),
            "[text](http://example.com)"
        );
    }

    #[test]
    fn image_node() {
        assert_eq!(
            render(image(
                lit("alt"),
                lit("img.png"),
                image_size(lit("100"), lit("100"))
            )),
            "![alt|100x100](img.png)"
        );
    }

    #[test]
    fn color_node() {
        assert_eq!(render(color(lit("red"))), "\\{red}");
    }

    #[test]
    fn meta_data_block_node() {
        assert_eq!(
            render(meta_data_block(meta_data_item(
                "title".to_string(),
                "My Doc".to_string()
            ))),
            "---\ntitle: My Doc\n---\n\n"
        );
    }

    #[test]
    fn meta_data_item_node() {
        assert_eq!(
            render(meta_data_item("author".to_string(), "Alice".to_string())),
            "author: Alice\n"
        );
    }

    #[test]
    fn list_item_level_0() {
        assert_eq!(render(Tree::ListItem(Box::new(lit("item")), 0)), "- item\n");
    }

    #[test]
    fn list_item_level_1_indented() {
        assert_eq!(render(Tree::ListItem(Box::new(lit("item")), 1)), "  - item\n");
    }

    #[test]
    fn list_renders_inner_content() {
        assert_eq!(render(Tree::List(Box::new(lit("content")), 0)), "content");
    }

    // --- Cat and Document ---

    #[test]
    fn cat_concatenates() {
        assert_eq!(render(lit("a").cat(lit("b"))), "ab");
    }

    #[test]
    fn document_renders_body() {
        assert_eq!(
            render(Tree::Document(
                crate::syntax::DocType::DEFAULT,
                Box::new(lit("body"))
            )),
            "body"
        );
    }

    // --- Word wrap ---

    #[test]
    fn long_line_is_wrapped() {
        let long_word = "word ".repeat(20); // 100 chars, well over wrap column 68
        let output = render(lit(long_word.trim()));
        assert!(output.contains('\n'), "expected a newline from word-wrap");
    }

    #[test]
    fn short_line_is_not_wrapped() {
        let output = render(lit("short line"));
        assert!(!output.contains('\n'));
    }
}
