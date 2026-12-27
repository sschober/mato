//! the head of a letter, as DIN 5008 has it: the address where the envelope's
//! window is, the sender beside it, marks where the sheet is folded. What
//! stands in it is in the document's meta data: `from`, `to`, `date`, ...

use super::{para::Line, Breaker, Collector, Face, Mark, ParaBuilder, Renderer, PT};
use crate::syntax::Tree;

/// a millimeter
const MM: f64 = 72_000.0 / 25.4;

fn mm(n: f64) -> i32 {
    (n * MM).round() as i32
}

/// what is in it
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Letter {
    pub to: Vec<String>,
    pub from: Vec<String>,
    /// phone, e-mail and what else is to be known, and the date, which is last
    pub about: Vec<String>,
    pub date: Option<String>,
    pub subject: Option<String>,
}

/// `Erika Mustermann, Musterstraße 1, 12345 Musterstadt`: a line each; with a
/// `;` in it, that is what divides them
fn lines(value: &str) -> Vec<String> {
    let at = if value.contains(';') { ';' } else { ',' };
    value.split(at).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

impl Letter {
    /// None: the document is not addressed to anybody
    #[must_use]
    pub fn of(meta: &[(String, String)]) -> Option<Letter> {
        let of = |key: &str| meta.iter().rfind(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().trim_matches(['"', '\'']).trim().to_string()).filter(|v| !v.is_empty());
        let all = |key: &str| of(key).map(|v| lines(&v)).unwrap_or_default();
        let to = all("to");
        if to.is_empty() {
            return None;
        }
        let about = ["phone", "email"].iter().filter_map(|k| of(k)).chain(all("info")).collect();
        Some(Letter { to, from: all("from"), about, date: of("date"), subject: of("title") })
    }
}

/// where it is on the first page
pub struct Head {
    pub marks: Vec<Mark>,
    /// the text begins below this
    pub end: i32,
}

impl Renderer {
    /// `top`, `left`: of the address field, 45 mm (or 27 mm, form A) and 25 mm;
    /// `tags`: the elements the address, the sender and the rest are
    pub(super) fn letter_head(&self, letter: &Letter, (top, left): (i32, i32), tags: [usize; 3]) -> Head {
        let s = &self.style;
        let set = |text: &str, size: i32, width: i32, tag: usize| -> Vec<Line> {
            let mut c = Collector::new(self);
            c.cur = Some(ParaBuilder::new(&self.fonts, None));
            c.walk(&Tree::Literal(text.into()), Face::R, size);
            let items = c.cur.take().map(|b| b.finish().0).unwrap_or_default();
            super::tagged(Breaker::default().break_ragged(&items, width), tag)
        };
        let mut marks = Vec::new();
        let mut put = |lines: Vec<Line>, x: i32, y: &mut i32, lead: i32| {
            for line in lines {
                *y += lead;
                marks.push(Mark::Line { y: *y, x, line, color: None });
            }
        };
        let window = mm(80.0).min(s.paper_width - left - s.right);
        // the sender in one line above the address, for the window
        if !letter.from.is_empty() {
            let mut y = top + mm(17.7) - mm(2.0) - 9 * PT;
            // (it repeats what is beside it: no part of the text)
            put(set(&letter.from.join(" · "), 7 * PT, i32::MAX, 0), left, &mut y, 9 * PT);
        }
        // six lines have room in the window
        let lead = s.leading.min(mm(27.3) / 6);
        let mut address = top + mm(17.7);
        for l in &letter.to {
            put(set(l, s.size, window, tags[0]), left, &mut address, lead);
        }
        let x = (left + mm(100.0)).min(s.paper_width - s.right - mm(40.0));
        let width = s.paper_width - s.right - x;
        let mut side = top + mm(5.0);
        for (part, tag) in [(&letter.from, tags[1]), (&letter.about, tags[2])] {
            for l in part {
                put(set(l, s.size, width, tag), x, &mut side, lead);
            }
            if !part.is_empty() {
                side += lead / 2;
            }
        }
        if let Some(d) = &letter.date {
            put(set(d, s.size, width, tags[2]), x, &mut side, lead);
        }
        // where to fold, and the middle for a punch
        if (s.paper_height - mm(297.0)).abs() < 2 * PT && s.left > mm(12.0) {
            let first = if top < mm(36.0) { 87.0 } else { 105.0 };
            for (y, len) in [(first, 3.0), (148.5, 5.0), (first + 105.0, 3.0)] {
                marks.push(Mark::Rule { y: mm(y), x: mm(5.0), len: mm(len), thickness: 250 });
            }
        }
        Head { marks, end: (top + mm(45.0)).max(address).max(side) + mm(8.46) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_in_the_head() {
        let of = |s: &str| Letter::of(&s.lines().filter_map(|l| l.split_once(": ")).map(|(k, v)| (k.into(), v.into())).collect::<Vec<_>>());
        assert_eq!(of("title: x\nfrom: A"), None);
        let l = of("to: Max Beispiel, Weg 2, 54321 Ort\nfrom: Firma, Inc.; Str. 1\nphone: 0123\ninfo: Kunde 7, Vertrag 9\ndate: heute\ntitle: \"Sache\"").unwrap();
        assert_eq!((l.to.len(), l.from), (3, vec!["Firma, Inc.".to_string(), "Str. 1".into()]));
        assert_eq!((l.about, l.date.as_deref(), l.subject.as_deref()), (vec!["0123".to_string(), "Kunde 7".into(), "Vertrag 9".into()], Some("heute"), Some("Sache")));
    }

    #[test]
    fn the_address_is_in_the_window() {
        let md = "---\ntitle: Sache\nto: Max Beispiel, Weg 2, 54321 Ort\nfrom: Erika Muster, Str. 1\n---\n\nGuten Tag\n";
        let Ok(setup) = crate::css::read(&[crate::css::Sheet::named("letter").unwrap()], None) else { return };
        let Ok(mut r) = super::super::new(setup.style) else { return };
        let lines = |r: &mut Renderer, md: &str| {
            let d = r.typeset(&crate::parser::Parser::parse(md));
            let at = |p: usize| d.pages[p].marks.iter().filter_map(|m| if let Mark::Line { y, x, line, .. } = m { Some((f64::from(*x) / MM, f64::from(*y) / MM, line.tag)) } else { None }).collect::<Vec<_>>();
            (0..d.pages.len()).map(at).collect::<Vec<_>>()
        };
        let one = lines(&mut r, md);
        assert_eq!(one.len(), 1);
        // the line above the address, the address, the sender, the subject, the text; no page number
        assert_eq!(one[0].len(), 1 + 3 + 2 + 1 + 1, "{:?}", one[0]);
        for (x, y, _) in &one[0][1..4] {
            assert!((*x - 25.0).abs() < 0.1 && (62.7..90.0).contains(y), "{x} {y}");
        }
        assert!((98.0..108.0).contains(&one[0][6].1), "the subject: {:?}", one[0][6]);
        // without `to` it is as it was
        let none = lines(&mut r, &md.replace("to: ", "x: "));
        assert!(none[0].iter().any(|l| l.1 < 60.0), "{none:?}");
    }
}
