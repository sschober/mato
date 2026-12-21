//! paragraph building and Knuth-Plass line breaking, modelled closely on
//! troff-kp's `kp_break_paragraph()` (same cost function, same epoch
//! handling for a narrower first line, same space distribution and
//! optical margin protrusion), so the two can be compared line by line.
use std::rc::Rc;
use super::font::{scale, Font};
use super::hyph::Hyphenator;

/// what troff-kp's protrusion tables key on: the glyph's ASCII code, or
/// one of a few named special characters
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Class {
    None,
    Ascii(char),
    Named(&'static str),
}

#[derive(Debug, Clone)]
pub struct PGlyph {
    pub font: usize,
    pub size: i32,
    pub glyph: usize,
    pub w: i32,
    pub class: Class,
    /// vertical offset (negative = raised), for superscripts
    pub rise: i32,
    /// kern before this glyph; only used for the hyphen of a
    /// discretionary break, kerned against the letter before it
    pub pre_kern: i32,
    /// letter spacing added before this glyph (0 at the start of a word)
    pub track: i32,
    /// the font's kern against the glyph before (the typography debug
    /// view shows it; the kern itself is an `Item::Kern`)
    pub kern: i32,
    /// text color (links), 16 bit RGB; None is the line's color
    pub color: Option<Rgb>,
    /// the link this glyph belongs to: its annotation, as mom's pdfhref
    /// passes it to `markstart`
    pub link: Option<Rc<str>>,
    /// a hyphen at a point inside a compound's part, where the compound
    /// has a joint to break at instead ("Skifah-ren" for "Ski-fahren")
    pub weak: bool,
}

#[derive(Debug, Clone)]
pub enum Item {
    G(PGlyph),
    Kern(i32),
    Space(i32),
    /// a break opportunity inside a word; when broken, the glyph (a
    /// hyphen) is appended to the line
    Disc(Option<PGlyph>),
    /// zero width anchor, e.g. of a footnote, reported with its line
    Mark(usize),
}

impl Item {
    fn width(&self) -> i32 {
        match self {
            Item::G(g) => g.w,
            Item::Kern(k) => *k,
            Item::Space(w) => *w,
            Item::Disc(_) | Item::Mark(_) => 0,
        }
    }
}

/// soft hyphen: an explicit hyphenation point (groff's `\%`); a word
/// containing one is hyphenated only there
pub const SHY: char = '\u{ad}';
/// zero width non-joiner: separates glyphs that must not be kerned
/// against each other (mom's smart quotes)
pub const NOKERN: char = '\u{200c}';

/// a character of input text
#[derive(Debug, Clone, PartialEq)]
pub enum InChar {
    Char(char),
    /// a groff special character name (`em`, `one.oldstyle`, ...)
    Name(String),
}

/// a color as 16 bit RGB, like troff's `mr` command
pub type Rgb = (u16, u16, u16);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub font: usize,
    pub size: i32,
}

/// the fonts of a document, each loaded on first use: a groff font file
/// of the Alegreya family carries some 200,000 kerning pairs, and a diary
/// entry rarely needs bold italic or the code face
pub struct Fonts {
    names: Vec<String>,
    cells: Vec<std::cell::OnceCell<std::sync::Arc<Font>>>,
}

impl Fonts {
    /// checks that every font file exists; loads nothing yet
    pub fn new(names: &[String]) -> Result<Fonts, String> {
        for n in names {
            Font::locate(n)?;
        }
        Ok(Fonts { names: names.to_vec(), cells: names.iter().map(|_| std::cell::OnceCell::new()).collect() })
    }

    pub fn get(&self, i: usize) -> &Font {
        self.cells[i].get_or_init(|| Font::shared(&self.names[i]).unwrap_or_else(|e| panic!("{e}")))
    }

    pub fn glyph(&self, st: Style, c: &InChar) -> Option<PGlyph> {
        let f = self.get(st.font);
        let (idx, class) = match c {
            InChar::Char(ch) => (f.lookup_char(*ch)?, if ch.is_ascii() { Class::Ascii(*ch) } else { Class::None }),
            InChar::Name(n) => {
                let class = match n.as_str() {
                    "em" => Class::Named("em"),
                    "en" => Class::Named("en"),
                    "oq" => Class::Named("oq"),
                    "cq" => Class::Named("cq"),
                    "lq" => Class::Named("lq"),
                    "rq" => Class::Named("rq"),
                    _ => Class::None,
                };
                (f.lookup_name(n)?, class)
            }
        };
        Some(PGlyph {
            font: st.font,
            size: st.size,
            glyph: idx,
            w: scale(f.glyphs[idx].width, st.size),
            class,
            rise: 0,
            pre_kern: 0,
            track: 0,
            kern: 0,
            color: None,
            link: None,
            weak: false,
        })
    }

    fn hyphen(&self, st: Style) -> Option<PGlyph> {
        self.glyph(st, &InChar::Name("hy".into()))
            .or_else(|| self.glyph(st, &InChar::Char('-')))
    }

    pub fn space_width(&self, st: Style) -> i32 {
        scale(self.get(st.font).space_width, st.size)
    }
}

/// collects the items of one paragraph
pub struct ParaBuilder<'a> {
    fonts: &'a Fonts,
    hyph: Option<&'a Hyphenator>,
    pub items: Vec<Item>,
    word: Vec<(InChar, Style)>,
    /// the color and link of each letter of `word`
    word_color: Vec<(Option<Rgb>, Option<Rc<str>>)>,
    /// color of the text pushed now (links)
    pub color: Option<Rgb>,
    /// the link of the text pushed now
    pub link: Option<Rc<str>>,
    /// explicit hyphenation points of the current word (char indices)
    explicit: Vec<usize>,
    /// mato's own hyphenation, beyond troff's: no hyphens in a word with
    /// a capital inside ("NASA", "OpenAir"), and a compound's joints
    /// before the points inside its parts (from `lexicon`)
    pub smart: bool,
    /// words known to be words (lower case): the document's and a word
    /// list's, for finding a compound's joints
    pub lexicon: Option<&'a std::collections::HashSet<String>>,
    pub warnings: Vec<String>,
    /// extra space between the letters of a word (mom's letter spacing
    /// in heading styles; troff's `u` output command)
    pub tracking: i32,
    /// word space in twelfths of the font's space width (troff's `.ss`;
    /// letter spaced headings double it so the words stay apart)
    pub word_space: i32,
    /// minimum letters before the first / after the last hyphenation
    /// point (troff's `.hy` mode)
    pub hyph_min: (usize, usize),
}

fn is_letter(c: &InChar) -> bool {
    matches!(c, InChar::Char(ch) if ch.is_alphabetic())
}

fn breaks_after(c: &InChar) -> bool {
    match c {
        InChar::Char('-') => true,
        InChar::Name(n) => n == "em" || n == "hy",
        _ => false,
    }
}

const LIGATURES: [&str; 5] = ["ffi", "ffl", "ff", "fi", "fl"];

impl<'a> ParaBuilder<'a> {
    pub fn new(fonts: &'a Fonts, hyph: Option<&'a Hyphenator>) -> Self {
        ParaBuilder { fonts, hyph, items: Vec::new(), word: Vec::new(), word_color: Vec::new(), color: None, link: None, explicit: Vec::new(), smart: false, lexicon: None, warnings: Vec::new(), tracking: 0, word_space: 12, hyph_min: (2, 2) }
    }

    pub fn push_char(&mut self, c: InChar, st: Style) {
        if c == InChar::Char(SHY) {
            self.explicit.push(self.word.len());
            return;
        }
        self.word.push((c, st));
        self.word_color.push((self.color, self.link.clone()));
    }

    pub fn push_space(&mut self, st: Style) {
        self.flush_word();
        if self.items.is_empty() || matches!(self.items.last(), Some(Item::Space(_))) {
            return;
        }
        // troff's `u` spaces after every letter, the last one too, so in a
        // letter spaced heading the word space comes on top of it
        if self.tracking != 0 && matches!(self.items.last(), Some(Item::G(_))) {
            self.items.push(Item::Kern(self.tracking));
        }
        self.items.push(Item::Space(self.fonts.space_width(st) * self.word_space / 12));
    }

    /// append ready-made items to the current word's end (no break
    /// opportunity in between)
    pub fn push_items(&mut self, items: Vec<Item>) {
        self.flush_word();
        self.items.extend(items);
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.word.is_empty()
    }

    pub fn finish(mut self) -> (Vec<Item>, Vec<String>) {
        self.flush_word();
        while matches!(self.items.last(), Some(Item::Space(_))) {
            self.items.pop();
        }
        (self.items, self.warnings)
    }

    /// hyphenation points of the current word, as char indices. Like
    /// troff, parts separated by break-after characters (`-`, em dash)
    /// are hyphenated on their own.
    fn hyphen_points(&self) -> Vec<(usize, bool)> {
        let Some(h) = self.hyph else { return Vec::new() };
        let w = &self.word;
        let mut out = Vec::new();
        let mut seg_start = 0;
        for i in 0..=w.len() {
            if i == w.len() || breaks_after(&w[i].0) {
                out.extend(self.segment_points(h, seg_start, i));
                seg_start = i + 1;
            }
        }
        out
    }

    /// hyphenation points of word[from..to], which must be of the form
    /// punct* letters punct*
    fn segment_points(&self, h: &Hyphenator, from: usize, to: usize) -> Vec<(usize, bool)> {
        let w = &self.word[from..to];
        let first = w.iter().position(|(c, _)| is_letter(c));
        let last = w.iter().rposition(|(c, _)| is_letter(c));
        let (Some(a), Some(b)) = (first, last) else { return Vec::new() };
        if !w[a..=b].iter().all(|(c, _)| is_letter(c)) {
            return Vec::new();
        }
        let core: String = w[a..=b]
            .iter()
            .map(|(c, _)| if let InChar::Char(ch) = c { *ch } else { ' ' })
            .collect();
        if self.smart && core.chars().skip(1).any(char::is_uppercase) {
            return Vec::new();
        }
        let (l, r) = self.hyph_min;
        let points = h.hyphenate_min(&core, l, r);
        // a compound's joints: a point with a known word on either side;
        // where there is one, the others are weak
        let joints: Vec<bool> = match self.lexicon {
            Some(lex) if self.smart => {
                let lower: Vec<char> = core.to_lowercase().chars().collect();
                points.iter().map(|&k| is_joint(&lower, k, lex)).collect()
            }
            _ => vec![false; points.len()],
        };
        let any = joints.iter().any(|&j| j);
        points.into_iter().zip(joints).map(|(k, j)| (from + a + k, any && !j)).collect()
    }

    /// hyphenation points that fall inside a ligature (troff forms
    /// ligatures first, so those points are lost)
    fn drop_points_inside_ligatures(&self, points: &mut [bool]) {
        let w = &self.word;
        let mut i = 0;
        while i < w.len() {
            let mut step = 1;
            if w[i].0 == InChar::Char('f') {
                for lig in LIGATURES {
                    let n = lig.len();
                    if i + n <= w.len()
                        && lig.chars().enumerate().all(|(k, lc)| w[i + k].0 == InChar::Char(lc) && w[i + k].1 == w[i].1)
                        && self.fonts.get(w[i].1.font).has_ligature(lig)
                        && self.fonts.get(w[i].1.font).lookup_name(lig).is_some()
                    {
                        points[i + 1..i + n].fill(false);
                        step = n;
                        break;
                    }
                }
            }
            i += step;
        }
    }

    fn flush_word(&mut self) {
        let mut weak_at = Vec::new();
        if self.word.is_empty() {
            return;
        }
        // troff turns break-after characters into break points only while
        // hyphenating a word, i.e. not in words with explicit \% points
        let auto_hyph = self.explicit.is_empty() && self.hyph.is_some();
        let list: Vec<usize> = if self.explicit.is_empty() {
            let pts = self.hyphen_points();
            weak_at = pts.iter().filter(|p| p.1).map(|p| p.0).collect();
            pts.into_iter().map(|p| p.0).collect()
        } else {
            std::mem::take(&mut self.explicit).into_iter().filter(|&p| p > 0 && p < self.word.len()).collect()
        };
        // per character: is there a point before it? A table, not the
        // list: looking each character up in the list made a long word
        // with many points quadratic
        let mut points = vec![false; self.word.len() + 1];
        for p in list {
            if let Some(x) = points.get_mut(p) {
                *x = true;
            }
        }
        self.drop_points_inside_ligatures(&mut points);
        let word = std::mem::take(&mut self.word);
        let colors = std::mem::take(&mut self.word_color);
        let mut prev: Option<PGlyph> = None;
        let mut i = 0;
        while i < word.len() {
            let (c, st) = &word[i];
            if i > 0 && points[i] {
                let hy_style = word[i - 1].1;
                let hy = self.fonts.hyphen(hy_style).map(|mut h| {
                    (h.color, h.link) = colors[i - 1].clone();
                    h.weak = weak_at.contains(&i);
                    if let Some(p) = &prev {
                        if p.font == h.font && p.size == h.size {
                            h.pre_kern = scale(self.fonts.get(h.font).kern(p.glyph, h.glyph), h.size);
                        }
                    }
                    h
                });
                self.items.push(Item::Disc(hy));
                // troff keeps kerning across a hyphenation point
            }
            if *c == InChar::Char(NOKERN) {
                prev = None;
                i += 1;
                continue;
            }
            // `\~`: a word space without a break (troff also stretches it)
            if *c == InChar::Char('\u{a0}') {
                self.items.push(Item::Kern(self.fonts.space_width(*st)));
                prev = None;
                i += 1;
                continue;
            }
            // ligatures (not across a hyphenation point or style change)
            let mut glyph = None;
            let mut consumed = 1;
            if *c == InChar::Char('f') {
                for lig in LIGATURES {
                    let n = lig.len();
                    if i + n > word.len() {
                        continue;
                    }
                    let matches = lig.chars().enumerate().all(|(k, lc)| {
                        word[i + k].0 == InChar::Char(lc) && word[i + k].1 == *st
                    });
                    // like troff, a ligature wins over a hyphenation
                    // point inside it
                    if matches && self.fonts.get(st.font).has_ligature(lig) {
                        if let Some(g) = self.fonts.glyph(*st, &InChar::Name(lig.into())) {
                            glyph = Some(PGlyph { class: Class::None, ..g });
                            consumed = n;
                            break;
                        }
                    }
                }
            }
            // the font's own ligatures beyond groff's (Alegreya's Th), not
            // across a hyphenation point: a compound's joint keeps its letters
            if glyph.is_none() {
                let font = self.fonts.get(st.font);
                let fits = |l: &[char]| {
                    i + l.len() <= word.len()
                        && l.iter().enumerate().all(|(k, lc)| word[i + k].0 == InChar::Char(*lc) && word[i + k].1 == *st)
                        && !points[i + 1..i + l.len()].contains(&true)
                };
                // the longest first (Minion's f_f_i before f_f)
                let best = font.extra_ligatures.iter().filter(|(l, _)| fits(l)).max_by_key(|(l, _)| l.len());
                if let Some((l, g)) = best {
                    if let Some(lg) = self.fonts.glyph(*st, &InChar::Name(g.clone())) {
                        glyph = Some(PGlyph { class: Class::None, ..lg });
                        consumed = l.len();
                    }
                }
            }
            // a contextual form: a letter shaped for the one after it
            // (Alegreya narrows f before t, f, l and others), as HarfBuzz
            // would set it; across a hyphenation point too, like troff's
            // ligatures, as the narrower f also stands before a hyphen
            if let (None, InChar::Char(ch), Some((InChar::Char(nx), nst))) = (&glyph, c, word.get(i + 1)) {
                if nst == st {
                    if let Some(g) = self.fonts.get(st.font).before.get(&(*ch, *nx)) {
                        if let (Some(fg), Some(plain)) = (self.fonts.glyph(*st, &InChar::Name(g.clone())), self.fonts.glyph(*st, c)) {
                            glyph = Some(PGlyph { class: plain.class, ..fg });
                        }
                    }
                }
            }
            let glyph = glyph.or_else(|| self.fonts.glyph(*st, c));
            // small caps `X.sc` the font lacks (often the capitals): the
            // plain letter, which is what small caps show for capitals anyway
            let glyph = glyph.or_else(|| match c {
                InChar::Name(n) => {
                    let mut base = n.strip_suffix(".sc")?.chars();
                    match (base.next(), base.next()) {
                        (Some(ch), None) => self.fonts.glyph(*st, &InChar::Char(ch)),
                        _ => None,
                    }
                }
                _ => None,
            });
            match glyph {
                Some(mut g) => {
                    (g.color, g.link) = colors[i].clone();
                    if self.tracking != 0 && i > 0 {
                        self.items.push(Item::Kern(self.tracking));
                        g.track = self.tracking;
                    }
                    if let Some(p) = &prev {
                        if p.font == g.font && p.size == g.size {
                            let k = self.fonts.get(g.font).kern(p.glyph, g.glyph);
                            if k != 0 {
                                g.kern = scale(k, g.size);
                                self.items.push(Item::Kern(g.kern));
                            }
                        }
                    }
                    self.items.push(Item::G(g.clone()));
                    prev = Some(g);
                }
                None => {
                    self.warnings.push(format!("no glyph for {c:?} in {}", self.fonts.get(st.font).name));
                }
            }
            i += consumed;
            // ... and only between letters (both need hyphenation codes)
            if breaks_after(c)
                && auto_hyph
                && i < word.len()
                && is_letter(&word[i].0)
                && i >= 2
                && is_letter(&word[i - consumed - 1].0)
            {
                self.items.push(Item::Disc(None));
            }
            // the font kerns a hyphen with what follows ("E-Bike"), as
            // HarfBuzz does; troff never kerns after a character it may
            // break after. A kern right after a break point is dropped
            // when the line breaks there.
            if breaks_after(c) && super::font::no_forms() {
                prev = None;
            }
        }
    }
}

// ---- protrusion tables, copied from troff-kp (env.cpp) ----

fn right_protrusion_permille(c: Class) -> i32 {
    match c {
        Class::Ascii(ch) => match ch {
            '.' => 700,
            ',' | ':' => 500,
            ';' => 300,
            '!' | '?' => 100,
            '\'' => 400,
            '"' => 300,
            ')' => 200,
            '{' => 200,
            '}' => 400,
            '<' => 100,
            '>' => 200,
            'A' | 'F' | 'K' | 'L' | 'T' | 'V' | 'W' | 'X' | 'Y' | 'k' | 'r' | 'v' | 'w' | 'x'
            | 'y' | 'O' => 50,
            'Q' => 70,
            _ => 0,
        },
        Class::Named("em") => 150,
        Class::Named("en") => 200,
        Class::Named("oq") | Class::Named("cq") => 400,
        Class::Named("lq") | Class::Named("rq") => 300,
        _ => 0,
    }
}

fn left_protrusion_permille(c: Class) -> i32 {
    match c {
        Class::Ascii(ch) => match ch {
            '(' => 100,
            '{' => 400,
            '<' => 200,
            '\'' => 300,
            '"' => 300,
            '}' => 200,
            '>' => 100,
            'A' | 'J' | 'T' | 'V' | 'W' | 'X' | 'Y' | 'v' | 'w' | 'x' | 'O' | 'C' | 'G' | 'Q' => 50,
            _ => 0,
        },
        Class::Named("oq") | Class::Named("cq") | Class::Named("lq") | Class::Named("rq") => 300,
        _ => 0,
    }
}

fn permille(w: i32, p: i32) -> i32 {
    // troff's scale(): rounded
    ((i64::from(w) * i64::from(p) + 500) / 1000) as i32
}

const KP_HYPHEN_PROTRUSION_PERMILLE: i32 = 500;

/// a set line: glyphs with x offsets relative to the line's start
#[derive(Debug, Clone)]
pub struct Line {
    /// x of the line start relative to the left margin (indent minus left protrusion)
    pub x0: i32,
    pub glyphs: Vec<(i32, PGlyph)>,
    pub width: i32,
    /// `Item::Mark`s contained in the line
    pub marks: Vec<usize>,
    /// the text the first n glyphs stand for, when it is not theirs
    /// (PDF /ActualText): a drop cap's first word with its letter
    pub actual: Option<(usize, String)>,
    /// how the line was set, for the typography debug view
    /// (`MATO_DEBUG_TYPO`); None for lines not set by the breaker
    pub dbg: Option<Box<LineDebug>>,
    /// font expansion: the glyphs set this much wider (negative:
    /// narrower), in 1/100000; their x positions include it
    pub expand: i32,
}

/// how a line was set: what the typography debug view draws
#[derive(Debug, Clone, Default)]
pub struct LineDebug {
    /// word spaces: x (like a glyph's), width as set, natural width
    pub spaces: Vec<(i32, i32, i32)>,
    /// broken with a hyphen; `hy_run` counts the hyphenated lines in a
    /// row up to this one
    pub hyphen: bool,
    pub hy_run: u8,
    /// how far the first / last glyph hangs into the margin
    pub lp: i32,
    pub rp: i32,
    /// the measure the line was set to
    pub measure: i32,
    /// the glyphs' total advance width
    pub ink: i32,
    /// stretched to the measure (not a last line, not ragged)
    pub justified: bool,
    /// the font expansion used, in 1/100000
    pub expand: i32,
    /// the glyph each word space comes before, for the line's text
    pub space_at: Vec<usize>,
    /// ends hyphenated with fewer than three letters on a side
    pub edge_hyphen: bool,
    /// ... inside a compound's part, where it had a joint
    pub weak_hyphen: bool,
}

struct Bp {
    /// item index
    p: usize,
    space: bool,
    sw: i32,
    hy: Option<PGlyph>,
    rp: i32,
    /// a hyphenation point with fewer than three letters on one side
    /// ("Ta-ge", "ge-hen", "Kinderga-be"): allowed, but costs more
    edge: bool,
    /// inside a compound's part (see PGlyph::weak)
    weak: bool,
}

/// a compound's joint at `k` of the lower case word `w`: the part after
/// it a known word of four letters or more, the part before one of three
/// or more, maybe with a joining s ("Arbeits-zeit")
fn is_joint(w: &[char], k: usize, lex: &std::collections::HashSet<String>) -> bool {
    if k < 3 || w.len() - k < 4 {
        return false;
    }
    let right: String = w[k..].iter().collect();
    if !lex.contains(&right) {
        return false;
    }
    let left: String = w[..k].iter().collect();
    lex.contains(&left) || (k > 3 && left.ends_with('s') && lex.contains(&left[..left.len() - 1]))
}

/// letters, not punctuation (a ligature counts as one)
fn is_letter_glyph(g: &PGlyph) -> bool {
    match g.class {
        Class::None => true,
        Class::Ascii(c) => c.is_alphabetic(),
        Class::Named(_) => false,
    }
}

/// the letters of the word part around a hyphenation point at `k`: back
/// and forward to a space or a break after a hyphen or dash
fn letters_around(it: &[Item], k: usize) -> (usize, usize) {
    let stop = |x: &Item| matches!(x, Item::Space(_) | Item::Disc(None));
    let count = |x: &Item| usize::from(matches!(x, Item::G(g) if is_letter_glyph(g)));
    let before = it[..k].iter().rev().take_while(|x| !stop(x)).map(count).sum();
    let after = it[k + 1..].iter().take_while(|x| !stop(x)).map(count).sum();
    (before, after)
}

/// a hyphenation point with fewer than three letters on a side: over the
/// bench and the diary 10000 takes a quarter of them away (277 to 201)
/// and fewer lines end hyphenated (12.1% to 11.6%, runs of 3+ 20 to 16),
/// for slightly looser lines (beyond 1.6x 1.99% to 2.16%)
const EDGE_HYPHEN_DEMERITS: i64 = 10_000;
/// a hyphen inside a compound's part where it has a joint to break at
/// ("Skifah-ren" for "Ski-fahren"): over the bench and the diary (with
/// its word list) 30000 takes such hyphens from 77 to 41, lines beyond
/// 1.6x from 2.19% to 2.27%
const WEAK_HYPHEN_DEMERITS: i64 = 30_000;

pub struct Breaker {
    /// alternates the end from which spare space is handed out, like
    /// troff's static `do_reverse_node_list`
    reverse: bool,
    pub line_penalty: i64,
    /// troff's ordinary first-fit breaking instead of K-P, without
    /// protrusion (environments without `.kp 1`, e.g. mom's footnotes)
    greedy: bool,
    /// no space distribution (flush left/right text such as margin notes)
    ragged: bool,
    /// width of the space troff keeps at the end of a paragraph (the
    /// newline after its last word); counts against the last line
    pub trailing: i32,
    /// troff's `.kp` exactly (see `PageStyle::troff_breaking`)
    pub troff: bool,
    /// K-P for flush left text (`PageStyle::ragged`): lines are not
    /// stretched or shrunk, a line costs by how much it falls short of
    /// the measure, hyphens cost more (see `rag_cost`)
    pub rag: bool,
}

impl Default for Breaker {
    fn default() -> Self {
        Breaker { reverse: false, line_penalty: 10, greedy: false, ragged: false, trailing: 0, troff: false, rag: false }
    }
}

/// the measure of a paragraph's lines: the first `narrow` ones (beside a
/// drop cap) `first`, the others `rest`, each (width, indent)
#[derive(Clone, Copy)]
struct Measure {
    narrow: usize,
    first: (i32, i32),
    rest: (i32, i32),
}

impl Measure {
    /// line `k` (from 0)
    fn of(&self, k: usize) -> (i32, i32) {
        if k < self.narrow { self.first } else { self.rest }
    }
}

/// TeX's (plain.tex): a hyphen costs this penalty (squared into the
/// demerits), two hyphenated lines in a row and a hyphen in the last line
/// but one these demerits, and lines of fitness classes further than one
/// apart these
const HYPHEN_PENALTY: i64 = 100;
const DOUBLE_HYPHEN_DEMERITS: i64 = 10_000;
const FINAL_HYPHEN_DEMERITS: i64 = 5_000;
const ADJ_DEMERITS: i64 = 10_000;
/// a paragraph of 2+ lines ending in a single word shorter than a sixth
/// of the measure: looks like a gap before the next paragraph. Over the
/// diary 20000 takes a third of them away (3.0% to 2.0%) for 0.4% more
/// lines beyond 1.25x; 50000 halves them, but loosens lines beyond 1.6x.
const SHORT_LAST_DEMERITS: i64 = 20_000;
/// how far a word space may stretch and shrink, in parts of its natural
/// width: stretch 1/2 as Computer Modern's; shrink 1/5, not its 1/3, since
/// the glyphs give a little too (font expansion, 0.2.57)
const STRETCH_DIV: i32 = 2;
const SHRINK_DIV: i32 = 5;
/// font expansion (pdfTeX's, microtype's): a line's glyphs may be set up to
/// this much wider or narrower, in 1/100000 (2%)
const MAX_EXPAND: i32 = 2000;
/// flush left text: a hyphen's penalty (squared), about a line 17% short;
/// without a measure to fill there is less reason to break a word
const RAG_HYPHEN_PENALTY: i64 = 300;

fn expand_room(glyphs: i32) -> i32 {
    (i64::from(glyphs.max(0)) * i64::from(MAX_EXPAND) / 100_000) as i32
}

impl Breaker {
    /// a line's demerits without penalties, and its fitness class; None
    /// when it cannot be set (its spaces would shrink beyond their limit).
    /// `nat` natural width, `nsp` spaces of natural width `stw`, `tlen` the
    /// measure; the last line is set at its natural width unless it has to
    /// shrink. Overfull lines without spaces cost as before (a word too
    /// long for the measure has to go somewhere).
    fn line_cost(&self, nat: i32, nsp: i64, stw: i32, tlen: i32, last: bool) -> Option<(i64, usize)> {
        if self.rag && !self.troff {
            return self.rag_cost(nat, nsp, tlen, last);
        }
        // the glyphs can give a little too (font expansion)
        let ex = if self.troff { 0 } else { expand_room(nat - stw) };
        let pen = self.line_penalty;
        if self.troff {
            // groff's: the space left over against the measure
            return if nat > tlen {
                (nsp == 0).then(|| {
                    let f = if tlen > 0 { i64::from(nat - tlen) * 10000 / i64::from(tlen) } else { 10000 };
                    (f * f + pen * pen + 100_000_000, 2)
                })
            } else if last {
                Some((0, 2))
            } else {
                let f = if tlen > 0 { i64::from(tlen - nat) * 10000 / i64::from(tlen) } else { 10000 };
                Some((if nsp == 0 { f * f + pen * pen } else { f * f / nsp + pen * pen }, 2))
            };
        }
        let badness = |r: f64| -> i64 { (100.0 * r.abs().powi(3)).min(10_000.0) as i64 };
        let short = tlen - nat;
        if nsp == 0 || stw == 0 {
            if nat > tlen {
                let f = if tlen > 0 { i64::from(nat - tlen) * 10000 / i64::from(tlen) } else { 10000 };
                return Some((f * f + pen * pen + 100_000_000, 2));
            }
            if last {
                return Some((pen * pen, 2));
            }
            // nothing to stretch: as bad as it gets, unless it fits exactly
            let b = if short == 0 { 0 } else { 10_000 };
            return Some(((pen + b) * (pen + b), 0));
        }
        if short >= 0 {
            if last {
                return Some((pen * pen, 2));
            }
            let r = f64::from(short) / f64::from((stw / STRETCH_DIV + ex).max(1));
            let b = badness(r);
            let class = if b > 99 {
                0
            } else if b > 12 {
                1
            } else {
                2
            };
            return Some(((pen + b) * (pen + b), class));
        }
        let shrink = stw / SHRINK_DIV + ex;
        if -short > shrink {
            return None;
        }
        let b = badness(f64::from(-short) / f64::from(shrink.max(1)));
        Some(((pen + b) * (pen + b), if b > 12 { 3 } else { 2 }))
    }

    /// a flush left line's demerits: the square of its shortfall in
    /// percent of the measure (10% costs 100, a third the most, 10000),
    /// plus the line penalty, squared as TeX's; one class, since nothing
    /// is stretched. A line longer than the measure only when it is a
    /// single word that cannot be broken.
    fn rag_cost(&self, nat: i32, nsp: i64, tlen: i32, last: bool) -> Option<(i64, usize)> {
        let pen = self.line_penalty;
        if nat > tlen {
            return (nsp == 0).then(|| {
                let f = if tlen > 0 { i64::from(nat - tlen) * 10000 / i64::from(tlen) } else { 10000 };
                (f * f + pen * pen + 100_000_000, 2)
            });
        }
        if last {
            return Some((pen * pen, 2));
        }
        let pct = if tlen > 0 { i64::from(tlen - nat) * 100 / i64::from(tlen) } else { 0 };
        let b = (pct * pct).min(10_000);
        Some(((pen + b) * (pen + b), 2))
    }

    /// break `items` into lines. `first` = (number of lines, their indent)
    /// set at a narrower width; the rest is set at `line_length` with
    /// `indent`.
    pub fn break_paragraph(
        &mut self,
        items: &[Item],
        line_length: i32,
        indent: i32,
        first: (usize, i32),
    ) -> Vec<Line> {
        // one run over the whole paragraph, the narrow first lines (beside
        // a drop cap) included: breaking them on their own, as if the
        // whole paragraph were that narrow, left them loose
        let (narrow, first_indent) = first;
        let mut out = Vec::new();
        if self.troff {
            // troff: the narrow lines first, as if all were narrow, then
            // the rest anew
            let (mut narrow, mut start) = (narrow, 0);
            while start < items.len() {
                let (ind, limit) = if narrow > 0 { (first_indent, narrow) } else { (indent, usize::MAX) };
                let m = Measure { narrow: 0, first: (0, 0), rest: (line_length - ind, ind) };
                let (lines, next) = self.epoch(items, start, m, limit);
                out.extend(lines);
                start = next;
                narrow = 0;
            }
        } else {
            let m = Measure { narrow, first: (line_length - first_indent, first_indent), rest: (line_length - indent, indent) };
            out = self.epoch(items, 0, m, usize::MAX).0;
        }
        let mut run = 0u8;
        for d in out.iter_mut().filter_map(|l| l.dbg.as_mut()) {
            run = if d.hyphen { run.saturating_add(1) } else { 0 };
            d.hy_run = run;
        }
        out
    }

    /// break like troff without `.kp`: fill each line as far as it goes
    pub fn break_greedy(&mut self, items: &[Item], line_length: i32) -> Vec<Line> {
        self.greedy = true;
        let lines = self.break_paragraph(items, line_length, 0, (0, 0));
        self.greedy = false;
        lines
    }

    /// greedy and unjustified, like margin notes
    pub fn break_ragged(&mut self, items: &[Item], line_length: i32) -> Vec<Line> {
        self.ragged = true;
        let lines = self.break_greedy(items, line_length);
        self.ragged = false;
        lines
    }

    /// one DP run over items[start..]; emits at most `limit` lines and
    /// returns them with the item index where the rest starts
    fn epoch(&mut self, items: &[Item], start: usize, m: Measure, limit: usize) -> (Vec<Line>, usize) {
        let it = &items[start..];
        // the widest measure, for the cut-off of the search; greedy
        // breaking has no narrow lines
        let tlen = m.rest.0.max(m.first.0);
        let kn = m.narrow + 1;
        // prefix widths / space counts
        let mut w = vec![0i32; it.len() + 1];
        let mut s = vec![0usize; it.len() + 1];
        // and the spaces' natural widths, which their stretch and shrink
        // are parts of
        let mut sp = vec![0i32; it.len() + 1];
        for (k, item) in it.iter().enumerate() {
            w[k + 1] = w[k] + item.width();
            s[k + 1] = s[k] + usize::from(matches!(item, Item::Space(_)));
            sp[k + 1] = sp[k] + if let Item::Space(x) = item { *x } else { 0 };
        }
        let mut bps: Vec<Bp> = Vec::new();
        for (k, item) in it.iter().enumerate() {
            match item {
                Item::Space(sw) => {
                    let last = it[..k].iter().rev().find_map(|x| if let Item::G(g) = x { Some(g) } else { None });
                    let rp = last.map_or(0, |g| permille(g.w, right_protrusion_permille(g.class)));
                    bps.push(Bp { p: k, space: true, sw: *sw, hy: None, rp, edge: false, weak: false });
                }
                Item::Disc(hy) => {
                    let rp = hy.as_ref().map_or_else(
                        || {
                            let last = it[..k].iter().rev().find_map(|x| if let Item::G(g) = x { Some(g) } else { None });
                            last.map_or(0, |g| permille(g.w, right_protrusion_permille(g.class)))
                        },
                        |g| permille(g.w, KP_HYPHEN_PROTRUSION_PERMILLE),
                    );
                    let edge = hy.is_some() && {
                        let (a, b) = letters_around(it, k);
                        a < 3 || b < 3
                    };
                    let weak = hy.as_ref().is_some_and(|g| g.weak);
                    bps.push(Bp { p: k, space: false, sw: 0, hy: hy.clone(), rp, edge, weak });
                }
                _ => {}
            }
        }
        if self.greedy || self.rag {
            for b in &mut bps {
                b.rp = 0;
            }
        }
        let n = bps.len();
        // the newline after the paragraph's last word is a space node
        // still counted in troff's width_total (but never set)
        let trailing = if self.greedy { 0 } else { self.trailing };
        let total_w = w[it.len()] + trailing;
        let total_s = s[it.len()];
        let kern_after = |p: usize| -> i32 {
            match it.get(p + 1) {
                Some(Item::Kern(k)) => *k,
                _ => 0,
            }
        };
        let start_of = |i: usize| -> (i32, usize, i32) {
            // natural width, spaces and their width before line start
            if i == 0 {
                (0, 0, 0)
            } else {
                let b = &bps[i - 1];
                // a kern right after a hyphenation point belongs to the
                // unbroken word only
                let k = if b.space { 0 } else { kern_after(b.p) };
                let bsw = if b.space { b.sw } else { 0 };
                (w[b.p] + bsw + k, s[b.p] + usize::from(b.space), sp[b.p] + bsw)
            }
        };
        const INF: i64 = 10_000_000_000;
        // per breakpoint and fitness class of the line ending there (0
        // very loose, 1 loose, 2 decent, 3 tight): the least demerits,
        // and where the line starts with which class before it
        // ... and also per number of lines set so far, up to `m.narrow`
        // (the narrow lines' count matters, beyond it all lines are alike)
        let mut best = vec![vec![[INF; 4]; kn]; n + 2];
        let mut prev = vec![vec![[(usize::MAX, 0usize, 0u8); 4]; kn]; n + 2];
        best[0][0][2] = 0;
        let hyphen_at = |j: usize| j >= 1 && j <= n && !bps[j - 1].space;
        // a line twice as long as the measure: no line starting further
        // back can fit either (they only get longer; the margin covers
        // negative kerns and protrusion), so the search for j's best start
        // stops there and a paragraph costs n times its words per line,
        // not n squared. That holds for a line without spaces too, which
        // may be overfull (a long word with hyphenation points): at twice
        // the measure it costs over 2e8, more than breaking it at a point
        // in between; the nearest start, j - 1, is always tried, so every
        // breakpoint can still be reached.
        let too_long = if tlen > 0 { tlen.saturating_mul(2) } else { i32::MAX };
        for j in 1..=n + 1 {
            // from the nearest start back; on a tie the earliest start
            // wins, as it did when the loop ran forward (hence `<=`)
            for i in (0..j).rev() {
                let (w0, s0, sp0) = start_of(i);
                let (nat, nsp, stw) = if j == n + 1 {
                    (total_w - w0, total_s as i64 - s0 as i64, sp[it.len()] - sp0)
                } else {
                    let b = &bps[j - 1];
                    let hw = b.hy.as_ref().map_or(0, |g| g.w + g.pre_kern);
                    (w[b.p] + hw - w0 - b.rp, s[b.p] as i64 - s0 as i64, sp[b.p] - sp0)
                };
                if nat > too_long && i + 1 < j {
                    break;
                }
                if best[i].iter().all(|r| r.iter().all(|&b| b >= INF)) || nsp < 0 || nat <= 0 {
                    continue;
                }
                // TeX's penalties: a hyphen, two in a row, one ending the
                // last line but one
                let mut extra = 0;
                if self.troff {
                } else if hyphen_at(j) {
                    let hp = if self.rag { RAG_HYPHEN_PENALTY } else { HYPHEN_PENALTY };
                    extra += hp * hp;
                    if bps[j - 1].edge {
                        extra += EDGE_HYPHEN_DEMERITS;
                    }
                    if bps[j - 1].weak {
                        extra += WEAK_HYPHEN_DEMERITS;
                    }
                    if hyphen_at(i) {
                        extra += DOUBLE_HYPHEN_DEMERITS;
                    }
                }
                if !self.troff && j == n + 1 && hyphen_at(i) {
                    extra += FINAL_HYPHEN_DEMERITS;
                }
                for k0 in 0..kn {
                    if best[i][k0].iter().all(|&b| b >= INF) {
                        continue;
                    }
                    let Some((cost, class)) = self.line_cost(nat, nsp, stw, m.of(k0).0, j == n + 1) else { continue };
                    let short_last = if !self.troff && j == n + 1 && i > 0 && nsp == 0 && nat < m.of(k0).0 / 6 { SHORT_LAST_DEMERITS } else { 0 };
                    let k1 = (k0 + 1).min(m.narrow);
                    for c0 in 0..4 {
                        if best[i][k0][c0] >= INF {
                            continue;
                        }
                        // a very loose line next to a tight one, or the like
                        let adj = if (c0 as i32 - class as i32).abs() > 1 { ADJ_DEMERITS } else { 0 };
                        let d = best[i][k0][c0] + cost + extra + adj + short_last;
                        if d <= best[j][k1][class] {
                            best[j][k1][class] = d;
                            prev[j][k1][class] = (i, k0, c0 as u8);
                        }
                    }
                }
            }
        }
        let nat_of = |i: usize, j: usize| -> i32 {
            let (w0, _, _) = start_of(i);
            if j == n + 1 {
                total_w - w0
            } else {
                let b = &bps[j - 1];
                w[b.p] + b.hy.as_ref().map_or(0, |g| g.w + g.pre_kern) - w0
            }
        };
        if self.greedy {
            let mut chosen = Vec::new();
            let mut i = 0;
            while i <= n {
                if nat_of(i, n + 1) <= tlen {
                    break;
                }
                // the last breakpoint that still fits; forward, and only
                // as far as a line could possibly reach
                let mut j = i + 1;
                for k in i + 1..=n {
                    let nat = nat_of(i, k);
                    if nat > too_long {
                        break;
                    }
                    if nat <= tlen {
                        j = k;
                    }
                }
                chosen.push(j);
                i = j;
            }
            chosen.push(n + 1);
            return self.emit(it, &bps, &chosen, start, m, limit);
        }
        // traceback, from the cheapest class of the last line
        let mut chosen = Vec::new();
        let (mut k, mut c) = (0..kn).flat_map(|k| (0..4).map(move |c| (k, c))).min_by_key(|&(k, c)| best[n + 1][k][c]).unwrap_or((0, 2));
        let mut cur = n + 1;
        while cur > 0 && cur != usize::MAX {
            let (i, k0, c0) = prev[cur][k][c];
            cur = i;
            k = k0;
            c = usize::from(c0);
            if cur > 0 && cur != usize::MAX {
                chosen.push(cur);
            }
        }
        chosen.reverse();
        chosen.push(n + 1);
        self.emit(it, &bps, &chosen, start, m, limit)
    }

    /// set the lines ending at the `chosen` breakpoints (1-based; n+1 = end)
    #[allow(clippy::too_many_arguments)]
    fn emit(&mut self, it: &[Item], bps: &[Bp], chosen: &[usize], start: usize, m: Measure, limit: usize) -> (Vec<Line>, usize) {
        let n = bps.len();
        let mut lines = Vec::new();
        let mut from_item = 0usize;
        let mut prev_i = 0usize;
        for &j in chosen {
            if lines.len() == limit {
                return (lines, start + from_item);
            }
            let (tlen, indent) = m.of(lines.len());
            let last = j == n + 1;
            let to_item = if last { it.len() } else { bps[j - 1].p };
            let mut glyphs = Vec::new();
            let mut spaces = Vec::new();
            let mut space_x = Vec::new();
            let mut marks = Vec::new();
            let mut x = 0;
            for item in &it[from_item..to_item] {
                match item {
                    Item::G(g) => {
                        glyphs.push((x, g.clone()));
                        x += g.w;
                    }
                    Item::Kern(k) => x += k,
                    Item::Space(sw) => {
                        spaces.push((glyphs.len(), *sw));
                        space_x.push(x);
                        x += sw;
                    }
                    Item::Disc(_) => {}
                    Item::Mark(m) => marks.push(*m),
                }
            }
            let (rp, hy) = if last { (0, None) } else { (bps[j - 1].rp, bps[j - 1].hy.clone()) };
            let edge = !last && bps[j - 1].edge;
            let weak = !last && bps[j - 1].weak;
            let hyphen = hy.is_some();
            if let Some(h) = hy {
                x += h.pre_kern;
                glyphs.push((x, h.clone()));
                x += h.w;
            }
            let pre_w = x;
            let nsp = spaces.len();
            // the last line leaves troff through the ordinary end-of-
            // paragraph path, without protrusion
            let lp = if last || self.greedy { 0 } else { glyphs.first().map_or(0, |(_, g)| permille(g.w, left_protrusion_permille(g.class))) };
            let mut width = pre_w;
            let mut added = vec![0; nsp];
            let mut extra = tlen - (pre_w - rp) + lp;
            // stretched to the measure, or shrunk to it (K-P only; a last
            // line is set at its natural width unless it has to shrink)
            let justified = nsp > 0 && !self.ragged && !self.rag && ((!last && extra > 0) || (!self.greedy && !self.troff && extra < 0));
            let mut expand = 0;
            if justified && !self.greedy && !self.troff {
                // glyphs and spaces share the adjustment by their room
                let gw: i32 = glyphs.iter().map(|(_, g)| g.w).sum();
                let sw: i32 = spaces.iter().map(|s| s.1).sum();
                let room_s = if extra > 0 { sw / STRETCH_DIV } else { sw / SHRINK_DIV };
                let room_g = expand_room(gw);
                if gw > 0 && room_g > 0 {
                    let part = (i64::from(extra) * i64::from(room_g) / i64::from((room_s + room_g).max(1))) as i32;
                    expand = ((i64::from(part) * 100_000 / i64::from(gw)) as i32).clamp(-MAX_EXPAND, MAX_EXPAND);
                }
            }
            if expand != 0 {
                // every glyph's advance scaled: shift the ones after it
                let mut cum: i64 = 0;
                for g in glyphs.iter_mut() {
                    g.0 += (cum * i64::from(expand) / 100_000) as i32;
                    cum += i64::from(g.1.w);
                }
                let total = (cum * i64::from(expand) / 100_000) as i32;
                // the spaces move with the glyphs before them
                for k in 0..space_x.len() {
                    let before: i64 = glyphs[..spaces[k].0].iter().map(|(_, g)| i64::from(g.w)).sum();
                    space_x[k] += (before * i64::from(expand) / 100_000) as i32;
                }
                extra -= total;
            }
            if justified {
                {
                    let add = self.distribute(nsp, extra);
                    added.clone_from(&add);
                    // shift glyphs after each space
                    let mut shift = 0;
                    let mut sp = 0;
                    for (gi, g) in glyphs.iter_mut().enumerate() {
                        while sp < spaces.len() && spaces[sp].0 == gi {
                            shift += add[sp];
                            sp += 1;
                        }
                        g.0 += shift;
                    }
                    width = pre_w + extra;
                }
                if expand != 0 {
                    // the glyphs took their part of `extra`
                    width = tlen + rp + lp;
                }
            }
            let mut acc = 0;
            let mut dspaces = Vec::with_capacity(nsp);
            for k in 0..nsp {
                dspaces.push((space_x[k] + acc, spaces[k].1 + added[k], spaces[k].1));
                acc += added[k];
            }
            let ink = glyphs.iter().map(|(_, g)| g.w).sum();
            let dbg = LineDebug {
                spaces: dspaces,
                hyphen,
                hy_run: 0,
                lp,
                rp: if last { 0 } else { rp },
                measure: tlen,
                ink,
                justified,
                expand,
                space_at: spaces.iter().map(|s| s.0).collect(),
                edge_hyphen: edge,
                weak_hyphen: weak,
            };
            lines.push(Line { x0: indent - lp, glyphs, width, marks, actual: None, dbg: Some(Box::new(dbg)), expand });
            prev_i = j;
            from_item = if last { it.len() } else { bps[j - 1].p + 1 };
            if !last && !bps[j - 1].space && matches!(it.get(from_item), Some(Item::Kern(_))) {
                from_item += 1;
            }
        }
        let _ = prev_i;
        (lines, start + it.len())
    }

    /// troff's distribute_space()/space_node::spread_space(): returns the
    /// extra width per space, in line order
    fn distribute(&mut self, nsp: usize, desired: i32) -> Vec<i32> {
        let mut add = vec![0; nsp];
        let mut n = nsp as i32;
        let mut d = desired;
        // troff keeps the line in reverse order; not reversing means the
        // rightmost space is visited first
        let order: Vec<usize> = if self.reverse { (0..nsp).collect() } else { (0..nsp).rev().collect() };
        for k in order {
            if n == 1 {
                add[k] = d;
                d = 0;
            } else {
                let e = d / n;
                d -= e;
                add[k] = e;
            }
            n -= 1;
        }
        self.reverse = !self.reverse;
        add
    }
}

#[cfg(test)]
mod joint_tests {
    use super::is_joint;

    #[test]
    fn joints() {
        let lex: std::collections::HashSet<String> = ["ski", "fahren", "arbeit", "zeit", "sonnen", "schein"].iter().map(|s| s.to_string()).collect();
        let w = |s: &str| s.chars().collect::<Vec<_>>();
        assert!(is_joint(&w("skifahren"), 3, &lex));
        assert!(!is_joint(&w("skifahren"), 6, &lex), "inside a part");
        assert!(is_joint(&w("arbeitszeit"), 7, &lex), "joining s");
        assert!(is_joint(&w("sonnenschein"), 6, &lex));
        assert!(!is_joint(&w("sonnenschein"), 3, &lex));
    }
}
