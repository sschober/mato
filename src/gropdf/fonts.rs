//! groff's font descriptions (groff_font(5)) and the Type 1 fonts behind
//! them: where they are, the widths and names of their glyphs, the
//! encoding of the PDF font, and the text a glyph stands for

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;

use crate::bincache::{Reader, Writer};

/// widths in thousandths of an em, by code (0 to 256)
pub type GlyphMap = [u64; 257];

/// a table keyed by glyph name: built for every font of every run, where
/// std's SipHash is needless overhead
pub type NameMap<V> = crate::render::grout::font::FnvMap<String, V>;

/// a read-only table from glyph names to values, as the PDF writer
/// keeps it: the entries as the binary cache stores them, sorted by name
/// and found by binary search. A run looks up a hundred names of a few
/// thousand; putting all of them into a hash table took longer than the
/// rest of reading the font, and reading this one back is copying bytes.
pub struct NameTable<V> {
    /// the entries one after the other: name (length, bytes), value
    buf: Arc<[u8]>,
    /// where each entry starts, in the order of the names
    off: Arc<[u32]>,
    _v: PhantomData<fn() -> V>,
}

/// what a `NameTable` holds
pub trait TableValue: Sized {
    fn put(&self, w: &mut Writer);
    fn take(r: &mut Reader) -> Option<Self>;
}

impl TableValue for u8 {
    fn put(&self, w: &mut Writer) {
        w.u8(*self);
    }
    fn take(r: &mut Reader) -> Option<Self> {
        r.u8()
    }
}

impl TableValue for u16 {
    fn put(&self, w: &mut Writer) {
        w.bytes(&self.to_le_bytes());
    }
    fn take(r: &mut Reader) -> Option<Self> {
        Some(u16::from_le_bytes(r.bytes(2)?.try_into().ok()?))
    }
}

impl TableValue for u64 {
    fn put(&self, w: &mut Writer) {
        w.u64(*self);
    }
    fn take(r: &mut Reader) -> Option<Self> {
        r.u64()
    }
}

impl TableValue for String {
    fn put(&self, w: &mut Writer) {
        w.str(self);
    }
    fn take(r: &mut Reader) -> Option<Self> {
        r.string()
    }
}

impl<V> Clone for NameTable<V> {
    fn clone(&self) -> Self {
        NameTable { buf: self.buf.clone(), off: self.off.clone(), _v: PhantomData }
    }
}

impl<V> Default for NameTable<V> {
    fn default() -> Self {
        NameTable { buf: Arc::from([]), off: Arc::from([]), _v: PhantomData }
    }
}

impl<V: TableValue> NameTable<V> {
    /// the name of entry `i`: `off` holds only entries checked when the
    /// table was made
    fn key(&self, i: usize) -> &[u8] {
        let o = self.off[i] as usize;
        let n = u32::from_le_bytes(self.buf[o..o + 4].try_into().expect("four bytes")) as usize;
        &self.buf[o + 4..o + 4 + n]
    }

    pub fn get(&self, name: &str) -> Option<V> {
        let (mut lo, mut hi) = (0, self.off.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match self.key(mid).cmp(name.as_bytes()) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    let o = self.off[mid] as usize + 4 + name.len();
                    return V::take(&mut Reader::new(&self.buf[o..]));
                }
            }
        }
        None
    }

    pub fn write(&self, w: &mut Writer) {
        w.len(self.off.len());
        w.len(self.buf.len());
        w.bytes(&self.buf);
    }

    /// a table as `write` wrote it, every entry checked: the names in
    /// order, each value whole, nothing left over
    pub fn read(r: &mut Reader) -> Option<Self> {
        let n = r.len()?;
        let len = r.len()?;
        let buf = r.bytes(len)?;
        let mut e = Reader::new(buf);
        let mut off = Vec::with_capacity(n);
        let mut prev: Option<&[u8]> = None;
        for _ in 0..n {
            off.push(u32::try_from(e.pos()).ok()?);
            let k = e.len()?;
            let key = e.bytes(k)?;
            if prev.is_some_and(|p| p >= key) {
                return None;
            }
            prev = Some(key);
            V::take(&mut e)?;
        }
        (e.pos() == buf.len()).then(|| NameTable { buf: Arc::from(buf), off: off.into(), _v: PhantomData })
    }
}

impl<V: TableValue> From<NameMap<V>> for NameTable<V> {
    fn from(m: NameMap<V>) -> Self {
        let mut entries: Vec<(String, V)> = m.into_iter().collect();
        entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut w = Writer(Vec::new());
        let mut off = Vec::with_capacity(entries.len());
        for (k, v) in &entries {
            off.push(w.0.len() as u32);
            w.str(k);
            v.put(&mut w);
        }
        NameTable { buf: w.0.into(), off: off.into(), _v: PhantomData }
    }
}

/// code (0 to 255) to PostScript name
pub type FontEncoding = [Option<String>; 256];

/// a Type 1 font file, as it is embedded
#[derive(Clone)]
pub struct Type1FontData {
    pub data: Rc<Vec<u8>>,
    /// the clear text, up to the line `currentfile eexec`
    pub length1: usize,
    /// the encrypted part
    pub length2: usize,
    /// the zeros and `cleartomark` at the end
    pub length3: usize,
    pub font_name: String,
    pub font_bbox: [i64; 4],
    pub italic_angle: i64,
    /// PDF font flags
    pub flags: u32,
}

/// the lines of a file as Zig's `takeDelimiter('\n')` gives them: a final
/// newline ends the last line, it does not start an empty one
pub fn lines(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let data = data.strip_suffix(b"\n").unwrap_or(data);
    let mut rest = (!data.is_empty()).then_some(data);
    std::iter::from_fn(move || {
        let r = rest?;
        match memchr::memchr(b'\n', r) {
            Some(i) => {
                rest = Some(&r[i + 1..]);
                Some(&r[..i])
            }
            None => {
                rest = None;
                Some(r)
            }
        }
    })
}

/// an unsigned decimal number, nothing else
pub fn parse_uint(s: &[u8]) -> Option<u64> {
    if s.is_empty() || !s.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(s).ok()?.parse().ok()
}

/// a signed decimal number
pub fn parse_int(s: &[u8]) -> Option<i64> {
    let digits = s.strip_prefix(b"-").or_else(|| s.strip_prefix(b"+")).unwrap_or(s);
    parse_uint(digits)?;
    std::str::from_utf8(s).ok()?.parse().ok()
}

fn trim<'a>(s: &'a [u8], chars: &[u8]) -> &'a [u8] {
    let start = s.iter().position(|c| !chars.contains(c)).unwrap_or(s.len());
    let end = s.iter().rposition(|c| !chars.contains(c)).map_or(start, |e| e + 1);
    &s[start..end.max(start)]
}

fn lossy(s: &[u8]) -> String {
    String::from_utf8_lossy(s).into_owned()
}

/// the font descriptions' directories: those given with `-F` first, then
/// groff's
pub struct FontDirs {
    pub extra: Vec<PathBuf>,
}

const GROFF_BASES: [&str; 9] = [
    "/opt/homebrew/etc/groff/site-font",
    "/usr/local/etc/groff/site-font",
    "/etc/groff/site-font",
    "/usr/local/share/groff/site-font",
    "/usr/share/groff/site-font",
    "/opt/homebrew/share/groff/site-font",
    "/usr/share/groff/current/font",
    "/usr/local/share/groff/current/font",
    "/opt/homebrew/share/groff/current/font",
];

/// a charset line's fields: separated by a tab, or by two or more spaces
fn charset_fields(line: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 0;
    let len = line.len();
    let blank = |c: u8| c == b' ' || c == b'\t';
    while i < len && out.len() < 6 {
        while i < len && blank(line[i]) {
            i += 1;
        }
        if i >= len {
            break;
        }
        let start = i;
        while i < len {
            let c = line[i];
            if c == b'\t' || (c == b' ' && i + 1 < len && blank(line[i + 1])) {
                break;
            }
            i += 1;
        }
        out.push(&line[start..i]);
        while i < len && blank(line[i]) {
            i += 1;
        }
    }
    out
}

/// what one reading of a description gives for an embedded font
pub struct FontMaps {
    pub encoding: FontEncoding,
    /// groff name to code, for `C` commands
    pub name_map: NameMap<u8>,
    /// groff name to PostScript name, for glyphs above code 255
    pub high_glyphs: NameMap<String>,
    /// PostScript name to width, for glyphs above code 255
    pub high_widths: NameMap<u64>,
    /// PostScript name to its Unicode value (hex, `_` between the code
    /// points of a sequence), for /ToUnicode
    pub unicode: NameMap<String>,
}

impl FontMaps {
    pub fn empty() -> Self {
        FontMaps {
            encoding: std::array::from_fn(|_| None),
            name_map: Default::default(),
            high_glyphs: Default::default(),
            high_widths: Default::default(),
            unicode: Default::default(),
        }
    }
}

/// `FontMaps` as the PDF writer keeps them (see `NameTable`)
pub struct FontTables {
    pub encoding: FontEncoding,
    pub name_map: NameTable<u8>,
    pub high_glyphs: NameTable<String>,
    pub high_widths: NameTable<u64>,
    pub unicode: NameTable<String>,
}

impl FontTables {
    pub fn empty() -> Self {
        FontMaps::empty().into()
    }
}

impl From<FontMaps> for FontTables {
    fn from(m: FontMaps) -> Self {
        FontTables {
            encoding: m.encoding,
            name_map: m.name_map.into(),
            high_glyphs: m.high_glyphs.into(),
            high_widths: m.high_widths.into(),
            unicode: m.unicode.into(),
        }
    }
}

/// another name for a glyph read before; the first entry for a name wins
fn add_glyph_name(m: &mut FontMaps, name: &str, code: u64, ps: &str) {
    if code < 256 {
        m.name_map.entry(name.to_string()).or_insert(code as u8);
    } else if !ps.is_empty() && !m.high_glyphs.contains_key(name) {
        m.high_glyphs.insert(name.to_string(), ps.to_string());
    }
}

impl FontDirs {
    /// the path of a font's description
    pub fn locate(&self, name: &str) -> Option<PathBuf> {
        let groff = GROFF_BASES.iter().map(PathBuf::from);
        self.extra.iter().cloned().chain(groff).map(|b| b.join("devpdf").join(name)).find(|p| p.exists())
    }

    /// a description's bytes, read once per process: a font takes
    /// several readings (`font_maps`, `glyph_map`), and `matogrout -w`
    /// makes the PDF again on every write. A file rewritten on disk is
    /// read again.
    fn read(&self, name: &str) -> Result<std::sync::Arc<Vec<u8>>, String> {
        use std::sync::{Arc, Mutex, OnceLock};
        type Cache = Mutex<HashMap<PathBuf, (std::time::SystemTime, Arc<Vec<u8>>)>>;
        static CACHE: OnceLock<Cache> = OnceLock::new();
        let p = self.locate(name).ok_or("FontNotFound")?;
        let mtime = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
        let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        if let (Some(m), Some((cm, d))) = (mtime, cache.get(&p)) {
            if m == *cm {
                return Ok(d.clone());
            }
        }
        let d = Arc::new(std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?);
        if let Some(m) = mtime {
            cache.insert(p, (m, d.clone()));
        }
        Ok(d)
    }

    /// the charset lines of a description: those after the first line
    /// `charset`, found without going through the kerning pairs before it
    fn charset(data: &[u8]) -> impl Iterator<Item = &[u8]> {
        let start = if data.starts_with(b"charset\n") {
            Some(8)
        } else if let Some(i) = find(data, b"\ncharset\n") {
            Some(i + 9)
        } else {
            (data == b"charset" || data.ends_with(b"\ncharset")).then_some(data.len())
        };
        lines(start.map_or(&[][..], |s| &data[s..]))
    }

    /// the widths of the glyphs with a code
    pub fn glyph_map(&self, name: &str) -> Result<GlyphMap, String> {
        let data = self.read(name)?;
        let mut w = [0u64; 257];
        for line in Self::charset(&data) {
            let f = charset_fields(line);
            if f.len() < 5 || f[1] == b"\"" {
                continue;
            }
            let width = f[1].split(|&c| c == b',').next().unwrap_or_default();
            let width = parse_uint(width).ok_or("InvalidCharacter")?;
            let Some(code) = parse_uint(f[3]) else { continue };
            if code < 257 {
                w[code as usize] = width;
            }
        }
        Ok(w)
    }

    /// groff name to code, for fonts not embedded
    pub fn glyph_name_map(&self, name: &str) -> Result<NameTable<u8>, String> {
        let data = self.read(name)?;
        let mut map = NameMap::default();
        for line in Self::charset(&data) {
            if let Some((code, groff, _)) = parse_charset_line(line) {
                map.insert(lossy(groff), code);
            }
        }
        Ok(map.into())
    }

    /// code to PostScript name, the first for each code
    pub fn encoding(&self, name: &str) -> Result<FontEncoding, String> {
        let data = self.read(name)?;
        let mut enc: FontEncoding = std::array::from_fn(|_| None);
        for line in Self::charset(&data) {
            let Some((code, _, ps)) = parse_charset_line(line) else { continue };
            if !ps.is_empty() && enc[code as usize].is_none() {
                enc[code as usize] = Some(lossy(ps));
            }
        }
        Ok(enc)
    }

    /// encoding, names and Unicode values in one reading
    pub fn font_maps(&self, name: &str) -> Result<FontMaps, String> {
        let data = self.read(name)?;
        let mut m = FontMaps::empty();
        let mut prev_code: Option<u64> = None;
        let mut prev_ps = String::new();
        for line in Self::charset(&data) {
            let f = charset_fields(line);
            if f.len() == 2 && f[1] == b"\"" {
                if let Some(pc) = prev_code {
                    add_glyph_name(&mut m, &lossy(f[0]), pc, &prev_ps.clone());
                }
                continue;
            }
            if f.len() < 5 || f[1] == b"\"" {
                continue;
            }
            let ps = lossy(trim(f[4], b" \t\r"));
            if ps.is_empty() {
                continue;
            }
            // a glyph without a groff name (`---`) goes by its PostScript name
            let groff = if f[0] == b"---" { ps.clone() } else { lossy(f[0]) };
            let Some(code) = parse_int(f[3]) else { continue };
            if code < 0 {
                continue;
            }
            let code = code as u64;
            prev_code = Some(code);
            prev_ps = ps.clone();
            if code > 255 && !m.high_widths.contains_key(&ps) {
                if let Some(w) = parse_uint(f[1].split(|&c| c == b',').next().unwrap_or_default()) {
                    m.high_widths.insert(ps.clone(), w);
                }
            }
            // troff also finds a glyph by its Unicode value and writes the
            // name it was asked for: keep `uXXXX` from the `-- XXXX`
            if f.len() >= 6 && f[5].starts_with(b"-- ") {
                let hex = lossy(trim(&f[5][3..], b" \t\r"));
                if hex.len() >= 4 && !m.unicode.contains_key(&ps) {
                    m.unicode.insert(ps.clone(), hex.clone());
                }
                if hex.len() >= 4 && hex.len() <= 6 {
                    add_glyph_name(&mut m, &format!("u{hex}"), code, &ps);
                }
            }
            if code < 256 {
                let b = code as usize;
                if m.encoding[b].is_none() {
                    m.encoding[b] = Some(ps.clone());
                }
                m.name_map.entry(groff).or_insert(code as u8);
            } else {
                // leave out Unicode sequences (u0041_0306) and math names
                // (*A); a single code point (u276F) stays: troff writes it
                // for a character the font has under no other name
                let g = groff.as_bytes();
                let is_unicode = g.len() >= 5 && g[0] == b'u' && g[1..5].iter().all(u8::is_ascii_hexdigit);
                let is_math = g.len() >= 2 && g[0] == b'*';
                let single = is_unicode && g.len() <= 7 && !g.contains(&b'_');
                if (is_unicode && !single) || is_math {
                    continue;
                }
                m.high_glyphs.entry(groff).or_insert(ps);
            }
        }
        Ok(m)
    }

    /// `font_maps` and `glyph_map` of a description, from the binary
    /// cache when that is current (`crate::bincache`)
    pub fn font_tables(&self, name: &str) -> Result<(FontTables, Option<GlyphMap>), String> {
        let p = self.locate(name).ok_or("FontNotFound")?;
        let build = || Some((self.font_maps(name).ok()?.into(), self.glyph_map(name).ok()));
        crate::bincache::cached(&p, "gropdf", build, encode_tables, decode_tables).ok_or_else(|| format!("{}: cannot read", p.display()))
    }

    /// the description's `internalname`
    fn internal_name(&self, name: &str) -> Option<String> {
        let data = self.read(name).ok()?;
        for line in lines(&data) {
            if let Some(rest) = line.strip_prefix(b"internalname ") {
                return Some(lossy(trim(rest, b" \t\r")));
            }
            if trim(line, b" \t\r") == b"charset" {
                break;
            }
        }
        None
    }

    /// where Type 1 files are looked for
    fn type1_dirs(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = self.extra.iter().map(|b| b.join("devpdf")).collect();
        for base in ["/opt/homebrew/share/ghostscript", "/usr/local/share/ghostscript", "/usr/share/ghostscript"] {
            let Ok(rd) = std::fs::read_dir(base) else { continue };
            for e in rd.flatten() {
                if !e.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let c = Path::new(base).join(e.file_name()).join("Resource/Font");
                if c.exists() {
                    dirs.push(c);
                }
            }
            let c = Path::new(base).join("Resource/Font");
            if c.exists() {
                dirs.push(c);
            }
        }
        for p in [
            "/opt/homebrew/etc/groff/site-font/devpdf",
            "/usr/local/etc/groff/site-font/devpdf",
            "/etc/groff/site-font/devpdf",
            "/usr/local/share/groff/site-font/devpdf",
            "/usr/share/groff/site-font/devpdf",
            "/opt/homebrew/share/groff/site-font/devpdf",
        ] {
            if Path::new(p).exists() {
                dirs.push(p.into());
            }
        }
        for p in ["/usr/share/fonts/type1/gsfonts", "/usr/share/fonts/default/Type1", "/usr/local/share/fonts/ghostscript"] {
            dirs.push(p.into());
        }
        dirs
    }

    /// the Type 1 font for a groff font: by the file names Ghostscript
    /// gives the standard fonts, else by the description's internal name
    /// and the groff name, with `.pfa`, `.pfb` or no extension
    pub fn find_type1(&self, groff_name: &str, log: &super::Log) -> Option<Type1FontData> {
        let known = font_file_candidates(groff_name);
        let candidates: Vec<String> = if !known.is_empty() {
            known.iter().map(|s| (*s).to_string()).collect()
        } else if let Some(internal) = self.internal_name(groff_name) {
            vec![internal, groff_name.to_string()]
        } else {
            vec![groff_name.to_string()]
        };
        for dir in self.type1_dirs() {
            for name in &candidates {
                for ext in ["", ".pfa", ".pfb"] {
                    let path = dir.join(format!("{name}{ext}"));
                    let data = match std::fs::read(&path) {
                        Ok(d) => d,
                        Err(e) => {
                            if e.kind() != std::io::ErrorKind::NotFound {
                                log.warn(format_args!("warning: could not read font {}: {e}\n", path.display()));
                            }
                            continue;
                        }
                    };
                    match parse_type1(data) {
                        Ok(f) => return Some(f),
                        Err(e) => {
                            if ext.is_empty() {
                                log.dbg(format_args!("groff: skipping non-Type1 file {name}: {e}\n"));
                            } else {
                                log.warn(format_args!("warning: could not parse Type1 font {name}{ext}: {e}\n"));
                            }
                        }
                    }
                }
            }
        }
        None
    }
}

/// a charset line's code (0 to 255), groff name and PostScript name
fn parse_charset_line(line: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let f = charset_fields(line);
    if f.len() < 5 || f[1] == b"\"" {
        return None;
    }
    let ps = trim(f[4], b" \t\r");
    let code = parse_uint(f[3])?;
    if code > 255 {
        return None;
    }
    Some((code as u8, f[0], ps))
}

/// an encoding as a PDF /Differences array
#[must_use]
pub fn encoding_to_diffs(enc: &FontEncoding) -> String {
    let mut s = String::from("[");
    let mut any = false;
    for (code, name) in enc.iter().enumerate() {
        let Some(name) = name else { continue };
        if any {
            s.push(' ');
        }
        let _ = write!(s, "{code} /{name}");
        any = true;
    }
    s.push(']');
    s
}

/// the file names of the standard fonts, as Ghostscript has them
fn font_file_candidates(groff_name: &str) -> &'static [&'static str] {
    match groff_name {
        "TR" => &["NimbusRoman-Regular", "NimbusRomNo9L-Regu", "n021003l.pfb"],
        "TB" => &["NimbusRoman-Bold", "NimbusRomNo9L-Medi", "n021004l.pfb"],
        "TI" => &["NimbusRoman-Italic", "NimbusRomNo9L-ReguItal", "n021023l.pfb"],
        "TBI" => &["NimbusRoman-BoldItalic", "NimbusRomNo9L-MediItal", "n021024l.pfb"],
        "HR" | "H" => &["NimbusSans-Regular", "NimbusSanL-Regu", "n019003l.pfb"],
        "HB" => &["NimbusSans-Bold", "NimbusSanL-Bold", "n019004l.pfb"],
        "HI" => &["NimbusSans-Italic", "NimbusSans-Oblique", "NimbusSanL-ReguItal", "n019023l.pfb"],
        "HBI" => &["NimbusSans-BoldItalic", "NimbusSans-BoldOblique", "NimbusSanL-BoldItal", "n019024l.pfb"],
        "CR" => &["NimbusMonoPS-Regular", "NimbusMonL-Regu", "n022003l.pfb"],
        "CB" => &["NimbusMonoPS-Bold", "NimbusMonL-Bold", "n022004l.pfb"],
        "CI" => &["NimbusMonoPS-Italic", "NimbusMonL-ReguObli", "n022023l.pfb"],
        "CBI" => &["NimbusMonoPS-BoldItalic", "NimbusMonL-BoldObli", "n022024l.pfb"],
        "S" => &["StandardSymbolsPS", "StandardSymL", "s050000l.pfb"],
        "ZD" => &["D050000L", "Dingbats", "d050000l.pfb"],
        _ => &[],
    }
}

use super::{find, rfind};

/// a Type 1 font file: where its three parts begin, and what the PDF's
/// font descriptor needs from its header
pub fn parse_type1(data: Vec<u8>) -> Result<Type1FontData, String> {
    const EEXEC: &[u8] = b"currentfile eexec";
    let e = find(&data, EEXEC).ok_or("InvalidType1Font")?;
    let mut length1 = e + EEXEC.len();
    if data.get(length1) == Some(&b'\r') {
        length1 += 1;
    }
    if data.get(length1) == Some(&b'\n') {
        length1 += 1;
    }
    let cm = rfind(&data, b"cleartomark").ok_or("InvalidType1Font")?;
    // back over the zeros and line ends before cleartomark
    let mut zero_start = cm;
    let mut i = cm;
    while i > length1 {
        i -= 1;
        if matches!(data[i], b'0' | b'\n' | b'\r') {
            zero_start = i;
        } else {
            break;
        }
    }
    // the trailer has 512 zeros; more belong to the encrypted part (a hex
    // section can end in 0)
    let zeros = data[zero_start..cm].iter().filter(|&&c| c == b'0').count();
    let mut excess = zeros.saturating_sub(512);
    while excess > 0 && zero_start < cm {
        if data[zero_start] == b'0' {
            excess -= 1;
        }
        zero_start += 1;
    }
    let length3 = data.len() - zero_start;
    let length2 = data.len() - length1 - length3;
    let header = &data[..length1];
    let token_end = |s: &[u8]| s.iter().position(|c| b" \n\r\t".contains(c));

    let font_name = find(header, b"/FontName /")
        .and_then(|i| {
            let s = &header[i + 11..];
            token_end(s).map(|n| lossy(&s[..n]))
        })
        .unwrap_or_else(|| "Unknown".into());
    let default_bbox = [0, -200, 1000, 900];
    let font_bbox = (|| {
        let i = find(header, b"/FontBBox {")?;
        let s = &header[i + 11..];
        let end = find(s, b"}")?;
        let mut bbox = [0i64; 4];
        let mut n = 0;
        for tok in s[..end].split(|&c| c == b' ').filter(|t| !t.is_empty()) {
            if n >= 4 {
                break;
            }
            bbox[n] = parse_int(tok)?;
            n += 1;
        }
        (n == 4).then_some(bbox)
    })()
    .unwrap_or(default_bbox);
    let italic_angle = find(header, b"/ItalicAngle ")
        .and_then(|i| {
            let s = &header[i + 13..];
            let n = token_end(s)?;
            let s = &s[..n];
            let int = s.iter().position(|&c| c == b'.').map_or(s, |d| &s[..d]);
            Some(parse_int(int).unwrap_or(0))
        })
        .unwrap_or(0);
    let fixed = find(header, b"/isFixedPitch true").is_some();
    let italic = italic_angle.abs() > 5;
    let mut flags = 32;
    if fixed {
        flags |= 1;
    }
    if !fixed && !italic {
        flags |= 2;
    }
    if italic {
        flags |= 64;
    }
    Ok(Type1FontData { data: Rc::new(data), length1, length2, length3, font_name, font_bbox, italic_angle, flags })
}

/// the Unicode name of a groff glyph name, for a font that lists the glyph
/// under it (groff_char(7))
#[must_use]
pub fn glyph_unicode_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "cq" => "u2019",
        "oq" => "u2018",
        "lq" => "u201C",
        "rq" => "u201D",
        "bq" => "u201A",
        "Bq" => "u201E",
        "aq" => "u0027",
        "dq" => "u0022",
        "Fo" => "u00AB",
        "Fc" => "u00BB",
        "fo" => "u2039",
        "fc" => "u203A",
        "hy" => "u2010",
        "en" => "u2013",
        "em" => "u2014",
        "mi" => "u2212",
        "bu" => "u2022",
        "de" => "u00B0",
        "sc" => "u00A7",
        "dg" => "u2020",
        "dd" => "u2021",
        "ct" => "u00A2",
        "co" => "u00A9",
        "rg" => "u00AE",
        "tm" => "u2122",
        "ga" => "u0060",
        "ha" => "u005E",
        "ti" => "u007E",
        "rs" => "u005C",
        "sl" => "u002F",
        "pl" => "u002B",
        "eq" => "u003D",
        "mu" => "u00D7",
        "di" => "u00F7",
        "fi" => "uFB01",
        "fl" => "uFB02",
        "ff" => "uFB00",
        "Fi" => "uFB03",
        "Fl" => "uFB04",
        "ss" => "u00DF",
        _ => return None,
    })
}

/// the code of a groff name in StandardEncoding, for fonts without a name
/// map
#[must_use]
pub fn static_glyph_code(name: &str) -> Option<u8> {
    Some(match name {
        "fi" => 174,
        "fl" => 175,
        "hy" | "mi" => 45,
        "em" => 151,
        "en" => 150,
        "lq" => 170,
        "rq" => 186,
        "cq" => 169,
        "oq" => 96,
        "dq" => 34,
        "aq" => 39,
        "bu" => 0o267,
        "de" => 0o260,
        "sc" => 0o247,
        "dg" => 0o262,
        "dd" => 0o263,
        "ct" => 0o242,
        "rs" => 92,
        "sl" => 47,
        "pl" => 43,
        "eq" => 61,
        "mu" => 0o264,
        "**" => 42,
        _ => return None,
    })
}

fn push_utf16(out: &mut String, cp: u32) {
    if cp > 0xFFFF {
        let v = cp - 0x10000;
        let _ = write!(out, "{:04X}{:04X}", 0xD800 + (v >> 10), 0xDC00 + (v & 0x3FF));
    } else {
        let _ = write!(out, "{cp:04X}");
    }
}

/// the text a glyph stands for, as UTF-16BE hex digits for a /ToUnicode
/// CMap (`00660069` for fi), or None when unknown. A variant (`a.sc`)
/// stands for its base glyph, a ligature (`f_f_i`, `fi`) for its letters.
#[must_use]
pub fn glyph_text(unicode: &NameTable<String>, name: &str) -> Option<String> {
    const LETTERS: [&str; 7] = ["00660066", "00660069", "0066006C", "006600660069", "00660066006C", "00730074", "00730074"];
    let base = match name.find('.') {
        Some(0) | None => name,
        Some(d) => &name[..d],
    };
    let mut out = String::new();
    for part in base.split('_') {
        if part.is_empty() {
            continue;
        }
        let lig = match part {
            "ff" => Some("00660066"),
            "fi" => Some("00660069"),
            "fl" => Some("0066006C"),
            "ffi" => Some("006600660069"),
            "ffl" => Some("00660066006C"),
            "st" => Some("00730074"),
            _ => None,
        };
        if let Some(h) = lig {
            out.push_str(h);
            continue;
        }
        let mut four = false;
        let found;
        let hexes: &str = if let Some(h) = unicode.get(part) {
            found = h;
            &found
        } else if part.starts_with("uni") && part.len() >= 7 && (part.len() - 3) % 4 == 0 {
            four = true;
            &part[3..]
        } else if part.len() >= 5 && part.len() <= 7 && part.starts_with('u') {
            &part[1..]
        } else {
            return None;
        };
        let mut n = 0;
        for h in hexes.split(['_', ' ']) {
            if h.is_empty() {
                continue;
            }
            let step = if four { 4 } else { h.len() };
            let mut i = 0;
            while i < h.len() {
                let cp = u32::from_str_radix(h.get(i..h.len().min(i + step))?, 16).ok()?;
                // Zig's u21: up to 0x1FFFFF
                if cp > 0x1F_FFFF {
                    return None;
                }
                if (0xFB00..=0xFB06).contains(&cp) {
                    out.push_str(LETTERS[(cp - 0xFB00) as usize]);
                } else {
                    push_utf16(&mut out, cp);
                }
                n += 1;
                i += step;
            }
        }
        if n == 0 {
            return None;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// groff's devpdf names at 150, 151 and 192 to 255, where they differ
/// from StandardEncoding
const DIFFERENCES: [&str; 64] = [
    "Agrave", "Aacute", "Acircumflex", "Atilde", "Adieresis", "Aring", "AE", "Ccedilla", "Egrave", "Eacute",
    "Ecircumflex", "Edieresis", "Igrave", "Iacute", "Icircumflex", "Idieresis", "Eth", "Ntilde", "Ograve", "Oacute",
    "Ocircumflex", "Otilde", "Odieresis", "multiply", "Oslash", "Ugrave", "Uacute", "Ucircumflex", "Udieresis",
    "Yacute", "Thorn", "germandbls", "agrave", "aacute", "acircumflex", "atilde", "adieresis", "aring", "ae",
    "ccedilla", "egrave", "eacute", "ecircumflex", "edieresis", "igrave", "iacute", "icircumflex", "idieresis", "eth",
    "ntilde", "ograve", "oacute", "ocircumflex", "otilde", "odieresis", "divide", "oslash", "ugrave", "uacute",
    "ucircumflex", "udieresis", "yacute", "thorn", "ydieresis",
];

/// the glyph name of a code without an encoding of its own
#[must_use]
pub fn glyph_name_for_byte(b: u8) -> Option<&'static str> {
    match b {
        150 => Some("endash"),
        151 => Some("emdash"),
        192..=255 => Some(DIFFERENCES[(b - 192) as usize]),
        _ => STANDARD_ENCODING[b as usize],
    }
}

/// the standard name of `uniXXXX` (or `uXXXXX`), as far as groff's
/// encoding has one
#[must_use]
pub fn resolve_uni_glyph_name(name: &str) -> Option<&'static str> {
    let cp = if name.starts_with("uni") && name.len() == 7 {
        u32::from_str_radix(name.get(3..)?, 16).ok()?
    } else if name.starts_with('u') && name.len() == 6 {
        u32::from_str_radix(name.get(1..)?, 16).ok()?
    } else {
        return None;
    };
    if cp > 0x1F_FFFF {
        return None;
    }
    match cp {
        0..=255 => glyph_name_for_byte(cp as u8),
        0x2013 => Some("endash"),
        0x2014 => Some("emdash"),
        _ => None,
    }
}

/// Adobe StandardEncoding
#[rustfmt::skip]
pub(super) const STANDARD_ENCODING: [Option<&str>; 256] = [
    None, None, None, None, None, None, None, None,
    None, None, None, None, None, None, None, None,
    None, None, None, None, None, None, None, None,
    None, None, None, None, None, None, None, None,
    Some("space"), Some("exclam"), Some("quotedbl"), Some("numbersign"), Some("dollar"), Some("percent"), Some("ampersand"), Some("quoteright"),
    Some("parenleft"), Some("parenright"), Some("asterisk"), Some("plus"), Some("comma"), Some("hyphen"), Some("period"), Some("slash"),
    Some("zero"), Some("one"), Some("two"), Some("three"), Some("four"), Some("five"), Some("six"), Some("seven"),
    Some("eight"), Some("nine"), Some("colon"), Some("semicolon"), Some("less"), Some("equal"), Some("greater"), Some("question"),
    Some("at"), Some("A"), Some("B"), Some("C"), Some("D"), Some("E"), Some("F"), Some("G"),
    Some("H"), Some("I"), Some("J"), Some("K"), Some("L"), Some("M"), Some("N"), Some("O"),
    Some("P"), Some("Q"), Some("R"), Some("S"), Some("T"), Some("U"), Some("V"), Some("W"),
    Some("X"), Some("Y"), Some("Z"), Some("bracketleft"), Some("backslash"), Some("bracketright"), Some("asciicircum"), Some("underscore"),
    Some("quoteleft"), Some("a"), Some("b"), Some("c"), Some("d"), Some("e"), Some("f"), Some("g"),
    Some("h"), Some("i"), Some("j"), Some("k"), Some("l"), Some("m"), Some("n"), Some("o"),
    Some("p"), Some("q"), Some("r"), Some("s"), Some("t"), Some("u"), Some("v"), Some("w"),
    Some("x"), Some("y"), Some("z"), Some("braceleft"), Some("bar"), Some("braceright"), Some("asciitilde"), None,
    None, None, None, None, None, None, None, None,
    None, None, None, None, None, None, None, None,
    None, None, None, None, None, None, None, None,
    None, None, None, None, None, None, None, None,
    None, Some("exclamdown"), Some("cent"), Some("sterling"), Some("fraction"), Some("yen"), Some("florin"), Some("section"),
    Some("currency"), Some("quotesingle"), Some("quotedblleft"), Some("guillemotleft"), Some("guilsinglleft"), Some("guilsinglright"), Some("fi"), Some("fl"),
    None, Some("endash"), Some("dagger"), Some("daggerdbl"), Some("periodcentered"), None, Some("paragraph"), Some("bullet"),
    Some("quotesinglbase"), Some("quotedblbase"), Some("quotedblright"), Some("guillemotright"), Some("ellipsis"), Some("perthousand"), None, Some("questiondown"),
    None, Some("grave"), Some("acute"), Some("circumflex"), Some("tilde"), Some("macron"), Some("breve"), Some("dotaccent"),
    Some("dieresis"), None, Some("ring"), Some("cedilla"), None, Some("hungarumlaut"), Some("ogonek"), Some("caron"),
    Some("emdash"), None, None, None, None, None, None, None,
    None, None, None, None, None, None, None, None,
    None, Some("AE"), None, Some("ordfeminine"), None, None, None, None,
    Some("Lslash"), Some("Oslash"), Some("OE"), Some("ordmasculine"), None, None, None, None,
    None, Some("ae"), None, None, None, Some("dotlessi"), None, None,
    Some("lslash"), Some("oslash"), Some("oe"), Some("germandbls"), None, None, None, None,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_table_round_trip() {
        let m: NameMap<u64> = [("b", 2), ("a", 1), ("uni00E4", 228), ("", 0), ("zz", u64::MAX)].iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let t: NameTable<u64> = m.clone().into();
        let mut w = Writer(Vec::new());
        t.write(&mut w);
        let back = NameTable::<u64>::read(&mut Reader::new(&w.0)).expect("reads back");
        for (k, v) in &m {
            assert_eq!(t.get(k), Some(*v), "{k}");
            assert_eq!(back.get(k), Some(*v), "{k}");
        }
        assert_eq!(back.get("c"), None);
        assert_eq!(NameTable::<u64>::default().get("a"), None);
        // cut short anywhere: refused, never a panic
        for n in 0..w.0.len() {
            let mut r = Reader::new(&w.0[..n]);
            assert!(NameTable::<u64>::read(&mut r).is_none() || r.pos() < n, "cut at {n}");
        }
        // names out of order: refused
        let mut x = Writer(Vec::new());
        x.len(2);
        x.len(2 * (4 + 1 + 8));
        for k in ["b", "a"] {
            x.str(k);
            x.u64(0);
        }
        assert!(NameTable::<u64>::read(&mut Reader::new(&x.0)).is_none());
    }

    #[test]
    fn glyph_text_for_to_unicode() {
        let u: NameTable<String> = [("a", "0061"), ("two", "0032"), ("f", "0066"), ("i", "0069"), ("fi", "FB01"), ("adieresis", "00E4")]
            .iter()
            .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
            .collect::<NameMap<_>>()
            .into();
        for (name, want) in [
            ("a", "0061"),
            ("a.sc", "0061"),
            ("two.tosf", "0032"),
            ("fi", "00660069"),
            ("f_f_i.sc", "006600660069"),
            ("adieresis.sc", "00E4"),
            ("uni00E4", "00E4"),
            ("u1F600", "D83DDE00"),
        ] {
            assert_eq!(glyph_text(&u, name).as_deref(), Some(want), "{name}");
        }
        assert_eq!(glyph_text(&u, "nonesuch"), None);
    }

    #[test]
    fn a_hex_section_ending_in_0_keeps_its_last_digit() {
        let head = b"%!PS-AdobeFont-1.0: T\ncurrentfile eexec\n";
        let mut data = head.to_vec();
        data.extend_from_slice(b"ab0\n");
        for k in 0..8 * 65 {
            data.push(if k % 65 == 64 { b'\n' } else { b'0' });
        }
        data.extend_from_slice(b"cleartomark\n");
        let len = data.len();
        let f = parse_type1(data).unwrap();
        assert_eq!(f.length1, head.len());
        assert_eq!(f.length2, 3);
        assert_eq!(f.length3, len - head.len() - 3);
    }

    #[test]
    fn charset_fields_split_on_tabs_and_double_spaces() {
        assert_eq!(charset_fields(b"a\t466,464\t2\t97\ta\t-- 0061"), vec![&b"a"[..], b"466,464", b"2", b"97", b"a", b"-- 0061"]);
        assert_eq!(charset_fields(b"x  340,453 0  1  97  x").len(), 5);
        assert_eq!(glyph_name_for_byte(32), Some("space"));
        assert_eq!(glyph_name_for_byte(228), Some("adieresis"));
        assert_eq!(resolve_uni_glyph_name("uni00E4"), Some("adieresis"));
    }

    #[test]
    fn lines_like_zig() {
        assert_eq!(lines(b"a\nb\n").count(), 2);
        assert_eq!(lines(b"a\n\nb").count(), 3);
        assert_eq!(lines(b"").count(), 0);
    }
}

/// an OpenType font made by `matofont install` for a description `X`:
/// `X.otf`, the glyphs the description keeps, and `X.gid`, the values of
/// the PDF font descriptor and each glyph's name with its number
pub struct OtfFont {
    pub data: Rc<Vec<u8>>,
    pub font_name: String,
    /// CFF outlines (else TrueType)
    pub cff: bool,
    /// the face in a collection
    pub index: u32,
    pub bbox: [i64; 4],
    pub italic_angle: i64,
    pub ascent: i64,
    pub descent: i64,
    pub cap_height: i64,
    pub flags: u32,
    pub gids: NameTable<u16>,
}

/// read `X.gid` (see `OtfFont`)
pub fn parse_gid_map(text: &str, data: Rc<Vec<u8>>) -> Result<OtfFont, String> {
    let mut f = OtfFont {
        data,
        font_name: String::new(),
        cff: false,
        index: 0,
        bbox: [0; 4],
        italic_angle: 0,
        ascent: 0,
        descent: 0,
        cap_height: 0,
        flags: 32,
        gids: NameTable::default(),
    };
    let mut gids = NameMap::default();
    let mut lines = text.lines();
    let int = |v: &str| v.trim().parse::<i64>().map_err(|_| format!("not a number: {v}"));
    for l in lines.by_ref() {
        if l == "glyphs" {
            break;
        }
        let (k, v) = l.split_once(' ').ok_or_else(|| format!("bad line: {l}"))?;
        match k {
            "fontname" => f.font_name = v.to_string(),
            "outlines" => f.cff = v == "cff",
            "index" => f.index = int(v)? as u32,
            "bbox" => {
                let n: Vec<i64> = v.split_whitespace().map(int).collect::<Result<_, _>>()?;
                f.bbox = n.try_into().map_err(|_| "bbox: four numbers".to_string())?;
            }
            "italicangle" => f.italic_angle = int(v)?,
            "ascent" => f.ascent = int(v)?,
            "descent" => f.descent = int(v)?,
            "capheight" => f.cap_height = int(v)?,
            "flags" => f.flags = int(v)? as u32,
            _ => {}
        }
    }
    for l in lines {
        if let Some((name, g)) = l.rsplit_once(' ') {
            let g = g.parse::<u16>().map_err(|_| format!("bad glyph line: {l}"))?;
            gids.entry(name.to_string()).or_insert(g);
        }
    }
    f.gids = gids.into();
    if f.font_name.is_empty() {
        return Err("no fontname".into());
    }
    Ok(f)
}

impl FontDirs {
    /// the OpenType font next to a description, if `matofont install`
    /// made one
    pub fn find_opentype(&self, groff_name: &str, log: &super::Log) -> Option<OtfFont> {
        let desc = self.locate(groff_name)?;
        let otf = PathBuf::from(format!("{}.otf", desc.display()));
        let gid = PathBuf::from(format!("{}.gid", desc.display()));
        let data = std::fs::read(&otf).ok()?;
        let read = || {
            let text = std::fs::read_to_string(&gid).ok()?;
            parse_gid_map(&text, Rc::default()).map_err(|e| log.warn(format_args!("warning: {}: {e}\n", gid.display()))).ok()
        };
        let mut f = crate::bincache::cached(&gid, "gid", read, encode_otf, decode_otf)?;
        f.data = Rc::new(data);
        Some(f)
    }
}

/// an `OtfFont` without its data, for the binary cache
fn encode_otf(f: &OtfFont, w: &mut Writer) {
    w.str(&f.font_name);
    w.u8(f.cff as u8);
    w.u32(f.index);
    for v in f.bbox.into_iter().chain([f.italic_angle, f.ascent, f.descent, f.cap_height]) {
        w.u64(v as u64);
    }
    w.u32(f.flags);
    f.gids.write(w);
}

fn decode_otf(r: &mut Reader) -> Option<OtfFont> {
    let font_name = r.string()?;
    let cff = r.u8()? != 0;
    let index = r.u32()?;
    let mut v = [0i64; 8];
    for x in v.iter_mut() {
        *x = r.u64()? as i64;
    }
    let flags = r.u32()?;
    let gids = NameTable::read(r)?;
    let [b0, b1, b2, b3, italic_angle, ascent, descent, cap_height] = v;
    Some(OtfFont { data: Rc::default(), font_name, cff, index, bbox: [b0, b1, b2, b3], italic_angle, ascent, descent, cap_height, flags, gids })
}

fn encode_tables((m, widths): &(FontTables, Option<GlyphMap>), w: &mut Writer) {
    for e in &m.encoding {
        match e {
            Some(n) => {
                w.u8(1);
                w.str(n);
            }
            None => w.u8(0),
        }
    }
    m.name_map.write(w);
    m.high_glyphs.write(w);
    m.high_widths.write(w);
    m.unicode.write(w);
    match widths {
        Some(g) => {
            w.u8(1);
            for &x in g {
                w.u64(x);
            }
        }
        None => w.u8(0),
    }
}

fn decode_tables(r: &mut Reader) -> Option<(FontTables, Option<GlyphMap>)> {
    let mut encoding: FontEncoding = std::array::from_fn(|_| None);
    for e in encoding.iter_mut() {
        *e = match r.u8()? {
            0 => None,
            _ => Some(r.string()?),
        };
    }
    let name_map = NameTable::read(r)?;
    let high_glyphs = NameTable::read(r)?;
    let high_widths = NameTable::read(r)?;
    let unicode = NameTable::read(r)?;
    let widths = match r.u8()? {
        0 => None,
        _ => {
            let mut g = [0u64; 257];
            for x in g.iter_mut() {
                *x = r.u64()?;
            }
            Some(g)
        }
    };
    Some((FontTables { encoding, name_map, high_glyphs, high_widths, unicode }, widths))
}
