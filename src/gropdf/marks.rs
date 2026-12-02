//! PDF navigation from groff's device commands, as groff's own gropdf
//! reads them:
//!
//! - `x X ps:exec [... pdfmark`: named destinations (`/DEST`), bookmarks
//!   (`/OUT`), document info (`/DOCINFO`) and catalog entries (`/DOCVIEW`)
//! - `x X pdf: markstart a b c <annotation>` ... `markend`: a link around
//!   the text set in between, one rectangle per output line
//!
//! Positions here are signed millipoints (1/1000 pt), y measured from the
//! bottom of the page like PDF does.

use std::fmt::Write as _;

/// a named destination: page object and the y of a /FitH view
pub struct Dest {
    pub name: String,
    pub page_obj: usize,
    pub y: i64,
}

/// a bookmark in document order; `level` < 0 means closed
pub struct Outline {
    pub title: String,
    pub dest: String,
    pub level: i32,
}

/// one parsed pdfmark
#[derive(Debug, PartialEq)]
pub enum Pdfmark<'a> {
    Dest { name: &'a str, y_units: i64 },
    Out { title: &'a str, dest: &'a str, level: i32 },
    DocInfo { key: &'a str, value: &'a str },
    DocView(&'a str),
    Other,
}

/// millipoints as a PDF number: 514666 -> 514.666, -4662 -> -4.662
#[must_use]
pub fn fmt_milli(v: i64) -> String {
    let a = v.unsigned_abs();
    format!("{}{}.{:03}", if v < 0 { "-" } else { "" }, a / 1000, a % 1000)
}

/// the end of a PDF string that starts after its `(`: index of the
/// closing parenthesis, skipping escaped ones and balanced pairs
fn string_end(s: &[u8]) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'\\' => i += 1,
            b'(' => depth += 1,
            b')' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// the token after `key ` in `s` (up to the next space)
fn after<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let rest = &s[s.find(key)? + key.len()..];
    Some(&rest[..rest.find(' ').unwrap_or(rest.len())])
}

/// the raw contents of the string after `key (`
fn string_after<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let rest = &s[s.find(key)? + key.len()..];
    Some(&rest[..string_end(rest.as_bytes())?])
}

/// what stands between `[` and `pdfmark` in `x X ps:exec [...] pdfmark`
#[must_use]
pub fn parse_pdfmark(body: &str) -> Pdfmark<'_> {
    let b = body.trim_matches(' ');
    if b.ends_with("/DEST") {
        let (Some(name), Some(y)) = (after(b, "/Dest /"), after(b, "/FitH ")) else { return Pdfmark::Other };
        let Some(y_units) = super::parse_i64(y) else { return Pdfmark::Other };
        return Pdfmark::Dest { name, y_units };
    }
    if b.ends_with("/OUT") {
        let (Some(dest), Some(title), Some(lvl)) = (after(b, "/Dest /"), string_after(b, "/Title ("), after(b, "/Level "))
        else {
            return Pdfmark::Other;
        };
        let Some(level) = super::parse_i64(lvl).and_then(|l| i32::try_from(l).ok()) else { return Pdfmark::Other };
        return Pdfmark::Out { title, dest, level };
    }
    if b.ends_with("/DOCINFO") {
        if b.len() < 2 || !b.starts_with('/') {
            return Pdfmark::Other;
        }
        let (Some(sp), Some(value)) = (b.find(' '), string_after(b, " (")) else { return Pdfmark::Other };
        return Pdfmark::DocInfo { key: &b[1..sp], value };
    }
    if let Some(v) = b.strip_suffix("/DOCVIEW") {
        return Pdfmark::DocView(v.trim_matches(' '));
    }
    Pdfmark::Other
}

/// a groff string as a PDF text string: ASCII stays a literal string,
/// anything else becomes UTF-16BE with a byte order mark. Understands
/// troff's `\[uXXXX]`, `\(`, `\)`, `\\`, `\e` and `\|` (dropped) and
/// takes other bytes as UTF-8.
#[must_use]
pub fn text_string(raw: &[u8]) -> String {
    let cps = text_chars(raw);
    let mut out = String::new();
    text_string_of(&cps, &mut out);
    out
}

/// a groff string as plain text, as `text_string` reads it, for XMP;
/// without the control characters XML cannot hold
#[must_use]
pub fn text_plain(raw: &[u8]) -> String {
    text_chars(raw)
        .into_iter()
        .filter_map(char::from_u32)
        .filter(|&c| !c.is_control() || c == '\t' || c == '\n')
        .collect()
}

fn text_chars(raw: &[u8]) -> Vec<u32> {
    let mut cps: Vec<u32> = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let c = raw[i];
        if c == b'\\' && i + 1 < raw.len() {
            let n = raw[i + 1];
            if n == b'[' && i + 3 < raw.len() && raw[i + 2] == b'u' {
                if let Some(end) = raw[i..].iter().position(|&b| b == b']').map(|e| e + i) {
                    // `\[u00E4]`, also `\[u0061_0308]` (first code point)
                    let hex = raw.get(i + 3..end).unwrap_or_default();
                    let first = &hex[..hex.iter().position(|&b| b == b'_').unwrap_or(hex.len())];
                    if let Some(cp) = parse_hex_u21(first) {
                        cps.push(cp);
                        i = end + 1;
                        continue;
                    }
                }
            }
            match n {
                b'e' => cps.push(u32::from(b'\\')),
                b'|' | b'^' | b'&' => {}
                _ => cps.push(u32::from(n)),
            }
            i += 2;
            continue;
        }
        let len = match c {
            0x00..=0x7f => 1,
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf7 => 4,
            _ => 1,
        };
        if len > 1 && i + len <= raw.len() {
            if let Some(ch) = std::str::from_utf8(&raw[i..i + len]).ok().and_then(|s| s.chars().next()) {
                cps.push(ch as u32);
                i += len;
                continue;
            }
        }
        cps.push(u32::from(c));
        i += 1;
    }
    cps
}

fn text_string_of(cps: &[u32], out: &mut String) {
    if cps.iter().all(|&cp| cp <= 126) {
        out.push('(');
        for &cp in cps {
            let ch = cp as u8 as char;
            if matches!(ch, '(' | ')' | '\\') {
                out.push('\\');
            }
            out.push(ch);
        }
        out.push(')');
    } else {
        out.push_str("<FEFF");
        for &cp in cps {
            if cp >= 0x10000 {
                let v = cp - 0x10000;
                let _ = write!(out, "{:04X}{:04X}", 0xD800 + (v >> 10), 0xDC00 + (v & 0x3FF));
            } else {
                let _ = write!(out, "{cp:04X}");
            }
        }
        out.push('>');
    }
}

/// Zig's `parseInt(u21, s, 16)`: an optional `+`, hex digits, `_` between
/// digits, at most 0x1FFFFF
fn parse_hex_u21(s: &[u8]) -> Option<u32> {
    let s = s.strip_prefix(b"+").unwrap_or(s);
    if s.is_empty() || s[0] == b'_' || s[s.len() - 1] == b'_' {
        return None;
    }
    let mut v: u32 = 0;
    for &c in s {
        if c == b'_' {
            continue;
        }
        v = v.checked_mul(16)? + (c as char).to_digit(16)?;
        if v > 0x1F_FFFF {
            return None;
        }
    }
    Some(v)
}

/// a destination name as a PDF name (without the slash): characters
/// outside the regular printable range become #XX
#[must_use]
pub fn pdf_name(name: &[u8]) -> String {
    let mut out = String::new();
    for &c in name {
        if !(33..=126).contains(&c) || b"()<>[]{}/%#".contains(&c) {
            let _ = write!(out, "#{c:02X}");
        } else {
            out.push(c as char);
        }
    }
    out
}

fn replace_first(s: &str, from: &str, to: &str) -> String {
    s.find(from).map_or_else(|| s.to_string(), |i| format!("{}{to}{}", &s[..i], &s[i + from.len()..]))
}

/// the annotation dictionary of a markstart command, as gropdf rewrites
/// it: /Color -> /C, /Action -> /A, the action's /Subtype /URI -> /S /URI
#[must_use]
pub fn link_dict(annot: &str) -> String {
    let s = replace_first(annot, "/Color", "/C");
    let s = replace_first(&s, "/Action", "/A");
    let s = replace_first(&s, "/Subtype /URI", "/S /URI");
    // collapse runs of spaces (`/C  [0.0 0.3 0.9]`)
    let mut out = String::new();
    for c in s.chars() {
        if c == ' ' && out.ends_with(' ') {
            continue;
        }
        out.push(c);
    }
    out.trim_matches(' ').to_string()
}

/// a bookmark tree node: indices into the outline list
#[derive(Default, Clone)]
pub struct Node {
    pub parent: Option<usize>,
    pub first: Option<usize>,
    pub last: Option<usize>,
    pub prev: Option<usize>,
    pub next: Option<usize>,
    /// /Count: visible descendants, negative when closed
    pub count: i64,
}

pub struct Tree {
    pub nodes: Vec<Node>,
    pub first: Option<usize>,
    pub last: Option<usize>,
    pub count: i64,
}

/// the bookmarks linked into a tree by their levels: an item is a child
/// of the closest earlier item with a smaller level
#[must_use]
pub fn build_tree(items: &[Outline]) -> Tree {
    let mut nodes = vec![Node::default(); items.len()];
    let mut stack: Vec<usize> = Vec::new();
    let (mut first, mut last): (Option<usize>, Option<usize>) = (None, None);
    for (i, it) in items.iter().enumerate() {
        let lvl = it.level.unsigned_abs();
        while stack.last().is_some_and(|&t| items[t].level.unsigned_abs() >= lvl) {
            stack.pop();
        }
        if let Some(&p) = stack.last() {
            nodes[i].parent = Some(p);
            if let Some(l) = nodes[p].last {
                nodes[l].next = Some(i);
                nodes[i].prev = Some(l);
            } else {
                nodes[p].first = Some(i);
            }
            nodes[p].last = Some(i);
        } else {
            if let Some(l) = last {
                nodes[l].next = Some(i);
                nodes[i].prev = Some(l);
            } else {
                first = Some(i);
            }
            last = Some(i);
        }
        stack.push(i);
    }
    let mut visible = vec![0i64; items.len()];
    for i in (0..items.len()).rev() {
        let mut c = nodes[i].first;
        while let Some(ci) = c {
            visible[i] += 1 + if items[ci].level >= 0 { visible[ci] } else { 0 };
            c = nodes[ci].next;
        }
        nodes[i].count = if items[i].level >= 0 { visible[i] } else { -visible[i] };
    }
    let mut count = 0;
    let mut c = first;
    while let Some(ci) = c {
        count += 1 + if items[ci].level >= 0 { visible[ci] } else { 0 };
        c = nodes[ci].next;
    }
    Tree { nodes, first, last, count }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdfmarks_as_mom_writes_them() {
        assert_eq!(parse_pdfmark("/Dest /top /View [/FitH -80334 u] /DEST"), Pdfmark::Dest { name: "top", y_units: -80334 });
        assert_eq!(
            parse_pdfmark("/Dest /pdf:bm3 /Title (Second \\(level\\)) /Level 3 /OUT"),
            Pdfmark::Out { title: "Second \\(level\\)", dest: "pdf:bm3", level: 3 }
        );
        assert_eq!(parse_pdfmark("/Author (Some One) /DOCINFO"), Pdfmark::DocInfo { key: "Author", value: "Some One" });
        assert_eq!(parse_pdfmark("/PageMode /UseOutlines /DOCVIEW"), Pdfmark::DocView("/PageMode /UseOutlines"));
    }

    #[test]
    fn text_strings() {
        assert_eq!(text_string(b"Big \\(x\\)"), "(Big \\(x\\))");
        assert_eq!(text_string(b"\\|x"), "(x)");
        assert_eq!(text_string(b"M\\[u00E4]r\\[u00A0]"), "<FEFF004D00E4007200A0>");
        assert_eq!(text_string("ä".as_bytes()), "<FEFF00E4>");
    }

    #[test]
    fn bookmark_tree() {
        let o = |l| Outline { title: String::new(), dest: String::new(), level: l };
        let t = build_tree(&[o(2), o(3), o(4), o(3), o(2)]);
        assert_eq!((t.first, t.last, t.count), (Some(0), Some(4), 5));
        assert_eq!((t.nodes[0].first, t.nodes[0].last, t.nodes[0].count), (Some(1), Some(3), 3));
        assert_eq!(t.nodes[1].next, Some(3));
        assert_eq!(t.nodes[2].parent, Some(1));
        assert_eq!(t.nodes[0].next, Some(4));
    }

    #[test]
    fn link_dictionaries() {
        assert_eq!(
            link_dict("/Subtype /Link /Action << /Subtype /URI /URI (https://x/) >> /Border [0 0 0] /Color  [0.0 0.3 0.9]"),
            "/Subtype /Link /A << /S /URI /URI (https://x/) >> /Border [0 0 0] /C [0.0 0.3 0.9]"
        );
        assert_eq!(fmt_milli(-4662), "-4.662");
    }
}
