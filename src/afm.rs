// SPDX-License-Identifier: GPL-3.0-or-later
// This file follows groff's afmtodit (GPL-3.0-or-later) closely, step by
// step, so it is under afmtodit's licence; the rest of mato is MIT.
//! Font descriptions for groff's `devpdf` (as `matogrout` and
//! `mato::gropdf` read them) from Adobe Font Metrics: what groff's `afmtodit` does, for
//! the options mato uses (`-e`, `-i`, `-m`, `-n`, `-k`, `-s`, `-w`, `-x`),
//! so that making a font needs no groff installation. The output is the
//! same as afmtodit's, line for line, apart from the comment at the top.
//!
//! The tables afmtodit has built in (glyph names to Unicode, Unicode
//! decompositions) and groff's `text.map` and `text.enc` are data files in
//! `data/afm/`, read at run time (see `Tables`).
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// glyph name -> Unicode (afmtodit's `%AGL_to_unicode`) and code point ->
/// decomposition (`%unicode_decomposed`)
pub struct Tables {
    pub agl: HashMap<String, String>,
    pub decomposed: HashMap<String, String>,
}

fn read_pairs(text: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut f = line.split_whitespace();
        if let (Some(k), Some(v)) = (f.next(), f.next()) {
            m.insert(k.to_string(), v.to_string());
        }
    }
    m
}

impl Tables {
    pub fn parse(agl: &str, decomposed: &str) -> Tables {
        Tables { agl: read_pairs(agl), decomposed: read_pairs(decomposed) }
    }
    /// reads `agl.txt` and `decomposed.txt` from `dir`
    pub fn load(dir: &Path) -> std::io::Result<Tables> {
        let agl = std::fs::read_to_string(dir.join("agl.txt"))?;
        let dec = std::fs::read_to_string(dir.join("decomposed.txt"))?;
        Ok(Tables::parse(&agl, &dec))
    }
}

/// what the device description (`DESC`) contributes: devpdf's values
/// unless a `DESC` is given
pub struct Desc {
    pub res: f64,
    pub unitwidth: f64,
    pub sizescale: f64,
}

impl Default for Desc {
    fn default() -> Self {
        Desc { res: 72000.0, unitwidth: 1000.0, sizescale: 1000.0 }
    }
}

impl Desc {
    pub fn parse(text: &str) -> Desc {
        let mut d = Desc { res: 0.0, unitwidth: 0.0, sizescale: 1.0 };
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.is_empty() {
                continue;
            }
            if f[0] == "charset" {
                break;
            }
            let v = f.get(1).map(|s| num(s)).unwrap_or(0.0);
            match f[0] {
                "res" => d.res = v,
                "unitwidth" => d.unitwidth = v,
                "sizescale" => d.sizescale = v,
                _ => {}
            }
        }
        d
    }
}

/// afmtodit's options, as far as they change the output
#[derive(Default)]
pub struct Options {
    /// `-e`: the encoding file's text and its file name
    pub encoding: Option<(String, String)>,
    /// `-i n`: italic correction factor
    pub italic: Option<f64>,
    /// `-m`: no negative left italic correction
    pub math: bool,
    /// `-n`: no ligatures
    pub no_ligatures: bool,
    /// `-k`: no kerning
    pub no_kerning: bool,
    /// `-s`: special font
    pub special: bool,
    /// `-w n`: space width
    pub space_width: Option<f64>,
    /// `-x`: no Unicode names for unmapped glyphs
    pub no_unicode: bool,
    /// `-f name`: internal name
    pub internal_name: Option<String>,
}

/// Perl's idea of a string's numeric value: its longest numeric prefix
fn num(s: &str) -> f64 {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let digits = |i: &mut usize| {
        let st = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > st
    };
    let mut any = digits(&mut i);
    if i < b.len() && b[i] == b'.' {
        let save = i;
        i += 1;
        let frac = digits(&mut i);
        if !frac && !any {
            i = save;
        }
        any |= frac;
    }
    if !any {
        return 0.0;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let save = i;
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        if !digits(&mut i) {
            i = save;
        }
    }
    s[..i].parse().unwrap_or(0.0)
}

/// Perl's `%d`: towards zero
fn d(v: f64) -> i64 {
    v.trunc() as i64
}

/// C's `%g` with the default precision of 6
pub(crate) fn g(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let exp = v.abs().log10().floor() as i32;
    let fmt = format!("{:.*e}", 5, v);
    // the exponent after rounding to 6 digits
    let e: i32 = fmt.split('e').nth(1).unwrap().parse().unwrap();
    let _ = exp;
    let trim = |s: String| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s
        }
    };
    if e < -4 || e >= 6 {
        let (m, _) = fmt.split_once('e').unwrap();
        let m = trim(m.to_string());
        format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
    } else {
        trim(format!("{:.*}", (5 - e).max(0) as usize, v))
    }
}

fn is_hex4(s: &str) -> bool {
    s.len() == 4 && s.bytes().all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c))
}

fn is_uhex(c: u8) -> bool {
    c.is_ascii_digit() || (b'A'..=b'F').contains(&c)
}

/// the runs of 4 to 6 upper case hex digits in `s`, as Perl's
/// `/([0-9A-F]{4,6})/g` finds them
fn hex_runs(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if is_uhex(b[i]) {
            let mut j = i;
            while j < b.len() && is_uhex(b[j]) && j - i < 6 {
                j += 1;
            }
            if j - i >= 4 {
                out.push(&s[i..j]);
                i = j;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// the Unicode string (`U+XXXX…`) of one component of a glyph name
fn component_unicode(c: &str, t: &Tables) -> Option<String> {
    if let Some(u) = t.agl.get(c) {
        if !u.is_empty() && u != "0" {
            return Some(format!("U+{u}"));
        }
    }
    if let Some(hex) = c.strip_prefix("uni") {
        if !hex.is_empty() && hex.len() % 4 == 0 && hex.bytes().all(is_uhex) {
            let mut s = String::new();
            for k in (0..hex.len()).step_by(4) {
                let n = u32::from_str_radix(&hex[k..k + 4], 16).unwrap();
                if n <= 0xD7FF || n >= 0xE000 {
                    s.push_str("U+");
                    s.push_str(&hex[k..k + 4]);
                } else {
                    return None;
                }
            }
            return if s.is_empty() { None } else { Some(s) };
        }
    }
    if let Some(hex) = c.strip_prefix('u') {
        if (4..=6).contains(&hex.len()) && hex.bytes().all(is_uhex) {
            let n = u32::from_str_radix(hex, 16).unwrap();
            if n <= 0xD7FF || (0xE000..=0x10FFFF).contains(&n) {
                return Some(format!("U+{hex}"));
            }
        }
    }
    None
}

/// groff's name for a glyph the map does not name: `uXXXX`, decomposed,
/// `_` between code points; empty when the name says nothing
fn unicode_name(ch: &str, t: &Tables) -> String {
    let mut ucomp = String::new();
    for c in ch.split('_').filter(|c| !c.is_empty()) {
        if let Some(u) = component_unicode(c, t) {
            ucomp.push_str(&u);
        }
    }
    let mut u = String::new();
    for comp in hex_runs(&ucomp) {
        u.push('_');
        u.push_str(t.decomposed.get(comp).map(|s| s.as_str()).unwrap_or(comp));
    }
    if let Some(rest) = u.strip_prefix('_') {
        u = format!("u{rest}");
    }
    u
}

/// the font description for `afm` (an AFM file's text), with groff names
/// from `map` (a map file's text); `name` is the font's groff name, and
/// `header` the comment lines to put on top (with their `#`)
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
    let mut psname: Option<String> = None;
    let (mut version, mut fullname, mut familyname) = (None, None, None);
    let mut italic_angle = 0.0f64;
    let mut kerns: Vec<(String, String, f64)> = Vec::new();
    let mut italic_correction: HashMap<String, f64> = HashMap::new();
    let mut left_italic_correction: HashMap<String, f64> = HashMap::new();
    let mut subscript_correction: HashMap<String, f64> = HashMap::new();
    let mut encoding: Vec<Option<String>> = Vec::new();
    let mut in_encoding: HashMap<String, bool> = HashMap::new();
    // BTreeMap: Perl's `sort keys`, byte order
    let mut width: BTreeMap<String, Option<f64>> = BTreeMap::new();
    let mut height: HashMap<String, f64> = HashMap::new();
    let mut depth: HashMap<String, f64> = HashMap::new();
    let mut lsb: HashMap<String, f64> = HashMap::new();
    let mut rsb: HashMap<String, f64> = HashMap::new();

    let set_enc = |enc: &mut Vec<Option<String>>, i: usize, n: String| {
        if enc.len() <= i {
            enc.resize(i + 1, None);
        }
        enc[i] = Some(n);
    };

    let mut lines = afm.lines();
    while let Some(line) = lines.next() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.is_empty() {
            continue;
        }
        match f[0] {
            "FontName" => {
                psname = f.get(1).map(|s| s.to_string());
                if let Some(n) = &opt.internal_name {
                    psname = Some(n.clone());
                }
            }
            "Version" => version = Some(line.to_string()),
            "FullName" => fullname = Some(line.to_string()),
            "FamilyName" => familyname = Some(line.to_string()),
            "ItalicAngle" => italic_angle = -f.get(1).map(|s| num(s)).unwrap_or(0.0),
            "KPX" if f.len() == 4 => kerns.push((f[1].into(), f[2].into(), num(f[3]))),
            "italicCorrection" if f.len() > 2 => {
                italic_correction.insert(f[1].into(), num(f[2]));
            }
            "leftItalicCorrection" if f.len() > 2 => {
                left_italic_correction.insert(f[1].into(), num(f[2]));
            }
            "subscriptCorrection" if f.len() > 2 => {
                subscript_correction.insert(f[1].into(), num(f[2]));
            }
            "StartCharMetrics" => {
                for line in lines.by_ref() {
                    let f: Vec<&str> = line.split_whitespace().collect();
                    if f.is_empty() {
                        continue;
                    }
                    if f[0] == "EndCharMetrics" {
                        break;
                    }
                    if f[0] != "C" {
                        continue;
                    }
                    let mut w: Option<f64> = None;
                    let mut n = String::new();
                    let (mut llx, mut lly, mut urx, mut ury) = (0.0, 0.0, 0.0, 0.0);
                    let c = f.get(1).map(|s| num(s)).unwrap_or(0.0);
                    let mut i = 2;
                    while i < f.len() {
                        match f[i] {
                            "WX" => {
                                w = f.get(i + 1).map(|s| num(s));
                                i += 2;
                            }
                            "N" => {
                                n = f.get(i + 1).unwrap_or(&"").to_string();
                                i += 2;
                            }
                            "B" => {
                                let v = |k: usize| f.get(i + k).map(|s| num(s)).unwrap_or(0.0);
                                (llx, lly, urx, ury) = (v(1), v(2), v(3), v(4));
                                i += 5;
                            }
                            _ => {
                                while i < f.len() && f[i] != ";" {
                                    i += 1;
                                }
                                i += 1;
                            }
                        }
                    }
                    if opt.encoding.is_none() && c != -1.0 && c >= 0.0 {
                        set_enc(&mut encoding, c as usize, n.clone());
                        in_encoding.insert(n.clone(), true);
                    }
                    height.insert(n.clone(), ury);
                    depth.insert(n.clone(), -lly);
                    lsb.insert(n.clone(), -llx);
                    rsb.insert(n.clone(), urx - w.unwrap_or(0.0));
                    width.insert(n, w);
                }
            }
            _ => {}
        }
    }

    if let Some((enc, _)) = &opt.encoding {
        for line in enc.lines() {
            if line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() == 2 && num(f[1]) >= 0.0 && matches!(width.get(f[0]), Some(Some(_))) {
                set_enc(&mut encoding, num(f[1]) as usize, f[0].to_string());
                in_encoding.insert(f[0].to_string(), true);
            }
        }
    }

    // the map: PostScript name -> groff names (afmtodit's %nmap/%map)
    let mut gmap: HashMap<String, Vec<String>> = HashMap::new();
    for line in map.lines() {
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != 2 {
            continue;
        }
        if f[1] == "space" {
            warn("you are not allowed to map to the groff character 'space'".into());
        } else if f[0] == "space" {
            warn("you are not allowed to map the PostScript character 'space'".into());
        } else {
            gmap.entry(f[0].into()).or_default().push(f[1].into());
            if let Some(u) = t.agl.get(f[0]) {
                if is_hex4(u) {
                    for alias in [format!("uni{u}"), format!("u{u}")] {
                        gmap.entry(alias).or_default().push(f[1].into());
                    }
                }
            }
        }
    }

    if !opt.no_unicode {
        let mut mapped: HashMap<String, String> = HashMap::new();
        let last = encoding.len() as i64 - 1;
        let mut i = if last > 256 { encoding.len() } else { 256 };
        for ch in width.keys() {
            if !in_encoding.contains_key(ch) {
                set_enc(&mut encoding, i, ch.clone());
                i += 1;
            }
            if let Some(names) = gmap.get(ch).filter(|v| !v.is_empty()) {
                for n in names {
                    if let Some(prev) = mapped.get(n) {
                        warn(format!(
                            "AGL name '{prev}' already mapped to groff name '{n}'; ignoring AGL name '{ch}'"
                        ));
                    } else {
                        mapped.insert(n.clone(), ch.clone());
                    }
                }
            } else {
                if ch.contains('.') {
                    continue;
                }
                let u = unicode_name(ch, t);
                if !u.is_empty() {
                    if let Some(prev) = mapped.get(&u) {
                        let exempt = (prev == "Delta" && ch == "uni0394")
                            || (prev == "mu" && ch == "uni03BC")
                            || (prev == "uni03A9" && ch == "uni2126");
                        if !exempt {
                            warn(format!("both {prev} and {ch} map to {u}"));
                        }
                    } else {
                        mapped.insert(u.clone(), ch.clone());
                    }
                    gmap.insert(ch.clone(), vec![u]);
                }
            }
        }
    }

    // groff's standard ligatures, which many AFM files do not list
    let mut ligatures: Vec<&str> = Vec::new();
    for lig in ["ff", "ffi", "ffl", "fi", "fl"] {
        if matches!(width.get(lig), Some(Some(_))) {
            ligatures.push(lig);
        }
    }

    let conv = |x: f64| -> i64 {
        d(x * desc.unitwidth * desc.res / (72.0 * 1000.0 * desc.sizescale)
            + if x < 0.0 { -0.5 } else { 0.5 })
    };
    let wd = |n: &str| width.get(n).copied().flatten();

    let mut o = String::new();
    for h in header {
        o.push_str(h);
        o.push('\n');
    }
    for v in [&fullname, &version, &familyname].into_iter().flatten() {
        o.push_str(&format!("#   {v}\n"));
    }
    o.push('\n');

    o.push_str(&format!("name {name}\n"));
    if let Some(ps) = psname.as_deref().filter(|p| !p.is_empty() && *p != "0") {
        o.push_str(&format!("internalname {ps}\n"));
    }
    if opt.special {
        o.push_str("special\n");
    }
    if italic_angle != 0.0 {
        o.push_str(&format!("slant {}\n", g(italic_angle)));
    }
    let mut sw = wd("space").map(conv).unwrap_or(0);
    if let Some(w) = opt.space_width.filter(|w| *w != 0.0) {
        sw = d(w);
    }
    if sw != 0 {
        o.push_str(&format!("spacewidth {sw}\n"));
    }
    if let Some((_, file)) = &opt.encoding {
        let base = file.rsplit('/').next().unwrap_or(file);
        o.push_str(&format!("encoding {base}\n"));
    }
    if !opt.no_ligatures && !ligatures.is_empty() {
        o.push_str("ligatures");
        for l in &ligatures {
            o.push(' ');
            o.push_str(l);
        }
        o.push_str(" 0\n");
    }

    if !opt.no_kerning && !kerns.is_empty() {
        o.push_str("\nkernpairs\n");
        for (c1, c2, x) in &kerns {
            let (Some(m1), Some(m2)) = (gmap.get(c1), gmap.get(c2)) else { continue };
            for a in m1 {
                for b in m2 {
                    if *x != 0.0 {
                        o.push_str(&format!("{a} {b} {}\n", conv(*x)));
                    }
                }
            }
        }
    }

    let hgt = |n: &str| height.get(n).copied();
    let dep = |n: &str| depth.get(n).copied();
    let asc_boundary = hgt("t").unwrap_or(0.0) - 1.0;
    let mut desc_boundary = 0.0;
    if let Some(g) = dep("g") {
        desc_boundary = g;
        // afmtodit tests g here, not j
        let j = dep("j").unwrap_or(0.0);
        if j < desc_boundary {
            desc_boundary = j;
        }
    }
    for c in ["p", "q", "y"] {
        if let Some(v) = dep(c) {
            if v < desc_boundary {
                desc_boundary = v;
            }
        }
    }
    desc_boundary -= 1.0;
    let xheight = hgt("x").or_else(|| hgt("alpha")).unwrap_or(450.0);
    let angle = italic_angle * 3.14159265358979323846 / 180.0;
    let mut slant = angle.sin() / angle.cos();
    if slant < 0.0 {
        slant = 0.0;
    }

    o.push_str("\ncharset\n");
    for (i, ch) in encoding.iter().enumerate() {
        let Some(ch) = ch else { continue };
        if !ch.is_empty() && ch != "space" {
            let names = gmap.get(ch).filter(|v| !v.is_empty());
            let first = names.map(|v| v[0].as_str()).unwrap_or("---");
            let mut typ = 0;
            let h = hgt(ch).unwrap_or(0.0).max(0.0);
            let dd = dep(ch).unwrap_or(0.0).max(0.0);
            if dd >= desc_boundary {
                typ = 1;
            }
            if h >= asc_boundary {
                typ += 2;
            }
            o.push_str(&format!("{first}\t{}", conv(wd(ch).unwrap_or(0.0))));
            let (mut ic, mut lmf, mut sc) = (0.0, 0.0, 0.0);
            if let Some(oi) = opt.italic {
                ic = rsb.get(ch).copied().unwrap_or(0.0) + oi;
                if ic < 0.0 {
                    ic = 0.0;
                }
                sc = slant * xheight * 0.8;
                if sc > ic {
                    sc = ic;
                }
                lmf = lsb.get(ch).copied().unwrap_or(0.0) + oi;
                if opt.math && lmf < 0.0 {
                    lmf = 0.0;
                }
            }
            if let Some(v) = italic_correction.get(ch) {
                ic = *v;
            }
            if let Some(v) = left_italic_correction.get(ch) {
                lmf = *v;
            }
            if let Some(v) = subscript_correction.get(ch) {
                sc = *v;
            }
            if sc != 0.0 {
                o.push_str(&format!(",{},{},{},{},{}", conv(h), conv(dd), conv(ic), conv(lmf), conv(sc)));
            } else if lmf != 0.0 {
                o.push_str(&format!(",{},{},{},{}", conv(h), conv(dd), conv(ic), conv(lmf)));
            } else if ic != 0.0 {
                o.push_str(&format!(",{},{},{}", conv(h), conv(dd), conv(ic)));
            } else if dd != 0.0 {
                o.push_str(&format!(",{},{}", conv(h), conv(dd)));
            } else {
                o.push_str(&format!(",{}", conv(h)));
            }
            o.push_str(&format!("\t{typ}"));
            let comment = match t.agl.get(ch.as_str()) {
                Some(u) if !u.is_empty() && u != "0" => format!("\t-- {u}"),
                _ => String::new(),
            };
            o.push_str(&format!("\t{i}\t{ch}{comment}\n"));
            if let Some(names) = names {
                for n in &names[1..] {
                    o.push_str(&format!("{n}\t\"\n"));
                }
            }
        }
        if ch == "space" {
            if let Some(w) = wd("space") {
                o.push_str(&format!("space\t{}\t0\t{i}\tspace\n", conv(w)));
            }
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> Tables {
        Tables::parse("A 0041\nAacute 00C1\nfi FB01\n", "00C1 0041_0301\n")
    }

    #[test]
    fn perl_numbers() {
        assert_eq!(num("250"), 250.0);
        assert_eq!(num("-11.3"), -11.3);
        assert_eq!(num("12abc"), 12.0);
        assert_eq!(num("abc"), 0.0);
        assert_eq!(num(".5"), 0.5);
    }

    #[test]
    fn printf_g() {
        assert_eq!(g(12.0), "12");
        assert_eq!(g(11.3), "11.3");
        assert_eq!(g(9.46282), "9.46282");
        assert_eq!(g(14.0362434679), "14.0362");
        assert_eq!(g(1234567.0), "1.23457e+06");
        assert_eq!(g(0.0001), "0.0001");
    }

    #[test]
    fn names_from_unicode() {
        let t = tables();
        assert_eq!(unicode_name("Aacute", &t), "u0041_0301");
        assert_eq!(unicode_name("uni00C1", &t), "u0041_0301");
        assert_eq!(unicode_name("u1F600", &t), "u1F600");
        assert_eq!(unicode_name("A_Aacute", &t), "u0041_0041_0301");
        assert_eq!(unicode_name("uniD800", &t), "");
        assert_eq!(unicode_name("foo", &t), "");
    }

    #[test]
    fn a_small_font() {
        let afm = "FontName Test-Regular\nFullName Test Regular\nItalicAngle -10\n\
StartCharMetrics 4\n\
C 32 ; WX 250 ; N space ; B 0 0 0 0 ;\n\
C 65 ; WX 600 ; N A ; B 10 0 590 700 ;\n\
C -1 ; WX 600 ; N Aacute ; B 10 0 590 900 ;\n\
C -1 ; WX 500 ; N fi ; B 5 -2 495 720 ;\n\
EndCharMetrics\nStartKernPairs 1\nKPX A A -40\nEndKernPairs\n";
        let enc = "space 32\nA 65\n".to_string();
        let opt = Options {
            encoding: Some((enc, "/x/text.enc".into())),
            italic: Some(0.0),
            ..Default::default()
        };
        let out = convert(afm, "A A\nfi fi\n", "TestR", &[], &Desc::default(), &opt, &tables(), &mut |_| {});
        // what afmtodit 1.24 writes for it, after its header
        assert_eq!(
            out,
            "#   FullName Test Regular\n\nname TestR\ninternalname Test-Regular\nslant 10\nspacewidth 250\n\
encoding text.enc\nligatures fi 0\n\nkernpairs\nA A -40\n\ncharset\n\
space\t250\t0\t32\tspace\n\
A\t600,700,0,0,-10\t3\t65\tA\t-- 0041\n\
u0041_0301\t600,900,0,0,-10\t3\t256\tAacute\t-- 00C1\n\
fi\t500,720,2,0,-5\t3\t257\tfi\t-- FB01\n"
        );
    }
}
