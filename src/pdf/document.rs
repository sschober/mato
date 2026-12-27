//! the PDF object model: a document is a list of objects, numbered from
//! one in the order they were added, written as PDF 1.1 with a classic
//! cross-reference table, or as PDF 1.5 when some of them are packed into
//! object streams

use std::fmt::Write as _;

use super::fixpoint::FixPoint;

/// zlib at level 6
pub fn compress(data: &[u8]) -> Vec<u8> {
    unsafe {
        let mut len = libz_sys::compressBound(data.len() as libz_sys::uLong);
        let mut out = vec![0u8; len as usize];
        let ret = libz_sys::compress2(out.as_mut_ptr(), &mut len, data.as_ptr(), data.len() as libz_sys::uLong, 6);
        assert_eq!(ret, libz_sys::Z_OK, "zlib compress2 failed");
        out.truncate(len as usize);
        out
    }
}

/// zlib's `uncompress`, growing the buffer until it fits
pub fn decompress(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut cap = data.len() * 4 + 256;
    loop {
        let mut out = vec![0u8; cap];
        let mut len = cap as libz_sys::uLongf;
        let ret = unsafe { libz_sys::uncompress(out.as_mut_ptr(), &mut len, data.as_ptr(), data.len() as libz_sys::uLong) };
        if ret == libz_sys::Z_OK {
            out.truncate(len as usize);
            return Ok(out);
        }
        if ret == libz_sys::Z_BUF_ERROR {
            cap *= 4;
            continue;
        }
        return Err("DecompressFailed".into());
    }
}

/// a page's drawings: lines, shapes, placed forms
#[derive(Default)]
pub struct Graphics {
    pub lines: Vec<String>,
    pub cur_x: FixPoint,
    pub cur_y: FixPoint,
    /// the element (see `structure`) the drawings belong to
    pub tag: Option<usize>,
}

/// an RGB color, each part from 0 to 1
#[derive(Clone, Copy)]
pub struct Rgb {
    pub r: FixPoint,
    pub g: FixPoint,
    pub b: FixPoint,
}

impl std::fmt::Display for Rgb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} {}", self.r, self.g, self.b)
    }
}

impl Graphics {
    pub fn line_to(&mut self, dx: FixPoint, dy: FixPoint) {
        let (x, y) = (self.cur_x.add(dx), self.cur_y.add(dy));
        self.lines.push(format!("{} {} m {x} {y} l S", self.cur_x, self.cur_y));
    }

    pub fn line_width(&mut self, t: FixPoint) {
        self.lines.push(format!("{t} w"));
    }

    /// content stream operators as they are
    pub fn raw(&mut self, ops: String) {
        self.lines.push(ops);
    }

    /// a form at (x, y), its lower left corner, scaled from its box to the
    /// target size
    #[allow(clippy::too_many_arguments)]
    pub fn place_xobject(&mut self, idx: usize, x: FixPoint, y: FixPoint, tw: FixPoint, th: FixPoint, sw: f64, sh: f64) {
        let sx = if sw > 0.0 { tw.as_f64() / sw } else { 1.0 };
        let sy = if sh > 0.0 { th.as_f64() / sh } else { 1.0 };
        self.lines.push(format!("q\n{sx:.6} 0 0 {sy:.6} {x} {y} cm\n/Xo{idx} Do\nQ"));
    }

    fn write(&self, out: &mut Vec<u8>) {
        for l in &self.lines {
            out.extend_from_slice(l.as_bytes());
            out.push(b'\n');
        }
    }
}

/// a glyph: its bytes in the string, its width (thousandths of an em)
pub type Code = ([u8; 2], u64);

/// what a page's text consists of
enum Op {
    /// a font's number on the page and the size, in points
    Font(usize, FixPoint),
    /// go to x, y with the glyphs scaled horizontally
    At(f64, FixPoint, FixPoint),
    /// go there by this operator (turned text)
    Turned(Vec<u8>),
    /// glyphs, each with what follows it as a number in `TJ`
    Show(Vec<(Code, i64)>),
    /// any other operator, which leaves the position alone
    Raw(Vec<u8>),
}

/// a page's text, keeping the text position itself
#[derive(Default)]
pub struct Text {
    /// the glyphs to come, as in `Op::Show`
    cur_line: Vec<(Code, i64)>,
    ops: Vec<Op>,
    /// x
    pub e: FixPoint,
    /// y, from the bottom of the page
    pub f: FixPoint,
    /// text turned about a point: cosine, sine and the point; positions are measured along the turned baseline
    pub rot: Option<(f64, f64, FixPoint, FixPoint)>,
    /// horizontal scaling of the glyphs (font expansion), 1.0 for none
    pub hscale: f64,
    /// the element the text belongs to
    pub tag: Option<usize>,
}

/// a literal string's bytes: a reader takes an end of line in it (CR,
/// LF or both) for one LF, so CR and LF are written as escapes; a CID
/// font's two-byte codes have them, Ghostscript drew glyph 13 as 10
fn append_escaped(buf: &mut Vec<u8>, s: &[u8]) {
    for &c in s {
        match c {
            b'(' | b')' | b'\\' => buf.extend_from_slice(&[b'\\', c]),
            b'\r' => buf.extend_from_slice(b"\\r"),
            b'\n' => buf.extend_from_slice(b"\\n"),
            _ => buf.push(c),
        }
    }
}

impl Text {
    /// `Tf`: `size_mpt` in thousandths of a point
    pub fn select_font(&mut self, page_font: usize, size_mpt: u64, unit: u64) {
        self.new_line();
        self.ops.push(Op::Font(page_font, FixPoint::from(size_mpt, unit)));
    }

    /// the text goes on at the current position
    pub fn flush_pos(&mut self) {
        self.ops.push(match self.rot {
            None if self.hscale != 0.0 => Op::At(self.hscale, self.e, self.f),
            None => Op::At(1.0, self.e, self.f),
            Some((c, s, x0, y0)) => {
                let (dx, dy) = (self.e.as_f64() - x0.as_f64(), self.f.as_f64() - y0.as_f64());
                let (x, y) = (x0.as_f64() + c * dx - s * dy, y0.as_f64() + s * dx + c * dy);
                Op::Turned(format!("{c:.6} {s:.6} {:.6} {c:.6} {x:.3} {y:.3} Tm", -s).into_bytes())
            }
        });
    }

    pub fn set_fill_black(&mut self) {
        self.raw_op("0.0 g");
    }

    pub fn set_fill_color(&mut self, c: Rgb) {
        self.raw_op(&format!("{c} rg"));
    }

    pub fn set_e(&mut self, h: FixPoint) {
        self.new_line();
        self.e = h;
        self.flush_pos();
    }

    pub fn set_f(&mut self, f: FixPoint) {
        self.new_line();
        self.f = f;
        self.flush_pos();
    }

    /// glyphs, moving on by `len`
    pub fn add_glyphs(&mut self, s: &[Code], len: FixPoint) {
        self.cur_line.extend(s.iter().map(|g| (*g, 0)));
        self.e = self.e.add(len);
    }

    /// glyphs with `tracking` (thousandths of a point) after every one
    pub fn add_glyphs_tracked(&mut self, s: &[Code], size_mpt: u64, tracking: i64) {
        self.new_line();
        // a number n in TJ moves by -n/1000 of the type size
        let kern = (-tracking * 1000).checked_div(size_mpt as i64).unwrap_or(0);
        for (_, w) in s {
            self.e = self.e.add(FixPoint::from(w * size_mpt, 1_000_000));
            let t = FixPoint::from(tracking.unsigned_abs(), 1000);
            self.e = if tracking < 0 { self.e.sub(t) } else { self.e.add(t) };
        }
        self.ops.push(Op::Show(s.iter().map(|g| (*g, kern)).collect()));
    }

    /// a glyph after which the text goes on at a position of its own
    pub fn add_without_move(&mut self, s: &Code) {
        self.cur_line.push((*s, 0));
    }

    /// an operator on a line of its own (`BDC`, `EMC`)
    pub fn raw_op(&mut self, op: &str) {
        self.new_line();
        self.ops.push(Op::Raw(op.as_bytes().to_vec()));
    }

    /// ends the pending glyphs
    pub fn new_line(&mut self) {
        if !self.cur_line.is_empty() {
            let glyphs = std::mem::take(&mut self.cur_line);
            self.ops.push(Op::Show(glyphs));
        }
    }

    /// The operators. On a line the text goes on from where the last glyph
    /// ended, by a number in a `TJ` array, as short as it gets; the
    /// position is kept as a reader has it, so rounding does not add up.
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(b"BT\n");
        // what a reader has: the font, and scale, y and x, unless unknown
        let mut font = None;
        let mut pen: Option<(f64, FixPoint, f64)> = None;
        // what the next glyphs want
        let (mut want_font, mut want_at) = (None, None);
        let mut turned = None;
        let mut array = Array::default();
        for op in &self.ops {
            match op {
                Op::Font(n, size) => want_font = Some((*n, *size)),
                Op::At(scale, x, y) => (want_at, turned) = (Some((*scale, *x, *y)), None),
                Op::Turned(tm) => (want_at, turned) = (None, Some(tm)),
                Op::Raw(o) => {
                    array.end(out);
                    out.extend_from_slice(o);
                    out.push(b'\n');
                }
                Op::Show(glyphs) => {
                    if want_font != font {
                        array.end(out);
                        if let Some((n, size)) = want_font {
                            out.extend_from_slice(format!("/F{n} {} Tf\n", short(size)).as_bytes());
                        }
                        font = want_font;
                    }
                    let size = font.map_or(0.0, |(_, s)| s.as_f64());
                    if let Some(tm) = turned.take() {
                        array.end(out);
                        out.extend_from_slice(tm);
                        out.push(b'\n');
                        pen = None;
                    } else if let Some((scale, x, y)) = want_at.take() {
                        // (as it is written)
                        let scale = (scale * 100_000.0).round() / 100_000.0;
                        match &mut pen {
                            Some((s, at, from)) if *s == scale && *at == y && size > 0.0 => {
                                let n = -((x.as_f64() - *from) / (size * scale) * 1000.0).round();
                                array.kern(n as i64);
                                *from -= n / 1000.0 * size * scale;
                            }
                            _ => {
                                array.end(out);
                                out.extend_from_slice(format!("{scale} 0 0 1 {} {} Tm\n", short(x), short(y)).as_bytes());
                                pen = Some((scale, y, x.as_f64()));
                            }
                        }
                    }
                    for ((bytes, width), kern) in glyphs {
                        array.glyph(bytes);
                        array.kern(*kern);
                        if let Some((scale, _, x)) = &mut pen {
                            *x += (*width as f64 - *kern as f64) / 1000.0 * size * *scale;
                        }
                    }
                }
            }
        }
        array.end(out);
        out.extend_from_slice(b"ET\n");
    }
}

/// without the zeros at its end
fn short(v: FixPoint) -> String {
    let s = v.to_string();
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// a `TJ` array being written
#[derive(Default)]
struct Array {
    buf: Vec<u8>,
    in_string: bool,
    /// the numbers since the last glyph, added up
    kern: i64,
}

impl Array {
    fn kern(&mut self, n: i64) {
        self.kern += n;
    }

    fn glyph(&mut self, bytes: &[u8]) {
        if self.kern != 0 {
            if self.in_string {
                self.buf.push(b')');
            }
            self.buf.extend_from_slice(self.kern.to_string().as_bytes());
            (self.kern, self.in_string) = (0, false);
        }
        if !self.in_string {
            self.buf.push(b'(');
            self.in_string = true;
        }
        append_escaped(&mut self.buf, bytes);
    }

    fn end(&mut self, out: &mut Vec<u8>) {
        if self.in_string {
            self.buf.push(b')');
        }
        if self.kern != 0 {
            self.buf.extend_from_slice(self.kern.to_string().as_bytes());
        }
        if !self.buf.is_empty() {
            out.push(b'[');
            out.append(&mut self.buf);
            out.extend_from_slice(b"]TJ\n");
        }
        (self.kern, self.in_string) = (0, false);
    }
}

pub struct Page {
    pub obj_num: usize,
    pub contents_num: usize,
    pub text: Text,
    /// drawn before the graphics
    pub under: Text,
    pub graphics: Graphics,
    /// drawn after the text: the typography debug view
    pub overlay: Vec<String>,
    /// the fonts' object numbers, as /F0, /F1, …
    pub resources: Vec<usize>,
    /// forms, as /Xo0, /Xo1, …
    pub xobjects: Vec<usize>,
    pub annots: Vec<usize>,
    /// the objects of the elements that its marked content belongs to, by
    /// its number there
    pub marked: Vec<usize>,
    pub x: u64,
    pub y: u64,
}

impl Page {
    /// the content stream, compressed
    fn contents(&self) -> Vec<u8> {
        let p = self;
        let mut plain = Vec::new();
        if !p.under.ops.is_empty() {
            plain.extend_from_slice(b"q\n");
            p.under.write(&mut plain);
            plain.extend_from_slice(b"\nQ\n");
        }
        p.graphics.write(&mut plain);
        plain.push(b'\n');
        p.text.write(&mut plain);
        for l in &p.overlay {
            plain.extend_from_slice(l.as_bytes());
            plain.push(b'\n');
        }
        compress(&plain)
    }
}

/// from this many pages on, their streams are written on several cores
const MANY_PAGES: usize = 16;
/// and on no more than these: beyond, starting them takes what they save
const CORES: usize = 4;

/// ... and so many object streams
const MANY_CHUNKS: usize = 4;

/// `f` of each, on several cores if there are `many`
fn on_cores<T: Sync, R: Send>(all: &[T], many: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let cores = if all.len() < many { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get().min(CORES)) };
    if cores == 1 {
        return all.iter().map(f).collect();
    }
    let f = &f;
    std::thread::scope(|s| {
        let parts: Vec<_> = all.chunks(all.len().div_ceil(cores)).map(|part| s.spawn(move || part.iter().map(f).collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}

/// what `finish_cid_font` writes
pub struct CidFont {
    /// with its subset tag
    pub base_font: String,
    pub cff: bool,
    /// the bare CFF table, or the whole TrueType font
    pub data: Vec<u8>,
    pub bbox: [i32; 4],
    pub italic_angle: i32,
    pub ascent: i32,
    pub descent: i32,
    pub cap_height: i32,
    pub flags: u32,
    /// the contents of /W
    pub widths: String,
    pub to_unicode: Option<String>,
}

pub struct Font {
    pub obj_num: usize,
    pub def: String,
}

enum Obj {
    Pages,
    Catalog,
    Page(usize),
    Contents(usize),
    Font(usize),
    Raw { dict: Vec<u8>, stream: Option<Vec<u8>>, literal: bool },
    /// a dictionary or array that goes into an object stream
    Packed(Vec<u8>),
}

/// objects in one object stream
const PACK: usize = 200;

pub struct Document {
    objs: Vec<Obj>,
    pub pages: Vec<Page>,
    pub fonts: Vec<Font>,
    catalog_extra: String,
    pub info_obj: Option<usize>,
    /// the PDF version the features used need, as (major, minor)
    version: (u8, u8),
}

impl Default for Document {
    fn default() -> Self {
        Document {
            objs: vec![Obj::Pages, Obj::Catalog],
            pages: Vec::new(),
            fonts: Vec::new(),
            catalog_extra: String::new(),
            info_obj: None,
            version: (1, 1),
        }
    }
}

const CATALOG: usize = 2;

impl Document {
    /// the number the next object gets
    #[must_use]
    pub fn next_obj_num(&self) -> usize {
        self.objs.len() + 1
    }

    fn push(&mut self, o: Obj) -> usize {
        self.objs.push(o);
        self.objs.len()
    }

    /// a font to be a CID font: its dictionary is written by
    /// `finish_cid_font` once the glyphs it needs are known
    pub fn add_cid_font(&mut self) -> usize {
        let idx = self.fonts.len();
        let obj_num = self.push(Obj::Font(idx));
        self.fonts.push(Font { obj_num, def: String::new() });
        idx
    }

    /// a CID font's program, descriptor and descendant font, and its
    /// Type 0 dictionary (Identity-H: a glyph is two bytes, its number)
    pub fn finish_cid_font(&mut self, font: usize, p: &CidFont) {
        let packed = compress(&p.data);
        let extra = if p.cff { "/Subtype /CIDFontType0C".to_string() } else { format!("/Length1 {}", p.data.len()) };
        let file = self.add_raw(format!("/Filter /FlateDecode\n/Length {}\n{extra}", packed.len()).into_bytes(), Some(packed));
        let b = p.bbox;
        let stem = if p.flags & 1 != 0 { 100 } else { 80 };
        let desc = self.add_raw(
            format!(
                "/Type /FontDescriptor\n/FontName /{}\n/Flags {}\n/FontBBox [{} {} {} {}]\n/ItalicAngle {}\n/Ascent {}\n/Descent {}\n/CapHeight {}\n/StemV {stem}\n/{} {file} 0 R",
                p.base_font, p.flags, b[0], b[1], b[2], b[3], p.italic_angle, p.ascent, p.descent, p.cap_height,
                if p.cff { "FontFile3" } else { "FontFile2" }
            )
            .into_bytes(),
            None,
        );
        let cid = self.add_raw(
            format!(
                "/Type /Font\n/Subtype /{}\n/BaseFont /{}\n/CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >>\n/FontDescriptor {desc} 0 R\n/W [{}]{}",
                if p.cff { "CIDFontType0" } else { "CIDFontType2" },
                p.base_font,
                p.widths,
                if p.cff { "" } else { "\n/CIDToGIDMap /Identity" }
            )
            .into_bytes(),
            None,
        );
        let mut def = format!("/Subtype /Type0\n/BaseFont /{}\n/Encoding /Identity-H\n/DescendantFonts [{cid} 0 R]", p.base_font);
        if let Some(cmap) = &p.to_unicode {
            let packed = compress(cmap.as_bytes());
            let tu = self.add_raw(format!("/Filter /FlateDecode\n/Length {}", packed.len()).into_bytes(), Some(packed));
            let _ = write!(def, "\n/ToUnicode {tu} 0 R");
        }
        self.fonts[font].def = def;
        // CFF in a CID font: PDF 1.3
        self.require_version(if p.cff { (1, 3) } else { (1, 2) });
    }

    /// the font's /F number on the page, adding it if needed
    pub fn add_font_to_page(&mut self, page: usize, font: usize) -> usize {
        let num = self.fonts[font].obj_num;
        let res = &mut self.pages[page].resources;
        if let Some(i) = res.iter().position(|&n| n == num) {
            return i;
        }
        res.push(num);
        res.len() - 1
    }

    pub fn add_raw(&mut self, dict: Vec<u8>, stream: Option<Vec<u8>>) -> usize {
        self.push(Obj::Raw { dict, stream, literal: false })
    }

    /// a small object of which there are many
    pub fn add_packed(&mut self, content: String) -> usize {
        self.require_version((1, 5));
        self.push(Obj::Packed(content.into_bytes()))
    }

    pub fn add_literal(&mut self, content: Vec<u8>) -> usize {
        self.push(Obj::Raw { dict: content, stream: None, literal: true })
    }

    /// a feature of this version is used: the header says at least that
    pub fn require_version(&mut self, v: (u8, u8)) {
        self.version = self.version.max(v);
    }

    pub fn add_catalog_entries(&mut self, s: &str) {
        self.catalog_extra.push_str(s);
    }

    /// a new page, the size of the given one
    pub fn add_page(&mut self, x: u64, y: u64) -> usize {
        let idx = self.pages.len();
        let obj_num = self.push(Obj::Page(idx));
        let contents_num = self.push(Obj::Contents(idx));
        self.pages.push(Page {
            obj_num,
            contents_num,
            text: Text::default(),
            under: Text::default(),
            graphics: Graphics::default(),
            overlay: Vec::new(),
            resources: Vec::new(),
            xobjects: Vec::new(),
            annots: Vec::new(),
            marked: Vec::new(),
            x,
            y,
        });
        idx
    }

    fn write_obj(&self, o: &Obj, contents: &[Vec<u8>], out: &mut Vec<u8>) {
        match o {
            Obj::Pages => {
                out.extend_from_slice(b"<<\n/Type /Pages\n/Kids [");
                for p in &self.pages {
                    out.extend_from_slice(format!("{} 0 R ", p.obj_num).as_bytes());
                }
                out.extend_from_slice(format!("]\n/Count {}\n>>\n", self.pages.len()).as_bytes());
            }
            Obj::Catalog => {
                out.extend_from_slice(format!("<<\n/Type /Catalog\n/Pages 1 0 R\n{}>>\n", self.catalog_extra).as_bytes());
            }
            Obj::Page(i) => {
                let p = &self.pages[*i];
                let mut res = String::from("<<\n");
                for (k, n) in p.resources.iter().enumerate() {
                    let _ = writeln!(res, "/F{k} {n} 0 R");
                }
                res.push_str(">>");
                let mut s = format!(
                    "<<\n/Type /Page\n/Parent 1 0 R\n/Contents {} 0 R\n/MediaBox [0 0 {} {}]\n/Resources\n<<\n/Font {res}\n",
                    p.contents_num, p.x, p.y
                );
                if !p.xobjects.is_empty() {
                    s.push_str("/XObject <<\n");
                    for (k, n) in p.xobjects.iter().enumerate() {
                        let _ = writeln!(s, "/Xo{k} {n} 0 R");
                    }
                    s.push_str(">>\n");
                }
                s.push_str(">>\n");
                if !p.marked.is_empty() {
                    let _ = writeln!(s, "/StructParents {i}\n/Tabs /S");
                }
                if !p.annots.is_empty() {
                    s.push_str("/Annots [");
                    for (k, n) in p.annots.iter().enumerate() {
                        let _ = write!(s, "{}{n} 0 R", if k > 0 { " " } else { "" });
                    }
                    s.push_str("]\n");
                }
                s.push_str(">>\n");
                out.extend_from_slice(s.as_bytes());
            }
            Obj::Contents(i) => {
                let c = &contents[*i];
                out.extend_from_slice(format!("<<\n/Filter /FlateDecode\n/Length {}\n>>\nstream\n", c.len()).as_bytes());
                out.extend_from_slice(c);
                out.extend_from_slice(b"\nendstream\n");
            }
            Obj::Font(i) => {
                let f = &self.fonts[*i];
                out.extend_from_slice(format!("<<\n/Type /Font\n{}\n", f.def).as_bytes());
                out.extend_from_slice(b">>\n");
            }
            Obj::Packed(_) => {}
            Obj::Raw { dict, stream, literal } => {
                if *literal {
                    out.extend_from_slice(dict);
                    out.push(b'\n');
                } else {
                    out.extend_from_slice(b"<<\n");
                    out.extend_from_slice(dict);
                    out.extend_from_slice(b"\n>>\n");
                    if let Some(s) = stream {
                        out.extend_from_slice(b"stream\n");
                        out.extend_from_slice(s);
                        out.extend_from_slice(b"\nendstream\n");
                    }
                }
            }
        }
    }

    /// what PDF/A-2a asks beyond the fonts and their ToUnicode maps (with
    /// those every glyph has its Unicode text, which is what `u` adds to
    /// `b`) and the structure (which is what `a` adds to that): an XMP metadata stream that
    /// names the conformance and repeats the document info (`info`: key
    /// and plain text, as in the info dictionary), and an sRGB output
    /// intent that the device colours of the pages refer to
    pub fn add_pdfa(&mut self, info: &[(String, String)]) {
        let xmp = xmp_packet(info);
        let meta = self.add_raw(format!("/Type /Metadata /Subtype /XML /Length {}", xmp.len()).into_bytes(), Some(xmp));
        let icc = SRGB_ICC.to_vec();
        let profile = self.add_raw(format!("/N 3 /Length {}", icc.len()).into_bytes(), Some(icc));
        let intent = self.add_raw(
            format!(
                "/Type /OutputIntent /S /GTS_PDFA1 /OutputConditionIdentifier (sRGB IEC61966-2.1) \
                 /Info (sRGB IEC61966-2.1) /DestOutputProfile {profile} 0 R"
            )
            .into_bytes(),
            None,
        );
        self.add_catalog_entries(&format!("/Metadata {meta} 0 R\n/OutputIntents [{intent} 0 R]\n"));
    }

    /// the whole file
    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        // the second line, bytes above 127, tells transfer programs that
        // the file is binary
        let (major, minor) = self.version;
        let mut out = format!("%PDF-{major}.{minor}\n%").into_bytes();
        out.extend_from_slice(&[0xE2, 0xE3, 0xCF, 0xD3, b'\n']);
        let contents = on_cores(&self.pages, MANY_PAGES, Page::contents);
        let mut offsets = Vec::with_capacity(self.objs.len());
        let mut packed = Vec::new();
        let pack = self.objs.iter().any(|o| matches!(o, Obj::Packed(_)));
        for (i, o) in self.objs.iter().enumerate() {
            offsets.push(out.len());
            match o {
                Obj::Packed(content) => {
                    packed.push((i, content.clone()));
                    continue;
                }
                // (with some packed all may be, but for streams)
                Obj::Raw { dict, stream: None, literal } if pack => {
                    packed.push((i, if *literal { dict.clone() } else { [b"<<\n", &dict[..], b"\n>>"].concat() }));
                    continue;
                }
                _ => {}
            }
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            self.write_obj(o, &contents, &mut out);
            out.extend_from_slice(b"endobj\n");
        }
        if !packed.is_empty() {
            self.write_packed(&mut out, &offsets, &packed);
            return out;
        }
        let start = out.len();
        let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", self.objs.len() + 1);
        for o in offsets {
            let _ = writeln!(x, "{o:010} 00000 n ");
        }
        let _ = write!(x, "trailer\n<<\n/Root {CATALOG} 0 R\n/Size {}\n", self.objs.len() + 1);
        if let Some(i) = self.info_obj {
            let _ = writeln!(x, "/Info {i} 0 R");
        }
        // the file identifier, from the content rather than the clock, so
        // that a document gives the same file every time
        let id = file_id(&out);
        let _ = writeln!(x, "/ID [<{id}> <{id}>]");
        let _ = write!(x, ">>\nstartxref\n{start}\n%%EOF\n");
        out.extend_from_slice(x.as_bytes());
        out
    }
}

impl Document {
    /// the objects in object streams, and the cross-reference stream that
    /// these need
    fn write_packed(&self, out: &mut Vec<u8>, offsets: &[usize], packed: &[(usize, Vec<u8>)]) {
        let stream = |out: &mut Vec<u8>, num: usize, dict: &str, data: &[u8]| {
            out.extend_from_slice(format!("{num} 0 obj\n<<\n{dict}\n/Filter /FlateDecode\n/Length {}\n>>\nstream\n", data.len()).as_bytes());
            out.extend_from_slice(data);
            out.extend_from_slice(b"\nendstream\nendobj\n");
        };
        // type, offset or object stream, place in that
        let mut entries: Vec<(u8, usize, usize)> = offsets.iter().map(|o| (1, *o, 0)).collect();
        let chunks: Vec<&[(usize, Vec<u8>)]> = packed.chunks(PACK).collect();
        let streams = on_cores(&chunks, MANY_CHUNKS, |chunk| {
            let (mut head, mut body) = (String::new(), Vec::new());
            for (i, content) in *chunk {
                let _ = write!(head, "{} {} ", i + 1, body.len());
                body.extend_from_slice(content);
                body.push(b'\n');
            }
            (head.len(), compress(&[head.as_bytes(), &body].concat()))
        });
        for (chunk, (first, data)) in chunks.iter().zip(streams) {
            let num = entries.len() + 1;
            for (k, (i, _)) in chunk.iter().enumerate() {
                entries[*i] = (2, num, k);
            }
            entries.push((1, out.len(), 0));
            stream(out, num, &format!("/Type /ObjStm\n/N {}\n/First {first}", chunk.len()), &data);
        }
        let start = out.len();
        let num = entries.len() + 1;
        entries.push((1, start, 0));
        let mut table = vec![0, 0, 0, 0, 0, 0xFF, 0xFF];
        for (kind, a, b) in &entries {
            table.push(*kind);
            table.extend_from_slice(&(*a as u32).to_be_bytes());
            table.extend_from_slice(&(*b as u16).to_be_bytes());
        }
        let id = file_id(out);
        let info = self.info_obj.map_or_else(String::new, |i| format!("\n/Info {i} 0 R"));
        let dict = format!("/Type /XRef\n/W [1 4 2]\n/Size {}\n/Root {CATALOG} 0 R{info}\n/ID [<{id}> <{id}>]", entries.len() + 1);
        stream(out, num, &dict, &compress(&table));
        out.extend_from_slice(format!("startxref\n{start}\n%%EOF\n").as_bytes());
    }
}

/// sRGB, from Compact-ICC-Profiles (CC0, see data/icc)
const SRGB_ICC: &[u8] = include_bytes!("../../data/icc/sRGB-v2-micro.icc");

/// 16 bytes in hex from two 64-bit FNV-1a hashes of `data`: an
/// identifier, not a checksum anyone verifies
fn file_id(data: &[u8]) -> String {
    let fnv = |h: u64, b: u8| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    // (both at once: with photographs these are millions of bytes)
    let (a, b) = data.iter().fold((0xcbf2_9ce4_8422_2325, 0x6c62_272e_07bb_0142), |(a, b), &x| (fnv(a, x), fnv(b, x)));
    format!("{a:016X}{b:016X}")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// the XMP packet of a PDF/A-2a file: the conformance and, for each
/// entry of the info dictionary that XMP has a property for, the same
/// value (PDF/A wants the two to agree)
fn xmp_packet(info: &[(String, String)]) -> Vec<u8> {
    let mut dc = String::new();
    let mut pdf = String::new();
    let mut xmp = String::new();
    for (key, value) in info {
        let v = xml_escape(value);
        match key.as_str() {
            "Title" => {
                let _ = write!(dc, "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{v}</rdf:li></rdf:Alt></dc:title>\n");
            }
            "Author" => {
                let _ = write!(dc, "<dc:creator><rdf:Seq><rdf:li>{v}</rdf:li></rdf:Seq></dc:creator>\n");
            }
            "Subject" => {
                let _ = write!(
                    dc,
                    "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{v}</rdf:li></rdf:Alt></dc:description>\n"
                );
            }
            "Keywords" => {
                let _ = writeln!(pdf, "<pdf:Keywords>{v}</pdf:Keywords>");
            }
            "Producer" => {
                let _ = writeln!(pdf, "<pdf:Producer>{v}</pdf:Producer>");
            }
            "Creator" => {
                let _ = writeln!(xmp, "<xmp:CreatorTool>{v}</xmp:CreatorTool>");
            }
            _ => {}
        }
    }
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
         <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
         <rdf:Description rdf:about=\"\" \
         xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\" \
         xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\">\n\
         <pdfaid:part>2</pdfaid:part>\n<pdfaid:conformance>A</pdfaid:conformance>\n\
         {dc}{pdf}{xmp}\
         </rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>"
    )
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdfa_parts_are_there() {
        let mut d = Document::default();
        d.add_page(612_000, 792_000);
        d.add_pdfa(&[("Title".into(), "Tag & Nacht <1>".into()), ("Producer".into(), "mato".into())]);
        let f = d.write();
        let text = String::from_utf8_lossy(&f);
        assert!(text.ends_with("%%EOF\n"));
        assert!(text.contains("/OutputIntents ["));
        assert!(text.contains("/S /GTS_PDFA1"));
        assert!(text.contains("<pdfaid:part>2</pdfaid:part>"));
        assert!(text.contains("<pdfaid:conformance>A</pdfaid:conformance>"));
        assert!(text.contains("<rdf:li xml:lang=\"x-default\">Tag &amp; Nacht &lt;1&gt;</rdf:li>"));
        assert!(text.contains("<pdf:Producer>mato</pdf:Producer>"));
        // the same document, the same identifier
        let id = |t: &str| t[t.find("/ID [<").unwrap()..].split('>').next().unwrap().to_string();
        assert_eq!(id(&text), id(&String::from_utf8_lossy(&d.write())));
        assert_eq!(id(&text).len(), "/ID [<".len() + 32);
    }

    #[test]
    fn packed_objects_are_found_again() {
        let mut d = Document::default();
        d.add_page(612, 792);
        let nums: Vec<usize> = (0..PACK + 5).map(|i| d.add_packed(format!("<< /No {i} >>"))).collect();
        let out = d.write();
        assert!(out.starts_with(b"%PDF-1.5\n"));
        // the last object is the table: a byte, four and two for each
        let x = memchr::memmem::rfind(&out, b"stream\n").map(|e| memchr::memmem::rfind(&out[..e - 4], b"stream\n").unwrap() + 7).unwrap();
        let end = memchr::memmem::rfind(&out, b"\nendstream").unwrap();
        let table = decompress(&out[x..end]).unwrap();
        let entry = |n: usize| (table[7 * n], u32::from_be_bytes(table[7 * n + 1..7 * n + 5].try_into().unwrap()) as usize, usize::from(table[7 * n + 6]));
        for (i, n) in nums.iter().enumerate() {
            let (kind, stream, place) = entry(*n);
            assert_eq!((kind, place), (2, i % PACK));
            let (kind, at, _) = entry(stream);
            assert_eq!(kind, 1);
            assert!(out[at..].starts_with(format!("{stream} 0 obj\n<<\n/Type /ObjStm").as_bytes()));
        }
    }

    #[test]
    fn xref_offsets_point_at_their_objects() {
        let mut d = Document::default();
        let p = d.add_page(612, 792);
        d.pages[p].text.add_without_move(&(*b"(b", 500));
        let out = d.write();
        let x = memchr::memmem::find(&out, b"xref\n").unwrap();
        let table = std::str::from_utf8(&out[x..]).unwrap();
        for (i, line) in table.lines().skip(3).take(4).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(out[off..].starts_with(format!("{} 0 obj\n", i + 1).as_bytes()), "{line}");
        }
    }

    fn written(t: &Text) -> Vec<u8> {
        let mut out = Vec::new();
        t.write(&mut out);
        out
    }

    #[test]
    fn many_pages_keep_their_order() {
        let mut d = Document::default();
        for i in 0..MANY_PAGES * 2 + 3 {
            let p = d.add_page(612, 792);
            d.pages[p].graphics.raw(format!("% page {i}"));
        }
        let one_by_one: Vec<_> = d.pages.iter().map(Page::contents).collect();
        assert_eq!(on_cores(&d.pages, MANY_PAGES, Page::contents), one_by_one);
        assert!(decompress(&one_by_one[20]).unwrap().starts_with(b"% page 20\n"));
    }

    #[test]
    fn escapes_parentheses() {
        let mut t = Text::default();
        for c in [b"a ", b"(b", b" c", b"\\ ", b"d "] {
            t.add_without_move(&(*c, 500));
        }
        t.new_line();
        assert_eq!(written(&t), b"BT\n[(a \\(b c\\\\ d )]TJ\nET\n");
        // a CID font's glyphs 13 and 10: escapes, not ends of line
        let mut t = Text::default();
        t.add_without_move(&([0, 13], 500));
        t.add_without_move(&([0, 10], 500));
        t.new_line();
        assert_eq!(written(&t), b"BT\n[(\0\\r\0\\n)]TJ\nET\n");
    }

    #[test]
    fn a_line_goes_on_without_a_position() {
        let mut t = Text::default();
        let at = |n| FixPoint::from(n, 1000);
        t.select_font(0, 10_000, 1000);
        t.set_f(at(700_000));
        // half an em each: the second where the first ends, the third a
        // point further, the fourth on another line
        for (x, y, c) in [(50_000, 700_000, b" a"), (55_000, 700_000, b" b"), (61_000, 700_000, b" c"), (50_000, 680_000, b" d")] {
            t.set_f(at(y));
            t.set_e(at(x));
            t.add_without_move(&(*c, 500));
        }
        t.new_line();
        assert_eq!(String::from_utf8(written(&t)).unwrap(), "BT\n/F0 10 Tf\n1 0 0 1 50 700 Tm\n[( a b)-100( c)]TJ\n1 0 0 1 50 680 Tm\n[( d)]TJ\nET\n");
    }
}
