//! grout rendering backend: typesets the syntax tree itself (Knuth-Plass
//! line breaking, hyphenation, page building) and writes groff's
//! intermediate output (groff_out(5)), which `mato::gropdf` (or groff's
//! gropdf) turns into PDF. No troff, no mom involved.
//!
//! The page setup comes from the mom preamble (see `preamble`); without
//! one it is the diary's (A5, Alegreya 11pt). Every line sits on a
//! baseline grid of `leading`, starting one leading below the top margin.
pub mod font;
pub mod hyph;
pub mod para;
pub mod preamble;
pub mod replay;

use std::fmt::Write as _;
use std::rc::Rc;

use crate::syntax::Tree;
use crate::Render;
use hyph::Hyphenator;
use para::{Breaker, Fonts, InChar, Item, Line, PGlyph, ParaBuilder, Style, NOKERN, SHY};

/// basic units per point (devpdf: res 72000 per inch)
pub const PT: i32 = 1000;

#[derive(Debug, Clone)]
pub struct PageStyle {
    /// break paragraphs exactly as troff's `.kp` does (groff's cost
    /// model, no shrinking, the lines beside a drop cap on their own); the
    /// bench sets it to compare everything else with troff. Otherwise
    /// TeX's model: see `para::Breaker::line_cost`
    pub troff_breaking: bool,
    pub paper_width: i32,
    pub paper_height: i32,
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
    pub size: i32,
    pub leading: i32,
    pub para_indent: i32,
    pub family: String,
    pub hyphenation_file: Option<String>,
    /// font for code (groff font name, e.g. `IosevkaCurlySlabR`)
    pub code_font: String,
    /// code size in percent of the text size
    pub code_size: i32,
    /// font of margin notes and chapter marks
    pub note_font: String,
    /// margin note size relative to the text size
    pub note_size: i32,
    pub note_width: i32,
    pub note_gutter: i32,
    /// mato heading levels 0..2 (mom's HEADING 1..3)
    pub headings: [HeadingStyle; 3],
    /// named colors (`.NEWCOLOR`), 16 bit RGB
    pub colors: Vec<(String, (u16, u16, u16))>,
    /// text color of links (mom's `.PDF_LINK_COLOR`, default 0.0 0.3 0.9)
    pub link_color: (u16, u16, u16),
    /// German quotes „…“ instead of English “…” (mom's `.SMARTQUOTES DE`,
    /// or a German `.hla`)
    pub german_quotes: bool,
    /// flush left, ragged right (mom's `.QUAD LEFT`) instead of justified
    pub ragged: bool,
    /// blank grid lines between paragraphs (`.PARA_SPACE`)
    pub para_space: i32,
}

#[derive(Debug, Clone)]
pub struct HeadingStyle {
    pub face: Face,
    /// size relative to the text size
    pub size: i32,
    pub caps: bool,
    pub tracking: i32,
    /// a family of its own (`FAMILY`), else the text's
    pub family: Option<String>,
    /// text color (`COLOR`)
    pub color: Option<(u16, u16, u16)>,
    /// grid lines before and after (`SPACE_BEFORE`, `SPACE_AFTER`); None
    /// before: one line, none at the top of a page
    pub space_before: Option<i32>,
    pub space_after: i32,
    /// a rule below (`RULE`, `NO_RULE`); the diary's date heading has one
    pub rule: bool,
}

impl HeadingStyle {
    fn new(face: Face, size: i32, caps: bool, tracking: i32, rule: bool) -> HeadingStyle {
        HeadingStyle { face, size, caps, tracking, family: None, color: None, space_before: None, space_after: 0, rule }
    }
}

impl PageStyle {
    /// what preamble.mom of the diary sets up
    pub fn diary() -> PageStyle {
        PageStyle {
            troff_breaking: false,
            paper_width: 421_000,
            paper_height: 595_000,
            // .PAGE 5.8i ... 1i 1i sets a 3.8i line; .PAPER A5 afterwards
            // only changes the paper, so the right margin grows
            left: 72_000,
            right: 421_000 - 72_000 - 273_600,
            top: 54_000,
            bottom: 54_000,
            size: 11 * PT,
            leading: 13_167,
            para_indent: 16_500,
            family: "Alegreya".into(),
            hyphenation_file: Some("hyphen.den".into()),
            code_font: "IosevkaCurlySlabR".into(),
            code_size: 80,
            note_font: "GrenzeGothisch".into(),
            note_size: -PT,
            note_width: 48 * PT,
            note_gutter: 11 * PT,
            headings: [
                HeadingStyle::new(Face::R, -PT, true, 0, true),
                HeadingStyle::new(Face::B, -4 * PT, true, 2 * PT, false),
                HeadingStyle::new(Face::I, -PT, false, 0, false),
            ],
            colors: [
                ("grey", "dddddd"),
                ("darkgrey", "888888"),
                ("lightgrey", "eeeeee"),
                ("mato_dark_red", "A62E44"),
                ("mdr", "A62E44"),
                ("mato_dark_blue", "127CA6"),
                ("mdb", "127CA6"),
                ("mato_dark_green", "86A614"),
                ("mdg", "86A614"),
                ("mato_dark_yellow", "D99518"),
                ("mdy", "D99518"),
                ("mato_dark_brown", "A67449"),
            ]
            .iter()
            .map(|(n, h)| (n.to_string(), hex_rgb(h)))
            .collect(),
            // troff turns rgb 0.0 0.3 0.9 into `mr 0 19660 58982`
            link_color: (0, 19660, 58982),
            german_quotes: true,
            ragged: false,
            para_space: 0,
        }
    }

    /// a named color: the preamble's, or groff's basic ones
    fn color(&self, name: &str) -> Option<(u16, u16, u16)> {
        if let Some((_, c)) = self.colors.iter().find(|(n, _)| n == name) {
            return Some(*c);
        }
        match name {
            "red" => Some(hex_rgb("ff0000")),
            "black" => Some(hex_rgb("000000")),
            _ => None,
        }
    }

    /// line spacing of margin notes: their size (2pt below MN_INIT's) + 2pt
    fn mn_lead(&self) -> i32 {
        self.size + self.note_size
    }

    /// the width of a margin note: never wider than the margin it is in
    /// (less its gutter and a little air)
    fn note_w(&self, left: bool) -> i32 {
        let margin = if left { self.left } else { self.right };
        self.note_width.min(margin - self.note_gutter - 6 * PT).max(24 * PT)
    }

    pub fn line_length(&self) -> i32 {
        self.paper_width - self.left - self.right
    }

    /// the link color as mom's `PDF_LINK_COLOR` writes it: 0.0 0.3 0.9
    fn link_color_pdf(&self) -> String {
        let f = |v: u16| {
            let s = format!("{:.3}", f64::from(v) / 65535.0);
            let s = s.trim_end_matches('0');
            if s.ends_with('.') { format!("{s}0") } else { s.to_string() }
        };
        let (r, g, b) = self.link_color;
        format!("{} {} {}", f(r), f(g), f(b))
    }

    /// leading of an image label: a point smaller than the text, two
    /// points lead (the preamble's `.LABELS IMG ... SIZE -1`, AUTOLEAD 2)
    fn label_lead(&self) -> i32 {
        self.size - PT + 2 * PT
    }

    /// size of an image label
    fn label_size(&self) -> i32 {
        self.size - PT
    }

    /// baseline of grid line `n` (1 = first line of the page)
    fn grid(&self, n: i32) -> i32 {
        self.top + n * self.leading
    }

    /// last grid line of a page: troff springs the bottom trap only after
    /// a line has passed it, so the line below the last one above the
    /// bottom margin still goes on the page
    fn lines_per_page(&self) -> i32 {
        (self.paper_height - self.bottom - self.top - 1) / self.leading + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Face {
    R,
    I,
    B,
    BI,
    Code,
    Gothic,
}

const F_R: usize = 0;
const F_GOTHIC: usize = 5;

fn hex_rgb(hex: &str) -> (u16, u16, u16) {
    let c = |i: usize| u16::from_str_radix(&hex[i..i + 2], 16).unwrap() * 257;
    (c(0), c(2), c(4))
}

struct DropCap {
    glyph: PGlyph,
    /// the letter, for the PDF's text (see `Line::actual`)
    ch: char,
    lines: usize,
    /// the letter at text size, for when mom gives up on the drop cap
    plain: Option<PGlyph>,
}

enum Block {
    /// `notes`: right margin notes, which mom sets level with the
    /// paragraph's first line
    Para { items: Vec<Item>, indent: bool, dropcap: Option<DropCap>, notes: Vec<Vec<Item>>, item: Option<ListItem> },
    /// a left margin note (mato's level 3 heading), level with the next line
    LeftNote { items: Vec<Item> },
    /// `title` and `name` for the PDF bookmark (mom's pdfmark /OUT)
    Heading { level: u8, items: Vec<Item>, title: String, name: String },
    Space,
    /// the blank line mom sets for an empty paragraph before a list or a
    /// code block; unlike `Space` it is kept at the top of a page
    Blank,
    ChapterMark { text: Vec<InChar>, color: Option<String> },
    /// a code block: mom's QUOTE with CODE, one output line per source line
    Code { lines: Vec<Line> },
    /// mom's PDF_IMAGE, centered, with its label below
    Image(Image),
    /// `//.SP n`: n lines of space (negative: up)
    Skip(i32),
    /// `//.NEWPAGE`, `//.bp`
    NewPage,
    /// `//.ne n`: a new page unless n lines fit
    Need(i32),
}

/// what an image shows: a PDF file, or a diagram grout draws itself
#[derive(Clone)]
enum Pic {
    File(String),
    Drawing(std::rc::Rc<Drawn>),
}

/// a diagram as grout draws it, relative to its top left corner: the
/// shapes as arguments of `x X pdf: path`, the labels as lines
struct Drawn {
    shapes: Vec<String>,
    labels: Vec<DrawnLabel>,
}

struct DrawnLabel {
    /// start and baseline
    x: i32,
    y: i32,
    line: Line,
    color: Option<para::Rgb>,
    /// degrees counterclockwise about a point
    rotate: Option<(f64, i32, i32)>,
}

/// an image as mom's PDF_IMAGE sets it (a float): `path` is None when
/// the file cannot be embedded, which keeps the space but draws nothing
#[derive(Clone)]
struct Image {
    path: Option<Pic>,
    w: i32,
    h: i32,
    /// the caption, set as mom's LABEL (italic, a point smaller, grey)
    label: Option<Line>,
}

/// measured from troff-kp with the diary preamble: the text after an
/// image resumes on the first grid line at least `IMG_SHIM` plus one
/// leading below the image (plus the label's leading), and the label's
/// baseline is `LABEL_DROP` below the image
const IMG_SHIM: i32 = 3841;
/// the same for a float mom deferred to the top of the next page
const IMG_SHIM_DEFERRED: i32 = 14813;
const LABEL_DROP: i32 = 13647;

/// a list item paragraph: all its lines start at `text_x`, the bullet
/// sits at `bullet_x` (both relative to the left margin)
#[derive(Clone)]
struct ListItem {
    text_x: i32,
    bullet_x: i32,
    bullet: PGlyph,
}

/// mato's mom output shifts every list level by 18p (`.SHIFT_LIST 18p`)
const LIST_SHIFT: i32 = 18 * PT;

/// how a document's lines came out: what tests/typography.rs holds the
/// line breaking to
#[derive(Debug, Clone, Default)]
pub struct TypoStats {
    pub justified: usize,
    /// lines whose widest space is beyond 1.25x, 1.6x, 2x its natural width
    pub over_125: usize,
    pub over_16: usize,
    pub over_2: usize,
    /// lines ending with a hyphen, and the third or later of them in a row
    pub hyphenated: usize,
    pub hyphen_runs: usize,
    /// hyphenated with fewer than three letters on a side
    pub edge_hyphens: usize,
    /// rivers (see `rivers`)
    pub rivers: usize,
    /// hyphenated inside a compound's part, where it had a joint
    pub weak_hyphens: usize,
    /// paragraphs of 2+ lines whose last line is a single word shorter
    /// than a sixth of the measure
    pub short_last: usize,
    pub paragraphs: usize,
}

pub struct Renderer {
    /// the last document's line statistics (shared, so a caller can keep
    /// a handle while the renderer is boxed)
    pub stats: std::rc::Rc<std::cell::RefCell<TypoStats>>,
    /// the typography debug view's notes from setting the pages (levers),
    /// printed with its summary
    typo_notes: std::cell::RefCell<Vec<String>>,
    /// the typography debug view: None off, Some(false) on, Some(true)
    /// with kerns; from MATO_DEBUG_TYPO unless set
    pub typo: Option<bool>,
    /// the debug view's summary of the last document, one line each
    /// (shared, like `stats`)
    pub typography: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    style: PageStyle,
    fonts: Fonts,
    font_names: Vec<String>,
    /// per heading level, the index of its family's roman face; 0 for the
    /// text's family
    heading_fam: [usize; 3],
    hyph: Option<std::sync::Arc<Hyphenator>>,
    /// the words of the document and of the word list (`MATO_WORDS`, or
    /// ~/.local/share/mato/words.txt), lower case: a compound's joints
    lexicon: std::collections::HashSet<String>,
    pub warnings: Vec<String>,
}

pub fn new(style: PageStyle) -> Result<Renderer, String> {
    let fam = &style.family;
    let mut font_names: Vec<String> = ["R", "I", "B", "BI"].iter().map(|s| format!("{fam}{s}")).collect();
    font_names.push(style.code_font.clone());
    font_names.push(style.note_font.clone());
    // a heading family of its own: its four faces after these
    let mut heading_fam = [0usize; 3];
    for (i, h) in style.headings.iter().enumerate() {
        let Some(f) = h.family.as_ref().filter(|f| **f != style.family) else { continue };
        // its four faces in a row (a margin note's family is one face)
        let faces: Vec<String> = ["R", "I", "B", "BI"].iter().map(|s| format!("{f}{s}")).collect();
        heading_fam[i] = match (0..font_names.len()).find(|&at| font_names[at..].starts_with(&faces)) {
            Some(at) => at,
            None => {
                font_names.extend(faces);
                font_names.len() - 4
            }
        };
    }
    let fonts = Fonts::new(&font_names)?;
    let hyph = match &style.hyphenation_file {
        Some(f) => Some(Hyphenator::shared(f)?),
        None => None,
    };
    Ok(Renderer { stats: Default::default(), typo_notes: Default::default(), typo: TypoDebug::level(), typography: Default::default(), style, fonts, font_names, heading_fam, hyph, lexicon: Default::default(), warnings: Vec::new() })
}

/// the typography debug view as MATO_DEBUG_TYPO asks for it: None off,
/// Some(false) on, Some(true) with kerns
pub fn typo_from_env() -> Option<bool> {
    TypoDebug::level()
}

/// the word list for a compound's joints, read once
fn word_list() -> &'static std::collections::HashSet<String> {
    static WORDS: std::sync::OnceLock<std::collections::HashSet<String>> = std::sync::OnceLock::new();
    WORDS.get_or_init(|| {
        let path = std::env::var_os("MATO_WORDS")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share/mato/words.txt")));
        path.and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| t.split_whitespace().filter(|w| !w.starts_with('#')).map(str::to_lowercase).collect())
            .unwrap_or_default()
    })
}

/// the document's words of three letters or more, lower case (a loop,
/// not recursion: a long document's `Cat`s nest thousands deep)
fn vocabulary(t: &Tree, out: &mut std::collections::HashSet<String>) {
    let mut stack = vec![t];
    while let Some(t) = stack.pop() {
        match t {
            Tree::Literal(s) => {
                for w in s.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() >= 3) {
                    out.insert(w.to_lowercase());
                }
            }
            Tree::Document(_, b) | Tree::Color(b) | Tree::ChapterMark(b) | Tree::Heading(b, ..) | Tree::Bold(b) | Tree::Italic(b)
            | Tree::BoldItalic(b) | Tree::SmallCaps(b) | Tree::Quote(b) | Tree::Footnote(b) | Tree::RightSidenote(b)
            | Tree::DocRef(_, b) | Tree::List(b, _) | Tree::ListItem(b, _) => stack.push(b),
            Tree::HyperRef(a, b) | Tree::Cat(a, b) => {
                stack.push(b);
                stack.push(a);
            }
            _ => {}
        }
    }
}

/// no-break spaces where a line should not break (mato's own breaking):
/// "z. B.", "S. 12", "Dr. Müller", "5 km", "189 €", "2. Dezember"
fn tie_spaces(s: &str) -> String {
    const NUMBERED: [&str; 10] = ["S.", "Nr.", "Abb.", "Kap.", "Bd.", "Tab.", "Fn.", "ca.", "Nr", "No."];
    const TITLES: [&str; 6] = ["Dr.", "Prof.", "Hr.", "Fr.", "St.", "Mr."];
    const UNITS: [&str; 36] = [
        "km", "m", "cm", "mm", "kg", "g", "mg", "t", "l", "ml", "h", "min", "s", "Uhr", "km/h", "m²", "m³", "°C", "°", "%",
        "€", "$", "EUR", "Euro", "Std.", "Min.", "Sek.", "Mio.", "Mrd.", "Tsd.", "Prozent", "Grad", "Meter", "Kilometer",
        "Stunden", "Minuten",
    ];
    const MONTHS: [&str; 24] = [
        "Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November",
        "Dezember", "Jan.", "Feb.", "Mär.", "Apr.", "Jun.", "Jul.", "Aug.", "Sep.", "Sept.", "Okt.", "Nov.", "Dez.",
    ];
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<char> = chars.clone();
    for i in 0..chars.len() {
        if chars[i] != ' ' {
            continue;
        }
        let a = chars[..i].iter().rposition(|c| c.is_whitespace()).map_or(0, |p| p + 1);
        let b = chars[i + 1..].iter().position(|c| c.is_whitespace()).map_or(chars.len(), |p| i + 1 + p);
        let prev: String = chars[a..i].iter().collect();
        let next: String = chars[i + 1..b].iter().collect();
        if prev.is_empty() || next.is_empty() {
            continue;
        }
        // the next word without trailing punctuation ("km," "€.")
        let bare = next.trim_end_matches([',', ';', ':', '!', '?', ')']);
        let bare = if bare.ends_with('.') && !UNITS.contains(&bare) && !MONTHS.contains(&bare) { &bare[..bare.len() - 1] } else { bare };
        let pc: Vec<char> = prev.chars().collect();
        let nc: Vec<char> = next.chars().collect();
        let initial = |c: &[char]| c.len() == 2 && c[0].is_alphabetic() && c[1] == '.';
        // also times and ranges: „9:15 Uhr“, „14–18 Uhr“
        let number = pc.iter().all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | ':' | '\u{2013}'))
            && pc.first().is_some_and(char::is_ascii_digit);
        let day = pc.len() <= 3 && pc.last() == Some(&'.') && pc[..pc.len() - 1].iter().all(char::is_ascii_digit) && pc.len() >= 2;
        // a dash never starts a line: „Spaß – kein“ breaks after it
        let tie = next == "\u{2013}" || next == "\u{2014}"
            || (initial(&pc) && nc.len() >= 2 && nc[0].is_alphabetic() && nc[1] == '.')
            || (NUMBERED.contains(&prev.as_str()) && nc[0].is_ascii_digit())
            || (TITLES.contains(&prev.as_str()) && nc[0].is_uppercase())
            || (number && !day && UNITS.contains(&bare))
            || (day && MONTHS.contains(&bare));
        if tie {
            out[i] = '\u{a0}';
        }
    }
    out.into_iter().collect()
}

/// split a literal into characters, resolving the groff escapes mato's
/// canonicalizer produces (`\[name]`, `\(xx`, `\&`, `\-`, `\\`)
fn literal_chars(s: &str) -> Vec<InChar> {
    let mut out = Vec::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(InChar::Char(c));
            continue;
        }
        match it.next() {
            Some('[') => {
                let name: String = it.by_ref().take_while(|&c| c != ']').collect();
                out.push(InChar::Name(name));
            }
            Some('(') => {
                let name: String = it.by_ref().take(2).collect();
                out.push(InChar::Name(name));
            }
            // \% marks the word's only allowed hyphenation points
            Some('%') => out.push(InChar::Char(SHY)),
            Some('&') | Some(':') => {}
            Some('-') => out.push(InChar::Name("mi".into())),
            Some('e') | Some('\\') => out.push(InChar::Char('\\')),
            Some('~') | Some(' ') => out.push(InChar::Char('\u{a0}')),
            Some(o) => out.push(InChar::Char(o)),
            None => out.push(InChar::Char('\\')),
        }
    }
    out
}

/// plain text of a subtree (for chapter marks)
fn plain(t: &Tree, out: &mut Vec<InChar>, color: &mut Option<String>) {
    match t {
        Tree::Cat(..) => {
            for p in t.cat_parts() {
                plain(p, out, color);
            }
        }
        Tree::Color(c) => {
            let mut v = Vec::new();
            plain(c, &mut v, &mut None);
            *color = Some(v.iter().map(|c| if let InChar::Char(ch) = c { *ch } else { ' ' }).collect::<String>().trim().to_string());
        }
        Tree::EscapeLit(s) if s == "`" => out.push(InChar::Name("ga".into())),
        Tree::Literal(s) | Tree::EscapeLit(s) => out.extend(literal_chars(s)),
        Tree::Bold(b) | Tree::Italic(b) | Tree::BoldItalic(b) | Tree::SmallCaps(b) | Tree::InlineCode(b) => plain(b, out, color),
        Tree::Quote(b) => {
            out.push(InChar::Name("lq".into()));
            plain(b, out, color);
            out.push(InChar::Name("rq".into()));
        }
        Tree::EmDash => out.push(InChar::Name("em".into())),
        Tree::EnDash => out.push(InChar::Name("en".into())),
        _ => {}
    }
}

/// a heading or meta data value as a string in a pdfmark: troff escapes
/// for parentheses, backslashes and anything beyond ASCII
fn pdf_text(chars: &[InChar], german: bool) -> String {
    let mut out = String::new();
    let push = |c: char, out: &mut String| match c {
        '(' | ')' | '\\' => {
            out.push('\\');
            out.push(c);
        }
        c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
        '\u{a0}' => out.push(' '),
        c if c.is_control() => {}
        c => out.push_str(&format!("\\[u{:04X}]", c as u32)),
    };
    // straight double quotes (a heading keeps them as written) become
    // typographic ones, opening and closing in turn
    let (open, close) = if german { ('\u{201E}', '\u{201C}') } else { ('\u{201C}', '\u{201D}') };
    let mut open_quote = true;
    for c in chars {
        match c {
            InChar::Char(ch) if *ch == NOKERN || *ch == SHY => {}
            InChar::Char('"') => {
                push(if open_quote { open } else { close }, &mut out);
                open_quote = !open_quote;
            }
            InChar::Char(ch) => push(*ch, &mut out),
            InChar::Name(n) => {
                let ch = match n.as_str() {
                    "em" => '\u{2014}',
                    "en" => '\u{2013}',
                    "lq" => open,
                    "rq" => close,
                    "Bq" => '\u{201E}',
                    "oq" => '\u{2018}',
                    "cq" => '\u{2019}',
                    "aq" => '\'',
                    "dq" => '"',
                    "ga" => '`',
                    _ => continue,
                };
                push(ch, &mut out);
            }
        }
    }
    out.trim().to_string()
}

/// the keys and values of a meta data block
fn collect_meta(t: &Tree, out: &mut Vec<(String, String)>) {
    match t {
        Tree::Cat(..) => {
            for p in t.cat_parts() {
                collect_meta(p, out);
            }
        }
        Tree::MetaDataItem(k, v) => out.push((k.to_lowercase(), v.clone())),
        _ => {}
    }
}

struct Collector<'a> {
    r: &'a Renderer,
    blocks: Vec<Block>,
    cur: Option<ParaBuilder<'a>>,
    dropcap: Option<DropCap>,
    after_heading: bool,
    /// set text in capitals (heading styles with CAPS)
    caps: bool,
    /// the font index of the roman face R, I, B, BI count from: 0 for the
    /// text's family, another for a heading's (`HeadingStyle::family`)
    fam_base: usize,
    /// footnote bodies, indexed by `Item::Mark`
    footnotes: Vec<Vec<Item>>,
    /// right margin notes of the current paragraph
    notes: Vec<Vec<Item>>,
    /// a left margin note eats the VSpace the parser puts after headings
    skip_vspace: bool,
    /// a right margin note was just closed: mom.rs emits it on lines of
    /// its own, so a source line break right after it becomes an empty
    /// input line, i.e. a paragraph break plus a blank line in troff
    after_note: bool,
    /// the next paragraph continues one split by such a blank line
    no_indent: bool,
    /// the previous node was a paragraph break
    at_para_break: bool,
    /// an empty input line followed the paragraph break: troff sets a
    /// blank line and mom's DROPCAP then just prints the letter
    blank_line: bool,
    /// force the first-line indent of the current paragraph
    force_indent: bool,
    warnings: Vec<String>,
    /// the "links as plain text" warning was given
    /// color of the text being collected (inside a link)
    color: Option<para::Rgb>,
    /// the link around the text being collected: its annotation
    link: Option<Rc<str>>,
    /// the meta data block's keys and values
    meta: Vec<(String, String)>,
    /// the paragraph being collected is a list item
    item: Option<ListItem>,
    /// mom.rs ends a code block without a newline, so the line break
    /// after it only ends the `.QUOTE OFF` line
    eat_linebreak: bool,
    /// a list or code block just ended: an empty source line after it is
    /// an empty troff input line, i.e. a blank line
    after_block: bool,
    /// text right after a list or code block comes without `.PP`, so it
    /// gets no first-line indent
    cont_text: bool,
}

impl<'a> Collector<'a> {
    fn new(r: &'a Renderer) -> Self {
        Collector {
            r,
            blocks: Vec::new(),
            cur: None,
            dropcap: None,
            after_heading: false,
            caps: false,
            fam_base: 0,
            footnotes: Vec::new(),
            notes: Vec::new(),
            skip_vspace: false,
            after_note: false,
            no_indent: false,
            at_para_break: false,
            blank_line: false,
            force_indent: false,
            warnings: Vec::new(),
            color: None,
            link: None,
            meta: Vec::new(),
            item: None,
            eat_linebreak: false,
            after_block: false,
            cont_text: false,
        }
    }

    /// set `t` as a separate run of items (footnotes, margin notes)
    fn sub_items(&mut self, t: &Tree, face: Face, size: i32, prefix: Vec<Item>, hyph_min: (usize, usize)) -> Vec<Item> {
        let mut sub = Collector::new(self.r);
        let mut pb = self.r.para_builder();
        pb.hyph_min = hyph_min;
        pb.push_items(prefix);
        sub.cur = Some(pb);
        sub.walk(t, face, size);
        let (items, w) = sub.cur.take().map(|b| b.finish()).unwrap_or_default();
        self.warnings.extend(w);
        self.warnings.extend(sub.warnings);
        items
    }

    fn style(&self, face: Face, size: i32) -> Style {
        let font = match face {
            Face::R => self.fam_base,
            Face::I => self.fam_base + 1,
            Face::B => self.fam_base + 2,
            Face::BI => self.fam_base + 3,
            Face::Code => 4,
            Face::Gothic => F_GOTHIC,
        };
        let size = if face == Face::Code { size * self.r.style.code_size / 100 } else { size };
        Style { font, size }
    }

    /// a `//` line: the groff requests that move text are set, the ones
    /// grout has no use for are dropped quietly, anything else warns
    fn groff_line(&mut self, line: &str, was_para_break: bool) {
        let mut words = line.split_whitespace();
        let req = words.next().unwrap_or("");
        let arg = words.next();
        // any request between two paragraphs leaves mom's empty `.PP`
        // behind: a blank line
        let blank_only = |c: &mut Self| {
            if was_para_break {
                c.end_para();
                c.blocks.push(Block::Blank);
            }
        };
        let Some(name) = req.strip_prefix('.').or_else(|| req.strip_prefix('\'')) else {
            self.warnings.push(format!("groff line '{line}' is not a request, left out"));
            return;
        };
        let block = match name {
            // grout's hyphenation already treats umlauts as letters
            "hcode" => return blank_only(self),
            "SP" | "sp" | "ALD" | "SPACE" => {
                let l = self.r.style.leading;
                // `v` is a line; a number without unit too
                let amount = match arg {
                    None => Some(l),
                    Some(a) => match a.strip_suffix('v') {
                        Some(n) => n.parse::<f64>().ok().map(|n| (n * l as f64).round() as i32),
                        None if a.parse::<f64>().is_ok() => a.parse::<f64>().ok().map(|n| (n * l as f64).round() as i32),
                        None => preamble::length(a, 'v', self.r.style.size),
                    },
                };
                let Some(amount) = amount else {
                    self.warnings.push(format!("groff line '{line}': length not understood, left out"));
                    return;
                };
                let lines = (amount as f64 / l as f64).round() as i32;
                if lines * l != amount {
                    self.warnings.push(format!("groff line '{line}': grout keeps the line grid, {lines} line(s)"));
                }
                Block::Skip(lines)
            }
            "NEWPAGE" | "bp" => Block::NewPage,
            "ne" | "NEED" => {
                let l = self.r.style.leading;
                let need = arg.and_then(|a| match a.strip_suffix('v') {
                    Some(n) => n.parse::<f64>().ok().map(|n| n.ceil() as i32),
                    None => preamble::length(a, 'v', self.r.style.size).map(|u| (u + l - 1) / l),
                });
                Block::Need(need.unwrap_or(1))
            }
            _ => {
                self.warnings.push(format!("groff line '{line}' is not understood by grout, left out"));
                return blank_only(self);
            }
        };
        self.end_para();
        // like a code block: an empty paragraph before it is a blank line;
        // troff sets it after a `.ne` (on the new page), not after `.bp`
        let blank = was_para_break && !matches!(block, Block::NewPage);
        let after = matches!(block, Block::Need(_));
        if blank && !after {
            self.blocks.push(Block::Blank);
        }
        self.blocks.push(block);
        if blank && after {
            self.blocks.push(Block::Blank);
        }
        self.after_heading = false;
        self.eat_linebreak = true;
        self.after_block = true;
        self.cont_text = true;
    }

    /// an image node: the size in points (the parser's default is
    /// 100x100), the file as the image converter left it (SVG is PDF by
    /// now), the caption as a label line
    /// a Pikchr drawing in grout's units at scale `k`: its shapes as
    /// they are, its labels set in the document's fonts, at Pikchr's
    /// label size (half a point per SVG unit), their middle (between
    /// baseline and cap height) where Pikchr puts it
    fn drawn(&mut self, d: &crate::diagram::Drawing, k: f64) -> Drawn {
        use crate::diagram::{Anchor, Seg};
        let f = k * f64::from(PT) / 2.0;
        let u = |v: f64| (v * f).round() as i32;
        let c16 = |(r, g, b): (u8, u8, u8)| format!("{},{},{}", u32::from(r) * 257, u32::from(g) * 257, u32::from(b) * 257);
        let shapes = d
            .shapes
            .iter()
            .map(|sh| {
                let mut a = String::new();
                if let Some(c) = sh.fill {
                    let _ = write!(a, "f={} ", c16(c));
                }
                if let Some(st) = &sh.stroke {
                    let _ = write!(a, "s={} w={} ", c16(st.color), u(st.width));
                    if let Some((on, off)) = st.dash {
                        let _ = write!(a, "d={},{} ", u(on), u(off));
                    }
                    if st.round {
                        a.push_str("j=1 ");
                    }
                }
                for seg in &sh.segs {
                    let _ = match *seg {
                        Seg::M(x, y) => write!(a, "M {} {} ", u(x), u(y)),
                        Seg::L(x, y) => write!(a, "L {} {} ", u(x), u(y)),
                        Seg::C(x1, y1, x2, y2, x, y) => write!(a, "C {} {} {} {} {} {} ", u(x1), u(y1), u(x2), u(y2), u(x), u(y)),
                        Seg::Z => write!(a, "Z "),
                    };
                }
                a.trim_end().to_string()
            })
            .collect();
        let mut labels = Vec::new();
        for l in &d.labels {
            let size = (crate::diagram::LABEL_SIZE * l.scale * f).round() as i32;
            let face = match (l.mono, l.bold, l.italic) {
                (true, ..) => Face::Code,
                (false, true, true) => Face::BI,
                (false, true, false) => Face::B,
                (false, false, true) => Face::I,
                _ => Face::R,
            };
            // the code face at the size asked for, not the code size
            let st = Style { size, ..self.style(face, size) };
            let chars: Vec<InChar> = l.text.chars().map(InChar::Char).collect();
            let Some(line) = self.r.plain_line(&chars, st) else { continue };
            let font = self.r.fonts.get(st.font);
            let cap = font.lookup_char('H').map_or(650, |i| font.glyphs[i].height);
            let x = match l.anchor {
                Anchor::Start => u(l.x),
                Anchor::Middle => u(l.x) - line.width / 2,
                Anchor::End => u(l.x) - line.width,
            };
            let y = u(l.y) + font::scale(cap, size) / 2;
            let color = l.color.filter(|c| *c != (0, 0, 0)).map(|(r, g, b)| (u16::from(r) * 257, u16::from(g) * 257, u16::from(b) * 257));
            let rotate = l.rotate.map(|(deg, cx, cy)| (-deg, u(cx), u(cy)));
            labels.push(DrawnLabel { x, y, line, color, rotate });
        }
        Drawn { shapes, labels }
    }

    fn image(&mut self, caption: &Tree, path: &Tree, size_spec: &Tree) -> Image {
        let text = |t: &Tree| {
            let mut v = Vec::new();
            plain(t, &mut v, &mut None);
            v.iter().map(|c| if let InChar::Char(ch) = c { *ch } else { ' ' }).collect::<String>().trim().to_string()
        };
        let (w, h) = match size_spec {
            Tree::ImageSizeSpec(a, b) => (text(a), text(b)),
            _ => (String::new(), String::new()),
        };
        let pts = |v: &str| v.parse::<f64>().ok().filter(|v| *v > 0.0).map(|v| (v * PT as f64).round() as i32);
        let (w, h) = (pts(&w).unwrap_or(100 * PT), pts(&h).unwrap_or(100 * PT));
        let file = text(path);
        let path = if !file.to_lowercase().ends_with(".pdf") {
            self.warnings.push(format!("image {file}: only PDF and SVG can be embedded, space left empty"));
            None
        } else if file.contains(char::is_whitespace) {
            self.warnings.push(format!("image {file}: a path with spaces cannot be embedded, space left empty"));
            None
        } else {
            match std::fs::canonicalize(&file) {
                Ok(p) => Some(Pic::File(p.to_string_lossy().into_owned())),
                Err(e) => {
                    self.warnings.push(format!("image {file}: {e}, space left empty"));
                    None
                }
            }
        };
        let mut chars = Vec::new();
        plain(caption, &mut chars, &mut None);
        let label = if text(caption).is_empty() {
            None
        } else {
            let st = self.style(Face::I, self.r.style.label_size());
            self.r.plain_line(&chars, st)
        };
        Image { path, w, h, label }
    }

    fn builder(&mut self) -> &mut ParaBuilder<'a> {
        let r = self.r;
        let color = self.color;
        let link = self.link.clone();
        let b = self.cur.get_or_insert_with(|| r.para_builder());
        b.color = color;
        b.link = link;
        b
    }

    fn end_para(&mut self) {
        if let Some(b) = self.cur.take() {
            if b.is_empty() {
                return;
            }
            let (items, w) = b.finish();
            self.warnings.extend(w);
            let dropcap = self.dropcap.take();
            let forced = std::mem::take(&mut self.force_indent);
            self.blank_line = false;
            let item = self.item.take();
            let cont = std::mem::take(&mut self.cont_text);
            // taken by every paragraph: a drop cap paragraph that follows
            // a margin note's blank line must not pass it on (2026-09-18)
            let no_indent = std::mem::take(&mut self.no_indent);
            let indent = forced
                || dropcap.is_none()
                && item.is_none()
                && !cont
                && !no_indent
                && !self.after_heading
                && self.blocks.iter().any(|b| matches!(b, Block::Para { .. } | Block::Code { .. }));
            let notes = std::mem::take(&mut self.notes);
            self.blocks.push(Block::Para { items, indent, dropcap, notes, item });
            self.after_heading = false;
        }
    }

    fn text(&mut self, s: &str, face: Face, size: i32) {
        if !s.is_empty() {
            self.after_note = false;
        }
        if !s.trim().is_empty() {
            self.after_block = false;
        }
        let st = self.style(face, size);
        let tied;
        let s = if self.r.style.troff_breaking {
            s
        } else {
            tied = tie_spaces(s);
            tied.as_str()
        };
        let mut chars = literal_chars(s);
        if self.caps {
            chars = chars
                .into_iter()
                .flat_map(|c| match c {
                    InChar::Char(ch) => ch.to_uppercase().map(InChar::Char).collect::<Vec<_>>(),
                    n => vec![n],
                })
                .collect();
        }
        for c in chars {
            match c {
                InChar::Char(ch) if ch.is_whitespace() && ch != '\u{a0}' => self.builder().push_space(st),
                c => self.builder().push_char(c, st),
            }
        }
    }

    fn walk(&mut self, t: &Tree, face: Face, size: i32) {
        if !matches!(t, Tree::Cat(..) | Tree::LineBreak() | Tree::Empty() | Tree::RightSidenote(_) | Tree::Literal(_)) {
            self.after_note = false;
        }
        if !matches!(t, Tree::Cat(..) | Tree::Empty() | Tree::LineBreak() | Tree::Literal(_) | Tree::List(..) | Tree::ListItem(..) | Tree::CodeBlock(..)) {
            // only an empty line right after a list or code block is a blank line
            self.after_block = false;
            self.eat_linebreak = false;
        }
        let was_para_break = self.at_para_break;
        if !matches!(t, Tree::Cat(..) | Tree::Empty()) {
            self.at_para_break = matches!(t, Tree::Paragraph());
        }
        match t {
            Tree::Document(_, b) => self.walk(b, face, size),
            Tree::Cat(..) => {
                for p in t.cat_parts() {
                    self.walk(p, face, size);
                }
            }
            Tree::Paragraph() => {
                self.end_para();
                self.after_block = false;
                self.cont_text = false;
            }
            Tree::Literal(s) => self.text(s, face, size),
            Tree::EscapeLit(s) if s == "`" => {
                let st = self.style(face, size);
                self.builder().push_char(InChar::Name("ga".into()), st);
            }
            Tree::EscapeLit(s) | Tree::PreformattedLiteral(s) => {
                let st = self.style(face, size);
                for ch in s.chars() {
                    self.builder().push_char(InChar::Char(ch), st);
                }
            }
            Tree::LineBreak() => {
                if std::mem::take(&mut self.eat_linebreak) {
                    return;
                }
                if self.after_block && self.cur.as_ref().is_none_or(|b| b.is_empty()) {
                    self.blocks.push(Block::Space);
                    return;
                }
                if std::mem::take(&mut self.after_note) {
                    self.end_para();
                    self.blocks.push(Block::Space);
                    self.no_indent = true;
                    return;
                }
                if was_para_break && self.cur.as_ref().is_none_or(|b| b.is_empty()) {
                    self.blocks.push(Block::Space);
                    self.blank_line = true;
                    return;
                }
                let st = self.style(face, size);
                self.builder().push_space(st);
            }
            Tree::Bold(b) => self.walk(b, if face == Face::I { Face::BI } else { Face::B }, size),
            Tree::Italic(b) => self.walk(b, if face == Face::B { Face::BI } else { Face::I }, size),
            Tree::BoldItalic(b) => self.walk(b, Face::BI, size),
            Tree::SmallCaps(b) => self.walk(b, face, size),
            Tree::InlineCode(b) => self.walk(b, Face::Code, size),
            Tree::EmDash => {
                let st = self.style(face, size);
                self.builder().push_char(InChar::Name("em".into()), st);
            }
            Tree::PassThrough(line) => self.groff_line(line, was_para_break),
            Tree::EnDash => {
                let st = self.style(face, size);
                self.builder().push_char(InChar::Name("en".into()), st);
            }
            Tree::DropCap(c, _) if self.blank_line => {
                let st = self.style(face, size);
                self.builder().push_char(InChar::Char(*c), st);
                self.force_indent = true;
            }
            Tree::DropCap(c, lines) => {
                self.end_para();
                let st = Style { font: F_R, size: self.r.dropcap_size(*lines as usize) };
                let plain = self.r.fonts.glyph(self.style(face, size), &InChar::Char(*c));
                match self.r.fonts.glyph(st, &InChar::Char(*c)) {
                    Some(glyph) => self.dropcap = Some(DropCap { glyph, ch: *c, lines: *lines as usize, plain }),
                    None => self.warnings.push(format!("no glyph for drop cap {}", *c)),
                }
            }
            Tree::Heading(b, level, _name) if *level >= 3 => {
                // mom.rs: .SPACE -1v / .MN LEFT / text / .MN OFF
                self.end_para();
                let items = self.sub_items(b, Face::Gothic, size + self.r.style.note_size, Vec::new(), (3, 3));
                self.blocks.push(Block::LeftNote { items });
                self.skip_vspace = true;
            }
            Tree::Heading(b, level, _name) => {
                self.end_para();
                let _name = &*_name;
                // mato level n is mom's HEADING n+1 (see groff/mom.rs);
                // styles as in the diary preamble's HEADING_STYLE lines.
                // level 3 (a left margin note in mom) is not handled yet.
                let h = &self.r.style.headings[(*level as usize).min(2)];
                let (hface, hsize, caps, tracking) = (h.face, size + h.size, h.caps, h.tracking);
                let mut sub = Collector::new(self.r);
                sub.caps = caps;
                sub.fam_base = self.r.heading_fam[(*level as usize).min(2)];
                let mut pb = ParaBuilder::new(&self.r.fonts, None);
                pb.tracking = tracking;
                // mom.rs widens the word space with `.WS +12` wherever it
                // spaces the letters
                if tracking != 0 {
                    pb.word_space = 24;
                }
                sub.cur = Some(pb);
                sub.walk(b, hface, hsize);
                let items = sub.cur.take().map(|b| b.finish().0).unwrap_or_default();
                self.warnings.extend(sub.warnings);
                let mut chars = Vec::new();
                plain(b, &mut chars, &mut None);
                self.blocks.push(Block::Heading { level: *level, items, title: pdf_text(&chars, self.r.style.german_quotes), name: _name.clone() });
                self.after_heading = true;
            }
            Tree::VSpace() => {
                self.end_para();
                if std::mem::take(&mut self.skip_vspace) {
                    return;
                }
                self.blocks.push(Block::Space);
            }
            Tree::Footnote(b) => {
                let num = self.footnotes.len() + 1;
                // marker in the text: 60% size, raised by 30% of the size
                let mut items = self.r.marker(num, size);
                items.push(Item::Mark(num - 1));
                self.builder().push_items(items);
                // the note itself: 2pt smaller, starting with its marker
                let fsz = size - 2 * PT;
                let mut m = self.r.marker(num, fsz);
                m.push(Item::Kern(750));
                let items = self.sub_items(b, Face::R, fsz, m, (2, 2));
                self.footnotes.push(items);
            }
            Tree::RightSidenote(b) => {
                // .MN RIGHT (MN_INIT SIZE -1) then .PT_SIZE -2
                // mom's own environment hyphenates with .hy 14: no break
                // after the first or before the last two letters
                let items = self.sub_items(b, Face::Gothic, size + self.r.style.note_size - 2 * PT, Vec::new(), (3, 3));
                self.notes.push(items);
                // mato emits the note on lines of its own, so the newline
                // after .MN OFF separates the words around it
                let st = self.style(face, size);
                self.builder().push_space(st);
                self.after_note = true;
            }
            Tree::Quote(b) => {
                // mom's smart quotes turn "..." into \(lq...\(rq, with
                // .SMARTQUOTES DE into \(Bq...\(lq, and troff does not
                // kern them with their neighbours
                let (open, close) = if self.r.style.german_quotes { ("Bq", "lq") } else { ("lq", "rq") };
                let st = self.style(face, size);
                let b2 = self.builder();
                b2.push_char(InChar::Char(NOKERN), st);
                b2.push_char(InChar::Name(open.into()), st);
                b2.push_char(InChar::Char(NOKERN), st);
                self.walk(b, face, size);
                let b2 = self.builder();
                b2.push_char(InChar::Char(NOKERN), st);
                b2.push_char(InChar::Name(close.into()), st);
                b2.push_char(InChar::Char(NOKERN), st);
            }
            Tree::ChapterMark(b) => {
                self.end_para();
                let mut text = Vec::new();
                let mut color = None;
                plain(b, &mut text, &mut color);
                self.blocks.push(Block::ChapterMark { text, color });
            }
            Tree::CodeBlock(kind, body) => {
                self.end_para();
                let _ = kind;
                // mom.rs puts `.PP` before the quote; an empty paragraph
                // followed by another block is a blank line in mom
                if was_para_break {
                    self.blocks.push(Block::Blank);
                }
                let mut src = String::new();
                code_text(body, &mut src);
                let st = self.style(Face::Code, size);
                let lines = src.strip_suffix('\n').unwrap_or(&src).split('\n').map(|l| self.r.code_line(l, st)).collect();
                self.blocks.push(Block::Code { lines });
                self.after_heading = false;
                self.eat_linebreak = true;
                self.after_block = true;
                self.cont_text = true;
            }
            // a Pikchr diagram: a PDF image at Pikchr's scale, no wider
            // than the line (mom.rs sets it with PDF_IMAGE too)
            Tree::Diagram(svg) => {
                self.end_para();
                if was_para_break {
                    self.blocks.push(Block::Blank);
                }
                let (w, h) = crate::diagram::size_pt(svg);
                let ll = f64::from(self.r.style.line_length()) / f64::from(PT);
                let k = if w > ll { ll / w } else { 1.0 };
                let (w, h) = ((w * k * f64::from(PT)).round() as i32, (h * k * f64::from(PT)).round() as i32);
                let path = match crate::diagram::drawing(svg) {
                    Ok(d) => Some(Pic::Drawing(std::rc::Rc::new(self.drawn(&d, k)))),
                    Err(e) => {
                        self.warnings.push(format!("diagram: {e}, space left empty"));
                        None
                    }
                };
                self.blocks.push(Block::Image(Image { path, w, h, label: None }));
                self.after_heading = false;
                self.eat_linebreak = true;
                self.after_block = true;
                self.cont_text = true;
            }
            Tree::Image(caption, path, size_spec) => {
                self.end_para();
                // like a code block: mom.rs puts `.PP` before it, and the
                // macro line ends with the source line
                if was_para_break {
                    self.blocks.push(Block::Blank);
                }
                let img = self.image(caption, path, size_spec);
                self.blocks.push(Block::Image(img));
                self.after_heading = false;
                self.eat_linebreak = true;
                self.after_block = true;
                self.cont_text = true;
            }
            Tree::List(b, level) => {
                self.end_para();
                if *level == 0 && was_para_break {
                    self.blocks.push(Block::Blank);
                }
                self.walk(b, face, size);
                self.end_para();
                if *level == 0 {
                    self.after_heading = false;
                    self.after_block = true;
                    self.cont_text = true;
                }
            }
            Tree::ListItem(b, level) => {
                self.end_para();
                if matches!(**b, Tree::Empty()) {
                    return;
                }
                let st = self.style(Face::R, size);
                let Some(bullet) = self.r.fonts.glyph(st, &InChar::Name("bu".into())) else {
                    self.warnings.push("no bullet glyph in the text font".into());
                    return;
                };
                // mom: the bullet at the list's indent, the text after
                // it and a word space
                let step = LIST_SHIFT + bullet.w + self.r.fonts.space_width(st);
                let bullet_x = i32::from(*level) * step + LIST_SHIFT;
                self.item = Some(ListItem { text_x: bullet_x + bullet.w + self.r.fonts.space_width(st), bullet_x, bullet });
                self.walk(b, face, size);
                if self.cur.is_none() {
                    self.builder();
                }
                self.end_para();
            }
            // title, author, doctype: nothing to set in the diary layout
            Tree::Empty() => {}
            Tree::MetaDataBlock(items) => collect_meta(items, &mut self.meta),
            // the link text in mom's link color, with the annotation mom's
            // pdfhref hands to gropdf
            Tree::HyperRef(_, _) | Tree::DocRef(_, _) => {
                let (text, target) = match t {
                    Tree::HyperRef(text, url) => {
                        let mut u = Vec::new();
                        plain(url, &mut u, &mut None);
                        let url: String = u.iter().map(|c| if let InChar::Char(ch) = c { *ch } else { ' ' }).collect();
                        (text, format!("/Action << /Subtype /URI /URI ({}) >>", url.trim()))
                    }
                    Tree::DocRef(name, text) => (text, format!("/Dest /{name}")),
                    _ => unreachable!(),
                };
                let annot: Rc<str> = format!("/Subtype /Link {target} /Border [0 0 0] /Color  [{}]", self.r.style.link_color_pdf()).into();
                let outer = self.color.replace(self.r.style.link_color);
                let outer_link = self.link.replace(annot);
                self.walk(text, face, size);
                self.color = outer;
                self.link = outer_link.clone();
                if let Some(b) = self.cur.as_mut() {
                    b.color = outer;
                    b.link = outer_link;
                }
            }
            // a color colors what follows, as mom's .COLOR does: in a
            // margin note to its end (mom sets the note in an environment
            // of its own)
            Tree::Color(c) => {
                let mut v = Vec::new();
                plain(c, &mut v, &mut None);
                let name: String = v.iter().map(|c| if let InChar::Char(ch) = c { *ch } else { ' ' }).collect();
                match self.r.style.color(name.trim()) {
                    Some(rgb) => self.color = Some(rgb),
                    None => self.warnings.push(format!("unknown color {}", name.trim())),
                }
            }
            other => {
                let name = format!("{other:?}");
                let name = name.split('(').next().unwrap_or("?");
                self.warnings.push(format!("not supported yet: {name}"));
            }
        }
    }
}

/// the source text of a code block (the canonicalizer's groff escapes
/// are resolved per line in `code_line`)
fn code_text(t: &Tree, out: &mut String) {
    match t {
        Tree::Cat(..) => {
            for p in t.cat_parts() {
                code_text(p, out);
            }
        }
        Tree::PreformattedLiteral(s) | Tree::Literal(s) | Tree::EscapeLit(s) => out.push_str(s),
        _ => {}
    }
}

/// something drawn on a page
enum Mark {
    Line { y: i32, x: i32, line: Line, color: Option<(u16, u16, u16)> },
    Rule { y: i32, x: i32, len: i32, thickness: i32 },
    /// a PDF drawn with its top left corner at (x, y)
    Image { y: i32, x: i32, w: i32, h: i32, path: Pic },
    /// a named destination at y and a bookmark to it
    Bookmark { y: i32, name: String, title: String, level: u8 },
}

/// footnote layout (mom defaults with the diary preamble)
const FN_LEAD: i32 = 11 * PT;
const FN_GAP: i32 = 3250;
const FN_RULE: i32 = 48 * PT;

struct Pages<'s> {
    s: &'s PageStyle,
    pages: Vec<Vec<Mark>>,
    /// next free grid line on the current page
    n: i32,
    /// first grid line of the current page: mom starts the first page one
    /// line lower than the following ones
    top_n: i32,
    /// footnote lines collected for the current page
    notes: Vec<Line>,
    /// right margin note lines of the current page (y, x, line); placed
    /// when the page is finished, since lines below the bottom (or the
    /// footnotes) continue at the top of the next page
    margin: Vec<(i32, i32, Line)>,
    /// left margin note lines that run past the bottom; they continue on
    /// the next page's grid
    left_carry: Vec<(i32, Line)>,
    /// footnotes that did not fit where their paragraph started
    deferred_notes: Vec<Line>,
    /// images that did not fit; mom's floats go to the top of the next
    /// page while the text after them fills this one
    deferred_images: Vec<Image>,
}

impl Pages<'_> {
    fn page(&mut self) -> &mut Vec<Mark> {
        self.pages.last_mut().unwrap()
    }

    fn at_top(&self) -> bool {
        self.n == self.top_n
    }

    fn notes_bottom(&self) -> i32 {
        self.s.paper_height - self.s.bottom + 180
    }

    /// y of the footnote rule when `lines` footnote lines are on the page
    fn rule_y(&self, lines: usize) -> i32 {
        self.notes_bottom() - lines as i32 * FN_LEAD - FN_GAP
    }

    /// does a body line fit on grid line `n`, with `extra` more footnote lines?
    fn fits(&self, n: i32, extra: usize) -> bool {
        let notes = self.notes.len() + extra;
        // like the bottom trap: the previous line must lie above the
        // footnote trap. The distance is measured from the references:
        // between 18586 and 22920 units above the rule
        n <= self.s.lines_per_page()
            && (notes == 0 || self.s.grid(n - 1) + self.s.leading + FN_LEAD - FN_GAP < self.rule_y(notes))
    }

    /// troff's next trap below the text: the page bottom, or the footnote
    /// trap above the footnotes collected so far (see `fits`)
    fn trap(&self) -> i32 {
        let bottom = self.s.grid(self.s.lines_per_page() - 1) + 1;
        if self.notes.is_empty() {
            bottom
        } else {
            bottom.min(self.rule_y(self.notes.len()) - self.s.leading - FN_LEAD + FN_GAP)
        }
    }

    fn flush_notes(&mut self) {
        if self.notes.is_empty() {
            return;
        }
        let notes = std::mem::take(&mut self.notes);
        let (x, rule_y) = (self.s.left, self.rule_y(notes.len()));
        self.page().push(Mark::Rule { y: rule_y, x, len: FN_RULE, thickness: 500 });
        for (i, l) in notes.into_iter().enumerate() {
            let y = rule_y + FN_GAP + (i as i32 + 1) * FN_LEAD;
            self.page().push(Mark::Line { y, x, line: l, color: None });
        }
    }

    /// place this page's margin note lines; returns those that do not fit
    fn flush_margin(&mut self) -> Vec<(i32, i32, Line)> {
        // above footnotes a note line needs a full line of room (observed)
        let limit = if self.notes.is_empty() {
            self.s.paper_height - self.s.bottom
        } else {
            self.rule_y(self.notes.len()) - self.s.mn_lead()
        };
        let mut carry = Vec::new();
        for (y, x, l) in std::mem::take(&mut self.margin) {
            if y <= limit && carry.is_empty() {
                self.page().push(Mark::Line { y, x, line: l, color: None });
            } else {
                carry.push((y, x, l));
            }
        }
        carry
    }

    fn new_page(&mut self) {
        let carry = self.flush_margin();
        self.flush_notes();
        self.pages.push(Vec::new());
        self.n = 0;
        self.top_n = 0;
        self.notes = std::mem::take(&mut self.deferred_notes);
        for (i, (x, l)) in std::mem::take(&mut self.left_carry).into_iter().enumerate() {
            let y = self.s.grid(i as i32);
            self.page().push(Mark::Line { y, x, line: l, color: None });
        }
        // continued margin notes start one note line below the top margin
        let mut y = self.s.grid(0) - self.s.leading;
        for (_, x, l) in carry {
            y += self.s.mn_lead();
            self.margin.push((y, x, l));
        }
        for img in std::mem::take(&mut self.deferred_images) {
            self.n = self.image(&img, self.n, IMG_SHIM_DEFERRED);
        }
    }

    /// lines an image takes from its top grid line to the next text line
    fn image_lines(&self, img: &Image, shim: i32) -> i32 {
        let label = if img.label.is_some() { self.s.label_lead() } else { 0 };
        (img.h + shim + label + self.s.leading - 1) / self.s.leading + 1
    }

    /// does an image fit with its top on grid line `n`?
    fn image_fits(&self, img: &Image, n: i32) -> bool {
        let label = if img.label.is_some() { self.s.label_lead() } else { 0 };
        // measured: it fits when the text after it, placed as after a
        // deferred float, could still take the page's last line
        let mut limit = self.s.grid(self.s.lines_per_page());
        if !self.notes.is_empty() {
            limit = limit.min(self.trap());
        }
        self.s.grid(n) + img.h + IMG_SHIM_DEFERRED + label <= limit
    }

    /// draw an image with its top on grid line `n`; returns the grid line
    /// where the text goes on
    fn image(&mut self, img: &Image, n: i32, shim: i32) -> i32 {
        let s = self.s;
        let y = s.grid(n);
        if let Some(path) = &img.path {
            let x = s.left + (s.line_length() - img.w) / 2;
            self.page().push(Mark::Image { y, x, w: img.w, h: img.h, path: path.clone() });
        }
        if let Some(l) = &img.label {
            let x = s.left + ((s.line_length() - l.width) / 2).max(0);
            self.page().push(Mark::Line { y: y + img.h + LABEL_DROP, x, line: l.clone(), color: s.color("darkgrey") });
        }
        let next = n + self.image_lines(img, shim);
        // the extra line below a float is lost at the bottom of the
        // page: the text still takes the last line (measured)
        if next == s.lines_per_page() + 1 { next - 1 } else { next }
    }

    fn finish(mut self) -> Vec<Vec<Mark>> {
        if !self.deferred_notes.is_empty() || !self.deferred_images.is_empty() {
            self.new_page();
        }
        while !self.margin.is_empty() {
            let carry = self.flush_margin();
            if carry.is_empty() {
                break;
            }
            self.margin = carry;
            self.new_page();
        }
        self.flush_notes();
        self.pages
    }
}

impl Renderer {
    /// mom sizes a drop cap so that its cap height reaches from the
    /// baseline of the last dropped line up to the cap height of the
    /// first line (rounded to 0.1pt)
    fn dropcap_size(&self, lines: usize) -> i32 {
        let f = &self.fonts.get(F_R);
        let cap = f.lookup_char('E').map_or(650, |i| f.glyphs[i].height);
        let s = &self.style;
        let size = i64::from(s.leading) * (lines as i64 - 1) * 1000 / i64::from(cap) + i64::from(s.size);
        ((size + 50) / 100 * 100) as i32
    }

    fn set_pages(&self, blocks: &[Block], footnotes: &[Vec<Item>]) -> Vec<Vec<Mark>> {
        let s = &self.style;
        let ll = s.line_length();
        let lpp = s.lines_per_page();
        let mut breaker = Breaker::default();
        breaker.troff = s.troff_breaking;
        let typo_on = self.typo.is_some();
        let mut p = Pages { s, pages: vec![Vec::new()], n: 1, top_n: 1, notes: Vec::new(), margin: Vec::new(), left_carry: Vec::new(), deferred_notes: Vec::new(), deferred_images: Vec::new() };
        let mut note_lines: Vec<Vec<Line>> = vec![Vec::new(); footnotes.len()];
        let mut first_block = true;
        // mom numbers its bookmarks pdf:bm1 (the document title), 2, ...
        let mut bookmarks = 1;
        let mut last_para_special = false;
        // the last block was a paragraph with a drop cap
        let mut last_para_dropcap = false;
        let mut prev_rule = false;
        // mom: the blank line after the date heading's rule (`.SP 1v`
        // after `.DRH`) only takes effect before another heading
        let mut rule_space = false;
        for (bi, block) in blocks.iter().enumerate() {
            // a document that starts with mom's `.PP` (a paragraph, a code
            // block, an image) starts a line lower; a list has no `.PP`
            if first_block && matches!(block, Block::Para { item: None, .. } | Block::Code { .. } | Block::Image(_)) {
                p.n += 1;
            }
            match block {
                Block::Space => {
                    rule_space |= prev_rule;
                    if !p.at_top() {
                        p.n += 1;
                    }
                }
                Block::Blank => {
                    rule_space |= prev_rule;
                    // a list right below a heading starts on the next
                    // line, as text does (mom left a blank line)
                    let after_heading = blocks[..bi].iter().rev().find(|b| !matches!(b, Block::Space)).is_some_and(|b| matches!(b, Block::Heading { .. }));
                    if after_heading && matches!(blocks.get(bi + 1), Some(Block::Para { item: Some(_), .. })) {
                        continue;
                    }
                    // the trap sprang after the last line: the blank line
                    // goes to the top of the next page
                    if !p.fits(p.n, 0) {
                        p.new_page();
                    }
                    p.n += 1;
                }
                Block::Heading { level, items, title, name } => {
                    last_para_special = false;
                    last_para_dropcap = false;
                    rule_space = false;

                    // one blank line before a heading; mom starts the
                    // document's first heading on line 3, whatever its level
                    // no blank line right after the date heading's rule
                    let hs = &s.headings[(*level as usize).min(2)];
                    let before = if first_block {
                        2
                    } else if p.at_top() || prev_rule {
                        0
                    } else {
                        hs.space_before.unwrap_or(1)
                    };
                    // a heading too large for the grid takes as many grid
                    // lines per line as its own leading (115%) needs
                    let hsize = s.size + hs.size;
                    let step = ((hsize * 115 / 100 + s.leading - 1) / s.leading).max(1);
                    let lines = breaker.break_paragraph(items, ll, 0, (0, 0));
                    let rule = i32::from(hs.rule);
                    // NEEDS 4: the heading only stays if 4 more lines fit
                    let need = before + lines.len() as i32 * step + rule + hs.space_after + 4;
                    if !p.at_top() && !p.fits(p.n + need - 1, 0) {
                        p.new_page();
                    }
                    if !p.at_top() || first_block {
                        p.n += before;
                    }
                    // mom's bookmark: a destination at the line above the
                    // heading, levels 2..4 (1 is the document title)
                    bookmarks += 1;
                    let name = if name.is_empty() { format!("pdf:bm{bookmarks}") } else { name.clone() };
                    let y = s.grid(p.n - 1);
                    p.page().push(Mark::Bookmark { y, name, title: title.clone(), level: *level + 2 });
                    for l in lines {
                        let y = s.grid(p.n + step - 1) - s.leading / 10;
                        p.page().push(Mark::Line { y, x: s.left, line: l, color: hs.color });
                        p.n += step;
                    }
                    prev_rule = rule == 1;
                    if rule == 1 {
                        let y = s.grid(p.n) + 250;
                        p.page().push(Mark::Rule { y, x: s.left, len: ll, thickness: 500 });
                        p.n += 1;
                    }
                    p.n += hs.space_after;
                }
                Block::LeftNote { items } => {
                    rule_space = false;
                    // mom.rs moves up a line (.SPACE -1v) to undo the blank
                    // line after the heading; observed: that has no effect
                    // after a paragraph with a drop cap, one that crossed a
                    // page break or one that started at the top of a page.
                    // (grout no longer does after a right margin note
                    // reaching below the paragraph, since 0.2.65.)
                    // After a drop cap that blank line was a fault: mom.rs
                    // now writes the note so that troff leaves none either
                    // (see margin_headings_after_drop_caps there). After a
                    // page break grout leaves none since 0.2.47, which troff
                    // cannot be made to do; only a right margin note reaching
                    // below the paragraph still gets the line, to clear it
                    let mut note_n = p.n;
                    // between two drop caps mom.rs leaves the note as it was
                    let next_dropcap = matches!(blocks.get(bi + 1), Some(Block::Para { dropcap: Some(_), .. }));
                    let last_para_dropcap = last_para_dropcap && !next_dropcap;
                    if last_para_dropcap {
                        // set where it stands, no blank line
                    } else if p.at_top() && p.pages.len() > 1 {
                        // the page broke right before: the paragraph starts
                        // at the top and the note beside it (troff set the
                        // note one line lower; grout did too until 0.2.48)
                    } else if last_para_special {
                        p.n += 1;
                        note_n += 1;
                    }
                    if !p.fits(p.n, 0) {
                        // the note spills over: it lands at the top of the
                        // next page, beside the paragraph's first line
                        // (troff set it one line lower, as did grout until
                        // 0.2.48)
                        p.new_page();
                        note_n = p.n;
                    }
                    for (i, l) in breaker.break_ragged(items, s.note_w(true)).into_iter().enumerate() {
                        let n = note_n + i as i32;
                        let x = s.left - s.note_gutter - l.width;
                        if n > lpp {
                            p.left_carry.push((x, l));
                        } else {
                            p.page().push(Mark::Line { y: s.grid(n), x, line: l, color: None });
                        }
                    }
                }
                Block::Para { items, indent, dropcap, notes, item } => {
                    if std::mem::take(&mut rule_space) {
                        p.n -= 1;
                    }
                    // `.PARA_SPACE`: blank lines between paragraphs, but not
                    // between the items of a list, nor at the top of a page
                    if s.para_space > 0 && !p.at_top() {
                        if let Some(Block::Para { item: prev_item, .. }) = bi.checked_sub(1).and_then(|i| blocks.get(i)) {
                            if !(prev_item.is_some() && item.is_some()) {
                                p.n += s.para_space;
                            }
                        }
                    }
                    // at the top of a page mom's DROPCAP cannot move up and
                    // just prints the letter; the paragraph gets its indent
                    if let Some(dc) = dropcap {
                        if !p.fits(p.n + dc.lines as i32 - 1, 0) {
                            p.new_page();
                        }
                    }
                    let mut own_items;
                    let (items, indent, dropcap) = match dropcap {
                        Some(dc) if p.at_top() && p.pages.len() > 1 && dc.plain.is_some() => {
                            own_items = vec![Item::G(dc.plain.clone().unwrap())];
                            own_items.extend(items.iter().cloned());
                            (&own_items, &true, &None)
                        }
                        _ => (items, indent, dropcap),
                    };
                    // footnote text is set when troff reads it, i.e. before
                    // the K-P paragraph around it is broken
                    for it in items {
                        if let Item::Mark(m) = it {
                            note_lines[*m] = breaker.break_greedy(&footnotes[*m], ll);
                        }
                    }
                    let shift = item.as_ref().map_or(0, |i| i.text_x);
                    let (first, dc_lines) = match dropcap {
                        Some(dc) => ((dc.lines, dc.glyph.w + 3 * PT), dc.lines),
                        None if *indent => ((1, s.para_indent), 0),
                        None => ((0, shift), 0),
                    };
                    breaker.trailing = items
                        .iter()
                        .rev()
                        .find_map(|i| if let Item::G(g) = i { Some(self.fonts.space_width(Style { font: g.font, size: g.size })) } else { None })
                        .unwrap_or(0);
                    breaker.rag = s.ragged;
                    let mut lines = breaker.break_paragraph(items, ll, shift, first);
                    breaker.rag = false;
                    if typo_on {
                        self.levers(items, &lines, ll, shift, first, breaker.trailing, p.pages.len());
                    }
                    breaker.trailing = 0;
                    // the drop cap's letter belongs to the first word: its
                    // glyphs stand for the letter and themselves in the
                    // PDF's text, so that search and copy find the word
                    if let (Some(dc), Some(l)) = (dropcap, lines.first_mut()) {
                        let word = items.iter().take_while(|i| !matches!(i, Item::Space(_))).filter(|i| matches!(i, Item::G(_))).count();
                        let n = word.min(l.glyphs.len());
                        let mut text = dc.ch.to_string();
                        for (_, g) in &l.glyphs[..n] {
                            text.push_str(&self.fonts.get(g.font).text_of(g.glyph));
                        }
                        l.actual = Some((n, text));
                    }
                    // (troff also left a blank line after a paragraph that
                    // started at the top of a page or crossed a page break;
                    // grout copied that until 0.2.47, but a `####` note
                    // belongs beside its paragraph without a gap)
                    last_para_special = false;
                    last_para_dropcap = dropcap.is_some();
                    // a drop cap needs all its lines on one page
                    if dc_lines > 0 && !p.fits(p.n + dc_lines as i32 - 1, 0) {
                        p.new_page();
                    }
                    let mut notes_end = None;
                    if !notes.is_empty() {
                        // margin notes start level with the paragraph's first line
                        if !p.fits(p.n, 0) {
                            p.new_page();
                        }
                        let mut y = s.grid(p.n) - s.leading;
                        // below the notes of a paragraph above that reach
                        // this far, half a note line apart (troff let them
                        // overlap, and set a blank line before a `####`
                        // note instead; see `below`)
                        if !s.troff_breaking {
                            if let Some(&(last, _, _)) = p.margin.last() {
                                y = y.max(last + s.mn_lead() / 2);
                            }
                        }
                        for note in notes {
                            for l in breaker.break_ragged(note, s.note_w(false)) {
                                y += s.mn_lead();
                                p.margin.push((y, s.left + ll + s.note_gutter, l));
                            }
                        }
                        notes_end = Some((p.pages.len(), y));
                    }
                    if let Some(dc) = dropcap {
                        let y = s.grid(p.n + dc.lines as i32 - 1);
                        // its text goes with the first word (see below)
                        let line = Line {
                            x0: 0,
                            glyphs: vec![(0, dc.glyph.clone())],
                            width: dc.glyph.w,
                            marks: Vec::new(),
                            actual: Some((1, String::new())),
                            dbg: None,
                            expand: 0,
                        };
                        p.page().push(Mark::Line { y, x: s.left, line, color: None });
                    }
                    // mom reads the footnotes while K-P still holds the
                    // paragraph back, so they go to the page where the
                    // paragraph starts, even if the marker's line ends up
                    // on the next one
                    let fnotes: Vec<Line> = items
                        .iter()
                        .filter_map(|i| if let Item::Mark(m) = i { Some(note_lines[*m].clone()) } else { None })
                        .flatten()
                        .collect();
                    if !fnotes.is_empty() {
                        // a note that does not fit moves on, the text stays
                        if p.fits(p.n, fnotes.len()) && p.deferred_notes.is_empty() {
                            p.notes.extend(fnotes);
                        } else {
                            p.deferred_notes.extend(fnotes);
                        }
                    }
                    for (i, l) in lines.into_iter().enumerate() {
                        if !p.fits(p.n, 0) {
                            p.new_page();
                        }
                        let y = s.grid(p.n);
                        if let (0, Some(it)) = (i, item) {
                            let line = Line { x0: 0, glyphs: vec![(0, it.bullet.clone())], width: it.bullet.w, marks: Vec::new(), actual: None, dbg: None, expand: 0 };
                            p.page().push(Mark::Line { y, x: s.left + it.bullet_x, line, color: None });
                        }
                        p.page().push(Mark::Line { y, x: s.left, line: l, color: None });
                        p.n += 1;
                    }
                    // ... and so does a margin note reaching below the
                    // paragraph's last line
                    // (only for troff's sake: grout moves the next notes
                    // down instead, since 0.2.65)
                    let below = s.troff_breaking && notes_end.is_some_and(|(page, end)| page == p.pages.len() && end > s.grid(p.n - 1));
                    if below {
                        last_para_special = true;
                    }

                }
                Block::Code { lines } => {
                    // mom's DO_QUOTE: a quote that fits on the page with a
                    // line to spare below sits half a line lower, between
                    // the grid lines (Q_FITS); otherwise its lines run on
                    // the grid and across the page break (Q_NOFIT). Either
                    // way the text goes on two lines below its last line.
                    last_para_special = false;
                    last_para_dropcap = false;
                    if std::mem::take(&mut rule_space) {
                        p.n -= 1;
                    }
                    let k = lines.len() as i32;
                    let x = s.left + s.para_indent;
                    // DO_QUOTE measures from the last line (p.n - 1): the
                    // quote and one more line must end above the trap
                    if !p.at_top() && s.grid(p.n + k) + 1 < p.trap() {
                        for (i, l) in lines.iter().enumerate() {
                            let y = s.grid(p.n + i as i32) + s.leading / 2;
                            p.page().push(Mark::Line { y, x, line: l.clone(), color: None });
                        }
                        p.n += k + 1;
                    } else {
                        for l in lines {
                            // an empty line is a blank input line in mom,
                            // i.e. `.sp 1v`: one that springs the trap is
                            // gone, and troff's no-space mode drops one at
                            // the top of a page
                            if l.glyphs.is_empty() && (!p.fits(p.n, 0) || p.at_top()) {
                                if !p.fits(p.n, 0) {
                                    p.new_page();
                                }
                                continue;
                            }
                            if !p.fits(p.n, 0) {
                                p.new_page();
                            }
                            let y = s.grid(p.n);
                            p.page().push(Mark::Line { y, x, line: l.clone(), color: None });
                            p.n += 1;
                        }
                        if !p.at_top() {
                            p.n += 1;
                        }
                    }
                }
                Block::Image(img) => {
                    last_para_special = false;
                    last_para_dropcap = false;
                    if std::mem::take(&mut rule_space) {
                        p.n -= 1;
                    }
                    // a float that does not fit waits for the next page;
                    // on an empty page it goes in anyway
                    if p.at_top() || p.image_fits(img, p.n) {
                        p.n = p.image(img, p.n, IMG_SHIM);
                    } else {
                        p.deferred_images.push(img.clone());
                    }
                }
                Block::Skip(lines) => {
                    // ignored at the top of a page (troff's no-space mode,
                    // also after the blank line of an empty paragraph); space
                    // that runs past the bottom is lost with the page break
                    let fresh = p.pages.len() > 1 && p.n <= p.top_n + 1;
                    if !fresh {
                        p.n = (p.n + lines).max(p.top_n);
                        if p.n > lpp && bi + 1 < blocks.len() {
                            p.new_page();
                        }
                    }
                }
                Block::NewPage => {
                    // troff ejects an empty page when the last line was
                    // just set (2026-07-23); grout does not
                    if !p.at_top() {
                        p.new_page();
                    }
                }
                Block::Need(lines) => {
                    // troff's .ne: the distance from the last baseline to
                    // the next trap must hold the lines
                    let mut trap = s.paper_height - s.bottom;
                    if !p.notes.is_empty() {
                        trap = trap.min(p.trap());
                    }
                    if !p.at_top() && s.grid(p.n - 1) + lines * s.leading > trap {
                        p.new_page();
                    }
                }
                Block::ChapterMark { text, color } => {
                    // mom: .MN RIGHT with PT_SIZE +48 in the right margin,
                    // plus a 500pt light grey watermark 15cm further down
                    let col = color.as_deref().and_then(|c| s.color(c));
                    let anchor = s.grid(p.n - 1);
                    // MN_INIT SIZE -1, then PT_SIZE +48
                    let size = s.size + s.note_size + 48 * PT;
                    if let Some(l) = self.plain_line(text, Style { font: F_GOTHIC, size }) {
                        let y = anchor - s.leading + size + 2 * PT;
                        p.page().push(Mark::Line { y, x: s.left + ll + s.note_gutter, line: l, color: col });
                    }
                    if let Some(l) = self.plain_line(text, Style { font: F_R, size: 500 * PT }) {
                        // 15c, truncated to device units like troff does
                        let y = anchor + 15 * 72_000 * 100 / 254;
                        // drawn first, below the text
                        p.page().insert(0, Mark::Line { y, x: s.left, line: l, color: s.color("lightgrey") });
                    }
                }
            }
            if !matches!(block, Block::ChapterMark { .. }) {
                first_block = false;
            }
            if !matches!(block, Block::Heading { .. }) {
                prev_rule = false;
            }
            if p.n > lpp && bi + 1 < blocks.len() {
                p.new_page();
            }
        }
        p.finish()
    }

    /// compact item dump for debugging: words, `_` spaces, `|` breaks
    fn debug_items(&self, items: &[Item]) -> String {
        let mut o = String::new();
        for i in items {
            match i {
                Item::G(g) => o.push_str(&self.fonts.get(g.font).glyphs[g.glyph].name),
                Item::Kern(k) => o.push_str(&format!("<{k}>")),
                Item::Space(_) => o.push('_'),
                Item::Disc(Some(_)) => o.push('|'),
                Item::Disc(None) => o.push('/'),
                Item::Mark(m) => o.push_str(&format!("[^{m}]")),
            }
        }
        o
    }

    /// a footnote marker: the number at 60% of `size`, raised by 30%
    fn marker(&self, num: usize, size: i32) -> Vec<Item> {
        let st = Style { font: F_R, size: size * 6 / 10 };
        num.to_string()
            .chars()
            .filter_map(|c| self.fonts.glyph(st, &InChar::Char(c)))
            .map(|g| Item::G(PGlyph { rise: -size * 3 / 10, class: para::Class::None, ..g }))
            .collect()
    }

    /// one line of a code block, set as it is: every space a word space
    /// of the code font, `'` and `"` straight (mom's CODE)
    fn code_line(&self, src: &str, st: Style) -> Line {
        let mut b = ParaBuilder::new(&self.fonts, None);
        let sw = self.fonts.space_width(st);
        for c in literal_chars(src) {
            match c {
                InChar::Char(' ') => b.push_items(vec![Item::Kern(sw)]),
                InChar::Char('\t') => b.push_items(vec![Item::Kern(8 * sw)]),
                InChar::Char('\'') => b.push_char(InChar::Name("aq".into()), st),
                InChar::Char('"') => b.push_char(InChar::Name("dq".into()), st),
                InChar::Char('`') => b.push_char(InChar::Name("ga".into()), st),
                c => b.push_char(c, st),
            }
        }
        let (items, _) = b.finish();
        let mut x = 0;
        let mut glyphs = Vec::new();
        for it in items {
            match it {
                Item::G(g) => {
                    let w = g.w;
                    glyphs.push((x, g));
                    x += w;
                }
                Item::Kern(k) | Item::Space(k) => x += k,
                Item::Disc(_) | Item::Mark(_) => {}
            }
        }
        // leading spaces move the line start, like troff's H command
        let x0 = glyphs.first().map_or(0, |(gx, _)| *gx);
        for (gx, _) in &mut glyphs {
            *gx -= x0;
        }
        Line { x0, glyphs, width: x - x0, marks: Vec::new(), actual: None, dbg: None, expand: 0 }
    }

    /// a single unbroken line of plain text
    fn plain_line(&self, text: &[InChar], st: Style) -> Option<Line> {
        let mut b = ParaBuilder::new(&self.fonts, None);
        for c in text {
            match c {
                InChar::Char(' ') => b.push_space(st),
                c => b.push_char(c.clone(), st),
            }
        }
        let (items, _) = b.finish();
        let mut x = 0;
        let mut glyphs = Vec::new();
        for it in items {
            match it {
                Item::G(g) => {
                    let w = g.w;
                    glyphs.push((x, g));
                    x += w;
                }
                Item::Kern(k) | Item::Space(k) => x += k,
                Item::Disc(_) | Item::Mark(_) => {}
            }
        }
        if glyphs.is_empty() {
            None
        } else {
            Some(Line { x0: 0, glyphs, width: x, marks: Vec::new(), actual: None, dbg: None, expand: 0 })
        }
    }

    /// mom's default folio: "-n-", the number 462 units lower than the
    /// hyphens, centered over the line
    fn folio(&self, n: usize) -> Vec<Mark> {
        let s = &self.style;
        let st = Style { font: F_R, size: s.size };
        let hy = self.fonts.glyph(st, &InChar::Char('-'));
        let num = self.plain_line(&n.to_string().chars().map(InChar::Char).collect::<Vec<_>>(), st);
        let (Some(hy), Some(num)) = (hy, num) else { return Vec::new() };
        let gap = 918;
        let total = 2 * hy.w + 2 * gap + num.width;
        let x = s.left + (s.line_length() - total) / 2;
        let y = s.paper_height - s.bottom + 18 * PT;
        let hyl = |_x: i32| Line { x0: 0, glyphs: vec![(0, hy.clone())], width: hy.w, marks: Vec::new(), actual: None, dbg: None, expand: 0 };
        vec![
            Mark::Line { y: y - 462, x, line: hyl(x), color: None },
            Mark::Line { y, x: x + hy.w + gap, line: num.clone(), color: None },
            Mark::Line { y: y - 462, x: x + hy.w + 2 * gap + num.width, line: hyl(x), color: None },
        ]
    }

    /// the typography debug view's levers: for a paragraph with a line
    /// whose spaces stretch beyond 1.6x, the words whose leaving out helps
    /// most, set again without each in turn. A hint where to shorten or
    /// rephrase, nothing more.
    #[allow(clippy::too_many_arguments)]
    fn levers(&self, items: &[Item], lines: &[Line], ll: i32, shift: i32, first: (usize, i32), trailing: i32, page: usize) {
        let worst = |ls: &[Line]| ls.iter().filter_map(|l| l.dbg.as_deref()).filter(|d| d.justified).map(max_ratio).fold(0.0, f64::max);
        let faults = |ls: &[Line]| ls.iter().filter_map(|l| l.dbg.as_deref()).map(line_faults).sum::<f64>();
        let w0 = worst(lines);
        if w0 <= 1.6 {
            return;
        }
        let f0 = faults(lines);
        // words: item ranges between spaces, with their text
        let mut words: Vec<(usize, usize, String)> = Vec::new();
        let mut start = 0;
        for (k, it) in items.iter().enumerate().chain(std::iter::once((items.len(), &Item::Space(0)))) {
            if matches!(it, Item::Space(_)) {
                if k > start {
                    let text: String = items[start..k]
                        .iter()
                        .filter_map(|i| if let Item::G(g) = i { Some(self.fonts.get(g.font).text_of(g.glyph)) } else { None })
                        .collect();
                    words.push((start, k, text));
                }
                start = k + 1;
            }
        }
        let label: String = words.iter().take(4).map(|w| w.2.as_str()).collect::<Vec<_>>().join(" ");
        let mut tries: Vec<(f64, f64, String)> = Vec::new();
        for (wi, (a, b, text)) in words.iter().enumerate() {
            if text.chars().all(|c| !c.is_alphanumeric()) {
                continue;
            }
            // the word and the space after it (before it, for the last)
            let (a, b) = if wi + 1 < words.len() { (*a, words[wi + 1].0) } else if *a > 0 { (a - 1, *b) } else { (*a, *b) };
            let mut rest: Vec<Item> = items[..a].to_vec();
            rest.extend_from_slice(&items[b..]);
            let mut br = Breaker::default();
            br.trailing = trailing;
            let ls = br.break_paragraph(&rest, ll, shift, first);
            tries.push((faults(&ls), worst(&ls), text.clone()));
        }
        tries.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.total_cmp(&y.1)));
        let good: Vec<String> = tries
            .iter()
            .filter(|t| t.0 < f0 - 0.2 || t.1 < w0 - 0.3)
            .take(3)
            .map(|t| format!("without \u{201e}{}\u{201c} {:.1}x", t.2, t.1))
            .collect();
        let hint = if good.is_empty() { "no single word helps; rephrase".to_string() } else { good.join(", ") };
        self.typo_notes.borrow_mut().push(format!("lever: page {page}, \u{201e}{label} \u{2026}\u{201c} (widest {w0:.1}x): {hint}"));
    }

    fn write_grout(&self, pages: &[Vec<Mark>], meta: &[(String, String)]) -> String {
        let s = &self.style;
        let mut o = String::new();
        let mut link_extents: std::collections::HashMap<usize, (i32, i32)> = std::collections::HashMap::new();
        for m in pages.iter().flatten() {
            if let Mark::Line { line, .. } = m {
                for (_, g) in &line.glyphs {
                    if let Some(l) = &g.link {
                        let gl = &self.fonts.get(g.font).glyphs[g.glyph];
                        let e = link_extents.entry(link_id(l)).or_insert((0, 0));
                        e.0 = e.0.max(gl.height * g.size / 1000);
                        e.1 = e.1.max(gl.depth * g.size / 1000);
                    }
                }
            }
        }
        let mut links_started = std::collections::HashSet::new();
        let mut report = Vec::new();
        let typo = TypoDebug::new(self.typo, pages, &self.fonts, &mut report);
        if typo.is_some() {
            report.extend(self.typo_notes.borrow().iter().cloned());
        }
        *self.typography.borrow_mut() = report;
        let _ = writeln!(o, "x T pdf\nx res 72000 1 1\nx init");
        for (pn, page) in pages.iter().enumerate() {
            let _ = writeln!(o, "p{}", pn + 1);
            let _ = writeln!(o, "x X papersize={}z,{}z", s.paper_width, s.paper_height);
            if pn == 0 {
                // like mom: show the bookmarks when the PDF opens, and the
                // meta data's title and author as document info
                if pages.iter().flatten().any(|m| matches!(m, Mark::Bookmark { .. })) {
                    let _ = writeln!(o, "x X ps:exec [/PageMode /UseOutlines /DOCVIEW pdfmark");
                }
                for (k, v) in meta {
                    let key = match k.as_str() {
                        "title" => "Title",
                        "author" => "Author",
                        _ => continue,
                    };
                    let chars: Vec<InChar> = v.trim().chars().map(InChar::Char).collect();
                    let _ = writeln!(o, "x X ps:exec [/{key} ({}) /DOCINFO pdfmark", pdf_text(&chars, self.style.german_quotes));
                }
            }
            let mut w = GroutWriter {
                r: self,
                declared: vec![false; self.font_names.len()],
                font: usize::MAX,
                size: 0,
                link_extents: &link_extents,
                links_started: &mut links_started,
            };
            for m in page.iter().chain(self.folio(pn + 1).iter()) {
                match m {
                    Mark::Line { y, x, line, color } => w.line(&mut o, *y, *x, line, *color),
                    Mark::Rule { y, x, len, thickness } => {
                        let _ = writeln!(o, "V{y}\nH{x}\nDt {thickness} 0\nDl {len} 0");
                    }
                    Mark::Bookmark { y, name, title, level } => {
                        let _ = writeln!(o, "x X ps:exec [/Dest /{name} /View [/FitH -{y} u] /DEST pdfmark");
                        let _ = writeln!(o, "x X ps:exec [/Dest /{name} /Title ({title}) /Level {level} /OUT pdfmark");
                    }
                    Mark::Image { y, x, w, h, path: Pic::File(path) } => {
                        let _ = writeln!(o, "V{y}\nH{x}\nx X pdf: pdfpic {path} -L {w}z {h}z\nn{} 0", s.leading);
                    }
                    Mark::Image { y, x, w: dw, h: dh, path: Pic::Drawing(d) } => {
                        // `drawing` marks the extent for readers of the
                        // grout (the bench); the PDF writer ignores it
                        let _ = writeln!(o, "V{y}\nH{x}\nx X pdf: drawing -L {dw}z {dh}z");
                        for sh in &d.shapes {
                            let _ = writeln!(o, "V{y}\nH{x}\nx X pdf: path {sh}");
                        }
                        for l in &d.labels {
                            if let Some((deg, cx, cy)) = l.rotate {
                                let _ = writeln!(o, "V{}\nH{}\nx X pdf: rotate {deg:.3}", y + cy, x + cx);
                            }
                            w.line(&mut o, y + l.y, x + l.x, &l.line, l.color);
                            if l.rotate.is_some() {
                                let _ = writeln!(o, "x X pdf: rotate 0");
                            }
                        }
                        let _ = writeln!(o, "x X pdf: drawingend\nn{} 0", s.leading);
                    }
                }
            }
            // last, over everything: a chapter letter behind the text
            // would hide them. They sit in the gaps and under the
            // baseline, so they cover no text.
            if let Some(t) = &typo {
                t.draw(&mut o, page, pn + 1);
            }
        }
        let _ = writeln!(o, "x trailer\nV{}\nx stop", s.paper_height);
        o
    }

    /// typeset a tree; returns grout
    pub fn typeset(&mut self, tree: &Tree) -> String {
        if std::env::var_os("MATOGROUT_TREE").is_some() {
            eprintln!("{tree:?}");
        }
        if !self.style.troff_breaking {
            self.lexicon = word_list().clone();
            vocabulary(tree, &mut self.lexicon);
        }
        let mut c = Collector::new(self);
        c.walk(tree, Face::R, self.style.size);
        c.end_para();
        let blocks = std::mem::take(&mut c.blocks);
        let footnotes = std::mem::take(&mut c.footnotes);
        let mut warnings = std::mem::take(&mut c.warnings);
        if std::env::var_os("MATOGROUT_DEBUG").is_some() {
            for b in &blocks {
                if let Block::Para { items, .. } = b {
                    eprintln!("PARA {}", self.debug_items(items));
                }
            }
        }
        let meta = std::mem::take(&mut c.meta);
        let pages = self.set_pages(&blocks, &footnotes);
        *self.stats.borrow_mut() = line_stats(&pages);
        let out = self.write_grout(&pages, &meta);
        warnings.sort();
        warnings.dedup();
        for w in &warnings {
            eprintln!("matogrout: {w}");
        }
        self.warnings = warnings;
        out
    }
}

struct GroutWriter<'a> {
    r: &'a Renderer,
    declared: Vec<bool>,
    font: usize,
    size: i32,
    /// per link (by address): the height and depth of its tallest and
    /// deepest glyph, over all its lines (troff's \w on the link text)
    link_extents: &'a std::collections::HashMap<usize, (i32, i32)>,
    /// links whose first line is written
    links_started: &'a mut std::collections::HashSet<usize>,
}

/// mom's pdfhref widens a link's rectangle by 2 points on every side
const LINK_LEAD: i32 = 2000;

/// the address of a link annotation, which identifies the link
fn link_id(l: &Rc<str>) -> usize {
    Rc::as_ptr(l) as *const u8 as usize
}

impl GroutWriter<'_> {
    fn select(&mut self, o: &mut String, f: usize, sz: i32) {
        if !self.declared[f] {
            // gropdf(_zig) registers fonts per page
            let _ = writeln!(o, "x font {} {}", f + 1, self.r.font_names[f]);
            self.declared[f] = true;
        }
        if self.font != f {
            let _ = writeln!(o, "f{}", f + 1);
            self.font = f;
        }
        if self.size != sz {
            let _ = writeln!(o, "s{sz}");
            self.size = sz;
        }
    }

    /// a line in `color` (None: the default, black); glyphs with a color
    /// of their own (links) switch to it and back like troff's `mr`/`md`
    fn line(&mut self, o: &mut String, y: i32, x: i32, line: &Line, color: Option<para::Rgb>) {
        let set_color = |o: &mut String, c: Option<para::Rgb>| match c {
            Some((r, g, b)) => {
                let _ = writeln!(o, "mr {r} {g} {b}");
            }
            None => {
                let _ = writeln!(o, "md");
            }
        };
        if color.is_some() {
            set_color(o, color);
        }
        let mut cur = color;
        let _ = writeln!(o, "V{y}");
        let base = x + line.x0;
        // font expansion: the PDF writer scales the text horizontally; the
        // glyphs' positions already include it
        if line.expand != 0 {
            let _ = writeln!(o, "x X pdf: hscale {}", 100_000 + line.expand);
        }
        let scaled = |w: i32| -> i32 { w + (i64::from(w) * i64::from(line.expand) / 100_000) as i32 };
        // rounding: positions summed over the line may be off by a unit
        let slack = if line.expand != 0 { 2 } else { 0 };
        let mut run = String::new();
        let mut run_end = i32::MIN;
        // letter spacing of the current run (troff's `u` command), known
        // from its second glyph
        let mut track: Option<i32> = None;
        // in a letter spaced line every word goes out as `u`, like troff
        let line_track = line.glyphs.iter().map(|(_, g)| g.track).find(|&t| t != 0);
        let flush = |o: &mut String, run: &mut String, track: &mut Option<i32>| {
            if !run.is_empty() {
                match track.take().or(line_track) {
                    Some(t) if t != 0 => {
                        let _ = writeln!(o, "u{t} {run}");
                    }
                    _ => {
                        let _ = writeln!(o, "t{run}");
                    }
                }
                run.clear();
            }
        };
        // links: mom's pdfhref brackets the text with markstart/markend;
        // the rectangle reaches as high and as deep as the link's glyphs
        // (troff's \w registers rst and rsb) plus 2 points all round.
        // Each line gets its own pair; gropdf starts a link's further
        // lines right at their first glyph, without the 2 points
        let mut open: Option<(Rc<str>, i32)> = None;
        // /ActualText around the first n glyphs (an extension of
        // mato::gropdf, from gropdf_zig)
        let actual_text = |o: &mut String, t: &str| {
            let hex: String = t.encode_utf16().map(|u| format!("{u:04X}")).collect();
            let _ = writeln!(o, "x X pdf: actualtext {hex}");
        };
        for (gi, (gx, g)) in line.glyphs.iter().enumerate() {
            if let Some((n, t)) = &line.actual {
                if gi == 0 && *n > 0 {
                    flush(o, &mut run, &mut track);
                    actual_text(o, t);
                    run_end = i32::MIN;
                }
                if gi == *n && *n > 0 {
                    flush(o, &mut run, &mut track);
                    let _ = writeln!(o, "x X pdf: actualtextend");
                    run_end = i32::MIN;
                }
            }
            let gx = base + gx;
            let name = &self.r.fonts.get(g.font).glyphs[g.glyph].name;
            // troff writes the double quote by its glyph name
            let name = if name == "\"" { "dq" } else { name.as_str() };
            let simple = name.chars().count() == 1 && name.is_ascii();
            let want = g.color.or(color);
            if want != cur {
                flush(o, &mut run, &mut track);
                set_color(o, want);
                cur = want;
            }
            let same_link = match (&open, &g.link) {
                (Some((l, _)), Some(m)) => Rc::ptr_eq(l, m),
                (None, None) => true,
                _ => false,
            };
            if !same_link {
                flush(o, &mut run, &mut track);
                if let Some((_, end)) = open.take() {
                    let _ = writeln!(o, "H{end}\nx X pdf: markend");
                }
                if let Some(l) = &g.link {
                    let (a, b) = self.link_extents.get(&link_id(l)).copied().unwrap_or((0, 0));
                    let start = if self.links_started.insert(link_id(l)) { gx } else { gx + LINK_LEAD };
                    let _ = writeln!(o, "H{start}\nx X pdf: markstart {a} {} {LINK_LEAD} {l}", -b);
                    open = Some((l.clone(), gx));
                }
                run_end = i32::MIN;
            }
            if let Some((_, end)) = open.as_mut() {
                *end = gx + g.w;
            }
            let change = g.font != self.font || g.size != self.size;
            let continues = !run.is_empty() && (gx - (run_end + g.track)).abs() <= slack && track.is_none_or(|t| t == g.track);
            if !run.is_empty() && (!continues || !simple || change) {
                flush(o, &mut run, &mut track);
            } else if !run.is_empty() {
                track = Some(g.track);
            }
            self.select(o, g.font, g.size);
            if g.rise != 0 {
                flush(o, &mut run, &mut track);
                let cmd = if simple { "t" } else { "C" };
                let _ = writeln!(o, "V{}\nH{gx}\n{cmd}{name}\nV{y}", y + g.rise);
                run_end = i32::MIN;
                continue;
            }
            if simple {
                if run.is_empty() {
                    let _ = writeln!(o, "H{gx}");
                }
                run.push_str(name);
                run_end = gx + scaled(g.w);
            } else {
                let _ = writeln!(o, "H{gx}\nC{name}");
                run_end = i32::MIN;
            }
        }
        flush(o, &mut run, &mut track);
        if let Some((n, _)) = &line.actual {
            if *n > 0 && *n >= line.glyphs.len() {
                let _ = writeln!(o, "x X pdf: actualtextend");
            }
        }
        if let Some((_, end)) = open {
            let _ = writeln!(o, "H{end}\nx X pdf: markend");
        }
        // like troff: end the output line (mato::gropdf, like gropdf_zig,
        // only writes the pending text on a new line, not on a page change)
        let _ = writeln!(o, "n0 0");
        if line.expand != 0 {
            let _ = writeln!(o, "x X pdf: hscale 100000");
        }
        if cur.is_some() {
            set_color(o, None);
        }
    }
}

impl Renderer {
    /// a paragraph builder with the document's hyphenation
    fn para_builder(&self) -> ParaBuilder<'_> {
        let mut pb = ParaBuilder::new(&self.fonts, self.hyph.as_deref());
        pb.smart = !self.style.troff_breaking;
        pb.lexicon = pb.smart.then_some(&self.lexicon);
        pb
    }
}

impl Render for Renderer {
    fn render(&mut self, tree: Tree) -> String {
        let out = self.typeset(&tree);
        tree.dispose();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties() {
        let t = |s: &str| tie_spaces(s).replace('\u{a0}', "~");
        assert_eq!(t("z. B. so, d. h. nicht"), "z.~B. so, d.~h. nicht");
        assert_eq!(t("auf S. 12 bei Dr. Müller"), "auf S.~12 bei Dr.~Müller");
        assert_eq!(t("für 189 € und 5,5 km, um 7 Uhr."), "für 189~€ und 5,5~km, um 7~Uhr.");
        assert_eq!(t("am 2. Dezember, am 3. Okt. und 2. Mal"), "am 2.~Dezember, am 3.~Okt. und 2. Mal");
        assert_eq!(t("Es waren 3 Leute"), "Es waren 3 Leute");
        assert_eq!(t("Spaß \u{2013} kein, 14\u{2013}18 Uhr"), "Spaß~\u{2013} kein, 14\u{2013}18~Uhr");
        assert_eq!(t("um 9:15 Uhr"), "um 9:15~Uhr");
    }

    #[test]
    fn quotes_follow_the_language() {
        let q = vec![InChar::Char('"'), InChar::Char('a'), InChar::Char('"'), InChar::Name("lq".into()), InChar::Name("rq".into())];
        assert_eq!(pdf_text(&q, true), "\\[u201E]a\\[u201C]\\[u201E]\\[u201C]");
        assert_eq!(pdf_text(&q, false), "\\[u201C]a\\[u201D]\\[u201C]\\[u201D]");
    }

    #[test]
    fn literal_escapes() {
        assert_eq!(
            literal_chars("a\\[one.oldstyle]\\(em\\&b"),
            vec![InChar::Char('a'), InChar::Name("one.oldstyle".into()), InChar::Name("em".into()), InChar::Char('b')]
        );
    }

    fn lit(s: &str) -> Box<Tree> {
        Box::new(Tree::Literal(s.into()))
    }

    fn cat(a: Tree, b: Tree) -> Tree {
        Tree::Cat(Box::new(a), Box::new(b))
    }

    fn para_break() -> Tree {
        cat(Tree::LineBreak(), Tree::Paragraph())
    }

    /// the diary layout, if its fonts are installed
    fn diary() -> Option<Renderer> {
        new(PageStyle::diary()).ok()
    }

    #[test]
    fn code_block_sits_between_the_grid_lines() {
        let Some(mut r) = diary() else { return };
        let code = Tree::CodeBlock(Box::new(Tree::Empty()), Box::new(Tree::PreformattedLiteral("a\n  b'\n".into())));
        let tree = cat(cat(cat(*lit("Text."), para_break()), code), cat(Tree::LineBreak(), *lit("Later.")));
        let out = r.typeset(&tree);
        let s = &r.style;
        // text on grid line 2 (a document that starts with `.PP`), the
        // empty paragraph's blank line, then the code half a line below
        // grid line 4, indented by the para indent
        let y = s.grid(4) + s.leading / 2;
        let at = out.find(&format!("V{y}\n")).expect("code line");
        assert!(out[at..].starts_with(&format!("V{y}\nx font 5 IosevkaCurlySlabR\nf5\ns8800\nH{}\nta\n", s.left + s.para_indent)), "{out}");
        // two spaces of the code font, and a straight quote
        let sw = r.fonts.space_width(Style { font: 4, size: s.size * s.code_size / 100 });
        assert!(out.contains(&format!("V{}\nH{}\ntb\nH", y + s.leading, s.left + s.para_indent + 2 * sw)), "{out}");
        assert!(out.contains("Caq"), "{out}");
        // the text after it: one and a half lines below the last code
        // line, without the first-line indent (no `.PP`)
        assert!(out.contains(&format!("V{}\nf1\ns11000\nH{}\ntLater", s.grid(7), s.left)), "{out}");
    }

    #[test]
    fn list_items_hang_after_their_bullet() {
        let Some(mut r) = diary() else { return };
        let item = |t: &str, l: u8| Tree::ListItem(lit(t), l);
        let inner = Tree::List(Box::new(item("inner", 1)), 1);
        let list = Tree::List(Box::new(cat(cat(item("outer", 0), inner), item("last", 0))), 0);
        let tree = cat(cat(*lit("Text."), para_break()), list);
        let out = r.typeset(&tree);
        let s = &r.style;
        let st = Style { font: 0, size: s.size };
        let bu = r.fonts.glyph(st, &InChar::Name("bu".into())).unwrap().w;
        let step = LIST_SHIFT + bu + r.fonts.space_width(st);
        for (n, level, word) in [(4, 0, "outer"), (5, 1, "inner"), (6, 0, "last")] {
            let bx = s.left + level * step + LIST_SHIFT;
            assert!(out.contains(&format!("V{}\nH{bx}\nCbu\n", s.grid(n))), "{word}: {out}");
            assert!(out.contains(&format!("H{}\nt{word}", bx + step - LIST_SHIFT)), "{word}: {out}");
        }
    }

    #[test]
    fn links_are_set_in_the_link_color() {
        let Some(mut r) = diary() else { return };
        let link = Tree::HyperRef(lit("groff"), lit("https://www.gnu.org/software/groff/"));
        let tree = cat(cat(*lit("See "), link), *lit(" now."));
        let out = r.typeset(&tree);
        let (c0, c1) = (out.find("mr 0 19660 58982\n").expect(&out), out.find("\nmd\n").expect(&out));
        let colored = &out[c0..c1];
        assert!(colored.contains("tgr") && !colored.contains("tS") && !colored.contains("tno"), "{out}");
    }

    #[test]
    fn a_color_at_the_start_of_a_margin_note_colors_it() {
        let Some(mut r) = diary() else { return };
        let note = Tree::RightSidenote(Box::new(cat(Tree::Color(lit("red")), *lit("blue"))));
        let tree = cat(cat(*lit("Text "), note), *lit(" more."));
        let out = r.typeset(&tree);
        let c0 = out.find("mr 65535 0 0\n").expect(&out);
        let colored = &out[c0..];
        let end = colored.find("\nmd\n").map_or(colored.len(), |e| e);
        assert!(colored[..end].contains("tblue") && !colored[..end].contains("tmore"), "{out}");
    }

    #[test]
    fn images_are_centered_floats_with_a_label() {
        let Some(mut r) = diary() else { return };
        let pdf = std::env::temp_dir().join("mato-grout-test-image.pdf");
        std::fs::write(&pdf, b"").unwrap();
        let img = |cap: &str| {
            Tree::Image(lit(cap), lit(pdf.to_str().unwrap()), Box::new(Tree::ImageSizeSpec(lit("200"), lit("120"))))
        };
        // text, empty paragraph (a blank line), the image, text
        let tree = cat(cat(cat(cat(*lit("Text."), para_break()), img("A drawing")), para_break()), *lit("Later."));
        let out = r.typeset(&tree);
        let s = r.style.clone();
        let top = s.grid(4);
        let x = s.left + (s.line_length() - 200 * PT) / 2;
        assert!(out.contains(&format!("V{top}\nH{x}\nx X pdf: pdfpic {} -L 200000z 120000z", pdf.canonicalize().unwrap().display())), "{out}");
        // label: 13647 below the image, in grey
        assert!(out.contains(&format!("mr 34952 34952 34952\nV{}\n", top + 120 * PT + LABEL_DROP)), "{out}");
        // the V and H in force where a text run starts
        let at = |out: &str, run: &str| {
            let head = &out[..out.find(run).unwrap()];
            let last = |c: char| head.lines().rev().find_map(|l| l.strip_prefix(c)?.parse::<i32>().ok()).unwrap();
            (last('V'), last('H'))
        };
        // (120000 + 3841 + 12000) / 13167 rounded up, plus one line
        assert_eq!(at(&out, "tLater"), (s.grid(4 + 12), s.left + s.para_indent), "{out}");
        // without a label one line less
        let tree = cat(cat(cat(cat(*lit("Text."), para_break()), img("")), para_break()), *lit("Later."));
        let out = r.typeset(&tree);
        assert!(!out.contains("mr 34952"), "{out}");
        assert_eq!(at(&out, "tLater"), (s.grid(4 + 11), s.left + s.para_indent), "{out}");
    }

    #[test]
    fn groff_lines_that_move_text() {
        let Some(mut r) = diary() else { return };
        let s = r.style.clone();
        let doc = |req: &str| cat(cat(cat(cat(*lit("First."), para_break()), Tree::PassThrough(req.into())), para_break()), *lit("Later."));
        let y_of = |out: &str| {
            let head = &out[..out.find("tLater").unwrap()];
            head.lines().rev().find_map(|l| l.strip_prefix('V')?.parse::<i32>().ok()).unwrap()
        };
        // text on line 2, the empty paragraph's blank line, then the space
        assert_eq!(y_of(&r.typeset(&doc(".SP 2v"))), s.grid(6));
        assert_eq!(y_of(&r.typeset(&doc(".sp"))), s.grid(5));
        assert_eq!(y_of(&r.typeset(&doc(".SP -1v"))), s.grid(3));
        assert_eq!(y_of(&r.typeset(&doc(".hcode ä ä"))), s.grid(4));
        let out = r.typeset(&doc(".NEWPAGE"));
        assert!(out.contains("\np2\n") && y_of(&out[out.find("\np2\n").unwrap()..]) == s.grid(0), "{out}");
        r.typeset(&doc(".ft B"));
    }

    #[test]
    fn links_bookmarks_and_document_info_for_the_pdf() {
        let Some(mut r) = diary() else { return };
        let meta = Tree::MetaDataBlock(Box::new(cat(
            Tree::MetaDataItem("title".into(), "Über (alles)".into()),
            Tree::MetaDataItem("author".into(), "A. Writer".into()),
        )));
        let heading = Tree::Heading(lit("Wörter"), 1, "here".into());
        let link = Tree::HyperRef(lit("groff"), lit("https://www.gnu.org/"));
        let back = Tree::DocRef("here".into(), lit("up"));
        let tree = cat(cat(meta, heading), cat(cat(cat(*lit("See "), link), *lit(" and ")), back));
        let out = r.typeset(&tree);
        assert!(out.contains("x X ps:exec [/PageMode /UseOutlines /DOCVIEW pdfmark\n"), "{out}");
        assert!(out.contains("x X ps:exec [/Title (\\[u00DC]ber \\(alles\\)) /DOCINFO pdfmark\n"), "{out}");
        assert!(out.contains("x X ps:exec [/Author (A. Writer) /DOCINFO pdfmark\n"), "{out}");
        // the anchor names the destination; level 1 is mom's HEADING 2
        assert!(out.contains("x X ps:exec [/Dest /here /Title (W\\[u00F6]rter) /Level 3 /OUT pdfmark\n"), "{out}");
        assert!(out.contains("/Dest /here /View [/FitH -"), "{out}");
        // f is the tallest glyph of "groff" (742), g the deepest (242)
        assert!(out.contains("x X pdf: markstart 8162 -2662 2000 /Subtype /Link /Action << /Subtype /URI /URI (https://www.gnu.org/) >> /Border [0 0 0] /Color  [0.0 0.3 0.9]\n"), "{out}");
        assert!(out.contains("x X pdf: markstart 5115 -2607 2000 /Subtype /Link /Dest /here"), "{out}");
        assert_eq!(out.matches("x X pdf: markend").count(), 2, "{out}");
    }

    #[test]
    fn colors() {
        let s = PageStyle::diary();
        assert_eq!(s.color("mdr"), Some((42662, 11822, 17476)));
        assert_eq!(s.color("lightgrey"), Some((61166, 61166, 61166)));
    }
}

/// The typography debug view (`MATO_DEBUG_TYPO=1`, or `=kern` with the
/// kerning too; matogrout `--debug-typo[=kern]`): colored marks in the
/// gaps and under the baseline, drawn over everything else on the page,
/// and a summary on stderr.
///
/// - word spaces, by how far they are stretched against their natural
///   width: green up to 1.25, yellow (mustard) up to 1.6, orange up to 2, red
///   beyond; blue where they are squeezed
/// - hyphens underlined: orange, red from the third hyphenated line in
///   a row on
/// - margin kerning: teal bars where the first / last glyph hangs into
///   the margin
/// - grey value: a strip left of each justified line, darker where it is
///   denser than the document's average (glyph advance widths against
///   glyphs plus spaces), lighter where it is looser
/// - kerning (`kern`): magenta ticks under negative pair kerns, cyan under
///   positive ones
struct TypoDebug {
    kern: bool,
    /// the document's mean density, see `density`
    mean: f64,
}

// All of luma about 0.5 (0.299 R + 0.587 G + 0.114 B): a viewer's dark
// mode that inverts each channel and turns the hue by 180 degrees (Miary)
// then shows the same hue. Hence a mustard rather than a bright yellow.
const DBG_GREEN: (u16, u16, u16) = (16384, 42598, 16384);
const DBG_YELLOW: (u16, u16, u16) = (42598, 34078, 0);
const DBG_ORANGE: (u16, u16, u16) = (62258, 26214, 0);
const DBG_RED: (u16, u16, u16) = (62258, 19661, 19661);
const DBG_BLUE: (u16, u16, u16) = (19661, 29491, 65535);
const DBG_TEAL: (u16, u16, u16) = (6554, 40632, 40632);
const DBG_MAGENTA: (u16, u16, u16) = (55706, 16384, 55706);
const DBG_CYAN: (u16, u16, u16) = (6554, 39321, 58982);
const DBG_PURPLE: (u16, u16, u16) = (32768, 19661, 55706);

/// glyphs against glyphs plus spaces: how dark a justified line reads
fn density(d: &para::LineDebug) -> Option<f64> {
    let sp: i32 = d.spaces.iter().map(|s| s.1).sum();
    (d.justified && d.ink + sp > 0 && !d.spaces.is_empty()).then(|| f64::from(d.ink) / f64::from(d.ink + sp))
}

fn space_color(ratio: f64) -> (u16, u16, u16) {
    if ratio < 0.98 {
        DBG_BLUE
    } else if ratio <= 1.25 {
        DBG_GREEN
    } else if ratio <= 1.6 {
        DBG_YELLOW
    } else if ratio <= 2.0 {
        DBG_ORANGE
    } else {
        DBG_RED
    }
}

/// a filled rectangle, top left (x, y), w wide, h high
fn dbg_rect(o: &mut String, x: i32, y: i32, w: i32, h: i32, (r, g, b): (u16, u16, u16)) {
    if w <= 0 || h <= 0 {
        return;
    }
    // mato's `pdf: overpath` (gropdf's `D` takes no negative moves): a
    // path drawn after the page's text, or a chapter letter behind the
    // text would cover it; its own q/Q keeps the color off the text
    let _ = writeln!(o, "V{y}\nH{x}\nx X pdf: overpath f={r},{g},{b} M 0 0 L {w} 0 L {w} {h} L 0 {h} Z");
}

/// a river: word spaces in consecutive lines that touch or overlap, a
/// white channel down the paragraph; per line its space (x from the
/// page's left, width) and the line's y and size
struct River {
    spaces: Vec<(i32, i32, i32, i32)>,
}

/// lines a river needs: over the bench and the diary 85 of three lines,
/// 3 of four
const RIVER_MIN: usize = 3;

/// the rivers of a page's text lines, of `river_min()` lines or more
fn rivers(page: &[Mark]) -> Vec<River> {
    let min = RIVER_MIN;
    let mut done = Vec::new();
    // chains still open: their last space (x, w) and all their spaces
    let mut open: Vec<River> = Vec::new();
    let mut prev: Option<(i32, i32, i32)> = None; // the last line's y, x and size
    for m in page {
        let Mark::Line { y, x, line, .. } = m else { continue };
        let Some(d) = line.dbg.as_deref() else { continue };
        // justified lines only: code, tables and verse line up on purpose
        if !d.justified {
            done.extend(open.drain(..));
            prev = None;
            continue;
        }
        let size = line.glyphs.first().map_or(10 * PT, |(_, g)| g.size);
        let next_to = prev.is_some_and(|(py, px, ps)| *x == px && ps == size && *y > py && *y - py <= size * 2);
        if !next_to {
            done.extend(open.drain(..));
        }
        prev = Some((*y, *x, size));
        let base = x + line.x0;
        let mut taken = vec![false; open.len()];
        let mut next_open = Vec::new();
        for &(sx, w, _) in &d.spaces {
            let (a, b) = (base + sx, base + sx + w);
            let hit = open.iter().enumerate().position(|(k, r)| {
                // centres no further apart than half the narrower space:
                // a channel straight enough to see, not one drifting
                !taken[k] && r.spaces.last().is_some_and(|&(px, pw, _, _)| ((a + b) - (2 * px + pw)).abs() <= pw.min(w))
            });
            match hit {
                Some(k) => {
                    taken[k] = true;
                    let mut r = std::mem::replace(&mut open[k], River { spaces: Vec::new() });
                    r.spaces.push((a, w, *y, size));
                    next_open.push(r);
                }
                None => next_open.push(River { spaces: vec![(a, w, *y, size)] }),
            }
        }
        for (k, r) in open.into_iter().enumerate() {
            if !taken[k] {
                done.push(r);
            }
        }
        open = next_open;
    }
    done.extend(open);
    done.retain(|r| r.spaces.len() >= min);
    done
}

fn line_stats(pages: &[Vec<Mark>]) -> TypoStats {
    let mut t = TypoStats::default();
    let mut para_lines = 0usize;
    t.rivers = pages.iter().map(|p| rivers(p).len()).sum();
    for d in pages.iter().flatten().filter_map(|m| if let Mark::Line { line, .. } = m { line.dbg.as_deref() } else { None }) {
        if d.hyphen {
            t.hyphenated += 1;
        }
        if d.hy_run >= 3 {
            t.hyphen_runs += 1;
        }
        t.edge_hyphens += usize::from(d.edge_hyphen);
        t.weak_hyphens += usize::from(d.weak_hyphen);
        para_lines += 1;
        if d.justified {
            t.justified += 1;
            let r = max_ratio(d);
            t.over_125 += usize::from(r > 1.25);
            t.over_16 += usize::from(r > 1.6);
            t.over_2 += usize::from(r > 2.0);
        } else {
            // a paragraph's last line (not justified): its end
            t.paragraphs += 1;
            let last_short = d.spaces.is_empty() && d.ink < d.measure / 6;
            if para_lines >= 2 && last_short {
                t.short_last += 1;
            }
            para_lines = 0;
        }
    }
    t
}

/// the widest space of a line against its natural width
fn max_ratio(d: &para::LineDebug) -> f64 {
    d.spaces.iter().map(|s| f64::from(s.1) / f64::from(s.2.max(1))).fold(0.0, f64::max)
}

/// what a line costs the score: loose spaces (over 1.25x a little, over
/// 1.6x half a line, over 2x a whole one), spaces squeezed below 0.85x,
/// a hyphen, a third hyphen in a row
fn line_faults(d: &para::LineDebug) -> f64 {
    let mut f = 0.0;
    if d.justified {
        let max = max_ratio(d);
        let min = d.spaces.iter().map(|s| f64::from(s.1) / f64::from(s.2.max(1))).fold(f64::MAX, f64::min);
        f += if max > 2.0 {
            1.0
        } else if max > 1.6 {
            0.5
        } else if max > 1.25 {
            0.15
        } else {
            0.0
        };
        if min < 0.85 {
            f += 0.15;
        }
    }
    if d.hyphen {
        f += 0.1;
    }
    if d.hy_run >= 3 {
        f += 0.5;
    }
    f
}

impl TypoDebug {
    /// MATO_DEBUG_TYPO: None off, Some(false) on, Some(true) with kerns
    fn level() -> Option<bool> {
        match std::env::var("MATO_DEBUG_TYPO").ok()?.as_str() {
            "" | "0" | "off" => None,
            "kern" | "all" | "2" => Some(true),
            _ => Some(false),
        }
    }

    fn new(level: Option<bool>, pages: &[Vec<Mark>], fonts: &Fonts, report: &mut Vec<String>) -> Option<TypoDebug> {
        let kern = level?;
        let lines = || {
            pages.iter().enumerate().flat_map(|(pn, p)| {
                p.iter().filter_map(move |m| match m {
                    Mark::Line { line, y, .. } => line.dbg.as_deref().map(|d| (pn + 1, *y, d)),
                    _ => None,
                })
            })
        };
        let ds: Vec<f64> = lines().filter_map(|(_, _, d)| density(d)).collect();
        let mean = if ds.is_empty() { 0.0 } else { ds.iter().sum::<f64>() / ds.len() as f64 };
        // the summary
        let (mut just, mut wide, mut very, mut squeezed, mut hyph, mut runs, mut hang) = (0, 0, 0, 0, 0, 0, 0);
        let (mut expanded, mut max_expand) = (0, 0);
        let mut worst: Option<(f64, usize, i32)> = None;
        let (mut fault_sum, mut counted) = (0.0, 0);
        for (pn, y, d) in lines() {
            fault_sum += line_faults(d);
            counted += 1;
            if d.hyphen {
                hyph += 1;
            }
            if d.hy_run == 3 {
                runs += 1;
            }
            if d.lp > 0 || d.rp > 0 {
                hang += 1;
            }
            if d.expand != 0 {
                expanded += 1;
                max_expand = max_expand.max(d.expand.abs());
            }
            if !d.justified {
                continue;
            }
            just += 1;
            let max = d.spaces.iter().map(|s| f64::from(s.1) / f64::from(s.2.max(1))).fold(0.0, f64::max);
            let min = d.spaces.iter().map(|s| f64::from(s.1) / f64::from(s.2.max(1))).fold(f64::MAX, f64::min);
            if max > 2.0 {
                very += 1;
            } else if max > 1.6 {
                wide += 1;
            }
            if min < 0.98 {
                squeezed += 1;
            }
            if worst.is_none_or(|w| max > w.0) {
                worst = Some((max, pn, y));
            }
        }
        // 100 for a text without a loose, squeezed or hyphenated line
        let score = if counted == 0 { 100.0 } else { (100.0 * (1.0 - fault_sum / f64::from(counted))).max(0.0) };
        report.push(format!(
            "score {score:.0}; {just} justified lines; spaces wider than 1.6x in {wide}, wider than 2x in {very}, squeezed in {squeezed}; \
             {hyph} hyphenated lines, {runs} runs of 3+; {hang} lines hang into the margin; mean density {mean:.3}"
        ));
        report.push(format!("font expansion in {expanded} lines, at most {:.1}%", f64::from(max_expand) / 1000.0));
        if let Some((r, pn, y)) = worst {
            report.push(format!("widest spaces {r:.2}x natural, page {pn}, {:.0} mm from the top", f64::from(y) / 72000.0 * 25.4));
        }
        // spots: lines with spaces beyond 1.25x or a hyphen, with their
        // text, for an editor to find them in the source (Miary, which
        // picks by difficulty: easy beyond 1.6x and a third hyphen in a
        // row, medium beyond 1.25x, hard every hyphen too). After the
        // widest space: `hyphen` for a hyphenated line, `run` for the
        // third or later in a row.
        let mut prev_hyphen = false;
        // a river is reported with its middle line
        let river_lines: std::collections::HashSet<(usize, i32)> = pages
            .iter()
            .enumerate()
            .flat_map(|(pn, p)| rivers(p).into_iter().map(move |r| (pn + 1, r.spaces[r.spaces.len() / 2].2)))
            .collect();
        for (pn, y, d, line) in pages.iter().enumerate().flat_map(|(pn, p)| {
            p.iter().filter_map(move |m| match m {
                Mark::Line { line, y, .. } => line.dbg.as_deref().map(|d| (pn + 1, *y, d, line)),
                _ => None,
            })
        }) {
            let ratio = if d.justified { max_ratio(d) } else { 0.0 };
            let river = river_lines.contains(&(pn, y));
            if ratio > 1.25 || d.hyphen || river {
                let mut text = String::new();
                for (gi, (_, g)) in line.glyphs.iter().enumerate() {
                    if d.space_at.contains(&gi) {
                        text.push(' ');
                    }
                    text.push_str(&fonts.get(g.font).text_of(g.glyph));
                }
                // only whole words: not the tail of a word hyphenated on the
                // line before, nor the head of one hyphenated at its end
                let mut words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
                if prev_hyphen && !words.is_empty() {
                    words.remove(0);
                }
                if d.hyphen {
                    words.pop();
                }
                let mut what = format!("{ratio:.2}x");
                if d.hyphen {
                    what.push_str(" hyphen");
                }
                if d.hy_run >= 3 {
                    what.push_str(" run");
                }
                if river {
                    what.push_str(" river");
                }
                if !words.is_empty() {
                    report.push(format!("spot: page {pn}, {what}: {}", words.join(" ")));
                }
            }
            prev_hyphen = d.hyphen;
        }
        report.push(format!(
            "spaces green <=1.25x, yellow <=1.6x, orange <=2x, red beyond, blue squeezed; \
             hyphens orange (red: 3rd in a row); purple bars: rivers; teal: margin kerning; strip left: grey value{}",
            if kern { "; magenta/cyan: negative/positive kerns" } else { "" }
        ));
        Some(TypoDebug { kern, mean })
    }

    fn draw(&self, o: &mut String, page: &[Mark], _pn: usize) {
        for m in page {
            let Mark::Line { y, x, line, .. } = m else { continue };
            let Some(d) = line.dbg.as_deref() else { continue };
            let size = line.glyphs.first().map_or(10 * PT, |(_, g)| g.size);
            let base = x + line.x0;
            let (y, top, h) = (*y, *y - size * 7 / 10, size * 9 / 10);
            if d.justified {
                for &(sx, w, nat) in &d.spaces {
                    let ratio = f64::from(w) / f64::from(nat.max(1));
                    dbg_rect(o, base + sx, top, w, h, space_color(ratio));
                }
            }
            if d.hyphen {
                if let Some((gx, g)) = line.glyphs.last() {
                    let c = if d.hy_run >= 3 { DBG_RED } else { DBG_ORANGE };
                    dbg_rect(o, base + gx, y + size / 8, g.w, size / 10, c);
                }
            }
            let margin = base + d.lp;
            if d.lp > 0 {
                dbg_rect(o, base, y + size / 8, d.lp, size / 10, DBG_TEAL);
            }
            if d.rp > 0 {
                dbg_rect(o, margin + d.measure, y + size / 8, d.rp, size / 10, DBG_TEAL);
            }
            if let Some(dn) = density(d) {
                // 1% denser than the mean is 10% darker
                let level = (0.5 - (dn - self.mean) / self.mean * 10.0).clamp(0.0, 1.0);
                let v = (level * 65535.0) as u16;
                dbg_rect(o, x - 5 * PT, top, 2 * PT, h, (v, v, v));
            }
            if self.kern {
                for (gx, g) in &line.glyphs {
                    if g.kern != 0 {
                        let c = if g.kern < 0 { DBG_MAGENTA } else { DBG_CYAN };
                        let w = g.kern.abs().max(PT / 2);
                        dbg_rect(o, base + gx - w, y + size / 4, w, size / 12, c);
                    }
                }
            }
        }
        // rivers, over the spaces: a bar down the middle of each, joined
        // across the line gaps
        for r in rivers(page) {
            for (k, &(sx, w, y, size)) in r.spaces.iter().enumerate() {
                let top = if k == 0 { y - size * 7 / 10 } else { r.spaces[k - 1].2 };
                dbg_rect(o, sx + w / 2 - PT / 2, top, PT, y + size / 5 - top, DBG_PURPLE);
            }
        }
    }
}
