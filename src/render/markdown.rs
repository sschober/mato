use crate::parser::blocks;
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
    /// the numbered lists around: the next number; None for bullets
    lists: Vec<Option<u32>>,
    /// the width the finished document's paragraphs are filled to
    width: usize,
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
    matches!(word, "-" | "*" | "+" | "1." | "1)") || blocks::is_quote(word) || word.starts_with("~~~") || word.starts_with('%') || word.starts_with("---") || word.starts_with('#')
}

impl Renderer {
    /// the diary's width, the one Miary wraps at as you type
    pub const DEFAULT_WIDTH: usize = 42;

    pub fn new() -> Self {
        Self::with_width(Self::DEFAULT_WIDTH)
    }

    /// paragraphs filled to `width` columns
    pub fn with_width(width: usize) -> Self {
        Self { char_index: 0, col: usize::MAX, width, after_heading: false, heading_took_line_end: false, breaks: 0, lists: Vec::new() }
    }

    /// a part rendered without wrapping, e.g. a link's text
    fn unwrapped(tree: Tree) -> String {
        Renderer { char_index: 0, col: usize::MAX, width: usize::MAX, after_heading: false, heading_took_line_end: false, breaks: 0, lists: Vec::new() }.render(tree)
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

/// a list item's first line: its indent (an even number of spaces) and
/// where its text starts
fn list_item(line: &str) -> Option<(usize, usize)> {
    if let Some((indent, start)) = blocks::numbered(line) {
        return Some((indent, start));
    }
    let indent = line.len() - line.trim_start_matches(' ').len();
    let rest = &line[indent..];
    (rest.starts_with("- ") || rest.starts_with("* ") || rest.starts_with("+ ")).then_some((indent, indent + 2))
}

/// where a `//` command starts (the rest of the line belongs to it), not counting the `//` of a link's or image's target
fn pass_through(line: &str) -> Option<usize> {
    let b = line.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] == b']' && b[i + 1] == b'(' {
            depth += 1;
            i += 2;
            continue;
        }
        if depth > 0 {
            match b[i] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
        } else if b[i] == b'/' && b[i + 1] == b'/' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// a line of running text, one that may be joined to the text around it
fn is_text(line: &str) -> bool {
    !line.is_empty()
        && !line.starts_with([' ', '\t', '#', '|'])
        && !line.starts_with(">>(")
        && !line.starts_with("```")
        && !line.starts_with("---")
        && !line.starts_with("![")
        // a left note on a line of its own stays there
        && !(line.starts_with("<(") && line.ends_with(')') && line.matches('(').count() == line.matches(')').count() && !line[..line.len() - 1].contains(')'))
        && list_item(line).is_none()
        && pass_through(line).is_none()
}

/// a line within a paragraph that only happens to start with a number
/// ("in\n2008. Then"): text to the parser, too, unless it is the 1 of several
fn starts_with_a_number(lines: &[&str]) -> bool {
    let number = |l: &str| blocks::numbered(l).filter(|n| n.0 == 0).and_then(|_| l.split(['.', ')']).next()?.parse::<u32>().ok());
    let Some(n) = number(lines[0]) else { return false };
    pass_through(lines[0]).is_none() && !(n == 1 && lines[1..].iter().take_while(|l| !l.is_empty()).any(|l| number(l).is_some_and(|m| m <= 2)))
}

/// how many lines from here on are a block that stays as it was written:
/// a quotation, a table, a `~~~` block, a comment, a definition, a rule,
/// an underlined heading
fn raw_block(lines: &[&str]) -> usize {
    let line = lines[0];
    let run = |f: &dyn Fn(&str) -> bool| lines.iter().take_while(|l| f(l)).count();
    if blocks::is_quote(line) {
        return run(&blocks::is_quote);
    }
    if line.starts_with("~~~") {
        return lines.iter().skip(1).position(|l| l.starts_with("~~~")).map_or(lines.len(), |i| i + 2);
    }
    if line.starts_with("<!--") {
        // (not far: every line may start one that never ends)
        return lines.iter().take(1000).position(|l| l.contains("-->")).map_or(1, |i| i + 1);
    }
    if line.starts_with('[') && line.contains("]:") {
        return run(&|l| !l.trim().is_empty());
    }
    if blocks::is_rule(line) {
        return 1;
    }
    if line.starts_with("$$") {
        // a formula of its own keeps its lines
        let end = lines.iter().take_while(|l| !l.is_empty()).position(|l| l.trim_start_matches("$$").contains("$$") || !std::ptr::eq(*l, line) && l.contains("$$"));
        return end.map_or(1, |i| i + 1);
    }
    let Some(next) = lines.get(1) else { return 0 };
    if blocks::starts_table(line, next) {
        return run(&|l| l.contains('|'));
    }
    if !line.trim().is_empty() && !line.starts_with(' ') && blocks::underline(next).is_some() { 2 } else { 0 }
}

/// the words of a paragraph: split at spaces, but not inside inline code
/// or a link's target, nor at the space after a margin note: the parser
/// takes that space with the note, but a line end there would be text
fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut code = false;
    // up to which byte a formula goes
    let mut math = 0;
    let mut target = 0usize;
    // open parentheses, true for a margin note's
    let mut parens: Vec<bool> = Vec::new();
    let mut glue = false;
    let mut prev = ' ';
    for (at, c) in text.char_indices() {
        if c == '$' && !code && at >= math && prev != '\\' {
            math = blocks::math_end(text, at).unwrap_or(0);
        }
        if at < math {
            word.push(if c == '\n' { ' ' } else { c });
            prev = c;
            continue;
        }
        match c {
            '`' => code = !code,
            '(' if target > 0 || prev == ']' => target += 1,
            ')' if target > 0 => target -= 1,
            '(' if !code => parens.push(prev == '>'),
            ')' if !code => glue = parens.pop().unwrap_or(false),
            _ => {}
        }
        // lines are joined with '\n': a space like any other, but after a
        // margin note it is text the parser keeps, so the note gets the
        // space it takes and the words a space between them
        if (c == ' ' || c == '\n') && std::mem::take(&mut glue) {
            word.push(' ');
            if c == ' ' {
                prev = c;
                continue;
            }
        }
        if c != ')' {
            glue = false;
        }
        let c = if c == '\n' { ' ' } else { c };
        if c == ' ' && !code && target == 0 {
            if !word.is_empty() {
                out.push(std::mem::take(&mut word));
            }
        } else {
            word.push(c);
        }
        prev = c;
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// `words` filled into lines of at most `width` columns (a longer word
/// gets a line of its own), the first line after `first`, the others
/// after `rest`. Never breaks before a word that means something else at
/// a line start, nor after a chapter mark, which would take the line end.
fn fill(words: &[String], width: usize, first: &str, rest: &str, out: &mut Vec<String>) {
    let mut line = first.to_string();
    let mut len = first.chars().count();
    let mut empty = true;
    for (i, w) in words.iter().enumerate() {
        let wl = w.chars().count();
        let after_mark = i > 0 && words[i - 1].starts_with(">>(");
        if !empty && len + 1 + wl > width && !starts_a_construct(w) && !after_mark {
            out.push(std::mem::take(&mut line));
            line = rest.to_string();
            len = rest.chars().count();
            empty = true;
        }
        if !empty {
            line.push(' ');
            len += 1;
        }
        line.push_str(w);
        len += wl;
        empty = false;
    }
    out.push(line);
}

/// the canonical layout: the lines of each paragraph and list item
/// joined and filled to `width`; headings, code, meta data, chapter
/// marks, pass-throughs, tables and images stay as they are. A drop cap
/// begins a paragraph of its own (it must stay at a line start).
fn reflow(s: &str, width: usize) -> String {
    let lines: Vec<&str> = s.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0;
    // the fence of the code block a line is in
    let mut code = None;
    // meta data: a `---` block at the very top
    if lines.first() == Some(&"---") {
        out.push(lines[0].to_string());
        i = 1;
        while i < lines.len() {
            out.push(lines[i].to_string());
            i += 1;
            if lines[i - 1] == "---" {
                break;
            }
        }
    }
    while i < lines.len() {
        let line = lines[i];
        if let Some(f) = code {
            out.push(line.to_string());
            if blocks::closes_fence(line, f) {
                code = None;
            }
            i += 1;
        } else if let Some(f) = blocks::fence(line).filter(|_| line.starts_with(['`', '~'])) {
            out.push(line.to_string());
            code = Some(f);
            i += 1;
        } else if raw_block(&lines[i..]) > 0 {
            // as it was written
            let n = raw_block(&lines[i..]);
            out.extend(lines[i..i + n].iter().map(|l| l.to_string()));
            i += n;
        } else if let Some((indent, start)) = list_item(line) {
            let mut text = line[start..].to_string();
            i += 1;
            let cont = " ".repeat(start);
            while i < lines.len() && lines[i].starts_with(&cont) && list_item(lines[i]).is_none() {
                let l = lines[i].trim_start();
                if l.is_empty() || pass_through(l).is_some() || text.ends_with('\\') || l.starts_with("```") || text.starts_with("```") {
                    break;
                }
                text.push('\n');
                text.push_str(l);
                i += 1;
            }
            let bullet = format!("{}{}", " ".repeat(indent), &line[indent..start]);
            let ws = words(&text);
            if ws.iter().skip(1).any(|w| w.starts_with('#')) {
                // a `#` inside the item starts a heading that runs to the
                // line end: its lines stay as they are
                out.push(format!("{bullet}{}", text.replace('\n', &format!("\n{cont}"))));
            } else {
                fill(&ws, width, &bullet, &cont, &mut out);
            }
        } else if is_text(line) {
            let mut text = line.to_string();
            i += 1;
            while i < lines.len() && (is_text(lines[i]) || starts_with_a_number(&lines[i..])) && !lines[i].starts_with('%') && !text.ends_with('\\') && !(text.contains('\n') && raw_block(&lines[i..]) > 0) && raw_block(&lines[i..]) == 0 {
                text.push('\n');
                text.push_str(lines[i]);
                i += 1;
            }
            fill(&words(&text), width, "", "", &mut out);
        } else {
            out.push(line.to_string());
            i += 1;
        }
    }
    out.join("\n")
}

/// the finished file: no spaces at the ends of lines (but in code)
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut code = None;
    for (i, line) in s.split('\n').enumerate() {
        if let Some(f) = code {
            // a code block keeps its lines as they are
            if i > 0 {
                out.push('\n');
            }
            out.push_str(line);
            if blocks::closes_fence(line, f) {
                code = None;
            }
            continue;
        }
        code = blocks::fence_within(line).map(|(f, _)| f);
        // an empty list item keeps the space after its `-`: without it
        // the line is not a list item
        let line = if line.trim_start() == "- " { line } else { line.trim_end_matches(' ') };
        if i > 0 {
            out.push('\n');
        }
        out.push_str(line);
    }
    // `mato fmt` prints it with a line end
    out.truncate(out.trim_end_matches('\n').len());
    out
}

impl Render for Renderer {
    fn render(&mut self, exp: crate::syntax::Tree) -> String {
        match &exp {
            Tree::LineBreak() => self.breaks = self.breaks.saturating_add(1),
            Tree::VSpace() => self.heading_took_line_end = false,
            Tree::Heading(..) | Tree::Empty() | Tree::Cat(..) | Tree::Document(..) => {}
            // a line of nothing but spaces: tidy drops them, so it counts
            // as the blank line it becomes
            Tree::Literal(t) if t.trim().is_empty() => {}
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
                    format!("\n**{bold_text}**")
                } else {
                    format!("**{bold_text}**")
                }
            }
            Tree::Italic(b_exp) => {
                let text = self.render(*b_exp);
                // `__` would be bold
                if text.starts_with('_') || text.ends_with('_') { format!("*{text}*") } else { format!("_{text}_") }
            }
            Tree::BoldItalic(b_exp) => format!("_**{}**_", self.render(*b_exp)),
            Tree::SmallCaps(be) => format!("{{{}}}", self.render(*be)),
            // the parser reads a backquote inside code as `\[ga]`
            Tree::CodeBlock(b1, b2) => {
                let lang = Self::unwrapped(*b1);
                let body = Self::unwrapped(*b2);
                self.char_index = 0;
                format!("```{lang}\n{body}```")
            }
            Tree::InlineCode(b_exp) => {
                let s = format!("`{}`", Self::unwrapped(*b_exp));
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
                } else if self.char_index > 0 && self.width == usize::MAX {
                    // inside a part kept on its line (a list item): the
                    // heading stays where the `#` was
                    ""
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
            Tree::LeftSidenote(b_exp) => {
                let inner = self.render(*b_exp);
                self.put(format!("<({inner})"))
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
                    if matches!(p, Tree::HardBreak) {
                        out.truncate(out.trim_end_matches(' ').len());
                    }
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
            Tree::Document(be) => {
                let out = self.render(*be);
                reflow(&tidy(&out), self.width)
            }
            // each item on its line(s): `- `, the text, further lines
            // indented under it; the parser takes the line ends
            Tree::List(b_exp, _) => {
                self.char_index = 0;
                self.lists.push(None);
                let out = self.render(*b_exp);
                self.lists.pop();
                out
            }
            Tree::OrderedList(b_exp, _, n) => {
                self.char_index = 0;
                self.lists.push(Some(n));
                let out = self.render(*b_exp);
                self.lists.pop();
                out
            }
            Tree::Checkbox(done) => if done { "[x] " } else { "[ ] " }.to_owned(),
            Tree::BlockQuote(alert, b) => {
                let first = alert.map_or_else(String::new, |a| format!("[!{}]\n", a.name().to_uppercase()));
                let text = first + &Self::unwrapped(*b);
                text.lines().map(|l| if l.is_empty() { ">\n".into() } else { format!("> {l}\n") }).collect()
            }
            Tree::Rule => "***\n".to_owned(),
            Tree::HardBreak => {
                self.char_index = 0;
                "\\\n".to_owned()
            }
            Tree::Titled(b, title) => format!("{} \"{}\"", self.render(*b), title.replace('"', "\\\"")),
            Tree::Strike(b) => format!("~~{}~~", self.render(*b)),
            // (the parser wraps every table in its source)
            // (written as they are, in a Source)
            Tree::Table(_) | Tree::Cite(..) | Tree::Bibliography(_) | Tree::Toc(_) | Tree::Index(_) | Tree::IndexMark(..) | Tree::Place(_) | Tree::Figure(_) | Tree::PageNumber(_) | Tree::HeadingNumber(..) => String::new(),
            Tree::Source(_, raw) => {
                let ends = raw.len() - raw.trim_end_matches('\n').len();
                self.breaks = ends.min(2) as u8;
                self.put(raw)
            }
            Tree::ListItem(b_exp, level) => {
                // under the text of the item it is in
                let outer = self.lists.len().saturating_sub(1);
                let known = self.lists.len() > usize::from(level);
                let indent = if known {
                    self.lists[..outer].iter().map(|l| l.map_or(2, |n| n.saturating_sub(1).to_string().len() + 2)).map(|n| " ".repeat(n)).collect()
                } else {
                    "  ".repeat(usize::from(level))
                };
                let marker = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        *n = n.saturating_add(1);
                        format!("{}. ", *n - 1)
                    }
                    _ => "- ".to_owned(),
                };
                let below = " ".repeat(marker.len());
                let text = Self::unwrapped(*b_exp);
                let mut out = String::new();
                let mut code = None;
                for (i, line) in text.split('\n').enumerate() {
                    let inside = code.is_some();
                    code = match code {
                        Some(f) if blocks::closes_fence(line, f) => None,
                        Some(f) => Some(f),
                        None => blocks::fence(line),
                    };
                    if i == 0 {
                        out.push_str(&format!("{indent}{marker}{line}\n"));
                    } else {
                        out.push_str(&format!("{indent}{below}{}\n", if inside { line } else { line.trim_start() }));
                    }
                }
                self.char_index = 0;
                out
            }
            Tree::MetaDataBlock(b_exp) => format!("---\n{}---\n\n", self.render(*b_exp)),
            Tree::MetaDataItem(key, value) => format!("{key}: {value}\n"),
            Tree::Image(b1, b2, b3) => {
                let size = Self::unwrapped(*b3);
                let bar = if size.is_empty() { "" } else { "|" };
                let s = format!("![{}{bar}{size}]({})", Self::unwrapped(*b1), Self::unwrapped(*b2));
                self.put(s)
            }
            Tree::Color(b_exp) => format!("\\{{{}}}", self.render(*b_exp)),
            // (`50%` and `8cm` are a size alone)
            Tree::ImageSizeSpec(b1, b2) => match (self.render(*b1), self.render(*b2)) {
                (w, h) if h.is_empty() && w.ends_with(|c: char| c == '%' || c.is_ascii_alphabetic()) => w,
                (w, h) => format!("{w}x{h}"),
            },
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
            Tree::SingleQuote(_) => self.put("'".to_owned()),
            Tree::PassThrough(s) => format!("//{s}"),
            // only the renderers' chain draws diagrams; `mato fmt` keeps the block
            Tree::Diagram(_) => String::new(),
            Tree::Math(m) => {
                let name = if m.name.is_empty() { String::new() } else { format!("/{}/", m.name) };
                self.put(if m.display { format!("$${}$${name}", m.tex) } else { format!("${}$", m.tex) })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::*;
    use crate::Render;

    fn fmt(src: &str) -> String {
        // as `mato fmt` prints it, with a line end
        let tree = crate::parser::Parser::parse(src);
        Renderer::new().render(tree) + "\n"
    }

    /// the parse tree of `src` without the line ends and spaces a
    /// formatter may move: its node names and words in order (no Cat,
    /// Empty or LineBreak), what must survive formatting
    fn content(src: &str) -> Vec<String> {
        let t = format!("{:?}", crate::parser::Parser::parse(src));
        let mut out = Vec::new();
        let mut rest = t.as_str();
        while !rest.is_empty() {
            if let Some(r) = rest.strip_prefix("Literal(\"").or_else(|| rest.strip_prefix("PreformattedLiteral(\"")) {
                let mut end = 0;
                let b = r.as_bytes();
                while end < b.len() && b[end] != b'"' {
                    end += if b[end] == b'\\' { 2 } else { 1 };
                }
                out.extend(r[..end].replace("\\n", " ").split_whitespace().map(str::to_string));
                rest = &r[end..];
            } else if rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
                let n = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
                if !matches!(&rest[..n], "Cat" | "Empty" | "LineBreak") {
                    out.push(rest[..n].to_string());
                }
                rest = &rest[n..];
            } else {
                rest = &rest[rest.chars().next().unwrap().len_utf8()..];
            }
        }
        out
    }

    #[test]
    fn a_formula_stays_in_one_piece() {
        let src = "Some words before it, and then $a + b = c + d + e + f + g + h$ goes on.\n\n$$\na = b\n  + c\n$$/eq/\n";
        let out = fmt(src);
        assert!(out.contains("$a + b = c + d + e + f + g + h$"), "{out}");
        assert!(out.contains("$$/eq/"), "{out}");
        assert_eq!(fmt(&out), out);
        assert_eq!(content(&out), content(src));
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
    fn layout_does_not_matter() {
        // one paragraph, three layouts: one result
        let a = "%Sie kam gestern sehr früh mit Brot, so gegen 10 Uhr schon. Sie ist aber erst so gegen 12 Uhr weitergereist.\n";
        let b = "%Sie kam gestern sehr früh mit Brot,\nso gegen 10 Uhr schon.\nSie ist aber erst so gegen 12 Uhr weitergereist.\n";
        let c = "%Sie kam gestern sehr\nfrüh mit Brot, so gegen 10 Uhr schon. Sie ist aber erst so\ngegen 12 Uhr weitergereist.\n";
        assert_eq!(fmt(a), fmt(b));
        assert_eq!(fmt(a), fmt(c));
        assert!(fmt(a).lines().all(|l| l.chars().count() <= Renderer::DEFAULT_WIDTH), "{}", fmt(a));
        // a list item the same
        assert_eq!(fmt("- one two three four five six seven eight nine ten eleven\n"), "- one two three four five six seven eight\n  nine ten eleven\n");
        // a line end after a margin note is text, the space after one is not
        assert_eq!(content(&fmt("a >(n)\nb\n")), content("a >(n)\nb\n"));
        assert_eq!(content(&fmt("a >(n) b\n")), content("a >(n) b\n"));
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
        assert_eq!(render(Tree::Bold(Box::new(lit("text")))), "**text**");
    }

    #[test]
    fn bold_starting_with_newline_moves_star_to_newline() {
        // If bold content starts with \n, the opening * is moved to the newline
        let exp = Tree::Bold(Box::new(Tree::LineBreak().cat(lit("text"))));
        assert_eq!(render(exp), "\n**text**");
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
        for s in ["![a|right](b.png)", "![a|left 40%](b.png)", "![a|top x9cm](b.png)", "![a|here 300x200](b.png)"] {
            assert_eq!(fmt(s).trim_end(), s);
        }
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
                Box::new(lit("body"))
            )),
            "body"
        );
    }

    // --- Word wrap ---

    #[test]
    fn long_line_is_wrapped() {
        // filled when the document is: a lone literal is not one
        let long_word = "word ".repeat(20); // 100 chars, over the width
        let output = render(Tree::Document(Box::new(lit(long_word.trim()))));
        assert!(output.contains('\n'), "expected a newline from filling");
        assert!(output.lines().all(|l| l.len() <= Renderer::DEFAULT_WIDTH));
    }

    #[test]
    fn short_line_is_not_wrapped() {
        let output = render(lit("short line"));
        assert!(!output.contains('\n'));
    }
}
