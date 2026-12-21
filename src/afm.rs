//! groff font descriptions (groff_font(5)) from font metrics in the
//! Adobe Font Metrics format, for `matogrout` and `mato::gropdf`, so that
//! making a font needs no groff installation.
//!
//! The descriptions are the ones groff's tool for this, afmtodit, makes,
//! for the options mato uses (`-e`, `-i`, `-m`, `-n`, `-k`, `-s`, `-w`,
//! `-x`, `-f`): its behaviour is described in afmtodit(1), and the details
//! the manual leaves open were found by comparing outputs for some 2,600
//! fonts and option sets. This module shares no code with afmtodit.
//! The descriptions are the same byte for byte; only which glyphs sharing
//! a Unicode name are warned about differs.
//!
//! The names of glyphs follow the Adobe Glyph List specification: a name
//! the map file does not know becomes `u` and its code points, each
//! decomposed into its canonical parts (`Aring` -> `u0041_030A`). The two
//! tables this needs (`agl.txt`, `decomposed.txt`) and the map and
//! encoding files are data in `data/afm/` (see `Tables`).
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// glyph name -> code points (`agl.txt`: hex, `_` between them) and code
/// point -> canonical decomposition (`decomposed.txt`)
pub struct Tables {
    pub agl: HashMap<String, String>,
    pub decomposed: HashMap<String, String>,
}

impl Tables {
    pub fn parse(agl: &str, decomposed: &str) -> Tables {
        Tables { agl: two_columns(agl), decomposed: two_columns(decomposed) }
    }

    /// reads `agl.txt` and `decomposed.txt` from `dir`
    pub fn load(dir: &Path) -> std::io::Result<Tables> {
        let agl = std::fs::read_to_string(dir.join("agl.txt"))?;
        let decomposed = std::fs::read_to_string(dir.join("decomposed.txt"))?;
        Ok(Tables::parse(&agl, &decomposed))
    }
}

/// the first two words of every line that is no comment
fn two_columns(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            Some((w.next()?.to_string(), w.next()?.to_string()))
        })
        .collect()
}

/// what the device description (DESC) says about units
pub struct Desc {
    pub res: f64,
    pub unitwidth: f64,
    pub sizescale: f64,
}

impl Default for Desc {
    /// groff's devpdf
    fn default() -> Self {
        Desc { res: 72000.0, unitwidth: 1000.0, sizescale: 1000.0 }
    }
}

impl Desc {
    pub fn parse(text: &str) -> Desc {
        let mut d = Desc::default();
        for line in text.lines() {
            let mut w = line.split_whitespace();
            let (Some(key), Some(value)) = (w.next(), w.next()) else { continue };
            let v = leading_number(value);
            match key {
                "res" => d.res = v,
                "unitwidth" => d.unitwidth = v,
                "sizescale" => d.sizescale = v,
                "charset" => break,
                _ => {}
            }
        }
        d
    }
}

/// the options of afmtodit that change the description
#[derive(Default)]
pub struct Options {
    /// `-e`: the encoding file's text and its file name
    pub encoding: Option<(String, String)>,
    /// `-i n`: italic corrections, n thousandths of an em beyond the glyph
    pub italic: Option<f64>,
    /// `-m`: no negative left italic correction
    pub math: bool,
    /// `-n`: no ligatures
    pub no_ligatures: bool,
    /// `-k`: no kerning
    pub no_kerning: bool,
    /// `-s`: a special font
    pub special: bool,
    /// `-w n`: the width of a space
    pub space_width: Option<f64>,
    /// `-x`: no names from the Adobe Glyph List
    pub no_unicode: bool,
    /// `-f name`: the internal name
    pub internal_name: Option<String>,
}

/// the number a string starts with (`12.5pt` -> 12.5, `x` -> 0)
fn leading_number(s: &str) -> f64 {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut end = 0;
    let mut seen_digit = false;
    let mut seen_point = false;
    while end < b.len() {
        match b[end] {
            b'+' | b'-' if end == 0 => {}
            b'0'..=b'9' => seen_digit = true,
            b'.' if !seen_point => seen_point = true,
            b'e' | b'E' if seen_digit => {
                // an exponent only when digits follow
                let mut k = end + 1;
                if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
                    k += 1;
                }
                if k < b.len() && b[k].is_ascii_digit() {
                    end = k;
                    while end < b.len() && b[end].is_ascii_digit() {
                        end += 1;
                    }
                }
                break;
            }
            _ => break,
        }
        end += 1;
    }
    s[..end].parse().unwrap_or(0.0)
}

/// C's `printf("%g", v)`: six significant digits, no trailing zeros,
/// exponent form below 1e-4 and from 1e6
pub(crate) fn g(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if !v.is_finite() {
        return if v.is_nan() { "nan".into() } else if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let sci = format!("{v:.5e}");
    let (mantissa, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let strip = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (-4..6).contains(&exp) {
        let decimals = (5 - exp).max(0) as usize;
        strip(&format!("{v:.decimals$}"))
    } else {
        format!("{}e{}{:02}", strip(mantissa), if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

/// a glyph of the AFM file
#[derive(Clone, Default)]
struct Glyph {
    name: String,
    code: i64,
    width: f64,
    /// llx, lly, urx, ury
    bbox: [f64; 4],
}

/// what an AFM file says
#[derive(Default)]
struct Metrics {
    font_name: Option<String>,
    full_name: Option<String>,
    family_name: Option<String>,
    version: Option<String>,
    italic_angle: f64,
    glyphs: Vec<Glyph>,
    kerning: Vec<(String, String, f64)>,
    /// set by hand in the AFM file (see afmtodit(1))
    italic_correction: HashMap<String, f64>,
    left_italic_correction: HashMap<String, f64>,
    subscript_correction: HashMap<String, f64>,
}

impl Metrics {
    fn read(text: &str) -> Metrics {
        let mut m = Metrics::default();
        let rest = |line: &str| line.split_once(char::is_whitespace).map(|(_, r)| r.trim().to_string());
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            let mut words = line.split_whitespace();
            let Some(key) = words.next() else { continue };
            match key {
                "FontName" => m.font_name = words.next().map(str::to_string),
                "FullName" => m.full_name = rest(line),
                "FamilyName" => m.family_name = rest(line),
                "Version" => m.version = rest(line),
                "ItalicAngle" => m.italic_angle = words.next().map_or(0.0, leading_number),
                "C" | "CH" => {
                    if let Some(g) = char_metrics(line) {
                        m.glyphs.push(g);
                    }
                }
                "KPX" => {
                    let w: Vec<&str> = words.collect();
                    if w.len() >= 3 {
                        m.kerning.push((w[0].to_string(), w[1].to_string(), leading_number(w[2])));
                    }
                }
                "italicCorrection" | "leftItalicCorrection" | "subscriptCorrection" => {
                    let w: Vec<&str> = words.collect();
                    if w.len() >= 2 {
                        let table = match key {
                            "italicCorrection" => &mut m.italic_correction,
                            "leftItalicCorrection" => &mut m.left_italic_correction,
                            _ => &mut m.subscript_correction,
                        };
                        table.insert(w[0].to_string(), leading_number(w[1]));
                    }
                }
                _ => {}
            }
        }
        m
    }
}

/// `C 65 ; WX 722 ; N A ; B 15 0 706 674 ;`
fn char_metrics(line: &str) -> Option<Glyph> {
    let mut g = Glyph::default();
    let mut named = false;
    for part in line.split(';') {
        let mut w = part.split_whitespace();
        match w.next() {
            Some("C") => g.code = w.next().map_or(-1.0, leading_number) as i64,
            Some("CH") => {
                let hex = w.next().unwrap_or("").trim_matches(|c| c == '<' || c == '>');
                g.code = i64::from_str_radix(hex, 16).unwrap_or(-1);
            }
            Some("WX") | Some("W0X") => g.width = w.next().map_or(0.0, leading_number),
            Some("N") => {
                if let Some(n) = w.next() {
                    g.name = n.to_string();
                    named = true;
                }
            }
            Some("B") => {
                for (i, v) in w.take(4).enumerate() {
                    g.bbox[i] = leading_number(v);
                }
            }
            _ => {}
        }
    }
    named.then_some(g)
}

/// a value in thousandths of an em as the description writes it: scaled
/// to the unit width, rounded half away from zero
fn units(v: f64, desc: &Desc) -> i64 {
    let x = v * desc.unitwidth / 1000.0;
    if x < 0.0 { (x - 0.5).ceil() as i64 } else { (x + 0.5).floor() as i64 }
}

/// the map file: PostScript glyph name -> groff names, in the file's order.
/// A glyph the Adobe Glyph List gives one code point C also stands for
/// `uniC` and `uC`, the names other fonts use for it.
fn read_map(
    map: &str,
    t: &Tables,
    glyphs: &HashMap<&str, &Glyph>,
    warn: &mut dyn FnMut(String),
) -> HashMap<String, Vec<String>> {
    let mut names: HashMap<String, Vec<String>> = HashMap::new();
    let mut spelled: Vec<(String, String)> = Vec::new();
    for line in map.lines().filter(|l| !l.starts_with('#')) {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() != 2 {
            continue;
        }
        let (ps, groff) = (w[0], w[1]);
        if ps == "space" || groff == "space" {
            warn(format!("map file: '{ps} {groff}': the space cannot be mapped"));
            continue;
        }
        names.entry(ps.to_string()).or_default().push(groff.to_string());
        if let Some(cp) = t.agl.get(ps).filter(|c| c.len() == 4) {
            for alias in [format!("uni{cp}"), format!("u{cp}")] {
                spelled.push((alias, ps.to_string()));
            }
        }
    }
    for (alias, ps) in spelled {
        if names.contains_key(&alias) {
            continue;
        }
        let groff = names[&ps].clone();
        if glyphs.contains_key(alias.as_str()) && glyphs.contains_key(ps.as_str()) {
            warn(format!("AGL name '{ps}' already mapped to groff name '{}'; ignoring AGL name '{alias}'", groff[0]));
        }
        names.insert(alias, groff);
    }
    names
}

/// the code points a glyph name stands for (Adobe Glyph List
/// specification); none for a name it does not cover
fn code_points(name: &str, t: &Tables) -> Vec<String> {
    let base = name.split('.').next().unwrap_or("");
    let hex = |s: &str| s.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b));
    let scalar = |v: u32| v <= 0xD7FF || (0xE000..=0x10FFFF).contains(&v);
    let mut out = Vec::new();
    for part in base.split('_') {
        if let Some(cps) = t.agl.get(part) {
            out.extend(cps.split('_').map(str::to_string));
        } else if let Some(h) = part.strip_prefix("uni").filter(|h| !h.is_empty() && h.len() % 4 == 0 && hex(h)) {
            let quads: Vec<&str> = (0..h.len() / 4).map(|i| &h[4 * i..4 * i + 4]).collect();
            if quads.iter().all(|q| scalar(u32::from_str_radix(q, 16).unwrap())) {
                out.extend(quads.iter().map(|q| q.to_string()));
            }
        } else if let Some(h) = part.strip_prefix('u').filter(|h| (4..=6).contains(&h.len()) && hex(h)) {
            if scalar(u32::from_str_radix(h, 16).unwrap()) {
                out.push(h.to_string());
            }
        }
    }
    out
}

/// groff's name for a glyph the map file does not know: `u` and its code
/// points, each decomposed (`u0041_030A`)
fn unicode_name(name: &str, t: &Tables) -> Option<String> {
    if name.contains('.') {
        return None;
    }
    let parts: Vec<String> = code_points(name, t)
        .iter()
        .map(|cp| t.decomposed.get(cp).cloned().unwrap_or_else(|| cp.clone()))
        .collect();
    (!parts.is_empty()).then(|| format!("u{}", parts.join("_")))
}

/// remembers that glyph `gname` got the Unicode name `u`; warns when
/// another glyph had it, unless `gname` is only that glyph's code points
/// spelled `uniXXXX` or `uXXXX`
fn note_unicode_name(
    owner: &mut HashMap<String, (String, Vec<String>)>,
    u: &str,
    gname: &str,
    t: &Tables,
    warn: &mut dyn FnMut(String),
) {
    let cps = code_points(gname, t);
    match owner.get(u) {
        Some((first, first_cps)) => {
            let spelled = gname.starts_with('u') && !t.agl.contains_key(gname) && *first_cps == cps;
            if !spelled {
                warn(format!("both {first} and {gname} map to {u}"));
            }
        }
        None => {
            owner.insert(u.to_string(), (gname.to_string(), cps));
        }
    }
}

/// the ligatures groff knows (groff name, PostScript name), in the order a
/// description lists them
const LIGATURES: [(&str, &str); 5] = [("ff", "ff"), ("ffi", "ffi"), ("ffl", "ffl"), ("fi", "fi"), ("fl", "fl")];

/// the font description for the metrics in `afm` (an AFM file's text),
/// named `name`, with `header` (comment lines) on top
#[allow(clippy::too_many_arguments)]
pub fn convert(
    afm: &str,
    map: &str,
    name: &str,
    header: &[String],
    desc: &Desc,
    opt: &Options,
    t: &Tables,
    warn: &mut dyn FnMut(String),
) -> String {
    let m = Metrics::read(afm);
    let by_name: HashMap<&str, &Glyph> = m.glyphs.iter().map(|g| (g.name.as_str(), g)).collect();
    let mapped = read_map(map, t, &by_name, warn);

    // codes: the encoding file's, else the AFM file's; the other glyphs
    // after the highest, in the order of their names (with -x they stay
    // out of the charset, but kerning and ligatures still use them). A
    // glyph may have more than one code.
    let mut codes: Vec<(i64, String)> = Vec::new();
    match &opt.encoding {
        Some((enc, _)) => {
            for line in enc.lines().filter(|l| !l.starts_with('#')) {
                let w: Vec<&str> = line.split_whitespace().collect();
                if w.len() == 2 && by_name.contains_key(w[0]) {
                    let code = leading_number(w[1]);
                    if code >= 0.0 {
                        codes.push((code as i64, w[0].to_string()));
                    }
                }
            }
        }
        None => {
            for g in m.glyphs.iter().filter(|g| g.code >= 0) {
                codes.push((g.code, g.name.clone()));
            }
        }
    }
    if !opt.no_unicode {
        let coded: HashSet<&str> = codes.iter().map(|(_, n)| n.as_str()).collect();
        let mut rest: Vec<&str> = m.glyphs.iter().map(|g| g.name.as_str()).filter(|n| !coded.contains(n)).collect();
        rest.sort_unstable();
        rest.dedup();
        let mut next = codes.iter().map(|(c, _)| *c).max().map_or(256, |c| (c + 1).max(256));
        let rest: Vec<(i64, String)> = rest
            .into_iter()
            .map(|n| {
                next += 1;
                (next - 1, n.to_string())
            })
            .collect();
        codes.extend(rest);
    }

    // groff names of each glyph
    let mut names: HashMap<&str, Vec<String>> = HashMap::new();
    // a Unicode name -> the first glyph with it and its code points
    let mut unicode_owner: HashMap<String, (String, Vec<String>)> = HashMap::new();
    let mut all: Vec<&String> = m.glyphs.iter().map(|g| &g.name).collect();
    all.sort_unstable();
    all.dedup();
    for gname in all {
        // the space has its own line in the charset, but kerns as u0020
        let list = match mapped.get(gname) {
            Some(l) => l.clone(),
            None if opt.no_unicode => Vec::new(),
            None => match unicode_name(gname, t) {
                Some(u) => {
                    note_unicode_name(&mut unicode_owner, &u, gname, t, warn);
                    vec![u]
                }
                None => Vec::new(),
            },
        };
        names.insert(gname.as_str(), list);
    }

    let mut o = String::new();
    for h in header {
        o.push_str(h);
        o.push('\n');
    }
    for (key, value) in [("FullName", &m.full_name), ("Version", &m.version), ("FamilyName", &m.family_name)] {
        if let Some(v) = value {
            o.push_str(&format!("#   {key} {v}\n"));
        }
    }
    o.push('\n');
    o.push_str(&format!("name {name}\n"));
    if let Some(n) = opt.internal_name.as_ref().or(m.font_name.as_ref()) {
        o.push_str(&format!("internalname {n}\n"));
    }
    if opt.special {
        o.push_str("special\n");
    }
    if m.italic_angle != 0.0 {
        o.push_str(&format!("slant {}\n", g(-m.italic_angle)));
    }
    let space = opt.space_width.or_else(|| by_name.get("space").map(|g| g.width));
    if let Some(w) = space {
        o.push_str(&format!("spacewidth {}\n", units(w, desc)));
    }
    if let Some((_, file)) = &opt.encoding {
        o.push_str(&format!("encoding {}\n", file.rsplit('/').next().unwrap_or(file)));
    }
    if !opt.no_ligatures {
        let present: Vec<&str> =
            LIGATURES.iter().filter(|(_, ps)| names.get(ps).is_some_and(|l| !l.is_empty())).map(|(lig, _)| *lig).collect();
        if !present.is_empty() {
            o.push_str(&format!("ligatures {} 0\n", present.join(" ")));
        }
    }

    if !opt.no_kerning {
        let mut kerns = String::new();
        for (a, b, v) in m.kerning.iter().filter(|k| k.2 != 0.0) {
            let (Some(na), Some(nb)) = (names.get(a.as_str()), names.get(b.as_str())) else { continue };
            for x in na {
                for y in nb {
                    kerns.push_str(&format!("{x} {y} {}\n", units(*v, desc)));
                }
            }
        }
        if !m.kerning.is_empty() {
            o.push_str("\nkernpairs\n");
            o.push_str(&kerns);
        }
    }

    o.push_str("\ncharset\n");
    o.push_str(&charset(&m, codes, &names, desc, opt, t));
    o
}

/// the charset section: a line per glyph by code, then its other names
fn charset(
    m: &Metrics,
    mut by_code: Vec<(i64, String)>,
    names: &HashMap<&str, Vec<String>>,
    desc: &Desc,
    opt: &Options,
    t: &Tables,
) -> String {
    let by_name: HashMap<&str, &Glyph> = m.glyphs.iter().map(|g| (g.name.as_str(), g)).collect();
    let height = |n: &str| by_name.get(n).map(|g| g.bbox[3]);
    let depth = |n: &str| by_name.get(n).map(|g| -g.bbox[1]);

    // a glyph reaching up to `t` has an ascender; one reaching down to the
    // shortest descender of g, j, p, q, y a descender, but only a font
    // with both g and j is trusted to have descenders: in another one
    // every glyph counts as one
    let ascender_from = height("t").unwrap_or(0.0) - 1.0;
    let descender_from = match (depth("g"), depth("j")) {
        (Some(g), Some(j)) => {
            ["p", "q", "y"].iter().filter_map(|c| depth(c)).fold(g.min(j), f64::min) - 1.0
        }
        _ => -1.0,
    };

    // the x-height: of x, of alpha in a Greek font
    let x_height = height("x").or_else(|| height("alpha")).unwrap_or(450.0);
    let slant = (-m.italic_angle).to_radians().tan().max(0.0);

    by_code.sort();
    let mut o = String::new();
    for (code, gname) in &by_code {
        let gname = gname.as_str();
        let Some(gl) = by_name.get(gname) else { continue };
        if gname == "space" {
            o.push_str(&format!("space\t{}\t0\t{code}\tspace\n", units(gl.width, desc)));
            continue;
        }
        let h = gl.bbox[3].max(0.0);
        let d = (-gl.bbox[1]).max(0.0);
        let kind = i32::from(d >= descender_from) + 2 * i32::from(h >= ascender_from);

        let (mut ic, mut lic, mut sc) = (0.0, 0.0, 0.0);
        if let Some(i) = opt.italic {
            ic = f64::max(gl.bbox[2] - gl.width + i, 0.0);
            sc = f64::min(slant * x_height * 0.8, ic);
            lic = -gl.bbox[0] + i;
            if opt.math {
                lic = lic.max(0.0);
            }
        }
        ic = m.italic_correction.get(gname).copied().unwrap_or(ic);
        lic = m.left_italic_correction.get(gname).copied().unwrap_or(lic);
        sc = m.subscript_correction.get(gname).copied().unwrap_or(sc);

        // trailing zero fields are left out, but never the height
        let fields = [gl.width, h, d, ic, lic, sc];
        let keep = (2..6).rev().find(|&k| units(fields[k], desc) != 0).map_or(2, |k| k + 1);
        let metrics: Vec<String> = fields[..keep].iter().map(|v| units(*v, desc).to_string()).collect();

        let list = names.get(gname).map(Vec::as_slice).unwrap_or(&[]);
        let first = list.first().map_or("---", String::as_str);
        let comment = match t.agl.get(gname) {
            Some(cp) => format!("\t-- {cp}"),
            None => String::new(),
        };
        o.push_str(&format!("{first}\t{}\t{kind}\t{code}\t{gname}{comment}\n", metrics.join(",")));
        for other in list.iter().skip(1) {
            o.push_str(&format!("{other}\t\"\n"));
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_c_reads_them() {
        assert_eq!(leading_number("12.5pt"), 12.5);
        assert_eq!(leading_number("-3"), -3.0);
        assert_eq!(leading_number("x"), 0.0);
        assert_eq!(leading_number("1e3"), 1000.0);
        assert_eq!(leading_number("2e"), 2.0);
    }

    #[test]
    fn printf_g() {
        assert_eq!(g(12.5), "12.5");
        assert_eq!(g(-9.0), "-9");
        assert_eq!(g(0.0001234567), "0.000123457");
        assert_eq!(g(1234567.0), "1.23457e+06");
        assert_eq!(g(1.0 / 3.0), "0.333333");
    }

    #[test]
    fn rounding_half_away_from_zero() {
        let d = Desc::default();
        assert_eq!(units(600.5, &d), 601);
        assert_eq!(units(-40.5, &d), -41);
        assert_eq!(units(-0.4, &d), 0);
    }

    #[test]
    fn names_by_the_glyph_list() {
        let t = Tables::parse("Aring 00C5\nf 0066\ni 0069\n", "00C5 0041_030A\n");
        assert_eq!(unicode_name("Aring", &t).as_deref(), Some("u0041_030A"));
        assert_eq!(unicode_name("f_i", &t).as_deref(), Some("u0066_0069"));
        assert_eq!(unicode_name("uni00C5", &t).as_deref(), Some("u0041_030A"));
        assert_eq!(unicode_name("u1F600", &t).as_deref(), Some("u1F600"));
        assert_eq!(unicode_name("a.sc", &t), None);
        assert_eq!(unicode_name("uniD800", &t), None);
    }
}
