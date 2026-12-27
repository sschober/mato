//! Formulas in their place: what `crate::math` has read, set by the rules of
//! TeX (appendix G of the TeXbook) with the measures an OpenType font for
//! mathematics brings along in its MATH table.
use ttf_parser::math::{Constants, GlyphConstruction, MathValue};
use ttf_parser::GlyphId;

use super::para::{Fonts, InChar, PGlyph, Rgb, Style};
use crate::fallback::MathFont;
use crate::math::{form, has_limits, is_brace, negated, Align, Alphabet, Kind, Look, Node, Shape, Table};

/// a formula or a part of one: its size around the point on the baseline
/// where it starts, and what is in it
#[derive(Debug, Clone, Default)]
pub struct Setting {
    pub w: i32,
    /// above the baseline, and below
    pub h: i32,
    pub d: i32,
    /// at their x; `rise` is their y, as everywhere down from the baseline
    pub glyphs: Vec<(i32, PGlyph)>,
    /// x, y of the upper edge, width, height
    pub rules: Vec<([i32; 4], Option<Rgb>)>,
    /// lines from a point to another, and how thick
    pub strokes: Vec<([i32; 4], i32, Option<Rgb>)>,
    /// the baselines of the rows, if it is a table
    pub rows: Vec<i32>,
}

impl Setting {
    /// `other` with its point at (x, y); y goes down
    fn put(&mut self, other: Setting, x: i32, y: i32) {
        self.h = self.h.max(other.h - y);
        self.d = self.d.max(other.d + y);
        self.glyphs.extend(other.glyphs.into_iter().map(|(gx, mut g)| {
            g.rise += y;
            (gx + x, g)
        }));
        self.rules.extend(other.rules.into_iter().map(|([rx, ry, w, h], c)| ([rx + x, ry + y, w, h], c)));
        self.strokes.extend(other.strokes.into_iter().map(|([ax, ay, bx, by], w, c)| ([ax + x, ay + y, bx + x, by + y], w, c)));
        self.rows.extend(other.rows.into_iter().map(|r| r + y));
    }

    fn append(&mut self, other: Setting) {
        let (x, w) = (self.w, other.w);
        self.put(other, x, 0);
        self.w += w;
    }

    fn rule(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.rules.push(([x, y, w, h], None));
        self.h = self.h.max(-y);
        self.d = self.d.max(y + h);
    }

    /// moved down by `y`
    fn lowered(self, y: i32) -> Setting {
        let w = self.w;
        let mut out = Setting { w, h: i32::MIN / 2, d: i32::MIN / 2, ..Setting::default() };
        out.put(self, 0, y);
        out
    }

    /// what has no color of its own gets this one
    fn paint(&mut self, c: Rgb) {
        self.glyphs.iter_mut().for_each(|(_, g)| g.color = g.color.or(Some(c)));
        self.rules.iter_mut().for_each(|(_, own)| *own = own.or(Some(c)));
        self.strokes.iter_mut().for_each(|(.., own)| *own = own.or(Some(c)));
    }

    /// nothing, as wide as this
    fn space(w: i32) -> Setting {
        Setting { w, ..Setting::default() }
    }
}

/// a piece of a formula in a line: the line may end after it
pub struct Piece {
    pub set: Setting,
    /// before the next piece, when the line goes on
    pub space: i32,
}

/// TeX's styles: 0 displayed, 1 in text, 2 script, 3 script of a script;
/// `cramped`: exponents are lower, under a line or a root
#[derive(Clone, Copy)]
struct Level {
    n: u8,
    cramped: bool,
}

impl Level {
    fn script(self) -> Level {
        Level { n: (self.n + 1).clamp(2, 3), ..self }
    }
    fn cramped(self) -> Level {
        Level { cramped: true, ..self }
    }
    fn part(self) -> Level {
        Level { n: (self.n + 1).min(3), ..self }
    }
}

/// a part and what its neighbours need to know
struct Atom {
    set: Setting,
    kind: Kind,
    /// how far a letter leans over its width
    lean: i32,
    /// where an accent stands, if it is a single glyph
    accent: Option<i32>,
    /// a single letter: what hangs on it goes by the font's measures alone
    single: bool,
    big: bool,
}

pub struct Setter<'a> {
    fonts: &'a Fonts,
    /// the index of the font for mathematics in `fonts`
    font: usize,
    face: ttf_parser::Face<'static>,
    c: Constants<'static>,
    upm: i64,
    /// the size of its letters in text
    size: i32,
    /// the text around: for `\text`
    text: Style,
    /// ... and its italic, bold and code
    looks: [Style; 3],
    /// how wide the line is, for `multline`; 0: as wide as it needs
    pub room: i32,
    pub warnings: Vec<String>,
}

impl<'a> Setter<'a> {
    /// None: the font has no measures for formulas
    pub fn new(fonts: &'a Fonts, math: &MathFont, text: Style, looks: [Style; 3]) -> Option<Setter<'a>> {
        let face = ttf_parser::Face::parse(math.data, math.index).ok()?;
        let c = face.tables().math?.constants?;
        let font = fonts.adopt(&math.font)?;
        let upm = i64::from(face.units_per_em()).max(1);
        let mut s = Setter { fonts, font, face, c, upm, size: text.size, text, looks, room: 0, warnings: Vec::new() };
        // its small letters as high as the text's, within reason
        let own = s.face.glyph_index('x').and_then(|g| s.face.glyph_bounding_box(g)).map_or(0, |b| s.units(i32::from(b.y_max), text.size));
        let x = fonts.glyph(text, &InChar::Char('x')).map_or(0, |g| i32::from(fonts.get(g.font).glyphs[g.glyph].height) * text.size / 1000);
        if own > 0 && x > 0 {
            let k = (f64::from(x) / f64::from(own)).clamp(0.85, 1.12);
            s.size = (f64::from(text.size) * k).round() as i32;
        }
        Some(s)
    }

    /// everything smaller by this many percent
    pub fn shrink(&mut self, percent: i32) {
        self.size = self.size * percent / 100;
        for st in self.looks.iter_mut().chain([&mut self.text]) {
            st.size = st.size * percent / 100;
        }
    }

    fn units(&self, v: i32, size: i32) -> i32 {
        (i64::from(v) * i64::from(size) / self.upm) as i32
    }

    fn percent(&self, l: Level) -> i32 {
        match l.n {
            0 | 1 => 100,
            2 => i32::from(self.c.script_percent_scale_down()).clamp(40, 100),
            _ => i32::from(self.c.script_script_percent_scale_down()).clamp(30, 100),
        }
    }

    fn px(&self, l: Level) -> i32 {
        self.size * self.percent(l) / 100
    }

    fn measure(&self, v: MathValue, l: Level) -> i32 {
        self.units(v.value.into(), self.px(l))
    }

    /// `measure` for one style
    fn measures(&self, l: Level) -> impl Fn(MathValue) -> i32 + use<> {
        let (size, upm) = (i64::from(self.px(l)), self.upm);
        move |v| (i64::from(v.value) * size / upm) as i32
    }

    fn axis(&self, l: Level) -> i32 {
        self.measure(self.c.axis_height(), l)
    }

    /// a glyph of the font for mathematics, standing for `text`
    fn glyph(&self, id: GlyphId, text: char, size: i32) -> Setting {
        let g = self.fonts.indexed(Style { font: self.font, size }, usize::from(id.0)).with_text(text.encode_utf8(&mut [0; 4]));
        let b = self.face.glyph_bounding_box(id);
        let v = |f: fn(&ttf_parser::Rect) -> i16| b.as_ref().map_or(0, |b| self.units(f(b).into(), size));
        Setting { w: g.w, h: v(|b| b.y_max), d: -v(|b| b.y_min), glyphs: vec![(0, g)], ..Setting::default() }
    }

    /// a letter of the text's font
    fn letter(&mut self, c: char, l: Level) -> Setting {
        self.letter_in(self.text, c, l)
    }

    fn letter_in(&mut self, st: Style, c: char, l: Level) -> Setting {
        let st = Style { font: st.font, size: st.size * self.percent(l) / 100 };
        let Some(g) = self.fonts.glyph(st, &InChar::Char(c)).or_else(|| self.fonts.fallback(st, c.encode_utf8(&mut [0; 4]))) else {
            self.warnings.push(format!("no font has '{c}', left out of a formula"));
            return Setting::default();
        };
        let m = self.fonts.get(g.font).glyphs[g.glyph];
        let v = |v: i16| i32::from(v) * g.size / 1000;
        Setting { w: g.w, h: v(m.height), d: v(m.depth), glyphs: vec![(0, g)], ..Setting::default() }
    }

    fn words(&mut self, s: &str, look: Look, l: Level) -> Setting {
        let st = match look { Look::Plain => self.text, Look::Italic => self.looks[0], Look::Bold => self.looks[1], Look::Code => self.looks[2] };
        let mut out = Setting::default();
        for c in s.chars() {
            if c.is_whitespace() || c == '~' {
                out.w += self.fonts.space_width(st) * self.percent(l) / 100;
            } else {
                let g = self.letter_in(st, c, l);
                out.append(g);
            }
        }
        out
    }

    fn sign(&mut self, c: char, a: Alphabet, kind: Kind, l: Level) -> Atom {
        let shown = [form(c, a), c].into_iter().find_map(|c| self.face.glyph_index(c));
        let Some(id) = shown else {
            return Atom { set: self.letter(c, l), kind, lean: 0, accent: None, single: true, big: false };
        };
        let size = self.px(l);
        let info = self.face.tables().math.and_then(|m| m.glyph_info);
        let lean = info.and_then(|i| i.italic_corrections?.get(id)).map_or(0, |v| self.units(v.value.into(), size));
        let accent = info.and_then(|i| i.top_accent_attachments?.get(id)).map(|v| self.units(v.value.into(), size));
        Atom { set: self.glyph(id, c, size), kind, lean, accent, single: true, big: false }
    }

    fn construction(&self, id: GlyphId, vertical: bool) -> Option<GlyphConstruction<'static>> {
        let v = self.face.tables().math?.variants?;
        if vertical { v.vertical_constructions } else { v.horizontal_constructions }.get(id)
    }

    /// the glyph at least `need` high (or wide), from its larger forms or
    /// put together from parts; the largest there is when none is
    fn grown(&self, c: char, need: i32, vertical: bool, size: i32) -> (Setting, i32) {
        let Some(id) = self.face.glyph_index(c) else { return (Setting::default(), 0) };
        let plain = self.glyph(id, c, size);
        let extent = |s: &Setting| if vertical { s.h + s.d } else { s.w };
        if extent(&plain) >= need && vertical {
            return (plain, 0);
        }
        let Some(k) = self.construction(id, vertical) else { return (plain, 0) };
        let info = self.face.tables().math.and_then(|m| m.glyph_info);
        let one = |g: GlyphId| (self.glyph(g, c, size), info.and_then(|i| i.italic_corrections?.get(g)).map_or(0, |v| self.units(v.value.into(), size)));
        if let Some(v) = k.variants.into_iter().find(|v| self.units(v.advance_measurement.into(), size) >= need) {
            return one(v.variant_glyph);
        }
        let last = k.variants.into_iter().last().map_or((plain, 0), |v| one(v.variant_glyph));
        let Some(a) = k.assembly else { return last };
        let least = self.face.tables().math.and_then(|m| m.variants).map_or(0, |v| i32::from(v.min_connector_overlap));
        let parts: Vec<_> = a.parts.into_iter().collect();
        let target = (i64::from(need) * self.upm / i64::from(size.max(1))) as i32;
        let sum = |extenders: bool| parts.iter().filter(|p| p.part_flags.extender() == extenders).map(|p| i32::from(p.full_advance)).sum::<i32>();
        let count = |extenders: bool| parts.iter().filter(|p| p.part_flags.extender() == extenders).count() as i32;
        let gain = sum(true) - count(true) * least;
        let fixed = sum(false) - (count(false) - 1) * least;
        let times = if gain > 0 { (target - fixed + gain - 1).div_euclid(gain).clamp(0, 400) } else { 1 };
        let row: Vec<_> = parts.iter().flat_map(|p| std::iter::repeat_n(p, if p.part_flags.extender() { times as usize } else { 1 })).collect();
        if row.is_empty() {
            return last;
        }
        // too long now: the joints overlap more, all alike
        let joints = row.len() as i32 - 1;
        let over = (fixed + times * gain - target).max(0);
        let overlap = |i: usize| {
            let most = i32::from(row[i - 1].end_connector_length).min(row[i].start_connector_length.into()).max(least);
            (least + over / joints.max(1)).min(most)
        };
        let mut out = Setting::default();
        let mut at = 0;
        for (i, p) in row.iter().enumerate() {
            if i > 0 {
                at -= overlap(i);
            }
            let g = self.glyph(p.glyph_id, c, size);
            let b = self.face.glyph_bounding_box(p.glyph_id);
            if vertical {
                let low = b.map_or(0, |b| i32::from(b.y_min));
                out.w = out.w.max(g.w);
                out.put(g, 0, -self.units(at - low, size));
            } else {
                let left = b.map_or(0, |b| i32::from(b.x_min));
                out.put(g, self.units(at - left, size), 0);
            }
            at += i32::from(p.full_advance);
        }
        if vertical {
            (out.d, out.h) = (0, self.units(at, size));
        } else {
            out.w = self.units(at, size);
        }
        (out, 0)
    }

    /// an arrow at least `need` long. Two in one the font has in one length
    /// only: they are put together from the two.
    fn long_arrow(&self, c: char, need: i32, size: i32) -> Setting {
        let (plain, _) = self.grown(c, need, false, size);
        let (over, under) = match c {
            '⇌' => ('⇀', '↽'),
            '⇄' => ('→', '←'),
            _ => return plain,
        };
        if plain.w >= need {
            return plain;
        }
        let [(a, _), (b, _)] = [over, under].map(|c| self.grown(c, need, false, size));
        if a.w < need || b.w < need {
            return plain;
        }
        // (the long halves have larger tips than those of the short sign)
        let apart = size * 9 / 100;
        let (up, down) = ((plain.h - a.h).max(apart), (plain.d - b.d).max(apart));
        let mut out = Setting { w: a.w.max(b.w), ..Setting::default() };
        out.put(a, 0, -up);
        out.put(b, 0, down);
        out
    }

    /// a bracket at least so high, around the axis
    fn bracket(&self, c: char, need: i32, l: Level) -> Setting {
        let (b, _) = self.grown(c, need, true, self.px(l));
        self.centered(b, l)
    }

    fn centered(&self, b: Setting, l: Level) -> Setting {
        let y = (b.h - b.d) / 2 - self.axis(l);
        b.lowered(y)
    }

    /// the brackets around `inner`: TeX's nine tenths, or five points less
    fn needed(&self, inner: &[&Setting], l: Level) -> i32 {
        let axis = self.axis(l);
        let half = inner.iter().map(|s| (s.h - axis).max(s.d + axis)).max().unwrap_or(0);
        (half * 2 * 901 / 1000).max(half * 2 - self.px(l) / 2)
    }

    /// the whole formula, in one piece
    pub fn whole(&mut self, node: &Node, display: bool) -> Setting {
        self.set(node, Level { n: u8::from(!display), cramped: false })
    }

    /// the formula for a line of text, in pieces that can stand on two lines
    pub fn pieces(&mut self, node: &Node) -> Vec<Piece> {
        let mut out = vec![Piece { set: Setting::default(), space: 0 }];
        self.row(node, Level { n: 1, cramped: false }, &mut |set, space, ends| {
            let last = out.last_mut().expect("there is a first one");
            last.set.append(set);
            if ends {
                last.space = space;
                out.push(Piece { set: Setting::default(), space: 0 });
            } else {
                last.set.w += space;
            }
        });
        if out.len() > 1 && out.last().is_some_and(|p| p.set.w == 0) {
            out.pop();
        }
        out
    }

    /// a formula that is wider than `room` on several lines, broken before a
    /// relation or, if need be, before a plus; None: it has no such place
    pub fn lines(&mut self, node: &Node, room: i32) -> Option<Setting> {
        let l = Level { n: 0, cramped: false };
        let (atoms, _) = self.atoms(node, l);
        let n = atoms.len();
        // where each part starts and ends when they stand in one line
        let mut from = Vec::with_capacity(n);
        let mut end = Vec::with_capacity(n);
        // a line may start here: how bad that is
        let mut breaks: Vec<(usize, i64)> = vec![(0, 0)];
        let (mut x, mut depth) = (0, 0i64);
        // what stands behind the first relation, below which the others go
        let mut first: Option<(i32, i32)> = None;
        for (i, (space, a)) in atoms.iter().enumerate() {
            x += space;
            from.push(x);
            if first.is_some_and(|f| f.1 < 0) {
                first = first.map(|f| (f.0, x));
            }
            if a.kind == Kind::Rel && depth == 0 && first.is_none() {
                first = Some((x, -1));
            }
            if i > 0 && matches!(a.kind, Kind::Rel | Kind::Bin) {
                breaks.push((i, depth * 150 + if a.kind == Kind::Bin { 40 } else { 0 }));
            }
            depth = match a.kind { Kind::Open => depth + 1, Kind::Close => (depth - 1).max(0), _ => depth };
            x += a.set.w;
            end.push(x);
        }
        if breaks.len() < 2 {
            return None;
        }
        breaks.push((n, 0));
        let size = self.px(l);
        let (at, behind) = first.filter(|f| f.1 > 0 && f.0 <= room * 2 / 5).unwrap_or((2 * size, 4 * size));
        let indent = |i: usize| if i == 0 { 0 } else if atoms[i].1.kind == Kind::Rel { at } else { behind };
        // the best way to get to each place, and from where
        let mut best: Vec<Option<(i64, usize)>> = vec![None; breaks.len()];
        best[0] = Some((0, 0));
        for k in 1..breaks.len() {
            for j in (0..k).rev() {
                let (a, b) = (breaks[j].0, breaks[k].0);
                let w = indent(a) + end[b - 1] - from[a];
                if end[b - 1] - from[a] > room {
                    // (one further back is wider still)
                    break;
                }
                if w > room {
                    continue;
                }
                let Some((cost, _)) = best[j] else { continue };
                let empty = i64::from(room - w) * 100 / i64::from(room.max(1));
                let cost = cost + 1000 + breaks[k].1 + if b < n { empty * empty / 50 } else { 0 };
                if best[k].is_none_or(|(c, _)| cost < c) {
                    best[k] = Some((cost, j));
                }
            }
        }
        let mut k = breaks.len() - 1;
        best[k]?;
        let mut starts = Vec::new();
        while k > 0 {
            k = best[k]?.1;
            starts.push(breaks[k].0);
        }
        starts.reverse();
        let mut lines: Vec<(i32, Setting)> = Vec::with_capacity(starts.len());
        for (i, (space, a)) in atoms.into_iter().enumerate() {
            if starts.get(lines.len()) == Some(&i) {
                let x = if i == 0 { 0 } else if a.kind == Kind::Rel { at } else { behind };
                lines.push((x, a.set));
            } else {
                let line = &mut lines.last_mut().expect("the first part starts a line").1;
                line.w += space;
                line.append(a.set);
            }
        }
        let mut out = Setting::default();
        let (mut y, mut low, mut w) = (0, 0, 0);
        for (i, (x, line)) in lines.into_iter().enumerate() {
            let (h, d) = (line.h.max(size * 7 / 10), line.d.max(size * 3 / 10));
            y = if i == 0 { h } else { (y + size * 3 / 2).max(y + low + h + size * 3 / 10) };
            low = d;
            w = w.max(x + line.w);
            out.put(line, x, y);
        }
        (out.w, out.h, out.d) = (w, 0, y + low);
        let lift = (y + low) / 2 + self.axis(l);
        Some(out.lowered(-lift))
    }

    fn set(&mut self, node: &Node, l: Level) -> Setting {
        let mut out = Setting::default();
        self.row(node, l, &mut |set, space, _| {
            out.append(set);
            out.w += space;
        });
        out
    }

    /// what is in a row one after the other, with the space after each
    /// and whether a line may end there
    fn row(&mut self, node: &Node, l: Level, f: &mut dyn FnMut(Setting, i32, bool)) {
        let (atoms, rest) = self.atoms(node, l);
        if atoms.is_empty() {
            return f(Setting::space(rest), 0, false);
        }
        let mut atoms = atoms.into_iter().peekable();
        if let Some((space, _)) = atoms.peek().filter(|a| a.0 != 0) {
            f(Setting::space(*space), 0, false);
        }
        while let Some((_, a)) = atoms.next() {
            let (space, ends) = match atoms.peek() {
                Some((space, next)) => (*space, matches!(a.kind, Kind::Rel | Kind::Bin) && next.kind != Kind::Rel),
                None => (rest, false),
            };
            f(a.set, space, ends);
        }
    }

    /// the parts of a row, each with the space before it, and the space
    /// after the last
    fn atoms(&mut self, node: &Node, l: Level) -> (Vec<(i32, Atom)>, i32) {
        let nodes = match node {
            Node::Row(all) => all.as_slice(),
            one => std::slice::from_ref(one),
        };
        let mut atoms: Vec<(i32, Atom)> = Vec::with_capacity(nodes.len());
        let mut before = 0;
        let em = self.px(l);
        let mu = |v: i32| v * em / 18;
        for n in nodes {
            if let Node::Space(v) = n {
                before += mu(*v);
            } else {
                let a = self.atom(n, l);
                atoms.push((std::mem::take(&mut before), a));
            }
        }
        // a sign that joins two things is none where one is missing: −1
        use Kind::{Bin, Close, Op, Open, Ord, Punct, Rel};
        for i in 0..atoms.len() {
            let after = i.checked_sub(1).map(|i| atoms[i].1.kind);
            if atoms[i].1.kind == Bin && after.is_none_or(|k| matches!(k, Bin | Op | Rel | Open | Punct)) {
                atoms[i].1.kind = Ord;
            }
            if after == Some(Bin) && matches!(atoms[i].1.kind, Rel | Close | Punct) {
                atoms[i - 1].1.kind = Ord;
            }
        }
        if let Some((_, a)) = atoms.last_mut().filter(|a| a.1.kind == Bin) {
            a.kind = Ord;
        }
        for i in 1..atoms.len() {
            atoms[i].0 += mu(between(atoms[i - 1].1.kind, atoms[i].1.kind, l.n > 1));
        }
        (atoms, before)
    }

    fn atom(&mut self, n: &Node, l: Level) -> Atom {
        let plain = |set, kind| Atom { set, kind, lean: 0, accent: None, single: false, big: false };
        match n {
            Node::Row(all) if all.is_empty() => plain(Setting::default(), Kind::Ord),
            Node::Row(_) => plain(self.set(n, l), Kind::Ord),
            Node::Sign(c, k, a) => self.sign(*c, *a, *k, l),
            Node::Big(c, _) => {
                let size = self.px(l);
                let (g, lean) = if l.n == 0 {
                    // (fonts say too little here: at least a line high)
                    let least = self.units(self.c.display_operator_min_height().into(), size).max(size * 13 / 10);
                    self.grown(*c, least, true, size)
                } else {
                    let a = self.sign(*c, Alphabet::Upright, Kind::Op, l);
                    (a.set, a.lean)
                };
                Atom { set: self.centered(g, l), kind: Kind::Op, lean, accent: None, single: false, big: true }
            }
            Node::Name(s, _) => {
                let mut out = Setting::default();
                for c in s.chars() {
                    if c == ' ' {
                        out.w += self.px(l) / 6;
                    } else {
                        let a = self.sign(c, Alphabet::Upright, Kind::Ord, l);
                        out.append(a.set);
                    }
                }
                plain(out, Kind::Op)
            }
            Node::Text(s, look) => plain(self.words(s, *look, l), Kind::Ord),
            Node::Space(_) => plain(Setting::default(), Kind::Ord),
            Node::Scripts { base, sub, sup, limits } => self.scripts(base, sub.as_deref(), sup.as_deref(), *limits, l),
            Node::Fraction { over, under, bar, display } => {
                let l = match display { Some(true) => Level { n: 0, ..l }, Some(false) => Level { n: 1, ..l }, None => l };
                plain(self.fraction(over, under, *bar, l), Kind::Inner)
            }
            Node::Root { index, of } => plain(self.root(index.as_deref(), of, l), Kind::Ord),
            Node::Fenced { open, close, parts, middle } => {
                let sets: Vec<Setting> = parts.iter().map(|p| self.set(p, l)).collect();
                let need = self.needed(&sets.iter().collect::<Vec<_>>(), l);
                plain(self.fenced(*open, *close, sets, middle, need, l), Kind::Inner)
            }
            Node::Bracket(c, k, size) => {
                let need = self.px(l) * [120, 180, 240, 300][usize::from(size.saturating_sub(1)).min(3)] / 100;
                plain(self.bracket(*c, need, l), *k)
            }
            Node::Accent { sign, of, wide, below } => self.accent(*sign, of, *wide, *below, l),
            Node::Lined { of, below } => {
                let inner = self.set(of, if *below { l } else { l.cramped() });
                let c = self.c;
                let (gap, t, more) = if *below { (c.underbar_vertical_gap(), c.underbar_rule_thickness(), c.underbar_extra_descender()) } else { (c.overbar_vertical_gap(), c.overbar_rule_thickness(), c.overbar_extra_ascender()) };
                let [gap, t, more] = [gap, t, more].map(|v| self.measure(v, l));
                let (w, h, d) = (inner.w, inner.h, inner.d);
                let mut out = inner;
                if *below {
                    out.rule(0, d + gap, w, t);
                    out.d += more;
                } else {
                    out.rule(0, -h - gap - t, w, t);
                    out.h += more;
                }
                plain(out, Kind::Ord)
            }
            Node::Table(t) => {
                let set = self.table(t, l);
                if t.open.is_none() && t.close.is_none() {
                    return plain(set, Kind::Ord);
                }
                let need = self.needed(&[&set], l);
                plain(self.fenced(t.open, t.close, vec![set], &[], need, l), Kind::Inner)
            }
            Node::As(kind, of) => plain(self.set(of, l), *kind),
            Node::Phantom { of, seen, wide, high } => {
                let mut set = self.set(of, l);
                if !seen {
                    set = Setting { w: set.w, h: set.h, d: set.d, ..Setting::default() };
                }
                if !wide {
                    set.w = 0;
                }
                if !high {
                    (set.h, set.d) = (0, 0);
                }
                plain(set, Kind::Ord)
            }
            Node::Boxed(of) => {
                let inner = self.set(of, l);
                let (gap, t) = (self.px(l) * 3 / 10, self.measure(self.c.fraction_rule_thickness(), l));
                let (w, h, d) = (inner.w + 2 * gap, inner.h + gap, inner.d + gap);
                let mut out = Setting::default();
                out.put(inner, gap + t, 0);
                out.rule(0, -h - t, w + 2 * t, t);
                out.rule(0, d, w + 2 * t, t);
                out.rule(0, -h, t, h + d);
                out.rule(w + t, -h, t, h + d);
                out.w = w + 2 * t;
                plain(out, Kind::Ord)
            }
            Node::Cancel { of, up, down } => {
                let mut out = self.set(of, l);
                let t = self.measure(self.c.fraction_rule_thickness(), l);
                let (w, h, d) = (out.w, out.h + t, out.d + t);
                if *up {
                    out.strokes.push(([0, d, w, -h], t, None));
                }
                if *down {
                    out.strokes.push(([0, -h, w, d], t, None));
                }
                (out.h, out.d) = (h, d);
                plain(out, Kind::Ord)
            }
            Node::Arrow { sign, above, below } => {
                let small = l.script();
                let over = self.set(above, small);
                let under = below.as_ref().map(|n| self.set(n, small.cramped()));
                let size = self.px(l);
                let least = over.w.max(under.as_ref().map_or(0, |u| u.w)) + size * 6 / 10;
                let mut out = self.long_arrow(*sign, least.max(size), size);
                // (a font may have it in one length only)
                let w = out.w.max(least);
                if out.w < w {
                    let x = (w - out.w) / 2;
                    let arrow = std::mem::take(&mut out);
                    out.put(arrow, x, 0);
                }
                out.w = w;
                let (h, d, gap) = (out.h, out.d, size / 9);
                let x = (w - over.w) / 2;
                let y = -(h + gap + over.d);
                out.put(over, x, y);
                if let Some(u) = under {
                    let (x, y) = ((w - u.w) / 2, d + gap + u.h);
                    out.put(u, x, y);
                }
                plain(out, Kind::Rel)
            }
            Node::Color(c, of) => {
                // (a single sign stays what it is)
                let mut a = if let Node::Row(_) = **of { plain(self.set(of, l), Kind::Ord) } else { self.atom(of, l) };
                a.set.paint(*c);
                a
            }
            Node::Styled(n @ 0..=3, of) => plain(self.set(of, Level { n: *n, ..l }), Kind::Ord),
            Node::Styled(..) => plain(Setting::default(), Kind::Ord),
            Node::Not(of) => match &**of {
                Node::Sign(c, k, a) => {
                    if let Some(n) = negated(*c).filter(|n| self.face.glyph_index(*n).is_some()) {
                        return self.sign(n, *a, *k, l);
                    }
                    let mut s = self.sign(*c, *a, *k, l);
                    let slash = self.sign('/', Alphabet::Upright, Kind::Ord, l).set;
                    let x = (s.set.w - slash.w) / 2;
                    s.set.put(slash, x, 0);
                    s
                }
                n => self.atom(n, l),
            },
        }
    }

    fn fenced(&mut self, open: Option<char>, close: Option<char>, parts: Vec<Setting>, middle: &[char], need: i32, l: Level) -> Setting {
        // (where there is none stays a little room, as in TeX)
        let none = self.px(l) / 9;
        let mut out = open.map_or_else(|| Setting::space(none), |c| self.bracket(c, need, l));
        for (i, p) in parts.into_iter().enumerate() {
            if i > 0 {
                let thick = self.px(l) * 5 / 18;
                out.w += thick;
                out.append(self.bracket(middle[i - 1], need, l));
                out.w += thick;
            }
            out.append(p);
        }
        out.append(close.map_or_else(|| Setting::space(none), |c| self.bracket(c, need, l)));
        out
    }

    fn fraction(&mut self, over: &Node, under: &Node, bar: bool, l: Level) -> Setting {
        let top = self.set(over, l.part());
        let low = self.set(under, l.part().cramped());
        let c = self.c;
        let m = self.measures(l);
        let axis = self.axis(l);
        let shown = l.n == 0;
        let (mut up, mut down);
        let mut out = Setting::default();
        // the letters above and below do not touch the line's neighbours
        let side = self.px(l) * 12 / 100;
        let w = top.w.max(low.w);
        if bar {
            let t = m(c.fraction_rule_thickness());
            (up, down) = if shown { (m(c.fraction_numerator_display_style_shift_up()), m(c.fraction_denominator_display_style_shift_down())) } else { (m(c.fraction_numerator_shift_up()), m(c.fraction_denominator_shift_down())) };
            let (above, below) = if shown { (m(c.fraction_num_display_style_gap_min()), m(c.fraction_denom_display_style_gap_min())) } else { (m(c.fraction_numerator_gap_min()), m(c.fraction_denominator_gap_min())) };
            up = up.max(axis + t / 2 + above + top.d);
            if !shown {
                // (some fonts leave more room under the line than over it)
                down = down.min(low.h.max(self.px(l.part()) * 66 / 100) + 2 * below + t / 2 - axis);
            }
            down = down.max(low.h + below + t / 2 - axis);
            out.rule(side, -axis - t / 2, w, t);
        } else {
            (up, down) = if shown { (m(c.stack_top_display_style_shift_up()), m(c.stack_bottom_display_style_shift_down())) } else { (m(c.stack_top_shift_up()), m(c.stack_bottom_shift_down())) };
            let gap = if shown { m(c.stack_display_style_gap_min()) } else { m(c.stack_gap_min()) };
            let short = gap - (up - top.d + down - low.h);
            if short > 0 {
                up += short / 2;
                down += short - short / 2;
            }
        }
        let (tx, lx) = ((w - top.w) / 2, (w - low.w) / 2);
        out.put(top, side + tx, -up);
        out.put(low, side + lx, down);
        out.w = w + 2 * side;
        out
    }

    fn root(&mut self, index: Option<&Node>, of: &Node, l: Level) -> Setting {
        let inner = self.set(of, l.cramped());
        let c = self.c;
        let t = self.measure(c.radical_rule_thickness(), l);
        let mut gap = self.measure(if l.n == 0 { c.radical_display_style_vertical_gap() } else { c.radical_vertical_gap() }, l);
        // (a root over an x is as high as one over a b)
        let h = inner.h.max(self.px(l) / 2);
        let (sign, _) = self.grown('√', h + inner.d + gap + t, true, self.px(l));
        let spare = sign.h + sign.d - (h + inner.d + gap + t);
        if spare > 0 {
            gap += spare / 2;
        }
        let top = h + gap + t;
        let mut out = Setting::default();
        let y = sign.h - top;
        let high = sign.h + sign.d;
        if let Some(i) = index {
            let i = self.set(i, Level { n: 3, ..l });
            let raise = high * i32::from(c.radical_degree_bottom_raise_percent()) / 100;
            let bottom = y + sign.d;
            let (before, after) = (self.measure(c.radical_kern_before_degree(), l), self.measure(c.radical_kern_after_degree(), l));
            let w = i.w;
            let lift = bottom - raise - i.d;
            out.put(i, before, lift);
            out.w = (before + w + after).max(0);
        }
        let (x, sw, w) = (out.w, sign.w, inner.w);
        out.put(sign, x, y);
        out.rule(x + sw, -top, w, t);
        out.put(inner, x + sw, 0);
        out.w = x + sw + w;
        out.h += self.measure(c.radical_extra_ascender(), l);
        out
    }

    fn accent(&mut self, sign: char, of: &Node, wide: bool, below: bool, l: Level) -> Atom {
        let base = match of {
            Node::Sign(..) => self.atom(of, l),
            _ => Atom { set: self.set(of, l.cramped()), kind: Kind::Ord, lean: 0, accent: None, single: false, big: false },
        };
        let size = self.px(l);
        // (arrows below are put there like braces)
        let brace = is_brace(sign) || matches!(sign, '→' | '←' | '↔');
        let (w, h, d) = (base.set.w, base.set.h, base.set.d);
        let mut out = Atom { kind: Kind::Ord, ..base };
        if self.face.glyph_index(sign).is_none() {
            self.warnings.push(format!("the font for formulas has no '{}'", if brace { "brace" } else { "accent" }));
            return out;
        }
        let mark = if brace {
            self.grown(sign, w, false, size).0
        } else if wide {
            // the widest that is not wider
            let id = self.face.glyph_index(sign).unwrap_or_default();
            let fits = self.construction(id, false).and_then(|k| k.variants.into_iter().filter(|v| self.units(v.advance_measurement.into(), size) <= w).last());
            let long = matches!(sign, '\u{20d7}' | '\u{20d6}');
            if long { self.grown(sign, w, false, size).0 } else { self.glyph(fits.map_or(id, |v| v.variant_glyph), sign, size) }
        } else {
            self.sign(sign, Alphabet::Upright, Kind::Ord, l).set
        };
        if brace {
            let gap = size / 10;
            let x = (w - mark.w) / 2;
            let y = if below { d + gap + mark.h } else { -(h + gap + mark.d) };
            out.set.put(mark, x, y);
            // the words at the brace are limits
            out.big = is_brace(sign);
            out.accent = None;
            out.single = false;
            return out;
        }
        // where it is fixed to the letter
        let own = {
            let info = self.face.tables().math.and_then(|m| m.glyph_info);
            let id = mark.glyphs.first().map(|(_, g)| GlyphId(g.glyph as u16));
            let fixed = id.filter(|_| mark.glyphs.len() == 1).and_then(|id| info?.top_accent_attachments?.get(id)).map(|v| self.units(v.value.into(), size));
            // (its middle, wherever it is drawn)
            let b = id.and_then(|id| self.face.glyph_bounding_box(id));
            fixed.unwrap_or_else(|| if mark.glyphs.len() > 1 { mark.w / 2 } else { b.map_or(0, |b| self.units((i32::from(b.x_min) + i32::from(b.x_max)) / 2, size)) })
        };
        let at = out.accent.unwrap_or(w / 2);
        let up = h.min(self.measure(self.c.accent_base_height(), l)) - h;
        out.set.put(mark, at - own, up);
        out.set.w = w;
        out
    }

    fn scripts(&mut self, base: &Node, sub: Option<&Node>, sup: Option<&Node>, limits: Option<bool>, l: Level) -> Atom {
        let b = self.atom(base, l);
        let own = has_limits(base) && (l.n == 0 || matches!(base, Node::Accent { .. }));
        if limits.unwrap_or(own) {
            return self.limits(b, sub, sup, l);
        }
        let c = self.c;
        let m = self.measures(l);
        // f′ has its mark as high as the font has it, not smaller and
        // higher still
        let is_prime = |n: &Node| matches!(n, Node::Sign('′', ..));
        let (primes, rest): (usize, Option<Node>) = match sup {
            Some(n) if is_prime(n) => (1, None),
            Some(Node::Row(all)) => {
                let flat: Vec<Node> = all.iter().flat_map(|n| if let Node::Row(r) = n { r.clone() } else { vec![n.clone()] }).collect();
                let n = flat.iter().take_while(|n| is_prime(n)).count();
                (n, (n < flat.len()).then(|| Node::Row(flat[n..].to_vec())))
            }
            n => (0, n.cloned()),
        };
        let mut out = b.set;
        let (w, h, d) = (out.w, out.h, out.d);
        let mut x = w + if b.big { 0 } else { b.lean };
        for _ in 0..primes {
            let p = self.sign('′', Alphabet::Upright, Kind::Ord, l).set;
            let pw = p.w;
            out.put(p, x, 0);
            x += pw;
        }
        let sup = rest.map(|n| self.set(&n, l.script()));
        let sub = sub.map(|n| self.set(n, l.script().cramped()));
        let mut up = m(if l.cramped { c.superscript_shift_up_cramped() } else { c.superscript_shift_up() });
        let mut down = m(c.subscript_shift_down());
        if !b.single {
            up = up.max(h - m(c.superscript_baseline_drop_max()));
            down = down.max(d + m(c.subscript_baseline_drop_min()));
        }
        if let Some(s) = &sup {
            up = up.max(s.d + m(c.superscript_bottom_min()));
        }
        if let Some(s) = &sub {
            down = down.max(s.h - m(c.subscript_top_max()));
        }
        if let (Some(p), Some(s)) = (&sup, &sub) {
            let gap = m(c.sub_superscript_gap_min());
            let short = gap - (up - p.d + down - s.h);
            if short > 0 {
                down += short;
                // (the upper one may go up a little first)
                let lift = (m(c.superscript_bottom_max_with_subscript()) - (up - p.d)).clamp(0, short);
                up += lift;
                down -= lift;
            }
        }
        let mut end = x;
        if let Some(s) = sup {
            let sw = s.w;
            out.put(s, x, -up);
            end = end.max(x + sw);
        }
        if let Some(s) = sub {
            let sx = if b.big { w - b.lean } else { w };
            let sw = s.w;
            out.put(s, sx, down);
            end = end.max(sx + sw);
        }
        out.w = end + m(c.space_after_script());
        Atom { set: out, kind: b.kind, lean: 0, accent: None, single: false, big: false }
    }

    fn limits(&mut self, b: Atom, sub: Option<&Node>, sup: Option<&Node>, l: Level) -> Atom {
        let c = self.c;
        let above = sup.map(|n| self.set(n, l.script()));
        let below = sub.map(|n| self.set(n, l.script().cramped()));
        let w = [b.set.w, above.as_ref().map_or(0, |s| s.w), below.as_ref().map_or(0, |s| s.w)].into_iter().max().unwrap_or(0);
        let mut out = Setting::default();
        let (bw, h, d, lean) = (b.set.w, b.set.h, b.set.d, if b.big { b.lean } else { 0 });
        out.put(b.set, (w - bw) / 2, 0);
        let m = self.measures(l);
        if let Some(s) = above {
            let y = h + (m(c.upper_limit_gap_min()) + s.d).max(m(c.upper_limit_baseline_rise_min()));
            let x = (w - s.w) / 2 + lean / 2;
            out.put(s, x, -y);
        }
        if let Some(s) = below {
            let y = d + (m(c.lower_limit_gap_min()) + s.h).max(m(c.lower_limit_baseline_drop_min()));
            let x = (w - s.w) / 2 - lean / 2;
            out.put(s, x, y);
        }
        out.w = w;
        Atom { set: out, kind: b.kind, lean: 0, accent: None, single: false, big: false }
    }

    fn table(&mut self, t: &Table, l: Level) -> Setting {
        let display = t.shape.display();
        let level = Level { n: if display { 0 } else if t.shape == Shape::Small { l.n.max(2) } else { l.n.max(1) }, ..l };
        let size = self.px(level);
        // `&= b`: the sign has its space on both sides
        let pairs = matches!(t.shape, Shape::Lines | Shape::Close);
        let cells: Vec<Vec<Setting>> = t.rows.iter().enumerate().map(|(y, r)| {
            r.iter().enumerate().map(|(i, n)| {
                let relation = (pairs && i % 2 == 1 || t.shape == Shape::Stairs && y > 0) && !t.words.contains(&y);
                match n {
                    Node::Row(all) if relation => self.set(&Node::Row([Node::Row(Vec::new())].into_iter().chain(all.iter().cloned()).collect()), level),
                    n if relation => self.set(&Node::Row(vec![Node::Row(Vec::new()), n.clone()]), level),
                    n => self.set(n, level),
                }
            }).collect()
        }).collect();
        let words = |y: usize| t.words.contains(&y);
        let n = cells.iter().enumerate().filter(|(y, _)| !words(*y)).map(|(_, r)| r.len()).max().unwrap_or(0);
        let widths: Vec<i32> = (0..n).map(|i| cells.iter().enumerate().filter(|(y, _)| !words(*y)).filter_map(|(_, r)| r.get(i)).map(|c| c.w).max().unwrap_or(0)).collect();
        // the pairs of `aligned` stand together
        let gap = |i: usize| match t.shape {
            Shape::Lines if !t.align.is_empty() => if i % 2 == 0 { 0 } else { 2 * size },
            Shape::Close => 0,
            Shape::Equations => size * 5 / 18,
            Shape::Small => size / 2,
            Shape::Matrix | Shape::Shown => size,
            Shape::Lines | Shape::Stairs => 2 * size,
        };
        // (lines at the edges stand off a little)
        let thin = self.measure(self.c.fraction_rule_thickness(), level);
        let ruled = !t.bars.is_empty() || !t.rules.is_empty();
        let edge = if ruled { size / 2 } else { 0 };
        let whole = widths.iter().sum::<i32>() + (0..n.saturating_sub(1)).map(gap).sum::<i32>() + 2 * edge;
        let wide = if t.shape == Shape::Stairs && l.n == 0 { whole.max(self.room) } else if t.shape == Shape::Stairs { whole + 2 * size } else { whole };
        let last = cells.len().saturating_sub(1);
        let (mut out, mut y) = (Setting::default(), 0);
        let line = size * if display { 150 } else { 120 } / 100;
        let (mut low, mut rows) = (0, Vec::with_capacity(cells.len()));
        // the upper edges of the rows, halfway to the one before
        let mut tops = Vec::with_capacity(cells.len() + 1);
        for (i, r) in cells.into_iter().enumerate() {
            let (h, d) = r.iter().fold((size * 7 / 10, size * 3 / 10), |(h, d), c| (h.max(c.h), d.max(c.d)));
            let more = t.gaps.iter().find(|(row, _)| row + 1 == i).map_or(0, |(_, g)| g * size / 18) + if t.rules.iter().any(|r| r.0 == i) { size * 3 / 10 } else { 0 };
            let before = y + low;
            // at least a line apart, and never close to each other
            y = if i == 0 { h + if t.rules.iter().any(|r| r.0 == 0) { size * 3 / 10 } else { 0 } } else { (y + line).max(y + low + h + size * if display { 30 } else { 15 } / 100) + more };
            tops.push(if i == 0 { 0 } else { (before + y - h) / 2 });
            low = d;
            rows.push(y);
            if words(i) {
                r.into_iter().for_each(|c| out.put(c, 0, y));
                continue;
            }
            let mut x = edge;
            for (k, c) in r.into_iter().enumerate() {
                let spare = widths[k] - c.w;
                let at = match (t.shape, t.align.get(k)) {
                    (Shape::Stairs, _) if last > 0 => if i == 0 { 0 } else if i == last { wide - c.w } else { (wide - c.w) / 2 },
                    (_, Some(Align::Left)) => 0,
                    (_, Some(Align::Right)) => spare,
                    _ => spare / 2,
                };
                out.put(c, x + at, y);
                x += widths[k] + if k + 1 < n { gap(k) } else { 0 };
            }
        }
        let high = y + low + if t.rules.iter().any(|r| r.0 == last + 1) { size * 3 / 10 } else { 0 };
        tops.push(high);
        // the middle of the gap before a column
        let left = |i: usize| match i {
            0 => 0,
            i if i >= n => whole - thin,
            i => edge + widths[..i].iter().sum::<i32>() + (0..i).map(gap).sum::<i32>() - gap(i - 1) / 2,
        };
        for (at, times) in &t.bars {
            for k in 0..i32::from(*times) {
                let x = left(*at) + if *at >= n { -k } else { k } * 3 * thin;
                out.rule(x, 0, thin, high);
            }
        }
        for (i, (row, a, b)) in t.rules.iter().enumerate() {
            let twice = t.rules[..i].iter().filter(|r| r.0 == *row).count() as i32;
            let (a, b) = (left(*a), if *b >= n { whole } else { left(*b) });
            let y = tops.get(*row).copied().unwrap_or(high) + twice * 3 * thin - if *row > last { thin } else { 0 };
            out.rule(a, y, (b - a).max(0), thin);
        }
        out.w = wide;
        (out.h, out.d) = (0, high);
        out.rows = rows;
        let lift = high / 2 + self.axis(l);
        out.lowered(-lift)
    }
}

/// the space between two neighbours in eighteenths of an em: the table of
/// the TeXbook, chapter 18
fn between(a: Kind, b: Kind, small: bool) -> i32 {
    use Kind::{Bin, Close, Inner, Op, Open, Ord, Punct, Rel};
    // (thin, medium and thick; not in what is small: negative)
    let v = match (a, b) {
        (Ord | Close, Op) | (Op, Ord | Op) | (Inner, Op) => 3,
        (Ord | Close | Inner, Bin) | (Bin, Ord | Op | Open | Inner) => -4,
        (Rel, Rel) => 0,
        (Ord | Op | Close | Inner, Rel) | (Rel, Ord | Op | Open | Inner) => -5,
        (Ord | Op | Close, Inner) | (Inner, Ord | Open | Punct | Inner) => -3,
        (Punct, _) if b != Bin => -3,
        _ => 0,
    };
    if v >= 0 {
        v
    } else if small {
        0
    } else {
        -v
    }
}
