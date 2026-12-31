use crate::syntax::{
    color, empty, escape_lit, footnote, heading, hyperref, image, image_size, lit, meta_data_item, prelit, Tree,
};
use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::str;

pub(crate) mod blocks;
mod emphasis;
mod include;
mod quotes;
pub use include::{Included, Parsed};
use blocks::{Defs, Part};

/// Answers to the parser's look ahead, made once per input: is an
/// opener's closer still in its paragraph, and where is the `)` that
/// balances a `(`? Scanning the rest of the paragraph for each opener
/// made ten thousand unclosed `{` quadratic.
struct Lookahead {
    /// every `\n` followed by another: where a paragraph ends
    blanks: Vec<usize>,
    /// per byte asked about, its positions; made on first use
    occurs: RefCell<HashMap<u8, Vec<usize>>>,
    /// `(` minus `)` before each position
    balance: Vec<i32>,
    /// per balance after it, the positions of the `)` that leave it
    closers: HashMap<i32, Vec<usize>>,
    /// the last `-->`
    comment_end: Option<usize>,
    /// the marks of emphasis that belong together; made on first use
    emphasis: OnceCell<emphasis::Pairs>,
    /// the quotation marks that are not plain; made on first use
    quotes: OnceCell<quotes::Marks>,
}

impl std::fmt::Debug for Lookahead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Lookahead")
    }
}

impl Lookahead {
    fn new(input: &[u8]) -> Self {
        let blanks = memchr::memchr_iter(b'\n', input).filter(|&i| input.get(i + 1) == Some(&b'\n')).collect();
        let mut balance = Vec::with_capacity(input.len() + 1);
        let mut closers: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut b = 0;
        balance.push(b);
        for (i, &c) in input.iter().enumerate() {
            match c {
                b'(' => b += 1,
                b')' => {
                    b -= 1;
                    closers.entry(b).or_default().push(i);
                }
                _ => {}
            }
            balance.push(b);
        }
        let comment_end = memchr::memmem::rfind(input, b"-->");
        Lookahead { emphasis: OnceCell::new(), quotes: OnceCell::new(), comment_end, blanks, occurs: RefCell::new(HashMap::new()), balance, closers }
    }

    /// the first paragraph end at or after `from`, else the input's end
    fn para_end(&self, from: usize, len: usize) -> usize {
        let k = self.blanks.partition_point(|&k| k < from);
        self.blanks.get(k).copied().unwrap_or(len)
    }

    /// the marks of emphasis that open at `pos`: how many, and where they close
    fn pair(&self, text: &str, pos: usize) -> Option<(usize, usize)> {
        self.emphasis.get_or_init(|| emphasis::pairs(text)).get(&pos).copied()
    }

    /// does the `"` at `pos` open a quotation within another?
    fn nested_quote(&self, text: &str, pos: usize) -> bool {
        quotes::opens(text, pos) && self.quotes.get_or_init(|| quotes::marks(text)).nested.contains(&pos)
    }

    /// is the `'` at `pos` a quotation mark, and does it open?
    fn single_quote(&self, text: &str, pos: usize) -> Option<bool> {
        // (one that closes has an opening one before it)
        let marks = if quotes::opens(text, pos) { self.quotes.get_or_init(|| quotes::marks(text)) } else { self.quotes.get()? };
        marks.single.get(&pos).copied()
    }

    /// is there a `c` from `from` to the end of its paragraph (the first
    /// `\n` of the blank line included)?
    fn closes(&self, input: &[u8], from: usize, c: u8) -> bool {
        let end = self.para_end(from, input.len());
        let mut occurs = self.occurs.borrow_mut();
        let pos = occurs.entry(c).or_insert_with(|| memchr::memchr_iter(c, input).collect());
        let k = pos.partition_point(|&p| p < from);
        pos.get(k).is_some_and(|&p| p <= end)
    }

    /// the `)` from `from` on that brings the balance below what it is
    /// at `from`, if it comes before the paragraph ends
    fn balanced(&self, input: &[u8], from: usize) -> Option<usize> {
        let end = self.para_end(from, input.len());
        let list = self.closers.get(&(self.balance[from] - 1))?;
        let k = list.partition_point(|&p| p < from);
        list.get(k).copied().filter(|&p| p < end)
    }
}

/// where the blocks of code are, from below the upper fence to the lower one.
/// Behind one that has no clear end there is no telling what is code.
fn code_blocks(input: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    // the fence, how far in it stands, and where the code starts
    let mut open: Option<((u8, usize), usize, usize)> = None;
    let mut at = 0;
    for line in input.split('\n') {
        let next = at + line.len() + 1;
        if let Some((fence, column, from)) = open {
            // (a list item ends at a line that is further left)
            if !line.trim().is_empty() && blocks::space(line, 0, usize::MAX).0 < column {
                break;
            }
            if blocks::closes_fence(line, fence) {
                found.push((from, at));
                open = None;
            }
        } else {
            open = blocks::fence_within(line).map(|(fence, column)| (fence, column, next));
        }
        at = next;
    }
    found
}

/// the text with nothing in the lines that only have spaces: they are as empty
/// as they look, except in code
fn without_spaces(input: &str) -> Cow<'_, str> {
    let b = input.as_bytes();
    let blank = |at: usize| {
        let n = b[at..].iter().take_while(|c| matches!(c, b' ' | b'\t')).count();
        (n > 0 && matches!(b.get(at + n), None | Some(b'\n'))).then_some(n)
    };
    let (mut out, mut from) = (String::new(), 0);
    let mut code: Option<std::iter::Peekable<std::vec::IntoIter<(usize, usize)>>> = None;
    for at in std::iter::once(0).chain(memchr::memchr_iter(b'\n', b).map(|i| i + 1)) {
        if let Some(n) = blank(at) {
            let code = code.get_or_insert_with(|| code_blocks(input).into_iter().peekable());
            while code.next_if(|(_, end)| *end <= at).is_some() {}
            if code.peek().is_some_and(|(start, _)| *start <= at) {
                continue;
            }
            out.push_str(&input[from..at]);
            from = at + n;
        }
    }
    if from == 0 {
        return Cow::Borrowed(input);
    }
    out.push_str(&input[from..]);
    Cow::Owned(out)
}

/// holds parsing state
#[derive(Debug)]
pub struct Parser<'a> {
    /// the input
    text: &'a str,
    /// ... as a byte slice
    input: &'a [u8],
    /// the length of the input byte slice
    input_len: usize,
    /// the current position of parsing
    current_position: usize,
    current_line: usize,
    /// characters from the line's start to the current position, kept up
    /// as the parser moves: counting them for each warning made a long
    /// line full of warnings quadratic
    current_col: usize,
    /// the character at the current parsing position
    current_char: u8,
    /// problems found while parsing; the parser never stops at one
    diagnostics: Vec<Diagnostic>,
    /// nesting depth of parse_complete_until / parse_format_until
    depth: usize,
    ahead: Lookahead,
    /// notes and links defined anywhere in the document
    defs: Rc<Defs>,
    /// what this parser reads: the document, or a part of it
    part: Part,
    /// in a note's text: it holds no other notes
    in_note: bool,
    in_link: bool,
    /// a list item's line ended with a backslash
    hard_break: bool,
    /// how far the text of the list item being read is indented
    dedent: usize,
    /// where the last list ended: another may start right there
    after_list: Option<usize>,
    /// the list being read holds more than lines of text
    list_as_written: bool,
    /// from here on no line closes a code block
    no_fence: Option<usize>,
    /// up to where no run of so many backticks closes code
    no_code: HashMap<usize, usize>,
    /// the files it is made of; None: it includes none
    files: Option<include::Files>,
    /// this is a document that may include files, or a part of one
    includes: bool,
    /// what comes after the end
    next: include::Next,
    /// what was just read are parts of the document, not one
    parts: bool,
    /// up to where nothing closes a formula, one in the line and one of its own
    no_math: [std::cell::Cell<usize>; 2],
}

/// a problem in the input: the parser reports it and goes on
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// 1-based line
    pub line: usize,
    /// 1-based column, in characters
    pub col: usize,
    pub message: String,
    /// the file it is in, if that is one the document includes
    pub file: Option<String>,
}

impl Diagnostic {
    /// as editors and `grep -n` have it; `name`: the document's file
    #[must_use]
    pub fn line_in(&self, name: &str) -> String {
        format!("{}:{}:{}: warning: {}", self.file.as_deref().unwrap_or(name), self.line, self.col, self.message)
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.message)
    }
}

/// deeper nesting than this is parsed as plain text (guards the stack)
const MAX_DEPTH: usize = 64;

impl Parser<'_> {
    fn new(input: &str) -> Parser<'_> {
        let input_byte_slice = input.as_bytes();
        Parser {
            text: input,
            input: input_byte_slice,
            input_len: input_byte_slice.len(),
            current_position: 0,
            current_char: input_byte_slice[0],
            current_line: 1,
            current_col: 0,
            diagnostics: Vec::new(),
            depth: 0,
            ahead: Lookahead::new(input_byte_slice),
            defs: Rc::default(),
            part: Part::Blocks,
            in_note: false,
            in_link: false,
            hard_break: false,
            dedent: 0,
            after_list: None,
            list_as_written: false,
            no_fence: None,
            no_code: HashMap::new(), no_math: Default::default(),
            files: None,
            includes: false,
            next: include::Next::End,
            parts: false,
        }
    }

    #[must_use]
    pub fn parse(input: &str) -> Tree {
        Self::parse_with_diagnostics(input).0
    }

    /// parse `input` and return the tree together with the problems found;
    /// the parser never panics and never stops at a problem
    #[must_use]
    pub fn parse_with_diagnostics(input: &str) -> (Tree, Vec<Diagnostic>) {
        let (tree, diagnostics, _) = Self::parse_with(input, None);
        (tree, diagnostics)
    }

    fn parse_with(input: &str, files: Option<include::Files>) -> (Tree, Vec<Diagnostic>, Option<include::Files>) {
        let input = input.trim_start_matches('\u{feff}');
        // CRLF line ends: the parser only knows \n
        let normalized;
        let input = if input.contains("\r\n") {
            normalized = input.replace("\r\n", "\n");
            normalized.as_str()
        } else {
            input
        };
        let input = &*without_spaces(input);
        if input.is_empty() {
            return (Tree::Document(Box::new(empty())), Vec::new(), files);
        }
        let mut parser = Parser::new(input);
        parser.defs = Rc::new(Defs::scan(input));
        parser.includes = files.is_some();
        parser.files = files;
        // passing "" as bytes parses until the end of file
        let ast = Box::new(parser.parse_complete_until(b""));
        (Tree::Document(ast), parser.diagnostics, parser.files)
    }

    /// record a problem at the current position
    fn warn(&mut self, message: impl Into<String>) {
        let col = self.current_col + 1;
        self.diagnostics.push(Diagnostic { line: self.current_line, col, message: message.into(), file: None });
    }

    /// the (UTF-8) character at the current position, for messages
    fn char_here(&self) -> String {
        if self.at_end() {
            return "end of input".to_string();
        }
        let end = (self.current_position + 4).min(self.input_len);
        match String::from_utf8_lossy(&self.input[self.current_position..end]).chars().next() {
            Some('\n') => "end of line".to_string(),
            Some(c) => format!("'{c}'"),
            None => "?".to_string(),
        }
    }

    /// increase index, update current char and increase line counter if newline is encountered.
    /// if after advancing the index, we are at the end of the input, we set current char to EOF.
    fn advance(&mut self) {
        if self.current_char == b'\n' {
            self.current_line += 1;
            self.current_col = 0;
        } else if self.current_char & 0xC0 != 0x80 {
            // the input is a str: a byte that does not continue a UTF-8
            // sequence starts a character
            self.current_col += 1;
        }
        self.current_position += 1;
        if !self.at_end() {
            self.current_char = self.input[self.current_position];
        } else {
            self.current_char = 4; // EOF
        }
    }

    /// true, if current index is equal to or greater than the
    /// input string length
    const fn at_end(&self) -> bool {
        self.current_position >= self.input_len
    }

    /// compare backwards `n` characters with `char`. return `true`, if the character at that
    /// position is equal to the passed in character.
    fn peek_back(&self, n: usize, char: u8) -> bool {
        let idx: i32 = self.current_position as i32 - n as i32;
        if idx < 0 {
            false
        } else {
            let char_at = self.input[idx as usize];
            char == char_at
        }
    }

    /// compare forward `n` characters with `char`
    const fn peek(&self, n: usize, char: u8) -> bool {
        if self.current_position + n >= self.input_len {
            false
        } else {
            char == self.input[self.current_position + n]
        }
    }

    /// eat up a given character; if it is not there, report it and stay
    /// (the callers check first, so this is a safety net, not a code path)
    fn consume(&mut self, char: u8) {
        if self.at_end() || self.current_char != char {
            let found = self.char_here();
            self.warn(format!("expected '{}' but found {found}", char as char));
            return;
        }
        self.advance();
    }

    /// is there a `char` before the end of the paragraph (a blank line) or
    /// input, looking from `offset` bytes after the current position?
    fn closes_from(&self, offset: usize, char: u8) -> bool {
        let from = (self.current_position + offset).min(self.input_len);
        self.ahead.closes(self.input, from, char)
    }

    /// parse a symmetrically quoted sub string, like
    /// something enclosed in a " pair
    fn parse_symmetric_quoted(&mut self) -> Tree {
        let break_char = self.current_char;
        self.consume(break_char); // opening quote
        let exp = self.parse_complete_until(&[break_char]); // body
        if !self.at_end() && self.current_char == break_char {
            self.consume(break_char); // ending quote
        }
        exp
    }

    /// `"quote"`: an opener without a closer in the same
    /// paragraph is plain text
    fn parse_symmetric(&mut self, wrap: fn(Box<Tree>) -> Tree, name: &str) -> Tree {
        let c = self.current_char;
        if !self.closes_from(1, c) {
            self.warn(format!("unclosed {name} '{}', taken as text", c as char));
            self.advance();
            return lit(&(c as char).to_string());
        }
        wrap(Box::new(self.parse_symmetric_quoted()))
    }

    /// position of the `)` that closes a `(` just before `offset`, counting
    /// nested pairs, within the paragraph
    fn balanced_close(&self, offset: usize) -> Option<usize> {
        let from = (self.current_position + offset).min(self.input_len);
        self.ahead.balanced(self.input, from)
    }

    /// an opener followed by `(`..`)` / `{`..`}`: is the closer there?
    fn guard_quoted(&mut self, offset: usize, close: u8, what: &str) -> bool {
        let closed = if close == b')' { self.balanced_close(offset).is_some() } else { self.closes_from(offset, close) };
        if closed {
            true
        } else {
            self.warn(format!("{what} without closing '{}', taken as text", close as char));
            false
        }
    }

    /// `*italic*`, `**bold**`, the same with `_`, or marks that are text
    fn parse_emphasis(&mut self, break_chars: &[u8], link: bool) -> Tree {
        let start = self.current_position;
        let pair = self.ahead.pair(self.text, start).filter(|&(n, end)| {
            // it ends in the note, link or caption it starts in
            let inside = &self.input[start + n..end];
            break_chars.iter().all(|c| match c {
                b')' => self.balanced_close(n).is_none_or(|p| p > end),
                b']' | b'|' | b'}' => !inside.contains(c),
                _ => true,
            })
        });
        if let Some((n, end)) = pair {
            return self.parse_pair(n, end, link);
        }
        let mark = self.current_char;
        // (only the first of a row is looked at: the others would each go
        // through all of it again)
        if start == 0 || self.input[start - 1] != mark {
            let to = self.input[start..].iter().position(|c| *c != mark).map_or(self.input_len, |i| start + i);
            if emphasis::flanks(self.text, start, to) == (true, false) {
                let (name, n) = if to - start == 1 { ("italic", 1) } else { ("bold", 2) };
                self.warn(format!("unclosed {name} '{}', taken as text", (mark as char).to_string().repeat(n)));
            }
        }
        self.advance();
        lit(&(mark as char).to_string())
    }

    /// parses something that is asymmetrically quoted, like with '(' and ')'
    /// takes a function pointer of sorts, to parse the inner stuff
    fn parse_quoted_base(
        &mut self,
        break_char: u8,
        func: for<'a, 'b> fn(&'a mut Parser, &'b [u8]) -> Tree,
    ) -> Tree {
        self.consume(self.current_char); // opening quote
        let exp = func(self, &[break_char]); // body
        self.consume(break_char); // ending quote
        exp
    }

    /// parse an asymmetrically quoted substring, like
    /// something enclosed in a pair of parentheses, ( and ).
    fn parse_quoted(&mut self, break_char: u8) -> Tree {
        self.parse_quoted_base(break_char, |a, b| Parser::parse_complete_until(a, b))
    }

    /// parse an asymmetrically quoted substring, like
    /// something enclosed in a pair of parentheses, ( and ).
    fn parse_quoted_literal(&mut self, break_char: u8) -> Tree {
        self.parse_quoted_base(break_char, |a, b| Parser::parse_literal(a, b))
    }

    /// advances over input string until a non-hash character is encountered and returns number of
    /// encountered hash characters.
    fn parse_heading_level(&mut self, mut level: u8) -> u8 {
        while self.current_char == b'#' && !self.at_end() {
            self.advance();
            level = level.saturating_add(1);
        }
        if self.current_char == b' ' {
            self.advance();
        }
        level
    }

    /// one to six `#` and a space: `#tag` is text, as in Markdown
    pub(crate) fn heading_at(&self, pos: usize) -> bool {
        let line = self.input.get(pos..).unwrap_or_default();
        let n = line.iter().take(7).take_while(|&&c| c == b'#').count();
        (1..=6).contains(&n) && matches!(line.get(n), None | Some(b' ' | b'\t' | b'\n'))
    }

    /// parse markdown headings of unspecified level:
    ///
    /// `# heading` is a level 1 heading,
    /// `## heading` is a level 2 heading.
    fn parse_heading(&mut self) -> Tree {
        self.consume(b'#');
        let level = self.parse_heading_level(0);
        let (line_no, col) = (self.current_line, self.current_col);
        let line = self.parse_string_until(b"\n");
        let (text, heading_name) = split_heading_anchor(blocks::without_closing_marks(&line));
        let result = heading(self.heading_text(text, line_no, col), level, heading_name);
        if self.at_end() {
            return result;
        }
        if self.next_at(self.current_position + 2) == include::Next::Heading {
            // this heading is followed by another heading, so we slurp away the newline
            // so that there is not too much vertical white space in between them
            self.consume(b'\n');
            result
        } else {
            // heading is not followed by another heading, so we insert a VSpace node.
            result.cat(Tree::VSpace())
        }
    }

    /// prase a markdown footnote, of the form:
    ///
    /// `^(some foot note text)`
    ///
    /// if the tilde `^` is not followed by `(`, a literal tilde is returned
    fn parse_footnote(&mut self) -> Tree {
        self.consume(b'^');
        let c = self.current_char;
        match c {
            b'(' if self.guard_quoted(1, b')', "footnote '^('") => footnote(self.parse_quoted(b')')),
            _ => lit("^"),
        }
    }

    fn count_drop_cap_level(&mut self) -> u8 {
        let mut level = 0;
        while self.current_char == b'%' {
            level += 1;
            self.consume(b'%');
        }
        level
    }

    fn parse_drop_cap(&mut self) -> Tree {
        if self.line_start() {
            // we are at the beginning of the file,
            // or at the beginning of a line
            let start = self.current_position;
            let drop_cap_level = self.count_drop_cap_level();
            let rest = str::from_utf8(&self.input[self.current_position..]).unwrap_or("");
            let drop_cap_char = match rest.chars().next() {
                Some(c) if c.is_alphanumeric() => c,
                _ => {
                    let n = self.current_position - start;
                    self.warn("drop cap '%' not followed by a letter, taken as text");
                    if let Some(d) = self.diagnostics.last_mut() {
                        d.col -= n; // point at the first '%'
                    }
                    return lit(&"%".repeat(n));
                }
            };
            for _ in 0..drop_cap_char.len_utf8() {
                self.advance();
            }
            // we increase the drop cap level by one, as a drop
            // cap of 1 does not make any sense. so if the user
            // specifies a single '%' we have a character that
            // drops _one_ line and spans _two_.
            Tree::DropCap(drop_cap_char, drop_cap_level + 1)
        } else {
            self.consume(b'%');
            lit("%")
        }
    }

    fn parse_color_spec(&mut self) -> Tree {
        self.consume(b'\\');
        let c = self.current_char;
        match c {
            b'{' if self.guard_quoted(1, b'}', "color '\\{'") => color(self.parse_quoted_literal(b'}')),
            b'{' => {
                self.advance();
                lit("\\{")
            }
            _ => lit("\\"),
        }
    }

    fn parse_right_sidenote(&mut self) -> Tree {
        self.consume(b'>');
        let is_chapter_mark = self.current_char == b'>';
        if is_chapter_mark {
            self.consume(b'>');
        }
        let closed = self.current_char == b'(' && self.guard_quoted(1, b')', "margin note '>('");
        match self.current_char {
            b'(' if closed => {
                let box_exp = Box::new(self.parse_quoted(b')'));
                let exp = if is_chapter_mark {
                    if self.current_char == b'\n' {
                        self.consume(b'\n');
                    }
                    Tree::ChapterMark(box_exp)
                } else {
                    Tree::RightSidenote(box_exp)
                };
                if self.current_char == b' ' {
                    self.consume(b' ');
                }
                exp
            }
            _ => {
                if is_chapter_mark {
                    lit(">>")
                } else {
                    lit(">")
                }
            }
        }
    }

    fn parse_link(&mut self) -> Tree {
        let start = self.current_position;
        let Some(close) = self.bracket_end() else {
            self.warn("'[' without closing ']', taken as text");
            self.advance();
            return lit("[");
        };
        let text = self.text.get(start + 1..close).unwrap_or("");
        let nested = text.contains('[');
        let target = match self.input.get(close + 1) {
            Some(b'(') => blocks::target(self.text.get(close + 2..self.input_len).unwrap_or("")),
            _ => None,
        };
        if nested && (target.is_none() || self.holds_link(text)) {
            // text, and what is in it is read as if it were not there
            self.advance();
            return lit("[");
        }
        let link_text = if nested {
            let t = self.sub(text, blocks::Part::LinkText, self.current_line, self.current_col + 1, 0);
            while self.current_position < close {
                self.advance();
            }
            t
        } else {
            self.consume(b'[');
            let outer = std::mem::replace(&mut self.in_link, true);
            let t = self.parse_format_until(b"]");
            self.in_link = outer;
            t
        };
        self.consume(b']');
        if self.current_char != b'(' {
            return lit("[").cat(link_text).cat(lit("]"));
        }
        if self.peek(1, b'#') && self.balanced_close(1).is_some() {
            // internal link
            self.consume(b'(');
            self.consume(b'#');
            let target = self.parse_string_until(b")");
            self.consume(b')');
            return Tree::DocRef(target, Box::new(link_text));
        }
        // an address with spaces is not one to CommonMark, but it is meant
        let (target, end) = match target {
            Some((t, n)) => (t, close + 2 + n),
            None if self.peek(1, b'<') || !self.guard_quoted(1, b')', "link target '('") => return lit("[").cat(link_text).cat(lit("]")),
            None => {
                let end = self.balanced_close(1).unwrap_or(self.input_len);
                let url = blocks::destination(self.text.get(close + 2..end).unwrap_or("")).0;
                (blocks::Target { url, title: None }, end)
            }
        };
        let plain = self.text.get(close + 2..end) == Some(&target.url) && !nested;
        while self.current_position < end {
            self.advance();
        }
        self.consume(b')');
        // the space after a link stays in the text (HTML and the PDF need it)
        let link = hyperref(link_text, target.tree());
        if plain { link } else { self.written(link, start) }
    }

    fn parse_raw_until(&mut self, break_chars: &[u8]) -> &[u8] {
        let start = self.current_position;
        while !self.at_end() && !break_chars.contains(&self.current_char) {
            self.advance();
        }
        &self.input[start..self.current_position]
    }

    fn parse_string_until(&mut self, break_chars: &[u8]) -> String {
        str::from_utf8(self.parse_raw_until(break_chars))
            .unwrap()
            .to_string()
    }

    /// running text up to the next markup character or one of `break_chars`;
    /// `!`, `\\`, `<` and `~` only end it where they mean something
    fn parse_text(&mut self, break_chars: &[u8]) -> Tree {
        let mut stops = b"-_*#\"^`&[{>\n!\\<~$'".to_vec();
        stops.extend_from_slice(break_chars);
        if break_chars.contains(&b')') {
            stops.push(b'('); // nested pairs, see parse_nested_parens
        }
        let start = self.current_position;
        loop {
            // no further than the next address or citation: a line with
            // thousands of them was read to its end for each
            while !self.at_end() && !stops.contains(&self.current_char) && !self.at_url(start) {
                self.advance();
            }
            let soft = (self.current_char == b'!' && !self.peek(1, b'['))
                || (matches!(self.current_char, b'\\' | b'<' | b'~' | b'$' | b'\'') && !self.is_mark());
            if self.at_end() || !soft || break_chars.contains(&self.current_char) {
                break;
            }
            // `\\\\*`: the second backslash is the first one's
            if self.current_char == b'\\' && self.peek(1, b'\\') {
                self.advance();
            }
            self.advance();
        }
        self.stop_before_url(start);
        lit(str::from_utf8(&self.input[start..self.current_position]).unwrap())
    }

    fn parse_literal(&mut self, break_chars: &[u8]) -> Tree {
        lit(&self.parse_string_until(break_chars))
    }


    /// a `//` line: a command to the typesetter
    fn parse_pass_through(&mut self) -> Tree {
        self.consume(b'/');
        if self.peek(0, b'/') {
            self.consume(b'/');
            let line = self.parse_string_until(b"\n");
            if self.includes && include::command(&line).is_some() {
                self.misplaced_include(&line);
                return empty();
            }
            Tree::PassThrough(line)
        } else {
            lit("/")
        }
    }


    /// parse a key value pair in a meta data header. key and value are delimited by `:`.
    fn parse_meta_data_item(&mut self) -> Tree {
        //println!("parsing metadata header");
        let key = self.parse_string_until(b":");
        self.consume(b':');
        while self.current_char == b' ' {
            self.advance();
        }
        let value = self.parse_string_until(b"\n");
        meta_data_item(key.to_string(), value.to_string())
    }

    /// parse a list of key value items in a meta data block
    fn parse_meta_data_items(&mut self) -> Tree {
        let mut items = empty();
        while !self.at_end() && self.current_char != b'-' && self.current_char != b'\n' {
            items = items.cat(self.parse_meta_data_item());
            self.consume(b'\n')
        }
        items
    }

    /// a `---` line followed by `key: value` lines and a closing `---` line
    fn is_meta_data_block(&self) -> bool {
        self.is_meta_data_block_at(self.current_position)
    }

    fn is_meta_data_block_at(&self, pos: usize) -> bool {
        if !self.input[pos.min(self.input_len)..].starts_with(b"---") {
            return false;
        }
        let mut lines = self.text.get(pos..).unwrap_or("").split('\n');
        if lines.next().map(str::trim_end) != Some("---") {
            return false;
        }
        for line in lines {
            if line.starts_with("---") {
                return true;
            }
            match line.split_once(':') {
                Some((k, _)) if !k.trim().is_empty() => {}
                _ => return false,
            }
        }
        false
    }

    /// try to parse a meta data block. such blocks beginn with three `---` on a line, followed by
    /// a key value list of undefined length and end with a `---` line.
    fn parse_mdb_or_list_or_lit(&mut self) -> Tree {
        let at_line_start = self.line_start();
        let dashes = at_line_start && self.peek(1, b'-') && self.peek(2, b'-');
        let meta = dashes && self.is_meta_data_block();
        if dashes && !meta {
            self.warn("'---' line does not start a meta data block (key: value lines and a closing '---'), taken as an em dash");
        }
        if meta {
            self.consume(b'-');
            self.consume(b'-');
            self.consume(b'-');
            while self.current_char == b' ' || self.current_char == b'\t' {
                self.advance()
            }
            self.consume(b'\n');
            let items = self.parse_meta_data_items();
            if self.current_char == b'-' {
                self.consume(b'-');
                self.consume(b'-');
                self.consume(b'-');
            }
            if self.current_char == b'\n' {
                self.consume(b'\n');
            }
            if self.current_char == b'\n' {
                self.consume(b'\n');
            }
            Tree::MetaDataBlock(Box::new(items))
        } else if at_line_start && self.peek(1, b' ') {
            self.parse_list()
        } else if self.peek(1, b'-') && self.peek(2, b'-') {
            self.consume(b'-');
            self.consume(b'-');
            self.consume(b'-');
            Tree::EmDash
        } else if self.peek(1, b'-') {
            self.consume(b'-');
            self.consume(b'-');
            Tree::EnDash
        } else {
            self.advance();
            lit("-")
        }
    }

    /// a line of three backticks or more, and what is up to one like it
    fn parse_code_block(&mut self, indent: usize) -> Tree {
        let start = self.current_position;
        let first = self.parse_string_until(b"\n");
        let fence = blocks::fence(&first).unwrap_or((b'`', 3));
        let info = first.trim_start_matches('`').trim();
        let kind = if info.is_empty() { empty() } else { lit(info) };
        if !self.at_end() {
            self.consume(b'\n');
        }
        let body = self.current_position.min(self.input_len);
        let mut end = body;
        while !self.at_end() {
            let line = self.parse_string_until(b"\n");
            if blocks::closes_fence(&line, fence) {
                break;
            }
            if !self.at_end() {
                self.advance();
            }
            end = self.current_position.min(self.input_len);
        }
        // (below it a list may start with any number)
        self.after_list = Some(self.current_position + 1);
        let mut code = prelit(self.text.get(body..end).unwrap_or(""));
        let dedent = self.dedent.max(indent);
        if dedent > 0 {
            code = blocks::dedented(code, dedent);
        }
        let block = Tree::CodeBlock(Box::new(kind), Box::new(code));
        if fence.1 == 3 {
            return block;
        }
        // (a list with one in it stays as it is written)
        self.list_as_written |= self.dedent > 0;
        self.written(block, start)
    }

    /// `code`, ``code with a ` in it``, or a block of it
    fn parse_code(&mut self) -> Tree {
        let start = self.current_position;
        let n = self.input[start..].iter().take_while(|c| **c == b'`').count();
        if n >= 3 {
            // (what is further in than this is not at the start of its line;
            // a long line is not searched for each of its backticks)
            const FURTHEST: usize = 1000;
            let near = start.saturating_sub(FURTHEST);
            let from = memchr::memrchr(b'\n', &self.input[near..start]).map_or(near, |i| near + i + 1);
            let before = self.text.get(from..start).filter(|_| from == 0 || from > near).unwrap_or("x");
            let info = || self.input[start + n..].iter().take_while(|c| **c != b'\n');
            // (after the mark of a list item it is at the start of its line, too)
            if before.chars().all(|c| c.is_ascii_digit() || " \t-*+.)[]xX".contains(c)) && !info().any(|c| *c == b'`') {
                return self.parse_code_block(if before.trim().is_empty() { blocks::space(before, 0, usize::MAX).0 } else { 0 });
            }
        }
        let Some(end) = self.code_end(start, n) else {
            // unclosed backticks are just backticks (as in CommonMark)
            for _ in 0..n {
                self.advance();
            }
            return if n == 1 { escape_lit("`") } else { lit(&"\\[ga]".repeat(n)) };
        };
        while self.current_position < end {
            self.advance();
        }
        let code = self.text.get(start + n..end - n).unwrap_or("");
        // a space on either side keeps a backtick in it apart
        let space = |c: char| c == ' ' || c == '\n';
        let inner = code.strip_prefix(space).and_then(|c| c.strip_suffix(space)).filter(|c| !c.trim().is_empty());
        let t = Tree::InlineCode(Box::new(lit(inner.unwrap_or(code))));
        if n > 1 || inner.is_some() { self.written(t, start) } else { t }
    }

    /// where the code that `n` backticks at `start` open ends, in this paragraph
    fn code_end(&mut self, start: usize, n: usize) -> Option<usize> {
        // (looked for once, however many of them there are)
        if self.no_code.get(&n).is_some_and(|&e| start < e) {
            return None;
        }
        let end = emphasis::code_end(self.text, start + n, n);
        if end.is_none() {
            let para = self.ahead.para_end(start, self.input_len);
            // (or to where another block starts in it)
            let stop = memchr::memchr_iter(b'\n', &self.input[start..para]).map(|i| start + i + 1).find(|&i| emphasis::block_at(self.text, i));
            self.no_code.insert(n, stop.unwrap_or(para));
        }
        end
    }

    /// the `]` of the `[` here, in this paragraph, not in code and with the
    /// brackets between them in pairs
    fn bracket_end(&mut self) -> Option<usize> {
        self.bracket_from(self.current_position)
    }

    fn bracket_from(&mut self, open: usize) -> Option<usize> {
        // (no further than a link's text is long)
        const LONGEST: usize = 4000;
        let mut i = open + 1;
        let end = self.ahead.para_end(i, self.input_len);
        let most = end.min(i + LONGEST);
        let mut depth = 0;
        while i < most {
            match self.input[i] {
                b']' if depth == 0 => return Some(i),
                b']' => {
                    depth -= 1;
                    i += 1;
                }
                b'[' => {
                    depth += 1;
                    i += 1;
                }
                b'\\' => i += 2,
                b'`' => {
                    let n = self.input[i..].iter().take_while(|c| **c == b'`').count();
                    i = self.code_end(i, n).unwrap_or(i + n);
                }
                b'$' => i = self.math_at(i).map_or(i + 1, |m| m.end),
                b'\n' if emphasis::block_at(self.text, i + 1) => return None,
                _ => i += 1,
            }
        }
        if most < end && depth == 0 { memchr::memchr(b']', &self.input[most..end]).map(|n| most + n) } else { None }
    }

    /// does this text of a link hold one itself? Then only the inner is one.
    fn holds_link(&self, text: &str) -> bool {
        // (an image is none)
        let mut images = 0;
        let b = text.as_bytes();
        for i in 0..b.len() {
            match b[i] {
                b'[' if i > 0 && b[i - 1] == b'!' => images += 1,
                b']' if matches!(b.get(i + 1), Some(b'(' | b'[')) => {
                    if images == 0 {
                        return true;
                    }
                    images -= 1;
                }
                _ => {}
            }
        }
        false
    }

    /// `![caption|200x100](path "title")`, or with the path defined elsewhere:
    /// `![caption][name]`, `![name]`
    fn parse_image(&mut self) -> Tree {
        let start = self.current_position;
        if !self.peek(1, b'[') {
            self.consume(b'!');
            return lit("!");
        }
        let found = self.bracket_from(start + 1).and_then(|close| {
            let text = self.text.get(start + 2..close)?;
            let (target, end) = self.image_target(text, close)?;
            Some((text, target, end))
        });
        let Some((text, target, end)) = found else {
            self.warn("'![' is not a complete image ![caption](path), taken as text");
            self.advance();
            self.advance();
            return lit("![");
        };
        let (caption, size) = match text.rsplit_once('|').filter(|(c, _)| !c.ends_with('\\')) {
            Some((c, size)) => (c, Some(size)),
            None => (text, None),
        };
        let part = if self.in_link || self.part == blocks::Part::LinkText { blocks::Part::LinkText } else { blocks::Part::Inline };
        let caption = self.sub(caption, part, self.current_line, self.current_col + 2, 0);
        // none given: the style's, else the picture's own
        let size = match size {
            None => empty(),
            Some(size) => match crate::process::image_converter::spec_parts(size) {
                Some((w, h)) => image_size(lit(&w), lit(&h)),
                None => {
                    self.warn("image size needs the form WIDTHxHEIGHT, a width such as 50% or 8cm, or a place such as right");
                    image_size(lit("100"), lit("100"))
                }
            },
        };
        let plain = self.text.get(start + 2 + text.len() + 2..end - 1) == Some(&target.url);
        while self.current_position < end {
            self.advance();
        }
        let image = image(caption, target.tree(), size);
        if plain { image } else { self.written(image, start) }
    }

    /// where the image goes whose text ends at `close`, and where it ends
    fn image_target(&self, text: &str, close: usize) -> Option<(blocks::Target, usize)> {
        if self.input.get(close + 1) == Some(&b'(') {
            let rest = self.text.get(close + 2..self.input_len)?;
            if let Some((t, n)) = blocks::target(rest) {
                return Some((t, close + 3 + n));
            }
            // a path with spaces
            let end = self.ahead.balanced(self.input, close + 2)?;
            let path = self.text.get(close + 2..end).filter(|p| !p.starts_with('<') && !p.contains("\n\n"))?;
            return Some((blocks::Target { url: blocks::destination(path).0, title: None }, end + 1));
        }
        self.defined(text, close)
    }

    /// Parses only formatting subset of markup as opposed to global_parse_until
    fn parse_format_until(&mut self, break_chars: &[u8]) -> Tree {
        if let Some(t) = self.too_deep(break_chars) {
            return t;
        }
        self.depth += 1;
        let mut expression = Tree::Empty(); // we start with
                                            // "nothing", as rust has
                                            // no null values
        while !self.at_end() && !break_chars.contains(&self.current_char) {
            let start = self.current_position;
            let more = self.parse_inline(break_chars, true);
            let expr = match self.current_char {
                _ if more.is_some() => more.unwrap_or_else(empty),
                b'-' => self.parse_inline_dash(),
                b'*' | b'_' => self.parse_emphasis(break_chars, true),
                b'{' => self.parse_small_caps(),
                b'`' => self.parse_code(),
                b'"' => self.parse_symmetric(Tree::Quote, "quote"),
                b'^' => self.parse_footnote(),
                b'%' => self.parse_drop_cap(),
                b'&' => {
                    self.consume(self.current_char);
                    escape_lit("&")
                }
                b'.' => {
                    self.consume(self.current_char);
                    escape_lit(".")
                }
                b'/' => self.parse_pass_through(),
                b'\\' => self.parse_color_spec(),
                _ => self.parse_text(break_chars),
            };
            // a character parse_literal stops at but no arm above handles
            // (`#`, `>`, `[`, a newline): take it as text, so the loop
            // always moves on
            let expr = if self.current_position == start && !self.at_end() {
                let c = self.current_char as char;
                self.advance();
                lit(&c.to_string())
            } else {
                expr
            };
            expression = match expression {
                Tree::Empty() => expr,
                _ => expression.cat(expr),
            };
        }
        self.depth -= 1;
        expression
    }

    /// past MAX_DEPTH, the rest up to a break char is plain text
    fn too_deep(&mut self, break_chars: &[u8]) -> Option<Tree> {
        if self.depth < MAX_DEPTH {
            return None;
        }
        self.warn(format!("nesting deeper than {MAX_DEPTH} levels, rest taken as text"));
        let start = self.current_position;
        let mut t = self.parse_literal(break_chars);
        if self.current_position == start && !self.at_end() && !break_chars.contains(&self.current_char) {
            self.advance();
            t = lit(&String::from_utf8_lossy(&self.input[start..self.current_position]));
        }
        Some(t)
    }

    /// `(`..`)` inside a footnote or margin note: text, but its `)` must
    /// not end the note
    fn parse_nested_parens(&mut self) -> Tree {
        if self.balanced_close(1).is_none() {
            self.advance();
            return lit("(");
        }
        self.consume(b'(');
        let inner = self.parse_complete_until(b")");
        self.consume(b')');
        lit("(").cat(inner).cat(lit(")"))
    }

    fn parse_small_caps(&mut self) -> Tree {
        if self.guard_quoted(1, b'}', "small caps '{'") {
            Tree::SmallCaps(Box::new(self.parse_quoted(b'}')))
        } else {
            self.advance();
            lit("{")
        }
    }

    /// `---` and `--` inside formatted text (link texts, ...); no lists or
    /// meta data blocks here
    fn parse_inline_dash(&mut self) -> Tree {
        if self.peek(1, b'-') && self.peek(2, b'-') {
            self.consume(b'-');
            self.consume(b'-');
            self.consume(b'-');
            Tree::EmDash
        } else if self.peek(1, b'-') {
            self.consume(b'-');
            self.consume(b'-');
            Tree::EnDash
        } else {
            self.advance();
            lit("-")
        }
    }

    /// parses complete mark-up set, as opposed to only formatting, like above fmt_parse_until.
    /// stops parsing when one of the characters in `break_chars` is encountered.
    fn parse_complete_until(&mut self, break_chars: &[u8]) -> Tree {
        if let Some(t) = self.too_deep(break_chars) {
            return t;
        }
        self.depth += 1;
        // we start with "nothing", as rust has no null values
        let mut expression = Tree::Empty();
        // main parsing loop. note that this function might be called recursivly.
        while !self.at_end() && (!break_chars.contains(&self.current_char) || self.current_char == b'"' && self.ahead.nested_quote(self.text, self.current_position)) {
            let start = self.current_position;
            // a block, where blocks may start, else a mark in the line
            let more = if break_chars.is_empty() && self.line_start() { self.parse_line_start() } else { None };
            let more = more.or_else(|| self.parse_inline(break_chars, false));
            let expr = match self.current_char {
                _ if more.is_some() => more.unwrap_or_else(empty),
                b'-' => self.parse_mdb_or_list_or_lit(),
                b'#' if self.line_start() && self.heading_at(self.current_position) => self.parse_heading(),
                b'*' if self.line_start() && self.peek(1, b' ') => self.parse_list(),
                b'*' | b'_' => self.parse_emphasis(break_chars, false),
                b'{' => self.parse_small_caps(),
                b'`' => self.parse_code(),
                b'"' => self.parse_symmetric(Tree::Quote, "quote"),
                b'^' => self.parse_footnote(),
                b'%' => self.parse_drop_cap(),
                b'&' => {
                    self.consume(self.current_char);
                    escape_lit("&")
                }
                b'.' => {
                    self.consume(self.current_char);
                    escape_lit(".")
                }
                b'/' => self.parse_pass_through(),
                b'\\' => self.parse_color_spec(),
                b'[' => self.parse_link(),
                b'\n' => {
                    // if the blank line is followed by a heading do not insert a paragraph
                    if self.peek(1, b'\n') {
                        if self.next_at(self.current_position + 2) == include::Next::Heading {
                            // a heading follows
                            self.consume(b'\n');
                            self.consume(b'\n');
                            Tree::LineBreak()
                        } else {
                            // no heading follows
                            self.consume(b'\n');
                            self.consume(b'\n');
                            Tree::LineBreak().cat(Tree::Paragraph())
                        }
                    } else {
                        // a file is a paragraph of its own, blank line or not
                        let at = self.current_position + 1;
                        let begins = self.include_at(at) && !self.peek_back(1, b'\n') && self.next_at(at) == include::Next::Text;
                        self.consume(b'\n');
                        if begins { Tree::LineBreak().cat(Tree::Paragraph()) } else { Tree::LineBreak() }
                    }
                }
                b'>' => self.parse_right_sidenote(),
                b'(' if break_chars.contains(&b')') => self.parse_nested_parens(),
                b'!' => self.parse_image(),
                _ => self.parse_text(break_chars),
            };
            // safety net: every round must move on (a parse function that
            // stops without consuming would loop forever)
            let expr = if self.current_position == start && !self.at_end() {
                let c = self.current_char as char;
                self.advance();
                lit(&c.to_string())
            } else {
                expr
            };
            if std::mem::take(&mut self.parts) {
                for p in expr.into_cat_parts() {
                    expression = if matches!(expression, Tree::Empty()) { p } else { expression.cat(p) };
                }
                continue;
            }
            expression = match expression {
                Tree::Empty() => expr,
                _ => expression.cat(expr),
            };
        }
        self.depth -= 1;
        expression
    }
}
/// split `Title/anchor/` into ("Title", "anchor"); a heading without a
/// trailing `/name/` (name non-empty, no spaces or slashes) has no anchor
pub(crate) fn split_heading_anchor(line: &str) -> (&str, &str) {
    let t = line.trim_end();
    if let Some(body) = t.strip_suffix('/') {
        if let Some(i) = body.rfind('/') {
            let name = &body[i + 1..];
            if !name.is_empty() && !name.contains(char::is_whitespace) {
                return (&body[..i], name);
            }
        }
    }
    (line, "")
}

#[cfg(test)]
mod tests {
    use super::Parser;
    fn parse_to_ast(s: &str) -> String {
        let p = Parser::parse(s);
        format!("{p:?}")
    }
    #[test]
    fn expression() {
        assert_eq!(
            parse_to_ast("\"quoted\""),
            "Document(Quote(Literal(\"quoted\")))"
        );
    }
    #[test]
    fn ampersand() {
        assert_eq!(parse_to_ast("&"), "Document(EscapeLit(\"&\"))");
    }
    #[test]
    fn dot() {
        assert_eq!(parse_to_ast("."), "Document(EscapeLit(\".\"))");
    }
    #[test]
    fn link_text_with_hyphen_and_newline() {
        // used to loop forever, allocating
        for src in ["[a-b](u)\n", "[a--b](u)\n", "[a\nb](u)\n", "[a#b](u)\n", "[a>b](u)\n"] {
            let t = parse_to_ast(src);
            assert!(t.contains("HyperRef") || t.contains("Literal"), "{src:?}: {t}");
        }
        assert!(parse_to_ast("[a-b](u)\n").contains("Literal(\"-\")"));
    }

    #[test]
    fn em_dash_inline() {
        assert_eq!(
            parse_to_ast("word---word"),
            "Document(Cat(Cat(Literal(\"word\"), EmDash), Literal(\"word\")))"
        );
    }
    #[test]
    fn en_dash_inline() {
        assert_eq!(
            parse_to_ast("word--word"),
            "Document(Cat(Cat(Literal(\"word\"), EnDash), Literal(\"word\")))"
        );
    }
    #[test]
    fn em_dash_not_at_line_start() {
        // --- at line start is a metadata block delimiter, not an em dash
        assert_eq!(
            parse_to_ast("some text---more text"),
            "Document(Cat(Cat(Literal(\"some text\"), EmDash), Literal(\"more text\")))"
        );
    }
    #[test]
    fn wrong_nesting() {
        // wrong nesting is parsed gracefully without panicking; bold and italic are applied
        // as best-effort based on the order markers are encountered
        assert_eq!(
            parse_to_ast("*this is _wrong* nesting_"),
            "Document(Cat(Cat(Italic(Cat(Cat(Literal(\"this is \"), Literal(\"_\")), Literal(\"wrong\"))), Literal(\" nesting\")), Literal(\"_\")))"
        )
    }

    // --- Headings ---

    #[test]
    fn utf8_bom_at_start() {
        assert_eq!(parse_to_ast("\u{feff}# Title\r\n"), parse_to_ast("# Title\n"));
        assert_eq!(parse_to_ast("\u{feff}"), parse_to_ast(""));
        assert_ne!(parse_to_ast("a\u{feff}b"), parse_to_ast("ab"));
    }

    #[test]
    fn heading_level_1() {
        assert_eq!(
            parse_to_ast("# My Title\n"),
            "Document(Cat(Cat(Heading(Literal(\"My Title\"), 0, \"\"), VSpace), LineBreak))"
        );
    }

    #[test]
    fn heading_level_2() {
        assert_eq!(
            parse_to_ast("## Sub\n"),
            "Document(Cat(Cat(Heading(Literal(\"Sub\"), 1, \"\"), VSpace), LineBreak))"
        );
    }

    #[test]
    fn heading_level_3() {
        assert_eq!(
            parse_to_ast("### Deep\n"),
            "Document(Cat(Cat(Heading(Literal(\"Deep\"), 2, \"\"), VSpace), LineBreak))"
        );
    }

    use super::Diagnostic;
    fn diags(s: &str) -> Vec<Diagnostic> {
        Parser::parse_with_diagnostics(s).1
    }

    /// every prefix of every sample, plus mangled variants: the parser
    /// must neither panic nor hang (it used to on unclosed constructs)
    #[test]
    fn never_panics_on_any_prefix() {
        let mut inputs: Vec<String> = Vec::new();
        for dir in ["samples/simple", "samples/font-features", "samples/references", "samples/showcase", "samples/images", "samples/refactorings"] {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.extension().is_some_and(|x| x == "md") {
                    inputs.push(std::fs::read_to_string(p).unwrap());
                }
            }
        }
        inputs.push("_*\"{^(>(>>([![x|](\\{`%-\n---\n#/a/ **x ![a](b".to_string());
        inputs.push("_".repeat(500) + &"{".repeat(500) + &"\"".repeat(500));
        assert!(inputs.len() > 10);
        for input in &inputs {
            let mut ends: Vec<usize> = (0..=input.len()).filter(|&i| input.is_char_boundary(i)).collect();
            let step = ends.len() / 200 + 1;
            ends = ends.into_iter().step_by(step).collect();
            for end in ends {
                let _ = Parser::parse_with_diagnostics(&input[..end]);
                // the same text with a delimiter dropped in the middle
                let cut = &input[..end];
                for c in ["_", "*", "\"", "[", "(", "{", "`", "%", "^(", ">("] {
                    let mid = cut.len() / 2;
                    if cut.is_char_boundary(mid) {
                        let _ = Parser::parse(&format!("{}{c}{}", &cut[..mid], &cut[mid..]));
                    }
                }
            }
        }
    }

    #[test]
    fn unclosed_constructs_are_text_with_a_warning() {
        for (src, text) in [
            ("a _b\n\nc", "Literal(\"_\")"),
            ("a \"b", "Literal(\"\\\"\")"),
            ("a {b", "Literal(\"{\")"),
            ("a ^(b", "Literal(\"^\")"),
            ("a >(b", "Literal(\">\")"),
            ("a [b", "Literal(\"[\")"),
            ("a [b](c", "Literal(\"[\")"),
            ("![b](c", "Literal(\"![\")"),
            ("a \\{red", "Literal(\"\\\\{\")"),
            ("a *b", "Literal(\"*\")"),
        ] {
            let (tree, d) = Parser::parse_with_diagnostics(src);
            let ast = format!("{tree:?}");
            assert!(ast.contains(text), "{src:?}: {ast}");
            assert_eq!(d.len(), 1, "{src:?}: {d:?}");
        }
    }

    #[test]
    fn diagnostics_have_line_and_column() {
        let d = diags("eins\nzwei _drei\n\nvier");
        assert_eq!(d, vec![Diagnostic { line: 2, col: 6, message: "unclosed italic '_', taken as text".into(), file: None }]);
        let d = diags("äöü [x");
        assert_eq!((d[0].line, d[0].col), (1, 5));
    }

    #[test]
    fn closed_constructs_give_no_diagnostics() {
        for src in ["_a_ *b* **c** \"d\" {e} ^(f) >(g) [h](i) [j](#k) `l` ![m](n) \\{red}o",
                    "---\ntitle: T\n---\n\n# H/anchor/\n%Text\n\n- a\n  - b\n"] {
            assert_eq!(diags(src), vec![], "{src}");
        }
    }

    #[test]
    fn dash_line_without_meta_data() {
        // below a line of text it makes that a heading, else it is a rule
        let (tree, d) = Parser::parse_with_diagnostics("text\n---\nmore\n\n---\n");
        assert!(format!("{tree:?}").contains("Heading(Literal(\"text\"), 1") && format!("{tree:?}").contains("Rule"), "{tree:?}");
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn drop_cap_takes_a_whole_utf8_letter() {
        assert!(parse_to_ast("%Über").contains("DropCap('Ü', 2)"));
        let (tree, d) = Parser::parse_with_diagnostics("% x");
        assert!(format!("{tree:?}").contains("Literal(\"%\")"));
        assert_eq!(d.len(), 1);
    }

    /// the look ahead tables answer as the scans they replaced did, at
    /// every position of random inputs made of what they look at
    #[test]
    fn lookahead_answers_as_the_scans_did() {
        fn closes_scan(input: &[u8], from: usize, char: u8) -> bool {
            let rest = &input[from..];
            for (i, &c) in rest.iter().enumerate() {
                if c == char {
                    return true;
                }
                if c == b'\n' && rest.get(i + 1) == Some(&b'\n') {
                    return false;
                }
            }
            false
        }
        fn balanced_scan(input: &[u8], from: usize) -> Option<usize> {
            let mut depth = 1;
            for (i, &c) in input.iter().enumerate().skip(from) {
                match c {
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(i);
                        }
                    }
                    b'\n' if input.get(i + 1) == Some(&b'\n') => return None,
                    _ => {}
                }
            }
            None
        }
        let alphabet = b"(){}_x\n\n";
        let mut r: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..3000 {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            let len = (r % 40) as usize;
            let input: Vec<u8> = (0..len)
                .map(|k| alphabet[((r >> (k % 50)) as usize ^ k * 7) % alphabet.len()])
                .collect();
            let ahead = super::Lookahead::new(&input);
            for from in 0..=input.len() {
                for &c in b"(){}_x\n" {
                    assert_eq!(ahead.closes(&input, from, c), closes_scan(&input, from, c), "{input:?} {from} {c}");
                }
                assert_eq!(ahead.balanced(&input, from), balanced_scan(&input, from), "{input:?} {from}");
            }
        }
    }

    #[test]
    fn nested_parentheses() {
        assert_eq!(
            parse_to_ast("a^(b (c) d) e"),
            "Document(Cat(Cat(Literal(\"a\"), Footnote(Cat(Cat(Literal(\"b \"), Cat(Cat(Literal(\"(\"), Literal(\"c\")), Literal(\")\"))), Literal(\" d\")))), Literal(\" e\")))"
        );
        assert!(parse_to_ast("[w](https://x.org/F_(b)) z").contains("Literal(\"https://x.org/F_(b)\")"));
        assert!(diags("x >(a (b) c) y").is_empty());
    }

    #[test]
    fn crlf_input() {
        assert_eq!(parse_to_ast("a\r\n\r\nb"), parse_to_ast("a\n\nb"));
    }

    #[test]
    fn unclosed_backtick_is_literal() {
        // these used to panic with "expecting '`' but hit EOF"
        assert!(parse_to_ast("a `b").contains("EscapeLit(\"`\")"));
        let ast = parse_to_ast("a `b\n\nc `d` e\n");
        assert!(ast.contains("EscapeLit(\"`\")"), "{ast}");
        assert!(ast.contains("InlineCode(Literal(\"d\"))"), "{ast}");
        parse_to_ast("```rust");
        parse_to_ast("`");
    }

    #[test]
    fn heading_with_slash_is_not_an_anchor() {
        // these used to panic: the parser searched to EOF for a closing '/'
        assert_eq!(
            parse_to_ast("### CI / CD"),
            "Document(Heading(Literal(\"CI / CD\"), 2, \"\"))"
        );
        assert!(parse_to_ast("# A / B\n\ntext with a/slash/ in it\n").contains("Literal(\"A / B\"), 0, \"\")"));
        assert!(parse_to_ast("# Title/anchor/ \n").contains("Literal(\"Title\"), 0, \"anchor\")"));
    }

    #[test]
    fn heading_with_named_anchor() {
        assert_eq!(
            parse_to_ast("# Title/anchor/\n"),
            "Document(Cat(Cat(Heading(Literal(\"Title\"), 0, \"anchor\"), VSpace), LineBreak))"
        );
    }

    // --- Lists (unordered with *) ---

    #[test]
    fn list_single_item_star() {
        assert_eq!(
            parse_to_ast("* item\n"),
            "Document(List(Cat(Empty, ListItem(Cat(Empty, Literal(\"item\")), 0)), 0))"
        );
    }

    #[test]
    fn list_two_items_star() {
        assert_eq!(
            parse_to_ast("* a\n* b\n"),
            "Document(List(Cat(Cat(Empty, ListItem(Cat(Empty, Literal(\"a\")), 0)), ListItem(Cat(Empty, Literal(\"b\")), 0)), 0))"
        );
    }

    #[test]
    fn list_single_item_dash() {
        assert_eq!(
            parse_to_ast("- item\n"),
            "Document(List(Cat(Empty, ListItem(Cat(Empty, Literal(\"item\")), 0)), 0))"
        );
    }

    #[test]
    fn list_nested() {
        assert_eq!(
            parse_to_ast("* outer\n  * inner\n"),
            "Document(List(Cat(Cat(Empty, ListItem(Cat(Empty, Literal(\"outer\")), 0)), List(Cat(Empty, ListItem(Cat(Empty, Literal(\"inner\")), 1)), 1)), 0))"
        );
    }

    #[test]
    fn list_multiline_item() {
        assert_eq!(
            parse_to_ast("* line one\n  continues\n"),
            "Document(List(Cat(Empty, ListItem(Cat(Cat(Cat(Empty, Literal(\"line one\")), Literal(\"\\n\")), Literal(\"continues\")), 0)), 0))"
        );
    }

    // --- Inline code ---

    #[test]
    fn inline_code() {
        assert_eq!(
            parse_to_ast("`foo`"),
            "Document(InlineCode(Literal(\"foo\")))"
        );
    }

    #[test]
    fn inline_code_dot_prefix() {
        // a backtick-code starting with '.' must escape the dot
        assert_eq!(
            parse_to_ast("`.PP`"),
            "Document(InlineCode(Literal(\".PP\")))"
        );
    }

    // --- Code block ---

    #[test]
    fn code_block_plain() {
        assert_eq!(
            parse_to_ast("```\nhello\n```\n"),
            "Document(Cat(CodeBlock(Empty, PreformattedLiteral(\"hello\\n\")), LineBreak))"
        );
    }

    #[test]
    fn code_block_with_type() {
        assert_eq!(
            parse_to_ast("```rust\nfn f() {}\n```\n"),
            "Document(Cat(CodeBlock(Literal(\"rust\"), PreformattedLiteral(\"fn f() {}\\n\")), LineBreak))"
        );
    }

    // --- Links ---

    #[test]
    fn hyperlink() {
        assert_eq!(
            parse_to_ast("[text](http://example.com)"),
            "Document(HyperRef(Literal(\"text\"), Literal(\"http://example.com\")))"
        );
    }

    #[test]
    fn internal_link() {
        assert_eq!(
            parse_to_ast("[text](#anchor)"),
            "Document(DocRef(\"anchor\", Literal(\"text\")))"
        );
    }

    #[test]
    fn bare_brackets_not_link() {
        assert_eq!(
            parse_to_ast("[not a link]"),
            "Document(Cat(Cat(Literal(\"[\"), Literal(\"not a link\")), Literal(\"]\")))"
        );
    }

    // --- Images ---

    #[test]
    fn image_basic() {
        assert_eq!(
            parse_to_ast("![caption](path/to/img.png)"),
            "Document(Image(Literal(\"caption\"), Literal(\"path/to/img.png\"), Empty))"
        );
    }

    #[test]
    fn image_with_size() {
        assert_eq!(
            parse_to_ast("![alt|200x150](img.png)"),
            "Document(Image(Literal(\"alt\"), Literal(\"img.png\"), ImageSizeSpec(Literal(\"200\"), Literal(\"150\"))))"
        );
    }

    #[test]
    fn bang_without_bracket_is_literal() {
        assert_eq!(
            parse_to_ast("!hello"),
            "Document(Cat(Literal(\"!\"), Literal(\"hello\")))"
        );
    }

    // --- Footnote / sidenotes / chapter marks ---

    #[test]
    fn footnote() {
        assert_eq!(
            parse_to_ast("^(note text)"),
            "Document(Footnote(Literal(\"note text\")))"
        );
    }

    #[test]
    fn caret_without_paren_is_literal() {
        assert_eq!(
            parse_to_ast("^x"),
            "Document(Cat(Literal(\"^\"), Literal(\"x\")))"
        );
    }

    #[test]
    fn right_sidenote() {
        assert_eq!(
            parse_to_ast(">(side)\n"),
            "Document(Cat(RightSidenote(Literal(\"side\")), LineBreak))"
        );
    }

    #[test]
    fn chapter_mark() {
        assert_eq!(
            parse_to_ast(">>(1)\n"),
            "Document(ChapterMark(Literal(\"1\")))"
        );
    }

    #[test]
    fn gt_without_paren_is_literal() {
        assert_eq!(
            parse_to_ast("a>x"),
            "Document(Cat(Cat(Literal(\"a\"), Literal(\">\")), Literal(\"x\")))"
        );
    }

    // --- Formatting: bold, italic, small caps ---

    #[test]
    fn bold() {
        assert_eq!(
            parse_to_ast("**bold**"),
            "Document(Bold(Literal(\"bold\")))"
        );
    }

    #[test]
    fn italic() {
        assert_eq!(
            parse_to_ast("_italic_"),
            "Document(Italic(Literal(\"italic\")))"
        );
    }

    #[test]
    fn small_caps() {
        assert_eq!(
            parse_to_ast("{sc}"),
            "Document(SmallCaps(Literal(\"sc\")))"
        );
    }

    // --- Pass-through ---

    #[test]
    fn pass_through() {
        assert_eq!(
            parse_to_ast("//pagebreak"),
            "Document(PassThrough(\"pagebreak\"))"
        );
    }

    #[test]
    fn pass_through_keeps_digits() {
        // the old-style figure step must not touch a command
        let tree = crate::process::canonicalize::new(true).process(Parser::parse("//.SP 2v\n"));
        assert!(format!("{tree:?}").contains("PassThrough(\".SP 2v\")"), "{tree:?}");
    }

    #[test]
    fn single_slash_is_literal() {
        assert_eq!(
            parse_to_ast("/x"),
            "Document(Cat(Literal(\"/\"), Literal(\"x\")))"
        );
    }

    // --- Metadata block ---

    #[test]
    fn metadata_block() {
        assert_eq!(
            parse_to_ast("---\ntitle: My Doc\n---\n"),
            "Document(MetaDataBlock(Cat(Empty, MetaDataItem(\"title\", \"My Doc\"))))"
        );
    }

    // --- Paragraphs and line breaks ---

    #[test]
    fn double_newline_produces_paragraph() {
        assert_eq!(
            parse_to_ast("a\n\nb"),
            "Document(Cat(Cat(Literal(\"a\"), Cat(LineBreak, Paragraph)), Literal(\"b\")))"
        );
    }

    #[test]
    fn single_newline_is_linebreak() {
        assert_eq!(
            parse_to_ast("a\nb"),
            "Document(Cat(Cat(Literal(\"a\"), LineBreak), Literal(\"b\")))"
        );
    }

    // --- Color spec ---

    #[test]
    fn color_spec() {
        assert_eq!(
            parse_to_ast("\\{red}"),
            "Document(Color(Literal(\"red\")))"
        );
    }

    #[test]
    fn backslash_without_brace_is_literal() {
        assert_eq!(
            parse_to_ast("\\x"),
            "Document(Cat(Literal(\"\\\\\"), Literal(\"x\")))"
        );
    }
}
