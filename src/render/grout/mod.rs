//! grout rendering backend: typesets the syntax tree itself (Knuth-Plass
//! line breaking, hyphenation, page building) and writes groff's
//! intermediate output (groff_out(5)), which gropdf / gropdf_zig turn
//! into PDF. No troff, no mom involved.
//!
//! Stage 1: paragraphs, headings, inline styles, page numbers. The
//! geometry mirrors the diary preamble (A5, Alegreya 11pt).
pub mod font;
pub mod hyph;
pub mod para;

use std::fmt::Write as _;

use crate::syntax::Tree;
use crate::Render;
use font::Font;
use hyph::Hyphenator;
use para::{Breaker, Fonts, InChar, Line, ParaBuilder, Style};

/// basic units per point (devpdf: res 72000 per inch)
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
    pub family: String,
    pub hyphenation_file: Option<String>,
}

impl PageStyle {
    /// what preamble.mom of the diary sets up
    pub fn diary() -> PageStyle {
        PageStyle {
            paper_width: 421_000,
            paper_height: 595_000,
            left: 72_000,
            right: 72_000,
            top: 54_000,
            bottom: 54_000,
            size: 11 * PT,
            leading: 13_167,
            para_indent: 16_500,
            family: "Alegreya".into(),
            hyphenation_file: Some("hyphen.den".into()),
        }
    }

    pub fn line_length(&self) -> i32 {
        self.paper_width - self.left - self.right
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Face {
    R,
    I,
    B,
    BI,
    Code,
}

enum Block {
    Para { items: Vec<para::Item>, indent: bool },
    Heading { items: Vec<para::Item> },
    Space,
}

pub struct Renderer {
    style: PageStyle,
    fonts: Fonts,
    font_names: Vec<String>,
    hyph: Option<Hyphenator>,
    pub warnings: Vec<String>,
}

pub fn new(style: PageStyle) -> Result<Renderer, String> {
    let fam = &style.family;
    let mut font_names: Vec<String> = ["R", "I", "B", "BI"].iter().map(|s| format!("{fam}{s}")).collect();
    font_names.push("IosevkaCurlySlabR".into());
    let mut fonts = Vec::new();
    for n in &font_names {
        fonts.push(Font::load(n)?);
    }
    let hyph = match &style.hyphenation_file {
        Some(f) => Some(Hyphenator::load(f)?),
        None => None,
    };
    Ok(Renderer { style, fonts: Fonts { fonts }, font_names, hyph, warnings: Vec::new() })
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
            Some('&') | Some('%') | Some(':') => {}
            Some('-') => out.push(InChar::Name("mi".into())),
            Some('e') | Some('\\') => out.push(InChar::Char('\\')),
            Some('~') | Some(' ') => out.push(InChar::Char('\u{a0}')),
            Some(o) => out.push(InChar::Char(o)),
            None => out.push(InChar::Char('\\')),
        }
    }
    out
}

struct Collector<'a> {
    r: &'a Renderer,
    blocks: Vec<Block>,
    cur: Option<ParaBuilder<'a>>,
    after_heading: bool,
    /// set text in capitals (heading styles with CAPS)
    caps: bool,
    warnings: Vec<String>,
}

impl<'a> Collector<'a> {
    fn style(&self, face: Face, size: i32) -> Style {
        let font = match face {
            Face::R => 0,
            Face::I => 1,
            Face::B => 2,
            Face::BI => 3,
            Face::Code => 4,
        };
        let size = if face == Face::Code { size * 80 / 100 } else { size };
        Style { font, size }
    }

    fn builder(&mut self) -> &mut ParaBuilder<'a> {
        let r = self.r;
        self.cur.get_or_insert_with(|| ParaBuilder::new(&r.fonts, r.hyph.as_ref()))
    }

    fn end_para(&mut self) {
        if let Some(b) = self.cur.take() {
            if b.is_empty() {
                return;
            }
            let (items, w) = b.finish();
            self.warnings.extend(w);
            let indent = !self.after_heading && self.blocks.iter().any(|b| matches!(b, Block::Para { .. }));
            self.blocks.push(Block::Para { items, indent });
            self.after_heading = false;
        }
    }

    fn text(&mut self, s: &str, face: Face, size: i32) {
        let st = self.style(face, size);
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
        match t {
            Tree::Document(_, b) => self.walk(b, face, size),
            Tree::Cat(a, b) => {
                self.walk(a, face, size);
                self.walk(b, face, size);
            }
            Tree::Paragraph() => self.end_para(),
            Tree::Literal(s) => self.text(s, face, size),
            Tree::EscapeLit(s) | Tree::PreformattedLiteral(s) => {
                let st = self.style(face, size);
                for ch in s.chars() {
                    self.builder().push_char(InChar::Char(ch), st);
                }
            }
            Tree::LineBreak() => {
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
            Tree::EnDash => {
                let st = self.style(face, size);
                self.builder().push_char(InChar::Name("en".into()), st);
            }
            Tree::DropCap(c, _lines) => {
                // stage 1: no drop caps yet, just the letter
                let st = self.style(face, size);
                self.builder().push_char(InChar::Char(*c as char), st);
            }
            Tree::Heading(b, level, _name) => {
                self.end_para();
                // mato level n is mom's HEADING n+1 (see groff/mom.rs);
                // styles as in the diary preamble's HEADING_STYLE lines.
                // level 3 (a left margin note in mom) is not handled yet.
                let (hface, hsize, caps) = match level {
                    0 => (Face::R, size - PT, true),
                    1 => (Face::B, size - 4 * PT, true),
                    _ => (Face::I, size - PT, false),
                };
                let mut sub = Collector { r: self.r, blocks: Vec::new(), cur: None, after_heading: false, caps, warnings: Vec::new() };
                sub.walk(b, hface, hsize);
                let items = sub.cur.take().map(|b| b.finish().0).unwrap_or_default();
                self.warnings.extend(sub.warnings);
                self.blocks.push(Block::Heading { items });
                self.after_heading = true;
            }
            Tree::VSpace() => {
                self.end_para();
                self.blocks.push(Block::Space);
            }
            Tree::Empty() => {}
            other => {
                let name = format!("{other:?}");
                let name = name.split('(').next().unwrap_or("?");
                self.warnings.push(format!("not supported yet: {name}"));
            }
        }
    }
}

/// a line placed on a page
struct Placed {
    y: i32,
    x: i32,
    line: Line,
}

impl Renderer {
    fn set_lines(&self, blocks: &[Block]) -> Vec<Vec<Placed>> {
        let s = &self.style;
        let ll = s.line_length();
        let mut breaker = Breaker::default();
        let mut pages: Vec<Vec<Placed>> = vec![Vec::new()];
        let first_baseline = s.top + s.leading;
        let last_baseline = s.paper_height - s.bottom;
        let mut y = first_baseline;
        let mut at_top = true;
        let mut i = 0;
        while i < blocks.len() {
            match &blocks[i] {
                Block::Space => {
                    if !at_top {
                        y += s.leading;
                    }
                }
                Block::Heading { items, .. } => {
                    if !at_top {
                        y += s.leading;
                    }
                    let lines = breaker.break_paragraph(items, ll, 0, (0, 0));
                    // keep with next: heading + 4 lines must fit
                    let need = (lines.len() as i32 + 4) * s.leading;
                    if y - s.leading + need > last_baseline && !at_top {
                        pages.push(Vec::new());
                        y = first_baseline;
                    }
                    for l in lines {
                        pages.last_mut().unwrap().push(Placed { y, x: s.left, line: l });
                        y += s.leading;
                    }
                    at_top = false;
                }
                Block::Para { items, indent } => {
                    let first = if *indent { (1, s.para_indent) } else { (0, 0) };
                    let lines = breaker.break_paragraph(items, ll, 0, first);
                    for l in lines {
                        if y > last_baseline {
                            pages.push(Vec::new());
                            y = first_baseline;
                        }
                        pages.last_mut().unwrap().push(Placed { y, x: s.left, line: l });
                        y += s.leading;
                    }
                    at_top = false;
                }
            }
            if y > last_baseline {
                pages.push(Vec::new());
                y = first_baseline;
                at_top = true;
            }
            i += 1;
        }
        if pages.len() > 1 && pages.last().is_some_and(|p| p.is_empty()) {
            pages.pop();
        }
        pages
    }

    fn write_grout(&self, pages: &[Vec<Placed>]) -> String {
        let s = &self.style;
        let mut o = String::new();
        let _ = writeln!(o, "x T pdf\nx res 72000 1 1\nx init");
        for (pn, page) in pages.iter().enumerate() {
            // gropdf(_zig) registers fonts per page
            let mut declared = vec![false; self.font_names.len()];
            let _ = writeln!(o, "p{}", pn + 1);
            let _ = writeln!(o, "x X papersize={}z,{}z", s.paper_width, s.paper_height);
            let mut cur_font = usize::MAX;
            let mut cur_size = 0;
            let mut select = |o: &mut String, f: usize, sz: i32, cur_font: &mut usize, cur_size: &mut i32| {
                if !declared[f] {
                    let _ = writeln!(o, "x font {} {}", f + 1, self.font_names[f]);
                    declared[f] = true;
                }
                if *cur_font != f {
                    let _ = writeln!(o, "f{}", f + 1);
                    *cur_font = f;
                    *cur_size = 0;
                }
                if *cur_size != sz {
                    let _ = writeln!(o, "s{sz}");
                    *cur_size = sz;
                }
            };
            for pl in page {
                let _ = writeln!(o, "V{}", pl.y);
                let base = pl.x + pl.line.x0;
                let mut run = String::new();
                let mut run_end = i32::MIN;
                for (x, g) in &pl.line.glyphs {
                    let x = base + x;
                    let name = &self.fonts.fonts[g.font].glyphs[g.glyph].name;
                    let simple = name.chars().count() == 1 && name.is_ascii();
                    let font_change = g.font != cur_font || g.size != cur_size;
                    if !run.is_empty() && (x != run_end || !simple || font_change) {
                        let _ = writeln!(o, "t{run}");
                        run.clear();
                    }
                    select(&mut o, g.font, g.size, &mut cur_font, &mut cur_size);
                    if simple {
                        if run.is_empty() {
                            let _ = writeln!(o, "H{x}");
                        }
                        run.push_str(name);
                        run_end = x + g.w;
                    } else {
                        let _ = writeln!(o, "H{x}\nC{name}");
                        run_end = i32::MIN;
                    }
                }
                if !run.is_empty() {
                    let _ = writeln!(o, "t{run}");
                }
                let _ = writeln!(o, "n{} 0", s.leading);
            }
            // folio, centered at the bottom: "- n -"
            let st = Style { font: 0, size: s.size };
            select(&mut o, 0, s.size, &mut cur_font, &mut cur_size);
            let mut b = ParaBuilder::new(&self.fonts, None);
            for c in format!("- {} -", pn + 1).chars() {
                if c == ' ' {
                    b.push_space(st);
                } else {
                    b.push_char(InChar::Char(c), st);
                }
            }
            let (items, _) = b.finish();
            let w: i32 = items.iter().map(|i| match i {
                para::Item::G(g) => g.w,
                para::Item::Kern(k) | para::Item::Space(k) => *k,
                para::Item::Disc(_) => 0,
            }).sum();
            let y = s.paper_height - s.bottom + 2 * s.leading / 3;
            let mut x = s.left + (s.line_length() - w) / 2;
            let _ = writeln!(o, "V{y}");
            for it in items {
                match it {
                    para::Item::G(g) => {
                        let name = &self.fonts.fonts[g.font].glyphs[g.glyph].name;
                        let _ = writeln!(o, "H{x}\nt{name}");
                        x += g.w;
                    }
                    para::Item::Kern(k) | para::Item::Space(k) => x += k,
                    para::Item::Disc(_) => {}
                }
            }
        }
        let _ = writeln!(o, "x trailer\nV{}\nx stop", s.paper_height);
        o
    }

    /// typeset a tree; returns grout
    pub fn typeset(&mut self, tree: &Tree) -> String {
        let mut c = Collector { r: self, blocks: Vec::new(), cur: None, after_heading: false, caps: false, warnings: Vec::new() };
        c.walk(tree, Face::R, self.style.size);
        c.end_para();
        let blocks = std::mem::take(&mut c.blocks);
        let mut warnings = std::mem::take(&mut c.warnings);
        let pages = self.set_lines(&blocks);
        let out = self.write_grout(&pages);
        warnings.sort();
        warnings.dedup();
        for w in &warnings {
            eprintln!("matogrout: {w}");
        }
        self.warnings = warnings;
        out
    }
}

impl Render for Renderer {
    fn render(&mut self, tree: Tree) -> String {
        self.typeset(&tree)
    }
}
