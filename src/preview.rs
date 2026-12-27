//! the pages of a document as pictures for a browser (SVG), drawn from the
//! same `typeset::Document` as the PDF: every glyph's outline in its place,
//! the text unseen on top of it, so that a browser can find and copy it,
//! and the links. `mato serve` shows them.
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::hash::Hasher as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::font::Fnv;
use crate::typeset::{Document, Line, Link, Mark, PGlyph, Page, Pic, Rgb, Seg, Setting, Shape, PT};

/// the pages, and the pictures on them
#[derive(Debug, Default, Clone)]
pub struct Preview {
    pub title: Option<String>,
    /// width and height in points
    pub size: (f64, f64),
    pub pages: Vec<Sheet>,
    /// by the names the pages have for them, `file/NAME`
    pub files: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Sheet {
    /// another one as soon as anything on the page is
    pub name: String,
    pub svg: String,
}

/// stands for the page's name in what its glyphs are called, until it has one
const NAME: char = '\u{1}';

/// makes pages, and keeps the outlines of the glyphs for the next time
#[derive(Default)]
pub struct Previewer {
    /// font files as they are
    data: HashMap<PathBuf, Option<Vec<u8>>>,
    /// by file, face and glyph: a path, a thousandth of an em to the unit
    outlines: HashMap<PathBuf, HashMap<(u32, u16), Rc<str>>>,
}

/// where the names in the document are: page, and height on it
type Places<'a> = HashMap<&'a str, (usize, i32)>;

impl Previewer {
    pub fn preview(&mut self, doc: &Document) -> Preview {
        let mut places = Places::new();
        for (n, p) in doc.pages.iter().enumerate() {
            for m in &p.marks {
                if let Mark::Bookmark { y, name, .. } = m {
                    places.entry(name).or_insert((n, *y));
                }
            }
        }
        let mut out = Preview { title: doc.title.clone(), size: (pt(doc.width), pt(doc.height)), ..Preview::default() };
        for p in &doc.pages {
            let mut d = Drawing { by: self, doc, places: &places, files: &mut out.files, glyphs: HashMap::new(), defs: String::new(), under: String::new(), graphics: String::new(), text: String::new(), links: String::new() };
            let svg = d.page(p);
            let mut h = Fnv::default();
            h.write(svg.as_bytes());
            let name = format!("{:016x}", h.finish());
            out.pages.push(Sheet { svg: svg.replace(NAME, &name), name });
        }
        out
    }

    fn outline(&mut self, file: &Path, index: u32, glyph: u16) -> Rc<str> {
        if let Some(o) = self.outlines.get(file).and_then(|f| f.get(&(index, glyph))) {
            return o.clone();
        }
        if !self.data.contains_key(file) {
            self.data.insert(file.into(), std::fs::read(file).ok());
        }
        let mut path = Outline { k: 1.0, d: String::new() };
        if let Some(face) = self.data[file].as_ref().and_then(|d| ttf_parser::Face::parse(d, index).ok()) {
            path.k = 1000.0 / f32::from(face.units_per_em());
            face.outline_glyph(ttf_parser::GlyphId(glyph), &mut path);
        }
        let d: Rc<str> = path.d.into();
        self.outlines.entry(file.into()).or_default().insert((index, glyph), d.clone());
        d
    }
}

/// a glyph's outline as SVG has it, y down
struct Outline {
    k: f32,
    d: String,
}

impl Outline {
    fn put(&mut self, c: char, points: &[f32]) {
        self.d.push(c);
        for (i, v) in points.iter().enumerate() {
            let v = (v * if i % 2 == 0 { self.k } else { -self.k }).round() as i32;
            if i > 0 && v >= 0 {
                self.d.push(' ');
            }
            let _ = write!(self.d, "{v}");
        }
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.put('M', &[x, y]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.put('L', &[x, y]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.put('Q', &[x1, y1, x, y]);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.put('C', &[x1, y1, x2, y2, x, y]);
    }
    fn close(&mut self) {
        self.d.push('Z');
    }
}

fn pt(v: i32) -> f64 {
    f64::from(v) / f64::from(PT)
}

/// a length in points, as short as it gets
fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn len(v: i32) -> String {
    num(pt(v))
}

fn hex((r, g, b): Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", r >> 8, g >> 8, b >> 8)
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c < ' ' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// glyphs that need the same from a `<g>`: size, stretch, color, baseline
type Run = (i32, i32, Option<Rgb>, i32);

/// a page being drawn
struct Drawing<'a> {
    by: &'a mut Previewer,
    doc: &'a Document,
    places: &'a Places<'a>,
    files: &'a mut BTreeMap<String, PathBuf>,
    /// by font and glyph
    glyphs: HashMap<(usize, usize), usize>,
    defs: String,
    /// in drawing order
    under: String,
    graphics: String,
    text: String,
    links: String,
}

impl Drawing<'_> {
    fn page(&mut self, p: &Page) -> String {
        for m in &p.marks {
            match m {
                Mark::Line { y, x, line, color } => self.line(*y, *x, line, *color),
                Mark::Under { y, x, line, color } => {
                    std::mem::swap(&mut self.text, &mut self.under);
                    self.line(*y, *x, line, *color);
                    std::mem::swap(&mut self.text, &mut self.under);
                }
                Mark::Rule { y, x, len: l, thickness } => {
                    let _ = write!(self.graphics, "<path d=\"M{} {}h{}\" stroke=\"#000\" stroke-width=\"{}\"/>", len(*x), len(*y), len(*l), len(*thickness));
                }
                Mark::Bookmark { .. } => {}
                Mark::Link { y, x, w, h, link, .. } => self.area(link, [*x, *y, *w, *h]),
                Mark::Image { y, x, w, h, path: Pic::File(path), .. } => self.picture(path, [*x, *y, *w, *h]),
                Mark::Image { y, x, path: Pic::Drawing(d), .. } => {
                    for sh in &d.shapes {
                        shape(&mut self.graphics, sh, *x, *y);
                    }
                    for l in &d.labels {
                        if let Some((deg, cx, cy)) = l.rotate {
                            let _ = write!(self.text, "<g transform=\"rotate({} {} {})\">", num(-deg), len(x + cx), len(y + cy));
                        }
                        self.line(y + l.y, x + l.x, &l.line, l.color);
                        if l.rotate.is_some() {
                            self.text.push_str("</g>");
                        }
                    }
                }
            }
        }
        let mut over = String::new();
        for sh in &p.overlay {
            shape(&mut over, sh, 0, 0);
        }
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\"><defs>{}</defs>{}{}{}{over}{}</svg>",
            len(self.doc.width),
            len(self.doc.height),
            self.defs,
            self.under,
            self.graphics,
            self.text,
            self.links
        )
    }

    fn line(&mut self, y: i32, x: i32, line: &Line, color: Option<Rgb>) {
        let base = x + line.x0;
        let fonts = &self.doc.fonts;
        let scaled = |w: i32| w + (i64::from(w) * i64::from(line.expand) / 100_000) as i32;
        let mut run: Option<Run> = None;
        let mut spaces = line.spaces.iter().copied().peekable();
        let mut says = String::new();
        // a link, where it begins and ends
        let mut link: Option<(&Rc<Link>, i32, i32, i32)> = None;
        for (i, (gx, g)) in line.glyphs.iter().enumerate() {
            let gx = base + gx;
            while spaces.next_if(|(at, _)| *at <= i).is_some() {
                says.push(' ');
            }
            match &line.actual {
                Some((n, text)) if i < *n => {
                    if i == 0 {
                        says.push_str(text);
                    }
                }
                _ => says.push_str(fonts.text_of(g)),
            }
            match (&mut link, &g.link) {
                (Some((l, _, end, size)), Some(m)) if Rc::ptr_eq(l, m) => (*end, *size) = (gx + scaled(g.w), (*size).max(g.size)),
                (open, l) => {
                    let ended = std::mem::replace(open, l.as_ref().map(|l| (l, gx, gx + scaled(g.w), g.size)));
                    self.link(ended, y);
                }
            }
            let own = g.color.or(color);
            if let Some(m) = g.math() {
                self.end(&mut run);
                self.formula(m, gx, y, line.expand, own);
            } else if fonts.get(g.font).pictures {
                self.end(&mut run);
                self.emoji(g, gx, y);
            } else {
                self.glyph(&mut run, g, gx, y, line.expand, own);
            }
        }
        self.end(&mut run);
        self.link(link, y);
        let says = says.trim();
        if let (Some((x0, first)), Some((x1, last))) = (line.glyphs.first(), line.glyphs.last()) {
            let w = x1 + scaled(last.w) - x0;
            if !says.is_empty() && w > 0 {
                let _ = write!(
                    self.text,
                    "<text x=\"{}\" y=\"{}\" font-size=\"{}\" textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\">{}</text>",
                    len(base + x0),
                    len(y),
                    len(first.size),
                    len(w),
                    escaped(says)
                );
            }
        }
    }

    /// a glyph whose origin is at (x, y), `rise` below it
    fn glyph(&mut self, run: &mut Option<Run>, g: &PGlyph, x: i32, y: i32, expand: i32, color: Option<Rgb>) {
        let Some(n) = self.outline(g) else { return };
        let want = (g.size, expand, color, y + g.rise);
        let k = pt(g.size) / 1000.0;
        let kx = k * f64::from(100_000 + expand) / 100_000.0;
        if *run != Some(want) {
            self.end(run);
            let _ = write!(self.text, "<g transform=\"matrix({kx:.6} 0 0 {k:.6} 0 {})\"", len(y + g.rise));
            if let Some(c) = color {
                let _ = write!(self.text, " fill=\"{}\"", hex(c));
            }
            self.text.push('>');
            *run = Some(want);
        }
        let _ = write!(self.text, "<use href=\"#{NAME}-{n}\" x=\"{}\"/>", (pt(x) / kx).round());
    }

    fn end(&mut self, run: &mut Option<Run>) {
        if run.take().is_some() {
            self.text.push_str("</g>");
        }
    }

    /// a glyph's number on the page; None: there is nothing to see of it
    fn outline(&mut self, g: &PGlyph) -> Option<usize> {
        let new = self.glyphs.len() + 1;
        let n = match self.glyphs.entry((g.font, g.glyph)) {
            std::collections::hash_map::Entry::Occupied(e) => *e.get(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let font = self.doc.fonts.get(g.font);
                let d = self.by.outline(&font.file, font.index, font.glyphs[g.glyph].id);
                let n = if d.is_empty() { 0 } else { new };
                if n > 0 {
                    let _ = write!(self.defs, "<path id=\"{NAME}-{n}\" d=\"{d}\"/>");
                }
                *e.insert(n)
            }
        };
        (n > 0).then_some(n)
    }

    fn formula(&mut self, m: &Setting, x: i32, y: i32, expand: i32, color: Option<Rgb>) {
        let scaled = |v: i32| v + (i64::from(v) * i64::from(expand) / 100_000) as i32;
        let mut run = None;
        for (gx, g) in &m.glyphs {
            self.glyph(&mut run, g, x + scaled(*gx), y, expand, g.color.or(color));
        }
        self.end(&mut run);
        let text = color.unwrap_or((0, 0, 0));
        for &([rx, ry, w, h], own) in &m.rules {
            shape(&mut self.text, &Shape::rect(0, 0, scaled(w), h, own.unwrap_or(text)), x + scaled(rx), y + ry);
        }
        for &([ax, ay, bx, by], width, own) in &m.strokes {
            let stroke = crate::typeset::Stroke { color: own.unwrap_or(text), width, dash: None, round: false };
            let path = vec![Seg::M(0, 0), Seg::L(scaled(bx - ax), by - ay)];
            shape(&mut self.text, &Shape { fill: None, stroke: Some(stroke), path }, x + scaled(ax), y + ay);
        }
    }

    /// a glyph of a color font, as its picture
    fn emoji(&mut self, g: &PGlyph, x: i32, y: i32) {
        let font = self.doc.fonts.get(g.font);
        let Ok(p) = crate::fallback::picture(font, font.glyphs[g.glyph].id) else { return };
        let [dx, up, w, h] = p.at.map(|v| (i64::from(v) * i64::from(g.size) / 1000) as i32);
        self.picture(&p.path, [x + dx, y + g.rise - up - h, w, h]);
    }

    /// a file, which is a PDF; browsers want what it was made of
    fn picture(&mut self, pdf: &str, [x, y, w, h]: [i32; 4]) {
        let place = format!("x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"", len(x), len(y), len(w), len(h));
        let Some(file) = shown(Path::new(pdf)) else {
            let name = Path::new(pdf).file_name().unwrap_or_default().to_string_lossy();
            let _ = write!(self.graphics, "<rect {place} fill=\"#eee\" stroke=\"#aaa\"/><text class=\"seen\" x=\"{}\" y=\"{}\" font-size=\"9\">{}</text>", len(x + 6 * PT), len(y + 14 * PT), escaped(&name));
            return;
        };
        let name = name(&file);
        let _ = write!(self.graphics, "<image {place} preserveAspectRatio=\"none\" href=\"file/{name}\"/>");
        self.files.insert(name, file);
    }

    /// the area of a link's part on a line
    fn link(&mut self, part: Option<(&Rc<Link>, i32, i32, i32)>, y: i32) {
        let Some((link, from, to, size)) = part else { return };
        self.area(link, [from, y - size * 9 / 10, to - from, size * 13 / 10]);
    }

    /// `at`: left, top, width and height
    fn area(&mut self, link: &Link, at: [i32; 4]) {
        let target = match link {
            Link::Url(u) if ["https://", "http://", "mailto:"].iter().any(|s| u.starts_with(s)) => format!("href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\"", escaped(u)),
            Link::Url(_) => return,
            Link::Anchor(a) => match self.places.get(a.as_str()) {
                Some((page, y)) => format!("href=\"#{}-{}\"", page + 1, pt(*y).round()),
                None => return,
            },
        };
        let _ = write!(self.links, "<a {target}><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></a>", len(at[0]), len(at[1]), len(at[2]), len(at[3]));
    }
}

fn shape(out: &mut String, sh: &Shape, x: i32, y: i32) {
    out.push_str("<path d=\"");
    for seg in &sh.path {
        let (c, points): (char, &[i32]) = match seg {
            Seg::M(a, b) => ('M', &[*a, *b]),
            Seg::L(a, b) => ('L', &[*a, *b]),
            Seg::C(c) => ('C', c),
            Seg::Z => ('Z', &[]),
        };
        out.push(c);
        for (i, xy) in points.chunks_exact(2).enumerate() {
            let _ = write!(out, "{}{} {}", if i > 0 { " " } else { "" }, len(x + xy[0]), len(y + xy[1]));
        }
    }
    let _ = write!(out, "\" fill=\"{}\"", sh.fill.map_or_else(|| "none".into(), hex));
    if let Some(s) = &sh.stroke {
        let _ = write!(out, " stroke=\"{}\" stroke-width=\"{}\"", hex(s.color), len(s.width));
        if let Some((on, off)) = s.dash {
            let _ = write!(out, " stroke-dasharray=\"{} {}\"", len(on), len(off));
        }
        if s.round {
            out.push_str(" stroke-linejoin=\"round\"");
        }
    }
    out.push_str("/>");
}

/// what a file is and when it was written
fn name(file: &Path) -> String {
    let mut h = Fnv::default();
    h.write(file.as_os_str().as_encoded_bytes());
    if let Some(t) = file.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
        h.write(&t.as_nanos().to_le_bytes());
    }
    format!("{:016x}", h.finish())
}

/// a file with the same picture as a PDF that browsers can show: the photo
/// or SVG that it was made of, else one that poppler's `pdftocairo` makes
fn shown(pdf: &Path) -> Option<PathBuf> {
    if let Some(p) = crate::raster::source(pdf) {
        return Some(p);
    }
    let svg = pdf.with_extension("svg");
    if crate::raster::newer(pdf, &svg) {
        return Some(svg);
    }
    let dir = crate::bincache::dir().unwrap_or_else(std::env::temp_dir);
    let stem = dir.join(format!("{}.preview", name(pdf)));
    let png = PathBuf::from(format!("{}.png", stem.display()));
    if !png.exists() {
        let tool = crate::find_in_path("pdftocairo")?;
        std::fs::create_dir_all(&dir).ok()?;
        let made = std::process::Command::new(tool).args(["-png", "-singlefile", "-transp", "-r", "200", "-f", "1", "-l", "1"]).arg(pdf).arg(&stem).stderr(std::process::Stdio::null()).status().ok()?;
        if !made.success() {
            return None;
        }
    }
    png.exists().then_some(png)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topdf::Job;

    /// (None: mato's fonts are not installed)
    fn of(text: &str) -> Option<Preview> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("mato-preview-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.md");
        std::fs::write(&file, text).unwrap();
        let job = Job { input: file.display().to_string(), no_style: true, ..Job::default() };
        let p = job.preview(&mut Previewer::default());
        std::fs::remove_dir_all(&dir).unwrap();
        match p {
            Err(e) if e.contains("mato fonts install") => None,
            p => Some(p.unwrap().0),
        }
    }

    #[test]
    fn what_a_page_has() {
        let Some(p) = of("# One\n\nSee [there](#two), [a <site>](https://example.org/?a=1&b=2) and [no](javascript:alert(1)). x < y & z $\\frac{a}{b}$\n\n# Two\n\nEnd.\n") else { return };
        let all: String = p.pages.iter().map(|p| p.svg.as_str()).collect();
        assert!(all.contains("href=\"https://example.org/?a=1&amp;b=2\" target=\"_blank\""), "{all}");
        assert!(all.contains("<a href=\"#"), "{all}");
        assert!(all.contains("x &lt; y &amp; z") && !all.contains("javascript:") && !all.contains(NAME));
        // every glyph used is there
        for used in all.split("<use href=\"#").skip(1).filter_map(|s| s.split('"').next()) {
            assert!(all.contains(&format!("id=\"{used}\"")), "{used}");
        }
    }

    #[test]
    fn only_a_page_that_changed_has_another_name() {
        let text = |s: &str| format!("One.\n\n***\n\n{}\n\n{s}\n", "Many words go here. ".repeat(900));
        let (Some(a), Some(b)) = (of(&text("End.")), of(&text("Finis."))) else { return };
        assert!(a.pages.len() > 2 && a.pages.len() == b.pages.len());
        let changed: Vec<bool> = a.pages.iter().zip(&b.pages).map(|(a, b)| a.name != b.name).collect();
        assert_eq!(changed.iter().filter(|c| **c).count(), 1, "{changed:?}");
        assert!(changed.last().unwrap());
    }

    #[test]
    fn short_numbers() {
        assert_eq!([12.5, 3.0, -0.0001, 100.0].map(num), ["12.5", "3", "0", "100"]);
    }
}
