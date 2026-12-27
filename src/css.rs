//! Style sheets: the page setup as a small, fixed part of CSS.
//!
//! One `style.css` serves the PDF and the HTML page. The PDF knows these
//! selectors and properties (docs/style.md); anything else gives a
//! warning with its line, except inside `@media screen`, which is for the
//! web alone and skipped here (as `@font-face` is).
//!
//! | selector | properties |
//! |---|---|
//! | `:root` | `--lang`, `--name: COLOR` (named colors, for `var()` and the document) |
//! | `@page` | `size`, `margin`, `background` (a color, or a `linear-gradient` of bands); in it `@bottom-right` and the other five corners: `content`, `font-size`, `color` |
//! | `body` | `color`, `font`, `font-family`, `font-size`, `line-height`, `text-align`, `hyphens`, `quotes`, `columns`, `column-gap` |
//! | `p` | `text-indent`, `margin`, `text-align`, `hyphens`, `orphans`, `widows` |
//! | `h1` `h2` `h3` | `font…`, `color`, `text-transform`, `letter-spacing`, `margin-top`, `margin-bottom`, `border-bottom`, `break-before`, `column-span` |
//! | `code` | `font-family`, `font-size` |
//! | `pre` | `background`, `color` |
//! | `pre .keyword` `.string` `.comment` `.number` `.added` `.removed` | `color` |
//! | `pre .marked` | `background` (lines of code that stand out) |
//! | `li::marker` | `color` |
//! | `a` | `color` |
//! | `img` | `width`, `max-height` (images without a size, and diagrams) |
//! | `.address` | `display`, `top`, `left` (the head of a letter, for documents with a `to`) |
//! | `.title-page` | `display`, `font-size`, `width`, `color`, `background` (title and author on a page of their own) |
//! | `.section-page` | the same, for a page with nothing but a heading |
//! | `.note` | `font…`, `width`, `margin` (the gap to the text) |
//! | `.index` | `columns` |
//!
//! There is no cascade beyond "the last one wins". `@import "modern"`
//! takes a built-in style (`styles`), `@import "other.css"` a file. Every
//! sheet starts from `styles/default.css`.
//!
//! mato sets every line on a grid: vertical space counts in whole lines
//! (`1lh`), and the line height grows by a hair until the last line of a
//! full page sits on the bottom margin.
use crate::lang::Lang;
use crate::config::{Citations, Numbering};
use std::path::{Path, PathBuf};

use crate::font::Font;
use crate::highlight::{KINDS, NAMES};
use crate::syntax::Alert;
use crate::typeset::{Background, Content, Face, MarginBox, Offset, PageStyle, TitlePage, PT};

/// basic units per inch
const INCH: f64 = 72_000.0;

const DEFAULT: &str = include_str!("../styles/default.css");

type Rgb = (u16, u16, u16);

/// of code: what has a color, and the lines that stand out
const PARTS: usize = KINDS + 1;

/// the margin boxes mato knows, `top` first, left to right
const BOXES: [&str; 6] = ["@top-left", "@top-center", "@top-right", "@bottom-left", "@bottom-center", "@bottom-right"];

/// ... and what else a style sheet can speak of, besides the parts of code
const SELECTORS: [&str; 17] = [":root", "@page", "body", "p", "h1", "h2", "h3", "code", "a", "img", "pre", "li::marker", ".title-page", ".section-page", ".address", ".note", ".index"];

/// what the style sheets set
pub struct Setup {
    pub style: PageStyle,
    /// the line height as given, before it is fitted to the page
    pub line_height: i32,
    /// mato's name of the language (`en`, `den`)
    pub lang: String,
    /// `--citations`
    pub citations: Citations,
    /// `--numbering`
    pub numbering: Numbering,
    /// `--code-colors` is not `none`
    pub code_colors: bool,
    pub warnings: Vec<String>,
}

/// a style sheet and where it comes from
#[derive(Debug, Clone)]
pub struct Sheet {
    /// for messages
    pub name: String,
    pub text: String,
    /// where `@import "file.css"` looks
    pub dir: PathBuf,
}

impl Sheet {
    pub fn text(name: &str, text: &str) -> Sheet {
        Sheet { name: name.into(), text: text.into(), dir: PathBuf::from(".") }
    }

    pub fn file(path: &Path) -> Result<Sheet, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        Ok(Sheet { name: path.display().to_string(), text, dir })
    }

    /// a built-in style by its name, else a file
    pub fn named(name: &str) -> Result<Sheet, String> {
        if let Some(s) = crate::styles::get(name) {
            return Ok(Sheet::text(name, s.css));
        }
        if Path::new(name).is_file() {
            return Sheet::file(Path::new(name));
        }
        Err(crate::styles::unknown(name))
    }

    /// what `@import NAME` in this sheet means
    fn import(&self, name: &str) -> Result<Sheet, String> {
        if crate::styles::get(name).is_some() {
            return Sheet::named(name);
        }
        let p = self.dir.join(name);
        if p.is_file() {
            return Sheet::file(&p);
        }
        Err(format!("{}: @import: {}", self.name, crate::styles::unknown(name)))
    }
}

struct Decl {
    selector: String,
    prop: String,
    value: String,
    /// `sheet:line`
    at: String,
}

/// comments become blanks, line ends stay; strings are left alone
fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    let mut quote = None;
    while let Some(c) = it.next() {
        match quote {
            Some(q) => {
                if c == q || c == '\n' {
                    quote = None;
                }
                out.push(c);
            }
            None if c == '/' && it.peek() == Some(&'*') => {
                it.next();
                out.push(' ');
                let mut last = ' ';
                for c in it.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                    }
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
    }
    out
}

/// the first of `stops` in `s` outside strings and parentheses
fn find_outside(s: &str, stops: &[char]) -> Option<usize> {
    let (mut quote, mut depth) = (None, 0);
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) => {
                if c == q {
                    quote = None;
                }
            }
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, c) if depth <= 0 && stops.contains(&c) => return Some(i),
            _ => {}
        }
    }
    None
}

/// `s` split at `sep` outside strings and parentheses; no empty parts
fn split_outside<'a>(s: &'a str, sep: &[char]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = find_outside(rest, sep) {
        out.push(rest[..i].trim());
        rest = &rest[i + rest[i..].chars().next().map_or(1, char::len_utf8)..];
    }
    out.push(rest.trim());
    out.retain(|p| !p.is_empty());
    out
}

fn words(s: &str) -> Vec<&str> {
    split_outside(s, &[' ', '\t', '\n', '\r'])
}

/// the length of the block that starts after its `{`, up to its `}`
fn block_end(s: &str) -> Option<usize> {
    let (mut quote, mut depth) = (None, 1);
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) => {
                if c == q || c == '\n' {
                    quote = None;
                }
            }
            (None, '"' | '\'') => quote = Some(c),
            (None, '{') => depth += 1,
            (None, '}') => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// `--image-dpi`: a number, with or without the unit; none: 0
#[must_use]
pub fn image_dpi(s: &str) -> Option<u32> {
    if s == "none" {
        return Some(0);
    }
    s.strip_suffix("dpi").unwrap_or(s).trim().parse().ok().filter(|n| (36..=2400).contains(n))
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix(['"', '\'']).and_then(|t| t.strip_suffix(['"', '\''])).unwrap_or(s)
}

/// the name in `@import "name"` or `@import url(name)`
fn import_name(rest: &str) -> &str {
    let r = rest.trim();
    unquote(r.strip_prefix("url(").and_then(|r| r.strip_suffix(')')).unwrap_or(r))
}

struct Reader {
    decls: Vec<Decl>,
    warnings: Vec<String>,
    depth: usize,
}

impl Reader {
    fn sheet(&mut self, sheet: &Sheet) -> Result<(), String> {
        if self.depth > 8 {
            return Err(format!("{}: @import goes round in circles", sheet.name));
        }
        self.depth += 1;
        let text = strip_comments(&sheet.text);
        self.rules(sheet, &text, 1)?;
        self.depth -= 1;
        Ok(())
    }

    /// the rules in `text`, whose first line is `line` of the sheet
    fn rules(&mut self, sheet: &Sheet, text: &str, line: usize) -> Result<(), String> {
        let line_at = |pos: usize| line + text[..pos].matches('\n').count();
        let mut pos = 0;
        loop {
            pos += text[pos..].len() - text[pos..].trim_start().len();
            if pos >= text.len() {
                return Ok(());
            }
            let at = format!("{}:{}", sheet.name, line_at(pos));
            let Some(i) = find_outside(&text[pos..], &['{', ';']) else {
                self.warnings.push(format!("{at}: a rule without {{ … }}, left out"));
                return Ok(());
            };
            let head = text[pos..pos + i].trim();
            if text[pos + i..].starts_with(';') {
                match head.strip_prefix("@import") {
                    Some(r) => self.sheet(&sheet.import(import_name(r))?)?,
                    None if head.is_empty() || head.starts_with("@charset") => {}
                    None => self.warnings.push(format!("{at}: '{head}' is not a rule, left out")),
                }
                pos += i + 1;
                continue;
            }
            let start = pos + i + 1;
            let len = block_end(&text[start..]).unwrap_or_else(|| {
                self.warnings.push(format!("{at}: the }} of '{head}' is missing"));
                text.len() - start
            });
            let body = &text[start..start + len];
            pos = (start + len + 1).min(text.len());
            if let Some(q) = head.strip_prefix("@media") {
                // paper takes `print` and `all`; the rest is for the web
                if q.split(',').any(|m| matches!(m.trim(), "print" | "all")) {
                    self.rules(sheet, body, line_at(start))?;
                }
                continue;
            }
            if head.starts_with("@font-face") || head.starts_with("@supports") || head.starts_with("@keyframes") {
                continue;
            }
            if BOXES.contains(&head) {
                self.warnings.push(format!("{at}: '{head}' belongs into @page {{ … }}"));
                continue;
            }
            self.block(sheet, head, body, line_at(start), &at);
        }
    }

    fn block(&mut self, sheet: &Sheet, head: &str, body: &str, line: usize, at: &str) {
        let known = |s: &&str| SELECTORS.contains(s) || BOXES.contains(s) || code_part(s).is_some();
        let selectors: Vec<&str> = split_outside(head, &[',']);
        for s in selectors.iter().filter(|s| !known(s)) {
            self.warnings.push(match crate::suggest::nearest(s, SELECTORS.into_iter().chain(BOXES)) {
                Some(k) => format!("{at}: '{s}' means nothing in the PDF (is '{k}' meant?)"),
                None => format!("{at}: '{s}' means nothing in the PDF (for the web alone: @media screen {{ … }})"),
            });
        }
        let mut pos = 0;
        while pos < body.len() {
            // a margin box within @page
            if head == "@page" && body[pos..].trim_start().starts_with('@') {
                if let Some(i) = find_outside(&body[pos..], &['{', ';']).filter(|i| body[pos + i..].starts_with('{')) {
                    let line_at = |p: usize| line + body[..p].matches('\n').count();
                    let name = body[pos..pos + i].trim();
                    let start = pos + i + 1;
                    let len = block_end(&body[start..]).unwrap_or(body.len() - start);
                    let at = format!("{}:{}", sheet.name, line_at(start));
                    self.block(sheet, name, &body[start..start + len], line_at(start), &at);
                    pos = (start + len + 1).min(body.len());
                    continue;
                }
            }
            let end = find_outside(&body[pos..], &[';']).map_or(body.len(), |i| pos + i);
            let d = &body[pos..end];
            let lead = d.len() - d.trim_start().len();
            let at = format!("{}:{}", sheet.name, line + body[..pos + lead].matches('\n').count());
            pos = end + 1;
            let d = d.trim();
            if d.is_empty() {
                continue;
            }
            let Some((prop, value)) = d.split_once(':') else {
                self.warnings.push(format!("{at}: '{d}' is not 'property: value'"));
                continue;
            };
            let prop = prop.trim();
            let prop = if prop.starts_with("--") { prop.to_string() } else { prop.to_ascii_lowercase() };
            let value = value.trim().trim_end_matches("!important").trim();
            for s in selectors.iter().filter(|s| known(s)) {
                self.decls.push(Decl { selector: s.to_string(), prop: prop.clone(), value: value.into(), at: at.clone() });
            }
        }
    }
}

/// what `em`, `%` and `lh` mean where a length stands
#[derive(Clone, Copy)]
struct Rel {
    em: i32,
    percent: Option<i32>,
    lh: Option<i32>,
}

impl Rel {
    fn em(em: i32) -> Rel {
        Rel { em, percent: None, lh: None }
    }
}

/// a CSS length in basic units (1/1000 pt); `calc(a + b)` and `calc(a - b)`
fn length(s: &str, rel: Rel) -> Option<i32> {
    let s = s.trim();
    if let Some(c) = s.strip_prefix("calc(").and_then(|c| c.strip_suffix(')')) {
        let w = words(c);
        let mut sum = length(w.first()?, rel)?;
        for op in w[1..].chunks(2) {
            match op {
                ["+", v] => sum += length(v, rel)?,
                ["-", v] => sum -= length(v, rel)?,
                _ => return None,
            }
        }
        return Some(sum);
    }
    let digits = s.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(s.len());
    let v: f64 = s[..digits].parse().ok()?;
    let pt = f64::from(PT);
    let per = match &s[digits..] {
        "" if v == 0.0 => 0.0,
        "in" => INCH,
        "cm" => INCH / 2.54,
        "mm" => INCH / 25.4,
        "pt" => pt,
        "pc" => 12.0 * pt,
        "px" => 0.75 * pt,
        "em" | "rem" => f64::from(rel.em),
        "%" => f64::from(rel.percent?) / 100.0,
        "lh" | "rlh" => f64::from(rel.lh?),
        _ => return None,
    };
    Some((v * per).round() as i32)
}

/// `#rgb`, `#rrggbb`, `rgb(…)`, or one of a few names
/// `pre .keyword` and the like: which part of the code; the last are the lines that stand out
fn code_part(selector: &str) -> Option<usize> {
    let mut words = selector.split_whitespace();
    if words.next() != Some("pre") {
        return None;
    }
    let part = words.next().and_then(|w| if w == "code" { words.next() } else { Some(w) })?.strip_prefix('.')?;
    if words.next().is_some() {
        return None;
    }
    if part == "marked" { Some(KINDS) } else { NAMES.iter().position(|n| *n == part) }
}

/// mato's own colors for code, by the ground it is on
pub(crate) fn set_code_colors(st: &mut PageStyle) {
    let dark = dark_code(st);
    st.code_colors = if dark { crate::highlight::DARK } else { crate::highlight::LIGHT }.map(color);
    st.code_marked = color(crate::highlight::MARKED[usize::from(dark)]);
    st.alert_colors = ALERTS[usize::from(st.text_color.is_some_and(is_light))];
}

fn is_light(c: Rgb) -> bool {
    3 * u32::from(c.0) + 6 * u32::from(c.1) + u32::from(c.2) > 5 * 65_535
}

/// of the bar beside an alert and its title, on a light ground and on a dark one
pub(crate) const ALERTS: [[Rgb; 5]; 2] = [
    [hex(0x0F6A8F), hex(0x35701F), hex(0x7A3E9D), hex(0x8F5A00), hex(0xA32A2A)],
    [hex(0x7CC4E0), hex(0x8FD08F), hex(0xC9A0E8), hex(0xE0B04C), hex(0xF29A9A)],
];

const fn hex(c: u32) -> Rgb {
    (((c >> 16) & 255) as u16 * 257, ((c >> 8) & 255) as u16 * 257, (c & 255) as u16 * 257)
}

/// is code light on dark?
pub(crate) fn dark_code(st: &PageStyle) -> bool {
    match (st.code_background, st.code_color.or(st.text_color)) {
        (Some(ground), _) => !is_light(ground),
        (None, text) => text.is_some_and(is_light),
    }
}

pub(crate) fn color(s: &str) -> Option<Rgb> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        if !h.is_ascii() {
            return None;
        }
        let long: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.into() };
        if long.len() != 6 {
            return None;
        }
        let c = |i: usize| u16::from_str_radix(&long[i..i + 2], 16).ok().map(|v| v * 257);
        return Some((c(0)?, c(2)?, c(4)?));
    }
    if let Some(a) = s.strip_prefix("rgb(").and_then(|a| a.strip_suffix(')')) {
        let part = |v: &str| -> Option<u16> {
            if let Some(p) = v.strip_suffix('%') {
                let p: f64 = p.parse().ok()?;
                return Some(((p / 100.0).clamp(0.0, 1.0) * 65536.0).min(65535.0) as u16);
            }
            let v: f64 = v.parse().ok()?;
            Some(v.round().clamp(0.0, 255.0) as u16 * 257)
        };
        let v: Vec<u16> = split_outside(a, &[',', ' ']).into_iter().map(part).collect::<Option<_>>()?;
        return if let [r, g, b] = v[..] { Some((r, g, b)) } else { None };
    }
    let hex = match s.to_ascii_lowercase().as_str() {
        "black" => "#000000",
        "white" => "#ffffff",
        "gray" | "grey" => "#808080",
        "silver" => "#c0c0c0",
        "red" => "#ff0000",
        "maroon" => "#800000",
        "green" => "#008000",
        "olive" => "#808000",
        "navy" => "#000080",
        "blue" => "#0000ff",
        "teal" => "#008080",
        "purple" => "#800080",
        "orange" => "#ffa500",
        _ => return None,
    };
    color(hex)
}

/// paper sizes, in points
const PAPERS: &[(&str, i32, i32)] = &[
    ("a3", 842, 1190),
    ("a4", 595, 842),
    ("a5", 421, 595),
    ("b4", 709, 1002),
    ("b5", 501, 709),
    ("letter", 612, 792),
    ("legal", 612, 1008),
    ("ledger", 1224, 792),
];

/// families whose files mato names otherwise than CSS would
const FAMILIES: &[(&str, &str)] = &[
    ("IBM Plex Sans", "IBMPlexSans"),
    ("IBM Plex Serif", "IBMPlexSerif"),
    ("IBM Plex Mono", "IBMPlexMono"),
    ("Source Serif 4", "SourceSerif"),
    ("Grenze Gotisch", "GrenzeGothisch"),
    ("Iosevka Curly Slab", "IosevkaCurlySlab"),
    ("Minion Pro", "Minion"),
    ("Roboto Condensed", "RobotoCondensed"),
    ("serif", "SourceSerif"),
    ("sans-serif", "IBMPlexSans"),
    ("monospace", "IBMPlexMono"),
];

/// mato's name of the first installed family in a `font-family` list (of
/// the first one, when none is)
fn family(list: &str) -> Option<String> {
    let names: Vec<String> = split_outside(list, &[','])
        .into_iter()
        .map(|n| {
            let n = unquote(n);
            let known = FAMILIES.iter().find(|(css, _)| css.eq_ignore_ascii_case(n));
            known.map_or_else(|| n.chars().filter(|c| !c.is_whitespace()).collect(), |(_, m)| m.to_string())
        })
        .collect();
    let installed = |f: &&String| Font::locate(&format!("{f}R")).is_ok();
    if names.len() > 1 {
        if let Some(f) = names.iter().find(installed) {
            return Some(f.clone());
        }
    }
    names.into_iter().next().filter(|n| !n.is_empty())
}

/// a family there are fonts of in mato's data directories
pub struct Installed {
    /// as `font-family` in a style sheet names it
    pub name: String,
    /// its fonts: the face (`R`, `I`, `B`, `BI`) and mato's name of the font
    pub faces: Vec<(&'static str, String)>,
}

/// the families that are installed, by name
pub fn installed_families() -> Vec<Installed> {
    let mut found: Vec<Installed> = Vec::new();
    let files = crate::data::font_dirs().into_iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten();
    let mut fonts: Vec<String> = files
        .filter_map(|f| f.file_name().to_str().and_then(|n| n.strip_suffix(".font")).map(String::from))
        .collect();
    fonts.sort();
    fonts.dedup();
    for face in ["R", "I", "B", "BI"] {
        for font in &fonts {
            let (family, f) = split_face(font);
            if face_name(family, f) != *font || !font.ends_with(face) || font.len() != family.len() + face.len() {
                continue;
            }
            let name = css_name(family).to_string();
            match found.iter_mut().find(|i| i.name == name) {
                Some(i) => i.faces.push((face, font.clone())),
                None => found.push(Installed { name, faces: vec![(face, font.clone())] }),
            }
        }
    }
    found.sort_by_key(|i| i.name.to_lowercase());
    found
}

/// the name CSS uses for mato's family name
pub(crate) fn css_name(name: &str) -> &str {
    FAMILIES.iter().find(|(_, m)| *m == name).map_or(name, |(css, _)| css)
}

/// the same, in quotes if it needs them
fn css_family(name: &str) -> String {
    let n = css_name(name);
    if n.contains(' ') { format!("\"{n}\"") } else { n.to_string() }
}

/// one face by its file's name
fn face_name(family: &str, face: Face) -> String {
    let suffix = match face {
        Face::R => "R",
        Face::I => "I",
        Face::B => "B",
        Face::BI => "BI",
        Face::Code | Face::Gothic => "R",
    };
    format!("{family}{suffix}")
}

/// `IBMPlexSansBI` as family and face
fn split_face(name: &str) -> (&str, Face) {
    for (suffix, face) in [("BI", Face::BI), ("B", Face::B), ("I", Face::I), ("R", Face::R)] {
        if let Some(f) = name.strip_suffix(suffix) {
            if f.ends_with(|c: char| c.is_lowercase() || c.is_ascii_digit()) {
                return (f, face);
            }
        }
    }
    (name, Face::R)
}

fn with_weight(f: Face, bold: bool) -> Face {
    match (bold, matches!(f, Face::I | Face::BI)) {
        (true, true) => Face::BI,
        (true, false) => Face::B,
        (false, true) => Face::I,
        (false, false) => Face::R,
    }
}

fn with_slant(f: Face, italic: bool) -> Face {
    with_weight(if italic { Face::I } else { Face::R }, matches!(f, Face::B | Face::BI))
}

fn weight(v: &str) -> Option<bool> {
    match v {
        "bold" => Some(true),
        "normal" => Some(false),
        _ => v.parse::<u32>().ok().filter(|n| (1..=1000).contains(n)).map(|n| n >= 600),
    }
}

fn slant(v: &str) -> Option<bool> {
    match v {
        "italic" | "oblique" => Some(true),
        "normal" => Some(false),
        _ => None,
    }
}

/// `font: [italic] [bold] size[/line-height] family` as single declarations
fn font_shorthand(d: &Decl) -> Option<Vec<Decl>> {
    let v = d.value.as_str();
    let one = |prop: &str, value: &str| Decl { selector: d.selector.clone(), prop: prop.into(), value: value.into(), at: d.at.clone() };
    let mut out = Vec::new();
    let mut rest = v.trim();
    loop {
        let end = find_outside(rest, &[' ', '\t', '\n'])?;
        let w = &rest[..end];
        rest = rest[end..].trim_start();
        // a size starts with a digit or is a calc()
        let is_weight = w.len() == 3 && w.ends_with("00");
        if !is_weight && w.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == 'c') {
            let (size, lh) = w.split_once('/').map_or((w, None), |(s, l)| (s, Some(l)));
            out.push(one("font-size", size));
            out.extend(lh.map(|l| one("line-height", l)));
            out.push(one("font-family", rest));
            return Some(out);
        }
        if slant(w).is_some() && w != "normal" {
            out.push(one("font-style", w));
        } else if weight(w).is_some() {
            if w != "normal" {
                out.push(one("font-weight", w));
            }
        } else {
            return None;
        }
    }
}

/// top, right, bottom, left of a `margin` with one to four values
fn sides(v: &str) -> Option<[&str; 4]> {
    Some(match words(v)[..] {
        [a] => [a, a, a, a],
        [v, h] => [v, h, v, h],
        [t, h, b] => [t, h, b, h],
        [t, r, b, l] => [t, r, b, l],
        _ => return None,
    })
}

/// a value with its `var(--name)` and `var(--name, else)` filled in
fn resolve(v: &str, vars: &[(String, String)], depth: usize) -> Result<String, String> {
    let Some(i) = v.find("var(") else { return Ok(v.to_string()) };
    if depth > 16 {
        return Err("var() goes round in circles".into());
    }
    let inner = &v[i + 4..];
    let mut level = 1;
    let close = inner
        .char_indices()
        .find(|(_, c)| {
            level += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            level == 0
        })
        .map(|(j, _)| j)
        .ok_or("var( without )")?;
    let (name, other) = inner[..close].split_once(',').map_or((&inner[..close], None), |(n, o)| (n, Some(o)));
    let name = name.trim();
    let value = match (vars.iter().rev().find(|(n, _)| n == name), other) {
        (Some((_, v)), _) => v.clone(),
        (None, Some(o)) => o.trim().to_string(),
        (None, None) => return Err(format!("{name} is not set")),
    };
    resolve(&format!("{}{value}{}", &v[..i], &inner[close + 1..]), vars, depth + 1)
}

/// whole grid lines: any space at all is at least one
fn lines(len: i32, lh: i32) -> Option<i32> {
    (len >= 0).then(|| ((f64::from(len) / f64::from(lh)).round() as i32).max(i32::from(len > 0)))
}

/// the line height grows by single
/// units until the last line of the page sits on the bottom margin
pub fn fit_line_height(lead: i32, paper_height: i32, top: i32, bottom: i32) -> i32 {
    let depth = paper_height - bottom - lead;
    if lead <= 0 || top + lead >= depth {
        return lead;
    }
    let mut lines = 1;
    while top + lead * lines < depth {
        lines += 1;
    }
    lines -= 1;
    let mut adj = 1;
    while top + (lead + adj) * lines <= depth {
        adj += 1;
    }
    lead + adj
}

/// reads the sheets, each on top of the ones before. `lang` (`en`, `de`)
/// overrules `--lang`
pub fn read(sheets: &[Sheet], lang: Option<&str>) -> Result<Setup, String> {
    read_for(sheets, lang, "")
}

/// the same for a document with this `text`, whose language counts when nothing
/// else says one
pub fn read_for(sheets: &[Sheet], lang: Option<&str>, text: &str) -> Result<Setup, String> {
    let mut r = Reader { decls: Vec::new(), warnings: Vec::new(), depth: 0 };
    r.sheet(&Sheet::text("default.css", DEFAULT))?;
    for s in sheets {
        r.sheet(s)?;
    }
    let mut warnings = r.warnings;
    let vars: Vec<(String, String)> =
        r.decls.iter().filter(|d| d.selector == ":root" && d.prop.starts_with("--")).map(|d| (d.prop.clone(), d.value.clone())).collect();

    // the declarations in order, variables filled in, `font` taken apart
    let mut decls: Vec<Decl> = Vec::new();
    for mut d in r.decls {
        if d.selector == ":root" {
            if !d.prop.starts_with("--") {
                warnings.push(format!("{}: only --names in :root, not '{}'", d.at, d.prop));
            }
            continue;
        }
        match resolve(&d.value, &vars, 0) {
            Ok(v) => d.value = v,
            Err(e) => {
                warnings.push(format!("{}: {e}", d.at));
                continue;
            }
        }
        if d.prop == "font" {
            match font_shorthand(&d) {
                Some(v) => decls.extend(v),
                None => warnings.push(format!("{}: font wants 'size/line-height family', not '{}'", d.at, d.value)),
            }
        } else {
            decls.push(d);
        }
    }

    let mut st = PageStyle::diary();
    st.colors.clear();
    for (n, v) in &vars {
        if let Some(c) = resolve(v, &vars, 0).ok().and_then(|v| color(&v)) {
            let n = &n[2..];
            st.colors.retain(|(k, _)| k != n);
            st.colors.push((n.to_string(), c));
        }
    }
    let alerts = Alert::ALL.map(|a| st.colors.iter().find(|(n, _)| n.strip_prefix("alert-") == Some(a.name())).map(|(_, c)| *c));
    let mut language = None;
    let root = vars.iter().rev().find(|(n, _)| n == "--lang").map(|(_, v)| unquote(v));
    for l in lang.into_iter().chain(root) {
        match Lang::of(l) {
            Some(l) => language = language.or(Some(l)),
            None => warnings.push(format!("--lang: {}, not '{l}'", crate::lang::NAMES)),
        }
    }
    let language = language.or_else(|| crate::lang::guess(text)).unwrap_or_default();
    let mut citations = Citations::AuthorYear;
    if let Some((_, v)) = vars.iter().rev().find(|(n, _)| n == "--citations") {
        match unquote(v) {
            "numbers" => citations = Citations::Numbers,
            "footnotes" => citations = Citations::Footnotes,
            "margin-notes" => citations = Citations::MarginNotes,
            "author-year" => {}
            v => warnings.push(format!("--citations: author-year, numbers, footnotes or margin-notes, not '{v}'")),
        }
    }
    let mut numbering = Numbering::None;
    if let Some((_, v)) = vars.iter().rev().find(|(n, _)| n == "--math-font") {
        st.math_font = Some(v.trim().trim_matches(['"', '\'']).to_string());
    }
    if let Some((_, v)) = vars.iter().rev().find(|(n, _)| n == "--image-dpi") {
        match image_dpi(unquote(v)) {
            Some(dpi) => st.image_dpi = dpi,
            None => warnings.push(format!("--image-dpi: 36 to 2400 or none, not '{v}'")),
        }
    }
    if let Some((_, v)) = vars.iter().rev().find(|(n, _)| n == "--numbering") {
        match unquote(v) {
            "chapters" => numbering = Numbering::Chapters,
            "sections" => numbering = Numbering::Sections,
            "none" => {}
            v => warnings.push(format!("--numbering: chapters, sections or none, not '{v}'")),
        }
    }
    let mut code_colors = true;
    if let Some((_, v)) = vars.iter().rev().find(|(n, _)| n == "--code-colors") {
        match unquote(v) {
            "none" => code_colors = false,
            "auto" => {}
            v => warnings.push(format!("--code-colors: auto or none, not '{v}'")),
        }
    }
    // Some(None): as the rest of the code
    let mut parts: [Option<Option<Rgb>>; PARTS] = [None; PARTS];
    st.hyphenation_file = Some(format!("hyphen.{}", language.patterns()));
    st.quotes = language;

    let is = |d: &Decl, sel: &str, prop: &str| d.selector == sel && d.prop == prop;
    let bad = |d: &Decl, warnings: &mut Vec<String>| warnings.push(format!("{}: cannot read '{}: {}'", d.at, d.prop, d.value));

    // what the others are relative to: size, paper, line height
    let at_body = Rel { em: 11 * PT, percent: Some(11 * PT), lh: None };
    for d in decls.iter().filter(|d| is(d, "body", "font-size")) {
        match length(&d.value, at_body) {
            Some(s) if s > 0 => st.size = s,
            _ => bad(d, &mut warnings),
        }
    }
    let size = st.size;
    let em = Rel::em(size);
    for d in decls.iter().filter(|d| d.selector == "@page") {
        match d.prop.as_str() {
            "size" => match page_size(&d.value) {
                Some((w, h)) => (st.paper_width, st.paper_height) = (w, h),
                None => bad(d, &mut warnings),
            },
            "margin" => match sides(&d.value).and_then(|s| Some([length(s[0], em)?, length(s[1], em)?, length(s[2], em)?, length(s[3], em)?])) {
                Some([t, r, b, l]) => (st.top, st.right, st.bottom, st.left) = (t, r, b, l),
                None => bad(d, &mut warnings),
            },
            "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => match length(&d.value, em) {
                Some(v) => match &d.prop[7..] {
                    "top" => st.top = v,
                    "right" => st.right = v,
                    "bottom" => st.bottom = v,
                    _ => st.left = v,
                },
                None => bad(d, &mut warnings),
            },
            "background" | "background-color" => match background(&d.value) {
                Some(b) => st.background = b,
                None => bad(d, &mut warnings),
            },
            _ => unsupported(d, &mut warnings),
        }
    }
    let mut line_height = size + 2 * PT;
    for d in decls.iter().filter(|d| is(d, "body", "line-height")) {
        let v = match d.value.parse::<f64>() {
            Ok(f) => Some((f * f64::from(size)).round() as i32),
            Err(_) => length(&d.value, Rel { percent: Some(size), ..em }),
        };
        match v {
            Some(v) if v > 0 => line_height = v,
            _ => bad(d, &mut warnings),
        }
    }
    if st.line_length() <= 0 || st.top + st.bottom + 2 * line_height > st.paper_height {
        warnings.push("the margins leave no room for text; 1in all round instead".into());
        (st.top, st.right, st.bottom, st.left) = (72_000, 72_000, 72_000, 72_000);
    }
    st.leading = fit_line_height(line_height, st.paper_height, st.top, st.bottom);
    let lh = st.leading;
    let space = Rel { em: size, percent: None, lh: Some(lh) };

    // the title's page and the sections'
    let mut lone = [(false, TitlePage { size: size * 2, width: None, color: None, background: None }), (false, TitlePage { size: size * 2, width: None, color: None, background: None })];
    // (45 and 25 mm: DIN 5008, form B)
    let mut address = (false, 127_559, 70_866);
    let mut code = (st.family.clone(), Face::R);
    let mut note = (st.family.clone(), Face::R);
    for d in &decls {
        let v = d.value.as_str();
        let ok = match (d.selector.as_str(), d.prop.as_str()) {
            ("@page", _) | ("body", "font-size" | "line-height") => true,
            ("body", "font-family") => family(v).map(|f| st.family = f).is_some(),
            ("body" | "p", "text-align") => match v {
                "left" | "start" => {
                    st.ragged = true;
                    true
                }
                "justify" => {
                    st.ragged = false;
                    true
                }
                _ => false,
            },
            ("body" | "p", "hyphens") => match v {
                "auto" => true,
                "none" | "manual" => {
                    st.hyphenation_file = None;
                    true
                }
                _ => false,
            },
            ("body", "quotes") => match unquote(words(v).first().unwrap_or(&"")) {
                "„" => {
                    st.quotes = Lang::De;
                    true
                }
                "«" => {
                    st.quotes = Lang::Fr;
                    true
                }
                "“" => {
                    st.quotes = Lang::En;
                    true
                }
                _ => v == "auto",
            },
            ("body", "columns" | "column-count") => columns(v).map(|n| st.columns = n).is_some(),
            (".index", "columns" | "column-count") => columns(v).map(|n| st.index_columns = n).is_some(),
            ("body", "column-gap") => match v {
                "normal" => {
                    st.column_gap = None;
                    true
                }
                _ => length(v, em).filter(|l| *l >= 0).map(|l| st.column_gap = Some(l)).is_some(),
            },
            ("p", "text-indent") => length(v, em).map(|l| st.para_indent = l).is_some(),
            ("p", "orphans") => v.parse().ok().filter(|n| (1..=9).contains(n)).map(|n| st.orphans = n).is_some(),
            ("p", "widows") => v.parse().ok().filter(|n| (1..=9).contains(n)).map(|n| st.widows = n).is_some(),
            // the space between two paragraphs is the larger of both margins
            ("p", "margin") => sides(v)
                .and_then(|s| Some(length(s[0], space)?.max(length(s[2], space)?)))
                .and_then(|l| lines(l, lh))
                .map(|n| st.para_space = n)
                .is_some(),
            ("p", "margin-top" | "margin-bottom") => length(v, space).and_then(|l| lines(l, lh)).map(|n| st.para_space = n).is_some(),
            ("h1" | "h2" | "h3", prop) => {
                let h = &mut st.headings[usize::from(d.selector.as_bytes()[1] - b'1')];
                let own = Rel { em: size + h.size, ..space };
                match prop {
                    "font-family" => family(v).map(|f| h.family = Some(f)).is_some(),
                    "font-size" => length(v, Rel { percent: Some(size), ..em }).filter(|s| *s > 0).map(|s| h.size = s - size).is_some(),
                    "font-weight" => weight(v).map(|b| h.face = with_weight(h.face, b)).is_some(),
                    "font-style" => slant(v).map(|i| h.face = with_slant(h.face, i)).is_some(),
                    "color" => color(v).map(|c| h.color = Some(c)).is_some(),
                    "text-transform" => match v {
                        "uppercase" => {
                            h.caps = true;
                            true
                        }
                        "none" => {
                            h.caps = false;
                            true
                        }
                        _ => false,
                    },
                    "letter-spacing" => match v {
                        "normal" => {
                            h.tracking = 0;
                            true
                        }
                        _ => length(v, own).map(|t| h.tracking = t).is_some(),
                    },
                    "margin-top" if v == "auto" => {
                        h.space_before = None;
                        true
                    }
                    "margin-top" => length(v, space).and_then(|l| lines(l, lh)).map(|n| h.space_before = Some(n)).is_some(),
                    "margin-bottom" => length(v, space).and_then(|l| lines(l, lh)).map(|n| h.space_after = n).is_some(),
                    "break-before" => match v {
                        "page" | "always" => {
                            h.new_page = true;
                            true
                        }
                        "auto" => {
                            h.new_page = false;
                            true
                        }
                        _ => false,
                    },
                    "column-span" => {
                        h.spans = v == "all";
                        matches!(v, "all" | "none")
                    }
                    "border-bottom" => {
                        h.rule = !matches!(v, "none" | "0");
                        true
                    }
                    _ => {
                        unsupported(d, &mut warnings);
                        true
                    }
                }
            }
            ("code", "font-family") => family(v).map(|f| code.0 = f).is_some(),
            ("code", "font-weight") => weight(v).map(|b| code.1 = with_weight(code.1, b)).is_some(),
            ("code", "font-size") => match length(v, Rel { percent: Some(size), ..em }) {
                Some(s) if s > 0 => {
                    st.code_size = (f64::from(s) * 100.0 / f64::from(size)).round() as i32;
                    true
                }
                _ => false,
            },
            ("a", "color") => color(v).map(|c| st.link_color = c).is_some(),
            ("img", "width" | "max-height") => {
                let percent = (d.prop == "width").then(|| st.line_length());
                let l = match v {
                    "auto" | "none" => Some(None),
                    _ => length(v, Rel { percent, ..space }).filter(|l| *l > 0).map(Some),
                };
                match l {
                    Some(l) if d.prop == "width" => st.image_width = l,
                    Some(l) => st.image_height = l,
                    None => {}
                }
                l.is_some()
            }
            (".address", prop @ ("display" | "top" | "left")) => {
                let (show, top, left) = &mut address;
                match prop {
                    "display" => {
                        *show = v != "none";
                        true
                    }
                    "top" => length(v, em).filter(|l| *l >= 0).map(|l| *top = l).is_some(),
                    _ => length(v, em).filter(|l| *l >= 0).map(|l| *left = l).is_some(),
                }
            }
            (page @ (".title-page" | ".section-page"), prop) => {
                let (show, look) = &mut lone[usize::from(page == ".section-page")];
                match prop {
                    "display" => {
                        *show = v != "none";
                        true
                    }
                    "font-size" => length(v, Rel { percent: Some(size), ..em }).filter(|s| *s > 0).map(|s| look.size = s).is_some(),
                    "width" => length(v, Rel { percent: Some(st.line_length()), ..em }).filter(|w| *w > 0).map(|w| look.width = Some(w)).is_some(),
                    "color" => color(v).map(|c| look.color = Some(c)).is_some(),
                    "background" | "background-color" => background(v).map(|b| look.background = b).is_some(),
                    _ => {
                        unsupported(d, &mut warnings);
                        true
                    }
                }
            }
            ("body", "color") => color(v).map(|c| st.text_color = Some(c)).is_some(),
            ("li::marker", "color") => color(v).map(|c| st.marker_color = Some(c)).is_some(),
            (part, "color") if code_part(part).is_some_and(|i| i < KINDS) => {
                let c = if matches!(v, "inherit" | "currentcolor") { Some(None) } else { color(v).map(Some) };
                parts[code_part(part).unwrap_or(0)] = c;
                c.is_some()
            }
            (part, "background" | "background-color") if code_part(part) == Some(KINDS) => {
                let c = if matches!(v, "none" | "transparent") { Some(None) } else { color(v).map(Some) };
                parts[KINDS] = c;
                c.is_some()
            }
            ("pre", "color") => color(v).map(|c| st.code_color = Some(c)).is_some(),
            ("pre", "background" | "background-color") => match v {
                "none" | "transparent" => {
                    st.code_background = None;
                    true
                }
                _ => color(v).map(|c| st.code_background = Some(c)).is_some(),
            },
            (b, prop) if BOXES.contains(&b) => {
                let i = BOXES.iter().position(|x| *x == b).unwrap_or(0) as u8;
                let (top, side) = (i < 3, i % 3);
                let boxes = st.margin_boxes.get_or_insert_with(Vec::new);
                let at = boxes.iter().position(|b| (b.top, b.side) == (top, side)).unwrap_or_else(|| {
                    boxes.push(MarginBox { top, side, content: Vec::new(), size: None, color: None });
                    boxes.len() - 1
                });
                let b = &mut boxes[at];
                match prop {
                    "content" => content(v).map(|c| b.content = c).is_some(),
                    "font-size" => length(v, Rel { percent: Some(size), ..em }).filter(|s| *s > 0).map(|s| b.size = Some(s)).is_some(),
                    "color" => color(v).map(|c| b.color = Some(c)).is_some(),
                    _ => {
                        unsupported(d, &mut warnings);
                        true
                    }
                }
            }
            (".note", "font-family") => family(v).map(|f| note.0 = f).is_some(),
            (".note", "font-weight") => weight(v).map(|b| note.1 = with_weight(note.1, b)).is_some(),
            (".note", "font-style") => slant(v).map(|i| note.1 = with_slant(note.1, i)).is_some(),
            (".note", "font-size") => length(v, Rel { percent: Some(size), ..em }).filter(|s| *s > 0).map(|s| st.note_size = s - size).is_some(),
            (".note", "width") => length(v, em).filter(|w| *w > 0).map(|w| st.note_width = w).is_some(),
            (".note", "margin") => sides(v).and_then(|s| length(s[3], em)).map(|g| st.note_gutter = g).is_some(),
            _ => {
                unsupported(d, &mut warnings);
                true
            }
        };
        if !ok {
            bad(d, &mut warnings);
        }
    }
    // the text's own family again is no family of its own
    for h in &mut st.headings {
        h.family = h.family.take().filter(|f| *f != st.family);
    }
    let [title, section] = lone.map(|(show, look)| show.then_some(look));
    (st.title_page, st.section_page) = (title, section);
    st.address = address.0.then_some((address.1, address.2));
    set_code_colors(&mut st);
    for (c, own) in st.alert_colors.iter_mut().zip(alerts) {
        *c = own.unwrap_or(*c);
    }
    for (c, part) in st.code_colors.iter_mut().zip(parts) {
        *c = part.unwrap_or(*c).filter(|_| code_colors);
    }
    st.code_marked = parts[KINDS].unwrap_or(st.code_marked);
    st.code_font = face_name(&code.0, code.1);
    st.note_font = face_name(&note.0, note.1);
    Ok(Setup { style: st, line_height, lang: language.patterns().into(), citations, numbering, code_colors, warnings })
}

/// how many columns: `2`, or `auto` for one
fn columns(v: &str) -> Option<i32> {
    match v {
        "auto" => Some(1),
        _ => v.parse().ok().filter(|n| (1..=6).contains(n)),
    }
}

/// a color, `none`, or a `linear-gradient` whose colors meet at hard edges
/// (`linear-gradient(100deg, red 60%, navy 60%)`)
#[allow(clippy::option_option)]
fn background(v: &str) -> Option<Option<Background>> {
    if matches!(v, "none" | "transparent") {
        return Some(None);
    }
    let Some(args) = v.strip_prefix("linear-gradient(").and_then(|a| a.strip_suffix(')')) else {
        return Some(Some(Background { angle: 180.0, bands: vec![(color(v)?, Offset::Length(0))] }));
    };
    let mut args = split_outside(args, &[',']);
    let angle = match *args.first()? {
        "to top" => Some(0.0),
        "to right" => Some(90.0),
        "to bottom" => Some(180.0),
        "to left" => Some(270.0),
        a => a.strip_suffix("deg").and_then(|d| d.trim().parse().ok()),
    };
    if angle.is_some() {
        args.remove(0);
    }
    let offset = |s: &str| match s.strip_suffix('%') {
        Some(p) => p.parse().ok().map(Offset::Percent),
        None => length(s, Rel::em(0)).map(Offset::Length),
    };
    let mut bands: Vec<(Rgb, Offset)> = Vec::new();
    let mut end = None;
    for (i, a) in args.iter().enumerate() {
        let w = words(a);
        let c = color(w.first()?)?;
        let at: Vec<Offset> = w[1..].iter().map(|s| offset(s)).collect::<Option<_>>()?;
        if i == 0 {
            bands.push((c, Offset::Length(0)));
        } else {
            // a color begins where the one before ends: no blending
            let (from, start) = (end?, *at.first()?);
            if start != from && start != Offset::Length(0) && start != Offset::Percent(0.0) {
                return None;
            }
            bands.push((c, from));
        }
        end = if i > 0 && at.len() < 2 { None } else { at.last().copied() };
    }
    (!bands.is_empty()).then_some(Some(Background { angle: angle.unwrap_or(180.0), bands }))
}

fn show_background(b: &Background) -> String {
    if let [(c, _)] = b.bands[..] {
        return show_color(c);
    }
    let offset = |o: Offset| match o {
        Offset::Length(l) => show_pt(l),
        Offset::Percent(p) => format!("{p}%"),
    };
    let stops: Vec<String> = b
        .bands
        .iter()
        .enumerate()
        .map(|(i, (c, from))| {
            let from = if i == 0 { String::new() } else { format!(" {}", offset(*from)) };
            let to = b.bands.get(i + 1).map_or_else(String::new, |n| format!(" {}", offset(n.1)));
            format!("{}{from}{to}", show_color(*c))
        })
        .collect();
    format!("linear-gradient({}deg, {})", b.angle, stops.join(", "))
}

/// `"Page " counter(page) " of " counter(pages)`, or `none`
fn content(v: &str) -> Option<Vec<Content>> {
    if matches!(v, "none" | "normal") {
        return Some(Vec::new());
    }
    words(v)
        .into_iter()
        .map(|w| match w {
            "counter(page)" => Some(Content::Page),
            "counter(pages)" => Some(Content::Pages),
            _ if w.starts_with("string(") && w.ends_with(')') => {
                let (name, which) = w[7..w.len() - 1].split_once(',').map_or((&w[7..w.len() - 1], "first"), |(n, k)| (n, k.trim()));
                let level = ["chapter", "section"].iter().position(|n| *n == name.trim())? as u8;
                matches!(which, "first" | "first-except").then(|| Content::Heading { level, except: which == "first-except" })
            }
            _ if w.len() > 1 && w.starts_with(['"', '\'']) => Some(Content::Text(unquote(w).into())),
            _ => None,
        })
        .collect()
}

/// what a style sheet can say about something, for hints
fn properties(selector: &str) -> &'static [&'static str] {
    match selector {
        "@page" => &["size", "margin", "margin-top", "margin-right", "margin-bottom", "margin-left", "background", "background-color"],
        "body" => &["font", "font-size", "font-family", "line-height", "text-align", "hyphens", "quotes", "columns", "column-count", "column-gap", "color"],
        "p" => &["text-align", "hyphens", "text-indent", "orphans", "widows", "margin", "margin-top", "margin-bottom"],
        "h1" | "h2" | "h3" => &[
            "font", "font-family", "font-size", "font-weight", "font-style", "color", "text-transform", "letter-spacing", "margin-top", "margin-bottom", "break-before", "column-span",
            "border-bottom",
        ],
        "code" => &["font", "font-family", "font-weight", "font-size"],
        "a" | "li::marker" => &["color"],
        "img" => &["width", "max-height"],
        "pre" => &["color", "background", "background-color"],
        ".title-page" | ".section-page" => &["display", "font-size", "width", "color", "background", "background-color"],
        ".address" => &["display", "top", "left"],
        ".note" => &["font", "font-family", "font-weight", "font-style", "font-size", "width", "margin"],
        ".index" => &["columns", "column-count"],
        b if BOXES.contains(&b) => &["content", "font-size", "color"],
        _ if code_part(selector).is_some() => &["color"],
        _ => &[],
    }
}

fn unsupported(d: &Decl, warnings: &mut Vec<String>) {
    let what = format!("{}: '{}' of {} does nothing in the PDF", d.at, d.prop, d.selector);
    warnings.push(match crate::suggest::nearest(&d.prop, properties(&d.selector).iter().copied()) {
        Some(p) => format!("{what} (is '{p}' meant?)"),
        None => format!("{what} (for the web alone: @media screen {{ … }})"),
    });
}

/// `A4`, `A4 landscape`, `210mm 297mm`
fn page_size(v: &str) -> Option<(i32, i32)> {
    let w = words(v);
    let paper = |n: &str| PAPERS.iter().find(|p| p.0.eq_ignore_ascii_case(n)).map(|p| (p.1 * PT, p.2 * PT));
    let none = Rel::em(0);
    match w[..] {
        [n] => paper(n).or_else(|| length(n, none).filter(|l| *l > 0).map(|l| (l, l))),
        [n, "landscape"] | ["landscape", n] => paper(n).map(|(w, h)| (w.max(h), w.min(h))),
        [n, "portrait"] | ["portrait", n] => paper(n).map(|(w, h)| (w.min(h), w.max(h))),
        [w, h] => Some((length(w, none).filter(|l| *l > 0)?, length(h, none).filter(|l| *l > 0)?)),
        _ => None,
    }
}

/// the files of style sheets: `sheets` and all they import, also those that
/// are not there (yet)
pub fn files(sheets: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut all = sheets;
    let mut next = 0;
    while next < all.len() {
        let sheet = Sheet::file(&all[next]);
        next += 1;
        let Ok(sheet) = sheet else { continue };
        for rest in strip_comments(&sheet.text).split("@import").skip(1) {
            let name = import_name(rest.split(';').next().unwrap_or(rest));
            let file = sheet.dir.join(name);
            // (`sub/../a.css` is `a.css`)
            let file = file.canonicalize().unwrap_or(file);
            if crate::styles::get(name).is_none() && !all.iter().any(|f| *f == file || f.canonicalize().is_ok_and(|f| f == file)) {
                all.push(file);
            }
        }
    }
    all
}

/// a sheet's text with every `@import` replaced by what it names, for the
/// HTML page (a browser does not know mato's styles)
pub fn inline_imports(sheet: &Sheet) -> Result<String, String> {
    fn inline(sheet: &Sheet, depth: usize) -> Result<String, String> {
        if depth > 8 {
            return Err(format!("{}: @import goes round in circles", sheet.name));
        }
        let mut out = String::new();
        for line in sheet.text.split_inclusive('\n') {
            match line.trim().strip_prefix("@import").and_then(|r| r.trim_end().strip_suffix(';')) {
                Some(r) => {
                    out.push_str(&inline(&sheet.import(import_name(r))?, depth + 1)?);
                    out.push('\n');
                }
                None => out.push_str(line),
            }
        }
        Ok(out)
    }
    inline(sheet, 0)
}

/// a length as one would write it: inches or centimetres when they come
/// out even, else points
fn show_len(v: i32) -> String {
    if v == 0 {
        return "0".into();
    }
    let trim = |s: String| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    for (unit, digits) in [("in", 2), ("cm", 1)] {
        let s = format!("{}{unit}", trim(format!("{:.digits$}", f64::from(v) / if unit == "in" { INCH } else { INCH / 2.54 })));
        if length(&s, Rel::em(0)) == Some(v) {
            return s;
        }
    }
    show_pt(v)
}

fn show_pt(v: i32) -> String {
    let s = format!("{:.3}", f64::from(v) / f64::from(PT));
    format!("{}pt", s.trim_end_matches('0').trim_end_matches('.'))
}

fn show_color(c: Rgb) -> String {
    if [c.0, c.1, c.2].iter().all(|v| v % 257 == 0) {
        return format!("#{:02X}{:02X}{:02X}", c.0 / 257, c.1 / 257, c.2 / 257);
    }
    // 0.3 was given and cut to 19660/65536: a tenth of a percent finds it
    let p = |v: u16| {
        let s = format!("{:.1}", f64::from(v) / 655.36);
        format!("{}%", s.strip_suffix(".0").unwrap_or(&s))
    };
    format!("rgb({} {} {})", p(c.0), p(c.1), p(c.2))
}

/// a page setup written as a style sheet that reads back the same
pub fn write(s: &Setup) -> String {
    use std::fmt::Write as _;
    let st = &s.style;
    let mut o = String::from(":root {\n");
    let _ = writeln!(o, "  --lang: {};", Lang::of(&s.lang).map_or(s.lang.as_str(), |l| l.code()));
    for (n, c) in &st.colors {
        let _ = writeln!(o, "  --{n}: {};", show_color(*c));
    }
    o.push_str("}\n\n");
    let paper = PAPERS
        .iter()
        .find(|p| (p.1 * PT, p.2 * PT) == (st.paper_width, st.paper_height))
        .map_or_else(|| format!("{} {}", show_len(st.paper_width), show_len(st.paper_height)), |p| p.0.to_ascii_uppercase());
    let _ = writeln!(
        o,
        "@page {{\n  size: {paper};\n  margin: {} {} {} {};",
        show_len(st.top),
        show_len(st.right),
        show_len(st.bottom),
        show_len(st.left)
    );
    if let Some(b) = &st.background {
        let _ = writeln!(o, "  background: {};", show_background(b));
    }
    for b in st.margin_boxes.iter().flatten() {
        let parts: Vec<String> = b
            .content
            .iter()
            .map(|c| match c {
                Content::Text(t) => format!("\"{t}\""),
                Content::Page => "counter(page)".into(),
                Content::Pages => "counter(pages)".into(),
                Content::Heading { level, except } => format!("string({}{})", ["chapter", "section"][usize::from(*level)], if *except { ", first-except" } else { "" }),
            })
            .collect();
        let name = BOXES[usize::from(b.side) + if b.top { 0 } else { 3 }];
        let _ = write!(o, "  {name} {{ content: {};", if parts.is_empty() { "none".into() } else { parts.join(" ") });
        if let Some(s) = b.size {
            let _ = write!(o, " font-size: {};", show_pt(s));
        }
        if let Some(c) = b.color {
            let _ = write!(o, " color: {};", show_color(c));
        }
        o.push_str(" }\n");
    }
    o.push_str("}\n\n");
    let _ = writeln!(o, "body {{\n  font: {}/{} {};", show_pt(st.size), show_pt(s.line_height), css_family(&st.family));
    if st.hyphenation_file.is_none() {
        o.push_str("  hyphens: none;\n");
    }
    if Some(st.quotes) != Lang::of(&s.lang) {
        let (open, close) = st.quotes.quotes();
        let _ = writeln!(o, "  quotes: \"{}\" \"{}\";", open.trim(), close.trim());
    }
    o.push_str("}\n\n");
    let space = if st.para_space == 0 { "0".into() } else { format!("{}lh 0 0", st.para_space) };
    let _ = writeln!(
        o,
        "p {{\n  margin: {space};\n  text-indent: {};\n  text-align: {};\n  orphans: {};\n  widows: {};\n}}\n",
        if st.para_indent == 0 { "0".into() } else { show_pt(st.para_indent) },
        if st.ragged { "left" } else { "justify" },
        st.orphans,
        st.widows
    );
    for (i, h) in st.headings.iter().enumerate() {
        let slant = if matches!(h.face, Face::I | Face::BI) { "italic " } else { "" };
        let weight = if matches!(h.face, Face::B | Face::BI) { "bold " } else { "" };
        // always with its style and weight: a browser's headings are bold
        let _ = writeln!(o, "h{} {{\n  font-family: {};", i + 1, css_family(h.family.as_ref().unwrap_or(&st.family)));
        let _ = writeln!(o, "  font-size: {};", show_pt(st.size + h.size));
        let _ = writeln!(o, "  font-weight: {};", if weight.is_empty() { "normal" } else { "bold" });
        let _ = writeln!(o, "  font-style: {};", if slant.is_empty() { "normal" } else { "italic" });
        let _ = writeln!(o, "  text-transform: {};", if h.caps { "uppercase" } else { "none" });
        let _ = writeln!(o, "  letter-spacing: {};", if h.tracking == 0 { "normal".into() } else { show_pt(h.tracking) });
        let _ = writeln!(o, "  border-bottom: {};", if h.rule { "0.5pt solid" } else { "none" });
        if h.new_page {
            o.push_str("  break-before: page;\n");
        }
        if h.spans {
            o.push_str("  column-span: all;\n");
        } else if i == 0 {
            o.push_str("  column-span: none;\n");
        }
        if let Some(c) = h.color {
            let _ = writeln!(o, "  color: {};", show_color(c));
        }
        if let Some(n) = h.space_before {
            let _ = writeln!(o, "  margin-top: {n}lh;");
        }
        if h.space_after > 0 {
            let _ = writeln!(o, "  margin-bottom: {}lh;", h.space_after);
        }
        o.push_str("}\n\n");
    }
    let face = |(fam, face): (&str, Face)| {
        let mut s = format!("  font-family: {};\n", css_family(fam));
        if matches!(face, Face::B | Face::BI) {
            s.push_str("  font-weight: bold;\n");
        }
        if matches!(face, Face::I | Face::BI) {
            s.push_str("  font-style: italic;\n");
        }
        s
    };
    let _ = writeln!(o, "code {{\n{}  font-size: {}%;\n}}\n", face(split_face(&st.code_font)), st.code_size);
    let _ = writeln!(o, "a {{\n  color: {};\n}}\n", show_color(st.link_color));
    for (sel, c) in [("li::marker", st.marker_color), ("pre", st.code_color)] {
        if let Some(c) = c {
            let _ = writeln!(o, "{sel} {{\n  color: {};\n}}\n", show_color(c));
        }
    }
    if let Some(c) = st.code_background {
        let _ = writeln!(o, "pre {{\n  background: {};\n}}\n", show_color(c));
    }
    if let Some(c) = st.text_color {
        let _ = writeln!(o, "@media print {{\n  body {{ color: {}; }}\n}}\n", show_color(c));
    }
    if let Some((top, left)) = st.address {
        let _ = writeln!(o, ".address {{ display: block; top: {}; left: {}; }}", show_pt(top), show_pt(left));
    }
    for (name, t) in [("title", &st.title_page), ("section", &st.section_page)] {
        let Some(t) = t else { continue };
        let _ = writeln!(o, ".{name}-page {{\n  display: block;\n  font-size: {};", show_pt(t.size));
        if let Some(w) = t.width {
            let _ = writeln!(o, "  width: {};", show_pt(w));
        }
        if let Some(b) = &t.background {
            let _ = writeln!(o, "  background: {};", show_background(b));
        }
        if let Some(c) = t.color {
            let _ = writeln!(o, "  color: {};", show_color(c));
        }
        o.push_str("}\n\n");
    }
    if st.image_width.is_some() || st.image_height.is_some() {
        o.push_str("@media print {\n  img {");
        if let Some(w) = st.image_width {
            let _ = write!(o, " width: {};", if w == st.line_length() { "100%".into() } else { show_pt(w) });
        }
        if let Some(h) = st.image_height {
            let _ = write!(o, " max-height: {};", show_pt(h));
        }
        o.push_str(" }\n}\n\n");
    }
    if st.image_dpi > 0 {
        let _ = writeln!(o, ":root {{ --image-dpi: {}; }}\n", st.image_dpi);
    }
    if st.columns > 1 {
        let _ = writeln!(o, "body {{ columns: {}; column-gap: {}; }}\n", st.columns, st.column_gap.map_or_else(|| "normal".into(), show_len));
    } else if let Some(g) = st.column_gap {
        let _ = writeln!(o, "body {{ column-gap: {}; }}\n", show_len(g));
    }
    let _ = writeln!(o, ".index {{ columns: {}; }}\n", st.index_columns);
    let _ = writeln!(o, "/* notes in the margin */\n.note {{\n{}  font-size: {};\n}}\n", face(split_face(&st.note_font)), show_pt(st.size + st.note_size));
    let _ = writeln!(o, "@media print {{\n  .note {{\n    width: {};\n    margin: 0 {};\n  }}\n}}", show_len(st.note_width), show_pt(st.note_gutter));
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeset::preamble;

    fn one(css: &str) -> Setup {
        read(&[Sheet::text("t.css", css)], None).unwrap()
    }

    /// each name that `mato fonts` prints leads back to the font it stands for
    #[test]
    fn colors_of_code() {
        let read = |css: &str| super::read(&[Sheet::text("t", css)], None).unwrap();
        let of = |css: &str| {
            let s = read(css);
            assert!(s.warnings.is_empty(), "{css}: {:?}", s.warnings);
            s.style
        };
        let rgb = |c: &str| super::color(c);
        let (light, dark) = (crate::highlight::LIGHT, crate::highlight::DARK);
        assert_eq!(of("").code_colors[0], rgb(light[0]));
        assert_eq!(of("pre { background: #222; }").code_colors[0], rgb(dark[0]));
        assert_eq!(of("@media print { body { color: white; } }").code_colors[1], rgb(dark[1]));
        let own = of("pre .keyword, pre  code .string { color: #123456; } pre .comment { color: inherit; } pre .marked { background: none; }");
        assert_eq!(own.code_colors[..4], [rgb("#123456"), rgb("#123456"), None, rgb(light[3])]);
        assert_eq!(own.code_marked, None);
        assert_eq!([":root { --image-dpi: 300; }", ":root { --image-dpi: 150dpi; }", ":root { --image-dpi: none; }", ""].map(|s| of(s).image_dpi), [300, 150, 0, 0]);
        assert_eq!(read(":root { --image-dpi: fine; }").warnings.len(), 1);
        assert!(of(":root { --code-colors: none; }").code_colors.iter().all(Option::is_none));
        assert_eq!(read(":root { --code-colors: blue; } pre .type { color: red; } pre .keyword { color: 7; }").warnings.len(), 3);
    }

    #[test]
    fn listed_names_work_in_a_style_sheet() {
        for i in installed_families() {
            let f = family(&format!("\"{}\"", i.name)).unwrap();
            for (face, font) in &i.faces {
                assert_eq!(*font, format!("{f}{face}"), "{}", i.name);
            }
        }
        for (name, _) in crate::fontinstall::known() {
            assert_eq!(css_name(&family(&format!("\"{name}\"")).unwrap()), name);
        }
    }

    #[test]
    fn a_style_written_out_reads_back_the_same() {
        for s in crate::styles::STYLES {
            let want = read(&[Sheet::named(s.name).unwrap()], None).unwrap();
            let back = one(&write(&want));
            assert!(back.warnings.is_empty(), "{:?}", back.warnings);
            assert_eq!(format!("{:#?}", back.style), format!("{:#?}", want.style), "{}", s.name);
        }
    }

    #[test]
    fn columns() {
        let s = one("body { columns: 2; column-gap: 1cm }\nh1 { column-span: none } h2 { column-span: all }\n.index { columns: 3 }");
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        let st = &s.style;
        assert_eq!((st.columns, st.index_columns, st.headings[0].spans, st.headings[1].spans), (2, 3, false, true));
        assert!((st.column_gap() - 28_346).abs() < 2, "{}", st.column_gap());
        let back = one(&write(&s)).style;
        assert_eq!((back.columns, back.index_columns, back.headings[0].spans, back.headings[1].spans), (2, 3, false, true));
        assert!((back.column_gap() - st.column_gap()).abs() < 100);
        assert_eq!(one("body { columns: 0 }").warnings.len(), 1);
    }

    #[test]
    fn an_old_preamble_converts() {
        let mom = ".PAGE 5.8i 9i 1i 1i .75i .75i\n.PAPER A5\n.FAMILY Alegreya\n.PT_SIZE 11\n.AUTOLEAD 2\n\
                   .CODE_FAMILY IosevkaCurlySlab\n.PDF_LINK_COLOR 0.0 0.3 0.9\n.hla den\n.hpf hyphen.den\n";
        let want: Setup = preamble::parse(mom).into();
        assert_eq!(format!("{:?}", want.style), format!("{:?}", PageStyle::diary()));
        let got = one(&write(&want));
        assert_eq!(format!("{:?}", got.style), format!("{:?}", want.style));
        assert_eq!(got.lang, "den");
    }

    #[test]
    fn slides_and_margin_boxes() {
        let s = one("@page { size: A5; @bottom-right { content: \"Seite \" counter(page) \"/\" counter(pages); color: red }\n margin: 2cm; }\n\
                     h1 { break-before: page } .title-page { display: block; font-size: 200% }\nimg { width: 50%; max-height: 3cm }");
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        let boxes = s.style.margin_boxes.unwrap();
        assert_eq!(boxes.len(), 1);
        assert_eq!((boxes[0].top, boxes[0].side, boxes[0].content.len()), (false, 2, 4));
        assert_eq!(s.style.left, 56_693);
        assert!(s.style.headings[0].new_page && !s.style.headings[1].new_page);
        assert_eq!(s.style.title_page.unwrap().size, 22 * PT);
        assert_eq!(s.style.image_width, Some((421_000 - 2 * 56_693) / 2));
        // none: no page number; elsewhere than in @page: a warning
        assert!(one("@page { @bottom-center { content: none } }").style.margin_boxes.unwrap()[0].content.is_empty());
        assert_eq!(one("@page { }\n@top-left { content: \"x\" }").warnings.len(), 1);
        assert_eq!(one("@page { @top-left { content: url(x) } }").warnings.len(), 1);
    }

    #[test]
    fn backgrounds() {
        let red = (65535, 0, 0);
        let bg = |v: &str| one(&format!("@page {{ background: {v} }}")).style.background;
        assert_eq!(bg("red").unwrap().bands, [(red, Offset::Length(0))]);
        assert!(bg("none").is_none());
        let b = bg("linear-gradient(105deg, red 20%, white 20% 30pt, rgb(0 0 0) 0)").unwrap();
        assert_eq!(b.angle, 105.0);
        assert_eq!(b.bands, [(red, Offset::Length(0)), ((65535, 65535, 65535), Offset::Percent(20.0)), ((0, 0, 0), Offset::Length(30 * PT))]);
        // colors that blend, or nothing at all: a warning
        for v in ["linear-gradient(red, white)", "linear-gradient(red 20%, white 40%)", "linear-gradient()", "linear-gradient(to right)", "url(x.png)"] {
            assert_eq!(one(&format!("@page {{ background: {v} }}")).warnings.len(), 1, "{v}");
        }
    }

    #[test]
    fn a_sheet_changes_an_imported_style() {
        let s = one("@import \"modern\";\n:root { --accent: #102030; }\nbody { font-size: 12pt }\n");
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        assert!(s.style.ragged);
        assert_eq!(s.style.size, 12 * PT);
        // the variable is looked up last, so the style's headings follow
        assert_eq!(s.style.headings[1].color, Some((0x10 * 257, 0x20 * 257, 0x30 * 257)));
        assert!(read(&[Sheet::text("t.css", "@import \"nosuch\";")], None).is_err());
    }

    #[test]
    fn the_web_part_is_skipped_and_the_rest_warns_with_its_line() {
        let s = one("@media screen { body { background: red } nav { x: y } }\n@font-face { font-family: X }\n\
                     body { float: left; font-size: huge }\n/* a\n b */ nav { x: y }\nbody { font-size: 12pt }\n");
        assert_eq!(s.warnings.len(), 3, "{:?}", s.warnings);
        assert!(s.warnings.iter().any(|w| w.starts_with("t.css:5: 'nav'")), "{:?}", s.warnings);
        assert!(s.warnings.iter().any(|w| w.starts_with("t.css:3: cannot read 'font-size: huge'")), "{:?}", s.warnings);
        assert_eq!(s.style.size, 12 * PT);
    }

    #[test]
    fn lengths_colors_and_variables() {
        let r = Rel { em: 10_000, percent: Some(20_000), lh: Some(13_000) };
        for (v, want) in [("0", 0), ("1in", 72_000), ("2cm", 56_693), ("10mm", 28_346), ("4pc", 48_000), ("4px", 3_000), ("1.5em", 15_000), ("50%", 10_000), ("1lh", 13_000), ("calc(1em - 1pt)", 9_000)] {
            assert_eq!(length(v, r), Some(want), "{v}");
        }
        assert_eq!(length("3", r), None);
        assert_eq!(length("3furlongs", r), None);
        assert_eq!(color("#f00"), Some((65535, 0, 0)));
        assert_eq!(color("rgb(0% 30% 90%)"), Some((0, 19660, 58982)));
        assert_eq!(color("rgb(255, 0, 0)"), Some((65535, 0, 0)));
        assert_eq!(color("#ää"), None);
        let vars = vec![("--a".to_string(), "var(--b)".to_string()), ("--b".into(), "1pt".into()), ("--c".into(), "var(--c)".into())];
        assert_eq!(resolve("x var(--a) var(--z, 2pt)", &vars, 0).unwrap(), "x 1pt 2pt");
        assert!(resolve("var(--c)", &vars, 0).is_err());
        assert!(resolve("var(--z)", &vars, 0).is_err());
    }

    #[test]
    fn page_language_and_broken_sheets() {
        assert_eq!(one("@page { size: A4 landscape }").style.paper_width, 842_000);
        assert_eq!(one("@page { size: 100mm 200mm; margin: 1cm }").style.paper_width, 283_465);
        assert_eq!(read(&[Sheet::text("t", ":root { --lang: de }")], Some("en")).unwrap().lang, "en");
        assert_eq!(one(":root { --alert-tip: #000000 }").style.alert_colors[..2], [ALERTS[0][0], (0, 0, 0)]);
        assert_eq!(one("body { color: white }").style.alert_colors, ALERTS[1]);
        assert!(one(":root { --lang: de }").style.quotes == Lang::De);
        assert_eq!(one("@page { margin: 10in }").warnings.len(), 1);
        for broken in ["body {", "body { font", "}", "{", "body { font: }", "@media print {", "a { color: var(--x }", "/*", "\"", "p { margin: 1 2 3 4 5 }"] {
            one(broken);
        }
    }

    #[test]
    fn the_files_of_a_sheet_are_those_it_imports_too() {
        let dir = std::env::temp_dir().join(format!("mato-css-files-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let at = |n: &str| dir.join(n);
        std::fs::write(at("a.css"), "/* @import \"no.css\"; */ @import \"modern\"; @import \"sub/b.css\";\n@import url(gone.css); p { }").unwrap();
        // (round in circles)
        std::fs::write(at("sub/b.css"), "@import '../a.css'; @import 'c.css';").unwrap();
        std::fs::write(at("sub/c.css"), "p { }").unwrap();
        let found = files(vec![at("a.css")]);
        for f in ["a.css", "sub/b.css", "sub/c.css", "gone.css"] {
            assert!(found.contains(&at(f)), "{f}: {found:?}");
        }
        assert_eq!(found.len(), 4, "{found:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn slips_are_told() {
        let warnings = |css: &str| read(&[Sheet { name: "s.css".into(), text: css.into(), ..Sheet::named("letter").unwrap() }], None).unwrap().warnings;
        let w = warnings("body { colr: red }\n.nots { color: red }\nh1 { text-decoration: underline }\n");
        assert_eq!(w.len(), 3, "{w:?}");
        assert!(w.iter().any(|w| w.contains("'colr' of body does nothing in the PDF (is 'color' meant?)")), "{w:?}");
        assert!(w.iter().any(|w| w.contains("(is '.note' meant?)")) && w.iter().any(|w| w.contains("@media screen")), "{w:?}");
        // what hints name is something mato reads
        for s in SELECTORS.into_iter().chain(BOXES) {
            for p in properties(s) {
                let css = if s.starts_with('@') && s != "@page" { format!("@page {{ {s} {{ {p}: ??; }} }}") } else { format!("{s} {{ {p}: ??; }}") };
                let w = warnings(&css);
                assert!(!w.iter().any(|w| w.contains("does nothing")), "{s} {p}: {w:?}");
            }
        }
    }
}
