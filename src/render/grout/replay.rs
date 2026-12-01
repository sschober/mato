//! grout replayed into output lines, to compare two typesetters' results
//! (the bench of the book's chapter 6, formerly `groutlines.py` and
//! `posdiff.py`): per page and baseline, the runs of text with the
//! horizontal position where each starts. `t` and `u` advance by the glyph
//! widths of the font files, so runs that troff and grout split
//! differently still line up.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use super::font::Font;

/// one output line: page, baseline and its runs (h, text), sorted
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub page: u32,
    pub v: i32,
    pub runs: Vec<(i32, String)>,
}

/// replay grout into lines
#[must_use]
pub fn lines(grout: &str) -> Vec<Line> {
    let mut fonts: HashMap<String, Option<Font>> = HashMap::new();
    let mut mounted: HashMap<u32, String> = HashMap::new();
    let mut out: BTreeMap<(u32, i32), BTreeSet<(i32, String)>> = BTreeMap::new();
    let (mut page, mut v, mut h, mut size) = (0u32, 0i32, 0i32, 10_000i32);
    let mut font: Option<String> = None;
    let mut width = |font: &Option<String>, c: char, size: i32| -> i32 {
        let Some(name) = font else { return 0 };
        let f = fonts.entry(name.clone()).or_insert_with(|| Font::load(name).ok());
        f.as_ref()
            .and_then(|f| f.lookup_char(c).map(|i| f.glyphs[i].width))
            .map_or(0, |w| (f64::from(w) * f64::from(size) / 1000.0).round() as i32)
    };
    // inside a diagram grout draws itself (`x X pdf: drawing` to
    // `drawingend`): its labels are part of the picture
    let mut in_drawing = false;
    for raw in grout.lines() {
        let mut l = raw;
        if l.is_empty() || l.starts_with('+') {
            continue;
        }
        if in_drawing {
            in_drawing = l != "x X pdf: drawingend";
            continue;
        }
        if let Some(rest) = l.strip_prefix('w') {
            l = rest;
        }
        // an embedded PDF counts as a run of its own, by size (troff and
        // grout name the file differently)
        if let Some(rest) = l.strip_prefix("x X pdf: pdfpic ").or_else(|| l.strip_prefix("x X pdf: drawing ")) {
            in_drawing = l.starts_with("x X pdf: drawing ");
            let size: Vec<&str> = rest.split_whitespace().filter(|w| w.ends_with('z')).collect();
            out.entry((page, v)).or_default().insert((h, format!("[pic:{}]", size.join("x"))));
            continue;
        }
        if let Some(rest) = l.strip_prefix("x font ") {
            let mut it = rest.splitn(2, ' ');
            if let (Some(n), Some(name)) = (it.next().and_then(|n| n.parse().ok()), it.next()) {
                mounted.insert(n, name.to_string());
            }
            continue;
        }
        let Some(c) = l.chars().next() else { continue };
        let arg = &l[c.len_utf8()..];
        let num = || arg.trim().parse::<i32>().unwrap_or(0);
        match c {
            'p' => page = arg.trim().parse().unwrap_or(page),
            'f' => font = arg.trim().parse().ok().and_then(|n: u32| mounted.get(&n).cloned()),
            's' => size = num(),
            'V' => v = num(),
            'H' => h = num(),
            'h' => h += num(),
            'v' => v += num(),
            't' => {
                out.entry((page, v)).or_default().insert((h, arg.to_string()));
                for ch in arg.chars() {
                    h += width(&font, ch, size);
                }
            }
            'C' => {
                out.entry((page, v)).or_default().insert((h, format!("[{arg}]")));
            }
            'u' => {
                let mut it = arg.splitn(2, ' ');
                let n: i32 = it.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                for ch in it.next().unwrap_or("").chars() {
                    out.entry((page, v)).or_default().insert((h, ch.to_string()));
                    // troff tracks after every letter, the last one too
                    h += width(&font, ch, size) + n;
                }
            }
            _ => {}
        }
    }
    out.into_iter().map(|((page, v), runs)| Line { page, v, runs: runs.into_iter().collect() }).collect()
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

/// the runs of a line keyed by character offset, and its text (a
/// discretionary hyphen counts as `-`, a named glyph as one character)
fn offsets(l: &Line) -> (BTreeMap<usize, i32>, String) {
    let mut at = BTreeMap::new();
    let mut text = String::new();
    let mut idx = 0;
    for (h, t) in &l.runs {
        // troff writes the apostrophe after inline code as `\[cq]`, which
        // the fonts map to the glyph `'` that grout writes
        let t = t.replace("[hy]", "-").replace("[cq]", "'");
        at.insert(idx, *h);
        idx += if t.starts_with('[') { 1 } else { t.chars().count() };
        text.push_str(&t);
    }
    (at, text)
}

/// every line that differs
#[must_use]
pub fn compare(reference: &[Line], new: &[Line]) -> Vec<Diff> {
    let r: BTreeMap<(u32, i32), &Line> = reference.iter().map(|l| ((l.page, l.v), l)).collect();
    let n: BTreeMap<(u32, i32), &Line> = new.iter().map(|l| ((l.page, l.v), l)).collect();
    let mut diffs = Vec::new();
    for (&(page, v), rl) in &r {
        let (rp, rt) = offsets(rl);
        let Some(nl) = n.get(&(page, v)) else {
            diffs.push(Diff::OnlyRef { page, v, text: rt });
            continue;
        };
        let (np, nt) = offsets(nl);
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
            diffs.push(Diff::OnlyNew { page, v, text: offsets(nl).1 });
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
