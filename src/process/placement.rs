//! where pictures, tables and diagrams say that they go, `|top` or
//! `|left 40%`, and which of them cannot go there

use super::figures::{caption_after, only_text, takes_caption};
use super::image_converter::{caption_place, spec, spec_parts, Place, Side, Spec};
use crate::render::html::columns_command;
use crate::syntax::Tree;
use crate::typeset::{side_by_side, PageStyle};

/// what says where it goes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Picture,
    Table { notes: bool },
    Diagram,
}

#[derive(Debug)]
pub struct Placed {
    what: What,
    place: Place,
    /// a picture's width, where one is written and it stands alone
    width: Option<Side>,
    /// `//columns N` it is in
    columns: Option<u8>,
    /// what is written behind the `|` of a picture, or the caption's last words
    text: String,
}

/// a place as it is written in the source
#[derive(Debug)]
pub struct Written {
    pub line: usize,
    pub col: usize,
    picture: bool,
    text: String,
}

impl Placed {
    /// is this where it is written?
    #[must_use]
    pub fn is(&self, w: &Written) -> bool {
        if w.picture { self.what == What::Picture && self.text == w.text } else { self.what != What::Picture && w.text.ends_with(&self.text) }
    }

    /// why it cannot go there on such a page
    #[must_use]
    pub fn problem(&self, page: &PageStyle) -> Option<String> {
        let columns = self.columns.unwrap_or(page.columns.clamp(1, 6) as u8);
        let word = self.place.name();
        if self.place.beside() {
            if self.what != What::Picture {
                return Some(format!("'|{word}' is for pictures; a table or a diagram can go here, top, bottom or page"));
            }
            return self.width.filter(|w| page.beside(*w) < columns).map(|_| format!("'|{}' leaves no room for text beside the picture, it is set as without '{word}'", self.text));
        }
        if !self.place.elsewhere() {
            return None;
        }
        if columns > 1 {
            return Some(format!("'|{word}' does nothing in columns"));
        }
        (self.what == What::Table { notes: true }).then(|| format!("'|{word}': a table with footnotes stays where it is written"))
    }
}

/// all that say where they go, in the order of the text
#[must_use]
pub fn placed(tree: &Tree) -> Vec<Placed> {
    let mut out = Vec::new();
    walk(tree, &mut None, &mut out);
    out
}

fn walk(t: &Tree, columns: &mut Option<u8>, out: &mut Vec<Placed>) {
    match t.meant() {
        Tree::PassThrough(line) => {
            if let Some(n) = columns_command(line) {
                *columns = Some(n);
            }
        }
        Tree::Image(_, _, size) => picture(size, true, *columns, out),
        t @ Tree::Cat(..) => {
            let parts = t.meant_parts();
            let mut i = 0;
            while i < parts.len() {
                let (row, n) = side_by_side(&parts[i..]);
                if row.len() > 1 {
                    row.iter().for_each(|p| picture(p.size, false, *columns, out));
                    i += n;
                    continue;
                }
                let p = parts[i];
                i += 1;
                walk(p, columns, out);
                if !takes_caption(p) {
                    continue;
                }
                let Some((_, to)) = caption_after(parts.len() - i, |k| parts[i + k]) else { continue };
                if let Some(text) = only_text(parts[i + to - 1]) {
                    if let Some((_, place)) = caption_place(&text) {
                        let what = if let Tree::Table(t) = p { What::Table { notes: t.rows.iter().flatten().any(has_notes) } } else { What::Diagram };
                        out.push(Placed { what, place, width: None, columns: *columns, text: text.trim().into() });
                    }
                }
            }
        }
        t => t.children().into_iter().for_each(|t| walk(t, columns, out)),
    }
}

fn picture(size: &Tree, alone: bool, columns: Option<u8>, out: &mut Vec<Placed>) {
    let Spec { place, w, .. } = spec(size);
    let Tree::ImageSizeSpec(width, height) = size else { return };
    if place != Place::Flow {
        let text = said(&only_text(width).unwrap_or_default(), &only_text(height).unwrap_or_default());
        out.push(Placed { what: What::Picture, place, width: w.filter(|_| alone), columns, text });
    }
}

fn said(w: &str, h: &str) -> String {
    if h.is_empty() { w.into() } else { format!("{w}x{h}") }
}

fn has_notes(t: &Tree) -> bool {
    matches!(t, Tree::Footnote(_)) || t.children().into_iter().any(has_notes)
}

/// every place in the source, or what looks like one
#[must_use]
pub fn written(text: &str) -> Vec<Written> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        for (at, _) in line.match_indices('|') {
            let rest = &line[at + 1..];
            let (picture, text) = match rest.split_once(']') {
                Some((spec, _)) => match spec_parts(spec) {
                    Some((w, h)) => (true, said(&w, &h)),
                    None => continue,
                },
                None if caption_place(line).is_some() && !rest.contains('|') => (false, line.trim_end().to_string()),
                None => continue,
            };
            out.push(Written { line: n + 1, col: line[..at].chars().count() + 1, picture, text });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::lint::lint;

    fn said(text: &str) -> Vec<(usize, usize, String)> {
        lint(text).into_iter().map(|d| (d.line, d.col, d.message)).collect()
    }

    const TABLE: &str = "| a |\n|---|\n| 1 |\n";

    #[test]
    fn what_cannot_go_where_it_says_is_reported() {
        // (each has its own line, whatever else looks like it)
        let d = said("![a|left 80%](a.png)\n\n![a|left 30%](a.png)\n\n//columns 2\n\n![a|top](a.png)\n\n//columns 1\n\n![a|top](a.png)\n");
        assert_eq!(d.iter().map(|d| (d.0, d.1)).collect::<Vec<_>>(), [(1, 4), (7, 4)], "{d:?}");
        assert!(d[0].2.contains("'|left 80%'") && d[1].2.contains("columns"), "{d:?}");
        assert_eq!(said("![a|90% right](a.png)")[0].2, "'|right 90%' leaves no room for text beside the picture, it is set as without 'right'");
        assert_eq!(said("- x\n- ![a|left 80%](a.png)\n").len(), 1);
        for fine in ["![a|here](a.png)", "![a|page](a.png)", "![a|right](a.png)", "![a|80%](a.png)"] {
            assert!(said(fine).is_empty(), "{fine}");
        }
        for place in ["here", "top", "bottom", "page"] {
            assert!(said(&format!("{TABLE}\n: Cap/c/|{place}\n")).is_empty(), "{place}");
        }
        assert_eq!(said(&format!("{TABLE}\n: Cap/c/|left\n")).iter().map(|d| (d.0, d.1)).collect::<Vec<_>>(), [(5, 9)]);
        assert_eq!(said(&format!("//columns 2\n\n{TABLE}\n: A *cap*|top\n")).len(), 1);
        assert_eq!(said("| a^(b) |\n|---|\n| 1 |\n\n: Cap|top\n").len(), 1);
    }
}
