//! destinations, bookmarks and the strings around them. Positions are
//! thousandths of a point, y measured from the bottom of the page.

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

/// millipoints as a PDF number: 514666 -> 514.666, -4662 -> -4.662
#[must_use]
pub fn fmt_milli(v: i64) -> String {
    let a = v.unsigned_abs();
    format!("{}{}.{:03}", if v < 0 { "-" } else { "" }, a / 1000, a % 1000)
}

/// text as a PDF string: ASCII stays a literal string, anything else
/// becomes UTF-16BE with a byte order mark
#[must_use]
pub fn text_string(text: &str) -> String {
    let mut out = String::new();
    if text.chars().all(|c| c <= '~') {
        out.push('(');
        for c in text.chars() {
            if matches!(c, '(' | ')' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push(')');
    } else {
        out.push_str("<FEFF");
        for u in text.encode_utf16() {
            let _ = write!(out, "{u:04X}");
        }
        out.push('>');
    }
    out
}

/// text for XMP: without the control characters XML cannot hold
#[must_use]
pub fn text_plain(text: &str) -> String {
    text.chars().filter(|&c| !c.is_control() || c == '\t' || c == '\n').collect()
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
    fn text_strings() {
        assert_eq!(text_string("Big (x)"), "(Big \\(x\\))");
        assert_eq!(text_string("Mär"), "<FEFF004D00E40072>");
        assert_eq!(text_string("\u{1F600}"), "<FEFFD83DDE00>");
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
    fn numbers_and_names() {
        assert_eq!(fmt_milli(-4662), "-4.662");
        assert_eq!(pdf_name("a b/ä".as_bytes()), "a#20b#2F#C3#A4");
    }
}
