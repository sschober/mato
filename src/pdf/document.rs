//! the PDF object model: a document is a list of objects, numbered from
//! one in the order they were added, written as PDF 1.1 with a classic
//! cross-reference table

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

/// a page's text: a buffer of content stream lines, keeping the text
/// position itself
#[derive(Default)]
pub struct Text {
    cur_line: Vec<u8>,
    lines: Vec<Vec<u8>>,
    /// x
    pub e: FixPoint,
    /// y, from the bottom of the page
    pub f: FixPoint,
    /// text turned about a point: cosine, sine and the point; positions are measured along the turned baseline
    pub rot: Option<(f64, f64, FixPoint, FixPoint)>,
    /// horizontal scaling of the glyphs (font expansion), 1.0 for none
    pub hscale: f64,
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
        self.lines.push(format!("/F{page_font} {} Tf", FixPoint::from(size_mpt, unit)).into_bytes());
    }

    /// `Tm` at the current position, unless the last line is that already
    pub fn flush_pos(&mut self) {
        let tm = match self.rot {
            None if self.hscale != 1.0 && self.hscale != 0.0 => format!("{:.5} 0 0 1 {} {} Tm", self.hscale, self.e, self.f),
            None => format!("1 0 0 1 {} {} Tm", self.e, self.f),
            Some((c, s, x0, y0)) => {
                let (dx, dy) = (self.e.as_f64() - x0.as_f64(), self.f.as_f64() - y0.as_f64());
                let (x, y) = (x0.as_f64() + c * dx - s * dy, y0.as_f64() + s * dx + c * dy);
                format!("{c:.6} {s:.6} {:.6} {c:.6} {x:.3} {y:.3} Tm", -s)
            }
        }
        .into_bytes();
        if self.lines.last() != Some(&tm) {
            self.lines.push(tm);
        }
    }

    pub fn set_fill_black(&mut self) {
        self.new_line();
        self.lines.push(b"0.0 g".to_vec());
    }

    pub fn set_fill_color(&mut self, c: Rgb) {
        self.new_line();
        self.lines.push(format!("{c} rg").into_bytes());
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

    /// glyphs as they go into the string (a CID font's two bytes each),
    /// moving on by `len`
    pub fn add_glyphs(&mut self, s: &[u8], len: FixPoint) {
        self.cur_line.extend_from_slice(s);
        self.e = self.e.add(len);
    }

    /// glyphs (their bytes in the string, their widths in thousandths of
    /// an em) with `tracking` (thousandths of a point) after every one, as
    /// a `TJ` array
    pub fn add_glyphs_tracked(&mut self, s: &[(Vec<u8>, u64)], size_mpt: u64, tracking: i64) {
        self.new_line();
        // a number n in TJ moves by -n/1000 of the type size
        let kern = (-tracking * 1000).checked_div(size_mpt as i64).unwrap_or(0);
        let mut buf = vec![b'['];
        for (c, w) in s {
            buf.push(b'(');
            append_escaped(&mut buf, c);
            buf.extend_from_slice(format!(") {kern} ").as_bytes());
            self.e = self.e.add(FixPoint::from(w * size_mpt, 1_000_000));
            let t = FixPoint::from(tracking.unsigned_abs(), 1000);
            self.e = if tracking < 0 { self.e.sub(t) } else { self.e.add(t) };
        }
        buf.extend_from_slice(b"] TJ");
        self.lines.push(buf);
    }

    /// a glyph that does not move the position
    pub fn add_without_move(&mut self, s: &[u8]) {
        self.cur_line.extend_from_slice(s);
    }

    /// an operator on a line of its own (`BDC`, `EMC`)
    pub fn raw_op(&mut self, op: &str) {
        self.new_line();
        self.lines.push(op.as_bytes().to_vec());
    }

    /// the pending text as a `Tj`
    pub fn new_line(&mut self) {
        if !self.cur_line.is_empty() {
            let mut buf = vec![b'('];
            append_escaped(&mut buf, &self.cur_line);
            buf.extend_from_slice(b") Tj");
            self.lines.push(buf);
            self.cur_line.clear();
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(b"BT\n");
        for l in &self.lines {
            out.extend_from_slice(l);
            out.push(b'\n');
        }
        out.extend_from_slice(b"ET\n");
    }
}

pub struct Page {
    pub obj_num: usize,
    pub contents_num: usize,
    pub text: Text,
    pub graphics: Graphics,
    /// drawn after the text: the typography debug view
    pub overlay: Vec<String>,
    /// the fonts' object numbers, as /F0, /F1, …
    pub resources: Vec<usize>,
    /// forms, as /Xo0, /Xo1, …
    pub xobjects: Vec<usize>,
    pub annots: Vec<usize>,
    pub x: u64,
    pub y: u64,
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
}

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
            graphics: Graphics::default(),
            overlay: Vec::new(),
            resources: Vec::new(),
            xobjects: Vec::new(),
            annots: Vec::new(),
            x,
            y,
        });
        idx
    }

    fn write_obj(&self, o: &Obj, out: &mut Vec<u8>) {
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
                let p = &self.pages[*i];
                let mut plain = Vec::new();
                p.graphics.write(&mut plain);
                plain.push(b'\n');
                p.text.write(&mut plain);
                for l in &p.overlay {
                    plain.extend_from_slice(l.as_bytes());
                    plain.push(b'\n');
                }
                let c = compress(&plain);
                out.extend_from_slice(format!("<<\n/Filter /FlateDecode\n/Length {}\n>>\nstream\n", c.len()).as_bytes());
                out.extend_from_slice(&c);
                out.extend_from_slice(b"\nendstream\n");
            }
            Obj::Font(i) => {
                let f = &self.fonts[*i];
                out.extend_from_slice(format!("<<\n/Type /Font\n{}\n", f.def).as_bytes());
                out.extend_from_slice(b">>\n");
            }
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

    /// what PDF/A-2u asks beyond the fonts and their ToUnicode maps (with
    /// those every glyph has its Unicode text, which is what `u` adds to
    /// `b`): an XMP metadata stream that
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
        let mut offsets = Vec::with_capacity(self.objs.len());
        for (i, o) in self.objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            self.write_obj(o, &mut out);
            out.extend_from_slice(b"endobj\n");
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

/// sRGB, from Compact-ICC-Profiles (CC0, see data/icc)
const SRGB_ICC: &[u8] = include_bytes!("../../data/icc/sRGB-v2-micro.icc");

/// 16 bytes in hex from two 64-bit FNV-1a hashes of `data`: an
/// identifier, not a checksum anyone verifies
fn file_id(data: &[u8]) -> String {
    let fnv = |basis: u64| data.iter().fold(basis, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{:016X}{:016X}", fnv(0xcbf2_9ce4_8422_2325), fnv(0x6c62_272e_07bb_0142))
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// the XMP packet of a PDF/A-2u file: the conformance and, for each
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
         <pdfaid:part>2</pdfaid:part>\n<pdfaid:conformance>U</pdfaid:conformance>\n\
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
        assert!(text.contains("<pdfaid:conformance>U</pdfaid:conformance>"));
        assert!(text.contains("<rdf:li xml:lang=\"x-default\">Tag &amp; Nacht &lt;1&gt;</rdf:li>"));
        assert!(text.contains("<pdf:Producer>mato</pdf:Producer>"));
        // the same document, the same identifier
        let id = |t: &str| t[t.find("/ID [<").unwrap()..].split('>').next().unwrap().to_string();
        assert_eq!(id(&text), id(&String::from_utf8_lossy(&d.write())));
        assert_eq!(id(&text).len(), "/ID [<".len() + 32);
    }

    #[test]
    fn xref_offsets_point_at_their_objects() {
        let mut d = Document::default();
        let p = d.add_page(612, 792);
        d.pages[p].text.add_without_move(b"a (b");
        let out = d.write();
        let x = memchr::memmem::find(&out, b"xref\n").unwrap();
        let table = std::str::from_utf8(&out[x..]).unwrap();
        for (i, line) in table.lines().skip(3).take(4).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(out[off..].starts_with(format!("{} 0 obj\n", i + 1).as_bytes()), "{line}");
        }
    }

    #[test]
    fn escapes_parentheses() {
        let mut t = Text::default();
        t.add_without_move(b"a (b c\\ d");
        t.new_line();
        assert_eq!(t.lines[0], b"(a \\(b c\\\\ d) Tj");
        // a CID font's glyphs 13 and 10: escapes, not ends of line
        t.add_without_move(&[0, 13, 0, 10]);
        t.new_line();
        assert_eq!(t.lines[1], b"(\0\\r\0\\n) Tj");
    }
}
