//! groff font description files (groff_font(5)) for the `pdf` device.
//!
//! We read the same files troff reads, so widths, kerning and ligatures
//! are identical to what troff-kp computes.
use std::collections::HashMap;
use std::fs;
use std::hash::{BuildHasherDefault, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// one entry of the `charset` section
#[derive(Debug, Clone)]
pub struct Glyph {
    /// width at `unitwidth` (1000 for devpdf)
    pub width: i32,
    /// height above the baseline at `unitwidth`
    pub height: i32,
    /// depth below the baseline at `unitwidth`
    pub depth: i32,
    /// the name used to address this glyph in grout (`t` for one-char
    /// names, `C<name>` otherwise)
    pub name: String,
}

/// FNV-1a: the font tables hold short keys and are built once per run,
/// where std's DoS-resistant SipHash is needless overhead (the Alegreya
/// faces bring about 930,000 kerning pairs)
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

#[derive(Debug)]
pub struct Font {
    pub name: String,
    pub space_width: i32,
    pub ligatures: Vec<String>,
    /// the font's own ligatures beyond groff's five (`matoligature T h
    /// T_h.liga`, see `fontinstall::apply_forms`): letters, glyph name
    pub extra_ligatures: Vec<(Vec<char>, String)>,
    /// its contextual forms (`matobefore f t f.t`): a letter before
    /// another -> the first one's glyph name
    pub before: HashMap<(char, char), String>,
    pub glyphs: Vec<Glyph>,
    /// per glyph the entry it is an alias of (itself if none)
    canon: Vec<usize>,
    by_name: FnvMap<String, usize>,
    by_ps: FnvMap<String, usize>,
    by_uni: FnvMap<u32, usize>,
    /// the `kernpairs` section, read on demand: a description has some
    /// 40,000 pairs, a document needs those of perhaps 80 glyphs
    kern_text: String,
    /// per glyph (canonical): where its pairs as first glyph are in
    /// `kern_text`, in file order
    kern_spans: Vec<Vec<(u32, u32)>>,
    /// per glyph (canonical): second glyph (canonical) -> kern, parsed
    /// from its spans on first use
    kern_rows: Vec<OnceLock<FnvMap<u32, i32>>>,
}

/// `MATO_NO_FORMS=1`: only what troff does: none of the font's own
/// ligatures and contextual forms, no kerning after a hyphen or another
/// character troff may break after (the bench compares with troff-kp)
pub fn no_forms() -> bool {
    std::env::var_os("MATO_NO_FORMS").is_some_and(|v| v == "1")
}

/// a character of a `matoligature`/`matobefore` line: itself, or `uXXXX`
fn form_char(s: &str) -> Option<char> {
    let mut it = s.chars();
    match (it.next(), it.next()) {
        (Some(c), None) => Some(c),
        _ => u32::from_str_radix(s.strip_prefix('u')?, 16).ok().and_then(char::from_u32),
    }
}

/// devpdf `unitwidth`
pub const UNITWIDTH: i64 = 1000;

/// scale a width given at `unitwidth` to basic units at `size` (scaled points)
pub fn scale(w: i32, size: i32) -> i32 {
    // troff: font::scale() rounds to nearest
    let v = i64::from(w) * i64::from(size);
    ((v + UNITWIDTH / 2) / UNITWIDTH) as i32
}

/// the font directories, each holding a `devpdf/`: mato's data
/// directories (see `crate::data`), not groff's
pub fn font_dirs() -> Vec<PathBuf> {
    crate::data::dirs()
}

impl Font {
    /// the path of a font's description file
    pub fn locate(name: &str) -> Result<PathBuf, String> {
        font_dirs()
            .into_iter()
            .map(|d| d.join("devpdf").join(name))
            .find(|p| p.is_file())
            .ok_or_else(|| format!("font '{name}' not found; {}", crate::data::missing_hint()))
    }

    /// the font, read once per process: `matogrout -w` sets the file
    /// again on every write, and reading a description of 40,000 kerning
    /// pairs takes milliseconds. A description rewritten on disk
    /// (`matofont install`) is read again.
    pub fn shared(name: &str) -> Result<Arc<Font>, String> {
        type Cache = Mutex<HashMap<(String, bool), (SystemTime, Arc<Font>)>>;
        static CACHE: OnceLock<Cache> = OnceLock::new();
        let mtime = Font::locate(name).ok().and_then(|p| fs::metadata(p).ok()?.modified().ok());
        let key = (name.to_string(), no_forms());
        let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        if let (Some(m), Some((cm, f))) = (mtime, cache.get(&key)) {
            if m == *cm {
                return Ok(f.clone());
            }
        }
        let f = Arc::new(Font::load(name)?);
        if let Some(m) = mtime {
            cache.insert(key, (m, f.clone()));
        }
        Ok(f)
    }

    pub fn load(name: &str) -> Result<Font, String> {
        for d in font_dirs() {
            let p = d.join("devpdf").join(name);
            if let Ok(bytes) = fs::read(&p) {
                // font files are ASCII; be lenient anyway
                let text = match std::str::from_utf8(&bytes) {
                    Ok(t) => std::borrow::Cow::Borrowed(t),
                    Err(_) => String::from_utf8_lossy(&bytes),
                };
                return Ok(Font::parse(name, &text));
            }
        }
        Err(format!("font '{name}' not found; {}", crate::data::missing_hint()))
    }

    pub fn parse(name: &str, text: &str) -> Font {
        let mut f = Font {
            name: name.to_string(),
            space_width: 0,
            ligatures: Vec::new(),
            extra_ligatures: Vec::new(),
            before: HashMap::new(),
            glyphs: Vec::new(),
            canon: Vec::new(),
            by_name: FnvMap::default(),
            by_ps: FnvMap::default(),
            by_uni: FnvMap::default(),
            kern_text: String::new(),
            kern_spans: Vec::new(),
            kern_rows: Vec::new(),
        };
        // kernpairs come before charset in the file: note where each
        // first glyph's group of pairs is (byte offsets in `text`) and
        // resolve the names once they are known
        let mut groups: Vec<(&str, usize, usize)> = Vec::new();
        let base = text.as_ptr() as usize;
        #[derive(PartialEq)]
        enum Sec {
            Head,
            Kern,
            Chars,
        }
        let mut sec = Sec::Head;
        for line in text.lines() {
            let l = line.trim_end();
            // `#` starts a comment, except as the glyph `#` in the charset
            if l.is_empty() || (l.starts_with('#') && !(sec == Sec::Chars && l.starts_with("#\t"))) {
                continue;
            }
            match l {
                "kernpairs" => {
                    sec = Sec::Kern;
                    continue;
                }
                "charset" => {
                    sec = Sec::Chars;
                    continue;
                }
                _ => {}
            }
            match sec {
                Sec::Head => {
                    let mut it = l.split_whitespace();
                    match it.next() {
                        Some("spacewidth") => {
                            f.space_width = it.next().and_then(|v| v.parse().ok()).unwrap_or(0)
                        }
                        Some("ligatures") => {
                            f.ligatures = it.filter(|s| *s != "0").map(str::to_string).collect()
                        }
                        // MATO_NO_FORMS=1: only what troff knows, for the bench
                        Some(kw @ ("matoligature" | "matobefore")) if !no_forms() => {
                            let v: Vec<&str> = it.collect();
                            if let Some((g, cs)) = v.split_last() {
                                let cs: Option<Vec<char>> = cs.iter().map(|c| form_char(c)).collect();
                                match (kw, cs.as_deref()) {
                                    ("matoligature", Some(cs)) if cs.len() >= 2 => f.extra_ligatures.push((cs.to_vec(), g.to_string())),
                                    ("matobefore", Some(&[a, b])) => {
                                        f.before.insert((a, b), g.to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Sec::Kern => {
                    let a = l.split_ascii_whitespace().next().unwrap_or("");
                    let (start, end) = (l.as_ptr() as usize - base, l.as_ptr() as usize - base + l.len());
                    match groups.last_mut() {
                        Some(g) if g.0 == a => g.2 = end,
                        _ => groups.push((a, start, end)),
                    }
                }
                Sec::Chars => {
                    let cols: Vec<&str> = l.split('\t').collect();
                    if cols.len() < 2 {
                        continue;
                    }
                    let gname = cols[0].to_string();
                    if cols[1] == "\"" {
                        // ditto: alias of the previous glyph; an entry of
                        // its own, so grout writes the name asked for, as
                        // troff does (`one.oldstyle` for Alegreya's plain
                        // `one`), kerned as that glyph
                        if let Some(last) = f.glyphs.len().checked_sub(1) {
                            let of = f.canon[last];
                            let g = Glyph { name: gname.clone(), ..f.glyphs[of].clone() };
                            f.canon.push(of);
                            f.glyphs.push(g);
                            f.by_name.insert(gname, f.glyphs.len() - 1);
                        }
                        continue;
                    }
                    let mut metrics = cols[1].split(',').map(|v| v.parse::<i32>().unwrap_or(0));
                    let width = metrics.next().unwrap_or(0);
                    let height = metrics.next().unwrap_or(0);
                    let depth = metrics.next().unwrap_or(0);
                    let ps = cols.get(4).map(|s| s.to_string());
                    let uni = l
                        .split("-- ")
                        .nth(1)
                        .and_then(|u| u32::from_str_radix(u.split_whitespace().next()?, 16).ok());
                    let emit_name = if gname == "---" {
                        ps.clone().unwrap_or_default()
                    } else {
                        gname.clone()
                    };
                    let idx = f.glyphs.len();
                    f.canon.push(idx);
                    f.glyphs.push(Glyph { width, height, depth, name: emit_name });
                    if gname != "---" {
                        f.by_name.insert(gname, idx);
                    }
                    if let Some(ps) = ps {
                        f.by_ps.entry(ps).or_insert(idx);
                    }
                    if let Some(u) = uni {
                        f.by_uni.entry(u).or_insert(idx);
                    }
                }
            }
        }
        if let (Some(first), Some(last)) = (groups.first(), groups.last()) {
            let (from, to) = (first.1, last.2);
            f.kern_text = text[from..to].to_string();
            f.kern_spans = vec![Vec::new(); f.glyphs.len()];
            for (a, start, end) in groups {
                if let Some(ia) = f.lookup_name(a) {
                    f.kern_spans[f.canon[ia]].push(((start - from) as u32, (end - from) as u32));
                }
            }
        }
        f.kern_rows = (0..f.glyphs.len()).map(|_| OnceLock::new()).collect();
        f
    }

    /// the text a glyph stands for: its lowest code point, a ligature as
    /// its letters, a variant (`two.oldstyle`, `a.sc`, `f.t`) as its base
    /// glyph, a font's own ligature (`T_h.liga`, `u0066_006A`) as its
    /// parts; empty when unknown
    pub fn text_of(&self, glyph: usize) -> String {
        let glyph = self.canon[glyph];
        let cp = |g: usize| self.by_uni.iter().filter(|(_, &i)| i == g).map(|(&u, _)| u).min();
        let name = &self.glyphs[glyph].name;
        if cp(glyph).is_none() {
            let ps = self.by_ps.iter().find(|(_, &i)| i == glyph).map(|(n, _)| n);
            for n in std::iter::once(name).chain(ps) {
                let base = n.split('.').next().unwrap_or(n);
                if base.contains('_') {
                    let parts: Option<String> = base
                        .split('_')
                        .enumerate()
                        .map(|(i, p)| {
                            let hex = if i == 0 { p.strip_prefix('u') } else { Some(p) };
                            match hex.filter(|h| h.len() >= 4 && h.chars().all(|c| c.is_ascii_hexdigit())) {
                                Some(h) => u32::from_str_radix(h, 16).ok().and_then(char::from_u32),
                                None => cp(self.lookup_name(p)?).and_then(char::from_u32),
                            }
                        })
                        .collect();
                    if let Some(t) = parts {
                        return t;
                    }
                }
            }
        }
        let u = cp(glyph).or_else(|| {
            let base = name.split('.').next().filter(|b| !b.is_empty() && b.len() < name.len())?;
            cp(self.lookup_name(base)?)
        });
        match u {
            Some(0xFB00) => "ff".into(),
            Some(0xFB01) => "fi".into(),
            Some(0xFB02) => "fl".into(),
            Some(0xFB03) => "ffi".into(),
            Some(0xFB04) => "ffl".into(),
            Some(u) => char::from_u32(u).map(String::from).unwrap_or_default(),
            None => String::new(),
        }
    }

    /// look up a groff glyph name (`a`, `:a`, `em`, `one.oldstyle`, `u00E4`)
    pub fn lookup_name(&self, n: &str) -> Option<usize> {
        if let Some(&i) = self.by_name.get(n) {
            return Some(i);
        }
        if let Some(&i) = self.by_ps.get(n) {
            return Some(i);
        }
        if let Some(hex) = n.strip_prefix('u') {
            if hex.len() >= 4 && !hex.contains('_') {
                if let Ok(u) = u32::from_str_radix(hex, 16) {
                    return self.by_uni.get(&u).copied();
                }
            }
        }
        None
    }

    /// look up an input character
    pub fn lookup_char(&self, c: char) -> Option<usize> {
        if c.is_ascii_graphic() {
            if let Some(&i) = self.by_name.get(c.encode_utf8(&mut [0; 4]) as &str) {
                return Some(i);
            }
        }
        // glyphs that afmtodit only knows by their groff name `uXXXX`
        self.by_uni.get(&(c as u32)).copied().or_else(|| self.by_name.get(&format!("u{:04X}", c as u32)).copied())
    }

    /// the glyph an alias stands for (a glyph itself otherwise)
    pub fn canonical(&self, glyph: usize) -> usize {
        self.canon[glyph]
    }

    pub fn kern(&self, a: usize, b: usize) -> i32 {
        let a = self.canon[a];
        let row = self.kern_rows[a].get_or_init(|| self.kern_row(a));
        row.get(&(self.canon[b] as u32)).copied().unwrap_or(0)
    }

    /// the pairs with `a` (canonical) first; a pair given twice: the
    /// later one counts
    fn kern_row(&self, a: usize) -> FnvMap<u32, i32> {
        let mut row = FnvMap::default();
        for &(start, end) in self.kern_spans.get(a).map(Vec::as_slice).unwrap_or_default() {
            for l in self.kern_text[start as usize..end as usize].lines() {
                if l.starts_with('#') {
                    continue;
                }
                let mut it = l.split_ascii_whitespace();
                let (Some(_), Some(b), Some(k)) = (it.next(), it.next(), it.next()) else { continue };
                let (Some(ib), Ok(k)) = (self.lookup_name(b), k.parse::<i32>()) else { continue };
                row.insert(self.canon[ib] as u32, k);
            }
        }
        row
    }

    pub fn has_ligature(&self, l: &str) -> bool {
        self.ligatures.iter().any(|x| x == l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "name TestR\nspacewidth 198\nligatures fi fl 0\nkernpairs\nT a -40\nT u00E4 -30\ncharset\nspace\t198\t0\t32\tspace\na\t466,464,12\t0\t97\ta\t-- 0061\nT\t500\t2\t84\tT\t-- 0054\nhy\t380\t0\t45\thyphen\t-- 002D\n-\t\"\n:a\t466\t2\t228\tadieresis\t-- 00E4\nfi\t587\t2\t140\tfi\t-- FB01\n---\t510,507,7\t0\t384\ta.sc\n";

    #[test]
    fn parses_charset_aliases_and_kerns() {
        let f = Font::parse("TestR", SAMPLE);
        assert_eq!(f.space_width, 198);
        assert!(f.has_ligature("fi"));
        let a = f.lookup_char('a').unwrap();
        let t = f.lookup_char('T').unwrap();
        let ae = f.lookup_char('ä').unwrap();
        assert_eq!(f.glyphs[ae].name, ":a");
        assert_eq!(f.kern(t, a), -40);
        assert_eq!(f.kern(t, ae), -30);
        // an alias: its own name, the same glyph
        let (minus, hy) = (f.lookup_char('-').unwrap(), f.lookup_name("hy").unwrap());
        assert_eq!((f.glyphs[minus].name.as_str(), f.canonical(minus)), ("-", hy));
        assert_eq!(f.kern(t, minus), f.kern(t, hy));
        assert_eq!(f.glyphs[f.lookup_name("a.sc").unwrap()].name, "a.sc");
    }

    /// pairs read on demand: a first glyph in several groups, under an
    /// alias, with a comment between; a pair given twice counts as given
    /// last, as when every pair went into one table
    #[test]
    fn kerning_groups_read_on_demand() {
        let text = SAMPLE.replace(
            "kernpairs\nT a -40\nT u00E4 -30\n",
            "kernpairs\nT a -40\nT u00E4 -30\na T -5\n# a comment\nT a -45\nhy T -20\n- a -10\nunknown a -99\n",
        );
        let f = Font::parse("TestR", &text);
        let (a, t, ae) = (f.lookup_char('a').unwrap(), f.lookup_char('T').unwrap(), f.lookup_char('ä').unwrap());
        let hy = f.lookup_name("hy").unwrap();
        assert_eq!(f.kern(t, a), -45);
        assert_eq!(f.kern(t, ae), -30);
        assert_eq!(f.kern(a, t), -5);
        assert_eq!((f.kern(hy, t), f.kern(hy, a)), (-20, -10));
        assert_eq!(f.kern(f.lookup_char('-').unwrap(), a), -10);
        assert_eq!(f.kern(a, a), 0);
        // no kerning section at all
        let f = Font::parse("TestR", &SAMPLE.replace("kernpairs\nT a -40\nT u00E4 -30\n", ""));
        assert_eq!(f.kern(f.lookup_char('T').unwrap(), f.lookup_char('a').unwrap()), 0);
    }

    #[test]
    fn number_sign_is_a_glyph_in_the_charset() {
        let f = Font::parse("TestR", "# a comment\ncharset\n#\t500,717\t0\t35\tnumbersign\t-- 0023\nsh\t\"\n");
        let n = f.lookup_char('#').unwrap();
        assert_eq!(f.lookup_name("sh").map(|i| f.canonical(i)), Some(n));
    }

    #[test]
    fn scales_like_troff() {
        assert_eq!(scale(198, 11000), 2178);
        assert_eq!(scale(466, 11000), 5126);
    }
}
