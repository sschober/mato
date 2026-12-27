//! writes a typeset document (`mato::typeset::Document`) as PDF/A: the
//! fonts embedded with only the glyphs used, links, bookmarks and
//! document info, the first pages of other PDFs as pictures.

mod document;
mod fixpoint;
mod navigation;
mod reader;
mod tags;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::rc::Rc;

use crate::font::Font;
use crate::typeset::{Document, Line, Link, Mark, PGlyph, Page, Pic, Rgb, Seg, Shape, PT};
pub(crate) use document::compress;
use fixpoint::FixPoint;
use navigation::{fmt_milli, pdf_name, text_plain, text_string, Dest, Outline};
use tags::Tags;

/// the size of a PDF's first page, for a picture
pub fn picture_size(path: &str) -> Option<(f64, f64)> {
    let (_, b) = reader::embed_first_page(&mut document::Document::default(), path).ok()?;
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    (w > 0.0 && h > 0.0).then_some((w, h))
}

/// data as it was before `compress`
#[cfg(test)]
pub(crate) fn unpacked(data: &[u8]) -> Result<Vec<u8>, String> {
    document::decompress(data)
}

/// a link's area reaches this much beyond its text on every side
const LINK_PAD: i32 = 2 * PT;

/// a font of the document
struct FontState {
    /// its number in the PDF
    font: usize,
    /// the font's glyph numbers to those of the subset, which are the
    /// codes in the text; numbered as they are first used
    remap: subsetter::GlyphRemapper,
    /// by code: width (thousandths of an em) and text (UTF-16BE, hex)
    widths: BTreeMap<u16, i16>,
    text: BTreeMap<u16, String>,
    /// by the font's glyph number: the code and the width of those used
    codes: Vec<Option<document::Code>>,
}

struct Writer<'a> {
    src: &'a Document,
    out: document::Document,
    /// the page being written, and its number in the document
    page: usize,
    /// by the document's font number
    fonts: BTreeMap<usize, FontState>,
    /// the fonts' numbers on the page
    page_fonts: HashMap<usize, usize>,
    /// what is selected on this page
    font: Option<usize>,
    size: i32,
    /// the size last selected, on whatever page
    last_size: i32,
    /// per link (by address): the height and depth of its tallest and
    /// deepest glyph, over all its lines
    link_extents: HashMap<*const Link, (i32, i32)>,
    links_started: HashSet<*const Link>,
    dests: Vec<Dest>,
    outlines: Vec<Outline>,
    warnings: Vec<String>,
    /// the emoji embedded, by font and glyph
    pictures: HashMap<(usize, usize), Option<Embedded>>,
    /// the files embedded: their objects and sizes there
    files: HashMap<String, (usize, [f64; 4])>,
    tags: Tags,
    /// the element of the text to come
    tag: usize,
    /// the text is one that stands for other text: it is not divided
    fixed: bool,
}

/// a link's part on a line: the link, the left edge, where it ends so
/// far, and its text
type OpenLink = (Rc<Link>, i64, i32, String);

/// a picture's object, its size there, and its place (see
/// `fallback::Picture`)
type Embedded = (usize, [f64; 4], [i32; 4]);

/// the document as PDF, and what went wrong with its pictures
pub fn write(src: &Document) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut w = written(src)?;
    Ok((w.out.write(), std::mem::take(&mut w.warnings)))
}

/// [`write`] in a program that ends after it: does not give the memory back
pub fn write_last(src: &Document) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut w = std::mem::ManuallyDrop::new(written(src)?);
    Ok((w.out.write(), std::mem::take(&mut w.warnings)))
}

fn written(src: &Document) -> Result<Writer<'_>, String> {
    let mut w = Writer {
        src,
        out: document::Document::default(),
        page: 0,
        fonts: BTreeMap::new(),
        page_fonts: HashMap::new(),
        font: None,
        size: 0,
        last_size: 11 * PT,
        link_extents: link_extents(src),
        links_started: HashSet::new(),
        dests: Vec::new(),
        outlines: Vec::new(),
        warnings: Vec::new(),
        pictures: HashMap::new(),
        files: HashMap::new(),
        tags: Tags::new(&src.elements),
        tag: 0,
        fixed: false,
    };
    let smaller = if src.image_dpi > 0 { w.smaller_pictures() } else { HashMap::new() };
    for p in &src.pages {
        w.write_page(p, &smaller);
    }
    let h = w.fp(src.height);
    w.set_y(h);
    w.finish_fonts()?;
    w.finish_navigation();
    w.finish_structure();
    Ok(w)
}

fn link_extents(d: &Document) -> HashMap<*const Link, (i32, i32)> {
    let mut out = HashMap::new();
    for m in d.pages.iter().flat_map(|p| &p.marks) {
        let Mark::Line { line, .. } = m else { continue };
        for (_, g) in &line.glyphs {
            if let Some(l) = &g.link {
                let gl = &d.fonts.get(g.font).glyphs[g.glyph];
                let e = out.entry(Rc::as_ptr(l)).or_insert((0, 0));
                e.0 = e.0.max(i32::from(gl.height) * g.size / 1000);
                e.1 = e.1.max(i32::from(gl.depth) * g.size / 1000);
            }
        }
    }
    out
}

fn color((r, g, b): Rgb) -> document::Rgb {
    let c = |v: u16| FixPoint::from(u64::from(v), 65535);
    document::Rgb { r: c(r), g: c(g), b: c(b) }
}

/// a link's color: 0.0 0.3 0.9
fn short_color((r, g, b): Rgb) -> String {
    let f = |v: u16| {
        let s = format!("{:.3}", f64::from(v) / 65535.0);
        let s = s.trim_end_matches('0');
        if s.ends_with('.') { format!("{s}0") } else { s.to_string() }
    };
    format!("{} {} {}", f(r), f(g), f(b))
}

/// a web address as a PDF string
fn uri(url: &str) -> String {
    let mut depth = 0i32;
    let balanced = url.chars().all(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        depth >= 0
    }) && depth == 0;
    let mut out = String::from("(");
    for c in url.chars() {
        if c == '\\' || (!balanced && matches!(c, '(' | ')')) {
            out.push('\\');
        }
        out.push(c);
    }
    out.push(')');
    out
}

fn hex(text: &str) -> String {
    text.encode_utf16().map(|u| format!("{u:04X}")).collect()
}

/// a shape's operators, its origin at (x, y) in points
fn shape_ops(sh: &Shape, x: f64, y: f64) -> String {
    let p = |v: i32| f64::from(v) / f64::from(PT);
    let mut o = String::from("q ");
    if let Some(c) = sh.fill {
        let _ = write!(o, "{} rg ", color(c));
    }
    if let Some(s) = &sh.stroke {
        let _ = write!(o, "{} RG {:.3} w ", color(s.color), p(s.width));
        if let Some((on, off)) = s.dash {
            let _ = write!(o, "[{:.3} {:.3}] 0 d ", p(on), p(off));
        }
        if s.round {
            o.push_str("1 j ");
        }
    }
    for seg in &sh.path {
        let points: (&[i32], &str) = match seg {
            Seg::M(a, b) => (&[*a, *b], "m "),
            Seg::L(a, b) => (&[*a, *b], "l "),
            Seg::C(c) => (c, "c "),
            Seg::Z => (&[], "h "),
        };
        for xy in points.0.chunks_exact(2) {
            let _ = write!(o, "{:.3} {:.3} ", x + p(xy[0]), y - p(xy[1]));
        }
        o.push_str(points.1);
    }
    o.push_str(match (&sh.fill, &sh.stroke) {
        (Some(_), Some(_)) => "B",
        (Some(_), None) => "f",
        (None, Some(_)) => "S",
        (None, None) => "n",
    });
    o.push_str(" Q");
    o
}

impl Writer<'_> {
    fn fp(&self, v: i32) -> FixPoint {
        FixPoint::from(v.max(0) as u64, PT as u64)
    }

    fn page(&mut self) -> &mut document::Page {
        &mut self.out.pages[self.page]
    }

    fn text(&mut self) -> &mut document::Text {
        &mut self.out.pages[self.page].text
    }

    /// moves to `y` from the top of the page
    fn set_y(&mut self, y: FixPoint) {
        let page = self.page();
        if y.integer <= page.y {
            let y = y.subtract_from(page.y);
            page.text.set_f(y);
            page.graphics.cur_y = y;
        }
    }

    fn go(&mut self, x: i32, y: i32) {
        let y = self.fp(y);
        self.set_y(y);
        self.go_x(x);
    }

    fn go_x(&mut self, x: i32) {
        let x = self.fp(x);
        let page = self.page();
        page.text.set_e(x);
        page.graphics.cur_x = x;
    }

    /// before text is written: it belongs to the element `self.tag` (0: to
    /// none)
    fn tag_text(&mut self) {
        let (open, tag) = (self.text().tag, self.tag);
        if open == Some(tag) || self.fixed {
            return;
        }
        if open.is_some() {
            self.text().raw_op("EMC");
        }
        let begin = self.tags.begin(&mut self.out, self.page, tag);
        self.text().raw_op(&begin);
        self.text().tag = Some(tag);
    }

    /// and so do the drawings
    fn tag_graphics(&mut self, tag: usize) {
        let open = self.page().graphics.tag;
        if open == Some(tag) {
            return;
        }
        let begin = self.tags.begin(&mut self.out, self.page, tag);
        let g = &mut self.page().graphics;
        if open.is_some() {
            g.raw("EMC".into());
        }
        g.raw(begin);
        g.tag = Some(tag);
    }

    /// the page is done
    fn end_tags(&mut self) {
        let page = self.page();
        for t in [&mut page.text, &mut page.under] {
            if t.tag.take().is_some() {
                t.raw_op("EMC");
            }
        }
        if page.graphics.tag.take().is_some() {
            page.graphics.raw("EMC".into());
        }
        if !page.overlay.is_empty() {
            page.overlay.insert(0, "/Artifact BMC".into());
            page.overlay.push("EMC".into());
        }
    }

    /// where a picture is, for its element
    fn place(&mut self, tag: usize, x: i32, y: i32, w: i32, h: i32) {
        let at = self.box_on_page(x, y, w, h);
        self.tags.place(tag, at);
    }

    /// left, bottom, right and top as a PDF has them, from below
    fn box_on_page(&mut self, x: i32, y: i32, w: i32, h: i32) -> [i64; 4] {
        let high = self.page().y as i64 * 1000;
        let [x, y, w, h] = [x, y, w, h].map(i64::from);
        [x, high - y - h, x + w, high - y]
    }

    /// the photos with fewer pixels, by the files they stand for: as many as
    /// the largest place that each has needs
    fn smaller_pictures(&mut self) -> HashMap<String, String> {
        let mut widths: BTreeMap<&str, i32> = BTreeMap::new();
        for m in self.src.pages.iter().flat_map(|p| &p.marks) {
            if let Mark::Image { w, path: Pic::File(path), .. } = m {
                if path.ends_with(crate::raster::SUFFIX) {
                    let widest = widths.entry(path).or_insert(0);
                    *widest = (*widest).max(*w);
                }
            }
        }
        let dpi = f64::from(self.src.image_dpi);
        let all: Vec<(&str, u32)> = widths.into_iter().map(|(p, w)| (p, (f64::from(w) / f64::from(PT) / 72.0 * dpi).round() as u32)).collect();
        let threads = std::thread::available_parallelism().map_or(1, usize::from).clamp(1, 4);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let mut found = Vec::new();
        std::thread::scope(|s| {
            let work = || {
                let mut out = Vec::new();
                while let Some((p, w)) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    out.push((*p, crate::raster::fit(p, *w)));
                }
                out
            };
            let others: Vec<_> = (1..threads.min(all.len())).map(|_| s.spawn(work)).collect();
            found.extend(work());
            for o in others {
                found.extend(o.join().unwrap_or_default());
            }
        });
        let mut out = HashMap::new();
        for (p, r) in found {
            match r {
                Ok(Some(small)) => {
                    out.insert(p.to_string(), small);
                }
                Ok(None) => {}
                Err(e) => self.warnings.push(format!("image {p}: not made smaller ({e})")),
            }
        }
        out
    }

    fn write_page(&mut self, p: &Page, smaller: &HashMap<String, String>) {
        let (w, h) = (self.fp(self.src.width).integer, self.fp(self.src.height).integer);
        self.page = self.out.add_page(w, h);
        self.page_fonts.clear();
        (self.font, self.size) = (None, 0);
        for m in &p.marks {
            match m {
                Mark::Line { y, x, line, color } => self.line(*y, *x, line, *color, line.tag),
                Mark::Under { y, x, line, color } => {
                    // into a text of its own, which is written first
                    for under in [true, false] {
                        let page = self.page();
                        std::mem::swap(&mut page.text, &mut page.under);
                        (self.font, self.size) = (None, 0);
                        if under {
                            self.line(*y, *x, line, *color, 0);
                        }
                    }
                }
                Mark::Rule { y, x, len, thickness } => {
                    self.go(*x, *y);
                    self.tag_graphics(0);
                    let (t, len) = (self.fp(*thickness), self.fp(*len));
                    let g = &mut self.page().graphics;
                    g.line_width(t);
                    g.line_to(len, FixPoint::default());
                }
                Mark::Bookmark { y, name, title, level } => {
                    let page = self.page();
                    let h = page.y as i64 * 1000;
                    let dest = Dest { name: name.clone(), page_obj: page.obj_num, y: (h - i64::from(*y)).clamp(0, h) };
                    self.dests.push(dest);
                    if !title.is_empty() {
                        self.outlines.push(Outline { title: title.clone(), dest: name.clone(), level: i32::from(*level) });
                    }
                }
                Mark::Link { y, x, w, h, link, tag } => {
                    let says = self.src.elements.get(*tag).and_then(|e| e.alt.clone()).unwrap_or_default();
                    let at = self.box_on_page(*x, *y, *w, *h);
                    self.link_area(link, at, &says, *tag);
                }
                Mark::Image { y, x, w, h, path: Pic::File(path), tag } => {
                    self.go(*x, *y);
                    self.tag_graphics(*tag);
                    self.place(*tag, *x, *y, *w, *h);
                    let (w, h) = (self.fp(*w), self.fp(*h));
                    let path = smaller.get(path).unwrap_or(path);
                    let known = self.files.get(path).copied();
                    match known.map_or_else(|| reader::embed_first_page(&mut self.out, path), Ok) {
                        Ok((obj, b)) => {
                            if known.is_none() {
                                self.files.insert(path.clone(), (obj, b));
                            }
                            let page = self.page();
                            let idx = page.xobjects.len();
                            page.xobjects.push(obj);
                            let g = &mut page.graphics;
                            g.place_xobject(idx, g.cur_x, g.cur_y.sub(h), w, h, b[2] - b[0], b[3] - b[1]);
                        }
                        Err(e) => self.warnings.push(format!("image {path}: not embedded ({e})")),
                    }
                }
                Mark::Image { y, x, w, h, path: Pic::Drawing(d), tag } => {
                    self.go(*x, *y);
                    self.tag_graphics(*tag);
                    if self.src.elements.get(*tag).is_some_and(|e| e.kind == "Figure") {
                        self.place(*tag, *x, *y, *w, *h);
                    }
                    let g = &mut self.page().graphics;
                    let (gx, gy) = (g.cur_x.as_f64(), g.cur_y.as_f64());
                    for sh in &d.shapes {
                        g.raw(shape_ops(sh, gx, gy));
                    }
                    for l in &d.labels {
                        if let Some((deg, cx, cy)) = l.rotate {
                            self.go(x + cx, y + cy);
                            self.rotate(deg);
                        }
                        self.line(y + l.y, x + l.x, &l.line, l.color, *tag);
                        if l.rotate.is_some() {
                            self.rotate(0.0);
                        }
                    }
                }
            }
        }
        let h = self.page().y as f64;
        let marks: Vec<String> = p.overlay.iter().map(|sh| shape_ops(sh, 0.0, h)).collect();
        self.page().overlay = marks;
        self.end_tags();
    }

    /// the text that follows turned by an angle (degrees, counterclockwise)
    /// about the current point; 0 ends it
    fn rotate(&mut self, deg: f64) {
        let page = self.page();
        let (x, y) = (page.graphics.cur_x, page.graphics.cur_y);
        page.text.new_line();
        page.text.rot = (deg != 0.0).then(|| {
            let r = ((deg * 1000.0).round() / 1000.0).to_radians();
            (r.cos(), r.sin(), x, y)
        });
        page.text.flush_pos();
    }

    /// selects a glyph's font and size
    fn select(&mut self, g: &PGlyph) {
        let new_font = self.font != Some(g.font);
        if new_font {
            let out = &mut self.out;
            let font = self
                .fonts
                .entry(g.font)
                .or_insert_with(|| FontState {
                    font: out.add_cid_font(),
                    remap: subsetter::GlyphRemapper::new(),
                    widths: BTreeMap::new(),
                    text: BTreeMap::new(),
                    codes: Vec::new(),
                })
                .font;
            let on_page = self.out.add_font_to_page(self.page, font);
            self.page_fonts.insert(g.font, on_page);
            self.font = Some(g.font);
            let size = self.last_size;
            self.text().select_font(on_page, size as u64, PT as u64);
        }
        if self.size != g.size {
            (self.size, self.last_size) = (g.size, g.size);
            let on_page = self.page_fonts[&g.font];
            self.text().select_font(on_page, g.size as u64, PT as u64);
        }
    }

    /// a glyph of the selected font as its two bytes, and its width
    fn code(&mut self, g: &PGlyph) -> document::Code {
        let fonts = &self.src.fonts;
        let st = self.fonts.get_mut(&g.font).expect("a selected font");
        // (one that stands for a text of its own is looked at again)
        if let (Some(Some(code)), None) = (st.codes.get(g.glyph), &g.rare) {
            return *code;
        }
        let glyph = fonts.get(g.font).glyphs[g.glyph];
        let code = st.remap.remap(glyph.id);
        st.widths.entry(code).or_insert(glyph.width);
        if let std::collections::btree_map::Entry::Vacant(e) = st.text.entry(code) {
            let text = fonts.text_of(g);
            if !text.is_empty() {
                e.insert(hex(text));
            }
        }
        let code = (code.to_be_bytes(), glyph.width.max(0) as u64);
        if st.codes.len() <= g.glyph {
            st.codes.resize(g.glyph + 1, None);
        }
        st.codes[g.glyph] = Some(code);
        code
    }

    /// glyphs next to each other as one string at the current position,
    /// letter spaced by `track`
    fn string(&mut self, run: &[&PGlyph], track: i32) {
        self.tag_text();
        let codes: Vec<document::Code> = run.iter().map(|g| self.code(g)).collect();
        let size = self.size as u64;
        let t = self.text();
        if track != 0 {
            return t.add_glyphs_tracked(&codes, size, i64::from(track));
        }
        // every string at a position of its own, not after the last in the
        // font's widths
        t.new_line();
        t.flush_pos();
        let mut len = FixPoint::default();
        for (_, w) in &codes {
            len = len.add(FixPoint::from(w * size, 1_000_000));
        }
        t.add_glyphs(&codes, len);
    }

    /// a single glyph; the next one has its own position
    fn glyph(&mut self, g: &PGlyph) {
        self.tag_text();
        let code = self.code(g);
        self.text().add_without_move(&code);
    }

    /// a formula: its glyphs, which stand for its LaTeX, and its lines
    fn formula(&mut self, m: &crate::typeset::Setting, g: &PGlyph, x: i32, y: i32, expand: i32, color: Option<Rgb>) {
        let scaled = |v: i32| v + (i64::from(v) * i64::from(expand) / 100_000) as i32;
        if !m.glyphs.is_empty() {
            self.tag_text();
            let own = !self.fixed;
            if own {
                let tex = hex(self.src.fonts.text_of(g));
                self.text().raw_op(&format!("/Span <</ActualText <FEFF{tex}>>> BDC"));
                self.out.require_version((1, 5));
                self.fixed = true;
            }
            let mut now = None;
            for (gx, g) in &m.glyphs {
                if g.color != now {
                    now = g.color;
                    self.set_color(now.or(color));
                }
                self.select(g);
                self.go(x + scaled(*gx), y + g.rise);
                self.glyph(g);
            }
            if now.is_some() {
                self.set_color(color);
            }
            if own {
                self.text().raw_op("EMC");
                self.fixed = false;
            }
        }
        let text = color.unwrap_or((0, 0, 0));
        for &([rx, ry, w, h], own) in &m.rules {
            self.formula_shape(x + scaled(rx), y + ry, &Shape::rect(0, 0, scaled(w), h, own.unwrap_or(text)));
        }
        for &([ax, ay, bx, by], width, own) in &m.strokes {
            let stroke = crate::typeset::Stroke { color: own.unwrap_or(text), width, dash: None, round: false };
            let path = vec![Seg::M(0, 0), Seg::L(scaled(bx - ax), by - ay)];
            self.formula_shape(x + scaled(ax), y + ay, &Shape { fill: None, stroke: Some(stroke), path });
        }
    }

    fn formula_shape(&mut self, x: i32, y: i32, shape: &Shape) {
        self.go(x, y);
        self.tag_graphics(0);
        let g = &mut self.page().graphics;
        let (gx, gy) = (g.cur_x.as_f64(), g.cur_y.as_f64());
        g.raw(shape_ops(shape, gx, gy));
    }

    /// a glyph of a color font: its picture, and unseen on top of it a
    /// letter that stands for its text, to be found and copied
    fn emoji(&mut self, g: &PGlyph, x: i32, y: i32) {
        let fonts = self.src.fonts.clone();
        let key = (g.font, g.glyph);
        if !self.pictures.contains_key(&key) {
            let font = fonts.get(g.font);
            let made = crate::fallback::picture(font, font.glyphs[g.glyph].id)
                .and_then(|p| reader::embed_first_page(&mut self.out, &p.path).map(|(obj, b)| (obj, b, p.at)));
            let made = made.map_err(|e| self.warnings.push(format!("{}: {e}", fonts.text_of(g)))).ok();
            self.pictures.insert(key, made);
        }
        let y = y + g.rise;
        if let Some((obj, b, at)) = self.pictures[&key] {
            let [dx, up, w, h] = at.map(|v| (i64::from(v) * i64::from(g.size) / 1000) as i32);
            self.go(x + dx, y - up - h);
            let (w, h) = (self.fp(w), self.fp(h));
            // (the letter on top of it is what is read)
            self.tag_graphics(0);
            let page = self.page();
            let idx = page.xobjects.len();
            page.xobjects.push(obj);
            let gr = &mut page.graphics;
            gr.place_xobject(idx, gr.cur_x, gr.cur_y.sub(h), w, h, b[2] - b[0], b[3] - b[1]);
        }
        let st = crate::typeset::Style { font: 0, size: g.size };
        let Some(letter) = fonts.glyph(st, &crate::typeset::InChar::Char('o')) else { return };
        self.select(&letter);
        self.go(x, y);
        let stretch = self.text().hscale;
        self.text().new_line();
        self.text().hscale = f64::from(g.w) / f64::from(letter.w.max(1));
        self.tag_text();
        self.text().raw_op(&format!("/Span <</ActualText <FEFF{}>>> BDC 3 Tr", hex(fonts.text_of(g))));
        self.out.require_version((1, 5));
        self.text().flush_pos();
        self.glyph(&letter);
        self.text().raw_op("0 Tr EMC");
        self.text().hscale = stretch;
    }

    fn set_color(&mut self, c: Option<Rgb>) {
        match c {
            Some(c) => self.text().set_fill_color(color(c)),
            None => self.text().set_fill_black(),
        }
    }

    /// starts a link's area at the current baseline: its left edge
    fn open_link(&mut self, l: &Rc<Link>, x: i32) -> i64 {
        // (a link's first line reaches a little to the left of its text)
        let x = if self.links_started.insert(Rc::as_ptr(l)) { x } else { x + LINK_PAD };
        self.go_x(x);
        self.text().e.milli() - i64::from(LINK_PAD)
    }

    /// the area of a link's part on this line, from `left` to `end`
    fn close_link(&mut self, (l, left, end, text): OpenLink, tag: usize) {
        self.go_x(end);
        let (height, depth) = self.link_extents.get(&Rc::as_ptr(&l)).copied().unwrap_or((0, 0));
        let t = self.text();
        let (right, y) = (t.e.milli() + i64::from(LINK_PAD), t.f.milli());
        self.link_area(&l, [left, y - i64::from(depth + LINK_PAD), right, y + i64::from(height + LINK_PAD)], &text, tag);
    }

    /// a click at `at` (left, bottom, right, top) leads there; `text`: what is
    /// to be seen of the link
    fn link_area(&mut self, l: &Rc<Link>, at: [i64; 4], text: &str, tag: usize) {
        let target = match &**l {
            Link::Url(u) => format!("/A << /S /URI /URI {} >>", uri(u)),
            Link::Anchor(a) => format!("/Dest /{}", pdf_name(a.as_bytes())),
        };
        // (what an address looks like, and where another link leads)
        let says = if let Link::Url(u) = &**l { text_string(u) } else { text_string(text.trim()) };
        let element = self.tags.link(tag, l);
        let mut more = if says.len() > 2 { format!(" /Contents {says}") } else { String::new() };
        if element > 0 {
            let _ = write!(more, " /StructParent {}", self.tags.next_area(self.src.pages.len()));
        }
        let color = short_color(self.src.link_color);
        let [left, bottom, right, top] = at.map(fmt_milli);
        // /F 4: printed with the page, as PDF/A wants of every annotation
        let annot = format!("<</Type /Annot /Subtype /Link {target} /Border [0 0 0] /C [{color}] /F 4 /Rect [{left} {bottom} {right} {top}]{more}>>");
        let obj = self.out.add_packed(annot);
        self.page().annots.push(obj);
        if element > 0 {
            let page = self.page().obj_num;
            self.tags.area(element, page, obj);
        }
    }

    /// word spaces between glyphs, `from` where the first is: they move
    /// nothing, but the PDF's text has its words from them, for those who
    /// have it read to them
    fn spaces(&mut self, n: usize, from: i32, beside: &PGlyph) {
        let fonts = self.src.fonts.clone();
        let space = |font: usize| {
            let st = crate::typeset::Style { font, size: beside.size };
            let g = fonts.glyph(st, &crate::typeset::InChar::Char(' '))?;
            Some(if fonts.text_of(&g) == " " { g } else { g.with_text(" ") })
        };
        let Some(g) = space(beside.font).or_else(|| space(0)) else { return };
        self.select(&g);
        self.go_x(from);
        for _ in 0..n {
            self.glyph(&g);
        }
    }

    /// a line in `color` (None: black); glyphs with a color of their own
    /// (links) switch to it and back
    fn line(&mut self, y: i32, x: i32, line: &Line, color: Option<Rgb>, tag: usize) {
        if line.glyphs.is_empty() {
            return;
        }
        self.tag = tag;
        if color.is_some() {
            self.set_color(color);
        }
        let mut cur = color;
        let yf = self.fp(y);
        self.set_y(yf);
        let base = x + line.x0;
        // font expansion: the text scaled horizontally; the glyphs'
        // positions already include it
        if line.expand != 0 {
            let t = self.text();
            t.new_line();
            t.hscale = f64::from(100_000 + line.expand) / 100_000.0;
        }
        let scaled = |w: i32| -> i32 { w + (i64::from(w) * i64::from(line.expand) / 100_000) as i32 };
        // rounding: positions summed over the line may be off by a unit
        let slack = if line.expand != 0 { 2 } else { 0 };
        // glyphs to be written as one string, where it ends, and their
        // letter spacing, known from the second one
        let mut run: Vec<&PGlyph> = Vec::new();
        let mut run_end = i32::MIN;
        let mut track: Option<i32> = None;
        // in a letter spaced line every word is written letter spaced
        let line_track = line.glyphs.iter().map(|(_, g)| g.track).find(|&t| t != 0);
        macro_rules! flush {
            () => {
                if !run.is_empty() {
                    let t = track.take().or(line_track).unwrap_or(0);
                    self.string(&run, t);
                    run.clear();
                }
            };
        }
        let mut open: Option<OpenLink> = None;
        // the word spaces to come
        let mut spaces = line.spaces.iter().copied().peekable();
        for (gi, (gx, g)) in line.glyphs.iter().enumerate() {
            // text the first n glyphs stand for
            let actual = line.actual.as_ref().filter(|a| a.0 > 0);
            if actual.is_some_and(|(n, _)| gi == *n) {
                flush!();
                self.text().raw_op("EMC");
                self.fixed = false;
                run_end = i32::MIN;
            }
            let gx = base + gx;
            let mut before = 0;
            while let Some((_, n)) = spaces.next_if(|(at, _)| *at <= gi) {
                before += n;
            }
            // where the glyph before ends, as wide as it is set
            let last = gi.checked_sub(1).map(|i| &line.glyphs[i]).map(|(x, g)| base + x + scaled(g.w));
            macro_rules! space {
                () => {
                    if before > 0 {
                        flush!();
                        let from = last.unwrap_or_else(|| gx - before as i32 * self.src.fonts.space_width(crate::typeset::Style { font: g.font, size: g.size }));
                        self.spaces(before, from, gi.checked_sub(1).map_or(g, |i| &line.glyphs[i].1));
                    }
                };
            }
            let want = g.color.or(color);
            if want != cur {
                flush!();
                self.set_color(want);
                cur = want;
            }
            let same_link = match (&open, &g.link) {
                (Some((l, ..)), Some(m)) => Rc::ptr_eq(l, m),
                (None, None) => true,
                _ => false,
            };
            if !same_link {
                flush!();
                if let Some(l) = open.take() {
                    self.close_link(l, tag);
                    self.tag = tag;
                }
                space!();
                if let Some(l) = &g.link {
                    self.tag = self.tags.link(tag, l);
                    open = Some((l.clone(), self.open_link(l, gx), gx, String::new()));
                }
                run_end = i32::MIN;
            } else if before > 0 {
                space!();
                run_end = i32::MIN;
            }
            if let Some((.., end, text)) = open.as_mut() {
                *end = gx + g.w;
                if same_link && before > 0 {
                    text.push(' ');
                }
                text.push_str(self.src.fonts.text_of(g));
            }
            if let Some((_, t)) = actual.filter(|_| gi == 0) {
                self.tag_text();
                self.text().raw_op(&format!("/Span <</ActualText <FEFF{}>>> BDC", hex(t)));
                // /ActualText on marked content: PDF 1.5
                self.out.require_version((1, 5));
                self.fixed = true;
            }
            let change = self.font != Some(g.font) || g.size != self.size;
            let continues = !run.is_empty() && (gx - (run_end + g.track)).abs() <= slack && track.is_none_or(|t| t == g.track);
            if !run.is_empty() && (!continues || !g.simple || change) {
                flush!();
            } else if !run.is_empty() {
                track = Some(g.track);
            }
            if let Some(m) = g.math() {
                flush!();
                self.formula(m, g, gx, y, line.expand, want);
                self.set_y(yf);
                run_end = i32::MIN;
                continue;
            }
            if self.src.fonts.get(g.font).pictures {
                if !run.is_empty() {
                    flush!();
                }
                self.emoji(g, gx, y);
                self.set_y(yf);
                run_end = i32::MIN;
                continue;
            }
            self.select(g);
            if g.rise != 0 {
                self.go(gx, y + g.rise);
                if g.simple {
                    self.string(&[g], 0);
                } else {
                    self.glyph(g);
                }
                self.set_y(yf);
                run_end = i32::MIN;
            } else if g.simple {
                if run.is_empty() {
                    self.go_x(gx);
                }
                run.push(g);
                run_end = gx + scaled(g.w);
            } else {
                self.go_x(gx);
                self.glyph(g);
                run_end = i32::MIN;
            }
        }
        flush!();
        if line.actual.as_ref().is_some_and(|(n, _)| *n > 0 && *n >= line.glyphs.len()) {
            self.text().raw_op("EMC");
            self.fixed = false;
        }
        let after: usize = spaces.map(|(_, n)| n).sum();
        if let Some((x, g)) = line.glyphs.last().filter(|_| after > 0) {
            self.spaces(after, base + x + scaled(g.w), g);
        }
        if let Some(l) = open {
            self.close_link(l, tag);
        }
        let t = self.text();
        t.new_line();
        if line.expand != 0 {
            t.hscale = 1.0;
        }
        if cur.is_some() {
            self.set_color(None);
        }
    }

    /// each font with the glyphs used
    fn finish_fonts(&mut self) -> Result<(), String> {
        let src = self.src;
        let mut fonts: Vec<(usize, FontState)> = std::mem::take(&mut self.fonts).into_iter().collect();
        fonts.sort_by_key(|(_, st)| st.font);
        for (n, st) in fonts {
            let p = embed(src.fonts.get(n), &st)?;
            self.out.finish_cid_font(st.font, &p);
        }
        Ok(())
    }

    /// the tree of what the pages show, the language it is in, and that a
    /// window's title is the document's
    fn finish_structure(&mut self) {
        let tags = std::mem::replace(&mut self.tags, Tags::new(&[]));
        let mut entries = tags.finish(&mut self.out);
        let _ = writeln!(entries, "/Lang {}", text_string(&self.src.lang));
        if self.src.title.is_some() {
            entries.push_str("/ViewerPreferences <</DisplayDocTitle true>>\n");
        }
        self.out.add_catalog_entries(&entries);
    }

    /// destinations, the bookmark tree and the document info
    fn finish_navigation(&mut self) {
        let doc = &mut self.out;
        if !self.dests.is_empty() {
            let mut d = String::new();
            for dest in &self.dests {
                let _ = writeln!(d, "/{} [{} 0 R /FitH {}]", pdf_name(dest.name.as_bytes()), dest.page_obj, fmt_milli(dest.y));
            }
            let obj = doc.add_raw(d.into_bytes(), None);
            doc.add_catalog_entries(&format!("/Dests {obj} 0 R\n"));
        }
        if !self.outlines.is_empty() {
            let tree = navigation::build_tree(&self.outlines);
            let root = doc.next_obj_num();
            let num = |i: usize| root + 1 + i;
            let ends = |first: Option<usize>, last: Option<usize>| first.zip(last).map(|(f, l)| (num(f), num(l)));
            if let Some((f, l)) = ends(tree.first, tree.last) {
                doc.add_raw(format!("/Type /Outlines /First {f} 0 R /Last {l} 0 R /Count {}", tree.count).into_bytes(), None);
            }
            // (the first of a name counts)
            let places: HashMap<&str, &Dest> = self.dests.iter().rev().map(|d| (d.name.as_str(), d)).collect();
            for (o, n) in self.outlines.iter().zip(&tree.nodes) {
                let mut e = format!("/Title {} /Parent {} 0 R", text_string(&o.title), n.parent.map_or(root, num));
                if let Some(p) = n.prev {
                    let _ = write!(e, " /Prev {} 0 R", num(p));
                }
                if let Some(p) = n.next {
                    let _ = write!(e, " /Next {} 0 R", num(p));
                }
                if let Some((f, l)) = ends(n.first, n.last) {
                    let _ = write!(e, " /First {f} 0 R /Last {l} 0 R /Count {}", n.count);
                }
                if let Some(d) = places.get(o.dest.as_str()) {
                    let _ = write!(e, " /Dest [{} 0 R /FitH {}]", d.page_obj, fmt_milli(d.y));
                }
                doc.add_raw(e.into_bytes(), None);
            }
            // show the bookmarks when the PDF opens
            doc.add_catalog_entries(&format!("/Outlines {root} 0 R\n/PageMode /UseOutlines\n"));
        }
        // what made the file; no date, so that a document gives the same
        // file every time
        let producer = concat!("mato ", env!("CARGO_PKG_VERSION")).to_string();
        let mut dict = String::new();
        let mut plain = Vec::new();
        for (key, value) in [("Title", &self.src.title), ("Author", &self.src.author), ("Producer", &Some(producer))] {
            let Some(v) = value else { continue };
            let _ = write!(dict, "{}/{key} {}", if dict.is_empty() { "" } else { "\n" }, text_string(v));
            plain.push((key.to_string(), text_plain(v)));
        }
        doc.info_obj = Some(doc.add_raw(dict.into_bytes(), None));
        doc.add_pdfa(&plain);
    }
}

/// a font cut down to the glyphs used, with their widths and texts
fn embed(f: &Font, st: &FontState) -> Result<document::CidFont, String> {
    let file = fs::read(&f.file).map_err(|e| format!("{}: {e}", f.file.display()))?;
    let sub = subsetter::subset(&file, f.index, &st.remap).map_err(|e| format!("subsetting {}: {e:?}", f.name))?;
    let data = if f.cff {
        let face = ttf_parser::RawFace::parse(&sub, 0).map_err(|e| format!("{}: {e}", f.name))?;
        face.table(ttf_parser::Tag::from_bytes(b"CFF ")).ok_or("subset without CFF table")?.to_vec()
    } else {
        sub
    };
    // the subset's tag: six letters from the glyphs it has
    let fnv = |h: u64, b: u8| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    let mut h = f.ps_name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, fnv);
    for g in st.remap.remapped_gids() {
        h = g.to_be_bytes().into_iter().fold(h, fnv);
    }
    let tag: String = (0..6).map(|i| char::from(b'A' + ((h >> (i * 5)) % 26) as u8)).collect();
    let widths: Vec<String> = st.widths.iter().map(|(g, w)| format!("{g} [{w}]")).collect();
    let mut entries = String::new();
    let pairs: Vec<(&u16, &String)> = st.text.iter().collect();
    // at most 100 entries to a block
    for chunk in pairs.chunks(100) {
        let _ = writeln!(entries, "{} beginbfchar", chunk.len());
        for (g, t) in chunk {
            let _ = writeln!(entries, "<{g:04X}> <{t}>");
        }
        entries.push_str("endbfchar\n");
    }
    let to_unicode = (!pairs.is_empty()).then(|| format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n{entries}endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend"
    ));
    Ok(document::CidFont {
        base_font: format!("{tag}+{}", f.ps_name),
        cff: f.cff,
        data,
        bbox: f.bbox,
        italic_angle: f.italic_angle,
        // from the bounding box: the font's own ascender and descender are
        // line spacing, and text extraction groups lines by these
        ascent: if f.bbox[3] > 0 { f.bbox[3] } else { f.ascent },
        descent: if f.bbox[1] < 0 { f.bbox[1] } else { f.descent },
        cap_height: f.cap_height,
        flags: f.flags,
        widths: widths.join(" "),
        to_unicode,
    })
}

/// where `n` first occurs in `h` at or after `from`
fn find_from(h: &[u8], from: usize, n: &[u8]) -> Option<usize> {
    memchr::memmem::find(h.get(from..)?, n).map(|i| i + from)
}

/// where `n` first occurs in `h`
fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    memchr::memmem::find(h, n)
}
