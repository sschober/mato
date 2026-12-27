//! paragraph building and Knuth-Plass line breaking: TeX's demerits, font
//! expansion, optical margins (a hyphen or a comma hangs into the margin)
use std::rc::Rc;
use crate::font::{scale, Font};
use super::hyph::Hyphenator;

/// what the protrusion tables key on: the glyph's ASCII code, or one of a
/// few named special characters
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Class {
    None,
    Ascii(char),
    EmDash,
    EnDash,
    /// quotation marks
    Single,
    Double,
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
    /// the link this glyph belongs to
    pub link: Option<Rc<Link>>,
    /// a hyphen at a point inside a compound's part, where the compound
    /// has a joint to break at instead ("Skifah-ren" for "Ski-fahren")
    pub weak: bool,
    /// struck through
    pub strike: bool,
    /// a typed ASCII character: such glyphs next to each other go into
    /// the PDF as one string, the others each at its own place
    pub simple: bool,
    /// what few glyphs have
    pub rare: Option<Rc<Rare>>,
}

/// what few glyphs have, kept apart: there is a `PGlyph` for every letter of
/// a document, twice
#[derive(Debug, Clone, Default)]
pub struct Rare {
    /// the text it stands for, where the font does not say: a glyph from
    /// another font than the document's
    pub text: Option<Rc<str>>,
    /// the places with a name that are here
    pub places: Vec<String>,
    /// it stands for a formula, or a piece of one (its own glyph is not
    /// drawn): `text` is its LaTeX
    pub math: Option<Rc<super::math::Setting>>,
}

impl PGlyph {
    /// what few glyphs have, to be changed
    pub fn rare_mut(&mut self) -> &mut Rare {
        Rc::make_mut(self.rare.get_or_insert_with(Rc::default))
    }

    /// standing for `text`
    #[must_use]
    pub fn with_text(mut self, text: &str) -> PGlyph {
        self.rare_mut().text = Some(text.into());
        self
    }

    pub fn math(&self) -> Option<&Rc<super::math::Setting>> {
        self.rare.as_ref()?.math.as_ref()
    }

    pub fn places(&self) -> &[String] {
        self.rare.as_ref().map_or(&[], |r| &r.places)
    }
}

/// where a link leads
#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    Url(String),
    /// a heading's name in the document
    Anchor(String),
}

#[derive(Debug, Clone)]
pub enum Item {
    G(PGlyph),
    Kern(i32),
    Space(i32),
    /// a word space of this width at which no line ends and which is never
    /// stretched
    Tie(i32),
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
            Item::Kern(k) | Item::Tie(k) => *k,
            Item::Space(w) => *w,
            Item::Disc(_) | Item::Mark(_) => 0,
        }
    }
}

/// soft hyphen: an explicit hyphenation point (`\%`); a word
/// containing one is hyphenated only there
pub const SHY: char = '\u{ad}';
/// zero width non-joiner: separates glyphs that must not be kerned
/// against each other (quotes and what they enclose)
pub const NOKERN: char = '\u{200c}';

/// a character of input text
#[derive(Debug, Clone, PartialEq)]
pub enum InChar {
    /// as typed: `'` is an apostrophe
    Char(char),
    /// exactly this character, as the escapes name it
    Exact(char),
    /// a figure in its old style form
    OldStyle(char),
    /// a glyph by its name in the font (`a.sc`)
    Glyph(String),
}

/// a color as 16 bit RGB
pub type Rgb = (u16, u16, u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Style {
    pub font: usize,
    pub size: i32,
}

/// the fonts of a document, each loaded on first use: a diary entry
/// rarely needs bold italic or the code face
pub struct Fonts {
    names: Vec<String>,
    /// the document's, then those that characters missing in them came
    /// from
    cells: Vec<std::cell::OnceCell<std::sync::Arc<Font>>>,
}

/// how many fonts a document takes missing characters from
const FALLBACKS: usize = 40;

impl Fonts {
    /// checks that every font file exists; loads nothing yet
    pub fn new(names: &[String]) -> Result<Fonts, String> {
        for n in names {
            Font::locate(n)?;
        }
        Ok(Fonts { names: names.to_vec(), cells: (0..names.len() + FALLBACKS).map(|_| std::cell::OnceCell::new()).collect() })
    }

    pub fn get(&self, i: usize) -> &Font {
        self.cells[i].get_or_init(|| Font::shared(&self.names[i]).unwrap_or_else(|e| panic!("{e}")))
    }

    pub fn glyph(&self, st: Style, c: &InChar) -> Option<PGlyph> {
        let f = self.get(st.font);
        let (idx, class) = match c {
            InChar::Char(ch) => (f.text_glyph(*ch)?, if ch.is_ascii() { Class::Ascii(*ch) } else { Class::None }),
            InChar::Exact(ch) => {
                let class = match ch {
                    '\u{2014}' => Class::EmDash,
                    '\u{2013}' => Class::EnDash,
                    '\u{2018}' => Class::Single,
                    '\u{2019}' => Class::Single,
                    '\u{201C}' => Class::Double,
                    '\u{201D}' => Class::Double,
                    _ => Class::None,
                };
                (f.glyph(*ch)?, class)
            }
            // a font without old style figures sets its own
            InChar::OldStyle(ch) => (f.oldstyle(*ch).or_else(|| f.glyph(*ch))?, Class::None),
            InChar::Glyph(n) => match f.named(n) {
                Some(g) => (g, Class::None),
                // small caps `X.sc` the font lacks (often the capitals): the
                // plain letter, which is what small caps show for capitals
                None => {
                    let mut base = n.strip_suffix(".sc")?.chars();
                    let (Some(ch), None) = (base.next(), base.next()) else { return None };
                    return self.glyph(st, &InChar::Char(ch));
                }
            },
        };
        let simple = matches!(c, InChar::Char(ch) if ch.is_ascii_graphic() && *ch != '"');
        Some(PGlyph { class, simple, ..self.indexed(st, idx) })
    }

    /// a glyph by its index in the font
    pub fn indexed(&self, st: Style, glyph: usize) -> PGlyph {
        PGlyph {
            font: st.font,
            size: st.size,
            glyph,
            w: scale(i32::from(self.get(st.font).glyphs[glyph].width), st.size),
            class: Class::None,
            rise: 0,
            pre_kern: 0,
            track: 0,
            kern: 0,
            color: None,
            link: None,
            weak: false,
            strike: false,
            simple: false,
            rare: None,
        }
    }

    /// the index of a font of the system
    pub fn adopt(&self, font: &std::sync::Arc<Font>) -> Option<usize> {
        (self.names.len()..self.cells.len()).find(|&i| std::sync::Arc::ptr_eq(self.cells[i].get_or_init(|| font.clone()), font))
    }

    /// what the style's font does not have, from another font
    pub fn fallback(&self, st: Style, text: &str) -> Option<PGlyph> {
        let (font, glyph) = crate::fallback::find(self.get(st.font), text)?;
        let at = self.adopt(&font)?;
        Some(self.indexed(Style { font: at, size: st.size }, glyph).with_text(text))
    }

    /// the kern between two glyphs next to each other
    fn kern(&self, a: &PGlyph, b: &PGlyph) -> i32 {
        if a.font != b.font || a.size != b.size {
            return 0;
        }
        let f = self.get(a.font);
        let kern = f.kern(a.glyph, b.glyph);
        // (small caps are not kerned yet)
        if kern == 0 || [a, b].iter().any(|g| f.names.get(g.glyph).ends_with(".sc")) {
            return 0;
        }
        scale(kern, b.size)
    }

    /// the text a glyph stands for
    pub fn text_of<'a>(&'a self, g: &'a PGlyph) -> &'a str {
        g.rare.as_ref().and_then(|r| r.text.as_deref()).unwrap_or_else(|| self.get(g.font).texts.get(g.glyph))
    }

    fn hyphen(&self, st: Style) -> Option<PGlyph> {
        self.glyph(st, &InChar::Exact('-')).or_else(|| self.glyph(st, &InChar::Exact('\u{2010}')))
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
    /// the color and link of each letter of `word`, and whether it is
    /// struck through
    word_color: Vec<(Option<Rgb>, Option<Rc<Link>>, bool)>,
    /// color of the text pushed now (links)
    pub color: Option<Rgb>,
    /// the link of the text pushed now
    pub link: Option<Rc<Link>>,
    /// the text pushed now is struck through
    pub strike: bool,
    /// named places in `word`, each at a letter
    places: Vec<(usize, String)>,
    /// ... and those for the next letter
    pub next_places: Vec<String>,
    /// explicit hyphenation points of the current word (char indices)
    explicit: Vec<usize>,
    /// words known to be words (lower case): the document's and a word
    /// list's, for finding a compound's joints
    pub lexicon: Option<&'a std::collections::HashSet<String>>,
    pub warnings: Vec<String>,
    /// extra space between the letters of a word (a heading's letter
    /// spacing)
    pub tracking: i32,
    /// word space in twelfths of the font's space width (letter spaced
    /// headings double it so the words stay apart)
    pub word_space: i32,
    /// minimum letters before the first / after the last hyphenation
    /// point
    pub hyph_min: (usize, usize),
    /// the words so far, if they are to be kept
    pub known: Option<&'a KnownWords>,
}

/// what is known of the words of a document, as most come more than once: the
/// hyphenation points, and which are weak, by `ParaBuilder::hyph_min`, and the
/// words as set, by their style too
#[derive(Default)]
pub struct KnownWords {
    points: std::cell::RefCell<crate::font::FnvMap<(usize, usize), PointsOf>>,
    set: std::cell::RefCell<crate::font::FnvMap<HowSet, WordsOf>>,
    /// where a paragraph's items are put together, for the next one
    room: std::cell::Cell<Vec<Item>>,
}

/// a style and `ParaBuilder::hyph_min`
type HowSet = (Style, (usize, usize));
type WordsOf = crate::font::FnvMap<String, Rc<[Item]>>;

type PointsOf = crate::font::FnvMap<String, Rc<[(usize, bool)]>>;

impl KnownWords {
    /// for another text: its words decide which points are weak
    pub fn clear(&self) {
        self.points.borrow_mut().clear();
        self.set.borrow_mut().clear();
    }

    fn points(&self, min: (usize, usize), word: &str, find: impl FnOnce() -> Vec<(usize, bool)>) -> Rc<[(usize, bool)]> {
        let mut known = self.points.borrow_mut();
        let known = known.entry(min).or_default();
        if let Some(points) = known.get(word) {
            return points.clone();
        }
        let points: Rc<[(usize, bool)]> = find().into();
        known.insert(word.to_string(), points.clone());
        points
    }
}

fn add_places(g: &mut PGlyph, more: Vec<String>) {
    if !more.is_empty() {
        g.rare_mut().places.extend(more);
    }
}

fn is_letter(c: &InChar) -> bool {
    matches!(c, InChar::Char(ch) if ch.is_alphabetic())
}

/// the character, unless it is a glyph by name
fn plain_char(c: &InChar) -> Option<char> {
    match c {
        InChar::Char(c) | InChar::Exact(c) | InChar::OldStyle(c) => Some(*c),
        InChar::Glyph(_) => None,
    }
}

fn breaks_after(c: &InChar) -> bool {
    match c {
        InChar::Char('-' | '\u{2014}') => true,
        InChar::Exact(c) => matches!(c, '\u{2014}' | '-'),
        _ => false,
    }
}

impl<'a> ParaBuilder<'a> {
    pub fn new(fonts: &'a Fonts, hyph: Option<&'a Hyphenator>) -> Self {
        ParaBuilder { fonts, hyph, items: Vec::new(), word: Vec::new(), word_color: Vec::new(), color: None, link: None, strike: false, places: Vec::new(), next_places: Vec::new(), explicit: Vec::new(), lexicon: None, warnings: Vec::new(), tracking: 0, word_space: 12, hyph_min: (2, 2), known: None }
    }

    /// keeps what is known of the words
    pub fn knowing(mut self, known: &'a KnownWords) -> Self {
        self.known = Some(known);
        self.items = known.room.take();
        self
    }

    pub fn push_char(&mut self, c: InChar, st: Style) {
        if c == InChar::Char(SHY) {
            self.explicit.push(self.word.len());
            return;
        }
        self.places.extend(self.next_places.drain(..).map(|p| (self.word.len(), p)));
        self.word.push((c, st));
        self.word_color.push((self.color, self.link.clone(), self.strike));
    }

    /// a place with a name at the last letter; false: there is none
    pub fn place(&mut self, name: &str) -> bool {
        if let Some(at) = self.word.len().checked_sub(1) {
            self.places.push((at, name.to_string()));
            return true;
        }
        let Some(Item::G(g)) = self.items.last_mut() else { return false };
        add_places(g, vec![name.to_string()]);
        true
    }

    pub fn push_space(&mut self, st: Style) {
        self.flush_word();
        if self.items.is_empty() || matches!(self.items.last(), Some(Item::Space(_))) {
            return;
        }
        // letter spacing follows every letter, the last one too: the word
        // space comes on top of it
        if self.tracking != 0 && matches!(self.items.last(), Some(Item::G(_))) {
            self.items.push(Item::Kern(self.tracking));
        }
        self.items.push(Item::Space(self.fonts.space_width(st) * self.word_space / 12));
    }

    /// a space of this width between the words of code
    pub fn push_tie(&mut self, w: i32) {
        self.flush_word();
        self.items.push(Item::Tie(w));
    }

    /// append ready-made items to the current word's end (no break
    /// opportunity in between)
    pub fn push_items(&mut self, items: Vec<Item>) {
        self.flush_word();
        self.items.extend(items);
    }

    /// the pieces of a formula: a line may end between them
    pub fn push_formula(&mut self, pieces: Vec<super::math::Piece>, st: Style, tex: &str) {
        self.flush_word();
        let mut places = std::mem::take(&mut self.next_places);
        let n = pieces.len();
        for (i, p) in pieces.into_iter().enumerate() {
            let mut g = self.fonts.indexed(st, 0);
            g.w = p.set.w;
            // (the first piece has the text of all)
            let mut g = g.with_text(if i == 0 { tex } else { "" });
            (g.color, g.link, g.strike) = (self.color, self.link.clone(), self.strike);
            g.rare_mut().math = Some(Rc::new(p.set));
            add_places(&mut g, std::mem::take(&mut places));
            self.items.push(Item::G(g));
            if i + 1 < n {
                self.items.push(Item::Disc(None));
                self.items.push(Item::Kern(p.space));
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.word.is_empty()
    }

    pub fn finish(mut self) -> (Vec<Item>, Vec<String>) {
        self.flush_word();
        while matches!(self.items.last(), Some(Item::Space(_))) {
            self.items.pop();
        }
        // no letter came after them
        let left = std::mem::take(&mut self.next_places);
        if let Some(Item::G(g)) = self.items.iter_mut().rfind(|i| matches!(i, Item::G(_))) {
            add_places(g, left);
        }
        let Some(known) = self.known else { return (self.items, self.warnings) };
        // (they stay until the document is set: no more memory than they need)
        let items: Vec<Item> = self.items.drain(..).collect();
        known.room.set(self.items);
        (items, self.warnings)
    }

    /// hyphenation points of the current word, as char indices. Parts
    /// separated by break-after characters (`-`, em dash) are hyphenated
    /// on their own.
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
        let apostrophe = |c: &InChar| h.elides && matches!(plain_char(c), Some('\'' | '\u{2019}'));
        if !w[a..=b].iter().all(|(c, _)| is_letter(c) || apostrophe(c)) {
            return Vec::new();
        }
        let core: String = w[a..=b]
            .iter()
            .map(|(c, _)| if apostrophe(c) { '\'' } else if let InChar::Char(ch) = c { *ch } else { ' ' })
            .collect();
        // no hyphens in a word with a capital inside ("NASA", "OpenAir")
        if core.split('\'').any(|w| w.chars().skip(1).any(char::is_uppercase)) {
            return Vec::new();
        }
        let at = |points: &[(usize, bool)]| points.iter().map(|&(k, weak)| (from + a + k, weak)).collect();
        match self.known {
            Some(known) => at(&known.points(self.hyph_min, &core, || self.word_points(h, &core))),
            None => at(&self.word_points(h, &core)),
        }
    }

    /// a word's hyphenation points, and which of them are weak
    fn word_points(&self, h: &Hyphenator, core: &str) -> Vec<(usize, bool)> {
        let (l, r) = self.hyph_min;
        let mut points = h.hyphenate_min(core, l, r);
        if h.elides {
            // (none beside an apostrophe, nor one letter from it)
            let c: Vec<char> = core.chars().collect();
            points.retain(|&k| !c[k.saturating_sub(2)..(k + 2).min(c.len())].contains(&'\''));
        }
        // a compound's joints: a point with a known word on either side;
        // where there is one, the others are weak
        let joints: Vec<bool> = match self.lexicon {
            Some(lex) => {
                let lower: Vec<char> = core.to_lowercase().chars().collect();
                points.iter().map(|&k| is_joint(&lower, k, lex)).collect()
            }
            None => vec![false; points.len()],
        };
        let any = joints.iter().any(|&j| j);
        points.into_iter().zip(joints).map(|(k, j)| (k, any && !j)).collect()
    }

    /// hyphenation points that fall inside a common ligature are lost:
    /// the ligature wins
    fn drop_points_inside_ligatures(&self, points: &mut [bool]) {
        let mut i = 0;
        while i < self.word.len() {
            let n = self.ligature(&self.word, i, None).map_or(1, |(_, n)| n);
            points[i + 1..i + n].fill(false);
            i += n;
        }
    }

    /// the ligature at `i` of the word: its glyph and how many letters it
    /// takes. The common ones (fi) whatever the hyphenation points; with
    /// `points` also the font's others (Alegreya's Th), but not across a
    /// point: a compound's joint keeps its letters. The longest first
    /// (Minion's f_f_i before f_f), none across a change of style.
    fn ligature(&self, word: &[(InChar, Style)], i: usize, points: Option<&[bool]>) -> Option<(usize, usize)> {
        let st = word[i].1;
        let fits = |l: &crate::font::Ligature| {
            let n = l.letters.len();
            i + n <= word.len() && l.letters.iter().zip(&word[i..i + n]).all(|(l, (c, s))| *c == InChar::Char(*l) && *s == st)
        };
        let ligatures = &self.fonts.get(st.font).ligatures;
        let found = ligatures.iter().find(|l| l.common && fits(l)).or_else(|| {
            let points = points?;
            ligatures.iter().find(|l| fits(l) && !points[i + 1..i + l.letters.len()].contains(&true))
        })?;
        Some((found.glyph, found.letters.len()))
    }

    /// an emoji made of several characters at the start of `word`, and how
    /// many they are
    fn emoji(&self, word: &[(InChar, Style)]) -> Option<(PGlyph, usize)> {
        // (looked at for every letter: most are no emoji)
        let next = plain_char(&word.get(1)?.0)?;
        if u32::from(next) < 0x200D || word[1].1 != word[0].1 {
            return None;
        }
        let chars: Vec<char> = word.iter().take(40).map_while(|(c, _)| plain_char(c)).collect();
        let n = crate::fallback::emoji_len(&chars);
        (n > 1).then_some(())?;
        Some((self.fonts.fallback(word[0].1, &chars[..n].iter().collect::<String>())?, n))
    }

    /// the word's text and style, if it is a plain one: how that is set
    /// depends on nothing else
    fn plain_word(&self) -> Option<(String, Style, Option<Rgb>)> {
        let st = self.word.first()?.1;
        let of_all = self.word_color.first()?.0;
        let plain = self.tracking == 0
            && self.explicit.is_empty()
            && self.places.is_empty()
            && self.word_color.iter().all(|(color, link, strike)| *color == of_all && link.is_none() && !strike);
        if !plain {
            return None;
        }
        // (a figure in its old style form is another glyph)
        let plain = |(c, s): &(InChar, Style)| if let InChar::Char(c) = c { (*s == st).then_some(*c) } else { None };
        let text = self.word.iter().map(plain).collect::<Option<String>>()?;
        Some((text, st, of_all))
    }

    /// sets the word, or takes it as it was set before
    fn flush_word(&mut self) {
        let Some((known, (text, st, color))) = self.known.and_then(|k| Some((k, self.plain_word()?))) else { return self.set_word() };
        let key = (st, self.hyph_min);
        if let Some(items) = known.set.borrow().get(&key).and_then(|words| words.get(&text)) {
            let from = self.items.len();
            self.items.extend_from_slice(items);
            self.paint(from, color);
            self.word.clear();
            self.word_color.clear();
            return;
        }
        let (from, warned) = (self.items.len(), self.warnings.len());
        // (kept without a color)
        self.word_color.iter_mut().for_each(|c| c.0 = None);
        self.set_word();
        if self.warnings.len() == warned {
            known.set.borrow_mut().entry(key).or_default().insert(text, self.items[from..].into());
        }
        self.paint(from, color);
    }

    fn paint(&mut self, from: usize, color: Option<Rgb>) {
        if color.is_none() {
            return;
        }
        for i in &mut self.items[from..] {
            if let Item::G(g) | Item::Disc(Some(g)) = i {
                g.color = color;
            }
        }
    }

    fn set_word(&mut self) {
        let mut weak_at = Vec::new();
        if self.word.is_empty() {
            return;
        }
        // a break after `-` and the em dash only where the word may be
        // hyphenated at all, not in words with explicit \% points
        let auto_hyph = self.explicit.is_empty() && self.hyph.is_some();
        // an address breaks after its slashes and points, without a hyphen
        let address = self.explicit.is_empty()
            && self.word_color[0].1.is_some()
            && self.word.windows(3).take(8).any(|w| w.iter().map(|c| &c.0).eq([':', '/', '/'].map(InChar::Char).iter()));
        let list: Vec<usize> = if address {
            Vec::new()
        } else if self.explicit.is_empty() {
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
        let mut word = std::mem::take(&mut self.word);
        let mut colors = std::mem::take(&mut self.word_color);
        let mut places = std::mem::take(&mut self.places);
        let mut prev: Option<PGlyph> = None;
        let mut i = 0;
        while i < word.len() {
            let (c, st) = &word[i];
            if i > 0 && points[i] {
                let hy_style = word[i - 1].1;
                let hy = self.fonts.hyphen(hy_style).map(|mut h| {
                    (h.color, h.link, h.strike) = colors[i - 1].clone();
                    h.weak = weak_at.contains(&i);
                    if let Some(p) = &prev {
                        h.pre_kern = self.fonts.kern(p, &h);
                    }
                    h
                });
                self.items.push(Item::Disc(hy));
                // (kerning goes on across a hyphenation point)
            }
            if *c == InChar::Char(NOKERN) {
                prev = None;
                i += 1;
                continue;
            }
            // `\~`: a word space without a break
            if *c == InChar::Char('\u{a0}') {
                self.items.push(Item::Tie(self.fonts.space_width(*st)));
                prev = None;
                i += 1;
                continue;
            }
            // the narrow one before a French ; ! ?
            if *c == InChar::Char('\u{202f}') {
                self.items.push(Item::Tie(st.size / 6));
                prev = None;
                i += 1;
                continue;
            }
            if let (Some(a), Some(b)) = (i.checked_sub(1).and_then(|k| plain_char(&word[k].0)), plain_char(c)) {
                // (a hair of space, for a line to be justified by)
                if crate::fallback::breaks_between(a, b) {
                    self.items.push(Item::Space(st.size / 20));
                }
            }
            let mut consumed = 1;
            let emoji = self.emoji(&word[i..]).map(|(g, n)| {
                consumed = n;
                g
            });
            let mut glyph = emoji.or_else(|| self.ligature(&word, i, Some(&points)).map(|(g, n)| {
                consumed = n;
                self.fonts.indexed(*st, g)
            }));
            // a contextual form: a letter shaped for the one after it
            // (Alegreya narrows f before t, f, l and others), as HarfBuzz
            // would set it; across a hyphenation point too, as the
            // narrower f also stands before a hyphen
            if let (None, InChar::Char(ch), Some((InChar::Char(nx), nst))) = (&glyph, c, word.get(i + 1)) {
                if nst == st {
                    glyph = self.fonts.get(st.font).before(*ch, *nx).and_then(|g| {
                        let class = self.fonts.glyph(*st, c)?.class;
                        Some(PGlyph { class, ..self.fonts.indexed(*st, g) })
                    });
                }
            }
            let glyph = glyph.or_else(|| self.fonts.glyph(*st, c)).or_else(|| self.fonts.fallback(*st, plain_char(c)?.encode_utf8(&mut [0; 4])));
            match glyph {
                Some(mut g) => {
                    (g.color, g.link, g.strike) = colors[i].clone();
                    if !places.is_empty() {
                        // (all of a ligature's letters, and any before that
                        // had no glyph)
                        let (here, later) = places.into_iter().partition(|(at, _)| *at < i + consumed);
                        places = later;
                        add_places(&mut g, Vec::into_iter(here).map(|(_, p)| p).collect());
                    }
                    if self.tracking != 0 && i > 0 {
                        self.items.push(Item::Kern(self.tracking));
                        g.track = self.tracking;
                    }
                    if let Some(p) = &prev {
                        g.kern = self.fonts.kern(p, &g);
                        if g.kern != 0 {
                            self.items.push(Item::Kern(g.kern));
                        }
                    }
                    self.items.push(Item::G(g.clone()));
                    prev = Some(g);
                }
                // (they only choose or join emoji)
                None if matches!(c, InChar::Char('\u{FE0E}' | '\u{FE0F}' | '\u{200D}')) => {}
                None => {
                    self.warnings.push(match c {
                        InChar::Glyph(n) => format!("{} has no glyph {n}", self.fonts.get(st.font).name),
                        InChar::Char(ch) | InChar::Exact(ch) | InChar::OldStyle(ch) => {
                            let why = if crate::fallback::settable(*ch) { "no other font either" } else { "mato cannot set it from another font" };
                            format!("{} has no {ch} (U+{:04X}), {why}: left out", self.fonts.get(st.font).name, *ch as u32)
                        }
                    });
                }
            }
            i += consumed;
            if address && i < word.len() && matches!(c, InChar::Char('/' | '.' | '-' | '_' | '?' | '&' | '=' | '#')) && !matches!(word[i].0, InChar::Char('/')) {
                self.items.push(Item::Disc(None));
                continue;
            }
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
            // HarfBuzz does. A kern right after a break point is dropped
            // when the line breaks there.
        }
        // (their memory is for the next word)
        word.clear();
        colors.clear();
        (self.word, self.word_color) = (word, colors);
    }
}

// ---- protrusion tables: how far a character hangs into the margin ----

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
        Class::EmDash => 150,
        Class::EnDash => 200,
        Class::Single => 400,
        Class::Double => 300,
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
        Class::Single | Class::Double => 300,
        _ => 0,
    }
}

fn permille(w: i32, p: i32) -> i32 {
    // rounded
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
    /// the word spaces: the glyph each comes before (at the end of the
    /// line: the number of glyphs) and how many there are. They are for the
    /// PDF's text; where the glyphs stand does not depend on them.
    pub spaces: Vec<(usize, usize)>,
    /// the element of the document's structure it belongs to (see
    /// `structure::Element`), 0 for none
    pub tag: usize,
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

/// all that the search for a paragraph's breaks depends on
#[derive(PartialEq)]
struct Search {
    /// for each breakpoint and the end of the paragraph: width, spaces and
    /// their width up to there, a line's penalty for ending there, and
    /// whether that is with a hyphen
    ends: Vec<(i32, i64, i32, i64, bool)>,
    /// width, spaces and their width before a line that starts at the
    /// beginning or after a breakpoint
    begins: Vec<(i32, i64, i32)>,
    measure: Measure,
    rag: bool,
    line_penalty: i64,
}

/// the breaks found so far, for a text that is set more than once until its
/// page numbers are right: most paragraphs stay the same
#[derive(Default)]
pub struct KnownBreaks(std::cell::RefCell<crate::font::FnvMap<(usize, i32), Vec<(Search, Rc<[usize]>)>>>);

impl KnownBreaks {
    fn key(search: &Search) -> (usize, i32) {
        (search.ends.len(), search.ends.last().map_or(0, |e| e.0))
    }

    fn get(&self, search: &Search) -> Option<Rc<[usize]>> {
        self.0.borrow().get(&Self::key(search))?.iter().find(|(s, _)| s == search).map(|(_, chosen)| chosen.clone())
    }

    fn keep(&self, search: Search, chosen: Rc<[usize]>) {
        self.0.borrow_mut().entry(Self::key(&search)).or_default().push((search, chosen));
    }
}

/// a paragraph whose breaks are found before its turn, with others at once
pub struct Ahead {
    bps: Vec<Bp>,
    measure: Measure,
    rag: bool,
    trailing: i32,
    chosen: Rc<[usize]>,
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
        Class::EmDash | Class::EnDash | Class::Single | Class::Double => false,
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
    /// alternates the end from which a line's spare space is handed out
    reverse: bool,
    pub line_penalty: i64,
    /// first-fit breaking instead of Knuth-Plass, without protrusion
    /// (footnotes, margin notes)
    greedy: bool,
    /// no space distribution (flush left/right text such as margin notes)
    ragged: bool,
    /// width of the space after a paragraph's last word; counts against
    /// the last line
    pub trailing: i32,
    /// K-P for flush left text (`PageStyle::ragged`): lines are not
    /// stretched or shrunk, a line costs by how much it falls short of
    /// the measure, hyphens cost more (see `rag_cost`)
    pub rag: bool,
    /// beside a picture: so many of a paragraph's first lines are so much
    /// shorter, and begin so much further right
    pub beside: (usize, i32, i32),
    /// the breaks so far, if they are to be kept
    known: Option<Rc<KnownBreaks>>,
}

impl Default for Breaker {
    fn default() -> Self {
        Breaker { reverse: false, line_penalty: 10, greedy: false, ragged: false, trailing: 0, rag: false, beside: (0, 0, 0), known: None }
    }
}

/// what `Breaker::look_ahead` has to know of a paragraph
pub struct Paragraph<'a> {
    pub items: &'a [Item],
    pub line_length: i32,
    pub indent: i32,
    pub first: (usize, i32),
    pub trailing: i32,
    pub rag: bool,
}

/// the measure of a paragraph's lines: the first `narrow` ones (beside a
/// drop cap) `first`, the others `rest`, each (width, indent)
#[derive(Clone, Copy, PartialEq)]
struct Measure {
    narrow: usize,
    first: (i32, i32),
    rest: (i32, i32),
    /// see `Breaker::beside`
    beside: (usize, i32, i32),
}

impl Measure {
    /// line `k` (from 0)
    fn of(&self, k: usize) -> (i32, i32) {
        let (w, indent) = if k < self.narrow { self.first } else { self.rest };
        let (n, less, right) = self.beside;
        if k < n { (w - less, indent + right) } else { (w, indent) }
    }

    /// the line from which on all are alike
    fn alike(&self) -> usize {
        self.narrow.max(self.beside.0)
    }
}

/// a hyphen costs this penalty (squared into the demerits): more than
/// TeX's 50, which first tries every paragraph without hyphens
const HYPHEN_PENALTY: i64 = 150;
/// TeX's (plain.tex): two hyphenated lines in a row and a hyphen in the last line
/// but one these demerits, and lines of fitness classes further than one
/// apart these
const DOUBLE_HYPHEN_DEMERITS: i64 = 10_000;
const FINAL_HYPHEN_DEMERITS: i64 = 5_000;
const ADJ_DEMERITS: i64 = 10_000;
/// a paragraph of 2+ lines ending in a single word shorter than a sixth
/// of the measure: looks like a gap before the next paragraph. Over the
/// diary 20000 takes a third of them away (3.0% to 2.0%) for 0.4% more
/// lines beyond 1.25x; 50000 halves them, but loosens lines beyond 1.6x.
const SHORT_LAST_DEMERITS: i64 = 20_000;
/// how far a word space may stretch and shrink, in parts of its natural
/// width, as Computer Modern's: 1/2 and 1/3. (Until 0.17.0 it was 1/5 for the
/// second, and a paragraph had fewer ways to be broken: over a novel four
/// times as many lines beyond 1.5x and half as many hyphens again.)
const STRETCH_DIV: i32 = 2;
const SHRINK_DIV: i32 = 3;
/// font expansion (pdfTeX's, microtype's): a line's glyphs may be set up to
/// this much wider or narrower, in 1/100000 (2%)
const MAX_EXPAND: i32 = 2000;
/// flush left text: a hyphen's penalty (squared), about a line 17% short;
/// without a measure to fill there is less reason to break a word
const RAG_HYPHEN_PENALTY: i64 = 300;

fn expand_room(glyphs: i32) -> i32 {
    (i64::from(glyphs.max(0)) * i64::from(MAX_EXPAND) / 100_000) as i32
}

/// the badness of a line whose spaces are three times as wide as they should
/// be, and of the worst one
const BAD: f64 = 10_000.0;
const WORST: f64 = 40_000.0;
/// what a word too long for its line costs: more than two of the worst lines
const OVERFULL: i64 = 4_000_000_000;

/// how far a line is too long, in parts of 10000 of the measure; limited,
/// so that the sums of its squares stay far below `INF`
fn overfull(nat: i32, tlen: i32) -> i64 {
    if tlen > 0 { (i64::from(nat - tlen) * 10_000 / i64::from(tlen)).min(10_000_000) } else { 10_000 }
}

fn twice(tlen: i32) -> i32 {
    if tlen > 0 { tlen.saturating_mul(2) } else { i32::MAX }
}

impl Search {
    /// a line's demerits without penalties, and its fitness class; None
    /// when it cannot be set (its spaces would shrink beyond their limit).
    /// `nat` natural width, `nsp` spaces of natural width `stw`, `tlen` the
    /// measure; the last line is set at its natural width unless it has to
    /// shrink. Overfull lines without spaces cost as before (a word too
    /// long for the measure has to go somewhere).
    fn line_cost(&self, nat: i32, nsp: i64, stw: i32, tlen: i32, last: bool) -> Option<(i64, usize)> {
        if self.rag {
            return self.rag_cost(nat, nsp, tlen, last);
        }
        // the glyphs can give a little too (font expansion)
        let ex = expand_room(nat - stw);
        let pen = self.line_penalty;
        // TeX's, which takes all lines as equally bad from 10000 on; in a
        // narrow column it matters how large the holes are
        let badness = |r: f64| -> i64 {
            let b = 100.0 * r.abs().powi(3);
            (if b < BAD { b } else { (BAD + 1000.0 * (r.abs() - 4.64)).clamp(BAD, WORST) }) as i64
        };
        let short = tlen - nat;
        if nsp == 0 || stw == 0 {
            if nat > tlen {
                let f = overfull(nat, tlen);
                return Some((f * f + pen * pen + OVERFULL, 2));
            }
            if last {
                return Some((pen * pen, 2));
            }
            // nothing to stretch, unless it fits exactly: the hole is at the end
            let b = if short == 0 { 0 } else { (BAD + (WORST - BAD) * f64::from(short) / f64::from(tlen)) as i64 };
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
                let f = overfull(nat, tlen);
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

    /// a dynamic program over all breakpoints: those at which the lines end
    /// (from 1; one more than there are for the end of the paragraph)
    fn run(&self) -> Vec<usize> {
        let m = self.measure;
        if m.beside.0 == 0 {
            // (compiled for itself: nearly every paragraph is like this)
            self.breaks(m.narrow, |k| if k < m.narrow { m.first.0 } else { m.rest.0 })
        } else {
            self.breaks(m.alike(), |k| m.of(k).0)
        }
    }

    /// ... with lines of the width `of(k)`, all alike from `narrow` on
    #[inline(always)]
    fn breaks(&self, narrow: usize, of: impl Fn(usize) -> i32) -> Vec<usize> {
        let m = self.measure;
        let n = self.ends.len() - 1;
        // the widest measure, for the cut-off of the search
        let tlen = m.rest.0.max(m.first.0);
        let too_long = twice(tlen);
        let kn = narrow + 1;
        const INF: i64 = i64::MAX / 4;
        // per breakpoint and fitness class of the line ending there (0
        // very loose, 1 loose, 2 decent, 3 tight): the least demerits,
        // and where the line starts with which class before it
        // ... and also per number of lines set so far, up to `m.narrow`
        // (the narrow lines' count matters, beyond it all lines are alike)
        // (`kn` of them in a row for each breakpoint)
        let mut best = vec![[INF; 4]; kn * (n + 2)];
        let mut prev = vec![[(usize::MAX, 0usize, 0u8); 4]; kn * (n + 2)];
        best[0][2] = 0;
        // where the line after a breakpoint starts, None unless a line can
        // end there: looked up for every pair of breakpoints
        let mut starts: Vec<Option<(i32, i64, i32)>> = Vec::with_capacity(n + 2);
        let mut widths: Vec<i32> = Vec::with_capacity(n + 2);
        starts.push(Some(self.begins[0]));
        widths.push(0);
        let hyphen_at = |j: usize| j >= 1 && self.ends[j - 1].4;
        for j in 1..=n + 1 {
            // from the nearest start back; on a tie the earliest start
            // wins, as it did when the loop ran forward (hence `<=`)
            let (end_w, end_s, end_sp, penalty, hyphen) = self.ends[j - 1];
            let after_hyphen = if hyphen {
                DOUBLE_HYPHEN_DEMERITS
            } else if j == n + 1 {
                FINAL_HYPHEN_DEMERITS
            } else {
                0
            };
            for i in (0..j).rev() {
                let nat = end_w - widths[i];
                if nat > too_long && i + 1 < j {
                    break;
                }
                let Some((_, s0, sp0)) = starts[i] else { continue };
                let (nsp, stw) = (end_s - s0, end_sp - sp0);
                if nsp < 0 || nat <= 0 {
                    continue;
                }
                // with spaces in it a line has to fit, squeezed as far as
                // it may be; one that is an eighth of the measure from that
                // ends the search as well (the margin as above)
                if nsp > 0 && stw > 0 && nat > tlen {
                    let least = if self.rag { nat } else { nat - stw / SHRINK_DIV - expand_room(nat - stw) };
                    if least > tlen {
                        if least - tlen > tlen / 8 {
                            break;
                        }
                        continue;
                    }
                }
                let extra = if after_hyphen > 0 && hyphen_at(i) { penalty + after_hyphen } else { penalty };
                for k0 in 0..kn {
                    let from = best[i * kn + k0];
                    if from.iter().all(|&b| b >= INF) {
                        continue;
                    }
                    let Some((cost, class)) = self.line_cost(nat, nsp, stw, of(k0), j == n + 1) else { continue };
                    let short_last = if j == n + 1 && i > 0 && nsp == 0 && nat < of(k0) / 6 { SHORT_LAST_DEMERITS } else { 0 };
                    let k1 = (k0 + 1).min(narrow);
                    let to = j * kn + k1;
                    for (c0, &before) in from.iter().enumerate() {
                        if before >= INF {
                            continue;
                        }
                        // a very loose line next to a tight one, or the like
                        let adj = if (c0 as i32 - class as i32).abs() > 1 { ADJ_DEMERITS } else { 0 };
                        let d = before + cost + extra + adj + short_last;
                        if d <= best[to][class] {
                            best[to][class] = d;
                            prev[to][class] = (i, k0, c0 as u8);
                        }
                    }
                }
            }
            if j <= n {
                let start = self.begins[j];
                let reached = best[j * kn..(j + 1) * kn].iter().any(|r| r.iter().any(|&b| b < INF));
                widths.push(start.0);
                starts.push(reached.then_some(start));
            }
        }
        // traceback, from the cheapest class of the last line
        let mut chosen = Vec::new();
        let (mut k, mut c) = (0..kn).flat_map(|k| (0..4).map(move |c| (k, c))).min_by_key(|&(k, c)| best[(n + 1) * kn + k][c]).unwrap_or((0, 2));
        let mut cur = n + 1;
        while cur > 0 && cur != usize::MAX {
            let (i, k0, c0) = prev[cur * kn + k][c];
            cur = i;
            k = k0;
            c = usize::from(c0);
            if cur > 0 && cur != usize::MAX {
                chosen.push(cur);
            }
        }
        chosen.reverse();
        chosen.push(n + 1);
        chosen
    }
}

impl Breaker {
    /// one that looks its breaks up in `known` first
    pub fn keeping(known: Option<Rc<KnownBreaks>>) -> Self {
        Breaker { known, ..Breaker::default() }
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
        let m = Measure { narrow, first: (line_length - first_indent, first_indent), rest: (line_length - indent, indent), beside: if self.greedy { (0, 0, 0) } else { self.beside } };
        let out = self.set(items, m);
        Self::numbered(out)
    }

    /// the lines, which know how many hyphens there are in a row
    fn numbered(mut out: Vec<Line>) -> Vec<Line> {
        let mut run = 0u8;
        for d in out.iter_mut().filter_map(|l| l.dbg.as_mut()) {
            run = if d.hyphen { run.saturating_add(1) } else { 0 };
            d.hy_run = run;
        }
        out
    }

    /// the same with what was found `ahead`, if that is for lines like these
    pub fn break_ahead(&mut self, items: &[Item], line_length: i32, indent: i32, first: (usize, i32), ahead: Option<Ahead>) -> Vec<Line> {
        let m = Measure { narrow: first.0, first: (line_length - first.1, first.1), rest: (line_length - indent, indent), beside: self.beside };
        match ahead.filter(|a| !self.greedy && a.measure == m && a.rag == self.rag && a.trailing == self.trailing) {
            Some(a) => Self::numbered(self.emit(items, &a.bps, &a.chosen, m)),
            None => self.break_paragraph(items, line_length, indent, first),
        }
    }

    /// finds the breaks of paragraphs on several cores. Each: its items, and
    /// what `break_paragraph` and the breaker have for it (`trailing`, `rag`).
    pub fn look_ahead<'i>(&self, paragraphs: impl Iterator<Item = Option<Paragraph<'i>>>, cores: usize) -> Vec<Option<Ahead>> {
        let mut of = Breaker::keeping(None);
        let mut found: Vec<Option<(Vec<Bp>, Search, i32, Option<Rc<[usize]>>)>> = paragraphs
            .map(|p| {
                let p = p?;
                (of.rag, of.trailing) = (p.rag, p.trailing);
                let m = Measure { narrow: p.first.0, first: (p.line_length - p.first.1, p.first.1), rest: (p.line_length - p.indent, p.indent), beside: (0, 0, 0) };
                let (bps, search) = of.points(p.items, m);
                let search = search.err()?;
                let chosen = self.known.as_ref().and_then(|k| k.get(&search));
                Some((bps, search, p.trailing, chosen))
            })
            .collect();
        let open: Vec<&Search> = found.iter().flatten().filter(|f| f.3.is_none()).map(|f| &f.1).collect();
        // (each core takes the next one, as they are not of one length)
        let next = std::sync::atomic::AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            loop {
                let from = next.fetch_add(8, std::sync::atomic::Ordering::Relaxed);
                let Some(some) = open.get(from..open.len().min(from + 8)).filter(|s| !s.is_empty()) else { return done };
                done.extend(some.iter().enumerate().map(|(i, s)| (from + i, s.run())));
            }
        };
        let mut done: Vec<(usize, Vec<usize>)> = std::thread::scope(|s| {
            let others: Vec<_> = (1..cores).map(|_| s.spawn(work)).collect();
            let mut done = work();
            for o in others {
                done.extend(o.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
            }
            done
        });
        done.sort_unstable_by_key(|d| d.0);
        let mut done = done.into_iter().map(|d| Rc::<[usize]>::from(d.1));
        found
            .iter_mut()
            .map(|f| {
                let (bps, search, trailing, chosen) = f.take()?;
                let (measure, rag) = (search.measure, search.rag);
                let chosen = match chosen {
                    Some(c) => c,
                    None => {
                        let c = done.next()?;
                        if let Some(k) = &self.known {
                            k.keep(search, c.clone());
                        }
                        c
                    }
                };
                Some(Ahead { bps, measure, rag, trailing, chosen })
            })
            .collect()
    }

    /// first fit: fill each line as far as it goes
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

    /// finds the breaks, a dynamic program over all of them, and sets the
    /// lines
    fn set(&mut self, it: &[Item], m: Measure) -> Vec<Line> {
        let (bps, search) = self.points(it, m);
        let chosen = match (search, &self.known) {
            (Ok(chosen), _) => chosen.into(),
            (Err(search), None) => search.run().into(),
            (Err(search), Some(known)) => known.get(&search).unwrap_or_else(|| {
                let chosen: Rc<[usize]> = search.run().into();
                known.keep(search, chosen.clone());
                chosen
            }),
        };
        self.emit(it, &bps, &chosen, m)
    }

    /// where a paragraph's lines may end, and where they do (first fit) or how
    /// to find that
    fn points(&self, it: &[Item], m: Measure) -> (Vec<Bp>, Result<Vec<usize>, Search>) {
        // the widest measure, for the cut-off of the search; greedy
        // breaking has no narrow lines
        let tlen = m.rest.0.max(m.first.0);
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
        // (never set, only counted)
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
        // a line twice as long as the measure: no line starting further
        // back can fit either (they only get longer; the margin covers
        // negative kerns and protrusion), so the search for j's best start
        // stops there and a paragraph costs n times its words per line,
        // not n squared. That holds for a line without spaces too, which
        // may be overfull (a long word with hyphenation points): at twice
        // the measure it costs over 2e8, more than breaking it at a point
        // in between; the nearest start, j - 1, is always tried, so every
        // breakpoint can still be reached.
        let too_long = twice(tlen);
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
            return (bps, Ok(chosen));
        }
        let begin = |i: usize| {
            let (w, s, sp) = start_of(i);
            (w, s as i64, sp)
        };
        // TeX's penalties: a hyphen here, two in a row and one ending the
        // last line but one in `Search::run`
        let penalty = |b: &Bp| {
            if b.space {
                return 0;
            }
            let hp = if self.rag { RAG_HYPHEN_PENALTY } else { HYPHEN_PENALTY };
            hp * hp + if b.edge { EDGE_HYPHEN_DEMERITS } else { 0 } + if b.weak { WEAK_HYPHEN_DEMERITS } else { 0 }
        };
        let end = |b: &Bp| {
            let hw = b.hy.as_ref().map_or(0, |g| g.w + g.pre_kern);
            (w[b.p] + hw - b.rp, s[b.p] as i64, sp[b.p], penalty(b), !b.space)
        };
        let search = Search {
            ends: bps.iter().map(end).chain([(total_w, total_s as i64, sp[it.len()], 0, false)]).collect(),
            begins: (0..=n).map(begin).collect(),
            measure: m,
            rag: self.rag,
            line_penalty: self.line_penalty,
        };
        (bps, Err(search))
    }

    /// set the lines ending at the `chosen` breakpoints (1-based; n+1 = end)
    fn emit(&mut self, it: &[Item], bps: &[Bp], chosen: &[usize], m: Measure) -> Vec<Line> {
        let n = bps.len();
        let mut lines = Vec::new();
        let mut from_item = 0usize;
        for &j in chosen {
            let (tlen, indent) = m.of(lines.len());
            let last = j == n + 1;
            let to_item = if last { it.len() } else { bps[j - 1].p };
            let of_line = &it[from_item..to_item];
            // (one more for a hyphen)
            let mut glyphs = Vec::with_capacity(of_line.iter().filter(|i| matches!(i, Item::G(_))).count() + 1);
            let mut spaces = Vec::new();
            let mut space_x = Vec::new();
            let mut words: Vec<(usize, usize)> = Vec::new();
            let mut marks = Vec::new();
            let mut x = 0;
            for item in of_line {
                match item {
                    Item::G(g) => {
                        glyphs.push((x, g.clone()));
                        x += g.w;
                    }
                    Item::Kern(k) => x += k,
                    Item::Tie(k) => {
                        words.push((glyphs.len(), 1));
                        x += k;
                    }
                    Item::Space(sw) => {
                        spaces.push((glyphs.len(), *sw));
                        // (a line may end after a dash: that is no space)
                        if glyphs.last().is_none_or(|(_, g): &(i32, PGlyph)| *sw > g.size / 20) {
                            words.push((glyphs.len(), 1));
                        }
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
            // the last line is set without protrusion
            let lp = if last || self.greedy { 0 } else { glyphs.first().map_or(0, |(_, g)| permille(g.w, left_protrusion_permille(g.class))) };
            let mut width = pre_w;
            let mut added = vec![0; nsp];
            let mut extra = tlen - (pre_w - rp) + lp;
            // stretched to the measure, or shrunk to it (K-P only; a last
            // line is set at its natural width unless it has to shrink)
            let justified = nsp > 0 && !self.ragged && !self.rag && ((!last && extra > 0) || (!self.greedy && extra < 0));
            let mut expand = 0;
            if justified && !self.greedy {
                // the glyphs give what they can, the spaces the rest: two
                // percent of a letter is not seen, a wide space is
                let gw: i32 = glyphs.iter().map(|(_, g)| g.w).sum();
                if gw > 0 {
                    expand = (i64::from(extra) * 100_000 / i64::from(gw)).clamp(i64::from(-MAX_EXPAND), i64::from(MAX_EXPAND)) as i32;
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
            if !last && !hyphen && bps[j - 1].space {
                words.push((glyphs.len(), 1));
            }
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
            lines.push(Line { x0: indent - lp, glyphs, width, marks, actual: None, spaces: words, tag: 0, dbg: Some(Box::new(dbg)), expand });
            from_item = if last { it.len() } else { bps[j - 1].p + 1 };
            if !last && !bps[j - 1].space && matches!(it.get(from_item), Some(Item::Kern(_))) {
                from_item += 1;
            }
        }
        lines
    }

    /// a line's spare width handed out to its spaces, in line order
    fn distribute(&mut self, nsp: usize, desired: i32) -> Vec<i32> {
        let mut add = vec![0; nsp];
        let mut n = nsp as i32;
        let mut d = desired;
        // from the right, then from the left, and so on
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
mod tests {
    use super::{breaks_after, InChar, Measure, Search};
    use super::is_joint;

    /// a word far wider than the measure takes a line of its own; the text
    /// around it is broken as ever
    #[test]
    fn very_wide_gaps_are_not_all_the_same() {
        let b = Search { ends: Vec::new(), begins: Vec::new(), measure: Measure { narrow: 0, first: (0, 0), rest: (0, 0), beside: (0, 0, 0) }, rag: false, line_penalty: 10 };
        let cost = |short: i32| b.line_cost(100_000 - short, 1, 2_000, 100_000, false).unwrap().0;
        assert!(cost(20_000) < cost(40_000) && cost(40_000) < cost(60_000));
        // a word alone, with the hole behind it
        let alone = |nat: i32| b.line_cost(nat, 0, 0, 100_000, false).unwrap().0;
        assert!(alone(90_000) < alone(30_000));
        // still better than a word that sticks out
        assert!(2 * alone(10_000) < alone(100_001));
    }

    #[test]
    fn lines_break_after_typed_dashes() {
        assert!(breaks_after(&InChar::Char('\u{2014}')) && breaks_after(&InChar::Exact('\u{2014}')));
        assert!(!breaks_after(&InChar::Char('\u{2013}')));
    }

    #[test]
    fn a_very_long_word() {
        use super::*;
        let g = PGlyph { font: 0, size: 10_000, glyph: 0, w: 5_000, class: Class::None, rise: 0, pre_kern: 0, track: 0, kern: 0, color: None, link: None, weak: false, strike: false, simple: true, rare: None };
        let mut items = Vec::new();
        for letters in [2, 5_000, 2, 2, 2, 2, 2, 2, 2, 2] {
            items.extend((0..letters).map(|_| Item::G(g.clone())));
            items.push(Item::Space(3_000));
        }
        items.pop();
        let lines = Breaker::default().break_paragraph(&items, 50_000, 0, (0, 0));
        let counts: Vec<usize> = lines.iter().map(|l| l.glyphs.len()).collect();
        assert_eq!((counts[0], counts[1]), (2, 5_000));
        assert!(counts[2..].iter().all(|&n| n <= 8), "{counts:?}");
    }

    #[test]
    fn known_breaks_are_those_found_anew() {
        use super::*;
        let g = PGlyph { font: 0, size: 10_000, glyph: 0, w: 5_000, class: Class::None, rise: 0, pre_kern: 0, track: 0, kern: 0, color: None, link: None, weak: false, strike: false, simple: true, rare: None };
        let text = |lengths: &[usize]| {
            let mut items = Vec::new();
            for n in lengths {
                items.extend((0..*n).map(|_| Item::G(g.clone())));
                items.push(Item::Space(3_000));
            }
            items.pop();
            items
        };
        let known = Rc::new(KnownBreaks::default());
        // the second and third are as long as the first, and have as many words
        for lengths in [[2, 5, 3, 7, 2, 4, 6, 1], [7, 1, 6, 2, 5, 4, 2, 3], [1, 6, 4, 2, 7, 3, 5, 2]] {
            for (width, first) in [(60_000, (0, 0)), (90_000, (0, 0)), (60_000, (2, 15_000))] {
                let items = text(&lengths);
                let ends = |b: &mut Breaker| b.break_paragraph(&items, width, 0, first).iter().map(|l| l.glyphs.len()).collect::<Vec<_>>();
                let anew = ends(&mut Breaker::default());
                for _ in 0..2 {
                    assert_eq!(ends(&mut Breaker::keeping(Some(known.clone()))), anew);
                }
            }
        }
    }

    #[test]
    fn breaks_found_ahead_are_the_same() {
        use super::*;
        let g = PGlyph { font: 0, size: 10_000, glyph: 0, w: 5_000, class: Class::None, rise: 0, pre_kern: 0, track: 0, kern: 0, color: None, link: None, weak: false, strike: false, simple: true, rare: None };
        let texts: Vec<Vec<Item>> = (0..50usize)
            .map(|n| (0..20 + n).flat_map(|w| (0..1 + (w * 7 + n * 3) % 9).map(|_| Item::G(g.clone())).chain([Item::Space(3_000)])).collect())
            .collect();
        let of = |lines: Vec<Line>| lines.iter().map(|l| (l.x0, l.width, l.glyphs.len())).collect::<Vec<_>>();
        for known in [None, Some(Rc::new(KnownBreaks::default()))] {
            let mut b = Breaker::keeping(known);
            let paragraphs = texts.iter().enumerate().map(|(n, items)| (n % 7 != 0).then_some(Paragraph { items, line_length: 90_000, indent: 0, first: (1, 5_000), trailing: 0, rag: n % 5 == 0 }));
            let ahead = b.look_ahead(paragraphs, 3);
            assert_eq!(ahead.len(), texts.len());
            for (n, (items, found)) in texts.iter().zip(ahead).enumerate() {
                assert_eq!(found.is_some(), n % 7 != 0);
                // (what was found for another width is not taken)
                b.rag = n % 5 == 0;
                let width = if n % 11 == 0 { 70_000 } else { 90_000 };
                let anew = of(Breaker { rag: b.rag, ..Breaker::default() }.break_paragraph(items, width, 0, (1, 5_000)));
                assert_eq!(of(b.break_ahead(items, width, 0, (1, 5_000), found)), anew);
            }
        }
    }

    #[test]
    fn only_plain_words_are_known_again() {
        use super::*;
        let fonts = Fonts::new(&[]).unwrap();
        let word = |chars: &[InChar], change: fn(&mut ParaBuilder)| {
            let mut b = ParaBuilder::new(&fonts, None);
            change(&mut b);
            for c in chars {
                b.push_char(c.clone(), Style { font: 0, size: 10_000 });
            }
            b.plain_word().map(|w| w.0)
        };
        let typed = [InChar::Char('1'), InChar::Char('8')];
        assert_eq!(word(&typed, |_| ()).as_deref(), Some("18"));
        // another glyph for the same figure, a point to hyphenate at, two colors,
        // letter spacing, a place with a name
        assert_eq!(word(&[InChar::Char('1'), InChar::OldStyle('8')], |_| ()), None);
        assert_eq!(word(&[InChar::Char('1'), InChar::Char(SHY), InChar::Char('8')], |_| ()), None);
        // (a color of the whole word is put on it, see `paint`)
        assert_eq!(word(&typed, |b| b.color = Some((1, 2, 3))).as_deref(), Some("18"));
        assert_eq!(
            word(&typed, |b| {
                b.push_char(InChar::Char('5'), Style { font: 0, size: 10_000 });
                b.color = Some((1, 2, 3));
            }),
            None
        );
        assert_eq!(word(&typed, |b| b.strike = true), None);
        assert_eq!(word(&typed, |b| b.tracking = 5), None);
        assert_eq!(word(&typed, |b| b.next_places.push("here".into())), None);
    }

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
