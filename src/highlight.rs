//! Which parts of a code block are keywords, strings, comments and numbers,
//! for their colors. It goes by words and signs alone and does not know what the
//! code means: what it cannot be sure of (types, the names of functions) stays
//! as it is. In time linear in the code, whatever is in it.

use std::ops::{Range, RangeInclusive};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Keyword,
    String,
    Comment,
    Number,
    /// lines of a diff
    Added,
    Removed,
}

pub const KINDS: usize = 6;

/// what they are called in a style sheet, in the order of [`Kind`]
pub const NAMES: [&str; KINDS] = ["keyword", "string", "comment", "number", "added", "removed"];

/// the colors where a style sheet has none: on a light ground, and on a dark one
pub const LIGHT: [&str; KINDS] = ["#9B2C4A", "#4F7012", "#707070", "#0F6A8F", "#35701F", "#A32A2A"];
pub const DARK: [&str; KINDS] = ["#F08CA6", "#A9CC6A", "#9AA0A8", "#7CC4E0", "#8FD08F", "#F29A9A"];

/// behind lines that stand out
pub const MARKED: [&str; 2] = ["#FFF0BF", "#4A4526"];

/// the colors of a web page's code on a ground that the style sheet gives it
#[must_use]
pub fn page_css(dark: bool) -> String {
    let colors = if dark { DARK } else { LIGHT };
    let mut out = String::from("pre {");
    for (name, color) in NAMES.iter().zip(colors) {
        out.push_str(&format!(" --code-{name}: {color};"));
    }
    out.push_str(&format!(" --code-marked: {}; }}\n", MARKED[usize::from(dark)]));
    out
}

/// what stands in braces after a code block's language, `{3,5-7,numbers}`:
/// the lines that stand out, from 1, and the number of the first line. None
/// if it is anything else.
fn braces(info: &str) -> Option<(Vec<RangeInclusive<usize>>, Option<usize>)> {
    let (list, _) = info.split_once('{')?.1.split_once('}')?;
    let (mut lines, mut numbers) = (Vec::new(), None);
    for p in list.split(',').map(str::trim) {
        if let Some(n) = p.strip_prefix("numbers") {
            numbers = Some(if n.is_empty() { 1 } else { n.trim_start().strip_prefix('=')?.trim().parse().ok().filter(|n| *n < 1_000_000)? });
            continue;
        }
        let (from, to) = p.split_once('-').unwrap_or((p, p));
        lines.push(from.trim().parse().ok()?..=to.trim().parse().ok()?);
    }
    Some((lines, numbers))
}

/// the lines that `{3,5-7}` after a code block's language has stand out, from 1
#[must_use]
pub fn lines(info: &str) -> Vec<RangeInclusive<usize>> {
    braces(info).unwrap_or_default().0
}

/// the number of the first line, if the lines have numbers: `{numbers}`, `{numbers=20}`
#[must_use]
pub fn numbers(info: &str) -> Option<usize> {
    braces(info)?.1
}

/// the language alone
#[must_use]
pub fn language(info: &str) -> &str {
    let name = info.split(char::is_whitespace).next().unwrap_or("");
    if braces(info).is_none() { name } else { name.split('{').next().unwrap_or("") }
}

pub type Marks = Vec<(Range<usize>, Kind)>;

struct Lang {
    names: &'static [&'static str],
    keywords: &'static [&'static str],
    /// (SQL)
    any_case: bool,
    /// to the end of the line
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    /// what opens and closes a string, whether `\` escapes in it, and whether
    /// it may go over several lines; longer ones first
    strings: &'static [(&'static str, bool, bool)],
    /// signs that belong to a word
    word: &'static [u8],
    special: Special,
}

#[derive(PartialEq, Clone, Copy)]
enum Special {
    None,
    Rust,
    JavaScript,
    C,
    Shell,
    /// a name before `:` or `=` is a keyword
    Keys,
    Css,
}

const DOUBLE: (&str, bool, bool) = ("\"", true, false);
const SINGLE: (&str, bool, bool) = ("'", true, false);
const C_COMMENT: Option<(&str, &str)> = Some(("/*", "*/"));

const LANGS: &[Lang] = &[
    Lang {
        names: &["rust", "rs"],
        keywords: &[
            "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while",
        ],
        any_case: false,
        line: &["//"],
        block: C_COMMENT,
        strings: &[("\"", true, true)],
        word: b"",
        special: Special::Rust,
    },
    Lang {
        names: &["python", "py", "python3"],
        keywords: &[
            "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
        ],
        any_case: false,
        line: &["#"],
        block: None,
        strings: &[("\"\"\"", true, true), ("'''", true, true), DOUBLE, SINGLE],
        word: b"",
        special: Special::None,
    },
    Lang {
        names: &["javascript", "js", "jsx", "mjs", "typescript", "ts", "tsx"],
        keywords: &[
            "abstract", "as", "async", "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for", "from", "function", "if", "implements", "import", "in", "instanceof", "interface", "let", "new", "null", "of", "private", "protected", "public", "readonly", "return", "static", "super", "switch", "this", "throw", "true", "try", "type", "typeof", "undefined", "var", "void", "while", "with", "yield",
        ],
        any_case: false,
        line: &["//"],
        block: C_COMMENT,
        strings: &[DOUBLE, SINGLE, ("`", true, true)],
        word: b"$",
        special: Special::JavaScript,
    },
    Lang {
        names: &["java"],
        keywords: &[
            "abstract", "assert", "boolean", "break", "byte", "case", "catch", "char", "class", "continue", "default", "do", "double", "else", "enum", "extends", "false", "final", "finally", "float", "for", "if", "implements", "import", "instanceof", "int", "interface", "long", "native", "new", "null", "package", "private", "protected", "public", "record", "return", "short", "static", "super", "switch", "synchronized", "this", "throw", "throws", "true", "try", "var", "void", "volatile", "while",
        ],
        any_case: false,
        line: &["//"],
        block: C_COMMENT,
        strings: &[("\"\"\"", true, true), DOUBLE, SINGLE],
        word: b"",
        special: Special::None,
    },
    Lang {
        names: &["c", "h", "cpp", "c++", "cc", "cxx", "hpp"],
        keywords: &[
            "auto", "bool", "break", "case", "catch", "char", "class", "const", "constexpr", "continue", "default", "delete", "do", "double", "else", "enum", "extern", "false", "float", "for", "goto", "if", "inline", "int", "long", "namespace", "new", "noexcept", "nullptr", "operator", "override", "private", "protected", "public", "register", "return", "short", "signed", "sizeof", "static", "struct", "switch", "template", "this", "throw", "true", "try", "typedef", "typename", "union", "unsigned", "using", "virtual", "void", "volatile", "while",
        ],
        any_case: false,
        line: &["//"],
        block: C_COMMENT,
        strings: &[DOUBLE, SINGLE],
        word: b"",
        special: Special::C,
    },
    Lang {
        names: &["go", "golang"],
        keywords: &[
            "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "false", "for", "func", "go", "goto", "if", "import", "interface", "map", "nil", "package", "range", "return", "select", "struct", "switch", "true", "type", "var",
        ],
        any_case: false,
        line: &["//"],
        block: C_COMMENT,
        strings: &[DOUBLE, SINGLE, ("`", false, true)],
        word: b"",
        special: Special::None,
    },
    Lang {
        names: &["sh", "bash", "shell", "zsh", "fish"],
        keywords: &["and", "begin", "case", "do", "done", "elif", "else", "end", "esac", "exit", "export", "fi", "for", "function", "if", "in", "local", "not", "or", "return", "select", "set", "switch", "then", "until", "while"],
        any_case: false,
        line: &["#"],
        block: None,
        strings: &[("\"", true, true), ("'", false, true)],
        word: b"-./:@%+=~",
        special: Special::Shell,
    },
    Lang {
        names: &["sql", "postgresql", "postgres", "mysql", "sqlite", "plpgsql"],
        keywords: &[
            "add", "all", "alter", "and", "as", "asc", "begin", "between", "by", "cascade", "case", "check", "column", "commit", "constraint", "create", "cross", "default", "delete", "desc", "distinct", "drop", "else", "end", "except", "exists", "false", "foreign", "from", "full", "group", "having", "if", "in", "index", "inner", "insert", "intersect", "into", "is", "join", "key", "left", "like", "limit", "not", "null", "offset", "on", "or", "order", "outer", "over", "partition", "primary", "references", "returning", "right", "rollback", "select", "set", "table", "then", "true", "union", "unique", "update", "using", "values", "view", "when", "where", "with",
        ],
        any_case: true,
        line: &["--"],
        block: C_COMMENT,
        strings: &[("'", false, true), ("\"", false, false)],
        word: b"",
        special: Special::None,
    },
    Lang {
        names: &["json", "jsonc", "json5"],
        keywords: &["false", "null", "true"],
        any_case: false,
        line: &["//"],
        block: C_COMMENT,
        strings: &[DOUBLE],
        word: b"",
        special: Special::Keys,
    },
    Lang {
        names: &["yaml", "yml"],
        keywords: &["false", "null", "true"],
        any_case: false,
        line: &["#"],
        block: None,
        strings: &[DOUBLE, ("'", false, false)],
        word: b"-./@+",
        special: Special::Keys,
    },
    Lang {
        names: &["toml"],
        keywords: &["false", "true"],
        any_case: false,
        line: &["#"],
        block: None,
        strings: &[("\"\"\"", true, true), ("'''", false, true), DOUBLE, ("'", false, false)],
        word: b"-.",
        special: Special::Keys,
    },
    Lang {
        names: &["css", "scss"],
        keywords: &[],
        any_case: false,
        line: &[],
        block: C_COMMENT,
        strings: &[DOUBLE, SINGLE],
        word: b"-@",
        special: Special::Css,
    },
];

/// the parts of `src` that have a color, in order; none for a language that is not known
#[must_use]
pub fn marks(lang: &str, src: &str) -> Marks {
    // (`rust,ignore`, `{.python}`)
    let name = lang.trim_start_matches(['{', '.', ' ']);
    let name = name.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '+' | '#' | '-')).next().unwrap_or("").to_ascii_lowercase();
    match name.as_str() {
        "" => Vec::new(),
        "diff" | "patch" => diff(src),
        "markdown" | "md" => markdown(src),
        "bibtex" | "bib" | "biblatex" => bibtex(src),
        "html" | "xml" | "svg" | "xhtml" => markup(src),
        name => LANGS.iter().find(|l| l.names.contains(&name)).map_or_else(Vec::new, |l| words(l, src)),
    }
}

fn diff(src: &str) -> Marks {
    let mut out = Vec::new();
    let mut at = 0;
    for line in src.split_inclusive('\n') {
        let kind = match line.as_bytes()[0] {
            _ if line.starts_with("+++") || line.starts_with("---") => Some(Kind::Comment),
            b'+' => Some(Kind::Added),
            b'-' => Some(Kind::Removed),
            b'@' => Some(Kind::Keyword),
            _ if line.starts_with("diff ") || line.starts_with("index ") => Some(Kind::Comment),
            _ => None,
        };
        if let Some(kind) = kind {
            out.push((at..at + line.trim_end().len(), kind));
        }
        at += line.len();
    }
    out
}

/// Markdown with mato's own marks: headings, commands and the marks of
/// lists, notes and the like are keywords, code and addresses strings, and
/// emphasized text has the color of numbers
fn markdown(src: &str) -> Marks {
    let mut out = Vec::new();
    let line_at = |at: usize| &src[at..at + src[at..].find('\n').unwrap_or(src.len() - at)];
    let mut at = 0;
    // the meta data
    if line_at(0).trim_end() == "---" {
        if let Some(n) = src[3..].find("\n---") {
            out.push((0..3, Kind::Comment));
            out.extend(marks("yaml", &src[3..3 + n]).into_iter().map(|(r, k)| (r.start + 3..r.end + 3, k)));
            out.push((3 + n + 1..3 + n + 4, Kind::Comment));
            at = 3 + n + 4;
        }
    }
    // where the paragraph that goes on here started
    let mut para = at;
    while at < src.len() {
        let line = line_at(at);
        let text = line.trim();
        let from = at + line.len() - line.trim_start().len();
        let next = (at + line.len() + 1).min(src.len());
        let hashes = text.bytes().take_while(|c| *c == b'#').count();
        let ticks = text.bytes().take_while(|c| *c == b'`').count();
        let whole = if (1..=6).contains(&hashes) && matches!(text.as_bytes().get(hashes), None | Some(b' ')) || text.starts_with("//") {
            Some(Kind::Keyword)
        } else if text.len() >= 3 && text.bytes().all(|c| matches!(c, b'-' | b'|' | b':' | b' ')) || text.len() >= 3 && text.bytes().all(|c| c == b'*') {
            Some(Kind::Comment)
        } else {
            None
        };
        if text.is_empty() || whole.is_some() {
            inline(src, para, at, &mut out);
            out.extend(whole.map(|k| (from..from + text.len(), k)));
            (at, para) = (next, next);
        } else if ticks >= 3 && !text[ticks..].contains('`') {
            inline(src, para, at, &mut out);
            out.push((from..from + text.len(), Kind::Comment));
            let mut end = next;
            while end < src.len() && !(line_at(end).trim().len() >= ticks && line_at(end).trim().bytes().all(|c| c == b'`')) {
                end = (end + line_at(end).len() + 1).min(src.len());
            }
            // (Markdown in Markdown is left at one level)
            let lang = language(text[ticks..].trim());
            if !matches!(lang, "markdown" | "md") {
                out.extend(marks(lang, &src[next..end]).into_iter().map(|(r, k)| (r.start + next..r.end + next, k)));
            }
            if end < src.len() {
                let close = line_at(end);
                let from = end + close.len() - close.trim_start().len();
                out.push((from..from + close.trim().len(), Kind::Comment));
                end = (end + close.len() + 1).min(src.len());
            }
            (at, para) = (end, end);
        } else if text.starts_with("<!--") {
            inline(src, para, at, &mut out);
            let end = src[from..].find("-->").map_or(src.len(), |n| from + n + 3);
            out.push((from..end, Kind::Comment));
            (at, para) = (end, end);
        } else {
            at = next;
        }
    }
    inline(src, para, src.len(), &mut out);
    out
}

/// the marks within a paragraph
fn inline(src: &str, from: usize, end: usize, out: &mut Marks) {
    let b = &src.as_bytes()[..end];
    let mut i = from;
    // the open parentheses: is it a note's?
    let mut open: Vec<bool> = Vec::new();
    // no emphasis with this mark, once, twice or three times, and no code ends any more
    let mut none = [[false; 3]; 3];
    let mut no_code = false;
    let word = |c: Option<&u8>| c.is_some_and(|c| c.is_ascii_alphanumeric() || *c >= 0x80);
    while i < end {
        let start = i == from || b[i - 1] == b'\n';
        if start {
            i += b[i..].iter().take_while(|c| **c == b' ' || **c == b'\t').count();
            let rest = &b[i..];
            let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            let mark = match rest.first() {
                Some(b'-' | b'*' | b'+') if matches!(rest.get(1), Some(b' ' | b'\t')) => 1,
                Some(b'>') if rest.get(1) != Some(&b'(') && !rest.starts_with(b">>(") => 1,
                Some(b':') if rest.get(1) == Some(&b' ') => 1,
                Some(b'%') => rest.iter().take_while(|c| **c == b'%').count(),
                _ if (1..10).contains(&digits) && matches!(rest.get(digits), Some(b'.' | b')')) && matches!(rest.get(digits + 1), Some(b' ')) => digits + 1,
                _ => 0,
            };
            if mark > 0 {
                out.push((i..i + mark, Kind::Keyword));
                i += mark;
                continue;
            }
            if i >= end {
                break;
            }
        }
        let rest = &b[i..];
        let c = b[i];
        let prev = i.checked_sub(1).filter(|p| *p >= from).map(|p| &b[p]);
        // what ends at a sign on the same line
        let to = |sign: u8| rest.iter().take(400).take_while(|c| **c != b'\n').position(|c| *c == sign);
        // (counted for these only: it would be slow for every character)
        let marks = matches!(c, b'`' | b'*' | b'_' | b'~');
        let run = if marks { rest.iter().take_while(|x| **x == c).count() } else { 1 };
        let part = match c {
            b'\\' if rest.get(1) == Some(&b'{') => to(b'}').map(|n| (n + 1, Kind::Keyword)),
            b'\\' => {
                i += 1 + src[i + 1..end].chars().next().map_or(0, char::len_utf8);
                continue;
            }
            b'`' if !no_code => {
                let mut at = run;
                let close = loop {
                    let Some(n) = memchr::memchr(b'`', &rest[at..]) else { break None };
                    let m = rest[at + n..].iter().take_while(|c| **c == b'`').count();
                    at += n + m;
                    if m == run {
                        break Some(at);
                    }
                };
                no_code = close.is_none();
                close.map(|n| (n, Kind::String))
            }
            b'*' | b'_' | b'~' if run <= 3 && (c != b'~' || run == 2) => {
                let failed = &mut none[usize::from(c == b'_') + 2 * usize::from(c == b'~')][run - 1];
                let opens = rest.get(run).is_some_and(|c| !c.is_ascii_whitespace()) && (c == b'*' || !word(prev));
                let mut at = run;
                let mut close = None;
                while opens && !*failed && close.is_none() {
                    let Some(n) = memchr::memchr(c, &rest[at..]) else { break };
                    let m = rest[at + n..].iter().take_while(|x| **x == c).count();
                    if m == run && !rest[at + n - 1].is_ascii_whitespace() && (c == b'*' || !word(rest.get(at + n + m))) {
                        close = Some(at + n + m);
                    }
                    at += n + m;
                }
                *failed |= opens && close.is_none();
                close.map(|n| (n, Kind::Number))
            }
            b'{' => to(b'}').filter(|n| *n > 1).map(|n| (n + 1, Kind::Number)),
            b'^' | b'<' | b'>' | b'#' if rest.get(1) == Some(&b'(') || rest.starts_with(b">>(") => {
                let n = if rest[1] == b'(' { 2 } else { 3 };
                open.push(true);
                Some((n, Kind::Keyword))
            }
            b'<' if rest.starts_with(b"<http") => to(b'>').map(|n| (n + 1, Kind::String)),
            b'(' => {
                // (a link's address)
                let address = if prev == Some(&b']') { to(b')') } else { None };
                if address.is_none() {
                    open.push(false);
                }
                address.map(|n| (n + 1, Kind::String))
            }
            b')' => (open.pop() == Some(true)).then_some((1, Kind::Keyword)),
            b'[' if matches!(rest.get(1), Some(b'^' | b'@')) => to(b']').map(|n| (n + 1, Kind::Keyword)),
            b'[' if start || matches!(prev, Some(b' ')) => to(b']').filter(|n| rest[*n..].starts_with(b"]: ")).map(|n| (rest.iter().take_while(|c| **c != b'\n').count(), n)).map(|(n, _)| (n, Kind::String)),
            b'@' if !word(prev) && word(rest.get(1)) => Some((1 + rest[1..].iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')).count(), Kind::Keyword)),
            b'|' => Some((1, Kind::Comment)),
            _ => None,
        };
        if let Some((n, kind)) = part {
            out.push((i..i + n, kind));
            i += n;
        } else {
            i += if marks { run } else { src[i..].chars().next().map_or(1, char::len_utf8) };
        }
    }
}

fn bibtex(src: &str) -> Marks {
    let b = src.as_bytes();
    let mut out = Marks::new();
    // how many braces are open around here
    let (mut i, mut depth) = (0, 0usize);
    while i < b.len() {
        let end = |f: &dyn Fn(u8) -> bool| b[i + 1..].iter().position(|c| !f(*c)).map_or(b.len(), |n| i + 1 + n);
        match b[i] {
            b'%' => {
                let to = end(&|c| c != b'\n');
                out.push((i..to, Kind::Comment));
                i = to;
            }
            b'@' if depth == 0 => {
                let to = end(&|c| c.is_ascii_alphabetic());
                let comment = src[i + 1..to].eq_ignore_ascii_case("comment");
                let to = if comment { end(&|c| c != b'\n') } else { to };
                out.push((i..to, if comment { Kind::Comment } else { Kind::Keyword }));
                i = to;
            }
            // the value of a field: `{...}` with braces in pairs, or `"..."`
            open @ (b'{' | b'"') if depth > 0 => {
                let mut inner = usize::from(open == b'{');
                let mut to = i + 1;
                while to < b.len() {
                    match b[to] {
                        b'{' => inner += 1,
                        b'}' => inner = inner.saturating_sub(1),
                        _ => {}
                    }
                    to += 1;
                    if inner == 0 && (open == b'{' || b[to - 1] == b'"') {
                        break;
                    }
                }
                out.push((i..to, Kind::String));
                i = to;
            }
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            c if c.is_ascii_digit() && depth > 0 && src[..i].trim_end_matches(' ').ends_with(['=', '#']) => {
                let to = end(&|c| c.is_ascii_digit());
                out.push((i..to, Kind::Number));
                i = to;
            }
            _ => i += 1,
        }
    }
    out
}

fn markup(src: &str) -> Marks {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(n) = memchr::memchr(b'<', &b[i..]) {
        i += n;
        if src[i..].starts_with("<!--") {
            let end = src[i..].find("-->").map_or(b.len(), |n| i + n + 3);
            out.push((i..end, Kind::Comment));
            i = end;
            continue;
        }
        let name = i + 1 + b[i + 1..].iter().take_while(|c| matches!(c, b'/' | b'!' | b'?')).count();
        let end = name + b[name..].iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b':' | b'_')).count();
        if end == name {
            i += 1;
            continue;
        }
        out.push((name..end, Kind::Keyword));
        i = end;
        while i < b.len() && b[i] != b'>' && b[i] != b'<' {
            if matches!(b[i], b'"' | b'\'') {
                let close = memchr::memchr(b[i], &b[i + 1..]).map_or(b.len(), |n| i + n + 2);
                out.push((i..close, Kind::String));
                i = close;
            } else {
                i += 1;
            }
        }
        // (what is in it is another language)
        let raw = &src[name..end];
        if matches!(raw, "script" | "style") && b[name - 1] == b'<' {
            i = src[i..].find("</").map_or(b.len(), |n| i + n);
        }
    }
    out
}

/// where the string that `open` opened before `from` ends
fn string_end(b: &[u8], from: usize, close: &[u8], escapes: bool, lines: bool) -> Option<usize> {
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'\\' if escapes => i += 2,
            b'\n' if !lines => return None,
            _ if b[i..].starts_with(close) => return Some(i + close.len()),
            _ => i += 1,
        }
    }
    // a string over several lines that is not closed goes to the end
    lines.then_some(b.len())
}

fn words(l: &Lang, src: &str) -> Marks {
    let b = src.as_bytes();
    let mut out: Marks = Vec::new();
    let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80 || l.word.contains(&c);
    let mut i = 0;
    // within `{}` (CSS)
    let mut depth = 0usize;
    // up to here nothing ends that this mark opens (the last one: a regular expression)
    let mut open = [0usize; 5];
    // the last byte that is not space, for `/` in JavaScript
    let mut before = b'\n';
    while i < b.len() {
        let c = b[i];
        let prev = if i == 0 { b'\n' } else { b[i - 1] };
        let rest = &src.as_bytes()[i..];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // comments
        let starts_line = l.line.iter().any(|m| rest.starts_with(m.as_bytes())) && (c != b'#' || l.special == Special::None || prev.is_ascii_whitespace());
        if starts_line {
            let end = memchr::memchr(b'\n', rest).map_or(b.len(), |n| i + n);
            out.push((i..end, Kind::Comment));
            i = end;
            continue;
        }
        if let Some((_, close)) = l.block.filter(|(o, _)| rest.starts_with(o.as_bytes())) {
            let end = comment_end(b, i + 2, close.as_bytes(), l.special == Special::Rust);
            out.push((i..end, Kind::Comment));
            i = end;
            continue;
        }
        // (a lifetime)
        if l.special == Special::Rust && c == b'\'' && char_end(src, i).is_none() {
            i += 1 + rest[1..].iter().take_while(|c| is_word(**c)).count();
            continue;
        }
        // strings
        let end = match l.special {
            Special::Rust if c == b'\'' => char_end(src, i),
            Special::Rust if c == b'r' || c == b'b' => raw_end(b, i).filter(|_| !is_word(prev)),
            Special::JavaScript if c == b'/' && i >= open[4] && b"(,=:[!&|?{};\n".contains(&before) => {
                let end = regex_end(b, i + 1);
                if end.is_none() {
                    open[4] = memchr::memchr(b'\n', rest).map_or(b.len(), |n| i + n);
                }
                end
            }
            Special::Keys if c == b'\'' && is_word(prev) => None,
            _ => l.strings.iter().position(|(m, ..)| rest.starts_with(m.as_bytes())).filter(|&n| i >= open[n]).and_then(|n| {
                let (m, escapes, lines) = l.strings[n];
                let end = string_end(b, i + m.len(), m.as_bytes(), escapes, lines);
                if end.is_none() {
                    open[n] = memchr::memchr(b'\n', rest).map_or(b.len(), |n| i + n);
                }
                end
            }),
        };
        if let Some(end) = end.map(|e| e.min(b.len())) {
            let key = l.special == Special::Keys && is_key(b, end);
            out.push((i..end, if key { Kind::Keyword } else { Kind::String }));
            before = b'"';
            i = end;
            continue;
        }
        if c == b'{' {
            depth += 1;
        } else if c == b'}' {
            depth = depth.saturating_sub(1);
        }
        // (`#include`, `[section]`)
        if l.special == Special::C && c == b'#' && before == b'\n' {
            let end = i + 1 + b[i + 1..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
            out.push((i..end, Kind::Keyword));
            i = end;
            continue;
        }
        if l.names[0] == "css" && c == b'#' && depth > 0 {
            let n = rest[1..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
            if matches!(n, 3 | 4 | 6 | 8) {
                out.push((i..i + n + 1, Kind::Number));
                i += n + 1;
                continue;
            }
        }
        let digits = c.is_ascii_digit() || c == b'-' && l.special == Special::Keys && rest.get(1).is_some_and(u8::is_ascii_digit);
        if digits && !is_word(prev) {
            let end = number_end(b, i, l.special == Special::C);
            // (a date, a version or a path is no number)
            let whole = !l.word.is_empty() && l.special != Special::Css;
            if !(whole && b.get(end).is_some_and(|&c| is_word(c)) || prev == b'.' && i > 1 && is_word(b[i - 2])) {
                out.push((i..end, Kind::Number));
                before = b'0';
                i = end;
                continue;
            }
        }
        if is_word(c) {
            let end = i + rest.iter().take_while(|c| is_word(**c)).count();
            let word = &src[i..end];
            let known = if l.any_case { l.keywords.contains(&word.to_ascii_lowercase().as_str()) } else { l.keywords.contains(&word) };
            let keyword = match l.special {
                Special::Css => word.starts_with('@') || depth > 0 && is_property(b, end),
                Special::Keys => is_key(b, end) || known && !b.get(end).is_some_and(|c| *c == b' ' && l.names[0] == "yaml" && !ends_value(b, end)),
                _ => known && prev != b'.',
            };
            if keyword {
                out.push((i..end, Kind::Keyword));
            }
            // (after `return` comes a value)
            before = if word == "return" { b'(' } else { b'a' };
            i = end;
            // the rest of a value in YAML is text
            continue;
        }
        before = c;
        i += 1;
        while !src.is_char_boundary(i) {
            i += 1;
        }
        if c == b'\n' {
            before = c;
        }
    }
    out
}

/// `:` or `=` comes next: this was a name
fn is_key(b: &[u8], end: usize) -> bool {
    let n = b[end..].iter().take_while(|c| matches!(c, b' ' | b'\t')).count();
    match b.get(end + n) {
        Some(b':') => b.get(end + n + 1).is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'"' | b'{' | b'[' | b'0'..=b'9')),
        Some(b'=') => true,
        _ => false,
    }
}

fn ends_value(b: &[u8], end: usize) -> bool {
    let n = b[end..].iter().take_while(|c| matches!(c, b' ' | b'\t')).count();
    matches!(b.get(end + n), None | Some(b'\n' | b'#' | b',' | b']' | b'}'))
}

/// a property's `:`, and not that of `a:hover {`
fn is_property(b: &[u8], end: usize) -> bool {
    let n = b[end..].iter().take_while(|c| matches!(c, b' ' | b'\t')).count();
    if b.get(end + n) != Some(&b':') {
        return false;
    }
    // (a long line is not searched for each of its words)
    let rest = &b[end + n..b.len().min(end + n + 400)];
    !matches!(rest.iter().find(|c| matches!(c, b';' | b'}' | b'{' | b'\n')), Some(b'{'))
}

fn comment_end(b: &[u8], from: usize, close: &[u8], nested: bool) -> usize {
    let mut level = 1;
    let mut i = from;
    while i < b.len() {
        if b[i..].starts_with(close) {
            i += close.len();
            level -= 1;
            if level == 0 {
                return i;
            }
        } else if nested && b[i..].starts_with(b"/*") {
            i += 2;
            level += 1;
        } else {
            i += 1;
        }
    }
    b.len()
}

/// `'x'` or `'\n'`, and not the `'a` of a lifetime
fn char_end(src: &str, i: usize) -> Option<usize> {
    let b = src.as_bytes();
    if b.get(i + 1) == Some(&b'\\') {
        let end = b[(i + 3).min(b.len())..].iter().take(12).position(|c| *c == b'\'')?;
        return Some(i + 3 + end + 1);
    }
    let c = src[i + 1..].chars().next()?;
    let end = i + 1 + c.len_utf8();
    (c != '\'' && b.get(end) == Some(&b'\'')).then_some(end + 1)
}

/// `r"…"`, `r#"…"#`, `br"…"`, `b"…"`
fn raw_end(b: &[u8], i: usize) -> Option<usize> {
    let mut at = i;
    if b[at] == b'b' {
        at += 1;
        if b.get(at) == Some(&b'"') {
            return string_end(b, at + 1, b"\"", true, true);
        }
    }
    if b.get(at) != Some(&b'r') {
        return None;
    }
    let hashes = b[at + 1..].iter().take_while(|c| **c == b'#').count();
    if b.get(at + 1 + hashes) != Some(&b'"') {
        return None;
    }
    let mut from = at + 2 + hashes;
    while let Some(n) = memchr::memchr(b'"', &b[from..]) {
        from += n + 1;
        if b[from..].iter().take(hashes).filter(|c| **c == b'#').count() == hashes {
            return Some(from + hashes);
        }
    }
    Some(b.len())
}

fn regex_end(b: &[u8], from: usize) -> Option<usize> {
    let mut set = false;
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'\n' => return None,
            b'\\' => i += 1,
            b'[' => set = true,
            b']' => set = false,
            b'/' if !set => {
                i += 1;
                return Some(i + b[i..].iter().take_while(|c| c.is_ascii_alphabetic()).count());
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn number_end(b: &[u8], from: usize, ticks: bool) -> usize {
    let mut i = from + usize::from(b[from] == b'-');
    let hex = b[i..].starts_with(b"0x");
    while i < b.len() {
        let next = b.get(i + 1).copied().unwrap_or(b' ');
        match b[i] {
            c if c.is_ascii_alphanumeric() || c == b'_' => {
                if !hex && matches!(c, b'e' | b'E') && matches!(next, b'+' | b'-') {
                    i += 1;
                }
            }
            b'.' if next.is_ascii_digit() => {}
            b'%' => return i + 1,
            b'\'' if ticks && next.is_ascii_digit() => {}
            _ => break,
        }
        i += 1;
    }
    i.min(b.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the marked parts, each with the first letter of its kind
    fn seen(lang: &str, src: &str) -> String {
        let of = |k: Kind| NAMES[k as usize].chars().next().unwrap();
        marks(lang, src).into_iter().map(|(r, k)| format!("{}:{}", of(k), &src[r])).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_bibliography() {
        assert_eq!(seen("bibtex", "% old\n@book{knuth84, title = {The {\\TeX}book}, year = 1984,\n note = \"a } b\" # {c}}\n@comment{x}\nfree 1"), "c:% old k:@book s:{The {\\TeX}book} n:1984 s:\"a } b\" # {c}}\n@comment{x}\nfree 1".replace("\"a } b\" # {c}}\n@comment{x}\nfree 1", "\"a } b\" s:{c} c:@comment{x}"));
        for bad in ["@", "@book{", "@book{a, b = {", "@book{a, b = \"", "}}}", "{\"", "@book{ü, t = {ä}"] {
            marks("bibtex", bad).iter().for_each(|(r, _)| assert!(bad.is_char_boundary(r.start) && bad.is_char_boundary(r.end)));
        }
    }

    #[test]
    fn numbers_of_the_lines() {
        assert_eq!((numbers("rust {numbers}"), language("rust {numbers}")), (Some(1), "rust"));
        assert_eq!((numbers("c{2,numbers=40}"), language("c{2,numbers=40}"), lines("c{2,numbers=40}")), (Some(40), "c", vec![2..=2]));
        for none in ["rust {number}", "rust {numbers=x}", "rust {numbers 3}", "rust", "{numbers=99999999999999999999}"] {
            assert_eq!(numbers(none), None, "{none}");
        }
    }

    #[test]
    fn languages() {
        for (lang, src, parts) in [
            ("rust", "let a: &'static str = \"x\\\"y\"; // no", "k:let s:\"x\\\"y\" c:// no"),
            ("rust", "'a' '\\n' <'a> r#\"q\"q\"# 1..5 0xFFu8 x.0 1.5e-3", "s:'a' s:'\\n' s:r#\"q\"q\"# n:1 n:5 n:0xFFu8 n:1.5e-3"),
            ("rust,ignore", "/* a /* b */ c */ fn", "c:/* a /* b */ c */ k:fn"),
            ("rust", "self.type_ x.type letter", "k:self"),
            ("python", "def f(x):\n    '''a\n    b'''\n    return 'it' # c", "k:def s:'''a\n    b''' k:return s:'it' c:# c"),
            ("js", "const r = /[/\"]+/g; a / b / c; `x\n${y}`", "k:const s:/[/\"]+/g s:`x\n${y}`"),
            ("cpp", "#include <a>\nint n = 1'000; // x", "k:#include k:int n:1'000 c:// x"),
            ("go", "func f() string { return `a\\` }", "k:func k:return s:`a\\`"),
            ("sh", "for f in *.md; do echo \"$f\" --for x#y; done # all", "k:for k:in k:do s:\"$f\" k:done c:# all"),
            ("sql", "SELECT a FROM t WHERE b = 'it''s' -- x", "k:SELECT k:FROM k:WHERE s:'it' s:'s' c:-- x"),
            ("json", "{\"a\": [1, -2.5, true, \"b\"]}", "k:\"a\" n:1 n:-2.5 k:true s:\"b\""),
            ("yaml", "a-b: 12 # c\nd: don't\ne: 2026-12-23\nf: \"x\"", "k:a-b n:12 c:# c k:d k:e k:f s:\"x\""),
            ("toml", "[x]\na = 1\nb = \"c\"", "k:a n:1 k:b s:\"c\""),
            ("css", "a:hover { color: #fff; margin: 1.5em 0 } /* x */", "k:color n:#fff k:margin n:1.5em n:0 c:/* x */"),
            ("html", "<!-- a --><p class=\"b\">c</p> 1 < 2", "c:<!-- a --> k:p s:\"b\" k:p"),
            ("diff", "--- a\n+++ b\n@@ 1 @@\n-x\n+y\n z", "c:--- a c:+++ b k:@@ 1 @@ r:-x a:+y"),
            ("md", "# A *b*\n\n- *a* `b*` **c**\n  2. x", "k:# A *b* k:- n:*a* s:`b*` n:**c** k:2."),
            ("md", "---\ntitle: x\n---\n\n%It is^(a *b* (c)) >(d) \\*e*", "c:--- k:title c:--- k:% k:^( n:*b* k:) k:>( k:)"),
            ("md", "[a](b) ![c](d) [@e, 1] @f a@g [h]\n\n[i]: j", "s:(b) s:(d) k:[@e, 1] k:@f s:[i]: j"),
            ("markdown", "| a | b |\n|:--|--|\n\n//toc\n\n> {Sm} snake_case_x\n>>(M)", "c:| c:| c:| c:|:--|--| k://toc k:> n:{Sm} k:>>( k:)"),
            ("md", "```rust\nlet a;\n```\n<!-- x -->\n_a\nb_", "c:```rust k:let c:``` c:<!-- x --> n:_a\nb_"),
            ("text", "if \"a\"", ""),
            ("", "if \"a\"", ""),
        ] {
            assert_eq!(seen(lang, src), parts, "{lang}: {src}");
        }
    }

    #[test]
    fn lines_that_stand_out() {
        assert_eq!(lines("rust {3,5-7}"), [3..=3, 5..=7]);
        assert_eq!(lines("{ 1 , 2 - 4 }"), [1..=1, 2..=4]);
        for none in ["rust", "{.python}", "rust {", "a {x}", "{}", "{1,}", "{99999999999999999999999}"] {
            assert!(lines(none).is_empty(), "{none}");
        }
        assert_eq!((language("rust {3}"), language("rust{3}"), language("{3}"), language("rust,x y")), ("rust", "rust", "", "rust,x"));
    }

    /// the page's colors are those of the PDF
    #[test]
    fn default_css_has_the_same_colors() {
        let css = include_str!("render/html/default.css");
        for (i, name) in NAMES.iter().enumerate() {
            assert_eq!(css.matches(&format!("--code-{name}: {};", LIGHT[i])).count(), 2, "{name}");
            assert_eq!(css.matches(&format!("--code-{name}: {};", DARK[i])).count(), 2, "{name}");
            assert!(css.contains(&format!("pre .{name} {{ color: var(--code-{name}); }}")));
        }
        assert!(MARKED.iter().all(|c| css.matches(&format!("--code-marked: {c};")).count() == 2));
    }

    #[test]
    fn whatever_comes_is_in_order_and_in_bounds() {
        let bits = ["\"", "'", "`", "\\", "/", "*", "#", "é", "🍅", "\n", " ", "r#", "<", "-", "0", "1.", "a", ":", "{", "}", "//", "/*", "<!--", "'''", "@", "+", "[", "]", "(", ")", "^(", ">(", "_", "~~", "|", "%", "```", "---", "\n\n"];
        let mut n = 7u64;
        for round in 0..3000 {
            let src: String = (0..12 + round % 9).map(|_| {
                n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                bits[(n >> 33) as usize % bits.len()]
            }).collect();
            for lang in LANGS.iter().map(|l| l.names[0]).chain(["diff", "html", "md"]) {
                let mut at = 0;
                for (r, _) in marks(lang, &src) {
                    assert!(r.start >= at && r.end > r.start && src.get(r.clone()).is_some(), "{lang}: {src:?} {r:?}");
                    at = r.end;
                }
            }
        }
    }
}
