//! the typesetter: sets the syntax tree itself (Knuth-Plass line
//! breaking, hyphenation, page building) into pages of placed glyphs
//! (`Document`), which `mato::pdf` writes.
//!
//! The page setup comes from a style sheet (see `mato::css`). Every line
//! sits on a baseline grid of `leading`, starting one leading below the
//! top margin.
pub mod hyph;
pub mod letter;
pub mod para;
mod math;
mod structure;
pub use math::Setting;
pub mod preamble;

use std::rc::Rc;

use crate::highlight;
use crate::lang::Lang;
use crate::process::image_converter::{spec, Place, Side, Spec};
use crate::syntax::{Align, Table, Tree};
use crate::{escapes, font};
use hyph::Hyphenator;
pub use structure::Element;
use structure::Structure;
pub use para::{Fonts, InChar, Style, Line, Link, PGlyph, Rgb};
use para::{Breaker, Item, ParaBuilder, NOKERN, SHY};

/// the unit of every measure here: a thousandth of a point
pub const PT: i32 = 1000;

#[derive(Debug, Clone)]
pub struct PageStyle {
    pub paper_width: i32,
    pub paper_height: i32,
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
    pub size: i32,
    pub leading: i32,
    pub para_indent: i32,
    /// the fewest lines of a paragraph at the end of a page, and at the top
    /// of the next
    pub orphans: i32,
    pub widows: i32,
    pub family: String,
    pub hyphenation_file: Option<String>,
    /// font for code (its file's name, e.g. `IosevkaCurlySlabR`)
    pub code_font: String,
    /// code size in percent of the text size
    pub code_size: i32,
    /// font of margin notes and chapter marks
    pub note_font: String,
    /// margin note size relative to the text size
    pub note_size: i32,
    pub note_width: i32,
    pub note_gutter: i32,
    /// heading levels 0..2; `####` and below look like the last
    pub headings: [HeadingStyle; 3],
    /// named colors, 16 bit RGB
    pub colors: Vec<(String, (u16, u16, u16))>,
    /// text color of links
    pub link_color: (u16, u16, u16),
    /// German quotes „…“ instead of English “…”
    /// the language the quotation marks are those of
    pub quotes: Lang,
    /// flush left, ragged right instead of justified
    pub ragged: bool,
    /// blank grid lines between paragraphs
    pub para_space: i32,
    /// what stands in the page's margins; None: the page number, "-3-",
    /// centered below the text
    pub margin_boxes: Option<Vec<MarginBox>>,
    /// a page of its own for the document's title and author
    pub title_page: Option<TitlePage>,
    /// a letter's address field, its top and the left of its text: a document
    /// with a `to` in its meta data has it (see [`letter`])
    pub address: Option<(i32, i32)>,
    /// how a page looks that is nothing but a heading which starts a page
    pub section_page: Option<TitlePage>,
    /// None: black on white
    pub text_color: Option<(u16, u16, u16)>,
    pub background: Option<Background>,
    /// the color of a list's bullets
    pub marker_color: Option<(u16, u16, u16)>,
    /// behind and of the text of code blocks
    pub code_background: Option<(u16, u16, u16)>,
    pub code_color: Option<(u16, u16, u16)>,
    /// of keywords, strings …, as in `highlight::Kind`, and behind lines that stand out
    pub code_colors: [Option<(u16, u16, u16)>; crate::highlight::KINDS],
    pub code_marked: Option<(u16, u16, u16)>,
    /// of alerts, in the order of `Alert::ALL`
    pub alert_colors: [(u16, u16, u16); 5],
    /// the family for formulas (`--math-font`); None: the best there is
    pub math_font: Option<String>,
    /// how wide diagrams and images without a size are set (None: a diagram
    /// at Pikchr's scale, an image 100 points square) ...
    pub image_width: Option<i32>,
    /// ... and how high at most
    pub image_height: Option<i32>,
    /// photos have no more pixels to the inch than they need (`--image-dpi`; 0: all they have)
    pub image_dpi: u32,
    /// how many columns the text is set in, the space between them (None:
    /// one and a half ems), and how many an index has
    pub columns: i32,
    pub column_gap: Option<i32>,
    pub index_columns: i32,
}

/// a line in the page's margin (CSS's `@bottom-right` and so on)
#[derive(Debug, Clone, PartialEq)]
pub struct MarginBox {
    /// above the text, not below it
    pub top: bool,
    /// 0 left, 1 center, 2 right
    pub side: u8,
    /// empty: nothing
    pub content: Vec<Content>,
    /// None: the text's
    pub size: Option<i32>,
    pub color: Option<(u16, u16, u16)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Text(String),
    /// the page's number
    Page,
    /// the number of pages
    Pages,
    /// the first heading on the page or the last before it. Level: from 0;
    /// `except`: nothing on a page with one
    Heading { level: u8, except: bool },
}

/// the title is set in the first heading's font
#[derive(Debug, Clone)]
pub struct TitlePage {
    pub size: i32,
    /// how wide its lines may get; None: the text's width
    pub width: Option<i32>,
    pub color: Option<(u16, u16, u16)>,
    pub background: Option<Background>,
}

/// a page's color, or bands of colors with hard edges (CSS's
/// `linear-gradient` with two stops in one place)
#[derive(Debug, Clone, PartialEq)]
pub struct Background {
    /// where the bands lead, clockwise from the top
    pub angle: f64,
    /// each color and where it begins; the first at 0
    pub bands: Vec<((u16, u16, u16), Offset)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Offset {
    Length(i32),
    Percent(f64),
}

impl Background {
    /// the bands on a page of `w` by `h`, each reaching to the last edge
    fn shapes(&self, w: i32, h: i32) -> Vec<Shape> {
        let (wf, hf) = (f64::from(w), f64::from(h));
        let (sin, cos) = self.angle.to_radians().sin_cos();
        // the gradient's line runs through the middle, as long as the
        // corners need it
        let length = (wf * sin).abs() + (hf * cos).abs();
        let along = |(x, y): (f64, f64)| (x - wf / 2.0) * sin - (y - hf / 2.0) * cos + length / 2.0;
        let page = [(0.0, 0.0), (wf, 0.0), (wf, hf), (0.0, hf)];
        let mut out = Vec::new();
        for (color, from) in &self.bands {
            let from = match from {
                Offset::Length(l) => f64::from(*l),
                Offset::Percent(p) => length * p / 100.0,
            };
            // the part of the page beyond `from`
            let mut part = Vec::new();
            for (i, &a) in page.iter().enumerate() {
                let b = page[(i + 1) % 4];
                let (da, db) = (along(a) - from, along(b) - from);
                if da >= -0.5 {
                    part.push(a);
                }
                if (da > 0.5 && db < -0.5) || (da < -0.5 && db > 0.5) {
                    let t = da / (da - db);
                    part.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                }
            }
            if part.len() < 3 {
                continue;
            }
            let at = |p: (f64, f64)| (p.0.round() as i32, p.1.round() as i32);
            let mut path: Vec<Seg> = part
                .iter()
                .enumerate()
                .map(|(i, &p)| if i == 0 { Seg::M(at(p).0, at(p).1) } else { Seg::L(at(p).0, at(p).1) })
                .collect();
            path.push(Seg::Z);
            out.push(Shape { fill: Some(*color), stroke: None, path });
        }
        out
    }

    /// as the first mark of a page
    fn mark(&self, s: &PageStyle) -> Mark {
        let (w, h) = (s.paper_width, s.paper_height);
        Mark::Image { y: 0, x: 0, w, h, path: Pic::Drawing(Rc::new(Drawn { shapes: self.shapes(w, h), labels: Vec::new() })), tag: 0 }
    }
}

#[derive(Debug, Clone)]
pub struct HeadingStyle {
    pub face: Face,
    /// size relative to the text size
    pub size: i32,
    pub caps: bool,
    pub tracking: i32,
    /// a family of its own, else the text's
    pub family: Option<String>,
    /// text color
    pub color: Option<(u16, u16, u16)>,
    /// grid lines before and after; None
    /// before: one line, none at the top of a page
    pub space_before: Option<i32>,
    pub space_after: i32,
    /// a rule below; the diary's date heading has one
    pub rule: bool,
    /// it starts a new page
    pub new_page: bool,
    /// it stands across all columns
    pub spans: bool,
}

impl HeadingStyle {
    fn new(face: Face, size: i32, caps: bool, tracking: i32, rule: bool) -> HeadingStyle {
        HeadingStyle { face, size, caps, tracking, family: None, color: None, space_before: None, space_after: 0, rule, new_page: false, spans: false }
    }
}

impl PageStyle {
    /// the page of the author's diary; other styles start from it
    pub fn diary() -> PageStyle {
        PageStyle {
            paper_width: 421_000,
            paper_height: 595_000,
            left: 72_000,
            right: 421_000 - 72_000 - 273_600,
            top: 54_000,
            bottom: 54_000,
            size: 11 * PT,
            leading: 13_167,
            para_indent: 16_500,
            orphans: 2,
            widows: 2,
            family: "Alegreya".into(),
            hyphenation_file: Some("hyphen.den".into()),
            code_font: "IosevkaCurlySlabR".into(),
            code_size: 80,
            note_font: "GrenzeGothischR".into(),
            note_size: -PT,
            note_width: 48 * PT,
            note_gutter: 11 * PT,
            headings: [
                HeadingStyle { spans: true, ..HeadingStyle::new(Face::R, -PT, true, 0, true) },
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
            // 0.0 0.3 0.9
            link_color: (0, 19660, 58982),
            quotes: Lang::De,
            ragged: false,
            para_space: 0,
            margin_boxes: None,
            title_page: None,
            address: None,
            section_page: None,
            text_color: None,
            background: None,
            marker_color: None,
            code_background: None,
            alert_colors: crate::css::ALERTS[0],
            code_color: None,
            code_colors: highlight::LIGHT.map(crate::css::color),
            code_marked: crate::css::color(highlight::MARKED[0]),
            math_font: None,
            image_width: None,
            image_height: None,
            image_dpi: 0,
            columns: 1,
            column_gap: None,
            index_columns: 2,
        }
    }

    /// a named color: the style's, or red and black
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

    /// line spacing of margin notes: two points more than their size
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

    /// the baseline of the last footnote line
    fn notes_end(&self) -> i32 {
        self.paper_height - self.bottom + 180
    }

    pub fn column_gap(&self) -> i32 {
        self.column_gap.unwrap_or(self.size * 3 / 2)
    }

    /// how wide each of `n` columns is
    fn column_width(&self, n: i32) -> i32 {
        ((self.line_length() - self.column_gap() * (n - 1)) / n).max(self.size)
    }

    /// is there room for text beside a picture `w` wide, in a line of `ll`?
    fn room_beside(&self, ll: i32, w: i32) -> bool {
        ll - w - ROW_GAP >= 8 * self.size
    }

    /// is there room beside a picture that wide, in how many columns?
    pub(crate) fn beside(&self, w: Side) -> u8 {
        let has = |n: &u8| {
            let ll = self.column_width((*n).into());
            self.room_beside(ll, match w {
                Side::Points(n) => (n * f64::from(PT)).round() as i32,
                Side::Percent(n) => (n * f64::from(ll) / 100.0).round() as i32,
            })
        };
        (1..=6).take_while(has).last().unwrap_or(0)
    }

    /// line spacing of footnotes, which are two points smaller than the text
    fn fn_lead(&self) -> i32 {
        // (as large as on slides they need more)
        if self.size > 12 * PT { self.size } else { 11 * PT }
    }

    /// leading of an image label: a point smaller than the text, two
    /// points lead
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

    /// last grid line of a page: the first one at or below the bottom
    /// margin still goes on the page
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

fn rgb16((r, g, b): (u8, u8, u8)) -> Rgb {
    (u16::from(r) * 257, u16::from(g) * 257, u16::from(b) * 257)
}

struct DropCap {
    glyph: PGlyph,
    /// the letter, for the PDF's text (see `Line::actual`)
    ch: char,
    lines: usize,
    /// the letter at text size, for the top of a page (see `set_pages`)
    plain: Option<PGlyph>,
}

enum Block {
    /// `notes`: right margin notes, level with the paragraph's first line;
    /// `quote`: how many quotations it is in; `joined`: it goes on after a
    /// line break in the one above
    /// `tag`, here and below: the element of the structure it is
    Para { tag: usize, items: Vec<Item>, indent: bool, dropcap: Option<DropCap>, notes: Vec<Tagged>, item: Option<ListItem>, quote: i32, joined: bool, bars: Vec<Bar> },
    /// a left margin note, level with the next line
    LeftNote(Tagged),
    /// `title` and `name` for the PDF bookmark
    /// `label`: "Chapter 1", on a line of its own above
    Heading { tag: usize, level: u8, label: Vec<Item>, items: Vec<Item>, title: String, name: String },
    Space,
    /// the blank line an empty paragraph leaves before a list or a
    /// code block; unlike `Space` it is kept at the top of a page
    Blank,
    ChapterMark { text: Vec<InChar>, color: Option<String> },
    /// a code block, one output line per source line
    /// `inset`: where the text of the list item it is in starts
    /// `marked`: which of them stand out
    /// `numbers`: what stands before each, and how wide that is
    Code { lines: Vec<Line>, marked: Vec<bool>, inset: i32, numbers: (Vec<Option<Line>>, i32), bars: Vec<Bar> },
    /// an image, centered, with its label below
    Image(Image),
    /// the end of an alert whose last part draws no bar of its own
    Bars(Vec<Bar>),
    /// `caption`: above it, like an image's; `name`: a place links lead to
    Table { tag: usize, align: Vec<Align>, rows: Vec<Vec<Tagged>>, spans: Vec<[usize; 4]>, caption: Vec<Line>, name: Option<String>, inset: i32, place: Place },
    /// a formula on a line of its own; `numbers`: "(1)", at the right edge,
    /// and `names` that links lead to, each so far below its baseline
    /// (i32::MIN: at the top)
    Formula { line: Line, set: Rc<math::Setting>, numbers: Vec<(i32, Line)>, names: Vec<(i32, String)>, inset: i32 },
    /// a horizontal rule
    Rule,
    /// `//.SP n`: n lines of space (negative: up)
    Skip(i32),
    /// `//.NEWPAGE`, `//.bp`
    NewPage,
    /// `//.ne n`: a new page unless n lines fit
    Need(i32),
    /// what follows is set in that many columns ...
    Columns(i32),
    /// ... up to here
    ColumnsEnd,
}

/// what an image shows: a PDF file, or a diagram mato draws itself
#[derive(Clone)]
pub enum Pic {
    File(String),
    Drawing(Rc<Drawn>),
}

/// a diagram, relative to its top left corner
pub struct Drawn {
    pub shapes: Vec<Shape>,
    pub labels: Vec<DrawnLabel>,
}

/// a filled or stroked path
#[derive(Debug, Default)]
pub struct Shape {
    pub fill: Option<Rgb>,
    pub stroke: Option<Stroke>,
    pub path: Vec<Seg>,
}

#[derive(Debug)]
pub struct Stroke {
    pub color: Rgb,
    pub width: i32,
    /// on, off
    pub dash: Option<(i32, i32)>,
    pub round: bool,
}

/// move, line and curve to a point (x, y), y down; close the path
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    M(i32, i32),
    L(i32, i32),
    C([i32; 6]),
    Z,
}

impl Shape {
    /// a filled rectangle at (x, y)
    pub fn rect(x: i32, y: i32, w: i32, h: i32, fill: Rgb) -> Shape {
        Shape { fill: Some(fill), stroke: None, path: vec![Seg::M(x, y), Seg::L(x + w, y), Seg::L(x + w, y + h), Seg::L(x, y + h), Seg::Z] }
    }
}

pub struct DrawnLabel {
    /// start and baseline
    pub x: i32,
    pub y: i32,
    pub line: Line,
    pub color: Option<Rgb>,
    /// degrees counterclockwise about a point
    pub rotate: Option<(f64, i32, i32)>,
}

/// an image (a float): `path` is None when
/// the file cannot be embedded, which keeps the space but draws nothing
#[derive(Clone)]
struct Image {
    /// its size is the style's, so it may be made smaller to fit
    shrinks: bool,
    path: Option<Pic>,
    w: i32,
    h: i32,
    /// the caption (italic, a point smaller, grey)
    label: Vec<Line>,
    /// a place links lead to
    name: Option<String>,
    tag: usize,
    /// the pictures side by side that it is made of, each with where it
    /// begins; it has no path and no caption itself
    row: Vec<(i32, Image)>,
    place: Place,
    /// where a click on it leads
    link: Option<Rc<Link>>,
    /// a table that goes elsewhere on the page, as a picture
    table: Option<Box<SetTable>>,
}

/// a table as it stands at the top of a page
#[derive(Clone)]
struct SetTable {
    marks: Vec<Mark>,
    /// how many lines it takes with the blank one below
    lines: i32,
    /// its upper edge
    top: i32,
}

impl Image {
    /// the lines of its caption, of a row the most
    fn label_lines(&self) -> i32 {
        self.row.iter().map(|(_, i)| i.label.len()).max().unwrap_or(self.label.len()) as i32
    }

    /// `width` wide, in its proportions
    fn scale(&mut self, width: i32) {
        let (from, to) = (i64::from(self.w.max(1)), i64::from(width));
        let k = |v: i32| (i64::from(v) * to / from) as i32;
        self.h = k(self.h);
        for (x, i) in &mut self.row {
            *x = k(*x);
            i.scale(k(i.w));
        }
        self.w = width;
    }
}

/// between pictures side by side
const ROW_GAP: i32 = 12 * PT;

/// the text after an image resumes on the first grid line at least `IMG_SHIM` plus one
/// leading below the image (plus the label's leading), and the label's
/// baseline is `LABEL_DROP` below the image
const IMG_SHIM: i32 = 3841;
/// the same for a float that waited for the top of the next page
const IMG_SHIM_DEFERRED: i32 = 14813;
const LABEL_DROP: i32 = 13647;

/// a list item paragraph: all its lines start at `text_x`, the bullet
/// sits at `bullet_x` (both relative to the left margin)
#[derive(Clone)]
struct ListItem {
    text_x: i32,
    bullet_x: i32,
    bullet: Bullet,
    /// where its first line starts, if not at `text_x`
    first_x: Option<i32>,
    /// a place links lead to
    name: Option<String>,
    /// a table of contents' page number, at the end of its last line
    page: Option<Line>,
    /// a chapter in one: no dots before the number
    chapter: bool,
}

#[derive(Clone)]
enum Bullet {
    /// a glyph or a number
    Line(Line),
    /// an empty or ticked box, and its element
    Box(bool, usize),
    /// none: the item goes on after a line break
    None,
}

/// how far every list level is indented
const LIST_SHIFT: i32 = 18 * PT;

/// how far a quotation is indented on both sides
const QUOTE_SHIFT: i32 = 18 * PT;
const BAR_WIDTH: i32 = 2 * PT;

/// the bar beside an alert; each has a number, so that it is one bar from
/// its first line to its last
#[derive(Clone, Copy)]
struct Bar {
    id: usize,
    x: i32,
    color: Rgb,
}

/// a list being collected
struct OpenList {
    /// where the text of its items starts
    text_x: i32,
    /// a numbered list's next number, and the width of its widest
    number: Option<(u32, i32)>,
}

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
    /// what could not go where it says
    misplaced: std::cell::RefCell<Vec<String>>,
    /// the typography debug view: None off, Some(false) on, Some(true)
    /// with kerns; from MATO_DEBUG_TYPO unless set
    pub typo: Option<bool>,
    /// the debug view's summary of the last document, one line each
    /// (shared, like `stats`)
    pub typography: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    style: PageStyle,
    fonts: Rc<Fonts>,
    /// per heading level, the index of its family's roman face; 0 for the
    /// text's family
    heading_fam: [usize; 3],
    hyph: Option<std::sync::Arc<Hyphenator>>,
    /// the words of the document and of the word list (`MATO_WORDS`, or
    /// ~/.local/share/mato/words.txt), lower case: a compound's joints
    lexicon: std::collections::HashSet<String>,
    /// its words as they were set, and their hyphenation points
    words: para::KnownWords,
    /// ... and those of its code
    code_words: para::KnownWords,
    /// the breaks of its paragraphs, while it is set more than once
    breaks: Option<Rc<para::KnownBreaks>>,
    /// the page of every named place, as the last pass set them, where
    /// the document prints page numbers (`Tree::PageNumber`, `Tree::Toc`,
    /// `Tree::Index`)
    page_of: std::collections::HashMap<String, usize>,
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
    let fonts = Rc::new(Fonts::new(&font_names)?);
    let hyph = match &style.hyphenation_file {
        Some(f) => Some(Hyphenator::shared(f)?),
        None => None,
    };
    Ok(Renderer { stats: Default::default(), typo_notes: Default::default(), misplaced: Default::default(), typo: TypoDebug::level(), typography: Default::default(), style, fonts, heading_fam, hyph, lexicon: Default::default(), words: Default::default(), code_words: Default::default(), breaks: None, page_of: Default::default(), warnings: Vec::new() })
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
            Tree::Document(b) | Tree::Color(b) | Tree::ChapterMark(b) | Tree::Heading(b, ..) | Tree::Bold(b) | Tree::Italic(b)
            | Tree::BoldItalic(b) | Tree::SmallCaps(b) | Tree::Quote(b) | Tree::Footnote(b) | Tree::RightSidenote(b) | Tree::LeftSidenote(b)
            | Tree::DocRef(_, b) | Tree::List(b, _) | Tree::ListItem(b, _) | Tree::OrderedList(b, ..) | Tree::BlockQuote(_, b)
            | Tree::Strike(b) | Tree::Source(b, _) | Tree::Cite(b, _) => stack.push(b),
            Tree::Bibliography(r) => stack.extend(r.iter().map(|r| &r.text)),
            Tree::Toc(e) => stack.extend(e.iter().map(|e| &e.text)),
            Tree::Index(e) => stack.extend(e.iter().map(|e| &e.text)),
            Tree::IndexMark(b, _) => stack.push(b),
            Tree::Figure(f) => stack.extend([&f.caption, &f.body]),
            Tree::Table(t) => stack.extend(t.rows.iter().flatten()),
            Tree::HyperRef(a, b) | Tree::Cat(a, b) => {
                stack.push(b);
                stack.push(a);
            }
            _ => {}
        }
    }
}

/// how often a document is set again for its page numbers, at most (two
/// passes do unless a number's width moves a line)
const PASSES: usize = 6;

fn prints_page_numbers(t: &Tree) -> bool {
    let mut stack = vec![t];
    while let Some(t) = stack.pop() {
        match t {
            Tree::PageNumber(_) | Tree::Toc(_) | Tree::Index(_) => return true,
            Tree::Document(b) | Tree::Heading(b, ..) | Tree::Bold(b) | Tree::Italic(b) | Tree::BoldItalic(b) | Tree::Quote(b)
            | Tree::Footnote(b) | Tree::RightSidenote(b) | Tree::LeftSidenote(b) | Tree::DocRef(_, b) | Tree::List(b, _)
            | Tree::ListItem(b, _) | Tree::OrderedList(b, ..) | Tree::BlockQuote(_, b) | Tree::Strike(b) | Tree::Source(b, _) => stack.push(b),
            Tree::Table(t) => stack.extend(t.rows.iter().flatten()),
            Tree::Image(b, ..) => stack.push(b),
            Tree::Figure(f) => stack.extend([&f.body, &f.caption]),
            Tree::Cat(a, b) => {
                stack.push(a);
                stack.push(b);
            }
            _ => {}
        }
    }
    false
}

/// no-break spaces where a line should not break (mato's own breaking):
/// "z. B.", "S. 12", "Dr. Müller", "2. Dezember"; narrow ones before a
/// unit's sign: "5 km", "189 €"
fn tie_spaces(s: &str) -> String {
    const NUMBERED: [&str; 10] = ["S.", "Nr.", "Abb.", "Kap.", "Bd.", "Tab.", "Fn.", "ca.", "Nr", "No."];
    const TITLES: [&str; 6] = ["Dr.", "Prof.", "Hr.", "Fr.", "St.", "Mr."];
    // (signs, which stand closer to their number than a word does)
    const UNITS: [&str; 78] = [
        "km", "m", "cm", "mm", "µm", "nm", "kg", "g", "mg", "µg", "t", "l", "L", "ml", "mL", "cl", "dl", "hl", "h", "min", "s", "ms", "µs", "ns", "km/h", "m/s", "m/s²",
        "mm²", "cm²", "m²", "km²", "ha", "cm³", "m³", "°C", "°F", "°", "%", "‰", "€", "$", "£", "V", "mV", "kV", "mA", "Ah", "mAh", "W", "kW", "MW", "GW", "Wh", "kWh", "MWh", "GWh", "J", "kJ", "MJ", "kcal",
        "Hz", "kHz", "MHz", "GHz", "Pa", "hPa", "kPa", "MPa", "bar", "dB", "kB", "KB", "MB", "GB", "TB", "mol", "Nm", "Ω",
    ];
    const UNIT_WORDS: [&str; 19] = [
        "Uhr", "EUR", "Euro", "Std.", "Min.", "Sek.", "Mio.", "Mrd.", "Tsd.", "Prozent", "Grad", "Meter", "Kilometer", "Stunden", "Minuten",
        "px", "pt", "kbit/s", "Mbit/s",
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
        let bare = if bare.ends_with('.') && !UNIT_WORDS.contains(&bare) && !MONTHS.contains(&bare) { &bare[..bare.len() - 1] } else { bare };
        let pc: Vec<char> = prev.chars().collect();
        let nc: Vec<char> = next.chars().collect();
        let initial = |c: &[char]| c.len() == 2 && c[0].is_alphabetic() && c[1] == '.';
        // also times and ranges: „9:15 Uhr“, „14–18 Uhr“, „(3 kWh)“
        let bare_number = prev.trim_start_matches(['(', '\u{b1}', '\u{2212}', '~', '<', '>']);
        let number = bare_number.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | ':' | '\u{2013}'))
            && bare_number.starts_with(|c: char| c.is_ascii_digit());
        let day = pc.len() <= 3 && pc.last() == Some(&'.') && pc[..pc.len() - 1].iter().all(char::is_ascii_digit) && pc.len() >= 2;
        // a dash never starts a line: „Spaß – kein“ breaks after it
        let tie = next == "\u{2013}" || next == "\u{2014}"
            || (initial(&pc) && nc.len() >= 2 && nc[0].is_alphabetic() && nc[1] == '.')
            || (NUMBERED.contains(&prev.as_str()) && nc[0].is_ascii_digit())
            || (TITLES.contains(&prev.as_str()) && nc[0].is_uppercase())
            || (number && !day && UNIT_WORDS.contains(&bare))
            || (day && MONTHS.contains(&bare));
        if number && !day && UNITS.contains(&bare) {
            out[i] = '\u{202f}';
        } else if tie {
            out[i] = '\u{a0}';
        }
    }
    out.into_iter().collect()
}

/// a space where a line can end
fn breaks_line(c: char) -> bool {
    c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{202f}')
}

/// split a literal into characters, resolving mato's escapes: `\[name]`
/// and `\(xx` (see `escapes`, or a glyph's name in the font), `\-` (a
/// minus), `\%` (a hyphenation point), `\~` (a space that does not
/// break), `\\`
fn literal_chars(s: &str) -> Vec<InChar> {
    let named = |name: String| {
        if let Some(c) = escapes::char_of(&name) {
            InChar::Exact(c)
        } else if let Some(c) = escapes::oldstyle(&name) {
            InChar::OldStyle(c)
        } else {
            InChar::Glyph(name)
        }
    };
    let mut out = Vec::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(InChar::Char(c));
            continue;
        }
        match it.next() {
            Some('[') => out.push(named(it.by_ref().take_while(|&c| c != ']').collect())),
            Some('(') => out.push(named(it.by_ref().take(2).collect())),
            // \% marks the word's only allowed hyphenation points
            Some('%') => out.push(InChar::Char(SHY)),
            Some('&') | Some(':') => {}
            Some('-') => out.push(InChar::Exact('\u{2212}')),
            Some('e') | Some('\\') => out.push(InChar::Char('\\')),
            Some('~') | Some(' ') => out.push(InChar::Char('\u{a0}')),
            // `\\.` is a full stop, `C:\\Users` keeps its backslash
            Some(o) => {
                if o.is_alphanumeric() {
                    out.push(InChar::Char('\\'));
                }
                out.push(InChar::Char(o));
            }
            None => out.push(InChar::Char('\\')),
        }
    }
    out
}

/// a chapter mark in front of a heading that begins a new page
/// no blank lines where an image or a table was that moved on; `blank`: where
/// the last one ended. Returns the block to go on with.
fn close_gap(p: &mut Pages, blank: (usize, i32), blocks: &[Block], next: usize) -> usize {
    if blank == (p.serial, p.n) && p.n > p.top_n && p.cleared != blank {
        p.n -= 1;
    }
    next + blocks[next..].iter().take_while(|b| matches!(b, Block::Space | Block::Blank)).count()
}

/// the chapter and the section a page is in, and whether they begin there
type Running = [(String, bool); 2];

fn running(pages: &[Vec<Mark>]) -> Vec<Running> {
    let mut now = Running::default();
    let of_page = |marks: &Vec<Mark>| {
        now.iter_mut().for_each(|h| h.1 = false);
        for m in marks {
            // (levels 2 and 3 of the bookmarks, see `Renderer::fill`)
            let Mark::Bookmark { title, level: level @ (2 | 3), .. } = m else { continue };
            let i = usize::from(*level) - 2;
            if title.is_empty() || now[i].1 {
                continue;
            }
            now[i] = (title.clone(), true);
            if i == 0 {
                now[1] = Default::default();
            }
        }
        now.clone()
    };
    pages.iter().map(of_page).collect()
}

fn marks_new_page(s: &PageStyle, blocks: &[Block]) -> bool {
    let next = blocks.iter().find(|b| !matches!(b, Block::Space | Block::Blank | Block::ChapterMark { .. }));
    matches!(blocks.first(), Some(Block::ChapterMark { .. })) && matches!(next, Some(Block::Heading { level, .. }) if s.headings[(*level as usize).min(2)].new_page)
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
        Tree::EscapeLit(s) if s == "`" => out.push(InChar::Exact('`')),
        Tree::Literal(s) | Tree::EscapeLit(s) => out.extend(literal_chars(s)),
        Tree::Bold(b) | Tree::Italic(b) | Tree::BoldItalic(b) | Tree::SmallCaps(b) | Tree::Strike(b) | Tree::Source(b, _) | Tree::Titled(b, _) | Tree::Cite(b, _) | Tree::DocRef(_, b) | Tree::HyperRef(b, _) => plain(b, out, color),
        Tree::InlineCode(b) => match escapes::code(b) {
            Some(s) => out.extend(literal_chars(&s)),
            None => plain(b, out, color),
        },
        Tree::Quote(b) => {
            out.push(InChar::Exact('\u{201C}'));
            plain(b, out, color);
            out.push(InChar::Exact('\u{201D}'));
        }
        Tree::Math(m) => out.extend(m.tex.chars().map(InChar::Char)),
        Tree::EmDash => out.push(InChar::Exact('\u{2014}')),
        Tree::EnDash => out.push(InChar::Exact('\u{2013}')),
        Tree::SingleQuote(opens) => out.push(InChar::Exact(if *opens { '\u{2018}' } else { '\u{2019}' })),
        _ => {}
    }
}

/// a heading or meta data value as plain text, for the PDF's bookmarks
/// and document info
fn plain_text(chars: &[InChar], lang: Lang) -> String {
    let mut out = String::new();
    // double quotes become typographic ones: straight ones (a heading
    // keeps them as written) opening and closing in turn
    let (open, close) = lang.quotes();
    let mut open_quote = true;
    let mut depth = 0;
    for c in chars {
        let c = match c {
            InChar::Char(c) if *c == NOKERN || *c == SHY => continue,
            InChar::Char('"') => {
                open_quote = !open_quote;
                out.push_str(&(if open_quote { close } else { open }).replace('\u{a0}', " "));
                continue;
            }
            InChar::Exact(q @ ('\u{201C}' | '\u{201D}')) => {
                let opens = *q == '\u{201C}';
                depth = if opens { depth + 1 } else { usize::max(depth, 1) - 1 };
                let (open, close) = lang.quotes_at(depth - usize::from(opens));
                out.push_str(&(if opens { open } else { close }).replace('\u{a0}', " "));
                continue;
            }
            InChar::Exact(q @ ('\u{2018}' | '\u{2019}')) => lang.single_quote(*q == '\u{2018}'),
            InChar::Char(c) | InChar::Exact(c) | InChar::OldStyle(c) => *c,
            InChar::Glyph(n) => {
                let mut base = n.split('.').next().unwrap_or("").chars();
                let (Some(c), None) = (base.next(), base.next()) else { continue };
                c
            }
        };
        match c {
            '\u{a0}' | '\u{202f}' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.trim().to_string()
}

/// a picture as it is written
pub(crate) struct Picture<'a> {
    caption: &'a Tree,
    pub path: &'a Tree,
    pub size: &'a Tree,
    name: Option<&'a str>,
    /// the link it is all of
    link: Option<&'a Tree>,
}

/// is it a picture and nothing else?
fn picture(t: &Tree) -> Option<Picture<'_>> {
    match t {
        Tree::Image(caption, path, size) => Some(Picture { caption, path, size, name: None, link: None }),
        Tree::Figure(f) if matches!(f.caption, Tree::Empty()) => picture(&f.body).map(|p| Picture { name: Some(&f.name), ..p }),
        Tree::HyperRef(b, _) | Tree::DocRef(_, b) => picture(b).map(|p| Picture { link: Some(t), ..p }),
        Tree::Source(b, _) => picture(b),
        _ => None,
    }
}

/// the pictures `parts` begins with that stand on one line, with nothing
/// but spaces between them, and how many of the parts that is
pub(crate) fn side_by_side<'a>(parts: &[&'a Tree]) -> (Vec<Picture<'a>>, usize) {
    let mut out = Vec::new();
    let mut taken = 1;
    if parts.first().is_none_or(|p| picture(p).is_none()) {
        return (out, taken);
    }
    for (i, p) in parts.iter().enumerate() {
        match p {
            Tree::Empty() => {}
            Tree::Literal(s) if s.chars().all(|c| c == ' ' || c == '\t') => {}
            // (one with text beside it is alone)
            p => match picture(p).filter(|p| out.is_empty() || !spec(p.size).place.beside()) {
                Some(p) => {
                    if spec(p.size).place.beside() {
                        return (vec![p], 1);
                    }
                    out.push(p);
                    taken = i + 1;
                }
                None => break,
            },
        }
    }
    (out, taken)
}

/// does it begin with something that has a blank line above it?
fn begins_apart(t: &Tree) -> bool {
    match t {
        Tree::Cat(..) => t.cat_parts().into_iter().find(|p| !matches!(p, Tree::Empty() | Tree::LineBreak())).is_some_and(begins_apart),
        Tree::Source(b, _) => begins_apart(b),
        Tree::Table(_) | Tree::CodeBlock(..) | Tree::Diagram(_) | Tree::Image(..) | Tree::Figure(_) => true,
        _ => false,
    }
}

/// the keys (in lower case) and values of a document's meta data
#[must_use]
pub fn meta_data(t: &Tree) -> Vec<(String, String)> {
    let mut out = Vec::new();
    match t {
        Tree::Document(b) | Tree::MetaDataBlock(b) => return meta_data(b),
        Tree::Cat(..) => t.cat_parts().into_iter().for_each(|p| out.extend(if matches!(p, Tree::MetaDataBlock(_)) { meta_data(p) } else { Vec::new() })),
        _ => {}
    }
    if out.is_empty() {
        collect_meta(t, &mut out);
    }
    out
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
    footnotes: Vec<Tagged>,
    /// right margin notes of the current paragraph
    notes: Vec<Tagged>,
    /// left ones that came after its first word
    left_notes: Vec<Tagged>,
    structure: Structure,
    /// the element of the next paragraph, if it is no `P` of its own
    para_tag: Option<usize>,
    /// a left margin note eats the VSpace the parser puts after headings
    /// a right margin note was just closed: a source line break right
    /// after it ends the paragraph and leaves a blank line
    after_note: bool,
    /// inside so many quotations
    quoted: usize,
    /// the next paragraph continues one split by such a blank line
    no_indent: bool,
    /// the previous node was a paragraph break
    at_para_break: bool,
    /// an empty source line followed the paragraph break: a blank line,
    /// and a drop cap after it is an ordinary letter
    blank_line: bool,
    /// force the first-line indent of the current paragraph
    force_indent: bool,
    warnings: Vec<String>,
    /// color of the text being collected (inside a link)
    color: Option<Rgb>,
    /// the link around the text being collected
    link: Option<Rc<Link>>,
    /// named places before the next letter
    places: Vec<String>,
    /// the meta data block's keys and values
    meta: Vec<(String, String)>,
    /// the paragraph being collected is a list item
    item: Option<ListItem>,
    /// the list item whose further paragraphs these are
    in_item: Option<ListItem>,
    /// the lists the current item is in
    lists: Vec<OpenList>,
    /// how many quotations the text is in
    quote: i32,
    /// the bars of the alerts it is in, and how many there were so far
    bars: Vec<Bar>,
    alerts: usize,
    strike: bool,
    /// the next paragraph goes on after a line break
    joined: bool,
    /// collects a run of items for something else (a note, a heading)
    run: bool,
    /// the line break right after a code block belongs to it
    eat_linebreak: bool,
    /// a list or code block just ended: an empty source line after it is
    /// a blank line
    after_block: bool,
    /// text right after a list or code block goes on with the paragraph,
    /// so it gets no first-line indent
    cont_text: bool,
    /// how many columns the text is in, and how wide they are
    columns: i32,
    measure: i32,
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
            left_notes: Vec::new(),
            structure: Structure::default(),
            para_tag: None,
            after_note: false,
            quoted: 0,
            no_indent: false,
            at_para_break: false,
            blank_line: false,
            force_indent: false,
            warnings: Vec::new(),
            color: None,
            link: None,
            places: Vec::new(),
            meta: Vec::new(),
            item: None,
            in_item: None,
            lists: Vec::new(),
            quote: 0,
            bars: Vec::new(),
            alerts: 0,
            strike: false,
            joined: false,
            run: false,
            eat_linebreak: false,
            after_block: false,
            cont_text: false,
            columns: 1,
            measure: r.style.line_length(),
        }
    }

    /// what follows is set in `n` columns
    fn set_columns(&mut self, n: i32) {
        self.end_para();
        if self.columns > 1 {
            match self.blocks.iter().rposition(|b| !matches!(b, Block::Space | Block::Blank)) {
                // nothing was in them
                Some(i) if matches!(self.blocks[i], Block::Columns(_)) => {
                    self.blocks.remove(i);
                }
                _ => self.blocks.push(Block::ColumnsEnd),
            }
        }
        if n > 1 {
            self.blocks.push(Block::Columns(n));
        }
        self.columns = n;
        self.measure = self.r.style.column_width(n);
    }

    /// `//columns N`
    fn columns_command(&mut self, line: &str, arg: Option<&str>, was_para_break: bool) {
        let Some(n) = arg.map_or(Some(2), |a| a.parse::<i32>().ok()).filter(|n| (1..=6).contains(n)) else {
            self.warnings.push(format!("'//{line}': 1 to 6 columns are possible, left out"));
            return;
        };
        if n != self.columns {
            self.set_columns(1);
            if n > 1 {
                if was_para_break {
                    self.blocks.push(Block::Blank);
                }
                self.set_columns(n);
                let s = &self.r.style;
                if !s.ragged && self.measure < 14 * s.size {
                    self.warnings.push(format!("'//{line}': columns this narrow get wide gaps between words (text-align: left has none)"));
                }
            }
        }
        self.after_command();
    }

    /// set `t` as a separate run of items (footnotes, margin notes)
    fn sub_items(&mut self, t: &Tree, face: Face, size: i32, prefix: Vec<Item>, hyph_min: (usize, usize)) -> Vec<Item> {
        let mut sub = Collector::new(self.r);
        sub.run = true;
        let mut pb = self.r.para_builder();
        pb.hyph_min = hyph_min;
        pb.push_items(prefix);
        sub.cur = Some(pb);
        sub.walk(t, face, size);
        let (items, w) = sub.cur.take().map(|b| b.finish()).unwrap_or_default();
        self.warnings.extend(w);
        self.warnings.extend(sub.warnings);
        self.places.append(&mut sub.places);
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

    /// a `//` line: `//pagebreak`, `//space N` (lines of space, negative
    /// ones up) and `//keep N` (a new page unless N lines fit). Their old
    /// names (`.NEWPAGE`, `.SP`, `.ne`) are read too.
    fn command(&mut self, line: &str, was_para_break: bool) {
        let mut words = line.split_whitespace();
        let name = words.next().unwrap_or("");
        let arg = words.next();
        if name == "columns" {
            return self.columns_command(line, arg, was_para_break);
        }
        let l = self.r.style.leading;
        // `v` is a line; a number without unit too
        let lines = |a: &str| match a.strip_suffix('v').unwrap_or(a).parse::<f64>() {
            Ok(n) => Some(n),
            Err(_) => preamble::length(a, 'v', self.r.style.size).map(|u| f64::from(u) / f64::from(l)),
        };
        let block = match name {
            "pagebreak" | ".NEWPAGE" | ".bp" => Block::NewPage,
            "space" | ".SP" | ".sp" | ".ALD" | ".SPACE" => {
                let Some(n) = arg.map_or(Some(1.0), lines) else {
                    self.warnings.push(format!("'//{line}': length not understood, left out"));
                    return;
                };
                let whole = n.round() as i32;
                if (n * f64::from(l)).round() as i32 != whole * l {
                    self.warnings.push(format!("'//{line}': mato keeps the line grid, {whole} line(s)"));
                }
                Block::Skip(whole)
            }
            "keep" | ".ne" | ".NEED" => Block::Need(arg.and_then(lines).map_or(1, |n| n.ceil() as i32)),
            _ => {
                // (one mato does not know is reported by `lint`)
                if crate::lint::COMMANDS.contains(&name) {
                    self.warnings.push(format!("'//{line}' not understood, left out"));
                }
                // a command between two paragraphs is a blank line
                if was_para_break {
                    self.end_para();
                    self.blocks.push(Block::Blank);
                }
                return;
            }
        };
        self.end_para();
        // like a code block: an empty paragraph before it is a blank line;
        // it stays after a `//keep` (on the new page), not after a page break
        let blank = was_para_break && !matches!(block, Block::NewPage);
        let after = matches!(block, Block::Need(_));
        if blank && !after {
            self.blocks.push(Block::Blank);
        }
        self.blocks.push(block);
        if blank && after {
            self.blocks.push(Block::Blank);
        }
        self.after_command();
    }

    fn after_command(&mut self) {
        self.after_heading = false;
        self.eat_linebreak = true;
                self.item = self.in_item.clone();
        self.after_block = true;
        self.cont_text = true;
    }

    /// a Pikchr drawing in mato's units at scale `k`: its shapes as
    /// they are, its labels set in the document's fonts, at Pikchr's
    /// label size (half a point per SVG unit), their middle (between
    /// baseline and cap height) where Pikchr puts it
    fn drawn(&mut self, d: &crate::diagram::Drawing, k: f64) -> Drawn {
        use crate::diagram::{Anchor, Seg as From};
        let f = k * f64::from(PT) / 2.0;
        let u = |v: f64| (v * f).round() as i32;
        // black is the text's color
        let text = self.r.style.text_color;
        let ink = |c: (u8, u8, u8)| text.filter(|_| c == (0, 0, 0)).unwrap_or_else(|| rgb16(c));
        let shapes = d
            .shapes
            .iter()
            .map(|sh| Shape {
                fill: sh.fill.map(ink),
                stroke: sh.stroke.as_ref().map(|st| Stroke {
                    color: ink(st.color),
                    width: u(st.width),
                    dash: st.dash.map(|(on, off)| (u(on), u(off))),
                    round: st.round,
                }),
                path: sh
                    .segs
                    .iter()
                    .map(|seg| match *seg {
                        From::M(x, y) => Seg::M(u(x), u(y)),
                        From::L(x, y) => Seg::L(u(x), u(y)),
                        From::C(x1, y1, x2, y2, x, y) => Seg::C([x1, y1, x2, y2, x, y].map(u)),
                        From::Z => Seg::Z,
                    })
                    .collect(),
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
            let Some(mut line) = self.r.plain_line(&chars, st) else { continue };
            line.spaces.push((line.glyphs.len(), 1));
            let font = self.r.fonts.get(st.font);
            let cap = font.text_glyph('H').map_or(650, |i| i32::from(font.glyphs[i].height));
            let x = match l.anchor {
                Anchor::Start => u(l.x),
                Anchor::Middle => u(l.x) - line.width / 2,
                Anchor::End => u(l.x) - line.width,
            };
            let y = u(l.y) + font::scale(cap, size) / 2;
            let color = l.color.filter(|c| *c != (0, 0, 0)).map(rgb16).or(text);
            let rotate = l.rotate.map(|(deg, cx, cy)| (-deg, u(cx), u(cy)));
            labels.push(DrawnLabel { x, y, line, color, rotate });
        }
        Drawn { shapes, labels }
    }

    /// an image node: the size in points (without one the picture's own),
    /// the file as the image converter left it (SVG is PDF by now)
    fn image(&mut self, path: &Tree, size_spec: &Tree) -> Image {
        let text = |t: &Tree| {
            let mut v = Vec::new();
            plain(t, &mut v, &mut None);
            v.iter().map(|c| if let InChar::Char(ch) = c { *ch } else { ' ' }).collect::<String>().trim().to_string()
        };
        let Spec { place, w, h } = spec(size_spec);
        let of = f64::from(self.measure) / 100.0;
        let pts = |v: Option<Side>| v.map(|v| match v {
            Side::Points(n) => (n * f64::from(PT)).round() as i32,
            Side::Percent(n) => (n * of).round() as i32,
        });
        let file = text(path);
        // in points, a photo at 144 dpi; the SVG a PDF was made of knows
        // better than the PDF, which another program may have made
        let size = || {
            if file.ends_with(crate::raster::SUFFIX) {
                return crate::pdf::picture_size(&file).map(|(w, h)| (w / 2.0, h / 2.0));
            }
            let svg = std::path::Path::new(&file).with_extension("svg");
            crate::diagram::svg_size(&svg).or_else(|| crate::pdf::picture_size(&file))
        };
        // without a size of its own as the style wants it, in the picture's
        // proportions
        let fit = || {
            let st = &self.r.style;
            let width = f64::from(st.image_width?.min(self.measure));
            let (pw, ph) = size()?;
            let k = (width / pw).min(st.image_height.map_or(f64::MAX, |m| f64::from(m) / ph));
            Some(((pw * k).round() as i32, (ph * k).round() as i32))
        };
        // as large as it is, or as wide as the line
        let own = || {
            let st = &self.r.style;
            let (pw, ph) = size()?;
            let width = f64::from(self.measure).min(pw * f64::from(PT));
            let high = f64::from(st.leading * st.lines_per_page()) * if place == Place::Page { 0.95 } else { 0.6 };
            let k = (width / pw).min(high / ph);
            Some(((pw * k).round() as i32, (ph * k).round() as i32))
        };
        // height by width
        let ratio = || size().map_or(1.0, |(pw, ph)| ph / pw);
        let scaled = |v: i32, k: f64| (f64::from(v) * k).round() as i32;
        let (shrinks, (w, h)) = match (pts(w), pts(h)) {
            (Some(w), Some(h)) => (false, (w, h)),
            (Some(w), None) => (false, (w, scaled(w, ratio()))),
            (None, Some(h)) => (false, (scaled(h, 1.0 / ratio()), h)),
            (None, None) => fit().or_else(own).map_or((false, (100 * PT, 100 * PT)), |size| (true, size)),
        };
        let path = if !std::path::Path::new(&file).exists() {
            // (`lint` says so, with its line)
            None
        } else if !file.to_lowercase().ends_with(".pdf") {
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
        let mut img = Image { shrinks, path, w, h, label: Vec::new(), name: None, tag: 0, row: Vec::new(), place, link: None, table: None };
        // the text beside it needs room, too
        if place.beside() && shrinks && img.w > self.measure * 2 / 5 {
            img.scale(self.measure * 2 / 5);
        }
        img
    }

    /// a picture or several side by side, between paragraphs
    fn pictures(&mut self, pictures: &[Picture], was_para_break: bool) {
        let (cont, text_above) = (self.cont_text, self.cur.as_ref().is_some_and(|b| !b.is_empty()));
        self.end_para();
        // like a code block
        if was_para_break {
            self.blocks.push(Block::Blank);
        }
        if let [p] = pictures {
            let mut img = self.image(p.path, p.size);
            // (`lint` knows where it is written, but only a width that is written)
            if spec(p.size).w.is_none() {
                self.too_wide(&img);
            }
            let label = self.label(p.caption, if img.place.beside() { img.w.min(self.measure) } else { self.measure });
            self.caption(&mut img, label, p.caption);
            self.link_picture(&mut img, p);
            let beside = img.place.beside();
            self.blocks.push(Block::Image(img));
            if beside {
                // the text goes on as if it was not there
                self.eat_linebreak = true;
                self.item = self.in_item.clone();
                self.after_block = true;
                self.cont_text = cont || text_above;
                return;
            }
        } else {
            self.row(pictures);
        }
        self.after_heading = false;
        self.eat_linebreak = true;
        self.item = self.in_item.clone();
        self.after_block = true;
        self.cont_text = true;
    }

    /// pictures side by side: as high as each other and together at most as
    /// wide as the line, unless they have sizes of their own; in several rows
    /// where they would be too small
    fn row(&mut self, pictures: &[Picture]) {
        let mut all: Vec<Image> = pictures.iter().map(|p| self.image(p.path, p.size)).collect();
        let sized = |i: usize| {
            let s = spec(pictures[i].size);
            s.w.is_some() || s.h.is_some()
        };
        let place = all.iter().map(|p| p.place).find(|p| *p != Place::Flow).unwrap_or_default();
        let any_sized = (0..all.len()).any(sized);
        let measure = self.measure;
        let gaps = |n: usize| ROW_GAP * (n as i32 - 1);
        // each as high as the highest, as its size is, or as the picture is
        let high = all.iter().enumerate().filter(|(i, _)| !any_sized || sized(*i)).map(|(_, p)| p.h).max().unwrap_or(1).max(1);
        for (i, p) in all.iter_mut().enumerate().filter(|(i, _)| !any_sized || !sized(*i)) {
            debug_assert!(!sized(i));
            p.w = (i64::from(p.w) * i64::from(high) / i64::from(p.h.max(1))).clamp(1, i64::from(i32::MAX / 64)) as i32;
            p.h = high;
        }
        // how many in each row
        let mut rows: Vec<usize> = vec![0];
        let mut wide = 0i64;
        for p in &all {
            let n = rows[rows.len() - 1];
            let with = wide + i64::from(p.w);
            let fits = if any_sized {
                with <= i64::from(measure)
            } else {
                // (no lower than an eighth of the line's width)
                i64::from(measure - gaps(n + 1)) * i64::from(high) >= with * i64::from(high.min(measure / 8))
            };
            if n == 0 || fits {
                *rows.last_mut().expect("a row") += 1;
                wide = with;
            } else {
                rows.push(1);
                wide = p.w.into();
            }
        }
        if !any_sized {
            // none alone in the last
            let (n, k) = (all.len(), rows.len());
            rows = (0..k).map(|i| n / k + usize::from(i < n % k)).collect();
        }
        let mut left = all.into_iter().zip(pictures);
        for n in rows {
            let mut row = Image { shrinks: false, path: None, w: 0, h: 0, label: Vec::new(), name: None, tag: 0, row: Vec::new(), place, link: None, table: None };
            let mut members: Vec<(Image, &Picture)> = left.by_ref().take(n).collect();
            let wide: i64 = members.iter().map(|(p, _)| i64::from(p.w)).sum();
            let room = i64::from((measure - gaps(n)).max(measure / 2));
            let gap = if n > 1 { (measure - room as i32) / (n as i32 - 1) } else { 0 };
            for (p, of) in &mut members {
                if wide > room {
                    p.scale((i64::from(p.w) * room / wide).max(1) as i32);
                }
                let label = self.label(of.caption, p.w);
                self.caption(p, label, of.caption);
                p.name = of.name.map(str::to_string);
                self.link_picture(p, of);
            }
            for (p, _) in members {
                let x = if row.row.is_empty() { 0 } else { row.w + gap };
                (row.w, row.h) = (x + p.w, row.h.max(p.h));
                row.row.push((x, p));
            }
            self.too_wide(&row);
            self.blocks.push(Block::Image(row));
        }
    }

    /// a picture that is a link, `[![caption](picture.png)](address)`, or a part
    /// of one
    fn link_picture(&mut self, img: &mut Image, of: &Picture) {
        img.link = of.link.and_then(link_of).map(|(_, l)| Rc::new(l)).or_else(|| self.link.clone());
        if let (Some(link), 0) = (&img.link, img.tag) {
            // no ornament: it says where it leads
            img.tag = self.structure.add("Figure");
            let (Link::Url(says) | Link::Anchor(says)) = &**link;
            self.structure.elements[img.tag].alt = Some(says.clone());
        }
    }

    /// says so when there is no room for text beside a picture that wants it
    fn too_wide(&mut self, img: &Image) {
        if img.place.beside() && !self.r.style.room_beside(self.measure, img.w) {
            let what = if img.row.is_empty() { "a picture is" } else { "pictures on one line are" };
            self.warnings.push(format!("{what} too wide for text beside, and set as without left or right"));
        }
    }

    /// a caption: one line, or several where it is longer than `ll`
    fn label(&self, caption: &Tree, ll: i32) -> Vec<Line> {
        let mut chars = Vec::new();
        plain(caption, &mut chars, &mut None);
        if chars.iter().all(|c| matches!(c, InChar::Char(c) if c.is_whitespace())) {
            return Vec::new();
        }
        let st = self.style(Face::I, self.r.style.label_size());
        match self.r.plain_line(&chars, st) {
            Some(l) if l.width > ll => {
                let mut b = self.r.para_builder();
                for c in chars {
                    match c {
                        InChar::Char(c) if breaks_line(c) => b.push_space(st),
                        c => b.push_char(c, st),
                    }
                }
                Breaker::default().break_ragged(&b.finish().0, ll * 9 / 10)
            }
            l => l.into_iter().collect(),
        }
    }

    /// a picture's caption, which is also the picture in words. One
    /// without is taken for an ornament, unless it is a diagram.
    fn caption(&mut self, img: &mut Image, lines: Vec<Line>, caption: &Tree) {
        if lines.is_empty() {
            return;
        }
        if img.tag == 0 {
            img.tag = self.structure.add("Figure");
        }
        let mut chars = Vec::new();
        plain(caption, &mut chars, &mut None);
        let text = plain_text(&chars, self.r.style.quotes).trim().to_string();
        let e = &mut self.structure.elements[img.tag];
        // (a diagram's is what it says)
        e.alt = Some(e.alt.take().map_or(text.clone(), |says| format!("{text}: {says}")));
        img.label = tagged(lines, self.structure.caption(img.tag));
    }

    /// a picture, a table or a diagram with its name and caption
    fn figure(&mut self, f: &crate::syntax::Figure, face: Face, size: i32) {
        self.walk(&f.body, face, size);
        let lines = self.label(&f.caption, self.measure);
        let its_name = Some(f.name.clone()).filter(|n| !n.is_empty());
        match self.blocks.pop() {
            Some(Block::Image(mut img)) => {
                self.caption(&mut img, lines, &f.caption);
                img.name = its_name;
                if !matches!(f.body, Tree::Image(..)) && !f.place.beside() {
                    img.place = f.place;
                }
                self.blocks.push(Block::Image(img));
            }
            Some(Block::Table { tag, align, rows, spans, inset, .. }) => {
                let caption = if lines.is_empty() { lines } else { tagged(lines, self.structure.caption(tag)) };
                self.blocks.push(Block::Table { tag, align, rows, spans, caption, name: its_name, inset, place: f.place });
            }
            // a diagram shown as code
            other => {
                self.blocks.extend(other);
                self.walk(&f.caption, face, size);
                self.end_para();
            }
        }
    }

    #[inline(never)]
    fn formula(&mut self, m: &crate::syntax::Math, face: Face, size: i32) {
        let st = self.style(face, size);
        let node = &m.node;
        let tex = m.tex.split_whitespace().collect::<Vec<_>>().join(" ");
        let font = crate::fallback::math(self.r.style.math_font.as_deref());
        let Some(mut set) = font.and_then(|f| math::Setter::new(&self.r.fonts, &f, st, [Face::I, Face::B, Face::Code].map(|f| self.style(f, size)))) else {
            let none = "no font for formulas found, so they stand as they are written: `mato fonts install` gets one".to_string();
            if !self.warnings.contains(&none) {
                self.warnings.push(none);
            }
            let st = self.style(Face::Code, size);
            for (i, w) in tex.split(' ').enumerate() {
                if i > 0 {
                    self.builder().push_space(st);
                }
                w.chars().for_each(|c| self.builder().push_char(InChar::Char(c), st));
            }
            return;
        };
        if !m.display || self.run {
            let pieces = set.pieces(node);
            self.warnings.append(&mut set.warnings);
            self.builder().push_formula(pieces, st, &tex);
            return;
        }
        self.end_para();
        let st_number = self.style(Face::R, size);
        let mut numbers: Vec<(Option<usize>, Line)> = Vec::new();
        for l in &m.labels {
            numbers.extend(self.r.plain_line(&l.shown().chars().map(InChar::Char).collect::<Vec<_>>(), st_number).map(|n| (l.row, n)));
        }
        let inset = self.in_item.as_ref().map_or(0, |i| i.text_x) + self.quote_inset();
        // no wider than the line
        let room = self.measure - inset - numbers.iter().map(|(_, n)| n.width + size).max().unwrap_or(0);
        set.room = room;
        let mut whole = set.whole(node, true);
        let wide = whole.w;
        if wide > room {
            // a little smaller, or on several lines
            let lines = if room * 100 < wide * 92 { set.lines(node, room) } else { None };
            if let Some(lines) = lines {
                whole = lines;
            } else {
                set.shrink((i64::from(room.max(1)) * 100 / i64::from(whole.w)).clamp(50, 100) as i32);
                whole = set.whole(node, true);
                if room * 4 < wide * 3 {
                    self.warnings.push(format!("a formula is wider than the text and becomes small: {}…", tex.chars().take(40).collect::<String>()));
                }
            }
        }
        self.warnings.append(&mut set.warnings);
        let tag = self.structure.add("Formula");
        self.structure.elements[tag].alt = Some(tex.clone());
        let whole = Rc::new(whole);
        let mut g = self.r.fonts.indexed(st, 0).with_text(&tex);
        g.w = whole.w;
        g.rare_mut().math = Some(whole.clone());
        let line = Line { x0: 0, width: g.w, glyphs: vec![(0, g)], marks: Vec::new(), actual: None, spaces: Vec::new(), tag, dbg: None, expand: 0 };
        // (a row's number stands on its baseline)
        let down = |row: Option<usize>| row.and_then(|r| whole.rows.get(r)).copied().unwrap_or(0);
        let numbers = numbers.into_iter().map(|(row, n)| (down(row), Line { tag, ..n })).collect();
        let names = m.labels.iter().filter(|l| !l.name.is_empty()).map(|l| (l.row.filter(|r| *r > 0).map_or(i32::MIN, |r| down(Some(r))), l.name.clone())).collect();
        self.blocks.push(Block::Formula { line, set: whole, numbers, names, inset });
        self.after_heading = false;
        self.after_block = false;
        self.eat_linebreak = true;
        self.item = self.in_item.clone();
        self.cont_text = true;
    }

    fn builder(&mut self) -> &mut ParaBuilder<'a> {
        let r = self.r;
        let color = self.color;
        let link = self.link.clone();
        let strike = self.strike;
        let b = self.cur.get_or_insert_with(|| r.para_builder());
        b.color = color;
        b.link = link;
        b.strike = strike;
        b.next_places.append(&mut self.places);
        b
    }

    /// how far quotations move their text to the right
    fn quote_inset(&self) -> i32 {
        (self.quote * QUOTE_SHIFT).min(self.measure / 3)
    }

    fn end_para(&mut self) {
        if let Some(mut b) = self.cur.take() {
            if b.is_empty() {
                self.places.append(&mut b.next_places);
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
                && self.blocks.iter().any(|b| matches!(b, Block::Para { .. } | Block::Code { .. } | Block::Table { .. }));
            let notes = std::mem::take(&mut self.notes);
            let joined = std::mem::take(&mut self.joined);
            self.blocks.extend(self.left_notes.drain(..).map(Block::LeftNote));
            // what goes on after a line break is the same paragraph
            let above = self.blocks.iter().rev().find_map(|b| if let Block::Para { tag, .. } = b { Some(*tag) } else { None });
            let tag = above.filter(|_| joined).or(self.para_tag).unwrap_or_else(|| self.structure.add("P"));
            self.structure.place_notes();
            self.blocks.push(Block::Para { tag, items, indent, dropcap, notes, item, quote: self.quote, joined, bars: self.bars.clone() });
            self.after_heading = false;
        }
    }

    /// a block of its own like a list: `was_para_break` as in `walk`
    fn before_block(&mut self, was_para_break: bool) {
        let text_above = self.cur.as_ref().is_some_and(|b| !b.is_empty());
        self.end_para();
        if was_para_break || text_above {
            self.blocks.push(Block::Blank);
        }
    }

    fn after_block(&mut self) {
        self.end_para();
        self.after_heading = false;
        self.eat_linebreak = false;
        self.after_block = true;
        self.cont_text = true;
    }

    /// a table's cells, their notes numbered with the document's
    fn table(&mut self, t: &Table, size: i32) {
        let mut rows = Vec::new();
        let tag = self.structure.add("Table");
        for (i, row) in t.rows.iter().enumerate() {
            let face = if i == 0 { Face::B } else { Face::R };
            let line = self.structure.add_to(tag, "TR");
            rows.push(
                row.iter()
                    .enumerate()
                    .map(|(c, cell)| {
                        // (where another cell is)
                        let Some((high, wide)) = t.span(i, c) else { return Tagged::default() };
                        let mut sub = Collector::new(self.r);
                        sub.run = true;
                        let tag = self.structure.add_to(line, if i == 0 { "TH" } else { "TD" });
                        let mut about = String::from(if i == 0 { " /Scope /Column" } else { "" });
                        for (name, n) in [("ColSpan", wide), ("RowSpan", high)] {
                            if n > 1 {
                                about.push_str(&format!(" /{name} {n}"));
                            }
                        }
                        if !about.is_empty() {
                            self.structure.elements[tag].attributes = format!("/O /Table{about}").into();
                        }
                        sub.footnotes = std::mem::take(&mut self.footnotes);
                        sub.structure = std::mem::take(&mut self.structure);
                        sub.cur = Some(self.r.para_builder());
                        sub.walk(cell, face, size);
                        let (items, w) = sub.cur.take().map(|b| b.finish()).unwrap_or_default();
                        self.warnings.extend(w);
                        self.warnings.extend(sub.warnings);
                        self.footnotes = sub.footnotes;
                        self.structure = sub.structure;
                        Tagged { items, tag }
                    })
                    .collect(),
            );
        }
        self.structure.place_notes();
        self.blocks.push(Block::Table { tag, align: t.align.clone(), rows, spans: t.spans.clone(), caption: Vec::new(), name: None, inset: self.quote_inset(), place: Place::Flow });
    }

    fn open_list(&mut self, b: &Tree, number: Option<u32>, size: i32) {
        let outer = self.lists.last().map_or(0, |l| l.text_x);
        let st = self.style(Face::R, size);
        let space = self.r.fonts.space_width(st);
        let line = number.map(|n| {
            let items = b.cat_parts().iter().filter(|t| matches!(t, Tree::ListItem(..))).count() as u32;
            let last = n.saturating_add(items.saturating_sub(1));
            // (the figures are all as wide as each other)
            (n, self.number(last, st).map_or(0, |l| l.width))
        });
        let width = match line {
            Some((_, w)) => w,
            None => self.r.fonts.glyph(st, &InChar::Exact('\u{2022}')).map_or(0, |g| g.w),
        };
        self.lists.push(OpenList { text_x: outer + LIST_SHIFT + width + space, number: line });
    }

    fn number(&self, n: u32, st: Style) -> Option<Line> {
        self.r.plain_line(&format!("{n}.").chars().map(InChar::Char).collect::<Vec<_>>(), st)
    }

    fn text(&mut self, s: &str, face: Face, size: i32) {
        if !s.is_empty() {
            self.after_note = false;
        }
        if !s.trim().is_empty() {
            self.after_block = false;
        }
        let st = self.style(face, size);
        let mut chars = literal_chars(&tie_spaces(s));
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
                InChar::Char(ch) if breaks_line(ch) => self.builder().push_space(st),
                c => self.builder().push_char(c, st),
            }
        }
    }

    fn walk(&mut self, t: &Tree, face: Face, size: i32) {
        if let Tree::Figure(f) = t {
            return self.figure(f, face, size);
        }
        // (nothing to see, so nothing around it changes)
        if let Tree::Place(name) = t {
            if !self.cur.as_mut().is_some_and(|b| b.place(name)) {
                self.places.push(name.clone());
            }
            return;
        }
        if !matches!(t, Tree::Cat(..) | Tree::LineBreak() | Tree::Empty() | Tree::RightSidenote(_) | Tree::Literal(_)) {
            self.after_note = false;
        }
        if !matches!(t, Tree::Cat(..) | Tree::Empty() | Tree::LineBreak() | Tree::Literal(_) | Tree::List(..) | Tree::OrderedList(..) | Tree::ListItem(..) | Tree::CodeBlock(..)) {
            // only an empty line right after a list or code block is a blank line
            self.after_block = false;
            self.eat_linebreak = false;
        }
        let was_para_break = self.at_para_break;
        if !matches!(t, Tree::Cat(..) | Tree::Empty()) {
            self.at_para_break = matches!(t, Tree::Paragraph());
        }
        match t {
            Tree::Document(b) => self.walk(b, face, size),
            Tree::Cat(..) => {
                let parts = t.cat_parts();
                let mut i = 0;
                while i < parts.len() {
                    let row = side_by_side(&parts[i..]);
                    if row.0.len() > 1 {
                        let was_para_break = std::mem::take(&mut self.at_para_break);
                        self.after_note = false;
                        self.pictures(&row.0, was_para_break);
                    } else {
                        self.walk(parts[i], face, size);
                    }
                    i += row.1;
                }
            }
            Tree::Paragraph() if !self.lists.is_empty() => {
                // between the items of a list, or the paragraphs of one
                self.end_para();
                self.blocks.push(Block::Blank);
                self.at_para_break = false;
                self.item = self.in_item.clone();
            }
            Tree::Paragraph() => {
                self.end_para();
                self.after_block = false;
                self.cont_text = false;
            }
            Tree::Literal(s) => self.text(s, face, size),
            Tree::EscapeLit(s) if s == "`" => {
                let st = self.style(face, size);
                self.builder().push_char(InChar::Exact('`'), st);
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
            Tree::InlineCode(b) => match escapes::code(b) {
                Some(s) => self.text(&s, Face::Code, size),
                None => self.walk(b, Face::Code, size),
            },
            Tree::Math(m) => self.formula(m, face, size),
            Tree::EmDash => {
                let st = self.style(face, size);
                self.builder().push_char(InChar::Exact('\u{2014}'), st);
            }
            Tree::PassThrough(line) => self.command(line, was_para_break),
            Tree::EnDash => {
                let st = self.style(face, size);
                self.builder().push_char(InChar::Exact('\u{2013}'), st);
            }
            Tree::SingleQuote(opens) => {
                let st = self.style(face, size);
                let mark = self.r.style.quotes.single_quote(*opens);
                self.builder().push_char(InChar::Exact(mark), st);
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
                    // an ordinary letter, perhaps from another font
                    None => {
                        let st = self.style(face, size);
                        self.builder().push_char(InChar::Char(*c), st);
                    }
                }
            }
            Tree::Heading(b, level, _name) => {
                self.end_para();
                let _name = &*_name;
                let h = &self.r.style.headings[(*level as usize).min(2)];
                let (hface, hsize, caps, tracking) = (h.face, size + h.size, h.caps, h.tracking);
                let mut set = |b: &Tree, size: i32| {
                    let mut sub = Collector::new(self.r);
                    sub.caps = caps;
                    sub.run = true;
                    sub.fam_base = self.r.heading_fam[(*level as usize).min(2)];
                    let mut pb = ParaBuilder::new(&self.r.fonts, None);
                    pb.tracking = tracking;
                    // letter spaced words need a wider space between them
                    if tracking != 0 {
                        pb.word_space = 24;
                    }
                    sub.cur = Some(pb);
                    sub.walk(b, hface, size);
                    let items = sub.cur.take().map(|b| b.finish().0).unwrap_or_default();
                    self.warnings.extend(sub.warnings);
                    self.places.append(&mut sub.places);
                    items
                };
                let items = set(b, hsize);
                let (number, label) = match b.cat_parts()[0] {
                    Tree::HeadingNumber(n, l) => (format!("{n} "), if l.is_empty() { Vec::new() } else { set(&crate::syntax::lit(l), hsize * 4 / 5) }),
                    _ => Default::default(),
                };
                let mut chars = Vec::new();
                plain(b, &mut chars, &mut None);
                let across = Some(self.columns).filter(|n| h.spans && *n > 1);
                if across.is_some() {
                    self.set_columns(1);
                }
                let tag = self.structure.add(structure::heading(*level));
                self.structure.place_notes();
                self.blocks.push(Block::Heading { tag, level: *level, label, items, title: number + &plain_text(&chars, self.r.style.quotes), name: _name.clone() });
                if let Some(n) = across {
                    self.set_columns(n);
                }
                self.after_heading = true;
            }
            Tree::VSpace() => {
                self.end_para();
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
                m.push(Item::Tie(750));
                let items = self.sub_items(b, Face::R, fsz, m, (2, 2));
                let tag = self.structure.note();
                self.footnotes.push(Tagged { items, tag });
            }
            Tree::LeftSidenote(b) if self.run => {
                self.warnings.push("a left margin note within a note, a heading or a table: left out".into());
                let _ = b;
            }
            Tree::LeftSidenote(b) => {
                let items = self.sub_items(b, Face::Gothic, size + self.r.style.note_size, Vec::new(), (3, 3));
                let note = Tagged { items, tag: self.structure.note() };
                if self.cur.as_ref().is_some_and(|b| !b.is_empty()) {
                    self.left_notes.push(note);
                } else {
                    self.blocks.push(Block::LeftNote(note));
                }
            }
            Tree::RightSidenote(b) => {
                // two points smaller than a left note; no break within
                // the first or the last three letters of a word
                let items = self.sub_items(b, Face::Gothic, size + self.r.style.note_size - 2 * PT, Vec::new(), (3, 3));
                let tag = self.structure.note();
                self.notes.push(Tagged { items, tag });
                // the note separates the words around it
                let st = self.style(face, size);
                self.builder().push_space(st);
                self.after_note = true;
            }
            Tree::Quote(b) => {
                // not kerned with their neighbours
                let (open, close) = self.r.style.quotes.quotes_at(self.quoted);
                // (a French one with its space)
                let push = |b: &mut ParaBuilder, s: &str, st| s.chars().for_each(|c| b.push_char(if c == '\u{a0}' { InChar::Char(c) } else { InChar::Exact(c) }, st));
                let st = self.style(face, size);
                let b2 = self.builder();
                b2.push_char(InChar::Char(NOKERN), st);
                push(b2, open, st);
                b2.push_char(InChar::Char(NOKERN), st);
                self.quoted += 1;
                self.walk(b, face, size);
                self.quoted -= 1;
                let b2 = self.builder();
                b2.push_char(InChar::Char(NOKERN), st);
                push(b2, close, st);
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
                // an empty paragraph followed by another block is a blank
                // line
                if was_para_break {
                    self.blocks.push(Block::Blank);
                }
                let mut src = String::new();
                code_text(body, &mut src);
                let st = self.style(Face::Code, size);
                let lines = src.strip_suffix('\n').unwrap_or(&src).split('\n').collect::<Vec<_>>();
                let inset = self.in_item.as_ref().map_or(0, |i| i.text_x) + self.quote_inset();
                let s = &self.r.style;
                // (in a field there is as much room on the right as on the
                // left)
                let room = self.measure - inset - if s.code_background.is_some() { s.leading } else { s.para_indent };
                let mut warnings = Vec::new();
                let mut info = String::new();
                code_text(kind, &mut info);
                // the numbers of the lines take their room from it
                let numbers: Vec<Option<Line>> = highlight::numbers(&info).map_or_else(Vec::new, |n| {
                    let color = s.code_colors[highlight::Kind::Comment as usize];
                    let digits = |i: usize| (n + i).to_string().chars().map(InChar::Char).collect::<Vec<_>>();
                    (0..lines.len()).map(|i| self.r.plain_line(&digits(i), st)).map(|l| l.map(|mut l| {
                        l.glyphs.iter_mut().for_each(|(_, g)| g.color = color);
                        l
                    })).collect()
                });
                let gutter = numbers.iter().flatten().map(|l| l.width).max().map_or(0, |w| w + st.size);
                let room = room - gutter;
                let mut of_lines = Vec::new();
                let mut colors = highlight::marks(highlight::language(&info), &src).into_iter().map(|(r, k)| (r, s.code_colors[k as usize])).peekable();
                let stand_out = highlight::lines(&info);
                let (mut set, mut marked) = (Vec::new(), Vec::new());
                let whole = self.structure.add("P");
                let mut at = 0;
                for (i, l) in lines.into_iter().enumerate() {
                    let mut of = Vec::new();
                    if colors.peek().is_some() {
                        for (n, _) in l.char_indices() {
                            while colors.next_if(|(r, _)| r.end <= at + n).is_some() {}
                            of.push(colors.peek().filter(|(r, _)| r.start <= at + n).and_then(|(_, c)| *c));
                        }
                    }
                    at += l.len() + 1;
                    let tag = if l.trim().is_empty() { 0 } else { self.structure.add_to(whole, "Code") };
                    set.extend(tagged(self.r.code_lines(l, &of, st, room, &mut warnings), tag));
                    if gutter > 0 {
                        of_lines.push(numbers.get(i).cloned().flatten());
                        of_lines.resize(set.len(), None);
                    }
                    marked.resize(set.len(), stand_out.iter().any(|r| r.contains(&(i + 1))));
                }
                let lines = set;
                self.warnings.extend(warnings);
                self.blocks.push(Block::Code { lines, marked, inset, numbers: (of_lines, gutter), bars: self.bars.clone() });
                self.after_heading = false;
                self.eat_linebreak = true;
                self.item = self.in_item.clone();
                self.after_block = true;
                self.cont_text = true;
            }
            // a Pikchr diagram: a PDF image at Pikchr's scale, no wider
            // than the line
            Tree::Diagram(svg) => {
                self.end_para();
                if was_para_break {
                    self.blocks.push(Block::Blank);
                }
                let (w, h) = crate::diagram::size_pt(svg);
                let ll = f64::from(self.measure) / f64::from(PT);
                let mut k = if w > ll { ll / w } else { 1.0 };
                let st = &self.r.style;
                if let Some(width) = st.image_width {
                    // up to that width, its labels no larger than the text
                    let pt = |v: i32| f64::from(v) / f64::from(PT);
                    k = (pt(width).min(ll) / w).min(2.0 * pt(st.size) / crate::diagram::LABEL_SIZE);
                    if let Some(max) = st.image_height {
                        k = k.min(pt(max) / h);
                    }
                }
                let (w, h) = ((w * k * f64::from(PT)).round() as i32, (h * k * f64::from(PT)).round() as i32);
                let path = match crate::diagram::drawing(svg) {
                    Ok(d) => Some(Pic::Drawing(std::rc::Rc::new(self.drawn(&d, k)))),
                    Err(e) => {
                        self.warnings.push(format!("diagram: {e}, space left empty"));
                        None
                    }
                };
                let tag = self.structure.add("Figure");
                let says = path.iter().flat_map(|p| if let Pic::Drawing(d) = p { d.labels.iter() } else { [].iter() });
                let says: Vec<String> = says.map(|l| self.r.line_text(&l.line)).collect();
                self.structure.elements[tag].alt = Some(if says.is_empty() { "Diagram".to_string() } else { says.join(", ") });
                self.blocks.push(Block::Image(Image { shrinks: false, path, w, h, label: Vec::new(), name: None, tag, row: Vec::new(), place: Place::Flow, link: None, table: None }));
                self.after_heading = false;
                self.eat_linebreak = true;
                self.item = self.in_item.clone();
                self.after_block = true;
                self.cont_text = true;
            }
            Tree::Image(caption, path, size_spec) => self.pictures(&[Picture { caption, path, size: size_spec, name: None, link: None }], was_para_break),
            Tree::List(b, _) | Tree::OrderedList(b, ..) => {
                self.end_para();
                let outermost = self.lists.is_empty();
                if outermost && was_para_break {
                    self.blocks.push(Block::Blank);
                }
                let number = if let Tree::OrderedList(_, _, n) = t { Some(*n) } else { None };
                self.open_list(b, number, size);
                let list = self.structure.open_list();
                self.structure.elements[list].attributes = if number.is_some() { "/O /List /ListNumbering /Decimal" } else { "/O /List /ListNumbering /Disc" }.into();
                self.walk(b, face, size);
                self.end_para();
                self.structure.close();
                self.lists.pop();
                if outermost {
                    self.after_block();
                } else {
                    self.item = self.in_item.clone();
                }
            }
            Tree::BlockQuote(alert, b) => {
                self.before_block(was_para_break);
                self.structure.open(if alert.is_some() { "Div" } else { "BlockQuote" });
                self.cont_text = true;
                self.at_para_break = false;
                if let Some(a) = alert {
                    let color = self.r.style.alert_colors[*a as usize];
                    let x = self.in_item.as_ref().map_or(0, |i| i.text_x) + self.quote_inset();
                    self.alerts += 1;
                    self.bars.push(Bar { id: self.alerts, x, color });
                    self.quote += 1;
                    self.item = self.in_item.clone();
                    let outer = self.color.replace(color);
                    self.walk(&Tree::Literal(a.title(self.r.style.quotes).into()), Face::B, size);
                    self.end_para();
                    self.color = outer;
                    self.cont_text = true;
                    self.at_para_break = false;
                    if begins_apart(b) {
                        self.blocks.push(Block::Blank);
                    }
                } else {
                    self.quote += 1;
                }
                self.item = self.in_item.clone();
                self.walk(b, face, size);
                self.end_para();
                self.structure.close();
                if alert.is_some() {
                    if !matches!(self.blocks.last(), Some(Block::Para { .. } | Block::Code { .. })) {
                        self.blocks.push(Block::Bars(self.bars.clone()));
                    }
                    self.bars.pop();
                }
                self.quote -= 1;
                self.after_block();
            }
            Tree::Table(tab) => {
                self.before_block(was_para_break);
                self.table(tab, size);
                self.after_block();
            }
            Tree::Rule => {
                self.before_block(was_para_break);
                self.blocks.push(Block::Rule);
                self.after_block();
            }
            Tree::HardBreak => {
                // a note or a cell has no lines of its own to end
                if self.run || self.dropcap.is_some() {
                    let st = self.style(face, size);
                    self.builder().push_space(st);
                } else if self.cur.as_ref().is_some_and(|b| !b.is_empty()) {
                    let item = self.item.clone().map(|i| ListItem { bullet: Bullet::None, first_x: None, name: None, ..i });
                    self.end_para();
                    self.item = item;
                    self.joined = true;
                    self.cont_text = true;
                }
            }
            Tree::Strike(b) => {
                let outer = std::mem::replace(&mut self.strike, true);
                self.walk(b, face, size);
                self.strike = outer;
                if let Some(b) = self.cur.as_mut() {
                    b.strike = outer;
                }
            }
            Tree::Checkbox(done) => {
                if let Some(i) = self.item.as_mut() {
                    let tag = if let Bullet::Line(l) = &i.bullet { l.tag } else { 0 };
                    if tag > 0 {
                        self.structure.elements[tag].actual = Some(if *done { "\u{2611}" } else { "\u{2610}" }.to_string());
                    }
                    i.bullet = Bullet::Box(*done, tag);
                }
            }
            Tree::Source(b, _) | Tree::Cite(b, _) | Tree::IndexMark(b, _) => self.walk(b, face, size),
            Tree::Index(entries) => {
                self.end_para();
                if was_para_break {
                    self.blocks.push(Block::Blank);
                }
                let own = self.columns == 1 && self.r.style.index_columns > 1;
                if own {
                    self.set_columns(self.r.style.index_columns);
                }
                self.structure.open("Index");
                self.structure.open("L");
                for e in entries {
                    if e.new_letter {
                        self.blocks.push(Block::Blank);
                    }
                    let first = i32::from(e.level) * LIST_SHIFT;
                    let item = self.structure.add("LI");
                    self.para_tag = Some(self.structure.add_to(item, "LBody"));
                    self.item = Some(ListItem { text_x: first + 2 * LIST_SHIFT, bullet_x: 0, bullet: Bullet::None, first_x: Some(first), name: None, page: None, chapter: false });
                    self.walk(&e.text, face, size);
                    for (pages, anchor) in self.r.page_list(&e.places) {
                        self.text(", ", face, size);
                        // (in the text's color, as in a table of contents)
                        let outer = self.link.replace(Rc::new(Link::Anchor(anchor)));
                        let st = self.style(face, size);
                        for c in pages.chars() {
                            self.builder().push_char(InChar::Char(c), st);
                        }
                        self.link = outer;
                    }
                    self.end_para();
                    self.item = None;
                }
                self.para_tag = None;
                self.structure.close();
                self.structure.close();
                if own {
                    self.set_columns(1);
                }
                self.after_block();
            }
            // (a chapter's is not in the line)
            Tree::HeadingNumber(n, label) => {
                if label.is_empty() {
                    self.text(&format!("{n}\u{a0}\u{a0}"), face, size);
                }
            }
            Tree::PageNumber(name) => {
                let n = self.r.page_number(name);
                self.text(&n, face, size);
            }
            Tree::Toc(entries) => {
                self.end_para();
                if was_para_break {
                    self.blocks.push(Block::Blank);
                }
                // with numbers each level has a column for them, and the
                // chapters stand out
                let numbered = entries.iter().any(|e| !e.number.is_empty());
                // (a list of figures has no level 0, see `page_refs`)
                let face_of = |level: u8| if numbered && level == 0 { Face::B } else { face };
                let numbers: Vec<Option<Line>> = entries
                    .iter()
                    .map(|e| self.r.plain_line(&e.number.chars().map(InChar::Char).collect::<Vec<_>>(), self.style(face_of(e.level), size)).filter(|_| !e.number.is_empty()))
                    .collect();
                let mut starts = vec![0; entries.iter().map(|e| usize::from(e.level) + 2).max().unwrap_or(1)];
                for l in 1..starts.len() {
                    let width = entries.iter().zip(&numbers).filter(|(e, _)| usize::from(e.level) + 1 == l).filter_map(|(_, n)| n.as_ref()).map(|n| n.width).max();
                    starts[l] = starts[l - 1] + if numbered { width.map_or(0, |w| w + size) } else { LIST_SHIFT };
                }
                self.structure.open("TOC");
                for (i, (e, own)) in entries.iter().zip(numbers).enumerate() {
                    let item = self.structure.add("TOCI");
                    let tag = self.structure.add_to(item, "Reference");
                    self.para_tag = Some(tag);
                    let chapter = numbered && e.level == 0;
                    let face = face_of(e.level);
                    if chapter && i > 0 {
                        self.blocks.push(Block::Space);
                    }
                    let link = Rc::new(Link::Anchor(e.anchor.clone()));
                    let linked = |mut l: Line| {
                        l.glyphs.iter_mut().for_each(|(_, g)| g.link = Some(link.clone()));
                        l.tag = tag;
                        l
                    };
                    let number = self.r.page_number(&e.anchor).chars().map(InChar::Char).collect::<Vec<_>>();
                    let page = self.r.plain_line(&number, self.style(face, size)).map(linked);
                    let left = starts[usize::from(e.level)];
                    let text_x = if own.is_some() { starts[usize::from(e.level) + 1] } else { left };
                    let bullet = own.map_or(Bullet::None, |mut l| {
                        l.spaces.push((l.glyphs.len(), 1));
                        Bullet::Line(linked(l))
                    });
                    self.item = Some(ListItem { text_x, bullet_x: left, bullet, first_x: None, name: None, page, chapter });
                    // (in the text's color: a page of links is no text)
                    let outer = self.link.replace(link.clone());
                    self.walk(&e.text, face, size);
                    self.end_para();
                    self.item = None;
                    self.link = outer;
                }
                self.para_tag = None;
                self.structure.close();
                self.after_block();
            }
            Tree::Bibliography(works) => {
                self.end_para();
                if was_para_break {
                    self.blocks.push(Block::Blank);
                }
                let st = self.style(Face::R, size);
                let space = self.r.fonts.space_width(st);
                // numbers end where the widest does; without them the
                // lines after the first hang
                let labels: Vec<Option<Line>> = works
                    .iter()
                    .map(|w| w.label.as_ref().and_then(|l| self.r.plain_line(&l.chars().map(InChar::Char).collect::<Vec<_>>(), st)))
                    .collect();
                let width = labels.iter().flatten().map(|l| l.width).max();
                let text_x = width.map_or(size * 3 / 2, |w| w + space);
                self.structure.open("L");
                for (w, mut label) in works.iter().zip(labels) {
                    let item = self.structure.add("LI");
                    if let Some(l) = &mut label {
                        l.tag = self.structure.add_to(item, "Lbl");
                    }
                    self.para_tag = Some(self.structure.add_to(item, "LBody"));
                    let bullet_x = label.as_ref().map_or(0, |l| text_x - space - l.width);
                    let first_x = label.is_none().then_some(0);
                    self.item = Some(ListItem { text_x, bullet_x, bullet: label.map_or(Bullet::None, Bullet::Line), first_x, name: Some(w.anchor.clone()), page: None, chapter: false });
                    self.walk(&w.text, face, size);
                    self.end_para();
                }
                self.para_tag = None;
                self.structure.close();
                self.after_block();
            }
            Tree::ListItem(b, _) => {
                self.end_para();
                let st = self.style(Face::R, size);
                let space = self.r.fonts.space_width(st);
                if self.lists.is_empty() {
                    self.open_list(b, None, size);
                }
                let (text_x, number) = self.lists.last().map_or((0, None), |l| (l.text_x, l.number));
                // the bullet at the list's indent, the text after it and
                // a word space; numbers end where the widest does
                let line = match number {
                    Some((n, _)) => self.number(n, st),
                    None => self.r.fonts.glyph(st, &InChar::Exact('\u{2022}')).map(|g| Line { x0: 0, width: g.w, glyphs: vec![(0, g)], marks: Vec::new(), actual: None, spaces: Vec::new(), tag: 0, dbg: None, expand: 0 }),
                };
                if let Some((n, _)) = self.lists.last_mut().and_then(|l| l.number.as_mut()) {
                    *n = n.saturating_add(1);
                }
                let Some(line) = line else {
                    self.warnings.push("no bullet glyph in the text font".into());
                    return;
                };
                let bullet_x = text_x - space - line.width;
                // (an item is always in a list)
                let alone = !self.structure.is_in("L");
                if alone {
                    self.structure.open("L");
                }
                self.structure.open("LI");
                let line = Line { tag: self.structure.add("Lbl"), ..line };
                self.structure.open("LBody");
                self.item = Some(ListItem { text_x, bullet_x, bullet: Bullet::Line(line), first_x: None, name: None, page: None, chapter: false });
                let around = self.in_item.replace(ListItem { text_x, bullet_x, bullet: Bullet::None, first_x: None, name: None, page: None, chapter: false });
                if matches!(**b, Tree::Empty()) {
                    // the bullet alone
                    self.text("\u{a0}", face, size);
                }
                self.walk(b, face, size);
                if self.cur.is_none() && self.item.as_ref().is_some_and(|i| !matches!(i.bullet, Bullet::None)) {
                    self.builder();
                }
                self.end_para();
                for _ in 0..if alone { 3 } else { 2 } {
                    self.structure.close();
                }
                self.item = None;
                self.in_item = around;
            }
            // title, author, doctype: nothing to set in the diary layout
            Tree::Empty() => {}
            Tree::MetaDataBlock(items) => collect_meta(items, &mut self.meta),
            // the link text in the style's link color
            Tree::HyperRef(_, _) | Tree::DocRef(_, _) => {
                let Some((text, link)) = link_of(t) else { return };
                let outer = self.color.replace(self.r.style.link_color);
                let outer_link = self.link.replace(Rc::new(link));
                self.walk(text, face, size);
                self.color = outer;
                self.link = outer_link.clone();
                if let Some(b) = self.cur.as_mut() {
                    b.color = outer;
                    b.link = outer_link;
                }
            }
            // a color colors what follows, in a margin note to its end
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

/// a link's text and where it leads
fn link_of(t: &Tree) -> Option<(&Tree, Link)> {
    match t {
        Tree::HyperRef(text, url) => {
            let mut u = Vec::new();
            plain(url, &mut u, &mut None);
            let url: String = u.iter().map(|c| if let InChar::Char(ch) = c { *ch } else { ' ' }).collect();
            Some((text, Link::Url(url.trim().to_string())))
        }
        Tree::DocRef(name, text) => Some((text, Link::Anchor(name.clone()))),
        _ => None,
    }
}

/// the source text of a code block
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

/// text set as it is and the element it belongs to: a note, a cell
#[derive(Default)]
struct Tagged {
    items: Vec<Item>,
    tag: usize,
}

/// the lines belong to this element
fn tagged(mut lines: Vec<Line>, tag: usize) -> Vec<Line> {
    lines.iter_mut().for_each(|l| l.tag = tag);
    lines
}

/// something drawn on a page
#[derive(Clone)]
pub enum Mark {
    Line { y: i32, x: i32, line: Line, color: Option<(u16, u16, u16)> },
    /// the same below everything else on the page
    Under { y: i32, x: i32, line: Line, color: Option<(u16, u16, u16)> },
    Rule { y: i32, x: i32, len: i32, thickness: i32 },
    /// a PDF drawn with its top left corner at (x, y)
    /// (`tag`: like `Line::tag`)
    Image { y: i32, x: i32, w: i32, h: i32, path: Pic, tag: usize },
    /// a named destination at y and a bookmark to it
    /// a picture that leads somewhere
    Link { y: i32, x: i32, w: i32, h: i32, link: Rc<Link>, tag: usize },
    Bookmark { y: i32, name: String, title: String, level: u8 },
}

impl Mark {
    fn y(&mut self) -> &mut i32 {
        match self {
            Mark::Line { y, .. } | Mark::Under { y, .. } | Mark::Rule { y, .. } | Mark::Image { y, .. } | Mark::Link { y, .. } | Mark::Bookmark { y, .. } => y,
        }
    }
}

/// a typeset document: every glyph and line in its place, from the top
/// left of the page
pub struct Document {
    pub fonts: Rc<Fonts>,
    pub width: i32,
    pub height: i32,
    pub leading: i32,
    pub link_color: Rgb,
    pub pages: Vec<Page>,
    pub title: Option<String>,
    pub author: Option<String>,
    /// what the lines belong to
    pub elements: Vec<Element>,
    /// `en`, `de`
    pub lang: String,
    /// see `PageStyle::image_dpi`
    pub image_dpi: u32,
}

pub struct Page {
    /// in drawing order
    pub marks: Vec<Mark>,
    /// drawn over all of them: the typography debug view
    pub overlay: Vec<Shape>,
}

/// the elements of the title page's title and author: the first ones
const TITLE_PAGE: [usize; 2] = [1, 2];

/// footnote layout
const FN_GAP: i32 = 3250;
const FN_RULE: i32 = 48 * PT;
/// more lines of footnotes than these do not take their line to the next page
const MOVED_NOTES: usize = 10;

#[derive(Clone)]
struct Pages {
    /// the page as it is for the text: in columns as wide as one of them,
    /// all set where the first stands and then moved
    s: Rc<PageStyle>,
    /// the page as it is
    sheet: Rc<PageStyle>,
    cols: Option<Columns>,
    /// the rule of footnotes that already have their room on this page
    foot: Option<i32>,
    /// these footnotes, from the bottom up, and how high they are: those of
    /// the text above columns, of the columns, of the text below. The page
    /// gets them when it is done, the first at the top.
    feet: Vec<(Vec<Mark>, i32)>,
    /// they stay from the bottom up: a column's text reaches down to them
    feet_stay: bool,
    /// on that page all columns end above there
    reserve: Option<(usize, i32)>,
    /// counts pages and columns
    serial: usize,
    pages: Vec<Vec<Mark>>,
    /// next free grid line on the current page
    n: i32,
    /// first grid line of the current page: the first page starts one
    /// line lower than the following ones
    top_n: i32,
    /// footnote lines collected for the current page
    notes: Vec<Line>,
    /// right margin note lines of the current page (y, x, line); placed
    /// when the page is finished, since lines below the bottom (or the
    /// footnotes) continue at the top of the next page. In columns also
    /// notes in the left margin, which come first here.
    margin: [Vec<(i32, i32, Line)>; 2],
    /// left margin note lines that run past the bottom; they continue on
    /// the next page's grid
    left_carry: Vec<(i32, Line)>,
    /// footnotes that did not fit where their paragraph started
    deferred_notes: Vec<Line>,
    /// images and numbered tables that did not fit: they go to the top of
    /// the next page while the text after them fills this one
    floats: Vec<Float>,
    /// the first grid line below the headings and pictures at the page's top
    head_n: i32,
    /// pictures at the bottom of this page, how many lines they take, and
    /// those for the next ones
    bottoms: Vec<Image>,
    bottom_lines: i32,
    waiting_bottoms: Vec<Image>,
    /// pictures that get a page of their own after this one
    own_pages: Vec<Image>,
    /// pictures that wait for a paragraph to stand beside, and the one that does
    beside: Vec<Image>,
    wrap: Option<Wrap>,
    /// the page or column and the line where the last one of them ended
    cleared: (usize, i32),
}

/// the lines beside a picture
#[derive(Clone, Copy)]
struct Wrap {
    /// on which page or column
    serial: usize,
    /// the first grid line below it
    end: i32,
    /// how much it takes of them, and whether it is on the left
    w: i32,
    left: bool,
}

#[derive(Clone)]
enum Float {
    Image(Image),
    /// a table as it stands at the top of a page, and how many lines it
    /// takes with the blank one below
    Table(Vec<Mark>, i32),
}

/// the columns being filled
#[derive(Clone)]
struct Columns {
    n: i32,
    /// the one that is filled, from 0 on
    i: i32,
    /// their first grid line on this page
    top: i32,
    /// where the marks of this one begin
    start: usize,
    /// the last grid line they may use on a page: they end level there
    limit: Option<(usize, i32)>,
    /// the first grid line below those that are done, and the lines in them
    end: i32,
    used: i32,
    /// the highest rule above footnotes in them, and these
    foot: Option<i32>,
    notes: Vec<Mark>,
    /// for every page: `foot`, and `end`
    pages: Vec<(Option<i32>, i32)>,
}

/// see `Renderer::laid`
struct Laid {
    /// from a quotation
    inset: i32,
    /// a line's width without what is left for a page number
    ll: i32,
    /// how far in the lines are
    shift: i32,
    /// so many of the first ones are so far in
    first: (usize, i32),
    rag: bool,
}

/// from this many blocks on, the breaks of paragraphs are found on several
/// cores, for so many blocks at once
const MANY_BLOCKS: usize = 400;
const BLOCKS_AHEAD: usize = 400;
const CORES: usize = 4;

/// what `Renderer::fill` has to know of the blocks before
#[derive(Clone)]
struct Fill {
    first_block: bool,
    /// pages that are only a heading
    sections: Vec<usize>,
    /// the bookmarks' names, from pdf:bm2 on
    bookmarks: usize,
    prev_rule: bool,
    /// lines of the left notes beside the paragraph to come
    note_lines_above: i32,
    /// the blank line after the date heading's rule only takes effect
    /// before another heading
    rule_space: bool,
    /// the last bars of alerts: whose, on which page or column, and which
    /// of its marks
    bars: Vec<(usize, usize, usize)>,
}

impl Fill {
    /// the bars beside the line on grid line `n`: new ones, or those of the
    /// lines above reach down to it
    fn bars(&mut self, p: &mut Pages, bars: &[Bar], n: i32) {
        self.bars_to(p, bars, n, 0);
    }

    /// `more`: how much further down
    fn bars_to(&mut self, p: &mut Pages, bars: &[Bar], n: i32, more: i32) {
        let (y, size) = (p.s.grid(n), p.s.size);
        let (top, end, left) = (y - size * 4 / 5, y + size / 4 + more, p.s.left);
        let bar = |x: i32, y: i32, h: i32, color: Rgb| {
            let shape = Shape::rect(0, 0, BAR_WIDTH, h, color);
            Mark::Image { y, x, w: BAR_WIDTH, h, path: Pic::Drawing(Rc::new(Drawn { shapes: vec![shape], labels: Vec::new() })), tag: 0 }
        };
        for b in bars {
            let begun = self.bars.iter().find(|(id, serial, _)| *id == b.id && *serial == p.serial).and_then(|(.., at)| p.page().get_mut(*at));
            if let Some(m) = begun {
                let y = *m.y();
                *m = bar(left + b.x, y, end - y, b.color);
            } else {
                let at = p.page().len();
                self.bars.retain(|(id, ..)| *id != b.id);
                self.bars.push((b.id, p.serial, at));
                p.page().push(bar(left + b.x, top, end - top, b.color));
            }
        }
    }
}

impl Pages {
    fn new(s: Rc<PageStyle>) -> Pages {
        Pages {
            s: s.clone(),
            sheet: s,
            cols: None,
            foot: None,
            feet: Vec::new(),
            feet_stay: false,
            reserve: None,
            serial: 0,
            pages: vec![Vec::new()],
            n: 1,
            top_n: 1,
            notes: Vec::new(),
            margin: Default::default(),
            left_carry: Vec::new(),
            deferred_notes: Vec::new(),
            floats: Vec::new(),
            head_n: 1,
            bottoms: Vec::new(),
            bottom_lines: 0,
            waiting_bottoms: Vec::new(),
            own_pages: Vec::new(),
            beside: Vec::new(),
            wrap: None, cleared: (0, 0),
        }
    }

    /// the last grid line for text
    fn lpp(&self) -> i32 {
        let all = self.s.lines_per_page() - self.bottom_lines;
        match self.cols.as_ref().and_then(|c| c.limit) {
            Some((page, n)) if page == self.pages.len() => n.min(all),
            _ => all,
        }
    }

    /// at the top of a page, not just of a column
    fn at_page_top(&self) -> bool {
        self.at_top() && self.cols.as_ref().is_none_or(|c| c.i == 0 && c.top == 0)
    }

    /// a new page, whatever columns are left on this one
    fn page_break(&mut self) {
        self.new_page();
        while self.cols.as_ref().is_some_and(|c| c.i > 0) {
            self.new_page();
        }
    }

    /// the margin the notes of this column go to (0: left)
    fn note_side(&self) -> usize {
        self.cols.as_ref().map_or(1, |c| usize::from(2 * c.i + 1 >= c.n))
    }

    fn note_w(&self) -> i32 {
        self.sheet.note_w(self.note_side() == 0)
    }

    /// the lines of a margin note, from the grid line `n` on or below the
    /// notes above; `y`: where the last one is
    fn margin_note(&mut self, lines: Vec<Line>, y: &mut i32) {
        let (side, s) = (self.note_side(), self.sheet.clone());
        for l in lines {
            *y += s.mn_lead();
            let x = if side == 0 { s.left - s.note_gutter - l.width } else { s.left + s.line_length() + s.note_gutter };
            self.margin[side].push((*y, x, l));
        }
    }

    /// where a margin note starts: level with the line to come, or half a
    /// note line below the notes of a paragraph above that reach this far
    fn note_y(&self) -> i32 {
        let y = self.s.grid(self.n) - self.s.leading;
        self.margin[self.note_side()].last().map_or(y, |(last, ..)| y.max(last + self.s.mn_lead() / 2))
    }

    /// how far this column will be moved
    fn column_x(&self) -> i32 {
        self.cols.as_ref().map_or(0, |c| c.i * (self.s.line_length() + self.sheet.column_gap()))
    }

    /// this column is done: its footnotes and all of it get their place
    fn close_column(&mut self) {
        let rule = Some(self.rule_y(self.notes.len())).filter(|_| !self.notes.is_empty());
        let mut notes = self.note_marks();
        let (n, pitch) = (self.n, self.s.line_length() + self.sheet.column_gap());
        let Some(c) = &mut self.cols else { return };
        c.foot = c.foot.into_iter().chain(rule).min();
        c.end = c.end.max(n);
        c.used += n - c.top;
        let page = self.pages.last_mut().unwrap();
        for m in page[c.start..].iter_mut().chain(&mut notes) {
            match m {
                Mark::Line { x, .. } | Mark::Under { x, .. } | Mark::Rule { x, .. } | Mark::Image { x, .. } | Mark::Link { x, .. } => *x += c.i * pitch,
                Mark::Bookmark { .. } => {}
            }
        }
        c.start = page.len();
        c.notes.append(&mut notes);
    }

    /// the columns are done on this page
    fn close_columns(&mut self) {
        self.close_column();
        let level = self.foot_level();
        let Some(c) = &mut self.cols else { return };
        c.pages.push((c.foot, c.end));
        if let Some(y) = c.foot {
            self.feet.push((std::mem::take(&mut c.notes), level - y));
            self.foot = Some(y);
        }
    }

    /// what the next footnotes stand above
    fn foot_level(&self) -> i32 {
        self.foot.unwrap_or(self.s.notes_end() + 6 * PT)
    }

    /// this page's footnotes, in their order from the top
    fn place_feet(&mut self) {
        let feet = std::mem::take(&mut self.feet);
        let all: i32 = feet.iter().map(|(_, h)| h).sum();
        let mut below = 0;
        for (mut marks, h) in feet {
            // from `below` the bottom to what the later ones leave
            let down = if self.feet_stay { 0 } else { below - (all - below - h) };
            for m in &mut marks {
                if let Mark::Line { y, .. } | Mark::Rule { y, .. } = m {
                    *y += down;
                }
            }
            below += h;
            self.page().append(&mut marks);
        }
        self.feet_stay = false;
        self.foot = None;
    }

    fn page(&mut self) -> &mut Vec<Mark> {
        self.pages.last_mut().unwrap()
    }

    fn at_top(&self) -> bool {
        self.n == self.top_n
    }

    fn notes_bottom(&self) -> i32 {
        self.foot_level() - 6 * PT
    }

    /// y of the highest footnote rule with `extra` more footnote lines
    fn foot_with(&self, extra: usize) -> Option<i32> {
        let own = match self.notes.len() + extra {
            0 => self.foot,
            n => Some(self.rule_y(n)),
        };
        let reserve = self.reserve.filter(|(page, _)| self.cols.is_some() && *page == self.pages.len());
        own.into_iter().chain(reserve.map(|(_, y)| y)).min()
    }

    /// y of the footnote rule when `lines` footnote lines are on the page
    fn rule_y(&self, lines: usize) -> i32 {
        self.notes_bottom() - lines as i32 * self.s.fn_lead() - FN_GAP
    }

    /// does a body line fit on grid line `n`, with `extra` more footnote lines?
    fn fits(&self, n: i32, extra: usize) -> bool {
        // like the page's bottom: the previous line must lie above the
        // footnotes, and clear of their rule
        // (more footnotes must not reach up to a picture beside the text either)
        let low = || self.wrap.filter(|w| extra > 0 && w.serial == self.serial).map_or(n, |w| n.max(w.end - 1));
        n <= self.lpp() && self.foot_with(extra).is_none_or(|y| self.s.grid(low() + self.bottom_lines - 1) + self.s.leading + self.s.fn_lead() - FN_GAP < y)
    }

    /// where the text has to end: the page bottom, or above the footnotes
    /// collected so far (see `fits`)
    fn trap(&self) -> i32 {
        let bottom = self.s.grid(self.lpp() - 1) + 1;
        self.foot_with(0).map_or(bottom, |y| bottom.min(y - (1 + self.bottom_lines) * self.s.leading - self.s.fn_lead() + FN_GAP))
    }

    /// the footnotes collected, with their rule
    fn note_marks(&mut self) -> Vec<Mark> {
        let notes = std::mem::take(&mut self.notes);
        if notes.is_empty() {
            return Vec::new();
        }
        let (x, rule_y) = (self.s.left, self.rule_y(notes.len()));
        let mut marks = vec![Mark::Rule { y: rule_y, x, len: FN_RULE, thickness: 500 }];
        for (i, l) in notes.into_iter().enumerate() {
            let y = rule_y + FN_GAP + (i as i32 + 1) * self.s.fn_lead();
            marks.push(Mark::Line { y, x, line: l, color: None });
        }
        marks
    }

    /// the footnotes collected so far get their room
    fn flush_notes(&mut self) {
        if !self.notes.is_empty() {
            let (level, rule) = (self.foot_level(), self.rule_y(self.notes.len()));
            let marks = self.note_marks();
            self.feet.push((marks, level - rule));
            self.foot = Some(rule);
        }
    }

    /// place this page's margin note lines; returns those that do not fit
    fn flush_margin(&mut self) -> [Vec<(i32, i32, Line)>; 2] {
        // above footnotes a note line needs a full line of room (observed)
        let limit = self.foot_with(0).map_or(self.s.paper_height - self.s.bottom, |y| y - self.s.mn_lead());
        std::mem::take(&mut self.margin).map(|lines| {
            let mut carry = Vec::new();
            for (y, x, l) in lines {
                if y <= limit && carry.is_empty() {
                    self.page().push(Mark::Line { y, x, line: l, color: None });
                } else {
                    carry.push((y, x, l));
                }
            }
            carry
        })
    }

    /// the next page, or the next column of this one
    fn new_page(&mut self) {
        self.serial += 1;
        match self.cols.as_ref().map(|c| c.i + 1 < c.n) {
            Some(true) => self.close_column(),
            Some(false) => self.close_columns(),
            None => {}
        }
        if let Some(c) = self.cols.as_mut().filter(|c| c.i + 1 < c.n) {
            c.i += 1;
            let top = c.top;
            (self.n, self.top_n) = (top, top);
            // (columns that begin below other text can be too low for them)
            if top == 0 {
                self.waiting_notes();
            } else if self.fits(top, self.deferred_notes.len()) {
                self.notes = std::mem::take(&mut self.deferred_notes);
            }
            self.waiting_floats();
            return;
        }
        let carry = self.flush_margin();
        self.flush_notes();
        self.place_bottoms();
        self.place_feet();
        self.pages.push(Vec::new());
        for img in std::mem::take(&mut self.own_pages) {
            self.alone(img);
            self.pages.push(Vec::new());
        }
        self.n = 0;
        self.top_n = 0;
        self.waiting_notes();
        for (i, (x, l)) in std::mem::take(&mut self.left_carry).into_iter().enumerate() {
            let y = self.s.grid(i as i32);
            self.page().push(Mark::Line { y, x, line: l, color: None });
        }
        // continued margin notes start one note line below the top margin
        for (side, carry) in carry.into_iter().enumerate() {
            let mut y = self.s.grid(0) - self.s.leading;
            for (_, x, l) in carry {
                y += self.s.mn_lead();
                self.margin[side].push((y, x, l));
            }
        }
        let start = self.page().len();
        if let Some(c) = &mut self.cols {
            (c.i, c.top, c.start, c.end, c.used, c.foot) = (0, 0, start, 0, 0, None);
        }
        for img in std::mem::take(&mut self.waiting_bottoms) {
            self.at_bottom(img);
        }
        self.waiting_floats();
        self.head_n = self.n;
    }

    /// the footnotes that found no room, at the bottom of a page or column just
    /// begun: as many as leave room for a line of text
    fn waiting_notes(&mut self) {
        let all = self.deferred_notes.len();
        if all == 0 {
            return;
        }
        let mut k = (1..=all).rev().find(|k| self.fits(0, *k)).unwrap_or(1);
        // no line alone on the next one
        if k + 1 == all && k > 2 {
            k -= 1;
        }
        let rest = self.deferred_notes.split_off(k);
        self.notes = std::mem::replace(&mut self.deferred_notes, rest);
    }

    /// a picture for the bottom of the page, of this one if it has room
    fn at_bottom(&mut self, mut img: Image) {
        if self.at_top() {
            let room = (self.lpp() - 3) * self.s.leading;
            if self.bottoms.is_empty() && self.picture_height(&img) > room {
                self.fit_height(&mut img, room);
            }
        }
        let lines = (self.picture_height(&img) + self.s.leading - 1) / self.s.leading + 1;
        if self.waiting_bottoms.is_empty() && self.fits(self.low() + lines - 1, 0) {
            self.bottom_lines += lines;
            self.bottoms.push(img);
        } else {
            self.waiting_bottoms.push(img);
        }
    }

    /// the page is done: those at its bottom, above the footnotes
    fn place_bottoms(&mut self) {
        let s = self.sheet.clone();
        let mut end = self.foot.map_or(s.grid(s.lines_per_page()), |y| y - s.leading * 2 / 5);
        for img in std::mem::take(&mut self.bottoms).into_iter().rev() {
            let y = end - self.picture_height(&img);
            self.picture(&img, s.left + (s.line_length() - img.w) / 2, y, 2 * s.left + s.line_length());
            end = y - s.leading;
        }
        self.bottom_lines = 0;
    }

    /// a picture on the page that was just begun, in its middle
    fn alone(&mut self, mut img: Image) {
        let s = self.sheet.clone();
        let (top, room) = (s.grid(0) - s.size, s.grid(s.lines_per_page() - 1) - s.grid(0) + s.size);
        if self.picture_height(&img) > room {
            self.fit_height(&mut img, room);
        }
        let y = top + (room - self.picture_height(&img)) / 2;
        self.picture(&img, s.left + (s.line_length() - img.w) / 2, y, 2 * s.left + s.line_length());
    }

    /// how high a picture is with its caption
    fn picture_height(&self, img: &Image) -> i32 {
        let lines = img.label_lines();
        img.h + if lines > 0 { LABEL_DROP + (lines - 1) * self.s.label_lead() } else { 0 }
    }

    /// makes it smaller, to be so high with its caption
    fn fit_height(&self, img: &mut Image, room: i32) {
        let high = (room - (self.picture_height(img) - img.h)).max(self.s.leading);
        if high < img.h {
            img.scale((i64::from(img.w) * i64::from(high) / i64::from(img.h)) as i32);
        }
    }

    /// a picture at the top of this page: what is there moves down, but not the
    /// headings that begin it. Gives it back if there is no room.
    fn at_page_head(&mut self, img: Image) -> Option<Image> {
        // a table's first line is no nearer to a heading's rule than below one in the text
        let close = self.s.grid(self.head_n - 1) - self.s.leading / 2;
        let below = close + self.s.leading;
        let gap = i32::from(img.table.is_some() && self.page().iter_mut().any(|m| (close..=below).contains(m.y())));
        let fits = match &img.table {
            Some(t) => self.fits(self.low() + gap + t.lines - 1, 0),
            None => self.image_fits(&img, self.low()),
        };
        if self.cols.is_some() || !self.floats.is_empty() || !fits {
            return Some(img);
        }
        let lines = img.table.as_ref().map_or_else(|| self.image_lines(&img, IMG_SHIM_DEFERRED), |t| gap + t.lines);
        let (from, down) = (self.s.grid(self.head_n - 1) + self.s.leading / 10, lines * self.s.leading);
        for m in self.page() {
            let y = m.y();
            if *y > from {
                *y += down;
            }
        }
        for (y, ..) in self.margin.iter_mut().flatten().filter(|(y, ..)| *y > from) {
            *y += down;
        }
        if let Some(w) = self.wrap.as_mut().filter(|w| w.serial == self.serial) {
            w.end += lines;
        }
        match img.table {
            Some(t) => self.table_marks(t.marks, self.s.grid(self.head_n + gap) - self.s.grid(0)),
            None => {
                self.image(&img, self.head_n, IMG_SHIM_DEFERRED);
            }
        }
        self.head_n += lines;
        self.n += lines;
        None
    }

    /// the first grid line below the text and the picture beside it
    fn low(&self) -> i32 {
        self.wrap.filter(|w| w.serial == self.serial).map_or(self.n, |w| self.n.max(w.end))
    }

    /// the lines from `n` on that are beside a picture there
    fn beside_lines(&self, img: &Image, n: i32) -> i32 {
        let s = &self.s;
        let end = s.grid(n) - s.size * 7 / 10 + self.picture_height(img) + s.size * 3 / 4;
        (n + 1..).find(|n| s.grid(*n) - s.size * 7 / 10 >= end).unwrap_or(n + 1) - n
    }

    /// puts the next picture that waits for text to stand beside where the text
    /// is; `must`: on a page of its own if need be. Is there one now?
    fn place_beside(&mut self, must: bool) -> bool {
        if self.wrap.is_some_and(|w| w.serial == self.serial && w.end > self.n) || self.beside.is_empty() {
            return false;
        }
        let fits = |p: &Pages, img: &Image| {
            let end = p.s.grid(p.n) - p.s.size * 7 / 10 + p.picture_height(img);
            end <= p.s.grid(p.lpp()) && p.fits(p.n + p.beside_lines(img, p.n) - 1, 0)
        };
        if !fits(self, &self.beside[0]) {
            while !fits(self, &self.beside[0]) && (!self.at_top() || !self.bottoms.is_empty() || !self.notes.is_empty()) {
                if !must {
                    return false;
                }
                self.next_page();
            }
            if !fits(self, &self.beside[0]) {
                // too high for any page
                let mut img = self.beside.remove(0);
                self.fit_height(&mut img, (self.trap() - self.s.grid(self.n) - self.s.leading).max(self.s.leading));
                self.beside.insert(0, img);
            }
        }
        let img = self.beside.remove(0);
        let s = self.s.clone();
        let left = img.place == Place::Left;
        let x = if left { s.left } else { s.left + s.line_length() - img.w };
        self.picture(&img, x, s.grid(self.n) - s.size * 7 / 10, 2 * x + img.w);
        self.wrap = Some(Wrap { serial: self.serial, end: self.n + self.beside_lines(&img, self.n), w: img.w + ROW_GAP, left });
        true
    }

    /// what follows is set below the pictures beside the text; `all`: also
    /// those that found no room yet
    fn clear(&mut self, all: bool) {
        if self.wrap.is_none() && self.beside.is_empty() {
            return;
        }
        loop {
            if let Some(w) = self.wrap.take().filter(|w| w.serial == self.serial) {
                self.n = self.n.max(w.end);
                self.cleared = (w.serial, w.end);
            }
            if !self.place_beside(all) {
                break;
            }
        }
    }

    /// a page or column where the next line has room: not one that an image
    /// that waited fills alone
    fn next_page(&mut self) {
        self.new_page();
        while !self.at_top() && !self.fits(self.n, 0) {
            self.new_page();
        }
    }

    /// what did not fit, at the top of a page or column, as much of it as
    /// fits there
    fn waiting_floats(&mut self) {
        let mut waiting = std::mem::take(&mut self.floats).into_iter();
        // (columns that begin below other text can be too low)
        let mut must = self.bottoms.is_empty() && self.notes.is_empty() && self.cols.as_ref().is_none_or(|c| c.top == 0);
        while let Some(f) = waiting.next() {
            let fits = match &f {
                Float::Image(img) => self.image_fits(img, self.n),
                Float::Table(_, lines) => self.fits(self.n + lines - 2, 0),
            };
            if !must && !fits {
                self.floats.push(f);
                break;
            }
            must = false;
            match f {
                Float::Image(img) => self.n = self.image(&img, self.n, IMG_SHIM_DEFERRED),
                Float::Table(marks, lines) => {
                    self.table_marks(marks, self.s.grid(self.n) - self.s.grid(0));
                    self.n += lines;
                }
            }
        }
        self.floats.extend(waiting);
    }

    /// a table that was set at the top of a page, so much lower
    fn table_marks(&mut self, mut marks: Vec<Mark>, down: i32) {
        marks.iter_mut().for_each(|m| *m.y() += down);
        self.page().append(&mut marks);
    }

    /// a picture or a table that says where on the page it goes, or that it
    /// wants one of its own
    fn elsewhere(&mut self, img: Image) {
        match img.place {
            Place::Page if self.page().is_empty() && self.notes.is_empty() && self.deferred_notes.is_empty() && self.bottoms.is_empty() => {
                // (what follows finds this page full)
                self.alone(img);
                self.n = self.s.lines_per_page() + 1;
            }
            Place::Page => self.own_pages.push(img),
            Place::Bottom => self.at_bottom(img),
            _ => {
                let left = self.at_page_head(img);
                self.floats.extend(left.map(|mut img| match img.table.take() {
                    Some(t) => Float::Table(t.marks, t.lines),
                    None => Float::Image(img),
                }));
            }
        }
    }

    /// lines an image takes from its top grid line to the next text line
    fn image_lines(&self, img: &Image, shim: i32) -> i32 {
        let label = img.label_lines() * self.s.label_lead();
        (img.h + shim + label + self.s.leading - 1) / self.s.leading + 1
    }

    /// does an image fit with its top on grid line `n`?
    fn image_fits(&self, img: &Image, n: i32) -> bool {
        img.h <= self.image_room(img, n)
    }

    /// the height an image may have with its top on grid line `n`
    fn image_room(&self, img: &Image, n: i32) -> i32 {
        let label = img.label_lines() * self.s.label_lead();
        // measured: it fits when the text after it, placed as after a
        // deferred float, could still take the page's last line
        let mut limit = self.s.grid(self.lpp());
        if self.foot_with(0).is_some() {
            limit = limit.min(self.trap());
        }
        limit - self.s.grid(n) - IMG_SHIM_DEFERRED - label
    }

    /// draw an image with its top on grid line `n`; returns the grid line
    /// where the text goes on
    fn image(&mut self, img: &Image, n: i32, shim: i32) -> i32 {
        let s = self.s.clone();
        let y = s.grid(n);
        self.picture(img, s.left + (s.line_length() - img.w) / 2, y, 2 * s.left + s.line_length());
        let next = n + self.image_lines(img, shim);
        // the extra line below a float is lost at the bottom of the
        // page: the text still takes the last line (measured)
        if next == s.lines_per_page() + 1 { next - 1 } else { next }
    }

    /// a picture or a row of them; the caption is centered at half of `middle`
    fn picture(&mut self, img: &Image, left: i32, y: i32, middle: i32) {
        if let Some(t) = &img.table {
            let down = y - t.top;
            self.table_marks(t.marks.clone(), down);
            return;
        }
        for (x, i) in &img.row {
            self.draw(i, left + x, y, 2 * (left + x) + i.w);
        }
        self.draw(img, left, y, middle);
    }

    /// a picture and its caption, centered at half of `middle`
    fn draw(&mut self, img: &Image, x: i32, y: i32, middle: i32) {
        let s = self.s.clone();
        if let Some(name) = &img.name {
            self.page().push(Mark::Bookmark { y: y - s.leading / 2, name: name.clone(), title: String::new(), level: 0 });
        }
        if let Some(path) = &img.path {
            self.page().push(Mark::Image { y, x, w: img.w, h: img.h, path: path.clone(), tag: img.tag });
        }
        if let Some(link) = &img.link {
            self.page().push(Mark::Link { y, x, w: img.w, h: img.h, link: link.clone(), tag: img.tag });
        }
        for (i, l) in img.label.iter().enumerate() {
            let x = ((middle - l.width) / 2).max(s.left);
            self.page().push(Mark::Line { y: y + img.h + LABEL_DROP + i as i32 * s.label_lead(), x, line: l.clone(), color: s.color("darkgrey") });
        }
    }

    fn finish(mut self) -> Vec<Vec<Mark>> {
        while !self.deferred_notes.is_empty() || !self.floats.is_empty() || !self.waiting_bottoms.is_empty() {
            self.new_page();
        }
        while self.margin.iter().any(|m| !m.is_empty()) {
            let carry = self.flush_margin();
            if carry.iter().all(Vec::is_empty) {
                break;
            }
            self.margin = carry;
            self.new_page();
        }
        self.flush_notes();
        self.place_bottoms();
        self.place_feet();
        for img in std::mem::take(&mut self.own_pages) {
            if !self.page().is_empty() {
                self.pages.push(Vec::new());
            }
            self.alone(img);
        }
        self.pages
    }
}

impl Renderer {
    /// the size of a drop cap: its cap height reaches from the
    /// baseline of the last dropped line up to the cap height of the
    /// first line (rounded to 0.1pt)
    fn dropcap_size(&self, lines: usize) -> i32 {
        let f = &self.fonts.get(F_R);
        let cap = f.text_glyph('E').map_or(650, |i| i32::from(f.glyphs[i].height));
        let s = &self.style;
        let size = i64::from(s.leading) * (lines as i64 - 1) * 1000 / i64::from(cap) + i64::from(s.size);
        ((size + 50) / 100 * 100) as i32
    }

    fn set_pages(&self, blocks: &[Block], footnotes: &[Tagged]) -> (Vec<Vec<Mark>>, Vec<usize>) {
        let s = Rc::new(self.style.clone());
        let mut p = Pages::new(s);
        let mut st = Fill { first_block: true, sections: Vec::new(), bookmarks: 1, prev_rule: false, note_lines_above: 0, rule_space: false, bars: Vec::new() };
        self.fill(&mut p, &mut st, blocks, 0..blocks.len(), footnotes);
        (p.finish(), st.sections)
    }

    /// the blocks from `from` on in columns; returns where they end
    fn columns(&self, p: &mut Pages, st: &mut Fill, blocks: &[Block], from: usize, n: i32, footnotes: &[Tagged]) -> usize {
        let end = (from..blocks.len()).find(|&i| matches!(blocks[i], Block::ColumnsEnd)).unwrap_or(blocks.len());
        let space = |i: &usize| matches!(blocks[*i], Block::Space | Block::Blank);
        let first = (from..end).find(|i| !space(i)).unwrap_or(end);
        let last = (first..end).rev().find(|i| !space(i)).map_or(first, |i| i + 1);
        // blank lines at their top belong above all of them
        if from < 2 || !space(&(from - 2)) {
            self.fill(p, st, blocks, from..first, footnotes);
        }
        if std::mem::take(&mut st.rule_space) {
            p.n -= 1;
        }
        (st.prev_rule, st.note_lines_above) = (false, 0);
        if std::mem::take(&mut st.first_block) {
            p.n += if matches!(blocks.get(first), Some(Block::Heading { .. })) { 2 } else { 1 };
        }
        // what waits for the next page is as wide as the text above
        while !p.deferred_notes.is_empty() || !p.floats.is_empty() || !p.waiting_bottoms.is_empty() || !p.at_top() && !p.fits(p.n + 1, 0) {
            p.new_page();
        }
        p.flush_notes();
        let sheet = p.sheet.clone();
        let (top_n, begun) = (p.top_n, p.pages.len());
        let mut narrow = (*sheet).clone();
        narrow.right += sheet.line_length() - sheet.column_width(n);
        let narrow = Rc::new(narrow);
        // (the pages that are done need not be copied)
        let mut done: Vec<Vec<Mark>> = p.pages[..begun - 1].iter_mut().map(std::mem::take).collect();
        let notes = self.typo_notes.borrow().len();
        let set = |limit: Option<(usize, i32)>, reserve: Option<i32>, stay: bool| {
            self.typo_notes.borrow_mut().truncate(notes);
            let (mut p, mut st) = (p.clone(), st.clone());
            p.s = narrow.clone();
            // (the first page's top line is no text line)
            let top = if p.at_top() && begun > 1 { 0 } else { p.n };
            p.top_n = top;
            p.cols = Some(Columns { n, i: 0, top, start: p.pages[begun - 1].len(), limit, end: 0, used: 0, foot: None, notes: Vec::new(), pages: Vec::new() });
            p.reserve = reserve.map(|y| (begun, y));
            p.feet_stay |= stay;
            self.fill(&mut p, &mut st, blocks, first..last, footnotes);
            while !p.deferred_notes.is_empty() || !p.floats.is_empty() {
                p.new_page();
            }
            p.close_columns();
            p.reserve = None;
            (p, st)
        };
        // once as they come, then on their last page as low as they can be
        // without another page
        let level = |reserve: Option<i32>, stay: bool| {
            let first = set(None, reserve, stay);
            let pages = first.0.pages.len();
            let Some(c) = &first.0.cols else { return first };
            let (low, high) = (c.top + (c.used + n - 1) / n - 3, first.0.s.lines_per_page());
            let level = (low.max(c.top)..high).map(|l| set(Some((pages, l)), reserve, stay)).find(|(p, _)| p.pages.len() == pages);
            // (again, for the notes on typography)
            level.unwrap_or_else(|| set(None, reserve, stay))
        };
        // the footnotes of the text above go above the columns' own, as wide
        // as all of them, and so do the pictures at the page's bottom: none may
        // reach down beside the notes of another
        let (mut best, mut reserve) = (level(None, false), None);
        for again in 0..5 {
            let Some((Some(y), end)) = best.0.cols.as_ref().and_then(|c| c.pages.first().copied()) else { break };
            let clear = sheet.grid(end - 2 + p.bottom_lines) + sheet.leading + sheet.fn_lead() - FN_GAP < y;
            if p.foot.is_none() && p.bottoms.is_empty() || clear {
                break;
            }
            reserve = Some(reserve.map_or(y, |r: i32| r.min(y)));
            // (it does not settle: they stay where they are)
            best = if again < 4 || !p.bottoms.is_empty() { level(reserve, false) } else { level(None, true) };
        }
        (*p, *st) = best;
        for (page, marks) in p.pages.iter_mut().zip(done.drain(..)) {
            *page = marks;
        }
        if let Some(c) = p.cols.take() {
            p.n = c.end;
        }
        p.s = sheet;
        p.top_n = if p.pages.len() == begun { top_n } else { 0 };
        // a blank line below them, where nothing else leaves one
        if !matches!(blocks.get(end + 1), None | Some(Block::Space | Block::Blank | Block::Heading { .. } | Block::NewPage | Block::Skip(_))) {
            p.n += 1;
        }
        end
    }

    /// the breaks of the paragraph `at`; with them those of the next ones are
    /// found, `ahead`: which blocks they are of
    #[allow(clippy::too_many_arguments)]
    fn next_breaks(&self, s: &PageStyle, breaker: &Breaker, ahead: &mut (std::ops::Range<usize>, Vec<Option<para::Ahead>>), blocks: &[Block], at: usize, ll: i32, cores: usize) -> Option<para::Ahead> {
        if !ahead.0.contains(&at) {
            let to = blocks.len().min(at + BLOCKS_AHEAD);
            let paragraphs = blocks[at..to].iter().map(|b| match b {
                Block::Para { items, indent, dropcap: None, item, quote, .. } => {
                    let l = self.laid(s, ll, item.as_ref(), *indent, None, *quote);
                    Some(para::Paragraph { items, line_length: l.ll, indent: l.shift, first: l.first, trailing: self.trailing(items), rag: l.rag })
                }
                _ => None,
            });
            *ahead = (at..to, breaker.look_ahead(paragraphs, cores));
        }
        ahead.1[at - ahead.0.start].take()
    }

    /// where a paragraph's lines begin and end
    fn laid(&self, s: &PageStyle, full: i32, item: Option<&ListItem>, indent: bool, dropcap: Option<&DropCap>, quote: i32) -> Laid {
        let inset = (quote * QUOTE_SHIFT).min(full / 3);
        let page = item.is_some_and(|i| i.page.is_some());
        let shift = item.map_or(0, |i| i.text_x) + inset;
        let first = match (dropcap, item.and_then(|i| i.first_x)) {
            (Some(dc), _) => (dc.lines, dc.glyph.w + 3 * PT + inset),
            _ if indent => (1, s.para_indent + inset),
            (None, Some(x)) => (1, x + inset),
            (None, None) => (0, shift),
        };
        let rag = s.ragged || page || item.is_some_and(|i| i.first_x.is_some() && i.name.is_none());
        Laid { inset, ll: full - inset - if page { s.size * 5 / 2 } else { 0 }, shift, first, rag }
    }

    /// the width of the space after a paragraph's last word
    fn trailing(&self, items: &[Item]) -> i32 {
        items
            .iter()
            .rev()
            .find_map(|i| if let Item::G(g) = i { Some(self.fonts.space_width(Style { font: g.font, size: g.size })) } else { None })
            .unwrap_or(0)
    }

    /// sets blocks where `p` is
    fn fill(&self, p: &mut Pages, st: &mut Fill, blocks: &[Block], range: std::ops::Range<usize>, footnotes: &[Tagged]) {
        let s = p.s.clone();
        let s = &*s;
        let ll = s.line_length();
        let mut breaker = Breaker::keeping(self.breaks.clone());
        let cores = if range.len() < MANY_BLOCKS { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get().min(CORES)) };
        let mut ahead = (0..0, Vec::new());
        let typo_on = self.typo.is_some();
        let mut note_lines: Vec<Vec<Line>> = vec![Vec::new(); footnotes.len()];
        let end = range.end;
        let mut next = range.start;
        // where the text is right below a blank line
        let mut blank = (0, 0);
        while next < end {
            let bi = next;
            let block = &blocks[bi];
            next += 1;
            // a document that starts with a paragraph, a code block or an
            // image starts a line lower, one with a list does not
            if st.first_block && matches!(block, Block::Para { item: None, .. } | Block::Code { .. } | Block::Rule)
                || st.first_block && matches!(block, Block::Table { place, .. } if !place.elsewhere())
                || st.first_block && matches!(block, Block::Image(i) if matches!(i.place, Place::Flow | Place::Here))
            {
                p.n += 1;
            }
            if st.first_block {
                p.head_n = p.n;
            }
            // only text stands beside a picture
            match block {
                Block::Space | Block::Blank | Block::LeftNote(_) | Block::Skip(_) | Block::Need(_) | Block::Bars(_) => {}
                Block::Para { item, bars, .. } if bars.is_empty() && item.as_ref().is_none_or(|i| i.page.is_none()) => {}
                Block::Image(i) if i.place != Place::Here => {}
                Block::Table { place, .. } if place.elsewhere() => {}
                Block::NewPage | Block::Columns(_) => p.clear(true),
                Block::Heading { level, .. } => {
                    let at = (p.serial, p.n);
                    p.clear(s.headings[(*level as usize).min(2)].new_page);
                    // (a picture is above it now)
                    st.first_block &= at == (p.serial, p.n);
                }
                _ => p.clear(false),
            }
            match block {
                Block::Space => {
                    st.rule_space |= st.prev_rule;
                    if !p.at_top() {
                        p.n += 1;
                        blank = (p.serial, p.n);
                    }
                }
                // (not at the top of a column)
                Block::Blank if p.cols.is_some() && (p.at_top() || !p.fits(p.n, 0)) => {}
                // (nor between a chapter mark and the heading of its page)
                Block::Blank if blocks[..bi].iter().rposition(|b| !matches!(b, Block::Space | Block::Blank)).is_some_and(|m| marks_new_page(s, &blocks[m..])) => {}
                Block::Blank => {
                    st.rule_space |= st.prev_rule;
                    // a list right below a heading starts on the next
                    // line, as text does
                    let heading = blocks[..bi].iter().rev().find(|b| !matches!(b, Block::Space)).and_then(|b| if let Block::Heading { level, .. } = b { Some(*level) } else { None });
                    let below = blocks[bi + 1..].iter().find(|b| !matches!(b, Block::Columns(_)));
                    let list = matches!(below, Some(Block::Para { item: Some(_), .. }));
                    // and on a slide everything does; a table, code, a
                    // picture or a quotation under a blank line has that one
                    // (under a heading's rule a second, or a table's would
                    // meet it)
                    let own = matches!(blocks[..bi].last(), Some(Block::Space))
                        && match below {
                            Some(Block::Para { quote, .. }) => *quote > 0,
                            Some(b) => matches!(b, Block::Table { .. } | Block::Code { .. } | Block::Image(_)),
                            None => false,
                        };
                    if heading.is_some_and(|l| {
                        let hs = &s.headings[(l as usize).min(2)];
                        list || hs.new_page || own && !hs.rule
                    }) {
                        continue;
                    }
                    // the page is full: the blank line goes to the top of
                    // the next one
                    if !p.fits(p.n, 0) {
                        p.next_page();
                    }
                    p.n += 1;
                    blank = (p.serial, p.n);
                }
                Block::Heading { tag, level, label, items, title, name } => {
                    st.rule_space = false;

                    // one blank line before a heading; the document's first
                    // starts on line 3, whatever its level; no blank line
                    // right after the date heading's rule
                    let hs = &s.headings[(*level as usize).min(2)];
                    let heads = st.first_block || hs.new_page || p.n <= p.head_n + 1;
                    let serial = p.serial;
                    if hs.new_page {
                        // (a picture or a table can be at its top)
                        if st.first_block && !p.page().iter().any(|m| matches!(m, Mark::Image { .. })) {
                            // every such page starts on the same line
                            (p.n, p.top_n) = (0, 0);
                        }
                        // images that did not fit get a page of their own
                        while !p.at_page_top() {
                            p.page_break();
                        }
                    }
                    let before = if hs.new_page {
                        hs.space_before.unwrap_or(0)
                    } else if st.first_block {
                        2
                    } else if p.at_top() || st.prev_rule {
                        0
                    } else {
                        hs.space_before.unwrap_or(1)
                    };
                    // a heading too large for the grid takes as many grid
                    // lines per line as its own leading (115%) needs
                    let hsize = s.size + hs.size;
                    let step = ((hsize * 115 / 100 + s.leading - 1) / s.leading).max(1);
                    let mut lines = if label.is_empty() { Vec::new() } else { breaker.break_paragraph(label, ll, 0, (0, 0)) };
                    if let Some(l) = lines.last_mut() {
                        l.spaces.push((l.glyphs.len(), 1));
                    }
                    lines.extend(breaker.break_paragraph(items, ll, 0, (0, 0)));
                    let lines = tagged(lines, *tag);
                    let rule = i32::from(hs.rule);
                    // the heading only stays if 4 more lines fit (2 on a
                    // page as low as a slide)
                    let more = if s.lines_per_page() < 16 { 2 } else { 4 };
                    let need = before + lines.len() as i32 * step + rule + hs.space_after + more;
                    if !p.at_top() && !p.fits(p.n + need - 1, 0) {
                        p.next_page();
                    }
                    // the rest of long footnotes comes before a new slide, or
                    // a new chapter it leaves no room for
                    while hs.new_page && (!p.at_page_top() || !p.notes.is_empty() && (s.lines_per_page() < 16 || !p.fits(p.n + need - 1, 0))) {
                        p.page_break();
                    }
                    if !p.at_top() || st.first_block || hs.new_page {
                        p.n += before;
                    }
                    // the bookmark: a destination at the line above the
                    // heading, levels 2..4 (1 is for the document title)
                    st.bookmarks += 1;
                    let name = if name.is_empty() { format!("pdf:bm{}", st.bookmarks) } else { name.clone() };
                    let y = s.grid(p.n - 1);
                    p.page().push(Mark::Bookmark { y, name, title: title.clone(), level: *level + 2 });
                    let alone = || match blocks[bi + 1..].iter().find(|b| !matches!(b, Block::Space)) {
                        Some(Block::Heading { level, .. }) => s.headings[(*level as usize).min(2)].new_page,
                        Some(b) => matches!(b, Block::NewPage),
                        None => true,
                    };
                    if let Some(look) = s.section_page.as_ref().filter(|_| hs.new_page && alone()) {
                        st.sections.push(p.pages.len() - 1);
                        let marks = self.lone_page(title, None, look, [*tag, 0]);
                        p.page().extend(marks);
                        p.n = p.top_n + 1;
                        st.first_block = false;
                        continue;
                    }
                    for l in lines {
                        let y = s.grid(p.n + step - 1) - s.leading / 10;
                        p.page().push(Mark::Line { y, x: s.left, line: l, color: hs.color });
                        p.n += step;
                    }
                    st.prev_rule = rule == 1;
                    if rule == 1 {
                        let y = s.grid(p.n) + 250;
                        p.page().push(Mark::Rule { y, x: s.left, len: ll, thickness: 500 });
                        p.n += 1;
                    }
                    p.n += hs.space_after;
                    if heads || p.serial != serial {
                        p.head_n = p.n;
                    }
                }
                Block::LeftNote(Tagged { items, tag }) => {
                    st.rule_space = false;
                    // the note spills over: it lands at the top of the next
                    // page, beside the paragraph's first line
                    if !p.fits(p.n, 0) {
                        p.next_page();
                    }
                    // the space between paragraphs comes above the note
                    let above = blocks[..bi].iter().rev().find(|b| !matches!(b, Block::LeftNote(_)));
                    let another = matches!(bi.checked_sub(1).map(|i| &blocks[i]), Some(Block::LeftNote(_)));
                    if !another {
                        st.note_lines_above = 0;
                        if s.para_space > 0 && !p.at_top() && matches!(above, Some(Block::Para { .. })) {
                            p.n += s.para_space;
                        }
                    }
                    if p.cols.is_some() {
                        let lines = tagged(breaker.break_ragged(items, p.note_w()), *tag);
                        let mut y = p.note_y();
                        p.margin_note(lines, &mut y);
                        continue;
                    }
                    let note_n = p.n + st.note_lines_above;
                    for (i, l) in tagged(breaker.break_ragged(items, s.note_w(true)), *tag).into_iter().enumerate() {
                        st.note_lines_above += 1;
                        let n = note_n + i as i32;
                        let x = s.left - s.note_gutter - l.width;
                        if n > p.lpp() {
                            p.left_carry.push((x, l));
                        } else {
                            p.page().push(Mark::Line { y: s.grid(n), x, line: l, color: None });
                        }
                    }
                }
                Block::Bars(bars) => {
                    if !p.at_top() {
                        st.bars_to(p, bars, p.n - 1, p.s.leading / 3);
                    }
                }
                Block::Para { tag, items, indent, dropcap, notes, item, quote, joined, bars } => {
                    // the title of an alert stays with its text, of which up to
                    // three lines may have to stay together, with their notes
                    if bars.last().is_some_and(|b| st.bars.iter().all(|(id, ..)| *id != b.id)) && !p.at_top() {
                        let mut need = 2;
                        let mut notes = 0;
                        if let Some(Block::Para { items, .. }) = blocks.get(bi + 1) {
                            let inset = (quote * QUOTE_SHIFT).min(ll / 3);
                            need = breaker.break_greedy(items, ll - inset).len().clamp(1, 3) as i32 + s.para_space;
                            for m in items.iter().filter_map(|i| if let Item::Mark(m) = i { Some(*m) } else { None }) {
                                notes += breaker.break_greedy(&footnotes[m].items, ll).len();
                            }
                        }
                        if !p.fits(p.n + need, notes.min(MOVED_NOTES)) {
                            p.next_page();
                        }
                    }
                    let full = ll;
                    let lay = self.laid(s, ll, item.as_ref(), *indent, dropcap.as_ref(), *quote);
                    let inset = lay.inset;
                    // a term of an index stays with the first one below it
                    let term = |b: &Block| match b {
                        Block::Para { item: Some(ListItem { first_x: Some(x), name: None, .. }), .. } => Some(*x),
                        _ => None,
                    };
                    if term(block).is_some_and(|x| blocks.get(bi + 1).and_then(term).is_some_and(|below| below > x)) && !p.at_top() && !p.fits(p.n + 1, 0) {
                        p.next_page();
                    }
                    let page = item.as_ref().and_then(|i| i.page.as_ref());
                    // a table of contents' numbers have the right edge for
                    // themselves
                    let ll = lay.ll;
                    if std::mem::take(&mut st.rule_space) {
                        p.n -= 1;
                    }
                    // blank lines between paragraphs, but not
                    // between the items of a list, nor at the top of a page
                    if s.para_space > 0 && !p.at_top() && !joined {
                        // (a picture beside the text or elsewhere on the page is not between them)
                        let gap = |b: &&Block| matches!(b, Block::Space | Block::Blank) || matches!(b, Block::Image(i) if i.place != Place::Flow && i.place != Place::Here) || matches!(b, Block::Table { place, .. } if place.elsewhere());
                        let moved = blocks[..bi].iter().rev().take_while(gap).any(|b| matches!(b, Block::Image(_) | Block::Table { .. }));
                        let above = if moved { blocks[..bi].iter().rev().find(|b| !gap(b)) } else { blocks[..bi].last() };
                        if let Some(Block::Para { item: prev_item, .. }) = above {
                            if !(prev_item.is_some() && item.is_some()) {
                                p.n += s.para_space;
                            }
                        }
                    }
                    // at the top of a later page a drop cap is an ordinary
                    // letter, and the paragraph gets its indent
                    if let Some(dc) = dropcap {
                        if !p.fits(p.n + dc.lines as i32 - 1, 0) {
                            p.next_page();
                        }
                    }
                    let mut own_items;
                    let (items, indent, dropcap) = match dropcap {
                        Some(dc) if p.at_top() && p.pages.len() > 1 && !p.cols.as_ref().is_some_and(|c| c.i == 0 && c.top > 0) && dc.plain.is_some() => {
                            own_items = vec![Item::G(dc.plain.clone().unwrap())];
                            own_items.extend(items.iter().cloned());
                            (&own_items, &true, &None)
                        }
                        _ => (items, indent, dropcap),
                    };
                    // the footnotes first (the order matters for where the
                    // spare space of a line goes, see `Breaker::reverse`)
                    for it in items {
                        if let Item::Mark(m) = it {
                            note_lines[*m] = tagged(breaker.break_greedy(&footnotes[*m].items, full), footnotes[*m].tag);
                        }
                    }
                    let Laid { shift, first, rag, .. } = self.laid(s, full, item.as_ref(), *indent, dropcap.as_ref(), *quote);
                    let dc_lines = dropcap.as_ref().map_or(0, |dc| dc.lines);
                    breaker.trailing = self.trailing(items);
                    // (nor are the entries of an index stretched)
                    if bars.is_empty() && page.is_none() {
                        p.place_beside(false);
                    }
                    breaker.rag = rag;
                    // beside a picture, where that leaves room for text
                    let mut beside = (0, 0, 0);
                    if let Some(w) = p.wrap.filter(|w| w.serial == p.serial && w.end > p.n) {
                        if ll - w.w - shift.max(first.1) >= 8 * s.size {
                            beside = ((w.end - p.n) as usize, w.w, if w.left { w.w } else { 0 });
                        } else {
                            p.clear(false);
                        }
                    }
                    breaker.beside = beside;
                    let found = if cores > 1 { self.next_breaks(s, &breaker, &mut ahead, &blocks[..end], bi, full, cores) } else { None };
                    let mut lines = tagged(breaker.break_ahead(items, ll, shift, first, found), *tag);
                    // (it may go on on the next page, where nothing is beside it)
                    while beside.0 > 0 {
                        let (count, notes) = (lines.len(), |k: usize| lines[..k].iter().flat_map(|l| &l.marks).map(|m| note_lines[*m].len()).sum::<usize>());
                        let columns = p.cols.is_some();
                        let least = if count < (s.orphans + s.widows) as usize { count } else { s.orphans as usize };
                        let last = count.saturating_sub(s.widows as usize);
                        let ends = |i: usize| {
                            !p.fits(p.n + i as i32, notes(i + 1).min(MOVED_NOTES))
                                || !columns && i == 0 && !p.fits(p.n + least as i32 - 1, notes(least).min(MOVED_NOTES))
                                || !columns && i == last && i >= s.orphans as usize && !p.fits(p.n + s.widows - 1 + i as i32, notes(count).min(MOVED_NOTES))
                        };
                        let Some(k) = (0..count.min(beside.0)).find(|i| ends(*i)) else { break };
                        beside.0 = k;
                        breaker.beside = if k > 0 { beside } else { (0, 0, 0) };
                        lines = tagged(breaker.break_paragraph(items, ll, shift, first), *tag);
                    }
                    let aside = if beside.0 > 0 { beside.2 } else { 0 };
                    breaker.beside = (0, 0, 0);
                    // more of it follows after a line break
                    if let (Some(Block::Para { joined: true, .. }), Some(l)) = (blocks.get(bi + 1), lines.last_mut()) {
                        l.spaces.push((l.glyphs.len(), 1));
                    }
                    breaker.rag = false;
                    if typo_on && beside.0 == 0 {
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
                            text.push_str(self.fonts.text_of(g));
                        }
                        l.actual = Some((n, text));
                    }
                    // the footnotes of lines, as far as they matter for
                    // where the page ends: a long one is divided
                    let notes_of = |lines: &[Line]| lines.iter().flat_map(|l| &l.marks).map(|m| note_lines[*m].len()).sum::<usize>().min(MOVED_NOTES);
                    // no line of a paragraph alone at the end of a page or
                    // the top of the next (columns end level instead)
                    let count = lines.len() as i32;
                    let (orphans, widows) = if p.cols.is_some() { (1, 1) } else { (s.orphans, s.widows) };
                    let least = if count < orphans + widows { count } else { orphans };
                    let above = blocks[..bi].iter().rev().find(|b| !matches!(b, Block::Space | Block::Blank));
                    let bound = matches!(above, Some(Block::Heading { .. } | Block::LeftNote(_) | Block::ChapterMark { .. }));
                    if orphans.max(widows) > 1 && !bound && !p.at_top() && !p.fits(p.n + least - 1, notes_of(&lines[..least as usize])) {
                        p.next_page();
                    }
                    // a drop cap needs all its lines on one page
                    if dc_lines > 0 && !p.fits(p.n + dc_lines as i32 - 1, 0) {
                        p.next_page();
                    }
                    // no room beside the picture after all
                    if beside.0 == 0 && p.wrap.is_some_and(|w| w.serial == p.serial && w.end > p.n) {
                        p.clear(false);
                    }
                    if !notes.is_empty() {
                        // margin notes start level with the paragraph's first line
                        if !p.fits(p.n, 0) {
                            p.next_page();
                        }
                        let mut y = p.note_y();
                        for note in notes {
                            let lines = tagged(breaker.break_ragged(&note.items, p.note_w()), note.tag);
                            p.margin_note(lines, &mut y);
                        }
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
                            spaces: Vec::new(),
                            tag: *tag,
                            dbg: None,
                            expand: 0,
                        };
                        p.page().push(Mark::Line { y, x: s.left + inset + aside, line, color: None });
                    }
                    let last = lines.len().saturating_sub(1);
                    // a chapter in the contents stays with its first section
                    if item.as_ref().is_some_and(|i| i.chapter) && !p.at_top() && !p.fits(p.n + 1, 0) {
                        p.next_page();
                    }
                    let ends = count - widows;
                    let tail = if ends >= orphans { notes_of(&lines[ends as usize..]) } else { 0 };
                    let more = self.more_room(&lines);
                    for (i, l) in lines.into_iter().enumerate() {
                        // what is high in the line has a line more above it
                        if more[i] > 0 {
                            if !p.at_top() && !p.fits(p.n + more[i], 0) {
                                p.next_page();
                            }
                            p.n += more[i];
                        }
                        if !p.fits(p.n, 0) || i as i32 == ends && ends >= orphans && widows > 1 && !p.at_top() && !p.fits(p.n + widows - 1, tail) {
                            p.next_page();
                        }
                        // (a line as long as the others goes below the picture)
                        if i >= beside.0 && p.wrap.is_some_and(|w| w.serial == p.serial && w.end > p.n) {
                            p.n = p.low();
                            if !p.fits(p.n, 0) {
                                p.next_page();
                            }
                        }
                        let own: Vec<Line> = l.marks.iter().flat_map(|m| note_lines[*m].iter().cloned()).collect();
                        if !own.is_empty() {
                            self.add_notes(p, own, i as i32 >= orphans);
                        }
                        st.bars(p, bars, p.n);
                        let y = s.grid(p.n);
                        let mut l = l;
                        // a table of contents' page number, which comes after
                        // the text
                        let number = page.filter(|_| i == last).map(|number| {
                            let x = s.left + full - number.width;
                            let from = l.x0 + l.width + s.left;
                            let dots = self.leader(from, x, y, number).filter(|_| item.as_ref().is_some_and(|i| !i.chapter));
                            if dots.is_none() {
                                l.spaces.push((l.glyphs.len(), 1));
                            }
                            dots.into_iter().chain([Mark::Line { y, x, line: number.clone(), color: None }])
                        });
                        if let (0, Some(it)) = (i, item) {
                            if let Some(name) = &it.name {
                                p.page().push(Mark::Bookmark { y: y - s.leading, name: name.clone(), title: String::new(), level: 0 });
                            }
                            let x = s.left + inset + aside + it.bullet_x;
                            match &it.bullet {
                                Bullet::Line(line) => p.page().push(Mark::Line { y, x, line: line.clone(), color: s.marker_color.clone().filter(|_| it.page.is_none()) }),
                                Bullet::Box(done, tag) => {
                                    let side = s.size * 62 / 100;
                                    let right = s.left + inset + aside + it.text_x - s.size / 3;
                                    p.page().push(self.tick_box(right - side, y - side, side, *done, *tag));
                                }
                                Bullet::None => {}
                            }
                        }
                        p.page().push(Mark::Line { y, x: s.left, line: l, color: None });
                        p.page().extend(number.into_iter().flatten());
                        p.n += 1 + if i + 2 == more.len() { more[i + 1] } else { 0 };
                    }
                }
                Block::Code { lines, marked, inset, numbers: (numbers, gutter), bars } => {
                    // its lines run on the grid, with one blank line above
                    // and one below; a block that does not fit goes on
                    // across the page break
                    if std::mem::take(&mut st.rule_space) {
                        p.n -= 1;
                    }
                    let k = lines.len() as i32;
                    let (left, ll) = (s.left + inset, ll - inset);
                    let mut x = left + s.para_indent;
                    // the field behind the lines from the first baseline on
                    let field = |y: i32, k: i32| {
                        let fill = s.code_background?;
                        let shape = Shape::rect(0, 0, ll, k * s.leading + s.leading / 3, fill);
                        let path = Pic::Drawing(Rc::new(Drawn { shapes: vec![shape], labels: Vec::new() }));
                        Some(Mark::Image { y: y - s.leading * 5 / 6, x: left, w: ll, h: k * s.leading, path, tag: 0 })
                    };
                    // ... and the band behind lines that stand out
                    let band = |y: i32, k: i32| {
                        let (x, w) = if s.code_background.is_some() { (left, ll) } else { (left + s.para_indent - s.leading / 2, ll - s.para_indent + s.leading / 2) };
                        let shape = Shape::rect(0, 0, w, k * s.leading, s.code_marked?);
                        let path = Pic::Drawing(Rc::new(Drawn { shapes: vec![shape], labels: Vec::new() }));
                        Some(Mark::Image { y: y - s.leading * 5 / 6, x, w, h: k * s.leading, path, tag: 0 })
                    };
                    if s.code_background.is_some() {
                        x = left + s.leading / 2;
                    }
                    // the number of a line, and the line after it
                    let edge = x + gutter - s.size;
                    x += gutter;
                    let number = |i: usize, y: i32| {
                        let l = numbers.get(i)?.as_ref()?;
                        Some(Mark::Line { y, x: edge - l.width, line: l.clone(), color: s.code_color })
                    };
                    // the block and one more line must end above the
                    // footnotes
                    if !p.at_top() && s.grid(p.n + k) + 1 < p.trap() {
                        for i in [0, k - 1] {
                            st.bars(p, bars, p.n + i);
                        }
                        let first = s.grid(p.n);
                        p.page().extend(field(first, k));
                        let mut from = 0;
                        for run in marked.chunk_by(|a, b| a == b) {
                            if run[0] {
                                let y = s.grid(p.n + from);
                                p.page().extend(band(y, run.len() as i32));
                            }
                            from += run.len() as i32;
                        }
                        for (i, l) in lines.iter().enumerate() {
                            let y = s.grid(p.n + i as i32);
                            p.page().extend(number(i, y));
                            p.page().push(Mark::Line { y, x, line: l.clone(), color: s.code_color });
                        }
                        p.n += k + 1;
                    } else {
                        for (i, (l, stands_out)) in lines.iter().zip(marked).enumerate() {
                            // an empty line at a page break is dropped
                            if l.glyphs.is_empty() && (!p.fits(p.n, 0) || p.at_top()) {
                                if !p.fits(p.n, 0) {
                                    p.next_page();
                                }
                                continue;
                            }
                            if !p.fits(p.n, 0) {
                                p.next_page();
                            }
                            st.bars(p, bars, p.n);
                            let y = s.grid(p.n);
                            p.page().extend(field(y, 1));
                            if *stands_out {
                                p.page().extend(band(y, 1));
                            }
                            p.page().extend(number(i, y));
                            p.page().push(Mark::Line { y, x, line: l.clone(), color: s.code_color });
                            p.n += 1;
                        }
                        if !p.at_top() {
                            p.n += 1;
                        }
                    }
                }
                Block::Formula { line, set, numbers, names, inset } => {
                    // between the lines around it, which stay on the grid
                    let (up, down, gap) = (s.size * 3 / 4, s.size / 4, s.leading * 2 / 5);
                    let place = |p: &Pages| {
                        let top = if p.at_top() { s.grid(p.n) - up } else { s.grid(p.n - 1) + down + gap };
                        let end = top + set.h + set.d + gap + up;
                        let k = ((end - s.grid(p.n)) + s.leading - 1).div_euclid(s.leading).max(1);
                        let spare = s.grid(p.n + k) - end;
                        (if p.at_top() { top } else { top + spare / 2 }, k)
                    };
                    let (mut top, mut k) = place(p);
                    if !p.at_top() && !p.fits(p.n + k - 1, 0) {
                        p.next_page();
                        (top, k) = place(p);
                    }
                    let y = top + set.h;
                    let (left, ll) = (s.left + inset, ll - inset);
                    let mut x = (ll - set.w) / 2;
                    if let Some(w) = numbers.iter().map(|(_, n)| n.width).max() {
                        x = x.min(ll - w - s.size - set.w).max(0);
                    }
                    for (down, name) in names {
                        let y = if *down == i32::MIN { top } else { y + down - s.size };
                        p.page().push(Mark::Bookmark { y: y - s.leading / 2, name: name.clone(), title: String::new(), level: 0 });
                    }
                    p.page().push(Mark::Line { y, x: left + x, line: line.clone(), color: None });
                    for (down, n) in numbers {
                        p.page().push(Mark::Line { y: y + down, x: left + ll - n.width, line: n.clone(), color: None });
                    }
                    p.n += k;
                }
                Block::Rule => {
                    if std::mem::take(&mut st.rule_space) {
                        p.n -= 1;
                    }
                    if !p.fits(p.n, 0) {
                        p.next_page();
                    }
                    let y = s.grid(p.n) - s.size * 3 / 10;
                    let mark = self.bar(s.left + ll / 3, y, ll / 3, PT / 2);
                    p.page().push(mark);
                    p.n += 1;
                }
                Block::Table { align, rows, spans, caption, name, inset, place, .. } => {
                    if std::mem::take(&mut st.rule_space) {
                        p.n -= 1;
                    }
                    let waiting = p.floats.len();
                    if let Some(table) = self.set_table(p, &mut breaker, (align, *inset), (rows, spans), footnotes, (caption, name.as_deref()), (*place, st.first_block)) {
                        next = close_gap(p, blank, blocks, next);
                        p.elsewhere(table);
                        st.first_block &= p.n <= s.lines_per_page();
                        continue;
                    }
                    if p.floats.len() > waiting {
                        next = close_gap(p, blank, blocks, next);
                    }
                }
                Block::Image(img) => {
                    if std::mem::take(&mut st.rule_space) {
                        p.n -= 1;
                    }
                    // one sized by the style is made up to half smaller
                    let room = p.image_room(img, p.low());
                    let mut img = img.clone();
                    if p.cols.is_some() && img.w > ll {
                        img.scale(ll);
                    }
                    if img.shrinks && !img.place.beside() && img.place != Place::Page && img.h > room && img.h <= 2 * room {
                        img.w = (i64::from(img.w) * i64::from(room) / i64::from(img.h)) as i32;
                        img.h = room;
                    }
                    let mut place = img.place;
                    if place.beside() && !s.room_beside(ll, img.w) || p.cols.is_some() && place.elsewhere() {
                        place = Place::Flow;
                    }
                    // none is higher than the page, whatever size it says
                    if !place.beside() {
                        let high = s.grid(p.lpp()) - s.grid(if p.at_top() { p.n } else { 0 });
                        if p.picture_height(&img) > high {
                            p.fit_height(&mut img, high);
                        }
                    }
                    match place {
                        Place::Flow | Place::Here => {}
                        Place::Left | Place::Right => {
                            next = close_gap(p, blank, blocks, next);
                            p.beside.push(img);
                            continue;
                        }
                        _ => {
                            next = close_gap(p, blank, blocks, next);
                            p.elsewhere(img);
                            st.first_block &= p.n <= s.lines_per_page();
                            continue;
                        }
                    }
                    if place == Place::Here && !p.at_top() && !p.image_fits(&img, p.n) {
                        p.next_page();
                    }
                    let img = &img;
                    // a float that does not fit waits for the next page, and
                    // so do those after it; on an empty page it goes in
                    // anyway
                    let waits = p.floats.iter().any(|f| matches!(f, Float::Image(_)));
                    let fits = |p: &Pages| p.at_top() && p.low() == p.n && p.bottoms.is_empty() && p.notes.is_empty() && p.cols.as_ref().is_none_or(|c| c.top == 0) || p.image_fits(img, p.low());
                    let mut goes = !waits && fits(p);
                    if goes && (p.wrap.is_some() || !p.beside.is_empty()) {
                        // below the one beside the text
                        p.clear(false);
                        goes = fits(p);
                    }
                    if goes {
                        p.n = p.image(img, p.n, IMG_SHIM);
                    } else {
                        p.floats.push(Float::Image(img.clone()));
                        next = close_gap(p, blank, blocks, next);
                    }
                }
                Block::Skip(lines) => {
                    // ignored at the top of a page (also after the blank
                    // line of an empty paragraph); space
                    // that runs past the bottom is lost with the page break
                    let fresh = p.pages.len() > 1 && p.n <= p.top_n + 1;
                    if !fresh {
                        p.n = (p.n + lines).max(p.top_n);
                        if p.n > p.lpp() && bi + 1 < end {
                            p.new_page();
                        }
                    }
                }
                Block::NewPage => {
                    // no empty page when the last one was just full
                    if !p.at_page_top() {
                        p.page_break();
                    }
                }
                Block::Columns(n) => {
                    next = self.columns(p, st, blocks, next, *n, footnotes) + 1;
                }
                Block::ColumnsEnd => {}
                Block::Need(lines) => {
                    // the distance from the last baseline to the page's end
                    // or the footnotes must hold the lines
                    let mut trap = s.paper_height - s.bottom;
                    if p.foot_with(0).is_some() {
                        trap = trap.min(p.trap());
                    }
                    if !p.at_top() && s.grid(p.n - 1) + lines * s.leading > trap {
                        p.next_page();
                    }
                }
                Block::ChapterMark { text, color } => {
                    // it goes to the new page with its heading
                    if marks_new_page(s, &blocks[bi..]) {
                        if st.first_block {
                            (p.n, p.top_n) = (0, 0);
                        }
                        while !p.at_page_top() {
                            p.page_break();
                        }
                    }
                    // large in the right margin, plus a 500pt light grey
                    // watermark 15cm further down
                    let col = color.as_deref().and_then(|c| s.color(c));
                    let anchor = s.grid(p.n - 1);
                    let size = s.size + s.note_size + 48 * PT;
                    if let Some(l) = self.plain_line(text, Style { font: F_GOTHIC, size }) {
                        let y = anchor - s.leading + size + 2 * PT;
                        let x = p.sheet.left + p.sheet.line_length() + s.note_gutter - p.column_x();
                        p.page().push(Mark::Line { y, x, line: l, color: col });
                    }
                    if let Some(l) = self.plain_line(text, Style { font: F_R, size: 500 * PT }) {
                        // 15 cm
                        let y = anchor + 15 * 72_000 * 100 / 254;
                        // drawn first, below the text
                        let first = p.cols.as_ref().map_or(0, |c| c.start);
                        p.page().insert(first, Mark::Under { y, x: s.left, line: l, color: s.color("lightgrey") });
                    }
                }
            }
            if !matches!(block, Block::ChapterMark { .. }) {
                st.first_block = false;
            }
            if !matches!(block, Block::Heading { .. }) {
                st.prev_rule = false;
            }
            if p.n > p.lpp() && next < end {
                p.new_page();
            }
        }
        p.clear(true);
    }

    /// the footnotes of the line to come. They stand on its page: it moves
    /// on with them if it may, or what does not fit does.
    fn add_notes(&self, p: &mut Pages, mut notes: Vec<Line>, moves: bool) {
        if !p.deferred_notes.is_empty() {
            p.deferred_notes.append(&mut notes);
            return;
        }
        let fit = |p: &Pages| (0..=notes.len()).rev().find(|k| p.fits(p.n, *k)).unwrap_or(0);
        let mut k = fit(p);
        let divides = |k: usize| k >= 2 && notes.len() - k >= 2;
        if k < notes.len() && !divides(k) {
            if moves && !p.at_top() && notes.len() <= MOVED_NOTES {
                p.next_page();
                k = if p.deferred_notes.is_empty() { fit(p) } else { 0 };
            }
            if k < notes.len() && !divides(k) {
                k = 0;
            }
        }
        p.deferred_notes.extend(notes.drain(k..));
        p.notes.append(&mut notes);
    }

    /// compact item dump for debugging: words, `_` spaces, `|` breaks
    fn debug_items(&self, items: &[Item]) -> String {
        let mut o = String::new();
        for i in items {
            match i {
                Item::G(g) => o.push_str(self.fonts.get(g.font).names.get(g.glyph)),
                Item::Kern(k) => o.push_str(&format!("<{k}>")),
                Item::Tie(_) => o.push('~'),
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
    /// of the code font, `'` and `"` straight; `colors`: of each character
    fn code_line(&self, src: &str, colors: &[Option<Rgb>], st: Style, warnings: &mut Vec<String>) -> Line {
        let mut b = ParaBuilder::new(&self.fonts, None).knowing(&self.code_words);
        let sw = self.fonts.space_width(st);
        for (i, c) in src.chars().enumerate() {
            b.color = colors.get(i).copied().flatten();
            match c {
                ' ' => b.push_tie(sw),
                '\t' => b.push_tie(8 * sw),
                '\'' | '"' | '`' | '^' => b.push_char(InChar::Exact(c), st),
                c => b.push_char(InChar::Char(c), st),
            }
        }
        let (items, w) = b.finish();
        warnings.extend(w);
        let mut x = 0;
        let (mut glyphs, mut spaces) = (Vec::with_capacity(items.len()), Vec::new());
        for it in items {
            match it {
                Item::G(g) => {
                    let w = g.w;
                    glyphs.push((x, g));
                    x += w;
                }
                Item::Tie(k) => {
                    // (one space, or a tab's eight)
                    let n = (k / sw.max(1)).max(1) as usize;
                    match spaces.last_mut() {
                        Some((at, m)) if *at == glyphs.len() => *m += n,
                        _ => spaces.push((glyphs.len(), n)),
                    }
                    x += k;
                }
                Item::Kern(k) | Item::Space(k) => x += k,
                Item::Disc(_) | Item::Mark(_) => {}
            }
        }
        // (none at the end)
        spaces.retain(|(at, _)| *at < glyphs.len());
        // leading spaces move the line start
        let x0 = glyphs.first().map_or(0, |(gx, _)| *gx);
        for (gx, _) in &mut glyphs {
            *gx -= x0;
        }
        Line { x0, glyphs, width: x - x0, marks: Vec::new(), actual: None, spaces, tag: 0, dbg: None, expand: 0 }
    }

    /// a line of a code block, over several lines where it is wider than
    /// `room`: broken after a space, else after a sign, else anywhere. The
    /// lines after the first are indented a little more and start with a
    /// grey arrow, which is not part of the text when it is copied.
    fn code_lines(&self, src: &str, colors: &[Option<Rgb>], st: Style, room: i32, warnings: &mut Vec<String>) -> Vec<Line> {
        let whole = |s: &[char], colors: &[Option<Rgb>], w: &mut Vec<String>| self.code_line(&s.iter().collect::<String>(), colors, st, w);
        let sw = self.fonts.space_width(st).max(1);
        let chars: Vec<char> = src.trim_end().chars().collect();
        // (a glyph is rarely narrower than half a space: a short line is
        // set once only)
        let first = self.code_line(src, colors, st, warnings);
        if first.x0 + first.width <= room || first.glyphs.is_empty() {
            return vec![first];
        }
        // the end of a line that starts at `from` and has room `w`
        let fits = |from: usize, w: i32| {
            let ok = |n: usize| {
                let l = whole(&chars[from..from + n], &[], &mut Vec::new());
                l.x0 + l.width <= w
            };
            let left = chars.len() - from;
            let mut hi = 64.min(left);
            while hi < left && ok(hi) {
                hi = (2 * hi).min(left);
            }
            if ok(hi) {
                return chars.len();
            }
            // ok(lo), not ok(hi)
            let mut lo = 0;
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if ok(mid) { lo = mid } else { hi = mid }
            }
            let n = lo.max(1);
            let line = &chars[from..from + n];
            // not so early that half the line stays empty
            let after = |p: &dyn Fn(char) -> bool| line.iter().rposition(|&c| p(c)).map(|i| i + 1).filter(|&i| i > n / 2);
            let space = |c: char| c == ' ' || c == '\t';
            // the line may end right before a space, too
            let end = if chars.get(from + n).is_some_and(|&c| space(c)) { Some(n) } else { None };
            from + end.or_else(|| after(&space)).or_else(|| after(&|c| ",;:|&=(){}[]/\\-_.+".contains(c))).unwrap_or(n)
        };
        let indent = (first.x0 + 2 * sw).min(room / 2) / sw * sw;
        let mut out = Vec::new();
        let mut at = 0;
        while at < chars.len() {
            let start = if at == 0 { 0 } else { indent + 2 * sw };
            let end = fits(at, room - start);
            let mut line = whole(&chars[at..end], colors.get(at..).unwrap_or(&[]), &mut Vec::new());
            if at > 0 {
                let arrow = whole(&['\u{21AA}'], &[], &mut Vec::new());
                let from = 2 * sw + line.x0;
                for (x, _) in &mut line.glyphs {
                    *x += from;
                }
                for (_, mut g) in arrow.glyphs.into_iter().take(1) {
                    g.color = Some((0x8888, 0x8888, 0x8888));
                    line.glyphs.insert(0, (0, g));
                    line.spaces.iter_mut().for_each(|(at, _)| *at += 1);
                    line.actual = Some((1, String::new()));
                }
                line.x0 = indent;
                line.width += from;
            }
            out.push(line);
            at = end;
            while chars.get(at) == Some(&' ') {
                at += 1;
            }
        }
        out
    }

    /// how many lines more there must be above each line for the formulas
    /// in it and in the line before, and below the last one
    fn more_room(&self, lines: &[Line]) -> Vec<i32> {
        let mut out = vec![0; lines.len() + 1];
        let has = |l: &Line| l.glyphs.iter().any(|(_, g)| g.math().is_some());
        if !lines.iter().any(has) {
            return out;
        }
        let s = &self.style;
        // each glyph from where to where, how high and how deep
        let boxes = |l: &Line| -> Vec<[i32; 4]> {
            let mut out = Vec::new();
            let mut add = |x: i32, g: &PGlyph| {
                let m = self.fonts.get(g.font).glyphs[g.glyph];
                let v = |v: i16| i32::from(v) * g.size / 1000;
                out.push([l.x0 + x, l.x0 + x + g.w, v(m.height) - g.rise, v(m.depth) + g.rise]);
            };
            for (x, g) in &l.glyphs {
                match g.math() {
                    Some(m) => m.glyphs.iter().for_each(|(gx, g)| add(x + gx, g)),
                    None => add(*x, g),
                }
            }
            out
        };
        let extra = |need: i32| if need > s.leading { (need - 1) / s.leading } else { 0 };
        for (i, more) in out.iter_mut().enumerate() {
            let (above, below) = (i.checked_sub(1).and_then(|i| lines.get(i)), lines.get(i));
            *more = match (above, below) {
                (Some(a), Some(b)) if has(a) || has(b) => {
                    let b = boxes(b);
                    let need = boxes(a).iter().map(|[x, e, _, d]| b.iter().filter(|o| o[0] < *e && o[1] > *x).map(|o| o[2] + d).max().unwrap_or(0)).max();
                    extra(need.unwrap_or(0))
                }
                // (what comes before and after has ordinary letters)
                (None, Some(b)) if has(b) => extra(boxes(b).iter().map(|o| o[2]).max().unwrap_or(0)),
                (Some(a), None) if has(a) => extra(boxes(a).iter().map(|o| o[3]).max().unwrap_or(0) + s.size / 2),
                _ => 0,
            };
        }
        out
    }

    /// a filled bar in the text's color
    fn bar(&self, x: i32, y: i32, w: i32, h: i32) -> Mark {
        let shape = Shape::rect(0, 0, w, h, self.style.text_color.unwrap_or((0, 0, 0)));
        Mark::Image { y, x, w, h, path: Pic::Drawing(Rc::new(Drawn { shapes: vec![shape], labels: Vec::new() })), tag: 0 }
    }

    /// a task's box with its top left corner at (x, y)
    fn tick_box(&self, x: i32, y: i32, side: i32, done: bool, tag: usize) -> Mark {
        let color = self.style.marker_color.or(self.style.text_color).unwrap_or((0, 0, 0));
        let stroke = |width| Some(Stroke { color, width, dash: None, round: true });
        let mut frame = Shape::rect(0, 0, side, side, color);
        (frame.fill, frame.stroke) = (None, stroke(side / 12));
        let mut shapes = vec![frame];
        if done {
            let at = |a: i32| side * a / 100;
            shapes.push(Shape { fill: None, stroke: stroke(side / 6), path: vec![Seg::M(at(22), at(52)), Seg::L(at(43), at(74)), Seg::L(at(80), at(25))] });
        }
        Mark::Image { y, x, w: side, h: side, path: Pic::Drawing(Rc::new(Drawn { shapes, labels: Vec::new() })), tag }
    }

    /// a table on the line grid, with a rule above, below and under its
    /// head: as wide as its text, or as the line with the wide columns
    /// broken; the head again on every page. One that goes elsewhere on a page
    /// is given back instead; `first`: nothing is above it
    fn set_table(&self, p: &mut Pages, breaker: &mut Breaker, (align, inset): (&[Align], i32), (rows, spans): (&[Vec<Tagged>], &[[usize; 4]]), footnotes: &[Tagged], (caption, name): (&[Line], Option<&str>), (place, first): (Place, bool)) -> Option<Image> {
        let s = p.s.clone();
        let s = &*s;
        let ll = s.line_length() - inset;
        let gap = s.size * 3 / 2;
        let cols = align.len() as i32;
        if cols == 0 {
            return None;
        }
        let mut widths = vec![0; align.len()];
        let natural = |breaker: &mut Breaker, cell: &Tagged| breaker.break_ragged(&cell.items, 40 * ll).iter().map(|l| l.x0 + l.width).max().unwrap_or(0);
        for (r, row) in rows.iter().enumerate() {
            for (c, (w, cell)) in widths.iter_mut().zip(row).enumerate() {
                if !spans.iter().any(|s| s[0] == r && s[1] == c && s[3] > 1) {
                    *w = natural(breaker, cell).max(*w);
                }
            }
        }
        // a cell over several columns makes them wider if it must
        for &[r, c, _, wide] in spans.iter().filter(|s| s[3] > 1) {
            let n = wide as i32;
            let more = natural(breaker, &rows[r][c]) - gap * (n - 1) - widths[c..c + wide].iter().sum::<i32>();
            if more > 0 {
                widths[c..c + wide].iter_mut().for_each(|w| *w += more / n + 1);
            }
        }
        // columns narrower than a fair share keep their width, the others
        // share what is left
        let mut left = (ll - gap * (cols - 1)).max(cols * s.size);
        let mut open: Vec<usize> = (0..widths.len()).collect();
        open.sort_by_key(|&i| widths[i]);
        while let Some(&i) = open.first() {
            let share = left / open.len() as i32;
            // (a hair more, for the rounding of the glyphs' places)
            widths[i] = (widths[i] + PT / 10).min(share);
            left -= widths[i];
            open.remove(0);
        }
        let total: i32 = widths.iter().sum::<i32>() + gap * (cols - 1);
        let x0 = s.left + inset + if s.ragged { 0 } else { ((ll - total) / 2).max(0) };
        // how wide each cell is, over its columns
        let mut wide = vec![widths.clone(); rows.len()];
        for [r, c, high, n] in spans {
            for row in &mut wide[*r..r + high] {
                row[*c] = widths[*c..c + n].iter().sum::<i32>() + gap * (*n as i32 - 1);
            }
        }
        let mut set: Vec<Vec<Vec<Line>>> = rows.iter().zip(&wide).map(|(r, wide)| r.iter().zip(wide).map(|(c, w)| tagged(breaker.break_ragged(&c.items, *w), c.tag)).collect()).collect();
        // a cell over several rows goes on in them
        for r in 0..set.len() {
            let goes_on = |c: usize| spans.iter().any(|s| s[1] == c && (s[0]..s[0] + s[2] - 1).contains(&r));
            let high = set[r].iter().enumerate().filter(|(c, _)| !goes_on(*c)).map(|(_, l)| l.len()).max().unwrap_or(0).max(1);
            for c in (0..set[r].len()).filter(|c| goes_on(*c)) {
                if set[r][c].len() > high {
                    let rest = set[r][c].split_off(high);
                    set[r + 1][c] = rest;
                }
            }
        }
        let set = set;
        // the head on later pages, which is not read again
        let repeated: Vec<Vec<Line>> = set.first().map_or_else(Vec::new, |r| r.iter().map(|c| tagged(c.clone(), 0)).collect());
        let height = |r: &[Vec<Line>]| r.iter().map(Vec::len).max().unwrap_or(0).max(1) as i32;
        let above = caption.len() as i32;
        // a numbered one that does not fit moves to the next page, unless
        // it is longer than a page
        let all = above + set.iter().map(|r| height(r)).sum::<i32>();
        let waits = p.floats.iter().any(|f| matches!(f, Float::Table(..)));
        let notes = rows.iter().flatten().flat_map(|c| &c.items).any(|i| matches!(i, Item::Mark(_)));
        if place.elsewhere() && p.cols.is_none() && !notes {
            let mut own = Pages::new(p.s.clone());
            (own.n, own.top_n) = (0, 0);
            if all < s.lines_per_page() - 3 {
                self.set_table(&mut own, breaker, (align, inset), (rows, spans), footnotes, (caption, name), (Place::Flow, false));
            }
            let (lines, marks) = (own.n + 1, own.pages.swap_remove(0));
            let top = s.grid(0) - if caption.is_empty() { s.size * 11 / 10 } else { s.leading / 3 + s.size };
            let bottom = marks.iter().filter_map(|m| if let Mark::Image { y, h, .. } = m { Some(y + h) } else { None }).max().unwrap_or(top);
            // (formulas can make it higher)
            if !marks.is_empty() && own.pages.is_empty() && bottom - top < (s.lines_per_page() - 3) * s.leading {
                let table = Some(Box::new(SetTable { marks, lines, top }));
                return Some(Image { shrinks: false, path: None, w: ll, h: bottom - top, label: Vec::new(), name: None, tag: 0, row: Vec::new(), place, link: None, table });
            }
            let what = caption.first().map_or_else(|| "a table".into(), |l| format!("table '{}'", self.line_text(l)));
            self.misplaced.borrow_mut().push(format!("{what} is too long to go elsewhere on a page, it stays where it is written"));
        }
        if place.elsewhere() {
            // an ordinary one after all
            p.clear(false);
            p.n += i32::from(first);
        }
        if place == Place::Here && !p.at_top() && all < s.lines_per_page() {
            let marked = rows.iter().flatten().flat_map(|c| &c.items).filter_map(|i| if let Item::Mark(m) = i { Some(*m) } else { None });
            let extra = marked.map(|m| breaker.break_greedy(&footnotes[m].items, ll).len()).sum();
            if !p.fits(p.n + all - 1, extra) {
                p.next_page();
            }
        } else if name.is_some() && !notes && !p.at_top() && (waits || !p.fits(p.n + all - 1, 0)) && all < s.lines_per_page() {
            let mut own = Pages::new(p.s.clone());
            (own.n, own.top_n) = (0, 0);
            self.set_table(&mut own, breaker, (align, inset), (rows, spans), footnotes, (caption, name), (Place::Flow, false));
            p.floats.push(Float::Table(own.pages.swap_remove(0), own.n + 1));
            return None;
        }
        // the head and two rows stay together
        let need: i32 = above + set.iter().take(3).map(|r| height(r)).sum::<i32>();
        if !p.at_top() && !p.fits(p.n + need - 1, 0) {
            p.next_page();
        }
        // the body a little lower than the head, clear of the rule between
        // them
        let drop = s.leading / 4;
        // the whole table a little higher, so that the space from the line
        // above to the first rule (2 lines less 1.1 sizes) is that from the
        // last rule to the letters below, 0.73 sizes high. Not at the top
        // of a page.
        let (start, up) = (p.serial, if p.at_top() { 0 } else { ((s.leading * 375 - s.size * 305) / 1000).max(0) });
        let grid = |p: &Pages, n: i32| s.grid(n) - if p.serial == start { up } else { 0 };
        if let Some(name) = name {
            let y = grid(p, p.n - 1);
            p.page().push(Mark::Bookmark { y, name: name.to_string(), title: String::new(), level: 0 });
        }
        for l in caption {
            // clear of the rule above the head
            let y = grid(p, p.n) - s.leading / 3;
            let x = x0 + if s.ragged { 0 } else { (total - l.width) / 2 };
            p.page().push(Mark::Line { y, x: x.max(s.left), line: l.clone(), color: s.color("darkgrey") });
            p.n += 1;
        }
        let below = (s.leading * 100 - s.size * 48) / 200;
        let head = |p: &mut Pages| {
            let y = grid(p, p.n) - s.size * 11 / 10;
            p.page().push(self.bar(x0, y, total, PT * 4 / 5));
        };
        let put = |p: &mut Pages, row: &[Vec<Line>], wide: &[i32], again: bool| {
            for i in 0..height(row) as usize {
                // (what is high in a formula)
                let (up, down) = row.iter().filter_map(|c| c.get(i)).flat_map(|l| &l.glyphs).filter_map(|(_, g)| g.math()).fold((0, 0), |(h, d), m| (h.max(m.h), d.max(m.d)));
                let lines = |size: i32| (size - 1).div_euclid(s.leading).max(0);
                p.n += lines(up + s.size / 5);
                if !p.fits(p.n, 0) {
                    p.next_page();
                    if again {
                        head(p);
                    }
                }
                let y = grid(p, p.n) + if again { drop } else { 0 };
                let mut x = x0;
                for (((cell, w), a), wide) in row.iter().zip(&widths).zip(align).zip(wide) {
                    if let Some(l) = cell.get(i) {
                        let free = (wide - l.x0 - l.width).max(0);
                        let shift = match a {
                            Align::Left => 0,
                            Align::Center => free / 2,
                            Align::Right => free,
                        };
                        p.page().push(Mark::Line { y, x: x + shift, line: l.clone(), color: None });
                    }
                    x += w + gap;
                }
                p.n += 1 + lines(down + s.size * 7 / 10);
            }
        };
        head(p);
        for (i, row) in set.iter().enumerate() {
            if i > 1 && !p.fits(p.n + height(row) - 1, 0) && !p.at_top() {
                let y = grid(p, p.n - 1) + below + drop;
                p.page().push(self.bar(x0, y, total, PT * 4 / 5));
                p.new_page();
                head(p);
                put(p, &repeated, &wide[0], false);
                let y = grid(p, p.n - 1) + below + drop / 2;
                p.page().push(self.bar(x0, y, total, PT * 2 / 5));
            }
            put(p, row, &wide[i], i > 0);
            if i == 0 {
                let y = grid(p, p.n - 1) + below + drop / 2;
                p.page().push(self.bar(x0, y, total, PT * 2 / 5));
            }
            for m in rows[i].iter().flat_map(|c| &c.items) {
                if let Item::Mark(m) = m {
                    let note = tagged(breaker.break_greedy(&footnotes[*m].items, ll), footnotes[*m].tag);
                    if p.fits(p.n - 1, note.len()) && p.deferred_notes.is_empty() {
                        p.notes.extend(note);
                    } else {
                        p.deferred_notes.extend(note);
                    }
                }
            }
        }
        let y = grid(p, p.n - 1) + below + if set.len() > 1 { drop } else { 0 };
        p.page().push(self.bar(x0, y, total, PT * 4 / 5));
        None
    }

    /// a destination a line above every named place in the text
    fn named_places(&self, marks: &mut Vec<Mark>) {
        let mut out = Vec::new();
        for m in marks.iter() {
            let Mark::Line { y, line, .. } = m else { continue };
            let names = line.glyphs.iter().flat_map(|(_, g)| g.places());
            out.extend(names.map(|n| Mark::Bookmark { y: y - self.style.leading, name: n.clone(), title: String::new(), level: 0 }));
        }
        marks.append(&mut out);
    }

    /// the lines through struck text
    fn strikes(&self, marks: &mut Vec<Mark>) {
        let mut out = Vec::new();
        for m in marks.iter() {
            let Mark::Line { y, x, line, .. } = m else { continue };
            let mut open: Option<(i32, i32, i32)> = None;
            for (gx, g) in line.glyphs.iter() {
                match (&mut open, g.strike) {
                    (Some(o), true) => o.1 = gx + g.w,
                    (None, true) => open = Some((*gx, gx + g.w, g.size)),
                    (_, false) => out.extend(open.take().map(|o| (*y, x + line.x0, o))),
                }
            }
            out.extend(open.map(|o| (*y, x + line.x0, o)));
        }
        marks.extend(out.into_iter().map(|(y, x, (a, b, size))| self.bar(x + a, y - size * 27 / 100, b - a, size / 18)));
    }

    /// the dots from the end of an entry in the table of contents to its
    /// page number, one below the other from line to line
    fn leader(&self, from: i32, to: i32, y: i32, number: &Line) -> Option<Mark> {
        let st = Style { font: F_R, size: self.style.size };
        let mut dot = self.fonts.glyph(st, &InChar::Char('.'))?;
        dot.link = number.glyphs.first().and_then(|(_, g)| g.link.clone());
        let step = st.size * 7 / 10;
        let edge = self.style.left + self.style.line_length();
        // counted from the right edge
        let first = (edge - to + st.size / 2) / step + 1;
        let end = (edge - from - st.size / 2) / step;
        let n = end - first + 1;
        if n < 2 {
            return None;
        }
        let glyphs: Vec<(i32, PGlyph)> = (0..n).map(|i| (i * step, dot.clone())).collect();
        let actual = Some((glyphs.len(), " ".to_string()));
        let line = Line { x0: 0, width: (n - 1) * step + dot.w, glyphs, marks: Vec::new(), actual, spaces: Vec::new(), tag: number.tag, dbg: None, expand: 0 };
        Some(Mark::Line { y, x: edge - end * step, line, color: None })
    }

    /// the page a place is on, as far as it is known
    fn page_number(&self, name: &str) -> String {
        self.page_of.get(name).copied().unwrap_or(0).to_string()
    }

    /// the pages of an index entry, each once, three or more in a row as
    /// "5–7", and where they lead
    fn page_list(&self, places: &[crate::syntax::IndexPlace]) -> Vec<(String, String)> {
        // (none are known in the first pass)
        let mut pages: Vec<(usize, &str)> = places.iter().filter_map(|p| Some((*self.page_of.get(&p.anchor)?, p.anchor.as_str()))).collect();
        pages.sort_by_key(|p| p.0);
        pages.dedup_by_key(|p| p.0);
        let mut out = Vec::new();
        let mut i = 0;
        while i < pages.len() {
            let (page, anchor) = pages[i];
            let run = pages[i..].iter().enumerate().take_while(|(k, p)| p.0 == page + k).count();
            let (text, n) = if run > 2 { (format!("{page}\u{2013}{}", page + run - 1), run) } else { (page.to_string(), 1) };
            out.push((text, anchor.to_string()));
            i += n;
        }
        out
    }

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
        let (mut glyphs, mut spaces) = (Vec::new(), Vec::new());
        for it in items {
            match it {
                Item::G(g) => {
                    let w = g.w;
                    glyphs.push((x, g));
                    x += w;
                }
                Item::Space(k) | Item::Tie(k) => {
                    spaces.push((glyphs.len(), 1));
                    x += k;
                }
                Item::Kern(k) => x += k,
                Item::Disc(_) | Item::Mark(_) => {}
            }
        }
        if glyphs.is_empty() {
            None
        } else {
            Some(Line { x0: 0, glyphs, width: x, marks: Vec::new(), actual: None, spaces, tag: 0, dbg: None, expand: 0 })
        }
    }

    /// a line as text
    fn line_text(&self, l: &Line) -> String {
        let mut out = String::new();
        for (i, (_, g)) in l.glyphs.iter().enumerate() {
            if l.spaces.iter().any(|(at, _)| *at == i) {
                out.push(' ');
            }
            out.push_str(self.fonts.text_of(g));
        }
        out
    }

    /// the page number: "-n-", the number 462 units lower than the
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
        let hyl = |_x: i32| Line { x0: 0, glyphs: vec![(0, hy.clone())], width: hy.w, marks: Vec::new(), actual: None, spaces: Vec::new(), tag: 0, dbg: None, expand: 0 };
        vec![
            Mark::Line { y: y - 462, x, line: hyl(x), color: None },
            Mark::Line { y, x: x + hy.w + gap, line: num.clone(), color: None },
            Mark::Line { y: y - 462, x: x + hy.w + 2 * gap + num.width, line: hyl(x), color: None },
        ]
    }

    /// what stands in the margins of page `n` of `total`
    fn margin_marks(&self, n: usize, total: usize, headings: &Running) -> Vec<Mark> {
        let s = &self.style;
        let Some(boxes) = &s.margin_boxes else { return self.folio(n) };
        let line = |b: &MarginBox| {
            let text: String = b
                .content
                .iter()
                .map(|c| match c {
                    Content::Text(t) => t.clone(),
                    Content::Page => n.to_string(),
                    Content::Pages => total.to_string(),
                    Content::Heading { level, except } => {
                        let (title, here) = &headings[usize::from(*level)];
                        if *here && *except { String::new() } else { title.clone() }
                    }
                })
                .collect();
            let st = Style { font: F_R, size: b.size.unwrap_or(s.size) };
            let line = self.plain_line(&text.chars().map(InChar::Char).collect::<Vec<_>>(), st)?;
            let x = s.left + (s.line_length() - line.width) * i32::from(b.side) / 2;
            // (`top` is the first line's baseline)
            let head = Some(s.top - s.leading - 12 * PT).filter(|y| *y >= 24 * PT).unwrap_or(s.top - 12 * PT);
            let y = if b.top { head } else { s.paper_height - s.bottom + 18 * PT };
            Some(Mark::Line { y, x, line, color: b.color })
        };
        boxes.iter().filter_map(line).collect()
    }

    /// the title and the author on a page of their own; None without a
    /// title
    fn title_page(&self, look: &TitlePage, meta: &[(String, String)]) -> Option<Vec<Mark>> {
        let of = |key: &str| meta.iter().rfind(|(k, _)| k == key).map(|(_, v)| v.trim()).filter(|v| !v.is_empty());
        Some(self.lone_page(of("title")?, of("author"), look, TITLE_PAGE))
    }

    /// a page with nothing but a title, a little above its middle
    fn lone_page(&self, title: &str, author: Option<&str>, look: &TitlePage, tags: [usize; 2]) -> Vec<Mark> {
        let s = &self.style;
        let set = |text: &str, face: Face, size: i32, fam: usize| {
            let mut c = Collector::new(self);
            c.fam_base = fam;
            c.cur = Some(ParaBuilder::new(&self.fonts, None));
            c.walk(&Tree::Literal(text.into()), face, size);
            let items = c.cur.take().map(|b| b.finish().0).unwrap_or_default();
            Breaker::default().break_ragged(&items, look.width.unwrap_or(i32::MAX).min(s.line_length()))
        };
        let title = tagged(set(title, s.headings[0].face, look.size, self.heading_fam[0]), tags[0]);
        let author = tagged(author.map(|a| set(a, Face::R, s.size, 0)).unwrap_or_default(), tags[1]);
        let lead = look.size * 115 / 100;
        let gap = if author.is_empty() { 0 } else { s.leading / 2 };
        let height = lead * title.len() as i32 + gap + s.leading * author.len() as i32;
        let mut y = s.top + ((s.paper_height - s.top - s.bottom - height) * 45 / 100).max(0);
        let mut marks: Vec<Mark> = look.background.as_ref().or(s.background.as_ref()).map(|b| b.mark(s)).into_iter().collect();
        for line in title {
            y += lead;
            marks.push(Mark::Line { y, x: s.left, line, color: look.color });
        }
        y += gap;
        for line in author {
            y += s.leading;
            marks.push(Mark::Line { y, x: s.left, line, color: look.color });
        }
        marks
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
                        .filter_map(|i| if let Item::G(g) = i { Some(self.fonts.text_of(g)) } else { None })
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

    /// the set pages as a document: with the page numbers, the debug
    /// view's marks and the document info
    fn document(&self, mut pages: Vec<Vec<Mark>>, mut bare: Vec<usize>, meta: &[(String, String)], elements: Vec<Element>) -> Document {
        let title_page = self.style.title_page.as_ref().and_then(|t| self.title_page(t, meta));
        if let Some(marks) = title_page {
            // a document that is nothing but its title
            if pages.iter().all(Vec::is_empty) {
                pages.clear();
            }
            pages.insert(0, marks);
            bare = std::iter::once(0).chain(bare.into_iter().map(|p| p + 1)).collect();
        }
        let total = pages.len();
        let headings = running(&pages);
        let mut report = Vec::new();
        let typo = TypoDebug::new(self.typo, &pages, &self.fonts, &mut report);
        if typo.is_some() {
            report.extend(self.typo_notes.borrow().iter().cloned());
        }
        *self.typography.borrow_mut() = report;
        let pages = pages
            .into_iter()
            .enumerate()
            .map(|(pn, mut marks)| {
                self.strikes(&mut marks);
                self.named_places(&mut marks);
                let overlay = typo.as_ref().map(|t| t.draw(&marks)).unwrap_or_default();
                let s = &self.style;
                if !bare.contains(&pn) {
                    marks.extend(self.margin_marks(pn + 1, total, &headings[pn]));
                    if let Some(b) = &s.background {
                        // (it would cover what is under the pictures)
                        for m in &mut marks {
                            if let Mark::Under { y, x, line, color } = m {
                                *m = Mark::Line { y: *y, x: *x, line: line.clone(), color: *color };
                            }
                        }
                        marks.insert(0, b.mark(s));
                    }
                }
                if s.text_color.is_some() {
                    for m in &mut marks {
                        if let Mark::Line { color: color @ None, .. } = m {
                            *color = s.text_color;
                        }
                    }
                }
                Page { marks, overlay }
            })
            .collect::<Vec<Page>>();
        let first = pages.iter().flat_map(|p: &Page| &p.marks).find_map(|m| if let Mark::Bookmark { title, .. } = m { Some(title.clone()) } else { None }.filter(|t| !t.is_empty()));
        let of = |key: &str| {
            let (_, v) = meta.iter().rfind(|(k, _)| k == key)?;
            Some(plain_text(&v.trim().chars().map(InChar::Char).collect::<Vec<_>>(), self.style.quotes))
        };
        Document {
            fonts: self.fonts.clone(),
            width: self.style.paper_width,
            height: self.style.paper_height,
            leading: self.style.leading,
            link_color: self.style.link_color,
            pages,
            // (a window or a screen reader names a document by it)
            title: of("title").or(first),
            author: of("author"),
            elements,
            lang: self.style.quotes.code().to_string(),
            image_dpi: self.style.image_dpi,
        }
    }

    /// sets a tree into pages
    pub fn typeset(&mut self, tree: &Tree) -> Document {
        if std::env::var_os("MATO_DEBUG_TREE").is_some() {
            eprintln!("{tree:?}");
        }
        self.lexicon = word_list().clone();
        vocabulary(tree, &mut self.lexicon);
        self.words.clear();
        self.code_words.clear();
        self.page_of.clear();
        if !prints_page_numbers(tree) {
            return self.pass(tree).0;
        }
        self.breaks = Some(Rc::default());
        let document = self.settle(tree);
        self.breaks = None;
        document
    }

    /// the numbers printed can move the text: sets it until they are those of
    /// the pages as set
    fn settle(&mut self, tree: &Tree) -> Document {
        for _ in 0..PASSES {
            let (document, page_of) = self.pass(tree);
            if page_of == self.page_of {
                return document;
            }
            self.page_of = page_of;
        }
        let (document, page_of) = self.pass(tree);
        if page_of != self.page_of {
            self.warnings.push("the page numbers did not settle: one or more can be off by a page".into());
        }
        document
    }

    /// sets the tree once, with the page numbers as they are known; the
    /// second is where the named places are now
    fn pass(&mut self, tree: &Tree) -> (Document, std::collections::HashMap<String, usize>) {
        self.typo_notes.borrow_mut().clear();
        let mut c = Collector::new(self);
        if self.style.title_page.is_some() {
            let parts = [c.structure.add("P"), c.structure.add("P")];
            debug_assert_eq!(parts, TITLE_PAGE);
        }
        let mut head = None;
        if let (Some(at), Some(l)) = (self.style.address, self.style.address.and_then(|_| letter::Letter::of(&meta_data(tree)))) {
            let tags = [c.structure.add("P"), c.structure.add("P"), c.structure.add("P")];
            let h = self.letter_head(&l, at, tags);
            // (the first line of a page is at its top margin)
            c.blocks.push(Block::Skip((h.end - self.style.top + self.style.size).max(0).div_euclid(self.style.leading) + 1 - self.style.para_space));
            head = Some(h.marks);
            if let Some(subject) = &l.subject {
                c.walk(&Tree::Bold(Box::new(Tree::Literal(subject.clone()))), Face::R, self.style.size);
                c.end_para();
                // two lines below it
                c.blocks.push(Block::Skip((2 - self.style.para_space).max(0)));
            }
        }
        c.set_columns(self.style.columns);
        c.walk(tree, Face::R, self.style.size);
        c.set_columns(1);
        let blocks = std::mem::take(&mut c.blocks);
        let footnotes = std::mem::take(&mut c.footnotes);
        c.structure.place_notes();
        let elements = std::mem::take(&mut c.structure.elements);
        let mut warnings = std::mem::take(&mut c.warnings);
        if std::env::var_os("MATO_DEBUG_ITEMS").is_some() {
            for b in &blocks {
                if let Block::Para { items, .. } = b {
                    eprintln!("PARA {}", self.debug_items(items));
                }
            }
        }
        let meta = std::mem::take(&mut c.meta);
        let (mut pages, mut sections) = self.set_pages(&blocks, &footnotes);
        if head.is_some() && pages.len() == 1 {
            // (a letter of one page has no page number)
            sections.push(0);
        }
        if let (Some(marks), Some(page)) = (head, pages.first_mut()) {
            page.splice(0..0, marks);
        }
        *self.stats.borrow_mut() = line_stats(&pages);
        warnings.append(&mut self.misplaced.borrow_mut());
        warnings.sort();
        warnings.dedup();
        self.warnings = warnings;
        let document = self.document(pages, sections, &meta, elements);
        let mut page_of = std::collections::HashMap::new();
        for (i, page) in document.pages.iter().enumerate() {
            for m in &page.marks {
                if let Mark::Bookmark { name, .. } = m {
                    page_of.entry(name.clone()).or_insert(i + 1);
                }
            }
        }
        (document, page_of)
    }
}

impl Renderer {
    /// a paragraph builder with the document's hyphenation
    fn para_builder(&self) -> ParaBuilder<'_> {
        let mut pb = ParaBuilder::new(&self.fonts, self.hyph.as_deref());
        // (the list of words is of German and English ones)
        pb.lexicon = Some(&self.lexicon).filter(|_| self.hyph.as_ref().is_none_or(|h| h.listed));
        pb.knowing(&self.words)
    }
}

/// The typography debug view (`MATO_DEBUG_TYPO=1`, or `=kern` with the
/// kerning too; mato `--debug-typo[=kern]`): colored marks in the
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
                    text.push_str(fonts.text_of(g));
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

    /// the marks of a page; they sit in the gaps and under the baseline, so
    /// they cover no text
    fn draw(&self, page: &[Mark]) -> Vec<Shape> {
        let mut o = Vec::new();
        let mut rect = |x: i32, y: i32, w: i32, h: i32, color: Rgb| {
            if w > 0 && h > 0 {
                o.push(Shape::rect(x, y, w, h, color));
            }
        };
        for m in page {
            let Mark::Line { y, x, line, .. } = m else { continue };
            let Some(d) = line.dbg.as_deref() else { continue };
            let size = line.glyphs.first().map_or(10 * PT, |(_, g)| g.size);
            let base = x + line.x0;
            let (y, top, h) = (*y, *y - size * 7 / 10, size * 9 / 10);
            if d.justified {
                for &(sx, w, nat) in &d.spaces {
                    let ratio = f64::from(w) / f64::from(nat.max(1));
                    rect(base + sx, top, w, h, space_color(ratio));
                }
            }
            if d.hyphen {
                if let Some((gx, g)) = line.glyphs.last() {
                    let c = if d.hy_run >= 3 { DBG_RED } else { DBG_ORANGE };
                    rect(base + gx, y + size / 8, g.w, size / 10, c);
                }
            }
            let margin = base + d.lp;
            if d.lp > 0 {
                rect(base, y + size / 8, d.lp, size / 10, DBG_TEAL);
            }
            if d.rp > 0 {
                rect(margin + d.measure, y + size / 8, d.rp, size / 10, DBG_TEAL);
            }
            if let Some(dn) = density(d) {
                // 1% denser than the mean is 10% darker
                let level = (0.5 - (dn - self.mean) / self.mean * 10.0).clamp(0.0, 1.0);
                let v = (level * 65535.0) as u16;
                rect(x - 5 * PT, top, 2 * PT, h, (v, v, v));
            }
            if self.kern {
                for (gx, g) in &line.glyphs {
                    if g.kern != 0 {
                        let c = if g.kern < 0 { DBG_MAGENTA } else { DBG_CYAN };
                        let w = g.kern.abs().max(PT / 2);
                        rect(base + gx - w, y + size / 4, w, size / 12, c);
                    }
                }
            }
        }
        // rivers, over the spaces: a bar down the middle of each, joined
        // across the line gaps
        for r in rivers(page) {
            for (k, &(sx, w, y, size)) in r.spaces.iter().enumerate() {
                let top = if k == 0 { y - size * 7 / 10 } else { r.spaces[k - 1].2 };
                rect(sx + w / 2 - PT / 2, top, PT, y + size / 5 - top, DBG_PURPLE);
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties() {
        let t = |s: &str| tie_spaces(s).replace('\u{a0}', "~").replace('\u{202f}', "_");
        assert_eq!(t("z. B. so, d. h. nicht"), "z.~B. so, d.~h. nicht");
        assert_eq!(t("auf S. 12 bei Dr. Müller"), "auf S.~12 bei Dr.~Müller");
        assert_eq!(t("für 189 € und 5,5 km, um 7 Uhr."), "für 189_€ und 5,5_km, um 7~Uhr.");
        assert_eq!(t("am 2. Dezember, am 3. Okt. und 2. Mal"), "am 2.~Dezember, am 3.~Okt. und 2. Mal");
        assert_eq!(t("Es waren 3 Leute"), "Es waren 3 Leute");
        assert_eq!(t("Spaß \u{2013} kein, 14\u{2013}18 Uhr"), "Spaß~\u{2013} kein, 14\u{2013}18~Uhr");
        assert_eq!(t("um 9:15 Uhr"), "um 9:15~Uhr");
        assert_eq!(t("230 V, 75 % (3 kWh) in 20 Metern"), "230_V, 75_% (3_kWh) in 20 Metern");
    }

    #[test]
    fn quotes_follow_the_language() {
        let q = vec![InChar::Char('"'), InChar::Char('a'), InChar::Char('"'), InChar::Exact('“'), InChar::Exact('”')];
        assert_eq!(plain_text(&q, Lang::De), "„a“„“");
        assert_eq!(plain_text(&q, Lang::En), "“a”“”");
        assert_eq!(plain_text(&q, Lang::Fr), "« a »«  »");
        let q: Vec<InChar> = "“a “b” ‘c’” ".chars().map(InChar::Exact).collect();
        assert_eq!(plain_text(&q, Lang::De), "„a ‚b‘ ‚c‘“");
        assert_eq!(plain_text(&q, Lang::Es), "«a “b” ‘c’»");
    }

    #[test]
    fn literal_escapes() {
        assert_eq!(
            literal_chars("a\\[one.oldstyle]\\(em\\&b\\[c.sc]\\[u2192]"),
            vec![InChar::Char('a'), InChar::OldStyle('1'), InChar::Exact('—'), InChar::Char('b'), InChar::Glyph("c.sc".into()), InChar::Exact('→')]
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

    /// where a word starts: page, baseline, x, and its glyphs
    fn find<'a>(d: &'a Document, word: &str) -> (usize, i32, i32, Vec<&'a PGlyph>) {
        for (pn, p) in d.pages.iter().enumerate() {
            for m in &p.marks {
                let Mark::Line { y, x, line, .. } = m else { continue };
                let texts: Vec<&str> = line.glyphs.iter().map(|(_, g)| d.fonts.text_of(g)).collect();
                for k in 0..texts.len() {
                    for n in k + 1..=texts.len() {
                        if texts[k..n].concat() == word {
                            let glyphs = line.glyphs[k..n].iter().map(|(_, g)| g).collect();
                            return (pn, *y, x + line.x0 + line.glyphs[k].0, glyphs);
                        }
                    }
                }
            }
        }
        panic!("'{word}' was not set");
    }

    fn at(d: &Document, word: &str) -> (i32, i32) {
        let (_, y, x, _) = find(d, word);
        (y, x)
    }

    #[test]
    fn code_block_sits_on_the_grid() {
        let Some(mut r) = diary() else { return };
        let code = Tree::CodeBlock(Box::new(Tree::Empty()), Box::new(Tree::PreformattedLiteral("a\n  b'\n".into())));
        let tree = cat(cat(cat(*lit("Text."), para_break()), code), cat(Tree::LineBreak(), *lit("Later.")));
        let out = r.typeset(&tree);
        let s = &r.style;
        // text on grid line 2, the empty paragraph's blank line, then the
        // code on grid line 4, indented by the para indent
        let y = s.grid(4);
        let (_, ay, ax, a) = find(&out, "a");
        assert_eq!((ay, ax), (y, s.left + s.para_indent));
        assert_eq!((out.fonts.get(a[0].font).name.as_str(), a[0].size), ("IosevkaCurlySlabR", 8800));
        // two spaces of the code font, and a straight quote
        let sw = r.fonts.space_width(Style { font: 4, size: s.size * s.code_size / 100 });
        assert_eq!(at(&out, "b'"), (y + s.leading, s.left + s.para_indent + 2 * sw));
        // the text after it: two lines below the last code line,
        // without the first-line indent
        assert_eq!(at(&out, "Later."), (s.grid(7), s.left));
    }

    #[test]
    fn long_code_lines_go_on_below() {
        let Some(mut r) = diary() else { return };
        let long = format!("  f({}, last)\n{}\nend\n", "argument, ".repeat(12), "x".repeat(300));
        let out = r.typeset(&Tree::CodeBlock(Box::new(Tree::Empty()), Box::new(Tree::PreformattedLiteral(long.clone()))));
        let right = r.style.left + r.style.line_length();
        let mut text = String::new();
        let mut lines = 0;
        for m in out.pages.iter().flat_map(|p| &p.marks) {
            let Mark::Line { x, line, .. } = m else { continue };
            let own = line.actual.as_ref().map_or(0, |a| a.0);
            let part: String = line.glyphs[own..].iter().map(|(_, g)| out.fonts.text_of(g)).collect();
            if !part.is_empty() && !part.starts_with('-') {
                assert!(x + line.x0 + line.width <= right, "{part}");
                text += &part;
                lines += 1;
            }
        }
        // all of it is there, in more lines than it was written in
        assert!(text.starts_with(&long.replace([' ', '\n'], "")), "{text}");
        assert!(lines > 6, "{lines}");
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
        let bu = r.fonts.glyph(st, &InChar::Exact('\u{2022}')).unwrap().w;
        let step = LIST_SHIFT + bu + r.fonts.space_width(st);
        let bullets: Vec<(i32, i32)> = out.pages[0]
            .marks
            .iter()
            .filter_map(|m| match m {
                Mark::Line { y, x, line, .. } if out.fonts.text_of(&line.glyphs[0].1) == "\u{2022}" => Some((*y, *x)),
                _ => None,
            })
            .collect();
        for (k, (n, level, word)) in [(4, 0, "outer"), (5, 1, "inner"), (6, 0, "last")].into_iter().enumerate() {
            let x = s.left + level * step;
            assert_eq!(bullets[k], (s.grid(n), x + LIST_SHIFT), "{word}");
            assert_eq!(at(&out, word), (s.grid(n), x + step), "{word}");
        }
    }

    #[test]
    fn links_are_set_in_the_link_color() {
        let Some(mut r) = diary() else { return };
        let link = Tree::HyperRef(lit("mato"), lit("https://example.org/a b"));
        let tree = cat(cat(*lit("See "), link), *lit(" now."));
        let out = r.typeset(&tree);
        for g in find(&out, "mato").3 {
            assert_eq!(g.color, Some(r.style.link_color));
            assert_eq!(g.link.as_deref(), Some(&Link::Url("https://example.org/a b".into())));
        }
        for w in ["See", "now."] {
            assert!(find(&out, w).3.iter().all(|g| g.color.is_none() && g.link.is_none()), "{w}");
        }
    }

    #[test]
    fn a_color_at_the_start_of_a_margin_note_colors_it() {
        let Some(mut r) = diary() else { return };
        let note = Tree::RightSidenote(Box::new(cat(Tree::Color(lit("red")), *lit("blue"))));
        let tree = cat(cat(*lit("Text "), note), *lit(" more."));
        let out = r.typeset(&tree);
        let colors: Vec<(String, Option<Rgb>)> = out.pages[0]
            .marks
            .iter()
            .filter_map(|m| match m {
                Mark::Line { line, color, .. } => {
                    Some((line.glyphs.iter().map(|(_, g)| out.fonts.text_of(g)).collect(), line.glyphs[0].1.color.or(*color)))
                }
                _ => None,
            })
            .collect();
        assert!(colors.contains(&("blue".into(), Some((65535, 0, 0)))), "{colors:?}");
        assert!(colors.contains(&("Textmore.".into(), None)), "{colors:?}");
    }

    #[test]
    fn pictures_side_by_side() {
        let Some(mut r) = diary() else { return };
        let dir = std::env::temp_dir().join(format!("mato-rows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, w, h) in [("wide", 3000, 2000), ("high", 2000, 3000)] {
            let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='{w}' height='{h}'><rect width='9' height='9'/></svg>");
            std::fs::write(dir.join(format!("{name}.pdf")), crate::diagram::svg_to_pdf(&svg, None).unwrap()).unwrap();
        }
                let mut of = |text: &str| -> Vec<[i32; 4]> {
            let d = prepared(&mut r, &text.replace("](wide", &format!("]({}/wide", dir.display())).replace("](high", &format!("]({}/high", dir.display())));
            d.pages.iter().flat_map(|p| &p.marks).filter_map(|m| if let Mark::Image { y, x, w, h, path: Pic::File(_), .. } = m { Some([*x, *y, *w, *h]) } else { None }).collect()
        };
        // as high as each other, and together as wide as the line
        let one = of("![a](wide.pdf)")[0];
        let two = of("![a/a/](wide.pdf) [![b](high.pdf)](https://example.org)");
        let ([x1, y1, w1, h1], [x2, y2, w2, h2]) = (two[0], two[1]);
        assert!(y1 == y2 && (h1 - h2).abs() <= 1 && x1 == one[0] && (x2 + w2 - one[0] - one[2]).abs() <= 2 && x2 - x1 - w1 >= ROW_GAP, "{two:?} {one:?}");
        // on lines of their own, or with text between: below each other
        for text in ["![a](wide.pdf)\n![b](wide.pdf)", "![a](wide.pdf) and ![b](wide.pdf)"] {
            let two = of(text);
            assert!(two[0][1] < two[1][1] && two[0][2] == one[2], "{two:?}");
        }
        // two halves with the space between them
        let halves = of("![a|50%](wide.pdf) ![b|50%](wide.pdf)");
        assert!(halves[0][1] == halves[1][1] && halves[1][0] + halves[1][2] <= one[0] + one[2] + 1, "{halves:?}");
        assert_eq!(of("![a|2in](wide.pdf)")[0][2], 144 * PT);
        // too many for one row
        let many = of(&"![a](wide.pdf) ".repeat(9));
        let mut tops: Vec<i32> = many.iter().map(|m| m[1]).collect();
        tops.dedup();
        assert_eq!((many.len(), tops.len()), (9, 3), "{many:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_picture_leads_somewhere() {
        let Some(mut r) = diary() else { return };
        let d = prepared(&mut r, "[![a](x.pdf)](https://a.b)\n\n[![b](x.pdf)](https://b.c) [![c](x.pdf)](https://c.d)\n\n[![](x.pdf)](#here)\n\n![d](x.pdf)\n");
        let links: Vec<(String, Option<&str>)> = d.pages.iter().flat_map(|p| &p.marks).filter_map(|m| match m {
            Mark::Link { link, w, h, tag, .. } => {
                assert!(*w > 0 && *h > 0);
                Some((format!("{link:?}"), d.elements[*tag].alt.as_deref()))
            }
            _ => None,
        }).collect();
        let links: Vec<(&str, Option<&str>)> = links.iter().map(|(l, a)| (l.as_str(), *a)).collect();
        assert_eq!(links, [("Url(\"https://a.b\")", Some("a")), ("Url(\"https://b.c\")", Some("b")), ("Url(\"https://c.d\")", Some("c")), ("Anchor(\"here\")", Some("here"))]);
    }

    #[test]
    fn pictures_with_a_place() {
        let Some(mut r) = diary() else { return };
        let dir = std::env::temp_dir().join(format!("mato-place-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='300' height='200'><rect width='300' height='200'/></svg>";
        let file = dir.join("a.pdf");
        std::fs::write(&file, crate::diagram::svg_to_pdf(svg, None).unwrap()).unwrap();
        let file = file.display();
        let text = "Some words that go on and on beside it or not, as it may be. ".repeat(8);
        // page, x, y, width and height
        let image = |d: &Document| {
            let of = |(p, m): (usize, &Mark)| if let Mark::Image { y, x, w, h, path: Pic::File(_), .. } = m { Some((p, *x, *y, *w, *h)) } else { None };
            d.pages.iter().enumerate().flat_map(|(p, page)| page.marks.iter().map(move |m| (p, m))).find_map(of).unwrap()
        };
        // y, left and right of each line of the text
        let lines = |d: &Document, p: usize| -> Vec<(i32, i32, i32)> {
            let of = |m: &Mark| if let Mark::Line { y, x, line, .. } = m { Some((*y, x + line.x0, x + line.x0 + line.width)) } else { None };
            d.pages[p].marks.iter().filter_map(of).collect()
        };
        // the text beside it leaves it room, over two paragraphs, and is wide again below
        for left in [true, false] {
            let place = if left { "left" } else { "right" };
            let d = prepared(&mut r, &format!("{text}\n\n![Cap|{place} 40%]({file})\n\n{text}\n\n{text}\n\n{text}\n"));
            let (p, x, y, w, h) = image(&d);
            let beside: Vec<_> = lines(&d, p).into_iter().filter(|l| l.0 > y + 2_000 && l.0 < y + h).collect();
            assert!(beside.len() > 4 && beside.iter().all(|l| if left { l.1 >= x + w } else { l.2 <= x }), "{place} {beside:?} {x} {w}");
            let wide = beside.iter().map(|l| l.2 - l.1).max().unwrap() + w;
            assert!(lines(&d, p).iter().any(|l| l.0 > y + h + 20_000 && l.2 - l.1 >= wide), "{place}");
        }
        // at the top, above the text before it; at the bottom, below the text after it
        let d = prepared(&mut r, &format!("{text}\n\n![|top 30%]({file})\n\n{text}\n"));
        let (p, _, y, _, h) = image(&d);
        assert!(p == 0 && lines(&d, 0).iter().filter(|l| l.2 - l.1 > 50_000).all(|l| l.0 > y + h));
        let d = prepared(&mut r, &format!("![|bottom 30%]({file})\n\n{text}\n"));
        let (p, _, y, ..) = image(&d);
        let last = lines(&d, 0).iter().filter(|l| l.2 - l.1 > 50_000).map(|l| l.0).max().unwrap();
        assert!(p == 0 && y > last + 100_000, "{y} {last}");
        // a page of its own; the text goes on on the page it was on
        let d = prepared(&mut r, &format!("{text}\n\n![|page]({file})\n\n{text}\n"));
        assert_eq!((d.pages.len(), image(&d).0), (2, 1));
        assert!(lines(&d, 0).len() > lines(&d, 1).len());
        // `here` takes the text after it along, others let it fill the page
        let page = |r: &mut Renderer, place: &str, n: usize| {
            let d = prepared(r, &format!("{}![|{place}300x200]({file})\n\nAfterwards.\n", format!("{text}\n\n").repeat(n)));
            let after = (0..d.pages.len()).find(|p| lines_of(&d, *p).iter().any(|l| l.contains("Afterwards"))).unwrap();
            (image(&d).0, after)
        };
        let n = (1..40).find(|n| page(&mut r, "", *n) == (1, 0)).unwrap();
        assert_eq!(page(&mut r, "here ", n), (1, 1));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn images_are_centered_floats_with_a_label() {
        let Some(mut r) = diary() else { return };
        let pdf = std::env::temp_dir().join("mato test image.pdf");
        std::fs::write(&pdf, b"").unwrap();
        let img = |cap: &str| {
            Tree::Image(lit(cap), lit(pdf.to_str().unwrap()), Box::new(Tree::ImageSizeSpec(lit("200"), lit("120"))))
        };
        // text, empty paragraph (a blank line), the image, text
        let tree = cat(cat(cat(cat(*lit("Text."), para_break()), img("Drawing")), para_break()), *lit("Later."));
        let out = r.typeset(&tree);
        let s = r.style.clone();
        let (top, x) = (s.grid(4), s.left + (s.line_length() - 200 * PT) / 2);
        let placed = out.pages[0].marks.iter().any(|m| {
            matches!(m, Mark::Image { y, x: ix, w, h, path: Pic::File(p), .. }
                if (*y, *ix, *w, *h) == (top, x, 200 * PT, 120 * PT) && *p == pdf.canonicalize().unwrap().display().to_string())
        });
        assert!(placed, "no image at {top}, {x}");
        // label: 13647 below the image
        assert_eq!(at(&out, "Drawing").0, top + 120 * PT + LABEL_DROP);
        // (120000 + 3841 + 12000) / 13167 rounded up, plus one line
        assert_eq!(at(&out, "Later."), (s.grid(4 + 12), s.left + s.para_indent));
        // without a label one line less
        let tree = cat(cat(cat(cat(*lit("Text."), para_break()), img("")), para_break()), *lit("Later."));
        assert_eq!(at(&r.typeset(&tree), "Later."), (s.grid(4 + 11), s.left + s.para_indent));
    }

    #[test]
    fn a_drawing_keeps_its_proportions() {
        let Some(mut r) = diary() else { return };
        let dir = std::env::temp_dir().join(format!("mato-drawing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut size = |name: &str, svg: Option<(u32, u32)>, spec: Tree| {
            let (w, h) = svg.unwrap_or((200, 60));
            let text = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\"><rect width=\"9\" height=\"9\"/></svg>");
            let pdf = dir.join(format!("{name}.pdf"));
            std::fs::write(&pdf, crate::diagram::svg_to_pdf(&text, None).unwrap()).unwrap();
            if svg.is_some() {
                std::fs::write(dir.join(format!("{name}.svg")), text).unwrap();
            }
            let out = r.typeset(&Tree::Image(Box::new(Tree::Empty()), lit(pdf.to_str().unwrap()), Box::new(spec)));
            let found = out.pages[0].marks.iter().find_map(|m| if let Mark::Image { w, h, .. } = m { Some((*w, *h)) } else { None });
            found.unwrap()
        };
        let spec = |w: &str, h: &str| Tree::ImageSizeSpec(lit(w), lit(h));
        // a pixel is 3/4 of a point, a PDF's point a point
        assert_eq!(size("a", Some((200, 60)), Tree::Empty()), (150 * PT, 45 * PT));
        assert_eq!(size("b", None, Tree::Empty()), (200 * PT, 60 * PT));
        assert_eq!(size("c", Some((200, 60)), spec("100", "")), (100 * PT, 30 * PT));
        assert_eq!(size("d", Some((200, 60)), spec("", "30")), (100 * PT, 30 * PT));
        assert_eq!(size("e", Some((200, 60)), spec("50", "50")), (50 * PT, 50 * PT));
        // no wider than the line
        let (w, h) = size("f", Some((4000, 1000)), Tree::Empty());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!((w - 4 * h).abs() < 4 && w == r.style.line_length(), "{w} {h}");
    }

    #[test]
    fn commands_that_move_text() {
        let Some(mut r) = diary() else { return };
        let s = r.style.clone();
        let doc = |c: &str| cat(cat(cat(cat(*lit("First."), para_break()), Tree::PassThrough(c.into())), para_break()), *lit("Later."));
        // text on line 2, the empty paragraph's blank line, then the space
        for (c, n) in [("space 2", 6), ("space", 5), ("space -1", 3), (".SP 2v", 6), (".sp", 5), (".SP -1v", 3), (".hcode ä ä", 4)] {
            assert_eq!(at(&r.typeset(&doc(c)), "Later.").0, s.grid(n), "{c}");
            assert!(r.warnings.is_empty(), "{c}: {:?}", r.warnings);
        }
        for (c, line) in [("pagebreak", 0), (".NEWPAGE", 0), ("keep 40", 1)] {
            let out = r.typeset(&doc(c));
            let (page, y, ..) = find(&out, "Later.");
            assert_eq!((page, y), (1, s.grid(line)), "{c}");
        }
        r.typeset(&doc(".ft B"));
        assert!(r.warnings.is_empty(), "`lint` reports it: {:?}", r.warnings);
    }

    #[test]
    fn an_alert_has_one_bar_on_each_page() {
        let Some(mut r) = diary() else { return };
        let bars = |d: &Document| -> Vec<Vec<(i32, i32)>> {
            let of = |p: &Page| p.marks.iter().filter_map(|m| if let Mark::Image { y, w: BAR_WIDTH, h, .. } = m { Some((*y, *h)) } else { None }).collect();
            d.pages.iter().map(of).collect()
        };
        let d = prepared(&mut r, "> [!NOTE]\n> One.\n>\n> ```\n> Two\n> ```\n>\n> - Three\n");
        let (first, last) = (at(&d, "Hinweis").0, at(&d, "Three").0);
        assert_eq!(bars(&d), [[(first - r.style.size * 4 / 5, last - first + r.style.size * 4 / 5 + r.style.size / 4)]]);
        // a title never stands alone at the end of a page
        let lines = r.style.lines_per_page();
        for n in lines - 8..lines + 2 {
            for text in ["Word and\\\n> more\\\n> of it.".to_string(), "Word^(A note.) ".to_string() + &"and more ".repeat(20), "Word".to_string()] {
                let d = prepared(&mut r, &("x\\\n".repeat(n as usize) + "x\n\n> [!TIP]\n> " + &text + "\n"));
                assert_eq!(find(&d, "Tipp").0, find(&d, "Word").0, "{n} {text}");
                assert!(bars(&d).iter().all(|b| b.len() < 2), "{n}");
            }
        }
    }

    /// the elements as text: `H1 P(Link) L(LI(Lbl LBody(P)))`
    fn structure_of(d: &Document, i: usize) -> String {
        let e = &d.elements[i];
        let kids: Vec<String> = e.kids.iter().map(|k| structure_of(d, *k)).collect();
        if kids.is_empty() { e.kind.to_string() } else { format!("{}({})", e.kind, kids.join(" ")) }
    }

    #[test]
    fn the_document_has_a_structure() {
        let Some(mut r) = diary() else { return };
        let mut check = |text: &str, want: &str| {
            let d = prepared(&mut r, text);
            assert_eq!(structure_of(&d, 0), format!("Document({want})"), "{text}");
            // every element without others in it has a line or a picture
            let used: std::collections::HashSet<usize> = d.pages.iter().flat_map(|p| &p.marks).filter_map(|m| match m {
                Mark::Line { line, .. } => Some(line.tag),
                Mark::Image { tag, .. } => Some(*tag),
                _ => None,
            }).collect();
            for (i, e) in d.elements.iter().enumerate().filter(|(_, e)| e.kids.is_empty() && e.kind != "TD") {
                assert!(used.contains(&i), "nothing in {} {i}: {text}", e.kind);
            }
            d
        };
        check("# A\n\nText^(A note.) here.\n\n## B\n\n>(beside) More.\n", "H1 P Note H2 P Note");
        check("- a\n- b\n  - c\n\n1. d\n", "L(LI(Lbl LBody(P)) LI(Lbl LBody(P L(LI(Lbl LBody(P)))))) L(LI(Lbl LBody(P)))");
        check("> quoted\n>\n> - a\n\nText\n", "BlockQuote(P L(LI(Lbl LBody(P)))) P");
        check("> [!TIP]\n> a\n\nb\n", "Div(P P) P");
        check("a\\\nb\n\n```\nx\n\n  y z\n```\n", "P P(Code Code)");
        check("| a | b |\n|--|--|\n| 1^(n) |  |\n\n: Few/few/\n", "Table(Caption TR(TH TH) TR(TD TD)) Note");
        check("# A\n\n//toc\n\n## B\n", "H1 TOC(TOCI(Reference)) H2");
        let d = check("```pikchr\nbox \"in it\"\n```\n\n: What it is/x/\n", "Figure(Caption)");
        let e = d.elements.iter().find(|e| e.kind == "Figure").unwrap();
        assert_eq!(e.alt.as_deref(), Some("Figure 1: What it is: in it"));
        let d = check("- [x] done\n- [ ] open\n", "L(LI(Lbl LBody(P)) LI(Lbl LBody(P)))");
        let boxes: Vec<&str> = d.elements.iter().filter_map(|e| e.actual.as_deref()).collect();
        assert_eq!(boxes, ["\u{2611}", "\u{2610}"]);
    }

    #[test]
    fn lines_know_their_spaces() {
        let Some(mut r) = diary() else { return };
        let d = prepared(&mut r, "One 12 pages---and [figure #](#x) two.\n\n```\n  if (a)  b\n```\n");
        let text: Vec<String> = d.pages[0].marks.iter().filter_map(|m| if let Mark::Line { line, .. } = m { Some(line).filter(|l| l.tag > 0) } else { None }).map(|l| {
            let mut out = String::new();
            for (i, (_, g)) in l.glyphs.iter().enumerate() {
                let n: usize = l.spaces.iter().filter(|(at, _)| *at == i).map(|(_, n)| n).sum();
                out.push_str(&" ".repeat(n));
                out.push_str(d.fonts.text_of(g));
            }
            out
        }).collect();
        assert!(text[0].starts_with("One 12 pages\u{2014}and "), "{text:?}");
        assert_eq!(text.last().unwrap(), "  if (a)  b");
    }

    /// a PDF as text, with what is in its object streams after it
    fn with_packed(pdf: &[u8]) -> String {
        let mut out = String::from_utf8_lossy(pdf).into_owned();
        for at in memchr::memmem::find_iter(pdf, b"/Type /ObjStm") {
            let from = at + memchr::memmem::find(&pdf[at..], b"stream\n").unwrap() + 7;
            let len = memchr::memmem::find(&pdf[from..], b"\nendstream").unwrap();
            out.push_str(&String::from_utf8_lossy(&crate::pdf::unpacked(&pdf[from..from + len]).unwrap()));
        }
        out
    }

    #[test]
    fn bookmarks_and_document_info() {
        let Some(mut r) = diary() else { return };
        let meta = Tree::MetaDataBlock(Box::new(cat(
            Tree::MetaDataItem("title".into(), "Über (alles)".into()),
            Tree::MetaDataItem("author".into(), "A. Writer".into()),
        )));
        let heading = Tree::Heading(lit("Wörter"), 1, "here".into());
        let link = Tree::HyperRef(lit("link"), lit("https://www.example.org/"));
        let back = Tree::DocRef("here".into(), lit("up"));
        let tree = cat(cat(meta, heading), cat(cat(cat(*lit("See "), link), *lit(" and ")), back));
        let out = r.typeset(&tree);
        assert_eq!((out.title.as_deref(), out.author.as_deref()), (Some("Über (alles)"), Some("A. Writer")));
        let marked = out.pages[0]
            .marks
            .iter()
            .any(|m| matches!(m, Mark::Bookmark { name, title, level: 3, .. } if name == "here" && title == "Wörter"));
        assert!(marked, "no bookmark");
        assert_eq!(find(&out, "up").3[0].link.as_deref(), Some(&Link::Anchor("here".into())));

        let (pdf, warnings) = crate::pdf::write(&out).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let pdf = with_packed(&pdf);
        for part in ["/PageMode /UseOutlines", "/Title <FEFF00DC0062", "/Author (A. Writer)", "/A << /S /URI /URI (https://www.example.org/) >>", "/Dest /here"] {
            assert!(pdf.contains(part), "no {part}");
        }
        assert_eq!(pdf.matches("/Subtype /Link").count(), 2);
    }

    /// a document as `mato` prepares it, set
    fn prepared(r: &mut Renderer, text: &str) -> Document {
        prepared_with(r, text, &crate::config::Config::default())
    }

    fn prepared_with(r: &mut Renderer, text: &str, config: &crate::config::Config) -> Document {
        let mut t = crate::parser::Parser::parse(text).resolve();
        for p in [&mut crate::process::code_block::new(), &mut crate::process::numbering::new(config), &mut crate::process::index::new(), &mut crate::process::anchors::new(), &mut crate::process::figures::new(config), &mut crate::process::page_refs::new(false), &mut crate::process::canonicalize::new(true)] {
            t = p.process(t);
        }
        r.typeset(&t)
    }

    /// the text of a page's lines, those on the same height as one
    fn lines_of(d: &Document, page: usize) -> Vec<String> {
        let mut rows: std::collections::BTreeMap<i32, Vec<(i32, String)>> = Default::default();
        for m in &d.pages[page].marks {
            if let Mark::Line { y, x, line, .. } = m {
                let mut text: String = line.glyphs.iter().map(|(_, g)| d.fonts.text_of(g)).collect();
                if let Some((_, t)) = &line.actual {
                    text.clone_from(t);
                }
                rows.entry(*y).or_default().push((*x, text));
            }
        }
        rows.into_values()
            .map(|mut r| {
                r.sort_by_key(|(x, _)| *x);
                r.into_iter().map(|(_, t)| t).collect()
            })
            .collect()
    }

    #[test]
    fn page_numbers_are_those_of_the_pages() {
        let Some(mut r) = diary() else { return };
        // so many headings that the table itself takes more than a page
        let mut text = String::from("See [page #](#part-59) and [page #](#part-0).\n\n//toc\n\n//pagebreak\n\n");
        for i in 0..60 {
            text += &format!("# Part {i}\n\nText.\n\n//pagebreak\n\n");
        }
        let d = prepared(&mut r, &text);
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let page = |name: &str| d.pages.iter().position(|p| p.marks.iter().any(|m| matches!(m, Mark::Bookmark { name: n, .. } if n == name))).unwrap() + 1;
        assert!(page("part-0") > 2, "the table is no longer than a page");
        let all: Vec<String> = (0..page("part-0") - 1).flat_map(|p| lines_of(&d, p)).collect();
        let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
        assert!(all.iter().any(|l| l.starts_with("Seepage") && digits(l) == format!("{}{}", page("part-59"), page("part-0"))), "{all:?}");
        for i in [0, 7, 31, 59] {
            let want = format!("Part{i} {}", page(&format!("part-{i}")));
            assert!(all.contains(&want), "no {want:?} in {all:?}");
        }
    }

    #[test]
    fn an_index_has_the_pages_of_its_terms() {
        let Some(mut r) = diary() else { return };
        let mut text = String::new();
        r.style.index_columns = 1;
        // on pages 1, 3 to 5 and 7; in a word, a note, a heading, a ligature
        for (page, body) in ["#(= Satz)Der #(Satz) x", "leer", "auf#(= Satz) x", "x^(Im #(Satz).)", "## Vom #(Satz)\n\nx", "leer", "| a |\n|---|\n| #(= Satz) b |", "#(Stoff) #(= Stoff > fein)"].iter().enumerate() {
            text += &format!("{body}\n\nSeite {page}\n\n//pagebreak\n\n");
        }
        let d = prepared(&mut r, &(text + "//index\n"));
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let lines = lines_of(&d, d.pages.len() - 1);
        for want in ["Satz,1,3\u{2013}5,7", "Stoff,8", "fein,8"] {
            assert!(lines.iter().any(|l| l == want), "no {want:?} in {lines:?}");
        }
        let (_, _, stoff, _) = find(&d, "Stoff,");
        let (_, _, fein, _) = find(&d, "fein,");
        assert_eq!(fein - stoff, LIST_SHIFT);
    }

    /// a mark for the index must not move a letter
    /// where the lines of a page start, by column
    fn columns_of(d: &Document, page: usize) -> Vec<(i32, Vec<i32>)> {
        let mut out: Vec<(i32, Vec<i32>)> = Vec::new();
        for m in &d.pages[page].marks {
            if let Mark::Line { x, y, .. } = m {
                match out.iter_mut().find(|(c, _)| c == x) {
                    Some((_, ys)) => ys.push(*y),
                    None => out.push((*x, vec![*y])),
                }
            }
        }
        out
    }

    #[test]
    fn an_index_has_two_columns() {
        let Some(mut r) = diary() else { return };
        let text: String = (0..30).map(|i| format!("#(= wort{i:02} > unter) #(= wort{i:02})x\n\n")).collect();
        let d = prepared(&mut r, &(text + "//pagebreak\n\n//index\n"));
        assert_eq!(d.pages.len(), 2);
        let s = &r.style;
        let (left, right) = (s.left, s.left + s.column_width(2) + s.column_gap());
        let columns = columns_of(&d, 1);
        let of = |x: i32| &columns.iter().find(|(c, _)| *c == x).unwrap().1;
        assert_eq!((of(left).len(), of(right).len()), (30, 30));
        // as far below a heading as a list is
        let below = |r: &mut Renderer, what: &str| {
            let d = prepared(r, &format!("#(= wort)x\n\n## Register\n\n{what}\n"));
            at(&d, "wort").0
        };
        assert_eq!(below(&mut r, "//index"), below(&mut r, "- wort"));
        // no term below another starts a column
        let (_, _, x, _) = find(&d, "wort15,");
        assert_eq!(x, right);
    }

    #[test]
    fn columns_end_level() {
        let Some(mut r) = diary() else { return };
        let words = "Eine Zeile Text, die zu lang ist und umbrochen wird. ".repeat(6);
        let text = format!("Davor.\n\n//columns 2\n\n{words}\n\n{words}\n\n//columns 1\n\nDanach.\n");
        let d = prepared(&mut r, &text);
        assert_eq!(d.pages.len(), 1);
        let s = &r.style;
        let (left, right) = (s.left, s.left + s.column_width(2) + s.column_gap());
        let of = |x: i32| columns_of(&d, 0).into_iter().find(|(c, _)| *c == x).unwrap().1;
        let (mut a, b) = (of(left), of(right));
        // the text above and below, with a blank line each
        let after = a.pop().unwrap();
        let before = a.remove(0);
        assert_eq!(a[0], b[0]);
        assert!(a.len() == b.len() || a.len() == b.len() + 1, "{} and {} lines", a.len(), b.len());
        assert_eq!((a[0] - before, after - a[a.len() - 1]), (2 * s.leading, 2 * s.leading));
    }

    #[test]
    fn columns_go_on_over_pages() {
        let Some(mut r) = diary() else { return };
        let words = "Eine Zeile Text, die zu lang ist und umbrochen wird.^(Eine Note.) ".repeat(4);
        let text = format!("//columns 2\n\n{}\n\nEnde\n", format!("{words}\n\n").repeat(30));
        let d = prepared(&mut r, &text);
        assert!(d.pages.len() > 2);
        let s = &r.style;
        let (full, bottom) = (s.lines_per_page(), s.notes_end());
        for (i, page) in d.pages.iter().enumerate() {
            let mut at = std::collections::HashSet::new();
            for m in &page.marks {
                if let Mark::Line { x, y, line, .. } = m {
                    assert!(*y <= bottom.max(s.grid(full)) || line.glyphs.len() < 6, "page {i}: {y}");
                    assert!(at.insert((*x, *y)), "page {i}: two lines at {x}, {y}");
                }
            }
        }
        // every note is there, once
        let notes = d.pages.iter().map(|p| p.marks.iter().filter(|m| matches!(m, Mark::Line { line, .. } if line.glyphs.iter().any(|(_, g)| g.size < s.size))).count()).sum::<usize>();
        assert!(notes >= 120, "{notes}");
    }

    #[test]
    fn no_text_runs_over_the_caption_of_a_high_image() {
        let Some(mut r) = diary() else { return };
        let words = "Eine Zeile Text, die zu lang ist und umbrochen wird. ".repeat(12);
        let table = "| Kopfzeile | Zelle |\n|---|---|\n| Zelle eins | Zelle zwei drei |\n";
        let code = "```\nZeile eins im Code\n```\n";
        for (h, next) in (400..620).step_by(3).flat_map(|h| [(h, &words[..]), (h, table), (h, code)]) {
            let d = prepared(&mut r, &format!("{words}\n\n![Unterschrift|100x{h}](drawing.svg)\n\n{next}\n\n{words}\n"));
            let (page, y, ..) = find(&d, "Unterschrift");
            for m in &d.pages[page].marks {
                // (the page's number has its own place)
                if let Mark::Line { y: other, line, .. } = m {
                    assert!(line.glyphs.len() < 4 || *other == y && line.glyphs.len() == 12 || (*other < y && *other <= r.style.grid(r.style.lines_per_page())), "{h}: {other} and {y}");
                }
            }
        }
    }

    #[test]
    fn long_footnotes_leave_the_text_alone() {
        let words = "Eine Zeile Text, die zu lang ist und umbrochen wird. ".repeat(12);
        // a slide, and a page
        let slide = PageStyle { paper_width: 454_000, paper_height: 255_000, right: 54_000, bottom: 40_000, size: 16 * PT, leading: 20 * PT, ..PageStyle::diary() };
        for (style, sheet) in [("slide", slide), ("page", PageStyle::diary())] {
            let long = words.repeat(if style == "slide" { 3 } else { 14 });
            for text in [
                format!("{words}^({long})\n\n{words}\n\n# Neu\n\n{words}\n"),
                format!("//columns 3\n\n{words}^({long})\n\n{words}\n"),
            ] {
                let Ok(mut r) = new(sheet.clone()) else { return };
                let d = prepared(&mut r, &text);
                let s = r.style.clone();
                let mut notes = 0;
                for (i, page) in d.pages.iter().enumerate() {
                    // the lines of the notes and of the text, by where they begin
                    let mut at: std::collections::BTreeMap<i32, Vec<(i32, i32)>> = Default::default();
                    for m in &page.marks {
                        if let Mark::Line { y, x, line, .. } = m {
                            if let Some(size) = line.glyphs.iter().map(|(_, g)| g.size).max().filter(|_| line.glyphs.len() > 8) {
                                at.entry(*x).or_default().push((*y, size));
                                notes += usize::from(size == s.size - 2 * PT);
                            }
                        }
                    }
                    for lines in at.values_mut() {
                        lines.sort_unstable();
                        assert!(lines[0].0 >= s.grid(0) - s.leading, "{style} {i}: {lines:?}");
                        assert!(lines.windows(2).all(|l| l[1].0 - l[0].0 >= l[1].1), "{style} {i}: {lines:?}");
                    }
                }
                // all of it is there
                assert!(notes > s.lines_per_page() as usize, "{style}: {notes}");
            }
        }
    }

    #[test]
    fn a_long_footnote_waits_for_a_column_with_room() {
        let Some(mut r) = diary() else { return };
        let words = "Eine Zeile Text, die zu lang ist und umbrochen wird. ".repeat(3);
        let d = prepared(&mut r, &format!("Oben.\n\n//space 32\n\n//columns 3\n\n{words}^({}) {words}\n", words.repeat(3)));
        // it is not on the page whose columns have a few lines only
        assert!(d.pages.len() > 1);
        assert!(!d.pages[0].marks.iter().any(|m| matches!(m, Mark::Rule { len: FN_RULE, .. })));
        assert!(d.pages[1].marks.iter().any(|m| matches!(m, Mark::Rule { len: FN_RULE, .. })));
    }

    #[test]
    fn footnotes_around_columns_keep_their_order() {
        let Some(mut r) = diary() else { return };
        let words = "Eine Zeile Text, die zu lang ist und umbrochen wird. ".repeat(3);
        // short ones, and columns that fill the page, with the notes in the
        // right one only
        for (k, after) in [(2, true), (14, false)] {
            let mut text = format!("Davor.^(Note eins.)\n\n//columns 2\n\n{}", format!("{words}\n\n").repeat(k));
            text += &format!("{words}^(Note zwei.)\n\n{words}^(Note drei.)\n\n");
            if after {
                text += "//columns 1\n\nDanach.^(Note vier.)\n";
            }
            let d = prepared(&mut r, &text);
            let mut want = vec!["eins.", "zwei.", "drei."];
            want.extend(after.then_some("vier."));
            let places: Vec<(usize, i32)> = want.iter().map(|w| { let (page, y, ..) = find(&d, w); (page, y) }).collect();
            // (two and three may stand side by side)
            assert!(places[0] < places[1] && places[0] < places[2], "{places:?}");
            if after {
                assert!(places[3] > places[1] && places[3] > places[2], "{places:?}");
            }
            // no text reaches down to them
            for (i, page) in d.pages.iter().enumerate() {
                let rule = page.marks.iter().filter_map(|m| if let Mark::Rule { y, len: FN_RULE, .. } = m { Some(*y) } else { None }).min();
                let small = |l: &Line| l.glyphs.iter().all(|(_, g)| g.size < r.style.size);
                let text = page.marks.iter().filter_map(|m| if let Mark::Line { y, line, .. } = m { Some(*y).filter(|_| !small(line)) } else { None });
                if let Some(rule) = rule.filter(|_| i == places[0].0) {
                    let last = text.filter(|y| *y < r.style.notes_end()).max().unwrap();
                    assert!(last < rule, "page {i}: {last} and {rule}");
                }
            }
        }
    }

    #[test]
    fn a_page_break_leaves_the_columns_of_a_page() {
        let Some(mut r) = diary() else { return };
        let d = prepared(&mut r, "//columns 2\n\nEins.\n\n//pagebreak\n\nZwei.\n\n# Drei\n\nVier.\n");
        assert_eq!(d.pages.len(), 2);
        // the heading over the whole width ends them, the text after it has
        // them again
        let (y, x) = at(&d, "Vier.");
        assert_eq!((x, y > at(&d, "Zwei.").0), (r.style.left, true));
        let d = prepared(&mut r, "//columns 9\n\nEins.\n");
        assert_eq!((d.pages.len(), r.warnings.len()), (1, 1));
        let d = prepared(&mut r, "Eins.\n\n//columns 2\n\n//columns 1\n\nZwei.\n");
        assert_eq!(d.pages.len(), 1);
    }

    #[test]
    fn a_marked_word_is_set_like_any_other() {
        let Some(mut r) = diary() else { return };
        let mut lines = |text: &str| {
            let d = prepared(&mut r, text);
            let mut out = Vec::new();
            for m in &d.pages[0].marks {
                if let Mark::Line { y, x, line, .. } = m {
                    out.extend(line.glyphs.iter().map(|(gx, g)| (*y, x + line.x0 + gx, g.glyph)));
                }
            }
            out
        };
        let plain = "# Vom Stoff\n\nEine Schifffahrt \u{201e}auf\u{201c} dem Fluss, die so lange dauert, dass die Zeile dafür nicht ausreicht. AVA. Ja\n\nUnd Ende\n";
        let marked = "# Vom #(Stoff)\n\n#(= a)Eine #(Schifffahrt) \u{201e}#(auf)\u{201c} dem #(Fluss), die so #(= b) lange dauert, dass die Zeile da#(= c)für nicht ausreicht. AV#(= d)A. Ja#(= e)\n\nUnd #(Ende)\n\n//pagebreak\n\n//index\n";
        assert_eq!(lines(plain), lines(marked));
    }

    #[test]
    fn a_chapter_mark_goes_to_the_page_of_its_heading() {
        let Some(mut r) = diary() else { return };
        r.style.headings[0].new_page = true;
        for between in ["\n", "\n\n"] {
            let d = prepared(&mut r, &format!(">>(7){between}# One\n\nText.\n\n>>(8){between}# Two\n\nText.\n"));
            assert_eq!(d.pages.len(), 2);
            let page = |p: usize, c: &str| d.pages[p].marks.iter().filter(|m| matches!(m, Mark::Line { line, .. } | Mark::Under { line, .. } if line.glyphs.len() == 1 && d.fonts.text_of(&line.glyphs[0].1) == c)).count();
            assert_eq!([page(0, "7"), page(0, "8"), page(1, "7"), page(1, "8")], [2, 0, 0, 2]);
        }
    }

    /// a paragraph of that many lines: a word takes more than half of one
    fn verse(name: &str, n: usize) -> String {
        (1..=n).map(|i| format!("{name}{i}x{}\n", "0".repeat(40))).collect::<String>() + "\n"
    }

    fn page_with(d: &Document, text: &str) -> usize {
        (0..d.pages.len()).find(|p| lines_of(d, *p).iter().any(|l| l.replace(' ', "").contains(text))).unwrap_or_else(|| panic!("no {text}"))
    }

    fn line_y(d: &Document, start: &str) -> i32 {
        let of = |m: &Mark| if let Mark::Line { y, line, .. } = m { Some(*y).filter(|_| line.glyphs.iter().map(|(_, g)| d.fonts.text_of(g)).collect::<String>().starts_with(start)) } else { None };
        d.pages.iter().flat_map(|p| &p.marks).find_map(of).unwrap_or_else(|| panic!("no {start}"))
    }

    #[test]
    fn numbered_tables_move_to_where_there_is_room() {
        let Some(mut r) = diary() else { return };
        let full = r.style.lines_per_page() as usize;
        let rows: String = (1..=8).map(|n| format!("| row{n} | x |\n")).collect();
        let table = |name: &str| format!("| Kind | Word |\n|---|---|\n{rows}\n: Prices{name}\n\n");
        let text = |name: &str| verse("a", full - 8) + &table(name) + &verse("b", 3) + &table(&name.replace("one", "two")) + &verse("c", 20);
        let d = prepared(&mut r, &text("/one/"));
        // the text after it goes on, on the lines right below
        assert_eq!([page_with(&d, "b1x"), page_with(&d, "row1"), page_with(&d, "row8"), page_with(&d, "c20x")], [0, 1, 1, 1]);
        assert_eq!(line_y(&d, "b1x") - line_y(&d, &format!("a{}x", full - 8)), r.style.leading);
        let of = |t: &str| d.pages[1].marks.iter().filter_map(|m| if let Mark::Line { y, line, .. } = m { Some((*y, line.glyphs.iter().map(|(_, g)| d.fonts.text_of(g)).collect::<String>())) } else { None }).filter(|(_, l)| l.contains(t)).map(|(y, _)| y).collect::<Vec<_>>();
        // both, in their order, one below the other
        let (one, two) = (of("row1"), of("Table"));
        assert!(one.len() == 2 && two.len() == 2 && one[0] < two[1] && two[1] < one[1], "{one:?} {two:?}");
        // without a number it stays, and is divided
        let d = prepared(&mut r, &text(""));
        assert_eq!([page_with(&d, "row1"), page_with(&d, "row8")], [0, 1]);
    }

    #[test]
    fn tables_with_a_place() {
        let Some(mut r) = diary() else { return };
        let full = r.style.lines_per_page() as usize;
        let rows = |n: usize| (1..=n).map(|n| format!("| row{n} | x |\n")).collect::<String>();
        let table = |place: &str| format!("| Kind | Word |\n|---|---|\n{}\n: Prices/p/|{place}\n\n", rows(6));
        // above the text before it, and that a blank line below it
        let d = prepared(&mut r, &(verse("a", 5) + &table("top") + &verse("b", 5)));
        assert!(line_y(&d, "Table") < line_y(&d, "row6") && line_y(&d, "row6") < line_y(&d, "a1x"));
        let gap = line_y(&d, "a1x") - line_y(&d, "row6");
        assert!((r.style.leading..=2 * r.style.leading).contains(&gap), "{gap}");
        assert_eq!(line_y(&d, "b1x") - line_y(&d, "a5x"), r.style.leading);
        // below the text after it
        let d = prepared(&mut r, &(verse("a", 5) + &table("bottom") + &verse("b", 5)));
        assert!(d.pages.len() == 1 && line_y(&d, "Table") > line_y(&d, "b5x") + 5 * r.style.leading);
        // on the next page while the text fills this one; `here` takes it along
        for (place, b) in [("top", 0), ("bottom", 0), ("here", 1)] {
            let d = prepared(&mut r, &(verse("a", full - 4) + &table(place) + &verse("b", 2) + &verse("c", 20)));
            assert_eq!([page_with(&d, "b1x"), page_with(&d, "row1"), page_with(&d, "row6"), page_with(&d, "c20x")], [b, 1, 1, 1], "{place}");
        }
        let d = prepared(&mut r, &(verse("a", 5) + &table("page") + &verse("b", 5)));
        assert_eq!((d.pages.len(), page_with(&d, "row1"), page_with(&d, "b5x")), (2, 1, 0));
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        // too long: as without a place, and it says so
        let long = |place: &str| verse("a", 5) + &format!("| Kind | Word |\n|---|---|\n{}\n: Prices{place}\n\n", rows(full + 5)) + &verse("b", 5);
        let ys = |d: &Document| [line_y(d, "row1"), line_y(d, "b5x")];
        let plain = ys(&prepared(&mut r, &long("")));
        assert_eq!(ys(&prepared(&mut r, &long("|top"))), plain);
        assert!(r.warnings.len() == 1 && r.warnings[0].contains("'Prices' is too long"), "{:?}", r.warnings);
    }

    #[test]
    fn no_picture_is_higher_than_the_page() {
        let Some(mut r) = diary() else { return };
        let dir = std::env::temp_dir().join(format!("mato-high-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.pdf");
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='400'><rect width='100' height='400'/></svg>";
        std::fs::write(&file, crate::diagram::svg_to_pdf(svg, None).unwrap()).unwrap();
        let file = file.display();
        let bottom = r.style.grid(r.style.lines_per_page());
        for above in ["", "Some text.\n\n"] {
            for place in ["", "here ", "top ", "bottom ", "page ", "left "] {
                let d = prepared(&mut r, &format!("{above}![Cap|{place}90%]({file})\n\nAfterwards.\n"));
                let of = |m: &Mark| if let Mark::Image { y, w, h, path: Pic::File(_), .. } = m { Some((*y, *w, *h)) } else { None };
                let (y, w, h) = d.pages.iter().flat_map(|p| &p.marks).find_map(of).unwrap();
                assert!(y > 0 && y + h < bottom && line_y(&d, "Cap") <= bottom, "{above:?} {place:?} {y} {h} {bottom}");
                assert!((h - 4 * w).abs() < 8, "{w} {h}");
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn columns_end_above_what_is_at_the_bottom() {
        let Some(mut r) = diary() else { return };
        let words = "Some words that go on and on beside it or not, as it may be. ";
        let table = format!("| Kind | Word |\n|---|---|\n{}\n: Prices|bottom\n\n", (1..=8).map(|n| format!("| row{n} | x |\n")).collect::<String>());
        // (the second column's footnote moves the table up, beside the first)
        for n in 2..9 {
            let text = format!("{}\n\n", words.repeat(6));
            let d = prepared(&mut r, &format!("{table}//columns 2\n\n{}{words}^({})\n\n{}", text.repeat(n), words.repeat(9), text.repeat(3)));
            let top = line_y(&d, "Prices");
            let p = page_with(&d, "row1");
            let last = d.pages[p].marks.iter().filter_map(|m| if let Mark::Line { y, line, .. } = m { Some((*y, line.width)) } else { None }).filter(|(y, w)| *w > 60_000 && *y > top && *y < line_y(&d, "row8")).count();
            assert_eq!(last, 0, "{n}");
        }
    }

    #[test]
    fn no_line_of_a_paragraph_is_alone_on_a_page() {
        let Some(mut r) = diary() else { return };
        let full = r.style.lines_per_page() as usize;
        for above in full - 7..full {
            for count in 2..6 {
                let d = prepared(&mut r, &(verse("a", above) + &verse("b", count)));
                let on: Vec<usize> = (0..d.pages.len()).map(|p| lines_of(&d, p).iter().filter(|l| l.starts_with('b')).count()).collect();
                assert_eq!(on.iter().sum::<usize>(), count);
                assert!(!on.contains(&1), "{above} lines, then {count}: {on:?}");
            }
        }
        (r.style.orphans, r.style.widows) = (1, 1);
        let alone = (full - 7..full).any(|above| {
            let d = prepared(&mut r, &(verse("a", above) + &verse("b", 4)));
            lines_of(&d, 0).iter().filter(|l| l.starts_with('b')).count() == 1
        });
        assert!(alone);
    }

    #[test]
    fn a_footnote_stands_on_the_page_of_its_mark() {
        let Some(mut r) = diary() else { return };
        let full = r.style.lines_per_page() as usize;
        for at in 1..full + 6 {
            let text = verse("a", full + 6).replace(&format!("a{at}x"), &format!("a{at}^(The remark.)x"));
            let d = prepared(&mut r, &text);
            assert_eq!(page_with(&d, &format!("a{at}1x")), page_with(&d, "Theremark."), "line {at}");
        }
    }

    #[test]
    fn figures_and_tables_have_lists() {
        let Some(mut r) = diary() else { return };
        let table = "| A | B |\n|---|---|\n| 1 | 2 |\n\n";
        let d = prepared(&mut r, &format!("//tables\n\n//figures\n\n//pagebreak\n\n{table}: On *one*/one/\n\n//pagebreak\n\n{table}: Another/two/\n\n{table}: Nameless\n"));
        let list: Vec<String> = lines_of(&d, 0).iter().map(|l| l.replace([' ', '.', '\u{a0}'], "")).collect();
        assert!(list.iter().any(|l| l.starts_with("1Onone")) && list.iter().any(|l| l.starts_with("2Another")), "{list:?}");
        assert!(!list.iter().any(|l| l.contains("Table") || l.contains("Nameless")), "{list:?}");
    }

    #[test]
    fn the_chapter_stands_at_the_top_of_its_pages() {
        let Some(mut r) = diary() else { return };
        r.style.headings[0].new_page = true;
        let head = |level: u8, side: u8| MarginBox { top: true, side, content: vec![Content::Heading { level, except: level == 0 }], size: None, color: None };
        r.style.margin_boxes = Some(vec![head(0, 0), head(1, 2)]);
        let d = prepared(&mut r, "# One\n\n## Part\n\nText.\n\n//pagebreak\n\nMore.\n\n# Two\n\nText.\n\n//pagebreak\n\nEnd.\n");
        let heads: Vec<Vec<String>> = (0..4)
            .map(|p| d.pages[p].marks.iter().filter_map(|m| if let Mark::Line { y, line, .. } = m { (*y < r.style.top - r.style.leading).then(|| line.glyphs.iter().map(|(_, g)| d.fonts.text_of(g)).collect()) } else { None }).collect())
            .collect();
        assert_eq!(heads, [vec!["Part"], vec!["One", "Part"], vec![], vec!["Two"]]);
    }

    #[test]
    fn chapters_have_their_numbers_in_the_text_and_in_the_contents() {
        let Some(mut r) = diary() else { return };
        let config = crate::config::Config { numbering: crate::config::Numbering::Chapters, lang: "en".into(), ..crate::config::Config::default() };
        let more: String = (1..30).map(|n| format!("# Other {n}\n\n## Part\n\n")).collect();
        let text = format!("# Contents\n\n//toc\n\n//pagebreak\n\n# One\n\nSee [section #](#two), [page #](#two), [chapter #](#one).\n\n## Two\n\nText.\n\n{more}# Last {{-}}\n");
        let d = prepared_with(&mut r, &text, &config);
        let all: Vec<Vec<String>> = (0..d.pages.len()).map(|p| lines_of(&d, p)).collect();
        let squeezed: Vec<String> = all.iter().flatten().map(|l| l.replace(|c: char| c.is_whitespace(), "")).collect();
        let has = |s: &str| squeezed.iter().any(|l| l.to_lowercase() == s);
        assert!(has("chapter1") && has("one") && has("1.1two"), "{squeezed:?}");
        assert!(squeezed.iter().any(|l| l.starts_with("Seesection1.1,page") && l.ends_with("chapter1.")), "{squeezed:?}");
        assert!(!squeezed.iter().any(|l| l.contains("{-}")));
        // no chapter is the last line of a page of the contents
        let contents: Vec<_> = all.iter().take_while(|p| !p.iter().any(|l| l.starts_with("See"))).collect();
        assert!(contents.len() > 1);
        for page in &contents[..contents.len() - 1] {
            let last = page.iter().rfind(|l| l.contains("Other") || l.contains("Part")).expect("entries");
            assert!(last.contains("Part"), "{page:?}");
        }
    }

    #[test]
    fn a_table_of_contents_leads_to_its_headings() {
        let Some(mut r) = diary() else { return };
        let long = "A heading of so many words that it does not fit on one line of the table of contents, nor of the page";
        let d = prepared(&mut r, &format!("//toc\n\n# One\n\n## {long}\n\nText.\n"));
        let s = PageStyle::diary();
        let edge = s.left + s.line_length();
        let mut numbers = 0;
        for m in &d.pages[0].marks {
            let Mark::Line { x, line, .. } = m else { continue };
            let Some((_, g)) = line.glyphs.first() else { continue };
            if matches!(g.link.as_deref(), Some(Link::Anchor(_))) {
                assert!(g.color.is_none(), "an entry in the color of links");
                assert!(x + line.x0 + line.width <= edge + s.size / 2, "beyond the edge");
                numbers += i32::from(x + line.width == edge && d.fonts.text_of(g) == "1");
            }
        }
        assert_eq!(numbers, 2);
        let (_, _, one, _) = find(&d, "One");
        let (_, _, sub, _) = find(&d, "heading");
        assert!(sub > one + LIST_SHIFT, "the second level is not indented");
    }

    #[test]
    fn a_table_has_as_much_space_below_as_above() {
        let Some(mut r) = diary() else { return };
        let line = r.style.leading;
        let table = "| Name | Much |\n|---|---:|\n| x | 12 |\n\n";
        let d = prepared(&mut r, &format!("Before.\n\n{table}After.\n\n### Head\n\n{table}- item\n"));
        let bars: Vec<i32> = d.pages[0].marks.iter().filter_map(|m| if let Mark::Image { y, .. } = m { Some(*y) } else { None }).collect();
        let y = |w: &str| find(&d, w).1;
        assert_eq!(bars.len(), 6);
        let (above, below) = (bars[0] - y("Before."), y("After.") - r.style.size * 73 / 100 - bars[2]);
        assert!((above - below).abs() < PT, "{above} {below}");
        // below a heading one blank line, not two
        let heads: Vec<i32> = d.pages[0].marks.iter().filter_map(|m| if let Mark::Line { y, line, .. } = m { (line.width > 0).then_some(*y) } else { None }).collect();
        let head = heads.iter().position(|&h| h == y("Head")).unwrap();
        let gap = heads.iter().copied().filter(|&h| h > heads[head]).min().unwrap() - heads[head];
        assert!(gap > line && gap < 2 * line, "{gap}");
    }

    #[test]
    fn code_has_as_much_space_below_as_above() {
        let Some(mut r) = diary() else { return };
        let line = r.style.leading;
        let d = prepared(&mut r, "Before.\n\n```\nfirst\nlast\n```\n\nAfter.\n");
        let y = |t: &str| find(&d, t).1;
        assert_eq!((y("first") - y("Before."), y("After.") - y("last")), (2 * line, 2 * line));
    }

    #[test]
    fn one_blank_line_below_a_heading() {
        let Some(mut r) = diary() else { return };
        let line = r.style.leading;
        for (what, most) in [("Text here.", 2), ("```\nText here.\n```", 3), ("> Text here.", 2)] {
            let d = prepared(&mut r, &format!("Before.\n\n### Head\n\n{what}\n"));
            let gap = find(&d, "Texthere.").1 - find(&d, "Head").1;
            assert!(gap > line && gap <= most * line + line / 5, "{what}: {gap}");
        }
        let d = prepared(&mut r, "Before.\n\n### Head\n\n```pikchr\nbox \"in\"\n```\n");
        let top = d.pages[0].marks.iter().find_map(|m| if let Mark::Image { y, .. } = m { Some(*y) } else { None }).unwrap();
        let gap = top - find(&d, "Head").1;
        assert!(gap > line && gap < line * 5 / 2, "diagram: {gap}");
    }

    #[test]
    fn a_table_has_its_caption_above() {
        let Some(mut r) = diary() else { return };
        let long = "a caption of so many words that it cannot stand on one line of this small page and goes on with another";
        let d = prepared(&mut r, &format!("See [page #](#t).\n\n//pagebreak\n\n| Name | Much |\n|---|---:|\n| x | 12 |\n\n: {long}/t/\n\nAfter.\n"));
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        assert!(lines_of(&d, 0)[0].starts_with("Seepage") && lines_of(&d, 0)[0].contains('2'), "{:?}", lines_of(&d, 0));
        let ((p, first), (_, last), (_, head), (_, after)) = {
            let y = |w: &str| { let (p, y, ..) = find(&d, w); (p, y) };
            (y("caption"), y("another"), y("Name"), y("After"))
        };
        assert!(p == 1 && first < last && last < head && head < after, "{first} {last} {head} {after}");
        assert!(d.pages[1].marks.iter().any(|m| matches!(m, Mark::Bookmark { name, level: 0, .. } if name == "t")));
    }

    #[test]
    fn a_diagram_has_its_caption_below() {
        let Some(mut r) = diary() else { return };
        let d = prepared(&mut r, "```pikchr\nbox \"inside\"\n```\n\n: Outside/d/\n\nAfter.\n");
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let y = |w: &str| find(&d, w).1;
        assert!(y("Outside") < y("After"), "{} {}", y("Outside"), y("After"));
        assert!(d.pages[0].marks.iter().any(|m| matches!(m, Mark::Bookmark { name, .. } if name == "d")));
    }

    #[test]
    fn a_reference_in_a_note_counts() {
        let Some(mut r) = diary() else { return };
        let d = prepared(&mut r, "Text^(See [page #](#b).) more.\n\n//pagebreak\n\n# B\n\nText.\n");
        assert!(lines_of(&d, 0).iter().any(|l| l.contains("Seepage\u{a0}2.") || l.contains("Seepage2.")), "{:?}", lines_of(&d, 0));
    }

    #[test]
    fn long_formulas_go_on_in_the_next_line() {
        let Some(mut r) = diary() else { return };
        if crate::fallback::math(None).is_none() {
            return;
        }
        let long = format!("y = {}", vec!["\\alpha\\beta\\gamma\\delta\\epsilon\\zeta"; 14].join(" + "));
        let d = prepared(&mut r, &format!("$${long}$$\n\nand\n\n$$\\begin{{align}} a &= b \\label{{p}} \\\\ c &= d \\label{{q}} \\end{{align}}$$\n\n$\\color{{red}} z$\n"));
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let m = formula(&d, &long);
        let rises: std::collections::BTreeSet<i32> = m.glyphs.iter().map(|(_, g)| g.rise).collect();
        assert!(rises.len() > 1 && m.glyphs.iter().all(|(_, g)| g.size == m.glyphs[0].1.size), "{rises:?}");
        // the lines after the first start behind the sign, all alike
        let start = |rise: i32| m.glyphs.iter().filter(|(_, g)| g.rise == rise).map(|g| g.0).min().unwrap();
        let starts: std::collections::BTreeSet<i32> = rises.iter().skip(1).map(|r| start(*r)).collect();
        assert!(starts.len() == 1 && *starts.first().unwrap() > start(*rises.first().unwrap()), "{starts:?}");
        // a number for each line, on its baseline
        let set = find(&d, "\\begin{align} a &= b \\label{p} \\\\ c &= d \\label{q} \\end{align}").3[0].math().cloned().unwrap();
        assert_eq!(at(&d, "(2)").0 - at(&d, "(1)").0, set.rows[1] - set.rows[0]);
        assert_eq!(formula(&d, "\\color{red} z").glyphs[0].1.color, Some((65535, 0, 0)));
    }

    #[test]
    fn colors() {
        let s = PageStyle::diary();
        assert_eq!(s.color("mdr"), Some((42662, 11822, 17476)));
        assert_eq!(s.color("lightgrey"), Some((61166, 61166, 61166)));
    }

    /// the formula that is set for `tex`, and the size of its letters
    fn formula(d: &Document, tex: &str) -> Rc<math::Setting> {
        find(d, tex).3[0].math().cloned().unwrap()
    }

    #[test]
    fn formulas_are_set() {
        let Some(mut r) = diary() else { return };
        if crate::fallback::math(None).is_none() {
            return;
        }
        let d = prepared(&mut r, "Text $x^2$ and\n\n$$\\frac{a}{b}$$/f/\n\nin [(#)](#f), $\\sqrt{y}$, $\\left(\\frac{\\frac12}{3}\\right)$ and $-1$ $a-1$.\n");
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        // the exponent stands higher and is smaller
        let m = formula(&d, "x^2");
        assert!(m.glyphs[1].1.rise < 0 && m.glyphs[1].1.size < m.glyphs[0].1.size && m.glyphs[1].0 > 0, "{m:?}");
        // one above the other, with a line between them, in the middle of the page
        let m = formula(&d, "\\frac{a}{b}");
        let [rx, ry, rw, rh] = m.rules[0].0;
        assert!(m.glyphs[0].1.rise < ry && m.glyphs[1].1.rise > ry + rh && rx >= 0 && rx + rw <= m.w, "{m:?}");
        assert!(at(&d, "(1)").0 > at(&d, "\\frac{a}{b}").0 || at(&d, "(1)").0 == at(&d, "\\frac{a}{b}").0);
        // a root covers what is under it
        let m = formula(&d, "\\sqrt{y}");
        assert!(m.rules.len() == 1 && -m.rules[0].0[1] > 0 && m.h >= -m.rules[0].0[1], "{m:?}");
        // brackets grow; a minus before a number has no space after it
        let m = formula(&d, "\\left(\\frac{\\frac12}{3}\\right)");
        assert!(m.h + m.d > 12_000, "{m:?}");
        let gap = |m: &math::Setting, i: usize| m.glyphs[i + 1].0 - m.glyphs[i].0 - m.glyphs[i].1.w;
        assert_eq!(gap(&formula(&d, "-1"), 0), 0);
        let texts = lines_of(&d, 0).join(" ");
        assert!(texts.contains("a-1"), "{texts}");
    }
}
