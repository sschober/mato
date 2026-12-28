//! What Markdown has beyond mato's own marks: numbered and task lists,
//! quotations, tables, rules, underlined headings, `~~~` fences, notes and
//! links defined elsewhere, hard line breaks, escapes and entities.
//!
//! What is written differently from what it means (a table, `&copy;`) is a
//! [`Tree::Source`]: `mato fmt` prints it as it was written.
use super::emphasis;
use std::borrow::Cow;
use super::{Diagnostic, Parser, MAX_DEPTH};
use crate::escapes;
use crate::process::bibliography;
use crate::syntax::{empty, footnote, heading, hyperref, lit, prelit, Alert, Align, Table, Tree};
use std::collections::HashMap;

/// `[name]: url` and `[^name]: text` lines, by name
#[derive(Debug, Default)]
pub(super) struct Defs {
    links: HashMap<String, Target>,
    /// the text and its line
    notes: HashMap<String, (String, usize)>,
    /// `\newcommand`, in the order of the text
    macros: std::cell::RefCell<crate::math::Macros>,
}

struct Def {
    name: String,
    text: String,
    /// where a link goes
    target: Target,
    note: bool,
    /// bytes, without the last line end
    len: usize,
}

/// names are compared without regard to case and spacing
fn key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase().replace('ß', "ss")
}

/// a link's address and title
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Target {
    pub url: String,
    pub title: Option<String>,
}

impl Target {
    pub(super) fn tree(&self) -> Tree {
        match &self.title {
            Some(t) => Tree::Titled(Box::new(address(&self.url)), t.clone()),
            None => address(&self.url),
        }
    }
}

/// as far as one is read
const LONGEST: usize = 4000;

/// spaces and at most one line end
fn gap(s: &str) -> usize {
    let mut lines = 0;
    s.bytes().take_while(|c| { lines += (*c == b'\n') as u8; *c == b'\n' && lines < 2 || matches!(c, b' ' | b'\t') }).count()
}

/// the address at the start of `s`, `<with spaces>` or up to the first one:
/// its text and its length
fn address_at(s: &str) -> Option<(&str, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    if b.first() == Some(&b'<') {
        i = 1;
        while i < b.len().min(LONGEST) {
            match b[i] {
                b'>' => return Some((&s[1..i], i + 1)),
                b'<' | b'\n' => return None,
                b'\\' => i += 2,
                _ => i += 1,
            }
        }
        return None;
    }
    let mut open = 0;
    while i < b.len() {
        match b[i] {
            _ if i > LONGEST => return None,
            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 1,
            c if c.is_ascii_whitespace() || c.is_ascii_control() => break,
            b'(' => open += 1,
            b')' if open == 0 => break,
            b')' => open -= 1,
            _ => {}
        }
        i += 1;
    }
    (open == 0).then(|| (&s[..i], i))
}

/// the title at the start of `s`, in `""`, `''` or `()`
fn title_at(s: &str) -> Option<(&str, usize)> {
    let b = s.as_bytes();
    let (open, close) = match b.first()? {
        b'(' => (b'(', b')'),
        c @ (b'"' | b'\'') => (*c, *c),
        _ => return None,
    };
    let mut i = 1;
    while i < b.len().min(LONGEST) {
        match b[i] {
            c if c == close => return Some((&s[1..i], i + 1)),
            c if c == open => return None,
            b'\n' if b.get(i + 1) == Some(&b'\n') => return None,
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
    None
}

/// what follows the `(` of a link, by the rules of CommonMark: where it
/// goes, and where its `)` is
pub(super) fn target(s: &str) -> Option<(Target, usize)> {
    let mut i = gap(s);
    let (url, n) = address_at(&s[i..])?;
    i += n;
    let space = gap(&s[i..]);
    let mut title = None;
    if let Some((t, n)) = title_at(&s[i + space..]).filter(|_| space > 0) {
        title = Some(unescaped(t));
        i += space + n;
    }
    i += gap(&s[i..]);
    s[i..].starts_with(')').then(|| (Target { url: unescaped(url), title }, i))
}

/// the definition `s` starts with
fn definition(s: &str) -> Option<Def> {
    let inner = s.strip_prefix('[')?;
    // the name, on one line or two
    let mut n = 0;
    let b = inner.as_bytes();
    while *b.get(n)? != b']' {
        match b[n] {
            b'[' => return None,
            b'\n' if b.get(n + 1) == Some(&b'\n') => return None,
            _ if n > 1000 => return None,
            b'\\' => n += 2,
            _ => n += 1,
        }
    }
    let name = &inner[..n];
    let rest = inner[n..].strip_prefix("]:")?;
    let (note, label) = match name.strip_prefix('^') {
        Some(n) => (true, n),
        None => (false, name),
    };
    if label.trim().is_empty() || note && label.contains('\n') {
        return None;
    }
    if !note {
        let start = s.len() - rest.len();
        let ends = |i: usize| s[i..].split('\n').next().unwrap_or("").trim().is_empty();
        let line_end = |i: usize| i + s[i..].find('\n').unwrap_or(s.len() - i);
        let mut i = start + gap(rest);
        let angle = s[i..].starts_with('<');
        let (url, n) = address_at(&s[i..])?;
        if url.is_empty() && !angle {
            return None;
        }
        i += n;
        let space = gap(&s[i..]);
        let title = title_at(&s[i + space..]).filter(|(_, n)| space > 0 && ends(i + space + n));
        let (title, len) = match title {
            Some((t, n)) => (Some(unescaped(t)), line_end(i + space + n)),
            // `[name]: some words` is text
            None if ends(i) => (None, line_end(i)),
            None => return None,
        };
        return Some(Def { name: key(label), text: String::new(), target: Target { url: unescaped(url), title }, note, len });
    }
    let first = s.split('\n').next()?;
    let rest = rest.split('\n').next()?;
    // a note goes on to the next blank line or definition
    let mut text = rest.trim().to_string();
    let mut len = first.len();
    for line in s[first.len()..].split('\n').skip(1) {
        if line.trim().is_empty() || (line.starts_with('[') && line.contains("]:")) {
            break;
        }
        text.push('\n');
        text.push_str(line.trim());
        len += 1 + line.len();
    }
    Some(Def { name: key(label), text, target: Target::default(), note, len })
}

/// a line that opens a code block: its mark, and how many of them
pub(crate) fn fence(line: &str) -> Option<(u8, usize)> {
    let l = line.trim_start();
    let c = *l.as_bytes().first().filter(|c| matches!(c, b'`' | b'~'))?;
    let n = l.bytes().take_while(|b| *b == c).count();
    (n >= 3 && !(c == b'`' && l[n..].contains('`'))).then_some((c, n))
}

/// the same where it may be the first thing in a list item, and how far in it is
pub(crate) fn fence_within(line: &str) -> Option<((u8, usize), usize)> {
    let mark = line.trim_start_matches(|c: char| c.is_ascii_digit() || " \t-*+.)[]xX".contains(c));
    let column = || line[..line.len() - mark.len()].chars().fold(0, |n, c| if c == '\t' { n + 4 - n % 4 } else { n + 1 });
    fence(mark).map(|f| (f, column()))
}

/// ... and one that closes it: as many or more, and nothing else
pub(crate) fn closes_fence(line: &str, (mark, n): (u8, usize)) -> bool {
    let l = line.trim();
    l.len() >= n && l.bytes().all(|c| c == mark)
}

/// a code block's lines, up to `most` spaces further left
pub(super) fn dedented(code: Tree, most: usize) -> Tree {
    let Tree::PreformattedLiteral(src) = code else { return code };
    let lines: Vec<Cow<str>> = src.split('\n').map(|l| without_space(l, 0, most)).collect();
    prelit(&lines.join("\n"))
}

/// a heading's text without the `#`s that may end it
pub(super) fn without_closing_marks(line: &str) -> &str {
    let l = line.trim();
    let t = l.trim_end_matches('#');
    if t.is_empty() || t.ends_with([' ', '\t']) { t.trim_end() } else { l }
}

/// what stands in the parentheses of a link: its address, without `<>` around
/// it and backslashes before signs, and whether a title follows
pub(super) fn destination(s: &str) -> (String, bool) {
    let s = s.trim();
    let angle = s.strip_prefix('<').and_then(|r| r.split_once('>')).filter(|(u, rest)| !u.contains(['<', '\n']) && (rest.is_empty() || rest.starts_with([' ', '\n'])));
    let (url, title) = match angle {
        Some((url, rest)) => (url, !rest.trim().is_empty()),
        None => {
            let (url, title) = split_title(s);
            (url, title.is_some())
        }
    };
    (unescaped(url), title)
}

/// without backslashes before signs, and with the characters that `&name;` means
fn unescaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(['\\', '&']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let next = rest[1..].chars().next();
        if rest.starts_with('&') {
            if let Some((c, n)) = entity(rest) {
                out.push_str(&c);
                rest = &rest[n..];
                continue;
            }
        } else if next.is_some_and(|c| c.is_ascii_punctuation()) {
            out.extend(next);
            rest = &rest[2..];
            continue;
        }
        out.push_str(&rest[..1]);
        rest = &rest[1..];
    }
    out + rest
}

/// `url "title"` in its parts
pub(super) fn split_title(s: &str) -> (&str, Option<&str>) {
    for (open, close) in [(" \"", '"'), (" '", '\''), (" (", ')')] {
        if let (Some(i), true) = (s.find(open), s.ends_with(close)) {
            if i + 2 < s.len() {
                return (s[..i].trim_end(), Some(&s[i + 2..s.len() - 1]));
            }
        }
    }
    (s, None)
}

impl Defs {
    /// the commands for formulas that hold where another text ends hold here
    pub(super) fn take_macros(&self, from: &Defs) {
        self.macros.replace(from.macros.take());
    }

    pub(super) fn scan(input: &str) -> Defs {
        let mut defs = Defs::default();
        if !input.contains("]:") {
            return defs;
        }
        let mut open: Option<(u8, usize)> = None;
        let mut at = 0;
        for (n, line) in input.split('\n').enumerate() {
            at += line.len() + 1;
            match (open, fence(line)) {
                (Some(f), _) if closes_fence(line, f) => open = None,
                (None, Some(f)) => open = Some(f),
                (None, None) if line.trim_start_matches(' ').starts_with('[') && line.contains('[') && !line.starts_with("    ") => {
                    let Some(d) = definition(&input[at - 1 - line.trim_start_matches(' ').len()..]) else { continue };
                    if d.note {
                        defs.notes.entry(d.name).or_insert((d.text, n + 1));
                    } else {
                        defs.links.entry(d.name).or_insert(d.target);
                    }
                }
                _ => {}
            }
        }
        defs
    }
}

/// what starts a list item
#[derive(Debug, Clone, Copy, PartialEq)]
struct Marker {
    indent: usize,
    /// `-`, `*`, `+`, and `.` or `)` after a number
    kind: u8,
    number: u32,
    /// from the line's start to the item's text, in columns and in bytes
    len: usize,
    text: usize,
    /// no text after it
    empty: bool,
}

impl Marker {
    fn ordered(&self) -> bool {
        matches!(self.kind, b'.' | b')')
    }

    /// may a list below a line of text start with it? (`in` / `2008. Then`
    /// goes on.)
    fn follows_text(&self) -> bool {
        !self.empty && (!self.ordered() || self.number == 1)
    }
}

/// the space `line` starts with, in columns and in bytes, up to `most`
/// columns; a tab goes to the next column divisible by four. `col`: where the
/// line itself starts.
pub(super) fn space(line: &str, col: usize, most: usize) -> (usize, usize) {
    let (mut at, mut n) = (col, 0);
    for c in line.bytes() {
        let next = match c {
            b' ' => at + 1,
            b'\t' => at + 4 - at % 4,
            _ => break,
        };
        if at - col >= most {
            break;
        }
        (at, n) = (next, n + 1);
    }
    (at - col, n)
}

/// `line` without the first `most` columns of its space; what is left of a tab
/// that goes further is spaces
fn without_space(line: &str, col: usize, most: usize) -> Cow<'_, str> {
    let (columns, bytes) = space(line, col, most);
    match columns.saturating_sub(most) {
        0 => Cow::Borrowed(&line[bytes..]),
        left => {
            // (further tabs go on from here)
            let (all, end) = space(line, col, usize::MAX);
            debug_assert!(all >= columns && end >= bytes);
            Cow::Owned(" ".repeat(left + all - columns) + &line[end..])
        }
    }
}

fn marker(line: &str) -> Option<Marker> {
    let b = line.as_bytes();
    let (indent, at) = space(line, 0, usize::MAX);
    let rest = &b[at..];
    let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    let c = *rest.get(digits)?;
    let fits = if digits == 0 { matches!(c, b'-' | b'*' | b'+') } else { digits <= 9 && matches!(c, b'.' | b')') };
    if !fits || !matches!(rest.get(digits + 1), None | Some(&b' ' | &b'\t')) {
        return None;
    }
    let number = line[at..at + digits].parse().unwrap_or(0);
    // more than four spaces are not the marker's
    let (col, after) = (indent + digits + 1, at + digits + 1);
    let (spaces, bytes) = space(&line[after..], col, usize::MAX);
    let empty = after + bytes == b.len();
    let (spaces, bytes) = if spaces > 4 || empty { (1, 1) } else { (spaces, bytes) };
    Some(Marker { indent, kind: c, number, len: col + spaces, text: after + bytes, empty })
}

/// a numbered item's marker: its indent and where its text starts
pub(crate) fn numbered(line: &str) -> Option<(usize, usize)> {
    marker(line).filter(|m| m.ordered() && !m.empty).map(|m| (m.indent, m.text))
}

/// a line in a list item that starts a block other than code or a list
fn starts_part(text: &str) -> bool {
    let hashes = text.bytes().take_while(|c| *c == b'#').count();
    is_quote(text) || (1..=6).contains(&hashes) && text[hashes..].starts_with([' ', '\t']) || is_rule(text) || text.starts_with("~~~")
}

/// what does not go on with the paragraph of a list item above it: a note,
/// a mark or a large initial, a picture, a comment, a command, a definition
fn starts_own(text: &str) -> bool {
    ["%", "<(", ">(", ">>(", "![", "<!--", "//", "[^", "|", "---"].iter().any(|m| text.starts_with(m))
}

/// `***`, `---`, `___`, also with spaces between
pub(crate) fn is_rule(line: &str) -> bool {
    let mut n = 0;
    let mut mark = None;
    for c in line.trim_end().chars() {
        match c {
            ' ' | '\t' if n > 0 => {}
            '*' | '-' | '_' if mark.is_none_or(|m| m == c) => {
                mark = Some(c);
                n += 1;
            }
            _ => return false,
        }
    }
    n >= 3
}

/// a line that starts a quotation: `>`, but not the `>(` of a margin note
/// or the `>>(` of a chapter mark
pub(crate) fn is_quote(line: &str) -> bool {
    line.starts_with('>') && !line.trim_start_matches('>').starts_with('(')
}

/// the `===` or `---` below a heading: its level
pub(crate) fn underline(line: &str) -> Option<u8> {
    let l = line.trim_end();
    let l = l.strip_prefix(&"   "[..l.bytes().take(3).take_while(|c| *c == b' ').count()]).unwrap_or(l);
    if l.is_empty() {
        return None;
    }
    if l.bytes().all(|c| c == b'=') {
        Some(0)
    } else {
        l.bytes().all(|c| c == b'-').then_some(1)
    }
}

/// a table row's cells and where each starts in the line
fn cells(line: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let end = line.trim_end().len();
    let mut from = line.len() - line.trim_start().len();
    if line[from..].starts_with('|') {
        from += 1;
    }
    let mut escaped = false;
    let first = from;
    for (i, c) in line[..end].char_indices().filter(|(i, _)| *i >= first) {
        if c == '|' && !escaped {
            out.push((from, &line[from..i]));
            from = i + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    if from < end {
        out.push((from, &line[from..end]));
    }
    out.into_iter().map(|(i, c)| (i + c.len() - c.trim_start().len(), c.trim())).collect()
}

/// the cells that go over several columns or rows, as in `Table::spans`,
/// from the marks of each row
fn spans(joins: &[Vec<u8>], cols: usize) -> Vec<[usize; 4]> {
    let mut out: Vec<[usize; 4]> = Vec::new();
    // which of them goes on in each column of the row above
    let mut above: Vec<Option<usize>> = vec![None; cols];
    for (r, row) in joins.iter().enumerate() {
        let mark = |c: usize| row.get(c).copied().unwrap_or(b' ');
        let mut here = vec![None; cols];
        let mut c = 0;
        while c < cols {
            // the one above, over all its columns (the head stays the head)
            let up = above[c].filter(|i| mark(c) == b'^' && r > 1 && out[*i][1] == c && (c..c + out[*i][3]).all(|c| mark(c) != b' '));
            let at = up.unwrap_or(out.len());
            let mut wide = 1;
            if up.is_some() {
                out[at][2] += 1;
                wide = out[at][3];
            } else {
                while c + wide < cols && mark(c + wide) == b'|' {
                    wide += 1;
                }
                out.push([r, c, 1, wide]);
            }
            here[c..c + wide].fill(Some(at));
            c += wide;
        }
        above = here;
    }
    out.retain(|s| s[2] * s[3] > 1);
    out
}

/// `|---|:-:|`: how the columns are aligned
fn delimiter(line: &str) -> Option<Vec<Align>> {
    if !line.contains('-') || !line.bytes().all(|c| matches!(c, b'|' | b'-' | b':' | b' ')) || !line.contains('|') {
        return None;
    }
    cells(line)
        .into_iter()
        .map(|(_, c)| {
            let dashes = c.trim_matches(':');
            if dashes.is_empty() || dashes.contains([' ', ':']) {
                return None;
            }
            Some(match (c.starts_with(':'), c.ends_with(':')) {
                (true, true) => Align::Center,
                (false, true) => Align::Right,
                _ => Align::Left,
            })
        })
        .collect()
}

/// is `line`, followed by `next`, the head of a table?
pub(crate) fn starts_table(line: &str, next: &str) -> bool {
    line.contains('|') && delimiter(next).is_some_and(|d| d.len() == cells(line).len())
}

/// the characters that `&name;`, `&#8364;` or `&#x20ac;` at the start of `s`
/// means, and its length. The names are those of HTML.
fn entity(s: &str) -> Option<(String, usize)> {
    static NAMES: std::sync::LazyLock<HashMap<&str, &str>> = std::sync::LazyLock::new(|| include_str!("entities.txt").lines().filter_map(|l| l.split_once(' ')).collect());
    // (the longest has 31 letters)
    let n = s.bytes().take(34).position(|c| c == b';')?;
    let name = s.get(1..n)?;
    let of = |hex: &str| u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    let text = match name.strip_prefix('#') {
        Some(d) => {
            let hex = d.strip_prefix(['x', 'X']);
            let digits = hex.unwrap_or(d);
            if digits.is_empty() || digits.len() > 7 || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let c = if hex.is_some() { of(digits) } else { char::from_u32(digits.parse().ok()?) };
            c.filter(|c| !c.is_control()).unwrap_or('\u{fffd}').to_string()
        }
        None => NAMES.get(name)?.split(' ').filter_map(of).collect(),
    };
    Some((text, n + 1))
}

/// a link's address as the tree has it: backslashes stand for themselves
pub(super) fn address(url: &str) -> Tree {
    lit(&url.replace('\\', "\\\\"))
}

/// what an opened sub-parser reads
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Part {
    /// lines of their own
    Blocks,
    /// text within a line
    Inline,
    /// the text of a link
    LinkText,
    /// the text of a note
    Note,
}

impl<'a> Parser<'a> {
    /// at the start of a line (of a part within a line: never)
    pub(super) fn line_start(&self) -> bool {
        if self.current_position == 0 { self.part == Part::Blocks } else { self.peek_back(1, b'\n') }
    }

    fn line_at(&self, pos: usize) -> &'a str {
        let rest = &self.input[pos.min(self.input_len)..];
        let end = memchr::memchr(b'\n', rest).unwrap_or(rest.len());
        self.slice(pos, pos + end)
    }

    fn slice(&self, from: usize, to: usize) -> &'a str {
        self.text.get(from..to).unwrap_or("")
    }

    fn byte(&self, n: usize) -> Option<u8> {
        self.input.get(self.current_position + n).copied()
    }

    fn starts(&self, s: &str) -> bool {
        self.input[self.current_position.min(self.input_len)..].starts_with(s.as_bytes())
    }

    pub(super) fn go_past(&mut self, n: usize) {
        self.go_to(self.current_position + n);
    }

    fn go_to(&mut self, pos: usize) {
        while self.current_position < pos && !self.at_end() {
            self.advance();
        }
    }

    /// `t`, written as what was read since `start`
    pub(super) fn written(&self, t: Tree, start: usize) -> Tree {
        Tree::Source(Box::new(t), self.slice(start, self.current_position.min(self.input_len)).to_string())
    }

    /// is the line before the current one empty, or a heading?
    fn after_blank(&self) -> bool {
        let Some(end) = self.current_position.checked_sub(1) else { return true };
        let start = memchr::memrchr(b'\n', &self.input[..end]).map_or(0, |i| i + 1);
        start == end || self.heading_at(start)
    }

    /// parses a text of its own with this parser's definitions; it starts
    /// at `line` and `col`, and every line of it `pad` further in
    pub(super) fn sub(&mut self, text: &str, part: Part, line: usize, col: usize, pad: usize) -> Tree {
        if text.is_empty() {
            return empty();
        }
        if self.depth + 1 >= MAX_DEPTH {
            self.warn(format!("nesting deeper than {MAX_DEPTH} levels, rest taken as text"));
            return lit(text);
        }
        let mut p = Parser::new(text);
        p.defs = self.defs.clone();
        p.depth = self.depth + 1;
        p.includes = self.includes;
        p.part = part;
        p.in_note = self.in_note || part == Part::Note;
        let t = p.parse_complete_until(b"");
        for mut d in p.diagnostics {
            d.col += pad + if d.line == 1 { col } else { 0 };
            d.line += line - 1;
            self.diagnostics.push(d);
        }
        t
    }

    /// the text of a heading: its marks count, if it has any
    pub(super) fn heading_text(&mut self, text: &str, line: usize, col: usize) -> Tree {
        if text.contains(['`', '*', '_', '[', '<', '&', '\\', '~', '$']) || text.contains("#(") || super::quotes::any_single(text) {
            self.sub(text, Part::Inline, line, col, 0)
        } else {
            lit(text)
        }
    }

    /// a block that starts on this line and is not one of mato's own
    pub(super) fn parse_line_start(&mut self) -> Option<Tree> {
        let start = self.current_position;
        let line = self.line_at(start);
        let c = *line.as_bytes().first()?;
        let eol = start + line.len();
        if matches!(c, b'*' | b'-' | b'_') && is_rule(line) && !self.is_meta_data_block() {
            self.go_to(eol + 1);
            self.after_list = Some(self.current_position);
            return Some(self.written(Tree::Rule, start));
        }
        // up to three spaces before a heading or a rule do not count
        let spaces = line.len() - line.trim_start_matches(' ').len();
        if (1..=3).contains(&spaces) {
            if is_rule(&line[spaces..]) {
                self.go_to(eol + 1);
                self.after_list = Some(self.current_position);
                return Some(self.written(Tree::Rule, start));
            }
            if is_quote(&line[spaces..]) {
                return Some(self.parse_quotation());
            }
            if self.heading_at(start + spaces) {
                self.go_to(start + spaces);
                return Some(self.parse_heading());
            }
            if let Some(d) = definition(self.slice(start + spaces, self.para_end())) {
                return Some(self.parse_unseen(start + spaces + d.len));
            }
        }
        match c {
            b'>' if is_quote(line) => return Some(self.parse_quotation()),
            b'/' if self.depth == 1 && self.include_at(start) => {
                let t = self.parse_include(&line[2..]);
                self.parts = true;
                return Some(t);
            }
            b'~' if line.starts_with("~~~") => return Some(self.parse_tilde_fence()),
            b'[' => {
                if let Some(d) = definition(self.slice(start, self.para_end())) {
                    return Some(self.parse_unseen(start + d.len));
                }
            }
            b'<' if line.starts_with("<!--") => {
                let end = self.comment_end();
                if let Some(end) = end.filter(|&e| self.line_at(e).trim().is_empty()) {
                    return Some(self.parse_unseen(end));
                }
            }
            _ => {}
        }
        if let Some((a, _)) = Alert::of(line).filter(|_| self.after_blank()) {
            self.warn(format!("an alert is a quotation: '> [!{}]', and a '>' before every line of its text", a.name().to_uppercase()));
        }
        if let Some(m) = marker(line) {
            if self.opens_list(&m) {
                return Some(self.parse_list());
            }
        }
        // what the next line makes of this one
        let next = self.line_at((eol + 1).min(self.input_len));
        if !matches!(next.trim_start().bytes().next(), Some(b'|' | b':' | b'-' | b'=')) {
            return None;
        }
        if starts_table(line, next) {
            return Some(self.parse_table());
        }
        let level = underline(next)?;
        if !self.after_blank() || matches!(c, b'#' | b'%') || line.starts_with("    ") || line.starts_with("```") || marker(line).is_some() || self.is_meta_data_block_at(eol + 1) {
            return None;
        }
        let text = self.heading_text(line.trim(), self.current_line, 0);
        self.go_to(eol + 1 + next.len());
        let h = self.written(heading(text, level, ""), start);
        Some(if self.at_end() { h } else { h.cat(Tree::VSpace()) })
    }

    /// up to `end`: a comment, or a definition, which leaves nothing where
    /// it stands. The blank lines after one between paragraphs go with it.
    fn parse_unseen(&mut self, end: usize) -> Tree {
        let start = self.current_position;
        let alone = self.after_blank();
        self.go_to(end);
        if alone {
            while !self.at_end() && self.current_char == b'\n' {
                self.advance();
                if let Some(d) = definition(self.slice(self.current_position, self.para_end())) {
                    self.go_to(self.current_position + d.len);
                }
            }
        }
        self.written(empty(), start)
    }

    fn para_end(&self) -> usize {
        self.ahead.para_end(self.current_position, self.input_len)
    }

    fn parse_quotation(&mut self) -> Tree {
        let (start, line_no) = (self.current_position, self.current_line);
        let mut text = String::new();
        while !self.at_end() {
            let line = self.line_at(self.current_position);
            let quote = line.trim_start_matches(' ');
            if !is_quote(quote) || line.len() - quote.len() > 3 {
                break;
            }
            text.push_str(&without_space(&quote[1..], line.len() - quote.len() + 1, 1));
            text.push('\n');
            self.go_to(self.current_position + line.len() + 1);
        }
        let (first, below) = text.split_once('\n').unwrap_or((&text, ""));
        let (alert, body) = match Alert::of(first) {
            // (an alert with nothing in it is a quotation, as on GitHub)
            Some((a, "")) if below.trim().is_empty() => {
                let message = format!("nothing in the alert '[!{}]': every line of its text begins with '>', too", a.name().to_uppercase());
                self.diagnostics.push(Diagnostic { line: line_no, col: 1, message, file: None });
                (None, lit(first.trim()))
            }
            Some((a, "")) => (Some(a), self.sub(below.trim_end_matches('\n'), Part::Blocks, line_no + 1, 0, 2)),
            // its text may begin behind the name; GitHub wants it below
            Some((a, rest)) => {
                let col = first.trim_end().len() - rest.len();
                let text = &text[col..];
                (Some(a), self.sub(text.trim_end_matches('\n'), Part::Blocks, line_no, col, 2))
            }
            None => (None, self.sub(text.trim_end_matches('\n'), Part::Blocks, line_no, 0, 2)),
        };
        self.after_list = Some(self.current_position);
        self.written(Tree::BlockQuote(alert, Box::new(body)), start)
    }

    fn parse_tilde_fence(&mut self) -> Tree {
        let start = self.current_position;
        let first = self.line_at(start);
        let kind = first.trim_start_matches('~').trim();
        let open = fence(first).unwrap_or((b'~', 3));
        self.go_to(start + first.len() + 1);
        let body = self.current_position.min(self.input_len);
        let mut end = body;
        while !self.at_end() {
            let line = self.line_at(self.current_position);
            if closes_fence(line, open) {
                self.go_to(self.current_position + line.len());
                break;
            }
            self.go_to(self.current_position + line.len() + 1);
            end = self.current_position.min(self.input_len);
        }
        self.after_list = Some(self.current_position + 1);
        let kind = if kind.is_empty() { empty() } else { lit(kind) };
        let code = Tree::CodeBlock(Box::new(kind), Box::new(prelit(self.slice(body, end))));
        self.written(code, start)
    }

    fn parse_table(&mut self) -> Tree {
        let start = self.current_position;
        let mut align = Vec::new();
        let mut rows = Vec::new();
        let mut n = 0;
        // `||`: the cell before goes on; `^^`: the one above does
        let mut joins: Vec<Vec<u8>> = Vec::new();
        while !self.at_end() {
            let line = self.line_at(self.current_position);
            if line.trim().is_empty() || !line.contains('|') {
                break;
            }
            // (its caption, with a place: `: Prices|top`)
            if n > 1 && line.starts_with(": ") && crate::process::image_converter::caption_place(line).is_some() {
                break;
            }
            if n == 1 {
                align = delimiter(line).unwrap_or_default();
            } else {
                let mut row = Vec::new();
                joins.push(cells(line).iter().map(|(at, c)| match *c {
                    "" if line[..*at].ends_with('|') && line[*at..].starts_with('|') => b'|',
                    "^^" => b'^',
                    _ => b' ',
                }).collect());
                for (at, cell) in cells(line) {
                    let text = cell.replace("\\|", "|");
                    let col = line[..at].chars().count();
                    row.push(self.sub(&text, Part::Inline, self.current_line, col, 0));
                }
                rows.push(row);
            }
            n += 1;
            self.go_to(self.current_position + line.len() + 1);
        }
        for row in &mut rows {
            row.truncate(align.len());
            row.resize_with(align.len(), empty);
        }
        let spans = spans(&joins, align.len());
        for [r, c, high, wide] in &spans {
            for (i, row) in rows.iter_mut().enumerate().skip(*r).take(*high) {
                for (_, cell) in row.iter_mut().enumerate().skip(*c).take(*wide).filter(|(j, _)| (i, *j) != (*r, *c)) {
                    std::mem::replace(cell, empty()).dispose();
                }
            }
        }
        self.after_list = Some(self.current_position);
        self.written(Tree::Table(Box::new(Table { align, rows, spans })), start)
    }

    // ---- lists ----

    /// does a list start with this marker, or is it text? A line that
    /// happens to start with a number ("in\n2008. Then") goes on with its
    /// paragraph, unless it is the 1 of several.
    fn opens_list(&self, m: &Marker) -> bool {
        if m.indent > 3 || m.empty && !self.after_blank() && self.after_list != Some(self.current_position) {
            return false;
        }
        if !m.ordered() || self.after_blank() || self.after_list == Some(self.current_position) {
            return true;
        }
        m.ordered()
            && m.number == 1
            && self
                .slice(self.current_position, self.para_end())
                .split('\n')
                .skip(1)
                .filter_map(marker)
                .any(|o| o.kind == m.kind && o.number <= 2 && o.indent == m.indent)
    }

    /// the list whose first item starts on this line
    pub(super) fn parse_list(&mut self) -> Tree {
        let start = self.current_position;
        self.list_as_written = false;
        let list = self.parse_list_from(0, 0);
        self.after_list = Some(self.current_position);
        // `mato fmt` leaves a list with more than lines of text in it alone
        if std::mem::take(&mut self.list_as_written) { self.written(list, start) } else { list }
    }

    /// a list at a level; markers less than `base` in belong to one further out
    fn parse_list_from(&mut self, level: u8, base: usize) -> Tree {
        let Some(first) = marker(self.line_at(self.current_position)) else { return empty() };
        let mut items = empty();
        let mut last: Option<Marker> = None;
        while !self.at_end() {
            let pos = self.after_blank_lines(self.current_position);
            let blank = pos > self.current_position;
            let line = self.line_at(pos);
            let Some(m) = marker(line) else { break };
            if let Some(l) = last.filter(|l| m.indent >= if blank { l.len } else { l.indent + 2 } && level < 60) {
                if blank {
                    break;
                }
                items = items.cat(self.parse_list_from(level + 1, l.indent + 2));
                continue;
            }
            if m.indent < base || m.kind != first.kind || is_rule(line.trim_start()) {
                break;
            }
            if blank {
                // the items stand apart
                self.go_to(pos);
                items = items.cat(Tree::Paragraph());
                self.list_as_written = true;
            }
            items = items.cat(self.parse_item(&m, level));
            last = Some(m);
        }
        if last.is_none() {
            // a rule that got here: text
            let line = self.line_at(self.current_position);
            self.go_to(self.current_position + line.len());
            return lit(line);
        }
        let items = Box::new(items);
        if first.ordered() { Tree::OrderedList(items, level, first.number) } else { Tree::List(items, level) }
    }

    /// the first line from `pos` on that is not empty
    fn after_blank_lines(&self, mut pos: usize) -> usize {
        while pos < self.input_len {
            let line = self.line_at(pos);
            if !line.trim().is_empty() {
                return pos;
            }
            pos += line.len() + 1;
        }
        self.input_len
    }

    /// where the item that starts on this line ends, and whether it holds
    /// more than lines of text, code and lists: paragraphs, a quotation ...
    fn item_end(&mut self, m: &Marker) -> (usize, bool) {
        let start = self.current_position;
        let line = self.line_at(start);
        let text = line.get(m.text..).unwrap_or("");
        let mut more = starts_part(text) || marker(text).is_some_and(|m| m.follows_text());
        // a line of a paragraph may go on further left
        let mut in_text = !text.trim().is_empty() && !starts_part(text);
        let mut end = (start + line.len() + 1).min(self.input_len);
        if text.starts_with("```") {
            (end, in_text) = (self.fence_end(end), false);
        }
        let mut pos = end;
        while pos < self.input_len {
            let next = self.after_blank_lines(pos);
            let blank = next > pos;
            if next >= self.input_len {
                break;
            }
            let line = self.line_at(next);
            let text = line.trim_start();
            let indent = space(line, 0, usize::MAX).0;
            let list = marker(line).is_some();
            if blank || !in_text || starts_part(text) || text.starts_with("```") {
                // (an item without text ends at a blank line)
                let nested = list && !blank && indent >= m.indent + 2;
                if indent < m.len && !nested || blank && end == (start + self.line_at(start).len() + 1).min(self.input_len) && self.line_at(start).len() <= m.text {
                    break;
                }
            } else if list && indent < m.indent + 2 || starts_own(text) && indent < m.len {
                break;
            }
            // (below code a list may start with any number)
            more |= blank || starts_part(text) || !in_text && marker(line).is_some_and(|m| m.ordered());
            pos = (next + line.len() + 1).min(self.input_len);
            in_text = !starts_part(text) || is_quote(text);
            if text.starts_with("```") {
                (pos, in_text) = (self.fence_end(pos), false);
            }
            end = pos;
        }
        (end, more)
    }

    /// the end of the code whose fence is above `pos`; `pos` if it has none
    fn fence_end(&mut self, pos: usize) -> usize {
        if self.no_fence.is_some_and(|p| pos >= p) {
            return pos;
        }
        let above = memchr::memrchr(b'\n', &self.input[..pos.saturating_sub(1)]).map_or(0, |i| i + 1);
        let above = self.line_at(above);
        // (the first line of an item starts with its mark)
        let open = above.find("```").and_then(|i| fence(&above[i..])).unwrap_or((b'`', 3));
        let mut at = pos;
        while at < self.input_len {
            let line = self.line_at(at);
            at = (at + line.len() + 1).min(self.input_len);
            if closes_fence(line, open) {
                return at;
            }
        }
        self.no_fence = Some(pos);
        pos
    }

    fn parse_item(&mut self, m: &Marker, level: u8) -> Tree {
        let (end, more) = self.item_end(m);
        let line_no = self.current_line;
        let line = self.line_at(self.current_position);
        // (spaces are no text)
        self.go_to(self.current_position + if m.empty { line.len() } else { m.text });
        let mut item = empty();
        for (mark, done) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
            if self.starts(mark) {
                self.go_to(self.current_position + 4);
                item = Tree::Checkbox(done);
                break;
            }
        }
        if more {
            self.list_as_written = true;
            let mut text = String::new();
            for (i, line) in self.slice(self.current_position, end).split('\n').enumerate() {
                text.push_str(&if i == 0 { Cow::Borrowed(line) } else { without_space(line, 0, m.len) });
                text.push('\n');
            }
            let as_written = self.list_as_written;
            let body = self.sub(text.trim_end(), Part::Blocks, line_no, 0, m.len);
            self.list_as_written = as_written;
            self.go_to(end);
            return Tree::ListItem(Box::new(item.cat(body)), level);
        }
        let dedent = std::mem::replace(&mut self.dedent, m.len);
        let mut without_text = m.empty;
        loop {
            let text = self.parse_complete_until(b"\n");
            item = item.cat(text);
            let spaces = self.current_char == b'\n' && self.peek_back(1, b' ') && self.peek_back(2, b' ');
            let hard = std::mem::take(&mut self.hard_break) || spaces && !std::mem::take(&mut without_text);
            if !self.at_end() {
                self.consume(b'\n');
            }
            let line = self.line_at(self.current_position);
            if self.at_end() || self.current_position >= end || marker(line).is_some_and(|o| o.indent < m.indent + 2 || o.follows_text()) {
                break;
            }
            // the text under the marker's, however far in
            let skip = if m.ordered() { line.len() - line.trim_start().len() } else { space(line, 0, m.indent + 2).1 };
            self.go_to(self.current_position + skip);
            item = item.cat(if hard { Tree::HardBreak } else { lit("\n") });
        }
        self.dedent = dedent;
        Tree::ListItem(Box::new(item), level)
    }

    // ---- within a line ----

    /// where `mark` comes next in this paragraph, `offset` further on
    fn closer(&self, offset: usize, mark: &str) -> Option<usize> {
        let from = self.current_position + offset;
        let end = self.para_end();
        if from >= end {
            return None;
        }
        memchr::memmem::find(&self.input[from..end], mark.as_bytes()).map(|i| from + i).filter(|&i| i > from)
    }

    /// `mark`text`mark` starting here: where it ends
    fn delimited(&self, mark: &str) -> Option<usize> {
        let n = mark.len();
        let open = self.starts(mark) && self.byte(n).is_some_and(|c| !c.is_ascii_whitespace() && c != mark.as_bytes()[0]);
        if !open {
            return None;
        }
        self.closer(n, mark).filter(|&e| !self.input[e - 1].is_ascii_whitespace())
    }

    fn parse_delimited(&mut self, mark: &str, wrap: fn(Box<Tree>) -> Tree, link: bool) -> Option<Tree> {
        let end = self.delimited(mark)?;
        let n = mark.len();
        let text = self.slice(self.current_position + n, end);
        let part = if link { Part::LinkText } else { Part::Inline };
        let body = self.sub(text, part, self.current_line, self.current_col + n, 0);
        self.go_to(end + n);
        Some(wrap(Box::new(body)))
    }

    /// `n` marks around the text up to `end`
    pub(super) fn parse_pair(&mut self, n: usize, end: usize, link: bool) -> Tree {
        let start = self.current_position;
        let text = self.slice(start + n, end);
        let part = if link || self.part == Part::LinkText { Part::LinkText } else { Part::Inline };
        let body = Box::new(self.sub(text, part, self.current_line, self.current_col + n, 0));
        self.go_to(end + n);
        if n == 2 {
            return Tree::Bold(body);
        }
        // `_` is text within a word
        let letter = |c: Option<&u8>| c.is_some_and(|c| c.is_ascii_alphanumeric() || *c >= 0x80);
        let in_word = letter(start.checked_sub(1).and_then(|i| self.input.get(i))) || letter(self.input.get(end + n));
        if in_word { self.written(Tree::Italic(body), start) } else { Tree::Italic(body) }
    }

    /// a backslash that takes the meaning of the mark after it. The other
    /// characters are for [`escapes`].
    fn escapes_mark(&self) -> bool {
        match self.byte(1) {
            Some(b'[') => self.named_sign().is_none(),
            // (`\&` alone is a mark for hyphenation)
            Some(b'&') => entity(self.slice(self.current_position + 1, self.input_len)).is_some(),
            Some(b'*' | b'_' | b'#' | b'"' | b'^' | b'>' | b'`' | b'!' | b'<' | b'|' | b'@' | b'$') => true,
            _ => false,
        }
    }

    /// `\\[bu]`, a sign or a glyph by its name: where it ends
    fn named_sign(&self) -> Option<usize> {
        let from = self.current_position + 2;
        let rest = self.input.get(from..self.input_len.min(from + 32))?;
        let end = rest.iter().position(|c| *c == b']')?;
        let name = std::str::from_utf8(&rest[..end]).ok()?;
        (escapes::char_of(name).is_some() || escapes::oldstyle(name).is_some() || name.ends_with(".sc")).then_some(from + end + 1)
    }

    /// a backslash at the end of a line, with more text below
    fn breaks_line(&self) -> bool {
        self.byte(1) == Some(b'\n') && self.byte(2).is_some_and(|c| c != b'\n')
    }

    /// does this `\`, `<` or `~` mean something here? (Running text stops
    /// at one that does.)
    pub(super) fn is_mark(&self) -> bool {
        match self.current_char {
            b'\\' => matches!(self.byte(1), Some(b'{' | b'[')) || self.escapes_mark() || self.breaks_line(),
            b'<' => self.byte(1) == Some(b'(') || self.angle().is_some(),
            b'~' => self.delimited("~~").is_some(),
            b'$' => self.math_at(self.current_position).is_some(),
            b'\'' => self.ahead.single_quote(self.text, self.current_position).is_some(),
            _ => true,
        }
    }

    /// the formula that starts at `from`, where a `$` is
    pub(super) fn math_at(&self, from: usize) -> Option<emphasis::Formula> {
        let one = usize::from(self.input.get(from + 1) == Some(&b'$'));
        // (looked for once, however many `$` there are)
        if from < self.no_math[one].get() {
            return None;
        }
        let end = self.ahead.para_end(from, self.input_len);
        let found = emphasis::math(&self.input[..end], from);
        if let Err(true) = found {
            self.no_math[one].set(end);
        }
        found.ok()
    }

    fn parse_math(&mut self, break_chars: &[u8]) -> Option<Tree> {
        let start = self.current_position;
        let m = self.math_at(start)?;
        // (within a line that is read by itself)
        if break_chars.contains(&b'\n') && self.slice(start, m.end).contains('\n') {
            return None;
        }
        let tex = self.slice(m.tex.start, m.tex.end).trim().to_string();
        let read = crate::math::parse(&tex, &mut self.defs.macros.borrow_mut());
        for w in read.warnings {
            self.warn(format!("formula: {w}"));
        }
        if read.unseen {
            // definitions leave nothing where they stand
            let alone = self.line_at(m.end).trim().is_empty() && self.slice(0, start).bytes().next_back().is_none_or(|c| c == b'\n');
            return Some(if alone {
                self.parse_unseen(m.end)
            } else {
                self.go_to(m.end);
                self.written(empty(), start)
            });
        }
        let mut name = String::new();
        let mut end = m.end;
        if m.display {
            // $$ … $$/name/
            let rest = self.line_at(m.end);
            let named = rest.strip_prefix('/').and_then(|r| r.split_once('/')).map(|(n, _)| n).filter(|n| !n.is_empty() && !n.contains(char::is_whitespace));
            if let Some(n) = named {
                name = n.to_string();
                end += n.len() + 2;
            }
        }
        let mut labels = read.labels;
        if !m.display && !labels.is_empty() {
            labels.clear();
            self.warn("formula: only one on a line of its own, `$$ … $$`, has a number");
        }
        if !name.is_empty() {
            let none = labels.is_empty();
            match labels.iter_mut().find(|l| l.row.is_none()) {
                Some(l) if l.name.is_empty() => l.name.clone_from(&name),
                Some(_) => self.warn("formula: it has a `\\label` and a name behind it: one is enough"),
                None if none => labels.push(crate::math::Label { name: name.clone(), ..Default::default() }),
                None => self.warn("formula: its lines have numbers, so it has none itself"),
            }
        }
        self.go_to(end);
        Some(self.written(Tree::Math(Box::new(crate::syntax::Math { tex, display: m.display, name, labels, node: std::rc::Rc::new(read.node) })), start))
    }

    /// where a comment that starts here ends (asked for each of a hundred
    /// thousand unclosed ones, so not searched for in vain)
    fn comment_end(&self) -> Option<usize> {
        let from = self.current_position;
        self.ahead.comment_end.filter(|&e| e >= from)?;
        memchr::memmem::find(&self.input[from..], b"-->").map(|i| from + i + 3)
    }

    /// `<…>`: where it ends, and what it is
    fn angle(&self) -> Option<(usize, Tree)> {
        let from = self.current_position;
        if self.starts("<!--") {
            return Some((self.comment_end()?, empty()));
        }
        let rest = &self.input[from + 1..self.para_end().max(from + 1)];
        let end = rest.iter().take(2000).position(|c| matches!(c, b'>' | b'<' | b'\n'))?;
        if rest[end] != b'>' {
            return None;
        }
        let s = std::str::from_utf8(&rest[..end]).ok()?;
        let end = from + end + 2;
        if matches!(s, "br" | "br/" | "br /") {
            return Some((end, Tree::HardBreak));
        }
        if s.contains(char::is_whitespace) {
            return None;
        }
        let scheme = s.split_once(':').is_some_and(|(a, b)| (2..=32).contains(&a.len()) && a.as_bytes()[0].is_ascii_alphabetic() && a.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-')) && !b.is_empty());
        let mail = s.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !s.contains('\\'));
        let url = if scheme {
            s.to_string()
        } else if mail {
            format!("mailto:{s}")
        } else {
            return None;
        };
        Some((end, hyperref(address(s), address(&url))))
    }

    /// a bare `https://…` at `pos`: where it ends
    fn url_end(&self, pos: usize) -> Option<usize> {
        // no address is longer than browsers take
        const LONGEST: usize = 2000;
        let rest = &self.input[pos..self.input_len.min(pos + LONGEST)];
        let scheme = ["https://", "http://"].into_iter().find(|s| rest.starts_with(s.as_bytes()))?.len();
        if pos > 0 && self.input[pos - 1].is_ascii_alphanumeric() {
            return None;
        }
        let n = rest.iter().position(|c| c.is_ascii_whitespace() || matches!(c, b'<' | b'>' | b'"' | b'`' | b']' | b'|' | b'\\' | b'{' | b'}'));
        let mut n = match n {
            Some(n) => n,
            None if rest.len() == LONGEST => return None,
            None => rest.len(),
        };
        // punctuation after it is the sentence's
        let count = |c: u8| rest[..n].iter().filter(|b| **b == c).count();
        let (opened, mut closed) = (count(b'('), count(b')'));
        while n > scheme {
            match rest[n - 1] {
                b'.' | b',' | b':' | b';' | b'!' | b'?' | b'\'' | b'*' | b'_' | b'~' => n -= 1,
                b')' if closed > opened => {
                    n -= 1;
                    closed -= 1;
                }
                _ => break,
            }
        }
        (n > scheme).then_some(pos + n)
    }

    /// `@key` at `pos`, and a `[p. 3]` after it: where it ends
    fn citation_end(&self, pos: usize) -> Option<usize> {
        let within = |c: u8| c.is_ascii_alphanumeric() || c >= 0x80 || matches!(c, b'.' | b'_' | b'/' | b'+' | b'@' | b'\\');
        if self.input.get(pos) != Some(&b'@') || pos.checked_sub(1).is_some_and(|i| within(self.input[i])) {
            return None;
        }
        // (a key is not as long as a text without spaces may be)
        let rest = &self.input[pos + 1..self.input_len.min(pos + 1 + 200)];
        let n = rest.iter().position(|c| c.is_ascii_whitespace() || matches!(c, b']' | b'[' | b')' | b',' | b';')).unwrap_or(rest.len());
        let word = std::str::from_utf8(&rest[..n]).ok()?;
        let end = pos + 1 + bibliography::key_len(word)?;
        // the place in the work
        if self.input.get(end) == Some(&b' ') && self.input.get(end + 1) == Some(&b'[') {
            let rest = &self.input[end + 2..self.input_len.min(end + 2 + 200)];
            let n = rest.iter().position(|c| matches!(c, b'[' | b']' | b'\n'));
            if let Some(n) = n.filter(|&n| n > 0 && rest[n] == b']') {
                let after = self.input.get(end + 3 + n);
                let inner = self.slice(end + 2, end + 2 + n);
                if !matches!(after, Some(b'(' | b'[' | b':')) && !inner.contains('@') && !inner.starts_with('^') && !self.defs.links.contains_key(&key(inner)) {
                    return Some(end + 3 + n);
                }
            }
        }
        Some(end)
    }

    /// `[@key, p. 3; see @other]`
    fn parse_citation(&mut self) -> Option<Tree> {
        let start = self.current_position;
        if !self.closes_from(1, b']') {
            return None;
        }
        let close = self.closer(1, "]")?;
        let inner = self.slice(start + 1, close);
        let link = matches!(self.input.get(close + 1), Some(b'(' | b'['));
        if link || inner.contains('[') || !bibliography::is_citation(inner) || self.defs.links.contains_key(&key(inner)) {
            return None;
        }
        Some(self.citation(start, close + 1))
    }

    /// the citation from `start` to `end`, with what it is as mere text
    fn citation(&mut self, start: usize, end: usize) -> Tree {
        let raw = self.slice(start, end);
        // its own marks are not to be read again
        let (sign, rest) = raw.split_at(1);
        let outer = std::mem::replace(&mut self.part, Part::Inline);
        let rest = self.sub(rest, Part::LinkText, self.current_line, self.current_col + 1, 0);
        self.part = outer;
        self.go_to(end);
        self.written(Tree::Cite(Box::new(lit(sign).cat(rest)), raw.to_string()), start)
    }

    /// `#(term)`, `#(text = term > below it)` or `#(= term)`, which shows
    /// nothing and can follow a word
    fn parse_index_mark(&mut self) -> Option<Tree> {
        let start = self.current_position;
        let hidden = self.slice(start + 2, self.input_len).trim_start().starts_with('=');
        // `C#(x)`
        let in_word = self.slice(0, start).chars().next_back().is_some_and(char::is_alphanumeric);
        if in_word && !hidden || !self.guard_quoted(2, b')', "index mark '#('") {
            return None;
        }
        let end = self.balanced_close(2)?;
        let inner = self.slice(start + 2, end);
        let alone = |i: &usize| (inner[..*i].is_empty() || inner[..*i].ends_with(char::is_whitespace)) && (inner[i + 1..].is_empty() || inner[i + 1..].starts_with(char::is_whitespace));
        let (shown, term) = match inner.match_indices('=').map(|(i, _)| i).find(alone) {
            Some(i) => (inner[..i].trim(), inner[i + 1..].trim()),
            None => (inner.trim(), ""),
        };
        if shown.is_empty() && term.is_empty() {
            return None;
        }
        let (line, col) = (self.current_line, self.current_col + 1);
        let shown = self.sub(shown, Part::LinkText, line, col, 0);
        let levels = term.split(" > ").map(str::trim).filter(|l| !l.is_empty()).map(|l| self.sub(l, Part::LinkText, line, col, 0)).collect();
        self.go_to(end + 1);
        Some(self.written(Tree::IndexMark(Box::new(shown), levels), start))
    }

    /// whether running text from `start` ends here, before a bare address
    /// or a citation
    pub(super) fn at_url(&self, start: usize) -> bool {
        let at = self.current_position;
        match self.current_char {
            b'@' | b'h' if at <= start || self.part == Part::LinkText || self.in_link => false,
            b'@' => self.citation_end(at).is_some(),
            b'h' => self.url_end(at).is_some(),
            _ => false,
        }
    }

    /// running text from `start` to here stops before a bare address or a
    /// citation
    pub(super) fn stop_before_url(&mut self, start: usize) {
        if self.part == Part::LinkText || self.in_link {
            return;
        }
        let mut end = self.current_position.min(self.input_len);
        let mut from = start + 1;
        while let Some(i) = self.input.get(from..end).and_then(|t| memchr::memchr(b'@', t)) {
            let at = from + i;
            if self.citation_end(at).is_some() {
                self.current_col -= self.slice(at, end).chars().count();
                self.current_position = at;
                self.current_char = b'@';
                end = at;
                break;
            }
            from = at + 1;
        }
        let mut from = start + 1;
        while from < end {
            let Some(i) = memchr::memmem::find(&self.input[from..end], b"http") else { return };
            let at = from + i;
            if self.url_end(at).is_some() {
                // (there is no line end in running text)
                self.current_col -= self.slice(at, end).chars().count();
                self.current_position = at;
                self.current_char = b'h';
                return;
            }
            from = at + 4;
        }
    }

    /// `[^note]`, `[text][name]`, `[name]`, where the name is defined
    fn parse_reference(&mut self) -> Option<Tree> {
        let start = self.current_position;
        let end = if self.byte(1) == Some(b'^') { self.closer(1, "]") } else { self.bracket_end() }?;
        let text = self.slice(start + 1, end);
        if let Some(name) = text.strip_prefix('^') {
            if self.in_note || name.is_empty() {
                return None;
            }
            let defs = self.defs.clone();
            let Some((body, line)) = defs.notes.get(&key(name)) else {
                self.warn(format!("no note '[^{name}]:', taken as text"));
                return None;
            };
            let body = self.sub(body, Part::Note, *line, 0, 0);
            self.go_to(end + 1);
            return Some(self.written(footnote(body), start));
        }
        if self.defs.links.is_empty() {
            return None;
        }
        if self.holds_link(text) || self.input.get(end + 1) == Some(&b'(') {
            return None;
        }
        let (target, after) = self.defined(text, end)?;
        let url = target.tree();
        let text = self.sub(text, Part::LinkText, self.current_line, self.current_col + 1, 0);
        self.go_to(after);
        Some(self.written(hyperref(text, url), start))
    }

    /// `[text][name]`, `[name][]` or `[name]`, whose text ends at `end`: what
    /// is defined by that name, and where it all ends
    pub(super) fn defined(&self, text: &str, end: usize) -> Option<(Target, usize)> {
        if self.defs.links.is_empty() {
            return None;
        }
        let (name, after) = if self.input.get(end + 1) == Some(&b'[') {
            let close = memchr::memchr(b']', &self.input[end + 2..self.para_end().max(end + 2)])? + end + 2;
            let name = self.slice(end + 2, close);
            (if name.trim().is_empty() { text } else { name }, close + 1)
        } else {
            (text, end + 1)
        };
        Some((self.defs.links.get(&key(name))?.clone(), after))
    }

    /// a mark within a line that mato's own do not cover; `link`: this is
    /// the text of a link, which holds no other
    pub(super) fn parse_inline(&mut self, break_chars: &[u8], link: bool) -> Option<Tree> {
        let start = self.current_position;
        let link = link || self.part == Part::LinkText;
        match self.current_char {
            b'\\' if self.breaks_line() => {
                self.advance();
                if break_chars.contains(&b'\n') {
                    // the list item goes on after the line end
                    self.hard_break = true;
                    return Some(empty());
                }
                self.advance();
                Some(Tree::HardBreak)
            }
            b'\\' if self.byte(1) == Some(b'[') && self.named_sign().is_some() => {
                self.go_to(self.named_sign()?);
                Some(lit(self.slice(start, self.current_position)))
            }
            b'\\' if self.escapes_mark() => {
                self.advance();
                let c = self.current_char as char;
                self.advance();
                Some(self.written(Tree::EscapeLit(c.to_string()), start))
            }
            b'\n' if !self.line_start() && self.peek_back(1, b' ') && self.peek_back(2, b' ') && self.byte(1).is_some_and(|c| c != b'\n') => {
                self.advance();
                Some(Tree::HardBreak)
            }
            b'~' => self.parse_delimited("~~", Tree::Strike, link),
            b'$' => self.parse_math(break_chars),
            b'\'' => {
                let opens = self.ahead.single_quote(self.text, start)?;
                self.advance();
                Some(Tree::SingleQuote(opens))
            }
            b'&' => {
                let (c, n) = entity(self.slice(start, self.input_len))?;
                self.go_to(start + n);
                Some(self.written(Tree::EscapeLit(c), start))
            }
            b'#' if self.byte(1) == Some(b'(') => self.parse_index_mark(),
            // a note in the left margin
            b'<' if self.byte(1) == Some(b'(') => {
                if link || !self.guard_quoted(2, b')', "margin note '<('") {
                    return None;
                }
                self.advance();
                Some(Tree::LeftSidenote(Box::new(self.parse_quoted(b')'))))
            }
            b'<' => {
                let (end, t) = self.angle()?;
                if link && matches!(t, Tree::HyperRef(..)) {
                    return None;
                }
                self.go_to(end);
                Some(self.written(t, start))
            }
            b'h' if !link => {
                let end = self.url_end(start)?;
                let url = self.slice(start, end);
                self.go_to(end);
                Some(self.written(hyperref(address(url), address(url)), start))
            }
            b'@' if !link => {
                let end = self.citation_end(start)?;
                Some(self.citation(start, end))
            }
            b'[' if !link => self.parse_citation().or_else(|| self.parse_reference()),
            _ => None,
        }
    }
}

/// where the formula ends that starts with the `$` at `at`
#[must_use]
pub fn math_end(text: &str, at: usize) -> Option<usize> {
    emphasis::math(text.as_bytes(), at).ok().map(|m| m.end)
}

#[cfg(test)]
mod tests {
    use crate::parser::Parser;
    use crate::render::markdown;
    use crate::Render;

    /// the tree without the sources and the Cats
    fn ast(s: &str) -> String {
        let (t, d) = Parser::parse_with_diagnostics(s);
        assert!(d.is_empty(), "{s:?}: {d:?}");
        let t = format!("{:?}", t.resolve());
        t.strip_prefix("Document(").and_then(|t| t.strip_suffix(')')).unwrap().replace("Literal", "L")
    }
    fn has(s: &str, parts: &[&str]) {
        let t = ast(s);
        for p in parts {
            assert!(t.contains(p), "{s:?}: no {p} in\n{t}");
        }
    }
    fn hasnt(s: &str, part: &str) {
        let t = format!("{:?}", Parser::parse(s));
        assert!(!t.contains(part), "{s:?}: {part} in\n{t}");
    }

    #[test]
    fn cells_over_several() {
        let of = |rows: &[&str]| super::spans(&rows.iter().map(|r| r.bytes().collect()).collect::<Vec<_>>(), rows[0].len());
        assert_eq!(of(&["  ", "  "]), Vec::<[usize; 4]>::new());
        assert_eq!(of(&[" | ", "^  ", "^  ", "^|^"]), [[0, 0, 1, 2], [1, 0, 3, 1], [2, 2, 2, 1]]);
        assert_eq!(of(&["   ", " | ", "^| ", "^^^"]), [[1, 0, 3, 2], [2, 2, 2, 1]]);
        // what is not a whole rectangle stays by itself
        assert_eq!(of(&["   ", " | ", "^  ", "|  "]), [[1, 0, 1, 2]]);
        has("| a | b |\n|--|--|\n| c ||\n| d | |\n| ^^ | \\|\\| |", &["spans: [[1, 0, 1, 2], [2, 0, 2, 1]]", "L(\"||\")"]);
    }

    #[test]
    fn formulas() {
        has("Let $x_1*y*z_2$ be.", &["Math { tex: \"x_1*y*z_2\", display: false"]);
        has("*a $b*c$ d*", &["Italic(", "tex: \"b*c\""]);
        has("[a $x]$ b](#c)\n\n# c", &["tex: \"x]\"", "DocRef"]);
        has("$$\na\n= b\n$$/eq/", &["tex: \"a\\n= b\", display: true, name: \"eq\""]);
        has("# A $x$\n", &["Heading(Cat(L(\"A \"), Math("]);
        // money, code, a sign by itself, one that is escaped, over an empty line
        for none in ["It costs $5 and $6.", "a $ b $ c", "`$a$`", r"\$a\$", "$a\n\nb$", "$$", "$$$$", "$$ $$", "US$ and A$", "$HOME and $PATH"] {
            hasnt(none, "Math");
        }
        // (quick, however many there are)
        for s in ["$a ", "$$a ", "*$a", "[$"] {
            let _ = Parser::parse(&s.repeat(20_000));
        }
        let (_, d) = Parser::parse_with_diagnostics("A $\\foo$.");
        assert_eq!(d.len(), 1, "{d:?}");
        // a formula among its words
        has(r"$\text{if $x$} y$ z", &[r#"tex: "\\text{if $x$} y""#]);
        assert!(format!("{:?}", Parser::parse(r"$\text{a$ b")).contains(r#"tex: "\\text{a""#));
        // a command holds from where it is defined on, in lists too
        let (_, d) = Parser::parse_with_diagnostics("$\\R$\n\n$$\\newcommand{\\R}{x}$$\n\n$\\R$\n\n- $\\R$\n\n> $\\R$\n");
        assert_eq!(d.iter().map(|d| d.line).collect::<Vec<_>>(), [1], "{d:?}");
        hasnt("a\n\n$$\\def\\R{x}$$\n\nb", "Math");
        let (_, d) = Parser::parse_with_diagnostics("$a \\label{x}$ $$a \\label{x}$$/y/ $$\\begin{align} a \\label{x} \\end{align}$$/y/");
        assert_eq!(d.len(), 3, "{d:?}");
    }

    #[test]
    fn code_as_in_commonmark() {
        // a fence closes with as many marks as it has, on a line of their own
        has("````\n```\na\n```\n````\nb", &["PreformattedL(\"```\\na\\n```\\n\")", "L(\"b\")"]);
        has("~~~~\n~~~\n~~~~~\nb", &["PreformattedL(\"~~~\\n\")", "L(\"b\")"]);
        has("```\na ```\n```\nb", &["PreformattedL(\"a ```\\n\")", "L(\"b\")"]);
        has("  ```\n  a\n    b\n  ```", &["PreformattedL(\"a\\n  b\\n\")"]);
        // backticks behind it: code in a line
        has("```a``` b", &["InlineCode(L(\"a\"))", "L(\" b\")"]);
        has("` `` ` `a``b`", &["InlineCode(L(\"``\"))", "InlineCode(L(\"a``b\"))"]);
        for md in ["````\n```\na\n```\n````", "- a\n  ````\n  ```\n   x\n  ````", "`` a ` ``", "```a``` b"] {
            let mut r = markdown::Renderer::with_width(80);
            assert_eq!(r.render(Parser::parse(md)), md);
        }
    }

    #[test]
    fn tabs_in_lists_are_columns() {
        assert_eq!(super::space("\t x", 0, 9), (5, 2));
        assert_eq!(super::space("\tx", 1, 9), (3, 1));
        assert_eq!(super::without_space("\t\tx", 0, 2), "      x");
        for (tabs, spaces) in [
            ("- a\n\t- b\n\t\t- c\n- d", "- a\n    - b\n        - c\n- d"),
            ("-\ta\n-\tb\n\tgoes on", "-   a\n-   b\n    goes on"),
            ("1.\ta\n\t1.\tb\n2.\tc", "1.  a\n    1.  b\n2.  c"),
            ("- a\n\n\tb", "- a\n\n    b"),
            (" - a\n   - b\n\t - c", " - a\n   - b\n     - c"),
            ("- a\n\n\t> b", "- a\n\n    > b"),
            ("-\t[x] a", "- [x] a"),
            (">\t- a\n>\t- b", ">   - a\n>   - b"),
            ("- a\n\t```\n\tx\n\t\ty\n\t```", "- a\n    ```\n    x\n        y\n    ```"),
        ] {
            let config = crate::config::Config::default();
            let page = |md| crate::render::html::new(&config).render(Parser::parse(md)).replace('\t', "    ");
            let (tabs, spaces) = (page(tabs), page(spaces));
            // (space at the start of a line shows only in code)
            let shown = |p: &str| if p.contains("<pre>") { p.replace("  <pre>", "<pre>") } else { p.lines().map(str::trim_start).collect::<Vec<_>>().join("\n") };
            let article = |p: &str| shown(p.split_once("<article>").unwrap().1);
            assert_eq!(article(&tabs), article(&spaces));
        }
        // a list below text, further in, with a paragraph after it
        has("- a\n    - b\n        - c\n\n    more", &["ListItem(Cat(Empty, L(\"b\"))", "ListItem(Cat(Empty, L(\"c\"))"]);
        // a tab in the text stays
        has("- a\tb", &["a\\tb"]);
    }

    #[test]
    fn images_as_in_commonmark() {
        has("![a *b*][X]\n\n[x]: b.png \"T\"", &["Image(Cat(L(\"a \"), Italic(L(\"b\"))), Titled(L(\"b.png\"), \"T\")"]);
        has("![x]\n\n[x]: b.png", &["Image(L(\"x\"), L(\"b.png\")"]);
        has("![x|20x10][]\n\n[x|20x10]: b.png", &["Image(L(\"x\"), L(\"b.png\"), ImageSizeSpec(L(\"20\"), L(\"10\")))"]);
        has("![a [b]](my file.png)", &["Image(", "L(\"my file.png\")"]);
        has("![a](b(c).png)", &["L(\"b(c).png\")"]);
        for md in ["![a](b.png)", "![a|20x10](b.png)", "![a](b.png \"T\")", "![x][y]\n\n[y]: b.png"] {
            let mut r = markdown::Renderer::with_width(80);
            assert_eq!(r.render(Parser::parse(md)).trim_end(), md);
        }
    }

    #[test]
    fn marks_and_links() {
        hasnt("*[a*](/u)", "Italic");
        hasnt("**a<https://a.b/?q=**>", "Bold");
        has("*a [b*c](/u_d) e*", &["Italic("]);
        has("x\n\n  ---\n\n  > q\n  > r", &["Rule", "BlockQuote("]);
        has("<made-up+x://a,b>", &["HyperRef("]);
    }

    #[test]
    fn brackets_and_headings_as_in_commonmark() {
        // the `]` in code is none: nothing is added, and the text goes on
        let (t, d) = Parser::parse_with_diagnostics("[a`](/u)`\n\n# b\n");
        assert_eq!(d.len(), 1, "{d:?}");
        let t = format!("{t:?}");
        assert!(t.contains("Heading(") && !t.contains("Literal(\"]\")"), "{t}");
        has("[a](\\(b\\))", &["HyperRef(L(\"a\"), L(\"(b)\"))"]);
        has("[a](</my file>)", &["HyperRef(L(\"a\"), L(\"/my file\"))"]);
        has("[a](/u (title))", &["HyperRef(L(\"a\"), Titled(L(\"/u\"), \"title\"))"]);
        has("[a](<b)c> 't &amp; u')", &["Titled(L(\"b)c\"), \"t & u\")"]);
        has("[a [b]](/u)", &["HyperRef(", "L(\"/u\")"]);
        // the inner of two is the link
        has("[a [b](/u)](/v)", &["HyperRef(L(\"b\"), L(\"/u\"))"]);
        // a definition may take several lines, and leaves the next one alone
        has("[a b]\n\n[A\nb]:\n/u\n'T'\nend", &["Titled(L(\"/u\"), \"T\")", "L(\"end\")"]);
        has("&HilbertSpace; &#0; &nope; \\&ouml;", &["EscapeLit(\"ℋ\")", "nope; ", "EscapeLit(\"&\")"]);
        has("a\n-", &["Heading(L(\"a\"), 1"]);
        for md in ["[a](/u (title))", "[a [b]](/u)", "[a](</my file>)", "&HilbertSpace;"] {
            let mut r = markdown::Renderer::with_width(80);
            assert_eq!(r.render(Parser::parse(md)), md);
        }
        has("## a ##", &["Heading(L(\"a\"), 1"]);
        has("# C#", &["Heading(L(\"C#\"), 0"]);
        has("x\n\n   # a", &["Heading(L(\"a\"), 0"]);
    }

    #[test]
    fn numbered_lists() {
        has("1. a\n2. b\n", &["OrderedList(", "ListItem(Cat(Empty, L(\"a\")), 0)", "0, 1)"]);
        has("x\n\n3) a\n", &["OrderedList(", "0, 3)"]);
        // blank lines between: one list
        assert_eq!(ast("1. a\n\n1. b\n").matches("OrderedList").count(), 1);
        // in a paragraph only the 1 of several
        has("x\n1. a\n2. b", &["OrderedList("]);
        hasnt("born in\n2008. Then", "OrderedList");
        hasnt("on the\n1. of May", "OrderedList");
        // one kind in the other
        has("1. a\n   - b\n     1. c\n2. d", &["OrderedList(", "List(", "ListItem(Cat(Empty, L(\"c\")), 2)"]);
        has("- a\n    - far in", &["ListItem(Cat(Empty, L(\"far in\")), 1)"]);
        has("- [ ] a\n- [x] b", &["Checkbox(false)", "Checkbox(true)"]);
        has("- a\n+ b", &["List("]);
    }

    #[test]
    fn lists_as_on_github() {
        let config = crate::config::Config::default();
        let page = |md: &str| {
            let mut r: Box<dyn Render + '_> = Box::new(crate::render::html::new(&config));
            let html = crate::transform(&mut r, &mut crate::process::code_block::CodeBlockProcessor {}, &config, md);
            let html = html.split("<article>").nth(1).unwrap().split("</article>").next().unwrap().replace('\n', " ");
            html.replace("</p> <p>", "</p><p>").replace("<p></p>", "").trim().trim_start_matches("<p>").trim_end_matches("</p>").trim().to_string()
        };
        for (md, html) in [
            // two paragraphs in an item
            ("- a\n\n  b\n- c", "<ul><li><p>a</p><p>b</p></li><li><p>c</p></li></ul>"),
            // a blank line between items: one list
            ("- a\n\n- b\n\n\n- c", "<ul><li><p>a</p></li><li><p>b</p></li><li><p>c</p></li></ul>"),
            ("1. a\n\n2. b", "<ol><li><p>a</p></li><li><p>b</p></li></ol>"),
            // a list below an item is in it
            ("- a\n  - b\n- c", "<ul><li>a<ul><li>b</li></ul></li><li>c</li></ul>"),
            ("- a\n - b\n  - c", "<ul><li>a</li><li>b</li><li>c</li></ul>"),
            // the item's paragraph goes on without an indent
            ("- a\nb", "<ul><li>a b</li></ul>"),
            ("- in\n  2008. Then", "<ul><li>in 2008. Then</li></ul>"),
            ("- 5. May", "<ul><li>5. May</li></ul>"),
            ("- a\n-\n- b", "<ul><li>a</li><li></li><li>b</li></ul>"),
            // another mark, another list
            ("- a\n+ b", "<ul><li>a</li></ul><ul><li>b</li></ul>"),
        ] {
            assert_eq!(page(md), html, "{md:?}");
        }
        assert!(page("- a\n\n  > q\n\n  ```\n  x\n    y\n  ```\n- c").contains("<blockquote><p>q</p></blockquote>"));
        assert!(page("- a\n\n  ```\n  x\n    y\n  ```").contains("<code>x   y </code>"));
        assert!(!page("- a\n\nb").contains("b</li>"));
        // mato's own marks end an item
        for own in ["%Once", "<(n) x", "# h", "> q"] {
            assert!(page(&format!("- a\n{own}")).contains("<li>a</li></ul>"), "{own}");
        }
        // and `mato fmt` leaves them as they are
        for s in ["- a\n\n  b\n- c\n\nx", "- a\n\n- b\n\nx", "1. a\n\n   - b\n\n     c\n\nx"] {
            assert_eq!(markdown::Renderer::new().render(Parser::parse(s)), s);
        }
    }

    #[test]
    fn a_list_below_another_block_starts_with_any_number() {
        for above in ["```\na\n```", "~~~\na\n~~~", "***", "> a", "|a|\n|-|\n|b|"] {
            has(&format!("{above}\n6. b\n7. c"), &["OrderedList(", ", 0, 6)"]);
        }
        has("- a\n  ```\n  b\n  ```\n  5. c\n  6. d", &["OrderedList(", ", 0, 5)"]);
        hasnt("a\n6. b", "OrderedList");
        // no line break after the mark's own line
        hasnt("-   \n  a", "HardBreak");
    }

    #[test]
    fn a_line_with_nothing_but_spaces_is_empty() {
        for (with, without) in [("a\n  \nb", "a\n\nb"), ("- a\n\t\n- b", "- a\n\n- b"), ("  \na\n ", "\na\n")] {
            assert_eq!(ast(with), ast(without), "{with:?}");
        }
        // (a line break it is not)
        has("a  \nb", &["HardBreak"]);
        // in code it is as it was typed
        has("```\na\n  \nb\n```\n \nc", &["PreformattedL(\"a\\n  \\nb\\n\")"]);
        has("1. ```\n   a\n     \n \n   ```", &["PreformattedL(\"a\\n  \\n\\n\")"]);
        // and behind code without an end there are paragraphs still
        for (with, without) in [("- ```\n  a\n \nb\n \nc\n```", "- ```\n  a\n\nb\n\nc\n```"), ("```\na\n \nb", "```\na\n\nb")] {
            assert_eq!(ast(with), ast(without), "{with:?}");
        }
        for s in ["```\na\n  \nb\n```", "1. ```\n   a\n     \n   b\n   ```\n\nc"] {
            assert_eq!(markdown::Renderer::new().render(Parser::parse(s)), s);
        }
    }

    #[test]
    fn code_in_a_list() {
        has("1. a\n   ```\n   x\n     y\n   ```\n2. b", &["PreformattedL(\"x\\n  y\\n\")", "L(\"b\")"]);
    }

    #[test]
    fn quotations() {
        has("> a\n> b\n>\n> - c\n\nd", &["BlockQuote(", "Paragraph", "List("]);
        has("> a\n> > b", &["BlockQuote(None, Cat(Cat(L(\"a\"), LineBreak), BlockQuote(None, L(\"b\"))))"]);
        has("> [!note] \n> b", &["BlockQuote(Some(Note), L(\"b\"))"]);
        for s in ["> [!NOTE](a) b", "> [!NOTE]a", "> [!NEWS] a", "> [!NEWS]\n> b", "> a\n> [!NOTE]"] {
            has(s, &["BlockQuote(None, "]);
        }
        // (the text may begin on the first line)
        has("> [!NOTE] a", &["BlockQuote(Some(Note), L(\"a\"))"]);
        has("> [!tip]  a\n> b\n>\n> - c", &["BlockQuote(Some(Tip), ", "L(\"a\")", "L(\"b\")", "List("]);
        hasnt("x\n>(a note) y", "BlockQuote");
        hasnt(">>(m)\nx", "BlockQuote");
    }

    #[test]
    fn an_alert_without_its_marks_is_reported() {
        let said = |s: &str| Parser::parse_with_diagnostics(s).1.iter().map(|d| (d.line, d.col, d.message.clone())).collect::<Vec<_>>();
        for (s, line) in [("[!NOTE] a", 1), ("x\n\n[!note]\na\n", 3), ("# x\n\n[!TIP] a\n\ny", 3), ("> [!NOTE]\na", 1), ("x\n\n> [!NOTE]\n", 3)] {
            let d = said(s);
            assert!(!format!("{:?}", Parser::parse(s)).contains("Some("), "{s:?}");
            assert!(d.len() == 1 && (d[0].0, d[0].1) == (line, 1) && d[0].2.contains("'>'"), "{s:?}: {d:?}");
        }
        for s in ["> [!NOTE]\n> a", "> [!NOTE] a", "\\[!NOTE] a", "[!NOTE](a) b", "x\n[!NOTE] a", "`[!NOTE]` a", "```\n[!NOTE] a\n```", "[!NEWS] a", "[!NOTE]: a"] {
            assert!(said(s).is_empty(), "{s:?}: {:?}", said(s));
        }
        // what is wrong in the text has its place
        assert_eq!(said("> [!NOTE] a _b\n")[0].1, said("> 1234567 a _b\n")[0].1);
    }

    #[test]
    fn a_problem_in_a_part_has_its_place() {
        let (_, d) = Parser::parse_with_diagnostics("x\n\n> a\n> b _c\n");
        assert_eq!((d[0].line, d[0].col), (4, 5), "{d:?}");
        let (_, d) = Parser::parse_with_diagnostics("a | b\n--|--\nx | _y\n");
        assert_eq!((d[0].line, d[0].col), (3, 5), "{d:?}");
    }

    #[test]
    fn tables() {
        has("| a | b |\n|:-:|--:|\n| 1 | x \\| y |\n| 2 |\n\nz", &["align: [Center, Right]", "L(\"x | y\")", "[L(\"2\"), Empty]", "L(\"z\")"]);
        has("a | b\n---|---\n# | - x", &["Table", "L(\"#\")"]);
        hasnt("a | b\nc | d", "Table");
        hasnt("| a | b |\n|---|", "Table");
    }

    #[test]
    fn rules_and_headings() {
        for r in ["***", "---", "___", "* * *", "-----"] {
            has(&format!("a\n\n{r}\n\nb"), &["Rule"]);
        }
        has("Title\n===\n\ntext", &["Heading(L(\"Title\"), 0, \"\")", "VSpace"]);
        has("---\ntitle: x\n---\ntext", &["MetaDataItem"]);
        has("# a `b`", &["InlineCode(L(\"b\"))"]);
        has("#### a\n\n###### b\n\nc", &["Heading(L(\"a\"), 3", "Heading(L(\"b\"), 5"]);
        for text in ["#tag", "a\n\n#tag b", "a\n#1 b", "####### a"] {
            hasnt(text, "Heading");
        }
        has("a\n\n#tag", &["Paragraph"]);
        hasnt("issue #12", "Heading");
    }

    #[test]
    fn within_a_line() {
        has("~~a _b_~~ ~x", &["Strike(", "Italic(", "~x"]);
        has("__a__ ***b***", &["Bold(L(\"a\"))", "Italic(Bold(L(\"b\")))"]);
        has("snake_case_name", &["L(\"snake\")", "L(\"_\")"]);
        has("\\*a\\* \\_b", &["EscapeLit(\"*\")", "EscapeLit(\"_\")"]);
        has("&copy; &#8364; &x41; &", &["EscapeLit(\"\u{a9}\")", "EscapeLit(\"\u{20ac}\")", "x41;"]);
        has("``a ` b``", &["InlineCode(L(\"a ` b\"))"]);
        // mato's own escapes stay
        has("\\[bu] \\%x \\(en \\[x]", &["L(\"\\\\[bu]\")", "\\\\%x \\\\(en", "EscapeLit(\"[\")"]);
        has("a\\\nb  \nc", &["L(\"a\"), HardBreak), L(\"b  \")), HardBreak), L(\"c\")"]);
        has("a<br>b", &["HardBreak"]);
        hasnt("a  \n\nb", "HardBreak");
        has("- a\\\n  b\n- c", &["HardBreak), L(\"b\")", "L(\"c\")"]);
        has("a <!-- b --> c", &["L(\"a \")", "L(\" c\")"]);
        hasnt("a < b and <b>", "HyperRef");
    }

    #[test]
    fn addresses() {
        has("<https://a.b/c>, (see https://a.b/(x)).", &["HyperRef(L(\"https://a.b/c\"), L(\"https://a.b/c\"))", "HyperRef(L(\"https://a.b/(x)\")", "L(\").\")"]);
        has("<me@a.b>", &["L(\"mailto:me@a.b\")"]);
        assert_eq!(ast("[https://a.b](https://a.b)").matches("HyperRef").count(), 1);
        has("[a](https://a.b \"T\")", &["HyperRef(L(\"a\"), Titled(L(\"https://a.b\"), \"T\"))"]);
    }

    #[test]
    fn left_notes() {
        has("<(A _b_) text", &["LeftSidenote(Cat(L(\"A \"), Italic(L(\"b\"))))", "L(\" text\")"]);
        has("a <(see (p. 3)) b", &["LeftSidenote("]);
        has("<(A)\n%Once", &["LeftSidenote(L(\"A\"))", "DropCap('O', 2)"]);
        hasnt("a \\<(b) `<(c)`", "LeftSidenote");
        let (t, d) = Parser::parse_with_diagnostics("a <(b");
        assert_eq!((format!("{t:?}").contains("LeftSidenote"), d.len()), (false, 1), "{d:?}");
    }

    #[test]
    fn defined_elsewhere() {
        has("[a][X] [x] [b] n[^1]\n\n[x]: <u.html> 'T'\n[^1]: a\n  _b_\n\nend", &["HyperRef(L(\"a\"), Titled(L(\"u.html\"), \"T\"))", "HyperRef(L(\"x\")", "L(\"b\")", "Footnote(", "Italic(", "L(\"end\")"]);
        // a note that names itself
        has("a[^1]\n\n[^1]: x", &["Footnote(L(\"x\"))"]);
        let _ = Parser::parse("a[^1]\n\n[^1]: x [^1][^1]");
        hasnt("[note]: these are words", "Source");
        let (_, d) = Parser::parse_with_diagnostics("a[^2]");
        assert_eq!(d.len(), 1);
    }

    #[test]
    fn mato_fmt_keeps_them_as_written() {
        let fmt = |s: &str| markdown::Renderer::new().render(Parser::parse(s));
        for s in [
            "a [b][c] &copy; \\* <https://a.b> <br> n[^1]\n\n[c]: u.html \"T\"\n[^1]: note",
            "| a | b |\n|---|--:|\n| 1 | 2 |\n\nx",
            "> a\n> b\n>\n> c\n\nx",
            "Title\n=====\n\nx",
            "~~~sh\na  \n  b\n~~~\n\nx",
            "1. a\n2. b\n   - c\n     1. d\n3. e\n\nx",
            "<(A note)\nText of it.\n\n<(B) more\n\n<(C)\n%Once",
            "- [ ] a\n- [x] b\n\n***\n\n<!-- c\nd -->\n\n~~x~~",
            "a\\\nb",
        ] {
            assert_eq!(fmt(s), s);
        }
        // a numbered list counts on
        assert_eq!(fmt("1. a\n1. b"), "1. a\n2. b");
        // a number at the start of a line of text
        let text = "born in the year that came right before\n2008. Then more words that fill the line up\nand on.";
        assert_eq!(fmt(text), "born in the year that came right before\n2008. Then more words that fill the line\nup and on.");
        assert_eq!(fmt("x\n1. a\n2. b"), "x\n1. a\n2. b");
        assert_eq!(fmt("a  \nb"), "a\\\nb");
        assert_eq!(fmt("1. a\n   ```\n   x\n     y\n   ```\n2. b"), "1. a\n   ```\n   x\n     y\n   ```\n2. b");
    }
}
