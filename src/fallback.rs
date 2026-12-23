//! Characters the document's font does not have, from another font of the
//! system: a letter of another script, an arrow, an emoji.
//!
//! The same typeface comes first (`mato fonts install` keeps only part of
//! Alegreya, the installed font has its Greek), then a list of families
//! that go with text or with code, then any other in alphabetical order,
//! so that a machine always gives the same page. Nothing is read before a
//! character is missing.
//!
//! Scripts that need shaping or run from right to left (Arabic, Hebrew,
//! Devanagari, …) are left out: their letters one after the other would be
//! wrong, not just plain.
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use ttf_parser::{GlyphId, Tag};
use svg2pdf::usvg::fontdb;

use crate::bincache::{Reader, Writer};
use crate::font::{Font, Glyph};

const SERIF: &[&str] = &["Noto Serif", "Source Serif 4", "DejaVu Serif", "STIX Two Text", "Times New Roman"];
const SANS: &[&str] = &["Noto Sans", "DejaVu Sans", "Helvetica Neue", "Arial"];
const CODE: &[&str] = &["Iosevka Curly Slab", "Noto Sans Mono", "DejaVu Sans Mono", "Menlo"];
const CJK_SERIF: &[&str] = &["Noto Serif CJK JP", "Noto Serif CJK SC", "Noto Serif CJK KR", "Hiragino Mincho ProN", "Songti SC"];
const CJK_SANS: &[&str] = &["Noto Sans CJK JP", "Noto Sans CJK SC", "Noto Sans CJK KR", "Hiragino Sans", "PingFang SC", "Apple SD Gothic Neo"];
const SYMBOLS: &[&str] = &["Noto Sans Math", "STIX Two Math", "Noto Sans Symbols 2", "Noto Sans Symbols", "Apple Symbols", "Symbola"];
const EMOJI: &[&str] = &["Noto Color Emoji", "Apple Color Emoji", "Noto Emoji"];

/// a face of the system
struct Face {
    family: String,
    ps_name: String,
    path: PathBuf,
    index: u32,
    weight: u16,
    italic: bool,
    /// the characters it has, as ranges; read when first asked for
    chars: OnceLock<Vec<(u32, u32)>>,
    font: OnceLock<Option<Loaded>>,
}

/// a face that is used, and its file
struct Loaded {
    font: Arc<Font>,
    data: Vec<u8>,
}

struct System {
    faces: Vec<Face>,
    /// the faces of each family, by its name
    families: std::collections::BTreeMap<String, Vec<usize>>,
}

/// a glyph found: its font, and its index there
pub type Found = (Arc<Font>, usize);

fn system() -> &'static System {
    static SYSTEM: OnceLock<System> = OnceLock::new();
    SYSTEM.get_or_init(|| {
        let mut faces = listed().unwrap_or_else(|| {
            let faces = scan();
            keep_list(&faces);
            faces
        });
        faces.sort_by(|a, b| (&a.family, &a.path, a.index).cmp(&(&b.family, &b.path, b.index)));
        let mut families = std::collections::BTreeMap::<String, Vec<usize>>::new();
        for (i, f) in faces.iter().enumerate() {
            families.entry(f.family.clone()).or_default().push(i);
        }
        System { faces, families }
    })
}

/// all faces of the system that mato can take a file of
fn scan() -> Vec<Face> {
    let db = crate::diagram::fonts();
    let faces = db.faces().filter(|f| f.stretch == fontdb::Stretch::Normal);
    faces
        .filter_map(|f| {
            let fontdb::Source::File(path) = &f.source else { return None };
            let (family, italic) = (f.families.first()?.0.clone(), f.style != fontdb::Style::Normal);
            Some(Face::new(family, f.post_script_name.clone(), path.clone(), f.index, f.weight.0, italic))
        })
        .collect()
}

/// where fonts are installed: a list is good as long as none of these
/// changed, nor any directory it has a font from
fn font_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let below_home = [".local/share/fonts", ".fonts", "Library/Fonts"].map(|d| home.join(d));
    let shared = ["/usr/share/fonts", "/usr/local/share/fonts", "/Library/Fonts", "/System/Library/Fonts"].map(PathBuf::from);
    below_home.into_iter().chain(shared).collect()
}

/// when a directory last changed, in nanoseconds; 0: there is none
fn changed(dir: &Path) -> u64 {
    let time = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
    time.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64)
}

const LIST: &[u8; 8] = b"MATOSYS1";

fn list_path() -> Option<PathBuf> {
    Some(crate::bincache::dir()?.join("system-fonts"))
}

/// the faces as the last run found them: looking into thousands of font
/// files takes a fifth of a second, after a start of the machine several
/// seconds
fn listed() -> Option<Vec<Face>> {
    let bytes = std::fs::read(list_path()?).ok()?;
    let r = &mut Reader::new(&bytes);
    if r.bytes(LIST.len())? != LIST {
        return None;
    }
    for _ in 0..r.len()? {
        let dir = PathBuf::from(r.str()?);
        if changed(&dir) != r.u64()? {
            return None;
        }
    }
    let mut faces = Vec::new();
    for _ in 0..r.len()? {
        faces.push(Face::new(r.string()?, r.string()?, PathBuf::from(r.str()?), r.u32()?, r.u32()? as u16, r.u8()? != 0));
    }
    (r.pos() == bytes.len()).then_some(faces)
}

fn keep_list(faces: &[Face]) {
    let Some(path) = list_path() else { return };
    let mut dirs: std::collections::BTreeSet<PathBuf> = font_dirs().into_iter().collect();
    for f in faces {
        dirs.extend(f.path.ancestors().skip(1).take(2).map(Path::to_path_buf));
    }
    // (a list of names that are not UTF-8 would not be found again)
    if dirs.iter().chain(faces.iter().map(|f| &f.path)).any(|p| p.to_str().is_none()) {
        return;
    }
    let mut w = Writer(Vec::new());
    w.bytes(LIST);
    w.len(dirs.len());
    for d in &dirs {
        w.str(&d.to_string_lossy());
        w.u64(changed(d));
    }
    w.len(faces.len());
    for f in faces {
        w.str(&f.family);
        w.str(&f.ps_name);
        w.str(&f.path.to_string_lossy());
        w.u32(f.index);
        w.u32(f.weight.into());
        w.u8(f.italic.into());
    }
    // (without the list the next run looks again)
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let _ = path.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(&tmp, w.0).and_then(|()| std::fs::rename(&tmp, &path));
}

/// whether mato can set the character at all if a font has it
#[must_use]
pub fn settable(c: char) -> bool {
    let shaped = matches!(u32::from(c),
        0x590..=0x8FF | 0x900..=0x109F | 0x1780..=0x18AF | 0x1A20..=0x1AAF | 0x1B00..=0x1BFF
        | 0xA800..=0xA82F | 0xA840..=0xABFF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFE | 0x10800..=0x11FFF);
    let private = matches!(u32::from(c), 0xE000..=0xF8FF | 0xF0000..);
    !(shaped || private || c.is_control())
}

/// Chinese and Japanese are written without spaces: a line may end between
/// two such characters
#[must_use]
pub fn breaks_between(a: char, b: char) -> bool {
    let wide = |c: char| matches!(u32::from(c), 0x2E80..=0x312F | 0x3190..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFF9F | 0x20000..=0x3FFFF);
    const NOT_FIRST: &str = "、。，．・：；？！ー々〻ゝゞヽヾ）］｝〉》」』】〕〗〙〟ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ.,:;!?)]}”’“»›…%-–—'\"";
    const NOT_LAST: &str = "（［｛〈《「『【〔〖〘〝([{„‚«‹'\"";
    (wide(a) || wide(b)) && !NOT_FIRST.contains(b) && !NOT_LAST.contains(a)
}

/// how many of the characters from the first on are one emoji: with its
/// skin tone, a flag's two letters, a family joined by U+200D; 1 for
/// anything else
#[must_use]
pub fn emoji_len(s: &[char]) -> usize {
    let flag = |c: Option<&char>| c.is_some_and(|c| matches!(u32::from(*c), 0x1F1E6..=0x1F1FF));
    if flag(s.first()) {
        return if flag(s.get(1)) { 2 } else { 1 };
    }
    let picture = |c: &char| u32::from(*c) >= 0x2190 || matches!(c, '©' | '®');
    let Some(first) = s.first() else { return 0 };
    let mut n = 1;
    while let Some(c) = s.get(n) {
        match u32::from(*c) {
            0xFE0F | 0x20E3 | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F => n += 1,
            0x200D if s.get(n + 1).is_some_and(picture) => n += 2,
            _ => break,
        }
    }
    let keycap = matches!(first, '0'..='9' | '#' | '*') && s[..n].contains(&'\u{20E3}');
    if picture(first) || keycap { n } else { 1 }
}

/// the glyph for `text` (a character, or an emoji of several), which
/// `like` does not have
#[must_use]
pub fn find(like: &Font, text: &str) -> Option<Found> {
    type Cache = Mutex<HashMap<(String, String), Option<Found>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let first = text.chars().next()?;
    if !settable(first) {
        return None;
    }
    let key = (like.ps_name.clone(), text.to_string());
    let cache = CACHE.get_or_init(Default::default);
    if let Some(f) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return f.clone();
    }
    let found = search(like, first, text);
    cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, found.clone());
    found
}

fn search(like: &Font, c: char, text: &str) -> Option<Found> {
    let sys = system();
    let several = text.chars().nth(1).is_some();
    let one = |i: usize| sys.faces[i].glyph(c, text);
    if several {
        // only a font with this very emoji
        return EMOJI.iter().filter_map(|f| sys.families.get(*f)).flatten().find_map(|&i| one(i));
    }
    let same = sys.faces.iter().position(|f| f.ps_name == like.ps_name);
    if let Some(g) = same.and_then(one) {
        return Some(g);
    }
    let name = like.ps_name.as_str();
    let code = like.flags & 1 != 0;
    let sans = code || ["Sans", "Roboto", "Inter"].iter().any(|n| name.contains(n));
    let bold = name.contains("Bold");
    let italic = like.italic_angle != 0;
    let mut order: Vec<&str> = Vec::new();
    if u32::from(c) >= 0x1F000 {
        order.extend(EMOJI);
    }
    if code {
        order.extend(CODE);
    }
    for list in if sans { [SANS, CJK_SANS, SERIF, CJK_SERIF] } else { [SERIF, CJK_SERIF, SANS, CJK_SANS] } {
        order.extend(list);
    }
    order.extend(SYMBOLS);
    order.extend(EMOJI);
    // fonts of icons put pictures where characters belong: last
    let (icons, others): (Vec<&str>, Vec<&str>) = sys.families.keys().map(String::as_str).partition(|n| n.contains("Awesome") || n.contains("Icon"));
    order.extend(others);
    order.extend(icons);
    order.into_iter().filter_map(|f| sys.families.get(f)).find_map(|faces| {
        // of a family the face most like the text's
        let away = |i: usize| {
            let f = &sys.faces[i];
            (f.italic != italic, f.weight.abs_diff(if bold { 700 } else { 400 }))
        };
        one(*faces.iter().min_by_key(|&&i| away(i))?)
    })
}

impl Face {
    fn new(family: String, ps_name: String, path: PathBuf, index: u32, weight: u16, italic: bool) -> Face {
        Face { family, ps_name, path, index, weight, italic, chars: OnceLock::new(), font: OnceLock::new() }
    }

    fn has(&self, c: char) -> bool {
        let chars = self.chars.get_or_init(|| coverage(&self.path, self.index).unwrap_or_default());
        let c = u32::from(c);
        let at = chars.partition_point(|r| r.1 < c);
        chars.get(at).is_some_and(|r| r.0 <= c)
    }

    fn glyph(&self, c: char, text: &str) -> Option<Found> {
        if !self.has(c) {
            return None;
        }
        let l = self.font.get_or_init(|| load(self)).as_ref()?;
        let face = ttf_parser::Face::parse(&l.data, self.index).ok()?;
        let id = if text.chars().nth(1).is_none() {
            face.glyph_index(c)?
        } else {
            let shaper = rustybuzz::Face::from_slice(&l.data, self.index)?;
            let mut buffer = rustybuzz::UnicodeBuffer::new();
            buffer.push_str(text);
            let out = rustybuzz::shape(&shaper, &[], buffer);
            // (what a font does not join comes out as several glyphs)
            let mut shown = out.glyph_infos().iter().zip(out.glyph_positions()).filter(|(_, p)| p.x_advance != 0);
            let (g, None) = (shown.next()?.0, shown.next()) else { return None };
            GlyphId(u16::try_from(g.glyph_id).ok().filter(|&g| g != 0)?)
        };
        // a color font has no outlines, and some have no picture mato can
        // use either
        let drawn = if l.font.pictures { png(&face, id).is_some() } else { face.glyph_bounding_box(id).is_some() };
        (drawn || c.is_whitespace()).then(|| (l.font.clone(), usize::from(id.0)))
    }
}

fn png<'a>(face: &'a ttf_parser::Face<'a>, id: GlyphId) -> Option<ttf_parser::RasterGlyphImage<'a>> {
    face.glyph_raster_image(id, 160).filter(|i| i.format == ttf_parser::RasterImageFormat::PNG && i.pixels_per_em > 0)
}

/// the characters of a face, from its cmap table alone: a system has
/// thousands of fonts, some of 20 MB
fn coverage(path: &Path, index: u32) -> Option<Vec<(u32, u32)>> {
    let mut f = File::open(path).ok()?;
    let mut read = |at: u64, n: usize| -> Option<Vec<u8>> {
        let mut b = Vec::new();
        f.seek(SeekFrom::Start(at)).ok()?;
        f.by_ref().take(n as u64).read_to_end(&mut b).ok()?;
        (b.len() == n).then_some(b)
    };
    let be = |b: &[u8]| b.iter().fold(0u64, |v, &x| v << 8 | u64::from(x));
    let start = if read(0, 4)? == b"ttcf" { be(&read(12 + 4 * u64::from(index), 4)?) } else { 0 };
    let n = be(&read(start + 4, 2)?) as usize;
    let tables = read(start + 12, n * 16)?;
    let t = tables.chunks_exact(16).find(|t| &t[..4] == b"cmap")?;
    let data = read(be(&t[8..12]), be(&t[12..16]) as usize)?;
    let mut all = Vec::new();
    for s in ttf_parser::cmap::Table::parse(&data)?.subtables.into_iter().filter(|s| s.is_unicode()) {
        s.codepoints(|c| all.push(c));
    }
    all.sort_unstable();
    let mut out: Vec<(u32, u32)> = Vec::new();
    for c in all {
        match out.last_mut() {
            Some(r) if c <= r.1 + 1 => r.1 = c,
            _ => out.push((c, c)),
        }
    }
    Some(out)
}

/// a face as the typesetter takes it: a glyph's index is its number in the
/// file, and it has no kerning, no ligatures and no names. None for one
/// that cannot be embedded.
fn load(f: &Face) -> Option<Loaded> {
    let data = std::fs::read(&f.path).ok()?;
    let face = ttf_parser::Face::parse(&data, f.index).ok()?;
    if face.permissions() == Some(ttf_parser::Permissions::Restricted) {
        return None;
    }
    let has = |t: &[u8; 4]| face.raw_face().table(Tag::from_bytes(t)).is_some();
    let cff = has(b"CFF ");
    let pictures = !cff && (has(b"CBDT") || has(b"sbix"));
    if !pictures {
        // a kind of font the subsetter does not know must not stop the
        // whole document later
        if !cff && !has(b"glyf") {
            return None;
        }
        let mut one = subsetter::GlyphRemapper::new();
        one.remap(1);
        subsetter::subset(&data, f.index, &one).ok()?;
    }
    let upm = i64::from(face.units_per_em()).max(1);
    let s = |v: i64| (v * 1000 / upm) as i32;
    let bb = face.global_bounding_box();
    let italic = face.italic_angle();
    let cap = s(face.capital_height().map_or(i64::from(face.ascender()) * 7 / 10, i64::from));
    let n = face.number_of_glyphs();
    let mut font = Font {
        name: f.ps_name.clone(),
        file: f.path.clone(),
        ps_name: f.ps_name.replace(char::is_whitespace, ""),
        cff,
        pictures,
        index: f.index,
        bbox: [bb.x_min, bb.y_min, bb.x_max, bb.y_max].map(|v| s(v.into())),
        italic_angle: italic.round() as i32,
        ascent: s(face.ascender().into()),
        descent: s(face.descender().into()),
        cap_height: cap,
        flags: u32::from(face.is_monospaced()) | 32 | if italic == 0.0 { 0 } else { 64 },
        space_width: 250,
        ..Font::default()
    };
    for id in 0..n {
        let width = s(face.glyph_hor_advance(GlyphId(id)).unwrap_or(0).into()) as i16;
        font.glyphs.push(Glyph { id, width, height: cap as i16, depth: 0 });
        font.names.push("");
        font.texts.push("");
    }
    font.set_kerns(Vec::new());
    Some(Loaded { font: Arc::new(font), data })
}

/// a font with the measures and the large signs that formulas need
pub struct MathFont {
    pub font: Arc<Font>,
    pub data: &'static [u8],
    pub index: u32,
    pub family: &'static str,
}

/// in this order, then any other
const MATH: &[&str] = &["STIX Two Math", "Libertinus Math", "TeX Gyre Termes Math", "TeX Gyre Pagella Math", "XITS Math", "Latin Modern Math", "Cambria Math", "Noto Sans Math"];

/// the font for formulas: `wanted`, if there is such a family with a MATH
/// table, else the one that `mato fonts install` has put there, else the
/// best the system has
#[must_use]
pub fn math(wanted: Option<&str>) -> Option<MathFont> {
    static OWN: OnceLock<Option<Face>> = OnceLock::new();
    if wanted.is_none_or(|w| w == MATH[0]) {
        let own = OWN.get_or_init(|| {
            let path = crate::data::dirs().into_iter().map(|d| d.join("math").join(crate::fontinstall::MATH_FILE)).find(|p| p.is_file())?;
            Some(Face::new(MATH[0].into(), "STIXTwoMath-Regular".into(), path, 0, 400, false))
        });
        if let Some(found) = own.as_ref().and_then(math_face) {
            return Some(found);
        }
    }
    let sys = system();
    let others = sys.families.keys().map(String::as_str).filter(|n| n.contains("Math"));
    wanted.into_iter().chain(MATH.iter().copied()).chain(others).filter_map(|f| sys.families.get(f)).flatten().find_map(|&i| math_face(&sys.faces[i]))
}

/// a face, if it has the measures for formulas
fn math_face(f: &'static Face) -> Option<MathFont> {
    let l = f.font.get_or_init(|| load(f)).as_ref()?;
    ttf_parser::Face::parse(&l.data, f.index).ok()?.tables().math?.constants?;
    Some(MathFont { font: l.font.clone(), data: &l.data, index: f.index, family: &f.family })
}

/// a glyph of a color font as a picture
pub struct Picture {
    /// a one-page PDF
    pub path: String,
    /// its left edge and how far its lower edge is above the baseline, its
    /// width and height, in thousandths of an em
    pub at: [i32; 4],
}

/// the picture of glyph `id`, kept in the cache directory
pub fn picture(font: &Font, id: u16) -> Result<Picture, String> {
    let data = std::fs::read(&font.file).map_err(|e| format!("{}: {e}", font.file.display()))?;
    let face = ttf_parser::Face::parse(&data, font.index).map_err(|e| format!("{}: {e}", font.name))?;
    let img = png(&face, GlyphId(id)).ok_or_else(|| format!("{} has no picture {id}", font.name))?;
    let dir = crate::bincache::dir().unwrap_or_else(std::env::temp_dir);
    let path = dir.join(format!("{}.{id}.png", font.ps_name));
    if std::fs::metadata(&path).map(|m| m.len()).ok() != Some(img.data.len() as u64) {
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&tmp, img.data))
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    let em = |v: i32| v * 1000 / i32::from(img.pixels_per_em);
    let at = [em(img.x.into()), em(img.y.into()), em(img.width.into()), em(img.height.into())];
    Ok(Picture { path: crate::raster::to_pdf(&path.to_string_lossy())?, at })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_emoji_of_several_characters() {
        let n = |s: &str| emoji_len(&s.chars().collect::<Vec<_>>());
        assert_eq!(["🍅!", "👍🏽x", "🇩🇪🇫🇷", "👨‍👩‍👧 ", "❤️a", "1️⃣2", "12", "a\u{200d}b", ""].map(n), [1, 2, 2, 5, 2, 3, 1, 1, 0]);
    }

    #[test]
    fn lines_break_between_han_characters_but_not_before_a_full_stop() {
        assert!(breaks_between('日', '本') && breaks_between('F', 'の'));
        assert!(!breaks_between('本', '。') && !breaks_between('「', '日') && !breaks_between('a', 'b') && !breaks_between('한', '국'));
    }

    #[test]
    fn no_letters_of_scripts_that_need_shaping() {
        assert!("λ⇒日한🍅Ж".chars().all(settable));
        assert!(!"שعक\u{e0b0}\u{7}".chars().any(settable));
    }

    #[test]
    fn coverage_agrees_with_the_font() {
        let Some(f) = system().faces.first() else { return };
        let data = std::fs::read(&f.path).unwrap();
        let face = ttf_parser::Face::parse(&data, f.index).unwrap();
        for c in "aÄλЖ⇒日🍅".chars() {
            assert_eq!(f.has(c), face.glyph_index(c).is_some(), "{c} in {}", f.ps_name);
        }
    }
}
