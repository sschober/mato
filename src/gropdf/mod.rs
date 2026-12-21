//! groff's intermediate output (groff_out(5)) as PDF: a port of
//! gropdf_zig, writing the same bytes. Type 1 fonts are embedded and
//! subset, links, bookmarks and document info come from mom's and mato's
//! device commands, and `pdfpic` places the first page of another PDF.

mod fixpoint;
mod fonts;
mod marks;
mod pdf;
mod reader;
mod subset;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fmt::Write as _;
use std::rc::Rc;
use std::path::PathBuf;

use fixpoint::FixPoint;
use fonts::{FontDirs, FontEncoding, GlyphMap};
use pdf::{Document, Rgb, StandardFont};

/// what to report: errors always, warnings and debugging output when
/// asked for; to stderr, or kept (`recording`)
#[derive(Default, Clone)]
pub struct Log {
    pub debug: bool,
    pub warn: bool,
    kept: Option<Rc<RefCell<String>>>,
}

impl Log {
    /// a log that keeps its messages instead of printing them
    #[must_use]
    pub fn recording() -> Self {
        Log { kept: Some(Rc::default()), ..Log::default() }
    }

    /// what a recording log kept
    #[must_use]
    pub fn messages(&self) -> String {
        self.kept.as_ref().map(|k| k.borrow().clone()).unwrap_or_default()
    }

    fn emit(&self, a: fmt::Arguments) {
        match &self.kept {
            Some(k) => k.borrow_mut().push_str(&a.to_string()),
            None => eprint!("{a}"),
        }
    }
    fn warn(&self, a: fmt::Arguments) {
        if self.warn {
            self.emit(a);
        }
    }
    fn dbg(&self, a: fmt::Arguments) {
        if self.debug {
            self.emit(a);
        }
    }
    fn err(&self, a: fmt::Arguments) {
        self.emit(a);
    }
}

pub struct Options {
    /// searched first for `devpdf/` font descriptions and Type 1 files,
    /// like groff's `-F`
    pub font_dirs: Vec<PathBuf>,
    pub log: Log,
}

/// a signed decimal number, as Zig's `parseInt(i64, s, 10)`
fn parse_i64(s: &str) -> Option<i64> {
    fonts::parse_int(s.as_bytes())
}

type Res = Result<(), String>;

fn err<T>(name: &str) -> Result<T, String> {
    Err(name.to_string())
}

/// a grout position (`123000` or `123000z`)
fn zpos(s: &[u8]) -> Result<u64, String> {
    let digits = if s.len() >= 2 && s[s.len() - 1] == b'z' { &s[..s.len() - 1] } else { s };
    parse_unsigned(digits)
}

fn parse_unsigned(s: &[u8]) -> Result<u64, String> {
    let s = s.strip_prefix(b"+").unwrap_or(s);
    if s.is_empty() || !s.iter().all(|c| c.is_ascii_digit() || *c == b'_') || s[0] == b'_' || s[s.len() - 1] == b'_' {
        return err("InvalidCharacter");
    }
    let mut v: u64 = 0;
    for &c in s.iter().filter(|c| **c != b'_') {
        v = v.checked_mul(10).and_then(|v| v.checked_add(u64::from(c - b'0'))).ok_or("Overflow")?;
    }
    Ok(v)
}

fn lossy(s: &[u8]) -> String {
    String::from_utf8_lossy(s).into_owned()
}

/// a link being set: where its current rectangle starts, and how far it
/// reaches above (`rst`) and below (`rsb`, negative) the baseline, in
/// millipoints from the bottom left
#[derive(Clone)]
struct Mark {
    x: i64,
    y: i64,
    rst: i64,
    rsb: i64,
    lead: i64,
    dict: String,
}

/// a further dictionary of an embedded font, for glyphs above code 255
struct OverflowSlot {
    font: usize,
    enc: FontEncoding,
}

/// a CID font as the document uses it
struct CidState {
    otf: fonts::OtfFont,
    /// the font's glyph numbers to those of the subset, which are the
    /// CIDs in the text
    remap: subsetter::GlyphRemapper,
    /// by CID: width (thousandths of an em) and text (UTF-16BE, hex)
    widths: std::collections::BTreeMap<u16, u64>,
    text: std::collections::BTreeMap<u16, String>,
    /// glyph names the font does not have, warned about once
    missing: HashSet<String>,
}

struct Transpiler {
    dirs: FontDirs,
    log: Log,
    /// device units per point
    unit: u64,
    line_num: usize,

    /// grout font number to /F number (on the page it was mounted on)
    page_font_map: HashMap<usize, usize>,
    /// grout font number to document font
    doc_font_map: HashMap<usize, usize>,
    widths: HashMap<usize, GlyphMap>,
    name_maps: HashMap<usize, fonts::NameTable<u8>>,

    /// by document font: codes used, for subsetting and /ToUnicode
    used_chars: HashMap<usize, [bool; 256]>,
    embedded: HashMap<usize, fonts::Type1FontData>,
    encodings: HashMap<usize, FontEncoding>,

    /// by grout font number
    high_glyphs: HashMap<usize, fonts::NameTable<String>>,
    high_widths: HashMap<usize, fonts::NameTable<u64>>,
    unicode: HashMap<usize, fonts::NameTable<String>>,
    font_names: HashMap<usize, String>,
    overflow: HashMap<usize, Vec<OverflowSlot>>,
    overflow_names: HashMap<usize, HashMap<String, (usize, u8)>>,

    /// by document font: the CID fonts, made from `matofont`'s OpenType
    /// files; glyphs get their numbers as they are first used
    cid: HashMap<usize, CidState>,
    /// `MATO_PDF_TYPE1`: embed the Type 1 files even when there are
    /// OpenType ones
    type1_only: bool,

    doc: Option<Document>,
    cur_page: Option<usize>,
    actual_open: bool,
    cur_page_font: Option<usize>,
    cur_font: Option<usize>,
    /// in millipoints, as groff's `s`
    size_mpt: u64,
    cur_x: u64,
    cur_y: u64,

    mark: Option<Mark>,
    suspended_mark: Option<Mark>,
    mark_new_line: bool,
    dests: Vec<marks::Dest>,
    outlines: Vec<marks::Outline>,
    info: String,
    /// the info dictionary's entries as plain text, for the XMP metadata
    info_text: Vec<(String, String)>,
    docview: String,
}

use fonts::static_glyph_code;

impl Transpiler {
    fn new(opts: &Options) -> Self {
        Transpiler {
            dirs: FontDirs { extra: opts.font_dirs.clone() },
            log: opts.log.clone(),
            unit: 1000,
            line_num: 0,
            page_font_map: HashMap::new(),
            doc_font_map: HashMap::new(),
            widths: HashMap::new(),
            name_maps: HashMap::new(),
            used_chars: HashMap::new(),
            embedded: HashMap::new(),
            encodings: HashMap::new(),
            high_glyphs: HashMap::new(),
            high_widths: HashMap::new(),
            unicode: HashMap::new(),
            font_names: HashMap::new(),
            overflow: HashMap::new(),
            overflow_names: HashMap::new(),
            cid: HashMap::new(),
            type1_only: std::env::var_os("MATO_PDF_TYPE1").is_some(),
            doc: None,
            cur_page: None,
            actual_open: false,
            cur_page_font: None,
            cur_font: None,
            size_mpt: 11000,
            cur_x: 0,
            cur_y: 0,
            mark: None,
            suspended_mark: None,
            mark_new_line: false,
            dests: Vec::new(),
            outlines: Vec::new(),
            info: String::new(),
            info_text: Vec::new(),
            docview: String::new(),
        }
    }

    fn fp(&self, v: u64) -> FixPoint {
        FixPoint::from(v, self.unit)
    }

    fn units_to_milli(&self, u: i64) -> i64 {
        (u * 1000) / self.unit as i64
    }

    fn doc(&mut self) -> Result<&mut Document, String> {
        self.doc.as_mut().ok_or_else(|| "StateError".to_string())
    }

    /// the current page, which also holds the current text object
    fn page(&mut self) -> Result<&mut pdf::Page, String> {
        let p = self.cur_page.ok_or("StateError")?;
        Ok(&mut self.doc.as_mut().ok_or("StateError")?.pages[p])
    }

    fn text(&mut self) -> Result<&mut pdf::Text, String> {
        Ok(&mut self.page()?.text)
    }

    fn mark_glyph(&mut self) {
        if self.mark_new_line {
            if let (Some(p), Some(d)) = (self.cur_page, self.doc.as_ref()) {
                let t = &d.pages[p].text;
                if let Some(m) = self.mark.as_mut() {
                    m.x = t.e.milli();
                    m.y = t.f.milli();
                }
            }
            self.mark_new_line = false;
        }
    }

    /// the open link's rectangle, closed at the current x
    fn put_hot_spot(&mut self) {
        let Some(m) = self.mark.clone() else { return };
        let (Some(p), Some(doc)) = (self.cur_page, self.doc.as_mut()) else { return };
        let e = doc.pages[p].text.e.milli();
        let content = format!(
            // /F 4: printed with the page, as PDF/A wants of every annotation
            "/Type /Annot {} /F 4 /Rect [{} {} {} {}]",
            marks::link_dict(&m.dict),
            marks::fmt_milli(m.x),
            marks::fmt_milli(m.y + m.rsb),
            marks::fmt_milli(e + m.lead),
            marks::fmt_milli(m.y + m.rst)
        );
        let obj = doc.add_raw(content.into_bytes(), None);
        doc.pages[p].annots.push(obj);
    }

    fn handle_mark(&mut self, sub: &str, rest: &str) {
        match sub {
            "markstart" => {
                let mut it = rest.split(' ').filter(|s| !s.is_empty());
                let mut num = || it.next().and_then(parse_i64);
                let (Some(a), Some(b), Some(c)) = (num(), num(), num()) else { return };
                // the annotation: what follows the three numbers
                let mut r = rest;
                for _ in 0..3 {
                    r = r.trim_start_matches(' ');
                    r = &r[r.find(' ').unwrap_or(r.len())..];
                }
                let dict = r.trim_start_matches(' ').to_string();
                let (Some(p), Some(d)) = (self.cur_page, self.doc.as_ref()) else { return };
                let t = &d.pages[p].text;
                let lead = self.units_to_milli(c);
                self.mark = Some(Mark {
                    x: t.e.milli() - lead,
                    y: t.f.milli(),
                    rst: self.units_to_milli(a + c),
                    rsb: self.units_to_milli(b - c),
                    lead,
                    dict,
                });
                self.mark_new_line = false;
            }
            "markend" => {
                self.put_hot_spot();
                self.mark = None;
            }
            "marksuspend" => {
                if let Some(m) = self.mark.take() {
                    self.suspended_mark = Some(m);
                }
            }
            "markrestart" => {
                if let Some(m) = self.suspended_mark.take() {
                    self.mark = Some(m);
                }
            }
            _ => {}
        }
    }

    /// `x X ps:exec [... pdfmark`
    fn handle_pdfmark(&mut self, x_arg: &str) {
        let Some(open) = x_arg.find('[') else { return };
        let Some(close) = x_arg.rfind("pdfmark") else { return };
        if close <= open {
            return;
        }
        match marks::parse_pdfmark(&x_arg[open + 1..close]) {
            marks::Pdfmark::Dest { name, y_units } => {
                let Some(p) = self.cur_page else { return };
                let Some(doc) = self.doc.as_ref() else { return };
                let page = &doc.pages[p];
                let h = page.y as i64 * 1000;
                // gropdf: the view's y is the negated groff position
                let y = (h + self.units_to_milli(y_units)).clamp(0, h);
                self.dests.push(marks::Dest { name: name.to_string(), page_obj: page.obj_num, y });
            }
            // mom's bookmark for a document without a title is `\|`: an
            // empty entry above all others; leave it out
            marks::Pdfmark::Out { title, dest, level } => {
                if marks::text_string(title.as_bytes()) != "()" {
                    self.outlines.push(marks::Outline { title: title.to_string(), dest: dest.to_string(), level });
                }
            }
            marks::Pdfmark::DocInfo { key, value } => {
                if key == "Producer" {
                    return;
                }
                // mom's AUTHOR joins the names with ", " and cuts one
                // character too few: "Some One,"
                let value = if key == "Author" { value.trim_end_matches([',', ' ']) } else { value };
                // PDF/A wants a date here in XMP as well; mato writes none,
                // so that a document gives the same file every time
                if key == "CreationDate" || key == "ModDate" {
                    return;
                }
                self.info.push_str(&format!("/{key} {}\n", marks::text_string(value.as_bytes())));
                self.info_text.push((key.to_string(), marks::text_plain(value.as_bytes())));
            }
            marks::Pdfmark::DocView(v) => {
                self.docview.push_str(v);
                self.docview.push('\n');
            }
            marks::Pdfmark::Other => {}
        }
    }

    /// destinations, the bookmark tree and the document info
    fn finish_navigation(&mut self) {
        let doc = self.doc.as_mut().expect("document");
        if !self.dests.is_empty() {
            let mut d = String::new();
            for dest in &self.dests {
                d.push_str(&format!(
                    "/{} [{} 0 R /FitH {}]\n",
                    marks::pdf_name(dest.name.as_bytes()),
                    dest.page_obj,
                    marks::fmt_milli(dest.y)
                ));
            }
            let obj = doc.add_raw(d.into_bytes(), None);
            doc.add_catalog_entries(&format!("/Dests {obj} 0 R\n"));
        }
        if !self.outlines.is_empty() {
            let tree = marks::build_tree(&self.outlines);
            let root = doc.next_obj_num();
            let num = |i: usize| root + 1 + i;
            doc.add_raw(
                format!(
                    "/Type /Outlines /First {} 0 R /Last {} 0 R /Count {}",
                    num(tree.first.expect("first")),
                    num(tree.last.expect("last")),
                    tree.count
                )
                .into_bytes(),
                None,
            );
            for (o, n) in self.outlines.iter().zip(&tree.nodes) {
                let mut e = format!(
                    "/Title {} /Parent {} 0 R",
                    marks::text_string(o.title.as_bytes()),
                    n.parent.map_or(root, num)
                );
                if let Some(p) = n.prev {
                    e.push_str(&format!(" /Prev {} 0 R", num(p)));
                }
                if let Some(p) = n.next {
                    e.push_str(&format!(" /Next {} 0 R", num(p)));
                }
                if let Some(f) = n.first {
                    e.push_str(&format!(" /First {} 0 R /Last {} 0 R /Count {}", num(f), num(n.last.expect("last")), n.count));
                }
                match self.dests.iter().find(|d| d.name == o.dest) {
                    Some(d) => e.push_str(&format!(" /Dest [{} 0 R /FitH {}]", d.page_obj, marks::fmt_milli(d.y))),
                    None => e.push_str(&format!(" /Dest /{}", marks::pdf_name(o.dest.as_bytes()))),
                }
                doc.add_raw(e.into_bytes(), None);
            }
            doc.add_catalog_entries(&format!("/Outlines {root} 0 R\n{}", self.docview));
        }
        // what made the file; no date, so that a document gives the same
        // file every time
        self.info.push_str(concat!("/Producer (mato ", env!("CARGO_PKG_VERSION"), ")"));
        self.info_text.push(("Producer".into(), concat!("mato ", env!("CARGO_PKG_VERSION")).into()));
        let info = self.info.as_bytes().to_vec();
        doc.info_obj = Some(doc.add_raw(info, None));
        doc.add_pdfa(&self.info_text);
    }

    /// `x font N NAME`
    fn handle_x_font<'a>(&mut self, it: &mut impl Iterator<Item = &'a [u8]>) -> Res {
        let num = parse_unsigned(it.next().ok_or("MissingArgument")?)? as usize;
        let name = lossy(it.next().ok_or("MissingArgument")?);
        let doc_font;
        let mut widths_read: Option<GlyphMap> = None;
        if let Some(&f) = self.doc_font_map.get(&num) {
            doc_font = f;
        } else {
            let doc = self.doc.as_mut().ok_or("StateError")?;
            if let Some(std) = StandardFont::for_groff(&name) {
                doc_font = doc.add_standard_font(std);
                // the description's charset puts many glyphs (bullet,
                // quotes, dashes) where StandardEncoding has others
                if let Ok(enc) = self.dirs.encoding(&name) {
                    doc.set_font_encoding(doc_font, std.ps_name(), &fonts::encoding_to_diffs(&enc), None);
                }
            } else if let Some(otf) = (!self.type1_only).then(|| self.dirs.find_opentype(&name, &self.log)).flatten() {
                self.log.dbg(format_args!("{}: embedding OpenType font {} for groff font {name}\n", self.line_num, otf.font_name));
                let (maps, widths) = self.dirs.font_tables(&name).unwrap_or_else(|_| (fonts::FontTables::empty(), None));
                widths_read = widths;
                let doc = self.doc.as_mut().expect("document");
                doc_font = doc.add_cid_font();
                let remap = subsetter::GlyphRemapper::new();
                self.cid.insert(doc_font, CidState { otf, remap, widths: Default::default(), text: Default::default(), missing: HashSet::new() });
                self.encodings.insert(doc_font, maps.encoding);
                self.name_maps.insert(num, maps.name_map);
                self.high_glyphs.insert(num, maps.high_glyphs);
                self.high_widths.insert(num, maps.high_widths);
                self.unicode.insert(num, maps.unicode);
            } else if let Some(fd) = self.dirs.find_type1(&name, &self.log) {
                self.log.dbg(format_args!("{}: embedding Type1 font {} for groff font {name}\n", self.line_num, fd.font_name));
                let (maps, widths) = self.dirs.font_tables(&name).unwrap_or_else(|_| (fonts::FontTables::empty(), None));
                // an empty encoding would replace the Latin-1 default
                let diffs = maps.encoding.iter().any(Option::is_some).then(|| fonts::encoding_to_diffs(&maps.encoding));
                widths_read = widths;
                let doc = self.doc.as_mut().expect("document");
                doc_font = doc.add_embedded_font(&fd, diffs.as_deref(), widths_read.as_ref());
                self.used_chars.insert(doc_font, [false; 256]);
                self.font_names.insert(num, fd.font_name.clone());
                self.embedded.insert(doc_font, fd);
                self.encodings.insert(doc_font, maps.encoding);
                self.name_maps.insert(num, maps.name_map);
                self.high_glyphs.insert(num, maps.high_glyphs);
                self.high_widths.insert(num, maps.high_widths);
                self.unicode.insert(num, maps.unicode);
            } else {
                self.log.err(format_args!("error: could not find font file for: {name}\n"));
                return Ok(());
            }
            self.doc_font_map.insert(num, doc_font);
            let w = match widths_read {
                Some(w) => w,
                None => self.dirs.glyph_map(&name)?,
            };
            self.widths.insert(num, w);
            if !self.name_maps.contains_key(&num) {
                let m = self.dirs.glyph_name_map(&name).unwrap_or_default();
                self.name_maps.insert(num, m);
            }
        }
        let p = self.cur_page.ok_or("StateError")?;
        let doc = self.doc.as_mut().ok_or("StateError")?;
        let page_font = doc.add_font_to_page(p, doc_font);
        self.page_font_map.insert(num, page_font);
        Ok(())
    }

    fn handle_f(&mut self, arg: &[u8]) -> Res {
        let num = parse_unsigned(arg)? as usize;
        self.cur_font = Some(num);
        self.cur_page_font = self.page_font_map.get(&num).copied();
        let Some(pf) = self.cur_page_font else {
            self.log.warn(format_args!("{}: warning: font {num} not registered, skipping font select\n", self.line_num));
            return Ok(());
        };
        let (size, unit) = (self.size_mpt, self.unit);
        self.text()?.select_font(pf, size, unit);
        Ok(())
    }

    fn handle_p(&mut self) -> Res {
        let doc = self.doc.as_mut().ok_or("StateError")?;
        let p = doc.add_page(612, 792);
        if self.cur_x > 0 {
            doc.pages[p].x = self.cur_x;
        }
        if self.cur_y > 0 {
            doc.pages[p].y = self.cur_y;
        }
        // an /ActualText span ends with its page
        if self.actual_open {
            if let Some(old) = self.cur_page {
                doc.pages[old].text.raw_op("EMC");
            }
            self.actual_open = false;
        }
        self.cur_page = Some(p);
        Ok(())
    }

    /// `x X pdf: pdfpic <file> [-L|-C|-R] <width>z <height>z`
    fn handle_pdfpic<'a>(&mut self, it: &mut impl Iterator<Item = &'a [u8]>) -> Res {
        let p = self.cur_page.ok_or("StateError")?;
        if self.doc.is_none() {
            return err("StateError");
        }
        let path = lossy(it.next().ok_or("MissingArgument")?);
        let mut w = it.next().ok_or("MissingArgument")?;
        if w.starts_with(b"-") {
            w = it.next().ok_or("MissingArgument")?;
        }
        let tw = self.fp(zpos(w)?);
        let th = self.fp(zpos(it.next().ok_or("MissingArgument")?)?);
        let doc = self.doc.as_mut().expect("document");
        let (obj, bbox) = match reader::embed_first_page(doc, &path) {
            Ok(r) => r,
            Err(e) => {
                self.log.warn(format_args!("{}: warning: pdfpic: could not embed {path}: error.{e}\n", self.line_num));
                return Ok(());
            }
        };
        let page = &mut doc.pages[p];
        let idx = page.xobjects.len();
        page.xobjects.push(obj);
        let g = &mut page.graphics;
        let y = g.cur_y.sub(th);
        let x = g.cur_x;
        g.place_xobject(idx, x, y, tw, th, bbox[2] - bbox[0], bbox[3] - bbox[1]);
        Ok(())
    }

    /// mato's extension `x X pdf: path`: a shape from the current point,
    /// its paint first (`f=R,G,B` fill, `s=R,G,B` stroke, 0 to 65535 as
    /// troff's `mr`; `overpath` draws after the page's text; `w=` line width, `d=ON,OFF` dash, `j=1` round
    /// joins), then `M x y`, `L x y`, `C x1 y1 x2 y2 x y` and `Z` in
    /// device units, y down
    fn handle_path<'a>(&mut self, it: &mut impl Iterator<Item = &'a [u8]>, over: bool) -> Res {
        let p = self.cur_page.ok_or("StateError")?;
        let unit = self.unit as f64;
        let rgb = |v: &[u8]| -> Result<String, String> {
            let n: Vec<&[u8]> = v.split(|&b| b == b',').collect();
            let [r, g, b] = n[..] else { return err("MissingArgument") };
            Ok(self.rgb(r, g, b)?.to_string())
        };
        let num = |v: &[u8]| -> Result<f64, String> { parse_i64(&lossy(v)).map(|n| n as f64 / unit).ok_or_else(|| "InvalidCharacter".to_string()) };
        let (mut fill, mut stroke) = (None, None);
        let mut paint = Vec::new();
        let mut path = String::new();
        let g = &self.doc.as_ref().ok_or("StateError")?.pages[p].graphics;
        let (x0, y0) = (g.cur_x.as_f64(), g.cur_y.as_f64());
        let mut args: Vec<&[u8]> = it.filter(|a| !a.is_empty()).collect();
        args.reverse();
        let xy = |args: &mut Vec<&[u8]>, path: &mut String| -> Res {
            let x = num(args.pop().ok_or("MissingArgument")?)?;
            let y = num(args.pop().ok_or("MissingArgument")?)?;
            let _ = write!(path, "{:.3} {:.3} ", x0 + x, y0 - y);
            Ok(())
        };
        while let Some(a) = args.pop() {
            match a {
                b"M" | b"L" => {
                    xy(&mut args, &mut path)?;
                    path.push_str(if a == b"M" { "m " } else { "l " });
                }
                b"C" => {
                    for _ in 0..3 {
                        xy(&mut args, &mut path)?;
                    }
                    path.push_str("c ");
                }
                b"Z" => path.push_str("h "),
                _ if a.starts_with(b"f=") => fill = Some(rgb(&a[2..])?),
                _ if a.starts_with(b"s=") => stroke = Some(rgb(&a[2..])?),
                _ if a.starts_with(b"w=") => paint.push(format!("{:.3} w", num(&a[2..])?)),
                _ if a.starts_with(b"d=") => {
                    let n: Vec<&[u8]> = a[2..].split(|&b| b == b',').collect();
                    let [on, off] = n[..] else { return err("MissingArgument") };
                    paint.push(format!("[{:.3} {:.3}] 0 d", num(on)?, num(off)?));
                }
                b"j=1" => paint.push("1 j".into()),
                _ => return err("InvalidCharacter"),
            }
        }
        let op = match (&fill, &stroke) {
            (Some(_), Some(_)) => "B",
            (Some(_), None) => "f",
            (None, Some(_)) => "S",
            (None, None) => "n",
        };
        let mut ops = String::from("q ");
        if let Some(c) = fill {
            let _ = write!(ops, "{c} rg ");
        }
        if let Some(c) = stroke {
            let _ = write!(ops, "{c} RG ");
        }
        for p in paint {
            ops.push_str(&p);
            ops.push(' ');
        }
        ops.push_str(&path);
        ops.push_str(op);
        ops.push_str(" Q");
        if over {
            self.doc()?.pages[p].overlay.push(ops);
        } else {
            self.doc()?.pages[p].graphics.raw(ops);
        }
        Ok(())
    }

    fn handle_x(&mut self, line: &[u8]) -> Res {
        if line.len() <= 2 {
            return Ok(());
        }
        let mut it = line[2..].split(|&b| b == b' ');
        let sub = it.next().unwrap_or_default();
        match sub {
            // a second one would start a document that the current page
            // is not part of
            b"init" if self.doc.is_some() => {
                self.log.warn(format_args!("{}: warning: x init again, ignored\n", self.line_num));
            }
            b"init" => self.doc = Some(Document::default()),
            b"font" => self.handle_x_font(&mut it)?,
            b"res" => {
                let res = parse_unsigned(it.next().ok_or("MissingArgument")?)?;
                // positions are divided by it
                if res < 72 {
                    return err("BadResolution");
                }
                self.unit = res / 72;
            }
            b"T" => {
                let arg = it.next().ok_or("MissingArgument")?;
                if !arg.starts_with(b"pdf") {
                    self.log.dbg(format_args!("error: unexpected output type: {}", lossy(arg)));
                    return err("WrongDevice");
                }
            }
            b"X" => {
                let Some(arg) = it.next() else { return Ok(()) };
                if let Some(i) = find(arg, b"papersize") {
                    if i != 0 {
                        self.log.warn(format_args!("{}: warning: unexpected index: {i}\n", self.line_num));
                        return Ok(());
                    }
                    let Some(eq) = arg.iter().position(|&b| b == b'=') else { return Ok(()) };
                    let p = self.cur_page.ok_or("StateError")?;
                    let mut sizes = arg[eq + 1..].split(|&b| b == b',');
                    let x = self.fp(zpos(sizes.next().ok_or("MissingArgument")?)?);
                    let page = &mut self.doc.as_mut().ok_or("StateError")?.pages[p];
                    if x.integer != page.x {
                        page.x = x.integer;
                        self.cur_x = x.integer;
                    }
                    let y = self.fp(zpos(sizes.next().ok_or("MissingArgument")?)?);
                    let page = &mut self.doc.as_mut().ok_or("StateError")?.pages[p];
                    if y.integer != page.y {
                        page.y = y.integer;
                        self.cur_y = y.integer;
                    }
                } else if arg == b"pdf:" {
                    let Some(sub) = it.next() else { return Ok(()) };
                    // what follows the sub-command, as Zig's split `rest()`
                    let rest_of = |line: &[u8]| -> String {
                        let skip = 2 + "X pdf: ".len() + sub.len() + 1;
                        lossy(line.get(skip..).unwrap_or_default())
                    };
                    if sub == b"pdfpic" {
                        self.handle_pdfpic(&mut it)?;
                    } else if sub == b"path" || sub == b"overpath" {
                        self.handle_path(&mut it, sub == b"overpath")?;
                    } else if sub == b"rotate" {
                        // mato's extension: the text that follows turned
                        // by an angle (degrees, counterclockwise) about
                        // the current point; `rotate 0` ends it
                        let p = self.cur_page.ok_or("StateError")?;
                        let deg: f64 = lossy(it.next().ok_or("MissingArgument")?).parse().map_err(|_| "InvalidCharacter")?;
                        let page = &mut self.doc.as_mut().ok_or("StateError")?.pages[p];
                        let (x, y) = (page.graphics.cur_x, page.graphics.cur_y);
                        page.text.new_line();
                        page.text.rot = (deg != 0.0).then(|| {
                            let r = deg.to_radians();
                            (r.cos(), r.sin(), x, y)
                        });
                        page.text.flush_pos();
                    } else if sub == b"hscale" {
                        // mato's extension (font expansion): the glyphs
                        // that follow scaled horizontally, in 1/100000;
                        // `hscale 100000` ends it
                        let p = self.cur_page.ok_or("StateError")?;
                        let v = parse_unsigned(it.next().ok_or("MissingArgument")?)?;
                        let page = &mut self.doc.as_mut().ok_or("StateError")?.pages[p];
                        page.text.new_line();
                        page.text.hscale = v as f64 / 100_000.0;
                    } else if sub.starts_with(b"mark") {
                        let rest = rest_of(line);
                        self.handle_mark(&lossy(sub), &rest);
                    } else if sub == b"actualtext" {
                        // mato's extension: the text the following glyphs
                        // stand for, UTF-16BE in hex, until `actualtextend`
                        if self.cur_page.is_some() {
                            let rest = rest_of(line);
                            let hex = rest.trim_matches([' ', '\t', '\r']);
                            if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                                return Ok(());
                            }
                            self.text()?.raw_op(&format!("/Span <</ActualText <FEFF{hex}>>> BDC"));
                            // /ActualText on marked content: PDF 1.5
                            self.doc()?.require_version((1, 5));
                            self.actual_open = true;
                        }
                    } else if sub == b"actualtextend" && self.cur_page.is_some() {
                        if self.actual_open {
                            self.text()?.raw_op("EMC");
                        }
                        self.actual_open = false;
                    }
                } else if arg.starts_with(b"ps:") {
                    // `ps:exec [... pdfmark`; other PostScript is ignored
                    let x_arg = &line[find(line, b"ps:").expect("ps:")..];
                    if find(x_arg, b"pdfmark").is_some() {
                        self.handle_pdfmark(&lossy(x_arg));
                    }
                } else {
                    self.log.warn(format_args!("{}: warning: unkown x X subcommand: {}\n", self.line_num, lossy(arg)));
                }
            }
            b"trailer" | b"stop" => {}
            _ => self.log.warn(format_args!("{}: warning: unknown x sub-command: {}\n", self.line_num, lossy(sub))),
        }
        Ok(())
    }

    /// a /ToUnicode CMap for the codes of a font the document uses
    fn add_to_unicode(&mut self, font: usize, names: &[Option<String>; 256], umap: &fonts::NameTable<String>) {
        let Some(used) = self.used_chars.get(&font) else { return };
        let mut entries = String::new();
        let mut block = String::new();
        let (mut count, mut in_block) = (0, 0);
        for (b, &u) in used.iter().enumerate() {
            if !u {
                continue;
            }
            let Some(name) = &names[b] else { continue };
            let Some(text) = fonts::glyph_text(umap, name) else { continue };
            block.push_str(&format!("<{b:02X}> <{text}>\n"));
            in_block += 1;
            count += 1;
            // at most 100 entries to a bfchar block
            if in_block == 100 {
                entries.push_str(&format!("100 beginbfchar\n{block}endbfchar\n"));
                block.clear();
                in_block = 0;
            }
        }
        if in_block > 0 {
            entries.push_str(&format!("{in_block} beginbfchar\n{block}endbfchar\n"));
        }
        if count == 0 {
            return;
        }
        let cmap = format!(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n{entries}endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend"
        );
        let doc = self.doc.as_mut().expect("document");
        let obj = doc.add_raw(format!("/Length {}", cmap.len()).into_bytes(), Some(cmap.into_bytes()));
        doc.set_to_unicode(font, obj);
        doc.require_version((1, 2));
    }

    /// the slot of a glyph above code 255: a code in one of the font's
    /// further dictionaries, a new one when the last is full
    fn resolve_overflow(&mut self, num: usize, name: &str) -> Option<(usize, u8)> {
        if let Some(loc) = self.overflow_names.get(&num).and_then(|m| m.get(name)) {
            return Some(*loc);
        }
        let ps = self.high_glyphs.get(&num)?.get(name)?;
        let primary = *self.doc_font_map.get(&num)?;
        let font_name = self.font_names.get(&num)?.clone();
        let list = self.overflow.entry(num).or_default();
        let mut slot = 0;
        let mut code = None;
        if let Some(last) = list.last() {
            slot = list.len() - 1;
            code = last.enc.iter().position(Option::is_none).map(|c| c as u8);
        }
        let code = match code {
            Some(c) => c,
            None => {
                let font = self.doc.as_mut()?.add_reencoded_font(primary, &font_name)?;
                self.used_chars.insert(font, [false; 256]);
                list.push(OverflowSlot { font, enc: std::array::from_fn(|_| None) });
                slot = list.len() - 1;
                0
            }
        };
        list[slot].enc[code as usize] = Some(ps);
        self.overflow_names.entry(num).or_default().insert(name.to_string(), (slot, code));
        Some((slot, code))
    }

    /// the CID font of grout font `num`, if it is one
    fn cid_font(&self, num: usize) -> Option<usize> {
        self.doc_font_map.get(&num).copied().filter(|f| self.cid.contains_key(f))
    }

    /// a glyph of a CID font by its PostScript name: its two bytes
    fn cid_glyph(&mut self, num: usize, font: usize, name: &str, width: u64) -> [u8; 2] {
        let line = self.line_num;
        let st = self.cid.get_mut(&font).expect("cid font");
        let old = match st.otf.gids.get(name) {
            Some(g) => g,
            None => {
                if st.missing.insert(name.to_string()) {
                    self.log.warn(format_args!("{line}: warning: {} has no glyph {name}\n", st.otf.font_name));
                }
                0
            }
        };
        let new = st.remap.remap(old);
        st.widths.entry(new).or_insert(width);
        if !st.text.contains_key(&new) {
            if let Some(t) = self.unicode.get(&num).and_then(|u| fonts::glyph_text(u, name)) {
                st.text.insert(new, t);
            }
        }
        new.to_be_bytes()
    }

    /// the PostScript name of code `b` in a font's encoding
    fn code_name(&self, font: usize, b: u8) -> Option<String> {
        self.encodings.get(&font).and_then(|e| e[b as usize].clone()).or_else(|| fonts::glyph_name_for_byte(b).map(str::to_string))
    }

    /// a word of codes in CID font `font` as glyphs: their bytes and widths
    fn cid_word(&mut self, num: usize, font: usize, codes: &[u8], w: &GlyphMap) -> Vec<(Vec<u8>, u64)> {
        codes
            .iter()
            .map(|&b| {
                let name = self.code_name(font, b).unwrap_or_else(|| ".notdef".into());
                (self.cid_glyph(num, font, &name, w[b as usize]).to_vec(), w[b as usize])
            })
            .collect()
    }

    fn track_bytes(&mut self, bytes: &[u8]) {
        let Some(num) = self.cur_font else { return };
        let Some(f) = self.doc_font_map.get(&num) else { return };
        if let Some(set) = self.used_chars.get_mut(f) {
            for &b in bytes {
                set[b as usize] = true;
            }
        }
    }

    fn rgb(&self, r: &[u8], g: &[u8], b: &[u8]) -> Result<Rgb, String> {
        let c = |s: &[u8]| -> Result<FixPoint, String> { Ok(FixPoint::from(parse_unsigned(s)?, 65535)) };
        Ok(Rgb { r: c(r)?, g: c(g)?, b: c(b)? })
    }

    fn handle_d(&mut self, line: &[u8]) -> Res {
        let mut it = line.split(|&b| b == b' ');
        let sub = it.next().unwrap_or_default();
        if !matches!(sub, b"l" | b"t" | b"Fd" | b"Fr") {
            self.log.warn(format_args!("{}: warning: unknown D sub-command: {}\n", self.line_num, lossy(sub)));
            return Ok(());
        }
        let p = self.cur_page.ok_or("StateError")?;
        match sub {
            b"l" => {
                let x = self.fp(zpos(it.next().ok_or("MissingArgument")?)?);
                let y = self.fp(zpos(it.next().ok_or("MissingArgument")?)?);
                self.doc()?.pages[p].graphics.line_to(x, y);
            }
            b"t" => {
                let t = lossy(it.next().ok_or("MissingArgument")?);
                // a negative thickness (pic writes `Dt -1000`) is the
                // default: like groff's gropdf, 4% of the type size
                let t = parse_i64(&t).ok_or("InvalidCharacter")?;
                let t = if t < 0 { self.size_mpt / 25 } else { t as u64 };
                let t = self.fp(t);
                self.doc()?.pages[p].graphics.line_width(t);
            }
            _ => {
                if sub == b"Fr" {
                    let (r, g, b) = (it.next(), it.next(), it.next());
                    let (Some(r), Some(g), Some(b)) = (r, g, b) else { return err("MissingArgument") };
                    let c = self.rgb(r, g, b)?;
                    self.doc()?.pages[p].graphics.set_fill_color(c);
                }
                let mut points = Vec::new();
                for z in it {
                    points.push(self.fp(zpos(z)?));
                }
                self.doc()?.pages[p].graphics.fill_path(&points);
            }
        }
        Ok(())
    }

    fn handle_m(&mut self, line: &[u8]) -> Res {
        let Some(&sub) = line.first() else { return err("MissingArgument") };
        if sub != b'd' && sub != b'r' {
            self.log.warn(format_args!("{}: warning: unknown m sub-command: {}\n", self.line_num, sub as char));
            return Ok(());
        }
        self.text()?;
        if sub == b'd' {
            self.text()?.set_fill_black();
            return Ok(());
        }
        if line.len() < 3 {
            return err("MissingArgument");
        }
        let mut it = line[2..].split(|&b| b == b' ');
        let (r, g, b) = (it.next(), it.next(), it.next());
        let (Some(r), Some(g), Some(b)) = (r, g, b) else { return err("MissingArgument") };
        let c = self.rgb(r, g, b)?;
        self.text()?.set_fill_color(c);
        Ok(())
    }

    fn handle_c(&mut self, line: &[u8]) -> Res {
        if line.len() < 2 {
            self.log.warn(format_args!("{}: warning: C command too short: {}\n", self.line_num, lossy(line)));
            return Ok(());
        }
        let raw = &line[1..];
        let name = lossy(raw);
        self.text()?;
        self.mark_glyph();
        // the font's own name first, then its Unicode name (troff resolves
        // `\[cq]` to the font's `'`), then StandardEncoding's
        let uni = fonts::glyph_unicode_name(&name);
        let low = self
            .cur_font
            .and_then(|f| self.name_maps.get(&f))
            .and_then(|m| m.get(&name).or_else(|| uni.and_then(|u| m.get(u))));
        // StandardEncoding only for a glyph the font does not have above
        // code 255: IBM Plex has `fi` at 1081, and StandardEncoding's
        // `fi` (174) is Plex's `registered`
        let high = self
            .cur_font
            .and_then(|f| self.high_glyphs.get(&f))
            .is_some_and(|h| h.get(&name).or_else(|| uni.and_then(|u| h.get(u))).is_some());
        let code = low.or_else(|| if high { None } else { static_glyph_code(&name) });
        // a CID font: the glyph by its PostScript name, whatever its code
        if let Some((num, font)) = self.cur_font.and_then(|f| Some((f, self.cid_font(f)?))) {
            let found = match code {
                Some(c) => self.code_name(font, c).map(|n| (n, self.widths.get(&num).map_or(0, |w| w[c as usize]))),
                None => {
                    let high = self.high_glyphs.get(&num);
                    let ps = high.and_then(|h| h.get(&name).or_else(|| uni.and_then(|u| h.get(u))));
                    ps.map(|ps| {
                        let w = self.high_widths.get(&num).and_then(|m| m.get(&ps)).unwrap_or(0);
                        (ps, w)
                    })
                }
            };
            if let Some((ps, w)) = found {
                let b = self.cid_glyph(num, font, &ps, w);
                self.text()?.add_without_move(&b);
                return Ok(());
            }
            self.log.warn(format_args!("{}: warning: unhandled glyph name: {name}\n", self.line_num));
            return Ok(());
        }
        if let Some(code) = code {
            self.track_bytes(&[code]);
            // C does not move: an `h` follows
            self.text()?.add_without_move(&[code]);
            return Ok(());
        }
        if let Some(f) = self.cur_font {
            let loc = self.resolve_overflow(f, &name).or_else(|| uni.and_then(|u| self.resolve_overflow(f, u)));
            if let Some((slot, code)) = loc {
                let ov_font = self.overflow[&f][slot].font;
                let p = self.cur_page.ok_or("StateError")?;
                let ov_page = self.doc()?.add_font_to_page(p, ov_font);
                let primary = self.cur_page_font.ok_or("StateError")?;
                let (size, unit) = (self.size_mpt, self.unit);
                let t = self.text()?;
                t.select_font(ov_page, size, unit);
                t.add_without_move(&[code]);
                t.select_font(primary, size, unit);
                if let Some(set) = self.used_chars.get_mut(&ov_font) {
                    set[code as usize] = true;
                }
                return Ok(());
            }
        }
        self.log.warn(format_args!("{}: warning: unhandled glyph name: {name}\n", self.line_num));
        self.text()?.add_without_move(raw);
        Ok(())
    }

    fn handle_cmd(&mut self, line: &[u8]) -> Res {
        let Some(&cmd) = line.first() else { return Ok(()) };
        let arg = &line[1..];
        match cmd {
            b'p' => self.handle_p(),
            b'f' => self.handle_f(arg),
            b'x' => self.handle_x(line),
            b'C' => self.handle_c(line),
            b'D' => self.handle_d(arg),
            b'm' => self.handle_m(arg),
            b's' => {
                self.size_mpt = parse_unsigned(arg)?;
                let Some(pf) = self.cur_page_font else {
                    self.log.warn(format_args!("{}: warning: no font selected for size change, skipping\n", self.line_num));
                    return Ok(());
                };
                let (size, unit) = (self.size_mpt, self.unit);
                self.text()?.select_font(pf, size, unit);
                Ok(())
            }
            b't' => {
                let Some(f) = self.cur_font else {
                    self.log.warn(format_args!("{}: warning: no font active for 't' command, skipping\n", self.line_num));
                    return Ok(());
                };
                let Some(&w) = self.widths.get(&f) else {
                    self.log.warn(format_args!("{}: warning: no glyph map for font {f}, skipping\n", self.line_num));
                    return Ok(());
                };
                self.text()?;
                self.track_bytes(arg);
                self.mark_glyph();
                let (size, unit) = (self.size_mpt, self.unit);
                let cid = self.cid_font(f).map(|font| self.cid_word(f, font, arg, &w));
                let t = self.text()?;
                // every word at a position of its own, not after the last
                // in the font's widths
                t.new_line();
                t.flush_pos();
                match cid {
                    Some(g) => t.add_glyphs(&g.into_iter().flat_map(|(b, _)| b).collect::<Vec<u8>>(), pdf::advance(arg, &w, size, unit)),
                    None => t.add_word(arg, &w, size, unit),
                }
                Ok(())
            }
            b'u' => {
                let mut it = arg.split(|&b| b == b' ');
                let n = it.next().unwrap_or_default();
                let tracking = parse_unsigned(n).unwrap_or(0);
                let word = it.next().ok_or("MissingArgument")?;
                let Some(f) = self.cur_font else {
                    self.log.warn(format_args!("{}: warning: no font active for 'u' command, skipping\n", self.line_num));
                    return Ok(());
                };
                let Some(&w) = self.widths.get(&f) else {
                    self.log.warn(format_args!("{}: warning: no glyph map for font {f}, skipping\n", self.line_num));
                    return Ok(());
                };
                self.text()?;
                self.track_bytes(word);
                self.mark_glyph();
                let (size, unit) = (self.size_mpt, self.unit);
                let cid = self.cid_font(f).map(|font| self.cid_word(f, font, word, &w));
                let t = self.text()?;
                match (cid, tracking) {
                    (Some(g), 0) => t.add_glyphs(&g.into_iter().flat_map(|(b, _)| b).collect::<Vec<u8>>(), pdf::advance(word, &w, size, unit)),
                    (Some(g), _) => t.add_glyphs_tracked(&g, size, unit, tracking),
                    (None, 0) => t.add_word(word, &w, size, unit),
                    (None, _) => t.add_word_tracked(word, &w, size, unit, tracking),
                }
                Ok(())
            }
            b'w' => self.handle_cmd(arg),
            b'n' => {
                self.text()?.new_line();
                // a link that goes on gets a rectangle per line
                if self.mark.is_some() {
                    self.put_hot_spot();
                }
                self.mark_new_line = true;
                Ok(())
            }
            b'V' => {
                self.text()?;
                let v = self.fp(zpos(arg)?);
                let page = self.page()?;
                if v.integer <= page.y {
                    let v = v.subtract_from(page.y);
                    page.text.set_f(v);
                    page.graphics.cur_y = v;
                }
                Ok(())
            }
            b'h' => {
                let h = self.fp(zpos(arg)?);
                self.text()?.add_e(h);
                Ok(())
            }
            b'v' => {
                let v = self.fp(zpos(arg)?);
                self.text()?.add_f(v);
                Ok(())
            }
            b'H' => {
                self.text()?;
                let h = self.fp(zpos(arg)?);
                let page = self.page()?;
                page.text.set_e(h);
                page.graphics.cur_x = h;
                Ok(())
            }
            _ => {
                self.log.warn(format_args!("{}: warning: unknown command: {}\n", self.line_num, cmd as char));
                Ok(())
            }
        }
    }

    fn finish(mut self) -> Result<Vec<u8>, String> {
        if self.doc.is_none() {
            return Ok(Vec::new());
        }
        // the further dictionaries' encodings and widths
        for (num, list) in &self.overflow {
            let Some(font_name) = self.font_names.get(num) else { continue };
            let widths_by_name = self.high_widths.get(num);
            for ov in list {
                let mut widths = [0u64; 256];
                for (b, n) in ov.enc.iter().enumerate() {
                    if let (Some(n), Some(wm)) = (n, widths_by_name) {
                        widths[b] = wm.get(n).unwrap_or(0);
                    }
                }
                let diffs = fonts::encoding_to_diffs(&ov.enc);
                self.doc.as_mut().expect("document").set_font_encoding(ov.font, font_name, &diffs, Some(&widths));
            }
        }
        // a /ToUnicode CMap for every embedded font dictionary, by font
        // number: the objects are numbered in this order
        let mut nums: Vec<usize> = self.doc_font_map.keys().copied().collect();
        nums.sort_unstable();
        for &num in &nums {
            let primary = self.doc_font_map[&num];
            if !self.embedded.contains_key(&primary) {
                continue;
            }
            let Some(umap) = self.unicode.get(&num).cloned() else { continue };
            let names: [Option<String>; 256] = std::array::from_fn(|b| {
                self.encodings
                    .get(&primary)
                    .and_then(|e| e[b].clone())
                    .or_else(|| fonts::glyph_name_for_byte(b as u8).map(str::to_string))
            });
            self.add_to_unicode(primary, &names, &umap);
            let ovs: Vec<(usize, FontEncoding)> =
                self.overflow.get(&num).map(|l| l.iter().map(|o| (o.font, o.enc.clone())).collect()).unwrap_or_default();
            for (font, enc) in ovs {
                self.add_to_unicode(font, &enc, &umap);
            }
        }
        // each embedded font with only the glyphs used, in its own
        // encoding and the further ones
        for &num in &nums {
            let primary = self.doc_font_map[&num];
            let Some(fd) = self.embedded.get(&primary) else { continue };
            let mut needed: HashSet<String> = HashSet::new();
            needed.insert(".notdef".into());
            if let Some(used) = self.used_chars.get(&primary) {
                let enc = self.encodings.get(&primary);
                for (b, &u) in used.iter().enumerate() {
                    if !u {
                        continue;
                    }
                    let name = enc.and_then(|e| e[b].clone()).or_else(|| fonts::glyph_name_for_byte(b as u8).map(str::to_string));
                    if let Some(n) = name {
                        needed.insert(n);
                    }
                }
            }
            for ov in self.overflow.get(&num).into_iter().flatten() {
                let Some(used) = self.used_chars.get(&ov.font) else { continue };
                for (b, &u) in used.iter().enumerate() {
                    if let (true, Some(n)) = (u, &ov.enc[b]) {
                        needed.insert(n.clone());
                    }
                }
            }
            let sub = subset::subset(fd, &needed)?;
            let doc = self.doc.as_mut().expect("document");
            if let Some(Some(ff)) = doc.font_files.get_mut(primary) {
                ff.data = sub.data;
                ff.length1 = sub.length1;
                ff.length2 = sub.length2;
                ff.length3 = sub.length3;
            }
        }
        // each CID font with the glyphs used, numbered as first used
        let mut cids: Vec<usize> = self.cid.keys().copied().collect();
        cids.sort_unstable();
        for font in cids {
            let st = &self.cid[&font];
            let sub = subsetter::subset(&st.otf.data, st.otf.index, &st.remap).map_err(|e| format!("subsetting {}: {e:?}", st.otf.font_name))?;
            let data = if st.otf.cff {
                let face = ttf_parser::RawFace::parse(&sub, 0).map_err(|e| format!("{}: {e}", st.otf.font_name))?;
                face.table(ttf_parser::Tag::from_bytes(b"CFF ")).ok_or("subset without CFF table")?.to_vec()
            } else {
                sub
            };
            // the subset's tag: six letters from the glyphs it has
            let mut h = st.otf.font_name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
            for g in st.remap.remapped_gids() {
                for b in g.to_be_bytes() {
                    h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                }
            }
            let tag: String = (0..6).map(|i| char::from(b'A' + ((h >> (i * 5)) % 26) as u8)).collect();
            let mut widths = String::new();
            for (g, w) in &st.widths {
                let _ = write!(widths, "{g} [{w}] ");
            }
            let mut entries = String::new();
            let pairs: Vec<(&u16, &String)> = st.text.iter().collect();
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
            let o = &st.otf;
            let p = pdf::CidFont {
                base_font: format!("{tag}+{}", o.font_name),
                cff: o.cff,
                data,
                bbox: o.bbox,
                italic_angle: o.italic_angle,
                // as for the Type 1 fonts: from the bounding box (the
                // font's own ascender and descender are line spacing;
                // text extraction groups lines by these)
                ascent: if o.bbox[3] > 0 { o.bbox[3] } else { o.ascent },
                descent: if o.bbox[1] < 0 { o.bbox[1] } else { o.descent },
                cap_height: o.cap_height,
                flags: o.flags,
                widths: widths.trim_end().to_string(),
                to_unicode,
            };
            self.doc.as_mut().expect("document").finish_cid_font(font, &p);
        }
        self.finish_navigation();
        Ok(self.doc.as_ref().expect("document").write())
    }
}

/// where `n` first occurs in `h`
fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    memchr::memmem::find(h, n)
}

/// where `n` first occurs in `h` at or after `from`
fn find_from(h: &[u8], from: usize, n: &[u8]) -> Option<usize> {
    memchr::memmem::find(h.get(from..)?, n).map(|i| i + from)
}

/// where `n` last occurs in `h`
fn rfind(h: &[u8], n: &[u8]) -> Option<usize> {
    memchr::memmem::rfind(h, n)
}

/// grout in, PDF out. An empty result: the input had no `x init`.
pub fn grout_to_pdf(input: &[u8], opts: &Options) -> Result<Vec<u8>, String> {
    let mut t = Transpiler::new(opts);
    for line in fonts::lines(input) {
        if line.is_empty() {
            break;
        }
        t.line_num += 1;
        if line[0] == b'+' {
            continue;
        }
        // one command we cannot read must not cost the whole PDF
        if let Err(e) = t.handle_cmd(line) {
            if e == "WrongDevice" {
                return Err(e);
            }
            t.log.err(format_args!("{}: error: {e}: {}\n", t.line_num, lossy(line)));
        }
    }
    t.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_of_text() {
        let grout = b"x T pdf\nx res 72000 1 1\nx init\np1\nx font 5 TR\nf5\ns10000\nV100000\nH72000\nthello\nn12000 0\nx trailer\nV792000\nx stop\n";
        let pdf = grout_to_pdf(grout, &Options { font_dirs: Vec::new(), log: Log::default() }).unwrap();
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.starts_with("%PDF-1.1\n%"), "{s}");
        assert!(s.contains("1 0 obj\n<<\n/Type /Pages\n/Kids [3 0 R ]\n/Count 1\n>>\n"), "{s}");
        assert!(s.contains("/Producer (mato "));
        assert!(s.contains("/BaseFont /Times-Roman"));
        assert!(s.ends_with("%%EOF\n") || s.contains("startxref\n"));
    }

    /// inputs the fuzzer (examples/fuzz.rs) found panicking
    #[test]
    fn bad_input_is_no_panic() {
        let run = |g: &str| grout_to_pdf(g.as_bytes(), &Options { font_dirs: Vec::new(), log: Log::default() });
        // a resolution below 72 would make the unit 0, a divisor
        let _ = run("x T pdf\nx res 0 1 1\nx init\np1\nx font 5 TR\nf5\ns10000\nH72000\nthello\nn12000 0\nx stop\n");
        // a second init: the current page was in the first document
        let pdf = run("x T pdf\nx res 72000 1 1\nx init\np1\nx init\nx font 5 TR\nf5\ns10000\nH72000\nthello\nn12000 0\nx stop\n");
        assert!(pdf.is_ok());
        // a tracked word at type size 0
        let _ = run("x T pdf\nx res 72000 1 1\nx init\np1\nx font 5 TR\nf5\ns0\nH72000\nu100 hello\nn12000 0\nx stop\n");
    }

    /// a font with `matofont`'s OpenType file goes in as a CID font;
    /// needs Alegreya and its installed description (else skipped)
    #[test]
    fn an_opentype_font_is_a_cid_font() {
        let otf = std::path::Path::new("/usr/share/fonts/OTF/Alegreya-Regular.otf");
        let desc = crate::data::dirs().into_iter().map(|d| d.join("devpdf/AlegreyaR")).find(|p| p.exists());
        let (Ok(data), Some(desc)) = (std::fs::read(otf), desc) else {
            eprintln!("skipped: no Alegreya");
            return;
        };
        let dir = std::env::temp_dir().join(format!("mato-cid-test-{}", std::process::id()));
        let dev = dir.join("devpdf");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::copy(desc, dev.join("AlegreyaR")).unwrap();
        let (font, map) = crate::otf::opentype(&data, 0, None).unwrap();
        std::fs::write(dev.join("AlegreyaR.otf"), font).unwrap();
        std::fs::write(dev.join("AlegreyaR.gid"), map).unwrap();
        let grout = b"x T pdf\nx res 72000 1 1\nx init\np1\nx font 1 AlegreyaR\nf1\ns10000\nV100000\nH72000\ntHamburg\nh1000\nCfi\nh5000\nu100 Ende\nn12000 0\nx trailer\nV792000\nx stop\n";
        let log = Log::recording();
        let pdf = grout_to_pdf(grout, &Options { font_dirs: vec![dir.clone()], log: log.clone() }).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.starts_with("%PDF-1.3"), "{}", &s[..20]);
        for want in ["/Subtype /Type0", "/Encoding /Identity-H", "/Subtype /CIDFontType0\n", "/Subtype /CIDFontType0C", "/ToUnicode", "+Alegreya-Regular"] {
            assert!(s.contains(want), "no {want}");
        }
        assert!(!s.contains("/Subtype /Type1"));
        assert!(log.messages().is_empty(), "{}", log.messages());
        // H a m b u r g, the ligature, E n d e: twelve glyphs, numbered as
        // first used, after .notdef
        let w = s.split("/W [").nth(1).unwrap().split("]\n").next().unwrap();
        assert!(w.starts_with("1 [") && w.contains(" 12 [") && !w.contains(" 13 ["), "{w}");
    }

    #[test]
    fn positions_parse_like_grout() {
        assert_eq!(zpos(b"123000z"), Ok(123_000));
        assert_eq!(zpos(b"42"), Ok(42));
        assert!(zpos(b"-5").is_err());
        assert!(zpos(b"z").is_err());
    }
}
