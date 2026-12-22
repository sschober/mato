//! a document's output lines, to compare it with a reference (the bench,
//! tests/bench.rs): per page and baseline, the runs of text with the
//! horizontal position where each starts. The references were made with
//! troff; a named glyph is written `[fi]` in them.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{Document, Mark, Pic};
use crate::escapes;

/// one output line: page, baseline and its runs (h, text), sorted
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub page: u32,
    pub v: i32,
    pub runs: Vec<(i32, String)>,
}

/// the lines of a document, every glyph a run
#[must_use]
pub fn lines(doc: &Document) -> Vec<Line> {
    let mut out: BTreeMap<(u32, i32), Vec<(i32, String)>> = BTreeMap::new();
    for (page, p) in (1..).zip(&doc.pages) {
        for m in &p.marks {
            match m {
                Mark::Line { y, x, line, .. } => {
                    for (gx, g) in &line.glyphs {
                        out.entry((page, y + g.rise)).or_default().push((x + line.x0 + gx, doc.fonts.text_of(g).to_string()));
                    }
                }
                Mark::Image { y, x, w, h, path: Pic::File(_) | Pic::Drawing(_) } => {
                    out.entry((page, *y)).or_default().push((*x, format!("[pic:{w}zx{h}z]")));
                }
                _ => {}
            }
        }
    }
    out.into_iter()
        .map(|((page, v), mut runs)| {
            runs.sort();
            runs.dedup();
            Line { page, v, runs }
        })
        .collect()
}

/// lines as text, one per line: `p1 V 80334 H 72000 | A@72000 par@81565`
#[must_use]
pub fn format(lines: &[Line]) -> String {
    let mut s = String::new();
    for l in lines {
        let h0 = l.runs.first().map_or(0, |r| r.0);
        let runs: Vec<String> = l.runs.iter().map(|(h, t)| format!("{t}@{h}")).collect();
        let _ = writeln!(s, "p{} V{:6} H{:6} | {}", l.page, l.v, h0, runs.join(" "));
    }
    s
}

/// read lines written by `format`
#[must_use]
pub fn parse(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for l in text.lines() {
        let Some((head, runs)) = l.split_once(" | ") else { continue };
        let mut it = head.split_whitespace();
        let page = it.next().and_then(|p| p.strip_prefix('p')?.parse().ok());
        // `V 80334` or `V123456`
        let rest: String = it.collect::<Vec<_>>().join(" ");
        let v = rest.strip_prefix('V').and_then(|r| r.split('H').next()?.trim().parse().ok());
        let (Some(page), Some(v)) = (page, v) else { continue };
        let runs = runs
            .split(' ')
            .filter_map(|w| {
                let (t, h) = w.rsplit_once('@')?;
                Some((h.parse().ok()?, t.to_string()))
            })
            .collect();
        out.push(Line { page, v, runs });
    }
    out
}

/// how a line differs between a reference and a new rendering
#[derive(Debug, Clone, PartialEq)]
pub enum Diff {
    OnlyRef { page: u32, v: i32, text: String },
    OnlyNew { page: u32, v: i32, text: String },
    Text { page: u32, v: i32, reference: String, new: String },
    /// the largest horizontal deviation where both start a run at the
    /// same character
    Pos { page: u32, v: i32, dev: i32, text: String },
}

impl Diff {
    #[must_use]
    pub fn key(&self) -> (u32, i32) {
        match self {
            Diff::OnlyRef { page, v, .. } | Diff::OnlyNew { page, v, .. } | Diff::Text { page, v, .. } | Diff::Pos { page, v, .. } => (*page, *v),
        }
    }
}

impl std::fmt::Display for Diff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cut = |s: &str| s.chars().take(50).collect::<String>();
        match self {
            Diff::OnlyRef { page, v, text } => write!(f, "only ref  p{page} V{v}: {}", cut(text)),
            Diff::OnlyNew { page, v, text } => write!(f, "only new  p{page} V{v}: {}", cut(text)),
            Diff::Text { page, v, reference, new } => write!(f, "text      p{page} V{v}: {} | {}", cut(reference), cut(new)),
            Diff::Pos { page, v, dev, text } => write!(f, "dev {dev:5} p{page} V{v}: {}", cut(text)),
        }
    }
}

/// the runs of a line keyed by character offset, and its text; `read`
/// gives the text of a run
fn offsets(l: &Line, read: fn(&str) -> String) -> (BTreeMap<usize, i32>, String) {
    let mut at = BTreeMap::new();
    let mut text = String::new();
    let mut idx = 0;
    for (h, t) in &l.runs {
        let t = read(t);
        at.insert(idx, *h);
        idx += t.chars().count();
        text.push_str(&t);
    }
    (at, text)
}

/// what a run of a reference stands for: `[fi]` is the letters f and i, `[one.oldstyle]`
/// a 1, and in troff's runs `'` is an apostrophe
fn troff_text(t: &str) -> String {
    let Some(name) = t.strip_prefix('[').and_then(|t| t.strip_suffix(']')).filter(|n| !n.starts_with("pic:") && !n.is_empty()) else {
        return t.chars().map(|c| match c {
            '\'' => '\u{2019}',
            '`' => '\u{2018}',
            '^' => '\u{2C6}',
            '~' => '\u{2DC}',
            c => c,
        }).collect();
    };
    match escapes::oldstyle(name).or_else(|| escapes::char_of(name)) {
        Some('\u{FB00}') => "ff".into(),
        Some('\u{FB01}') => "fi".into(),
        Some('\u{FB02}') => "fl".into(),
        Some('\u{FB03}') => "ffi".into(),
        Some('\u{FB04}') => "ffl".into(),
        Some(c) => c.into(),
        None => name.strip_suffix(".sc").unwrap_or(name).to_string(),
    }
}

/// every line that differs
#[must_use]
pub fn compare(reference: &[Line], new: &[Line]) -> Vec<Diff> {
    let r: BTreeMap<(u32, i32), &Line> = reference.iter().map(|l| ((l.page, l.v), l)).collect();
    let n: BTreeMap<(u32, i32), &Line> = new.iter().map(|l| ((l.page, l.v), l)).collect();
    let mut diffs = Vec::new();
    for (&(page, v), rl) in &r {
        let (rp, rt) = offsets(rl, troff_text);
        let Some(nl) = n.get(&(page, v)) else {
            diffs.push(Diff::OnlyRef { page, v, text: rt });
            continue;
        };
        let (np, nt) = offsets(nl, str::to_string);
        if rt != nt {
            diffs.push(Diff::Text { page, v, reference: rt, new: nt });
            continue;
        }
        let dev = rp.iter().filter_map(|(i, h)| np.get(i).map(|nh| (h - nh).abs())).max().unwrap_or(0);
        if dev > 0 {
            diffs.push(Diff::Pos { page, v, dev, text: rt });
        }
    }
    for (&(page, v), nl) in &n {
        if !r.contains_key(&(page, v)) {
            diffs.push(Diff::OnlyNew { page, v, text: offsets(nl, str::to_string).1 });
        }
    }
    diffs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_and_parse_round_trip() {
        let l = vec![Line { page: 1, v: 80334, runs: vec![(72000, "A".into()), (81565, "par".into())] }];
        let s = format(&l);
        assert_eq!(s, "p1 V 80334 H 72000 | A@72000 par@81565\n");
        assert_eq!(parse(&s), l);
    }

    #[test]
    fn differences() {
        let a = parse("p1 V 100 H 0 | ab@0 cd@50\np1 V 200 H 0 | x@0\np1 V 400 H 0 | ab@0 cd@50\n");
        let b = parse("p1 V 100 H 0 | abc@0 d@60\np1 V 300 H 0 | y@0\np1 V 400 H 0 | ab@0 cd@57\n");
        // line 100: the same text, split differently; only offset 0 is
        // common and agrees
        assert_eq!(
            compare(&a, &b),
            vec![
                Diff::OnlyRef { page: 1, v: 200, text: "x".into() },
                Diff::Pos { page: 1, v: 400, dev: 7, text: "abcd".into() },
                Diff::OnlyNew { page: 1, v: 300, text: "y".into() },
            ]
        );
    }
}
