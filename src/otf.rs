//! A font file (OpenType with CFF or TrueType outlines) read for mato:
//! the tables `crate::font::Font` holds, and the font to embed. The rules:
//!
//! - measures in thousandths of an em; heights and depths are the
//!   outline's extremes, rounded outwards
//! - kerning: the pair positioning lookups of the `kern` feature, in lookup
//!   order; within a lookup the first subtable that holds a pair decides
//!   it, and class 0 of a class subtable (the glyphs no class names)
//!   counts too: fonts kern with it ("A" before every lower case letter,
//!   the hyphen before capitals)
//! - ligatures, contextual forms and old style figures: what the font's
//!   own features do to text, found by shaping (`forms`)
use std::collections::{HashMap, HashSet};

use crate::font::{Font, Glyph, Ligature};
use ttf_parser::{gpos, Face, GlyphId, OutlineBuilder, Tag};

/// the tight bounding box of an outline, as fontTools' BoundsPen computes
/// it: the end points and every extreme of every curve
struct Bounds {
    cur: (f64, f64),
    b: Option<(f64, f64, f64, f64)>,
}

impl Bounds {
    fn add(&mut self, x: f64, y: f64) {
        self.b = Some(match self.b {
            None => (x, y, x, y),
            Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x), d.max(y)),
        });
    }
}

/// fontTools' solveQuadratic: the real roots of a*t^2 + b*t + c
fn solve_quadratic(a: f64, b: f64, c: f64) -> Vec<f64> {
    const EPSILON: f64 = 1e-10;
    if a.abs() < EPSILON {
        if b.abs() < EPSILON {
            Vec::new()
        } else {
            vec![-c / b]
        }
    } else {
        let dd = b * b - 4.0 * a * c;
        if dd >= 0.0 {
            let r = dd.sqrt();
            vec![(-b + r) / 2.0 / a, (-b - r) / 2.0 / a]
        } else {
            Vec::new()
        }
    }
}

// the curves' extremes in the polynomial form fontTools' calcQuadraticBounds
// and calcCubicBounds use, for the same rounding at the edges
impl OutlineBuilder for Bounds {
    fn move_to(&mut self, x: f32, y: f32) {
        self.cur = (x as f64, y as f64);
        self.add(x as f64, y as f64);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.cur = (x as f64, y as f64);
        self.add(x as f64, y as f64);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let p1 = self.cur;
        let (p2, p3) = ((x1 as f64, y1 as f64), (x as f64, y as f64));
        let (cx, cy) = p1;
        let (bx, by) = ((p2.0 - cx) * 2.0, (p2.1 - cy) * 2.0);
        let (ax, ay) = (p3.0 - cx - bx, p3.1 - cy - by);
        let mut roots = Vec::new();
        if ax * 2.0 != 0.0 {
            roots.push(-bx / (ax * 2.0));
        }
        if ay * 2.0 != 0.0 {
            roots.push(-by / (ay * 2.0));
        }
        for t in roots.into_iter().filter(|t| 0.0 <= *t && *t < 1.0) {
            self.add(ax * t * t + bx * t + cx, ay * t * t + by * t + cy);
        }
        self.add(p3.0, p3.1);
        self.cur = p3;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p1 = self.cur;
        let (p2, p3, p4) = ((x1 as f64, y1 as f64), (x2 as f64, y2 as f64), (x as f64, y as f64));
        let (dx, dy) = p1;
        let (cx, cy) = ((p2.0 - dx) * 3.0, (p2.1 - dy) * 3.0);
        let (bx, by) = ((p3.0 - p2.0) * 3.0 - cx, (p3.1 - p2.1) * 3.0 - cy);
        let (ax, ay) = (p4.0 - dx - cx - bx, p4.1 - dy - cy - by);
        let mut roots = solve_quadratic(ax * 3.0, bx * 2.0, cx);
        roots.extend(solve_quadratic(ay * 3.0, by * 2.0, cy));
        for t in roots.into_iter().filter(|t| 0.0 <= *t && *t < 1.0) {
            let (t2, t3) = (t * t, t * t * t);
            self.add(ax * t3 + bx * t2 + cx * t + dx, ay * t3 + by * t2 + cy * t + dy);
        }
        self.add(p4.0, p4.1);
        self.cur = p4;
    }
    fn close(&mut self) {}
}

/// a font's names (from the name table, English, Windows first)
pub(crate) fn name(face: &Face, id: u16) -> Option<String> {
    let mut best: Option<(u8, String)> = None;
    for n in face.names() {
        if n.name_id != id {
            continue;
        }
        let Some(s) = n.to_string() else { continue };
        let rank = match (n.platform_id, n.language_id) {
            (ttf_parser::PlatformId::Windows, 0x409) => 0,
            (ttf_parser::PlatformId::Windows, _) => 1,
            _ => 2,
        };
        if best.as_ref().map_or(true, |(r, _)| rank < *r) {
            best = Some((rank, s));
        }
    }
    best.map(|(_, s)| s)
}

/// a CFF table's font name and the strings of its Top DICT that fontforge
/// writes: version (0), FullName (2), FamilyName (3)
struct CffNames {
    font_name: Option<String>,
    strings: HashMap<u16, String>,
}

fn cff_index(d: &[u8], pos: usize) -> Option<(Vec<&[u8]>, usize)> {
    let count = u16::from_be_bytes([*d.get(pos)?, *d.get(pos + 1)?]) as usize;
    if count == 0 {
        return Some((Vec::new(), pos + 2));
    }
    let off_size = *d.get(pos + 2)? as usize;
    let off = |i: usize| -> Option<usize> {
        let p = pos + 3 + i * off_size;
        let mut v = 0usize;
        for k in 0..off_size {
            v = v << 8 | *d.get(p + k)? as usize;
        }
        Some(v)
    };
    let data_start = pos + 3 + (count + 1) * off_size - 1;
    let mut items = Vec::with_capacity(count);
    for i in 0..count {
        items.push(d.get(data_start + off(i)?..data_start + off(i + 1)?)?);
    }
    Some((items, data_start + off(count)?))
}

/// the 391 standard strings of CFF; only those a version or name could
/// use are needed, the rest are looked up in the font's String INDEX
fn cff_names(d: &[u8]) -> Option<CffNames> {
    let hdr = *d.get(2)? as usize;
    let (names, p) = cff_index(d, hdr)?;
    let (top, p) = cff_index(d, p)?;
    let (strings, _) = cff_index(d, p)?;
    let font_name = names.first().map(|n| String::from_utf8_lossy(n).into_owned());
    let mut sids = HashMap::new();
    let dict = top.first()?;
    let mut ops: Vec<i64> = Vec::new();
    let mut i = 0;
    while i < dict.len() {
        let b0 = dict[i];
        match b0 {
            0..=21 => {
                let op = if b0 == 12 {
                    i += 1;
                    1200 + *dict.get(i)? as u16
                } else {
                    b0 as u16
                };
                if matches!(op, 0 | 2 | 3) {
                    if let Some(&sid) = ops.last() {
                        sids.insert(op, sid as u16);
                    }
                }
                ops.clear();
                i += 1;
            }
            28 => {
                ops.push(i16::from_be_bytes([*dict.get(i + 1)?, *dict.get(i + 2)?]) as i64);
                i += 3;
            }
            29 => {
                ops.push(i32::from_be_bytes([dict[i + 1], dict[i + 2], dict[i + 3], dict[i + 4]]) as i64);
                i += 5;
            }
            30 => {
                // real: skip the nibbles up to the end marker
                i += 1;
                while i < dict.len() {
                    let b = dict[i];
                    i += 1;
                    if b & 0x0f == 0x0f || b >> 4 == 0x0f {
                        break;
                    }
                }
                ops.push(0);
            }
            32..=246 => {
                ops.push(b0 as i64 - 139);
                i += 1;
            }
            247..=250 => {
                ops.push((b0 as i64 - 247) * 256 + *dict.get(i + 1)? as i64 + 108);
                i += 2;
            }
            251..=254 => {
                ops.push(-(b0 as i64 - 251) * 256 - *dict.get(i + 1)? as i64 - 108);
                i += 2;
            }
            _ => i += 1,
        }
    }
    let mut out = HashMap::new();
    for (op, sid) in sids {
        // standard strings (SID < 391) are names like "Regular"; a font's
        // own version and names are in its String INDEX
        if sid >= 391 {
            if let Some(s) = strings.get(sid as usize - 391) {
                out.insert(op, String::from_utf8_lossy(s).into_owned());
            }
        }
    }
    Some(CffNames { font_name, strings: out })
}

/// the PostScript name, full name, family name and version, as fontforge
/// takes them: from the CFF table when there is one, else the name table
pub(crate) fn font_names(face: &Face) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    let cff = face.raw_face().table(Tag::from_bytes(b"CFF ")).and_then(cff_names);
    let font_name = cff.as_ref().and_then(|c| c.font_name.clone()).or_else(|| name(face, 6));
    match &cff {
        Some(c) => (
            font_name,
            c.strings.get(&2).cloned().or_else(|| name(face, 4)),
            c.strings.get(&3).cloned().or_else(|| name(face, 1)),
            c.strings.get(&0).cloned(),
        ),
        None => (
            font_name,
            name(face, 4),
            name(face, 1),
            name(face, 5).map(|v| v.strip_prefix("Version ").unwrap_or(&v).to_string()),
        ),
    }
}

/// which glyphs to keep (`matofont --unicode`, `--variants`)
#[derive(Clone, Debug, Default)]
pub struct Subset {
    /// the Unicode ranges, inclusive
    pub ranges: Vec<(u32, u32)>,
    /// also the variants without a code point of the glyphs kept, by name:
    /// `a.sc`, `two.tosf`, `f_f_i.sc` (Alegreya's small caps and old style
    /// figures have no code point of their own)
    pub variants: bool,
}

/// the glyphs to keep when only some Unicode ranges are wanted: glyph 0
/// (`.notdef`), every glyph with a code point in one of them and, with
/// `variants`, their variants; None keeps all. Iosevka has 48,797 glyphs,
/// of which code needs a few hundred.
pub(crate) fn kept_glyphs(face: &Face, subset: Option<&Subset>) -> Option<HashSet<u16>> {
    let subset = subset?;
    let mut keep: HashSet<u16> = HashSet::from([0]);
    let mut encoded: HashSet<u16> = HashSet::new();
    if let Some(cmap) = face.tables().cmap {
        for st in cmap.subtables {
            if !st.is_unicode() {
                continue;
            }
            st.codepoints(|cp| {
                if let Some(g) = st.glyph_index(cp) {
                    encoded.insert(g.0);
                    if subset.ranges.iter().any(|(a, b)| (*a..=*b).contains(&cp)) {
                        keep.insert(g.0);
                    }
                }
            });
        }
    }
    if subset.variants {
        let n = face.number_of_glyphs();
        let names = glyph_names(face, n);
        let kept: HashSet<&str> = keep.iter().map(|g| names[*g as usize].as_str()).collect();
        for g in 0..n {
            let name = names[g as usize].as_str();
            if encoded.contains(&g) {
                continue;
            }
            if let Some((base, _)) = name.split_once('.') {
                if !base.is_empty() && base.split('_').all(|p| kept.contains(p)) {
                    keep.insert(g);
                }
            }
        }
    }
    Some(keep)
}

/// Unicode ranges as `matofont --unicode` takes them: hex code points and
/// ranges, comma-separated (`0-24F,2000-206F,276F`)
pub fn parse_ranges(s: &str) -> Result<Vec<(u32, u32)>, String> {
    s.split(',')
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            let hex = |h: &str| u32::from_str_radix(h.trim().trim_start_matches("U+"), 16).map_err(|_| format!("not a code point: '{h}'"));
            match p.split_once('-') {
                Some((a, b)) => Ok((hex(a)?, hex(b)?)),
                None => hex(p).map(|c| (c, c)),
            }
        })
        .collect()
}

/// every face of a font file (one, or those of a collection): its index
/// and PostScript name, from the name table as fontconfig takes it (the
/// faces of a CFF collection share one CFF table, and its name)
#[must_use]
pub fn faces(data: &[u8]) -> Vec<(u32, Option<String>)> {
    let n = ttf_parser::fonts_in_collection(data).unwrap_or(1);
    (0..n)
        .map(|i| (i, Face::parse(data, i).ok().and_then(|f| name(&f, 6).or_else(|| font_names(&f).0))))
        .collect()
}

/// every glyph's name. ttf-parser looks a `post` format 2 name up by
/// counting through the name list, which for Iosevka's 48,797 glyphs takes
/// some twenty seconds; here the list is read once.
pub(crate) fn glyph_names(face: &Face, n: u16) -> Vec<String> {
    let fallback = |g: u16| face.glyph_name(GlyphId(g)).map(str::to_string).unwrap_or_else(|| format!("glyph{g}"));
    let post_raw = face.raw_face().table(Tag::from_bytes(b"post"));
    let post = face.tables().post;
    if let (Some(raw), Some(post)) = (post_raw, post) {
        if raw.get(..4) == Some(&[0, 2, 0, 0]) && raw.len() >= 34 {
            let count = u16::from_be_bytes([raw[32], raw[33]]);
            let custom: Vec<&str> = post.names().collect();
            return (0..n)
                .map(|g| {
                    let p = 34 + 2 * g as usize;
                    let idx = if g < count { raw.get(p..p + 2).map(|b| u16::from_be_bytes([b[0], b[1]])) } else { None };
                    match idx {
                        // 0..257: the Macintosh standard names, which
                        // ttf-parser looks up directly
                        Some(i) if i < 258 => fallback(g),
                        Some(i) => custom.get(i as usize - 258).map(|s| s.to_string()).unwrap_or_else(|| fallback(g)),
                        None => fallback(g),
                    }
                })
                .collect();
        }
    }
    (0..n).map(fallback).collect()
}

/// the kerning pairs fontforge reads from the `kern` feature, in the order
/// it finds them (see the module comment)
fn kern_pairs(face: &Face, n: u16) -> Vec<(u16, u16, i16)> {
    let mut out = Vec::new();
    let Some(gpos) = face.tables().gpos else { return out };
    let mut lookups: Vec<u16> = Vec::new();
    for f in gpos.features {
        if f.tag == Tag::from_bytes(b"kern") {
            lookups.extend(f.lookup_indices);
        }
    }
    lookups.sort();
    lookups.dedup();
    for li in lookups {
        let Some(lookup) = gpos.lookups.get(li) else { continue };
        let mut seen: HashSet<(u16, u16)> = HashSet::new();
        for st in lookup.subtables.into_iter::<gpos::PositioningSubtable>() {
            let gpos::PositioningSubtable::Pair(pair) = st else { continue };
            match pair {
                gpos::PairAdjustment::Format1 { coverage, sets } => {
                    let mut firsts: Vec<(u16, u16)> =
                        (0..n).filter_map(|g| coverage.get(GlyphId(g)).map(|i| (i, g))).collect();
                    firsts.sort();
                    for (i, first) in firsts {
                        let Some(set) = sets.get(i) else { continue };
                        for second in 0..n {
                            if let Some((v1, _)) = set.get(GlyphId(second)) {
                                if seen.insert((first, second)) && v1.x_advance != 0 {
                                    out.push((first, second, v1.x_advance));
                                }
                            }
                        }
                    }
                }
                gpos::PairAdjustment::Format2 { coverage, classes, matrix } => {
                    let mut firsts: Vec<(u16, u16)> =
                        (0..n).filter_map(|g| coverage.get(GlyphId(g)).map(|i| (i, g))).collect();
                    firsts.sort();
                    // the members of each second class, by glyph id; class
                    // 0 (every glyph no class names) last
                    let mut members: HashMap<u16, Vec<u16>> = HashMap::new();
                    for g in 0..n {
                        members.entry(classes.1.get(GlyphId(g))).or_default().push(g);
                    }
                    let mut class2: Vec<u16> = members.keys().copied().filter(|&c| c != 0).collect();
                    class2.sort();
                    if members.contains_key(&0) {
                        class2.push(0);
                    }
                    for (_, first) in firsts {
                        let c1 = classes.0.get(GlyphId(first));
                        for c2 in &class2 {
                            // a class past the matrix is never looked at
                            let Some((v1, _)) = matrix.get((c1, *c2)) else { continue };
                            let v = v1.x_advance;
                            for second in &members[c2] {
                                if seen.insert((first, *second)) && v != 0 {
                                    out.push((first, *second, v));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// What a font's default features do to text, found by shaping with
/// rustybuzz (HarfBuzz in Rust): the ligatures and contextual forms of its
/// `liga`, `clig` and `calt` features, which a groff font description
/// cannot say, and the glyphs of its proportional old style figures.
#[derive(Debug, Default, PartialEq)]
pub struct Forms {
    /// letters that become one glyph: ("fi", "fi"), ("Th", "T_h.liga")
    pub ligatures: Vec<(String, u16)>,
    /// a letter that takes another form before another letter, the next
    /// one unchanged: ('f', 't', "f.t")
    pub before: Vec<(char, char, u16)>,
    /// the figures under `onum` and `pnum`, '0'..'9'; empty when the font
    /// has no `onum` feature
    pub oldstyle: Vec<(char, u16)>,
}

/// the letters whose pairs are tried: Basic Latin and Latin-1
fn probe_letters() -> impl Iterator<Item = char> {
    ('A'..='Z').chain('a'..='z').chain('\u{C0}'..='\u{FF}').filter(|c| c.is_alphabetic())
}

/// Shape every pair of letters (and the f-ligatures of three) and the
/// figures; see `Forms`.
pub fn forms(data: &[u8], index: u32) -> Result<Forms, String> {
    use std::str::FromStr;
    let face = rustybuzz::Face::from_slice(data, index).ok_or("not a font")?;
    let shape = |text: &str, features: &[rustybuzz::Feature]| -> Vec<u32> {
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(text);
        buf.guess_segment_properties();
        rustybuzz::shape(&face, features, buf).glyph_infos().iter().map(|i| i.glyph_id).collect()
    };
    let gid = |c: char| face.glyph_index(c).map(|g| u32::from(g.0));
    let mut f = Forms::default();
    let letters: Vec<(char, u32)> = probe_letters().filter_map(|c| gid(c).map(|g| (c, g))).collect();
    for &(a, ga) in &letters {
        for &(b, gb) in &letters {
            let out = shape(&format!("{a}{b}"), &[]);
            match out[..] {
                [g] => f.ligatures.push((format!("{a}{b}"), g as u16)),
                [g0, g1] if g0 != ga && g1 == gb => f.before.push((a, b, g0 as u16)),
                _ => {}
            }
        }
    }
    for t in ["ffi", "ffl"] {
        if let [g] = shape(t, &[])[..] {
            f.ligatures.push((t.to_string(), g as u16));
        }
    }
    let has_onum = face.tables().gsub.is_some_and(|g| g.features.into_iter().any(|x| x.tag == Tag::from_bytes(b"onum")));
    if has_onum {
        let feats: Vec<rustybuzz::Feature> = ["onum", "pnum"].iter().filter_map(|s| rustybuzz::Feature::from_str(s).ok()).collect();
        for d in '0'..='9' {
            if let [g] = shape(&d.to_string(), &feats)[..] {
                f.oldstyle.push((d, g as u16));
            }
        }
    }
    Ok(f)
}

/// a character without a meaning of its own
fn is_private(c: char) -> bool {
    matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..)
}

/// the letters a presentation form or ligature stands for
fn letters_of(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{FB00}' => "ff",
        '\u{FB01}' => "fi",
        '\u{FB02}' => "fl",
        '\u{FB03}' => "ffi",
        '\u{FB04}' => "ffl",
        '\u{FB05}' | '\u{FB06}' => "st",
        _ => return None,
    })
}

/// the names of the figures and signs that may have old style forms
const OLDSTYLE: [(char, &str); 23] = [
    ('0', "zero"), ('1', "one"), ('2', "two"), ('3', "three"), ('4', "four"), ('5', "five"), ('6', "six"), ('7', "seven"),
    ('8', "eight"), ('9', "nine"), ('\u{A2}', "cent"), ('$', "dollar"), ('\u{20AC}', "Euro"), ('\u{20A3}', "franc"),
    ('\u{20A4}', "lira"), ('\u{A3}', "sterling"), ('\u{A5}', "yen"), ('\u{20A1}', "colonmonetary"), ('\u{192}', "florin"),
    ('#', "numbersign"), ('%', "percent"), ('\u{2030}', "perthousand"), ('\u{212E}', "estimated"),
];

/// a face as mato uses it (see `crate::font`) and the font file to embed:
/// a CFF font as it is, a TrueType font cut down with `subsetter` to the
/// glyphs kept (Iosevka's faces are 12 MB each). The PDF writer cuts it
/// down again to the glyphs a document uses.
pub fn face(data: &[u8], index: u32, subset: Option<&Subset>) -> Result<(Font, Vec<u8>), String> {
    let face = Face::parse(data, index).map_err(|e| format!("not a font: {e}"))?;
    let n = face.number_of_glyphs();
    let all_names = glyph_names(&face, n);
    let mut keep: Vec<u16> = match kept_glyphs(&face, subset) {
        Some(set) => set.into_iter().collect(),
        None => (0..n).collect(),
    };
    keep.sort_unstable();
    let at = |g: u16| keep.binary_search(&g).ok();
    let cff = face.raw_face().table(Tag::from_bytes(b"CFF ")).is_some();
    let remapper = subsetter::GlyphRemapper::new_from_glyphs_sorted(&keep);
    let (file, index_out) = if cff {
        (data.to_vec(), index)
    } else {
        (subsetter::subset(data, index, &remapper).map_err(|e| format!("cannot subset the font: {e:?}"))?, 0)
    };
    // thousandths of an em, for a font with any number of units to the em
    let upm = f64::from(face.units_per_em());
    let s = |v: f64| if upm == 1000.0 { v } else { v * 1000.0 / upm };
    let r = |v: i16| s(f64::from(v)).round() as i32;
    let bb = face.global_bounding_box();
    let italic = face.italic_angle();
    let mut f = Font {
        ps_name: font_names(&face).0.unwrap_or_else(|| "Font".into()).replace(char::is_whitespace, ""),
        cff,
        index: index_out,
        bbox: [r(bb.x_min), r(bb.y_min), r(bb.x_max), r(bb.y_max)],
        italic_angle: italic.round() as i32,
        ascent: r(face.ascender()),
        descent: r(face.descender()),
        cap_height: r(face.capital_height().unwrap_or(face.ascender() * 7 / 10)),
        // fixed pitch, nonsymbolic, italic
        flags: u32::from(face.is_monospaced()) | 32 | if italic != 0.0 { 64 } else { 0 },
        ..Font::default()
    };

    // the characters, and of each glyph's the lowest, private ones and
    // modifier letters (U+02BC for the apostrophe) last
    let rank = |c: char| (matches!(c, '\u{2B0}'..='\u{2FF}') || is_private(c), c);
    let mut lowest: HashMap<usize, char> = HashMap::new();
    for st in face.tables().cmap.into_iter().flat_map(|c| c.subtables).filter(|st| st.is_unicode()) {
        st.codepoints(|cp| {
            if let (Some(c), Some(g)) = (char::from_u32(cp), st.glyph_index(cp).and_then(|g| at(g.0))) {
                f.by_char.push((c, g as u16));
                let e = lowest.entry(g).or_insert(c);
                if rank(c) < rank(*e) {
                    *e = c;
                }
            }
        });
    }
    f.by_char.sort_by_key(|x| x.0);
    f.by_char.dedup_by_key(|x| x.0);

    for (i, &g) in keep.iter().enumerate() {
        let mut b = Bounds { cur: (0.0, 0.0), b: None };
        face.outline_glyph(GlyphId(g), &mut b);
        let (below, above) = b.b.map_or((0.0, 0.0), |(_, y0, _, y1)| (s(y0).floor(), s(y1).ceil()));
        f.glyphs.push(Glyph {
            id: if cff { g } else { remapper.get(g).unwrap_or(0) },
            width: s(f64::from(face.glyph_hor_advance(GlyphId(g)).unwrap_or(0))).round() as i16,
            height: above.max(0.0) as i16,
            depth: (-below).max(0.0) as i16,
        });
        f.names.push(&all_names[usize::from(g)]);
        f.by_name.push(i as u16);
    }
    f.by_name.sort_by(|&a, &b| f.names.get(usize::from(a)).cmp(f.names.get(usize::from(b))));
    f.space_width = f.glyph(' ').map_or(250, |g| i32::from(f.glyphs[g].width));

    // what the font's features do (none in an old font without GSUB)
    let forms = forms(data, index).unwrap_or_default();
    let kept = |g: u16| at(g);
    for (text, g) in &forms.ligatures {
        let Some(g) = kept(*g) else { continue };
        let common = ('\u{FB00}'..='\u{FB04}').any(|c| letters_of(c) == Some(text.as_str()) && [text.clone(), format!("uni{:04X}", c as u32)].contains(&f.names.get(g).to_string()));
        f.ligatures.push(Ligature { letters: text.chars().collect(), glyph: g, common });
    }
    if forms == Forms::default() {
        // no features to ask: the ligatures it has a character for
        for c in '\u{FB00}'..='\u{FB04}' {
            if let (Some(g), Some(t)) = (f.glyph(c), letters_of(c)) {
                f.ligatures.push(Ligature { letters: t.chars().collect(), glyph: g, common: true });
            }
        }
    }
    f.ligatures.sort_by_key(|l| std::cmp::Reverse(l.letters.len()));
    f.before = forms.before.iter().filter_map(|&(a, b, g)| Some(((a, b), kept(g)?))).collect();
    f.before.sort_unstable();
    f.oldstyle = forms.oldstyle.iter().filter_map(|&(c, g)| Some((c, kept(g)?))).collect();
    for (c, name) in OLDSTYLE {
        if f.oldstyle(c).is_none() {
            if let Some(g) = [".oldstyle", ".tosf"].iter().find_map(|x| f.named(&format!("{name}{x}"))) {
                f.oldstyle.push((c, g));
            }
        }
    }

    // the text of each glyph
    for i in 0..keep.len() {
        let t = glyph_text(&f, &lowest, i);
        f.texts.push(&t);
    }

    let pairs = kern_pairs(&face, n)
        .into_iter()
        .filter_map(|(a, b, v)| Some((at(a)? as u16, at(b)? as u16, r(v) as i16)))
        .collect();
    f.set_kerns(pairs);
    Ok((f, file))
}

/// the text glyph `i` stands for: its character, a ligature's letters
/// (`f_f_i`, `fi`), a variant's base glyph (`a.sc`); empty when unknown
fn glyph_text(f: &Font, lowest: &HashMap<usize, char>, i: usize) -> String {
    let of = |c: char| letters_of(c).map_or_else(|| c.to_string(), str::to_string);
    let own = lowest.get(&i).copied();
    if let Some(c) = own.filter(|&c| !is_private(c)) {
        return of(c);
    }
    if let Some(l) = f.ligatures.iter().find(|l| l.glyph == i) {
        return l.letters.iter().collect();
    }
    let name = f.names.get(i);
    let base = name.find('.').filter(|&d| d > 0).map_or(name, |d| &name[..d]);
    let hex = |h: &str| -> Option<String> {
        (h.len() >= 4 && h.is_ascii()).then_some(())?;
        // uni00660069: several characters of four digits
        let step = if h.len() % 4 == 0 { 4 } else { h.len() };
        (0..h.len()).step_by(step).map(|k| u32::from_str_radix(&h[k..k + step], 16).ok().and_then(char::from_u32)).collect()
    };
    let part = |p: &str| -> Option<String> {
        if ["ff", "fi", "fl", "ffi", "ffl", "st"].contains(&p) {
            return Some(p.to_string());
        }
        let known = f.named(p).and_then(|g| lowest.get(&g)).map(|&c| of(c));
        known.or_else(|| hex(p.strip_prefix("uni")?)).or_else(|| hex(p.strip_prefix('u')?))
    };
    let text: Option<String> = base.split('_').filter(|p| !p.is_empty()).map(part).collect();
    text.filter(|t| !t.is_empty()).or_else(|| own.map(String::from)).unwrap_or_default()
}

/// whether `data` starts like an OpenType or TrueType font (or collection)
pub fn is_font(data: &[u8]) -> bool {
    matches!(data.get(..4), Some(b"OTTO") | Some(b"\0\x01\0\0") | Some(b"true") | Some(b"ttcf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(f: impl FnOnce(&mut Bounds)) -> (i64, i64, i64, i64) {
        let mut b = Bounds { cur: (0.0, 0.0), b: None };
        f(&mut b);
        let (a, c, d, e) = b.b.unwrap();
        (a.floor() as i64, c.floor() as i64, d.ceil() as i64, e.ceil() as i64)
    }

    #[test]
    fn a_cubic_reaches_beyond_its_end_points() {
        // a bowl from (0,0) to (100,0), its control points at -100: the
        // curve's lowest point is at -75, not -100
        let b = bounds(|b| {
            b.move_to(0.0, 0.0);
            b.curve_to(0.0, -100.0, 100.0, -100.0, 100.0, 0.0);
        });
        assert_eq!(b, (0, -75, 100, 0));
    }

    #[test]
    fn a_quadratic_rounds_outwards() {
        // apex at y = 50.5: rounded up to 51
        let b = bounds(|b| {
            b.move_to(0.0, 0.0);
            b.quad_to(50.0, 101.0, 100.0, 0.0);
        });
        assert_eq!(b, (0, 0, 100, 51));
    }

    #[test]
    fn unicode_ranges() {
        assert_eq!(parse_ranges("0-24F, 2000-206F,276F,U+FFFD").unwrap(), vec![(0, 0x24F), (0x2000, 0x206F), (0x276F, 0x276F), (0xFFFD, 0xFFFD)]);
        assert!(parse_ranges("0-xyz").is_err());
    }

    #[test]
    fn subsets_need_ranges() {
        let s = Subset { ranges: parse_ranges("0-7F").unwrap(), variants: true };
        assert!(s.variants && s.ranges == vec![(0, 0x7F)]);
    }

    #[test]
    fn recognizes_fonts() {
        assert!(is_font(b"OTTO...."));
        assert!(is_font(b"\0\x01\0\0...."));
        assert!(is_font(b"ttcf...."));
        assert!(!is_font(b"StartFontMetrics 2.0"));
    }
}
