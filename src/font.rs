//! A font as mato uses it: what `mato fonts install` makes of an
//! OpenType or TrueType file, in mato's data directory under `fonts/`:
//!
//! - `AlegreyaR.font`: the metrics, names, characters, ligatures and
//!   kerning pairs, in a binary form that is read in one go
//! - `AlegreyaR.otf`: the font to embed (a CFF font as it is, a TrueType
//!   font cut down to the glyphs kept)
//!
//! The typesetter and the PDF writer share the tables. A glyph is its
//! index in them; measures are in thousandths of an em.
use std::collections::HashMap;
use std::fs;
use std::hash::{BuildHasherDefault, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use crate::bincache::{Reader, Writer};

/// FNV-1a: quick for the short keys here, and the same in every run
#[derive(Default)]
pub struct Fnv(u64);

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 { 0xcbf2_9ce4_8422_2325 } else { self.0 };
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
}

pub(crate) type FnvMap<K, V> = HashMap<K, V, BuildHasherDefault<Fnv>>;

/// `MATO_NO_FORMS=1`: only what troff does: none of the font's own
/// ligatures and contextual forms, no kerning after a hyphen or another
/// character troff may break after (the bench compares with troff)
#[must_use]
pub fn no_forms() -> bool {
    std::env::var_os("MATO_NO_FORMS").is_some_and(|v| v == "1")
}

const MAGIC: &[u8; 8] = b"MATOFONT";
/// raised whenever the file or what is in it changes; `mato fonts install`
/// makes a file of another version again
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Glyph {
    /// its number in the font file that is embedded
    pub id: u16,
    pub width: i16,
    /// how far it reaches above and below the baseline, not negative
    pub height: i16,
    pub depth: i16,
}

/// letters that become one glyph
#[derive(Debug, Clone, PartialEq)]
pub struct Ligature {
    pub letters: Vec<char>,
    pub glyph: usize,
    /// one of ff, fi, fl, ffi, ffl with a glyph of that name: set even
    /// where the word could be hyphenated inside it; the others (Th) give
    /// way
    pub common: bool,
}

/// strings one after the other in one buffer: a font has thousands
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Strings {
    buf: String,
    /// where each ends
    end: Vec<u32>,
}

impl Strings {
    pub fn push(&mut self, s: &str) {
        self.buf.push_str(s);
        self.end.push(self.buf.len() as u32);
    }

    #[must_use]
    pub fn get(&self, i: usize) -> &str {
        let start = if i == 0 { 0 } else { self.end[i - 1] as usize };
        &self.buf[start..self.end[i] as usize]
    }

    fn write(&self, w: &mut Writer) {
        w.str(&self.buf);
        w.len(self.end.len());
        self.end.iter().for_each(|&e| w.u32(e));
    }

    fn read(r: &mut Reader) -> Option<Strings> {
        let buf = r.string()?;
        let n = r.len()?;
        let end: Vec<u32> = r.bytes(n * 4)?.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let ok = end.windows(2).all(|w| w[0] <= w[1]) && end.iter().all(|&e| buf.is_char_boundary(e as usize));
        ok.then_some(Strings { buf, end })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Font {
    /// mato's name, the file's: `AlegreyaR`
    pub name: String,
    /// where the font to embed is
    pub file: PathBuf,
    pub ps_name: String,
    /// CFF outlines, else TrueType
    pub cff: bool,
    /// the face in a collection
    pub index: u32,
    pub bbox: [i32; 4],
    pub italic_angle: i32,
    pub ascent: i32,
    pub descent: i32,
    pub cap_height: i32,
    /// PDF font flags
    pub flags: u32,
    pub space_width: i32,
    pub glyphs: Vec<Glyph>,
    /// the glyphs' names in the font, and the text each stands for: a
    /// ligature its letters, a variant (`a.sc`) its base glyph's
    pub names: Strings,
    pub texts: Strings,
    /// the ligatures, the longest first
    pub ligatures: Vec<Ligature>,
    /// contextual forms: a letter before another, the first one's glyph
    /// (Alegreya narrows f before t)
    pub before: Vec<((char, char), usize)>,
    /// old style figures and signs: the plain character, its glyph
    pub oldstyle: Vec<(char, usize)>,
    /// glyphs by name, and characters with their glyphs, both sorted
    pub by_name: Vec<u16>,
    pub by_char: Vec<(char, u16)>,
    /// the kerning pairs by first glyph: those of glyph `a` are
    /// `kern_pairs[kern_off[a]..kern_off[a + 1]]`, as (second glyph,
    /// kern), sorted by the second glyph
    pub kern_off: Vec<u32>,
    pub kern_pairs: Vec<(u16, i16)>,
}

/// a measure in thousandths of an em at `size`, rounded
#[must_use]
pub fn scale(w: i32, size: i32) -> i32 {
    ((i64::from(w) * i64::from(size) + 500) / 1000) as i32
}

/// what a typed character is set as: the typewriter's quotes and accents
/// become the printer's
fn typographic(c: char) -> Option<char> {
    Some(match c {
        '\'' => '\u{2019}',
        '`' => '\u{2018}',
        '^' => '\u{2C6}',
        '~' => '\u{2DC}',
        _ => return None,
    })
}

/// the other character of a pair Unicode has twice: ohm and omega,
/// increment and delta, micro and mu
fn twin(c: char) -> Option<char> {
    Some(match c {
        '\u{2126}' => '\u{3A9}',
        '\u{3A9}' => '\u{2126}',
        '\u{2206}' => '\u{394}',
        '\u{394}' => '\u{2206}',
        '\u{B5}' => '\u{3BC}',
        '\u{3BC}' => '\u{B5}',
        _ => return None,
    })
}

impl Font {
    /// the glyph of exactly this character
    #[must_use]
    pub fn glyph(&self, c: char) -> Option<usize> {
        self.of_char(c).or_else(|| self.of_char(twin(c)?))
    }

    fn of_char(&self, c: char) -> Option<usize> {
        self.by_char.binary_search_by_key(&c, |&(x, _)| x).ok().map(|i| usize::from(self.by_char[i].1))
    }

    /// the glyph of a character of running text: `'` is an apostrophe
    #[must_use]
    pub fn text_glyph(&self, c: char) -> Option<usize> {
        typographic(c).and_then(|t| self.glyph(t)).or_else(|| self.glyph(c))
    }

    /// the glyph of this name in the font (`a.sc`)
    #[must_use]
    pub fn named(&self, name: &str) -> Option<usize> {
        self.by_name.binary_search_by(|&g| self.names.get(usize::from(g)).cmp(name)).ok().map(|i| usize::from(self.by_name[i]))
    }

    /// a figure's (or sign's) old style form
    #[must_use]
    pub fn oldstyle(&self, c: char) -> Option<usize> {
        self.oldstyle.iter().find(|o| o.0 == c).map(|o| o.1)
    }

    /// the form a letter takes before another
    #[must_use]
    pub fn before(&self, c: char, next: char) -> Option<usize> {
        self.before.binary_search_by_key(&(c, next), |b| b.0).ok().map(|i| self.before[i].1)
    }

    #[must_use]
    pub fn kern(&self, a: usize, b: usize) -> i32 {
        let row = &self.kern_pairs[self.kern_off[a] as usize..self.kern_off[a + 1] as usize];
        row.binary_search_by_key(&b, |&(x, _)| usize::from(x)).map_or(0, |i| i32::from(row[i].1))
    }

    /// the kerning table from pairs (first, second, kern); of a pair given
    /// twice the first counts
    pub fn set_kerns(&mut self, mut pairs: Vec<(u16, u16, i16)>) {
        pairs.sort_by_key(|&(a, b, _)| (a, b));
        pairs.dedup_by_key(|&mut (a, b, _)| (a, b));
        self.kern_off = vec![0; self.glyphs.len() + 1];
        for &(a, _, _) in &pairs {
            self.kern_off[usize::from(a) + 1] += 1;
        }
        for i in 1..self.kern_off.len() {
            self.kern_off[i] += self.kern_off[i - 1];
        }
        self.kern_pairs = pairs.into_iter().map(|(_, b, k)| (b, k)).collect();
    }

    /// the `.font` file of a face
    pub fn locate(name: &str) -> Result<PathBuf, String> {
        let file = format!("{name}.font");
        crate::data::font_dirs()
            .into_iter()
            .map(|d| d.join(&file))
            .find(|p| p.is_file())
            .ok_or_else(|| format!("font '{name}' not found; {}", crate::data::missing_hint()))
    }

    /// the face, read once per process, and again when its file changed
    pub fn shared(name: &str) -> Result<Arc<Font>, String> {
        type Cache = Mutex<HashMap<PathBuf, (SystemTime, Arc<Font>)>>;
        static CACHE: OnceLock<Cache> = OnceLock::new();
        let path = Font::locate(name)?;
        let mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
        let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        if let (Some(m), Some((cm, f))) = (mtime, cache.get(&path)) {
            if m == *cm {
                return Ok(f.clone());
            }
        }
        let f = Arc::new(Font::read(&path)?);
        if let Some(m) = mtime {
            cache.insert(path, (m, f.clone()));
        }
        Ok(f)
    }

    pub fn read(path: &Path) -> Result<Font, String> {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !Font::is_current(&bytes) {
            return Err(format!("{} was made by another version of mato: run `mato fonts install`", path.display()));
        }
        let mut f = Font::decode(&bytes).ok_or_else(|| format!("{} is damaged: run `mato fonts install --reinstall`", path.display()))?;
        f.name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        f.file = path.with_extension("otf");
        Ok(f)
    }

    /// whether these are the bytes of a font file of this version
    #[must_use]
    pub fn is_current(bytes: &[u8]) -> bool {
        bytes.starts_with(MAGIC) && bytes.get(8..12) == Some(&VERSION.to_le_bytes())
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer(Vec::new());
        w.bytes(MAGIC);
        w.u32(VERSION);
        w.str(&self.ps_name);
        w.u8(u8::from(self.cff));
        w.u32(self.index);
        for v in self.bbox.into_iter().chain([self.italic_angle, self.ascent, self.descent, self.cap_height, self.space_width]) {
            w.i32(v);
        }
        w.u32(self.flags);
        w.len(self.glyphs.len());
        for g in &self.glyphs {
            w.bytes(&g.id.to_le_bytes());
            for v in [g.width, g.height, g.depth] {
                w.bytes(&v.to_le_bytes());
            }
        }
        self.names.write(&mut w);
        self.texts.write(&mut w);
        w.len(self.ligatures.len());
        for l in &self.ligatures {
            w.str(&l.letters.iter().collect::<String>());
            w.u32(l.glyph as u32);
            w.u8(u8::from(l.common));
        }
        w.len(self.before.len());
        for ((a, b), g) in &self.before {
            w.char(*a);
            w.char(*b);
            w.u32(*g as u32);
        }
        w.len(self.oldstyle.len());
        for (c, g) in &self.oldstyle {
            w.char(*c);
            w.u32(*g as u32);
        }
        self.by_name.iter().for_each(|g| w.bytes(&g.to_le_bytes()));
        w.len(self.by_char.len());
        for (c, g) in &self.by_char {
            w.char(*c);
            w.bytes(&g.to_le_bytes());
        }
        self.kern_off.iter().for_each(|&o| w.u32(o));
        w.len(self.kern_pairs.len());
        for (b, k) in &self.kern_pairs {
            w.bytes(&b.to_le_bytes());
            w.bytes(&k.to_le_bytes());
        }
        w.0
    }

    /// the font as `encode` wrote it; None for anything inconsistent
    fn decode(bytes: &[u8]) -> Option<Font> {
        let r = &mut Reader::new(bytes);
        r.bytes(MAGIC.len() + 4)?;
        let mut f = Font { ps_name: r.string()?, cff: r.u8()? != 0, index: r.u32()?, ..Font::default() };
        for v in f.bbox.iter_mut().chain([&mut f.italic_angle, &mut f.ascent, &mut f.descent, &mut f.cap_height, &mut f.space_width]) {
            *v = r.i32()?;
        }
        f.flags = r.u32()?;
        let n = r.len()?;
        let two = |b: &[u8]| [b[0], b[1]];
        f.glyphs = r
            .bytes(n * 8)?
            .chunks_exact(8)
            .map(|b| Glyph {
                id: u16::from_le_bytes(two(b)),
                width: i16::from_le_bytes(two(&b[2..])),
                height: i16::from_le_bytes(two(&b[4..])),
                depth: i16::from_le_bytes(two(&b[6..])),
            })
            .collect();
        f.names = Strings::read(r)?;
        f.texts = Strings::read(r)?;
        let glyph = |g: u32| ((g as usize) < n).then_some(g as usize);
        for _ in 0..r.len()? {
            f.ligatures.push(Ligature { letters: r.str()?.chars().collect(), glyph: glyph(r.u32()?)?, common: r.u8()? != 0 });
        }
        for _ in 0..r.len()? {
            f.before.push(((r.char()?, r.char()?), glyph(r.u32()?)?));
        }
        for _ in 0..r.len()? {
            f.oldstyle.push((r.char()?, glyph(r.u32()?)?));
        }
        f.by_name = r.bytes(n * 2)?.chunks_exact(2).map(|b| u16::from_le_bytes(two(b))).collect();
        let m = r.len()?;
        for b in r.bytes(m * 6)?.chunks_exact(6) {
            f.by_char.push((char::from_u32(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))?, u16::from_le_bytes(two(&b[4..]))));
        }
        f.kern_off = r.bytes((n + 1) * 4)?.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let m = r.len()?;
        f.kern_pairs = r.bytes(m * 4)?.chunks_exact(4).map(|b| (u16::from_le_bytes(two(b)), i16::from_le_bytes(two(&b[2..])))).collect();
        let ok = r.pos() == bytes.len()
            && f.names.end.len() == n
            && f.texts.end.len() == n
            && f.by_name.iter().chain(f.by_char.iter().map(|(_, g)| g)).all(|&g| usize::from(g) < n)
            && f.kern_off.windows(2).all(|w| w[0] <= w[1])
            && f.kern_off[n] as usize == m;
        ok.then_some(f)
    }
}

/// a small font for the tests here and in other modules: the letters of
/// `chars`, 500 wide, and what `more` adds
#[cfg(test)]
pub(crate) fn sample(chars: &str) -> Font {
    let mut f = Font { name: "TestR".into(), ps_name: "Test-Regular".into(), space_width: 250, ..Font::default() };
    let mut cs: Vec<char> = chars.chars().collect();
    cs.sort_unstable();
    for (i, c) in cs.into_iter().enumerate() {
        f.glyphs.push(Glyph { id: i as u16 + 1, width: 500, height: 700, depth: 0 });
        f.names.push(&c.to_string());
        f.texts.push(&c.to_string());
        f.by_char.push((c, i as u16));
        f.by_name.push(i as u16);
    }
    f.set_kerns(Vec::new());
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> Font {
        let mut f = sample("'`aTt\u{2019}\u{2018}\u{e4}");
        let g = |f: &Font, c| f.glyph(c).unwrap() as u16;
        let (a, t, ae) = (g(&f, 'a'), g(&f, 'T'), g(&f, '\u{e4}'));
        f.set_kerns(vec![(t, a, -40), (t, ae, -30), (a, t, -5), (t, a, -99)]);
        f.ligatures.push(Ligature { letters: vec!['T', 't'], glyph: 0, common: false });
        f.before.push((('a', 't'), 1));
        f.oldstyle.push(('1', 2));
        f
    }

    #[test]
    fn characters_and_kerns() {
        let f = font();
        let (a, t) = (f.glyph('a').unwrap(), f.glyph('T').unwrap());
        assert_eq!((f.kern(t, a), f.kern(a, t), f.kern(a, a)), (-40, -5, 0));
        assert_eq!(f.text_glyph('\''), f.glyph('\u{2019}'));
        assert_ne!(f.text_glyph('\''), f.glyph('\''));
        assert_eq!(f.named("a"), Some(a));
        assert_eq!((f.named("b"), f.glyph('b')), (None, None));
        assert_eq!((f.before('a', 't'), f.before('t', 'a')), (Some(1), None));
        // without a printer's form: the character itself
        assert_eq!(sample("'").text_glyph('\''), Some(0));
    }

    /// through the file's form and back; a damaged file gives None, not a
    /// panic
    #[test]
    fn round_trip() {
        let f = font();
        let b = f.encode();
        assert!(Font::is_current(&b));
        let g = Font { name: f.name.clone(), ..Font::decode(&b).unwrap() };
        assert_eq!(format!("{f:?}"), format!("{g:?}"));
        for cut in 0..b.len() {
            assert!(Font::decode(&b[..cut]).is_none(), "cut at {cut}");
        }
    }

    #[test]
    fn scaling_rounds() {
        assert_eq!(scale(198, 11000), 2178);
        assert_eq!(scale(466, 11000), 5126);
        assert_eq!(scale(1, 1500), 2);
    }
}
