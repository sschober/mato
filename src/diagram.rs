//! Diagrams: a code block of type `pikchr` (or `pic`, the language Pikchr
//! descends from) is drawn with pikchr-rs, a pure Rust Pikchr, as SVG.
//! HTML takes the SVG as it is. grout takes it apart (`drawing`) and
//! draws the shapes itself, the labels as text in the document's fonts;
//! the mom renderer embeds it as a PDF made by `svg_to_pdf`, like an SVG
//! image. Both at Pikchr's own scale (144 units to the inch, so a point
//! is two units).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use svg2pdf::usvg;

use crate::syntax::Tree;

/// is this code block type a diagram?
#[must_use]
pub fn is_diagram(kind: &Tree) -> bool {
    matches!(kind, Tree::Literal(k) if matches!(k.trim(), "pikchr" | "pic"))
}

/// the text of a code block as written (the parser writes a backtick
/// inside it as `\[ga]`)
#[must_use]
pub fn code_source(t: &Tree) -> String {
    match t {
        Tree::Cat(..) => t.cat_parts().into_iter().map(code_source).collect(),
        Tree::PreformattedLiteral(s) => s.clone(),
        Tree::Literal(s) => s.replace("\\[ga]", "`"),
        _ => String::new(),
    }
}

/// a Pikchr error: message, 1-based line and column within the block
#[derive(Debug)]
pub struct Error {
    pub message: String,
    pub line: usize,
    pub col: usize,
}

/// draw Pikchr source as SVG
pub fn svg(src: &str) -> Result<String, Error> {
    pikchr_rs::pikchr(src, pikchr_rs::PikchrFlags::default()).map_err(|e| {
        let text = e.to_string();
        // "unrecognized token (line 1, col 5)"
        let num = |key: &str| {
            text.split(key).nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
        };
        let message = text.split(" (line").next().unwrap_or(&text).to_string();
        Error { message, line: num("line ").unwrap_or(1), col: num("col ").unwrap_or(1) }
    })
}

/// the size of a diagram for print, in points: half its viewBox
#[must_use]
pub fn size_pt(svg: &str) -> (f64, f64) {
    let vb = svg
        .split("viewBox=\"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .map(|v| v.split_whitespace().filter_map(|n| n.parse::<f64>().ok()).collect::<Vec<_>>())
        .unwrap_or_default();
    match vb.as_slice() {
        // to 0.01pt, as the groff output writes it
        [_, _, w, h] => ((w * 50.0).round() / 100.0, (h * 50.0).round() / 100.0),
        _ => (100.0, 100.0),
    }
}

/// the SVG with its labels in `family` (Pikchr names no font)
#[must_use]
pub fn with_font(svg: &str, family: &str) -> String {
    svg.replacen("style='font-size:initial;'", &format!("style='font-size:initial;font-family:\"{family}\",serif;'"), 1)
}

/// the SVG for a web page: as wide as it is printed, at most the column
#[must_use]
pub fn for_html(svg: &str) -> String {
    let (w, _) = size_pt(svg);
    // points to CSS pixels
    let px = (w * 4.0 / 3.0).round();
    svg.replacen("<svg ", &format!("<svg class=\"diagram\" width=\"{px}\" style=\"max-width:100%;height:auto\" "), 1)
}

/// a PDF of the SVG for the mom renderer, made once and kept in the
/// cache directory
/// (`$XDG_CACHE_HOME/mato/diagrams`, else `~/.cache/mato/diagrams`)
pub fn pdf(svg: &str) -> Result<PathBuf, String> {
    // FNV-1a: a name that stays the same across Rust versions
    let hash = svg.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let dir = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .ok_or("no cache directory (HOME unset)")?
        .join("mato")
        .join("diagrams");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = format!("{hash:016x}");
    let out = dir.join(format!("{name}.pdf"));
    if out.exists() {
        return Ok(out);
    }
    let pdf = svg_to_pdf(svg, None)?;
    // written whole under another name first, so a run that stops halfway
    // leaves no broken PDF in the cache
    let tmp = dir.join(format!("{name}.pdf.{}", std::process::id()));
    std::fs::write(&tmp, pdf).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &out).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(out)
}

/// the system's fonts, found once: SVG text names its font by family, as
/// it did through rsvg-convert and fontconfig
fn fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = usvg::fontdb::Database::new();
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone()
}

/// an SVG as a one-page PDF, with svg2pdf (in place of `rsvg-convert`): the
/// page is the SVG's size, a user unit a point (rsvg-convert made it 0.75
/// points; the renderers scale the page to its place either way), the text
/// stays text in its embedded font, so it can be searched and copied.
/// `dir` is where images the SVG refers to are looked for.
pub fn svg_to_pdf(svg: &str, dir: Option<&Path>) -> Result<Vec<u8>, String> {
    let options = usvg::Options { resources_dir: dir.map(Path::to_path_buf), fontdb: fonts(), ..usvg::Options::default() };
    let tree = usvg::Tree::from_str(svg, &options).map_err(|e| format!("SVG: {e}"))?;
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), svg2pdf::PageOptions::default())
        .map_err(|e| format!("SVG to PDF: {e}"))
}

/// one segment of a shape's outline, in the SVG's units (y down)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    Z,
}

/// an 8 bit RGB color
pub type Rgb8 = (u8, u8, u8);

/// a stroke: color, width, dash (on, off), round joins
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub color: Rgb8,
    pub width: f64,
    pub dash: Option<(f64, f64)>,
    pub round: bool,
}

/// a filled and/or stroked outline
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub segs: Vec<Seg>,
    pub fill: Option<Rgb8>,
    pub stroke: Option<Stroke>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// a line of text, its middle at (x, y) (Pikchr's `dominant-baseline:
/// central`), aligned to x by `anchor`
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub x: f64,
    pub y: f64,
    pub anchor: Anchor,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    /// of the normal size (`big`, `small`)
    pub scale: f64,
    pub color: Option<Rgb8>,
    /// degrees, clockwise (SVG's sense), about the point (x, y)
    pub rotate: Option<(f64, f64, f64)>,
    pub text: String,
}

/// a Pikchr drawing taken apart: the PDF renderers draw it themselves,
/// its labels in the document's own fonts
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drawing {
    /// the viewBox's size
    pub w: f64,
    pub h: f64,
    pub shapes: Vec<Shape>,
    pub labels: Vec<Label>,
}

/// the size of a label's text at `scale` 1, in SVG units: usvg's default
/// font size, which svg2pdf gave Pikchr's `font-size:initial`
pub const LABEL_SIZE: f64 = 12.0;

/// the attributes of an element, `name="value"` or `name='value'`
fn attrs(tag: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = tag;
    while let Some(eq) = rest.find('=') {
        let name = rest[..eq].trim().rsplit(char::is_whitespace).next().unwrap_or("");
        let after = &rest[eq + 1..];
        let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let Some(end) = after[1..].find(q) else { break };
        out.push((name, &after[1..=end]));
        rest = &after[end + 2..];
    }
    out
}

fn color(v: &str) -> Option<Rgb8> {
    let inner = v.trim().strip_prefix("rgb(")?.strip_suffix(')')?;
    let mut it = inner.split(',').map(|n| n.trim().parse::<f64>().ok().map(|n| n.clamp(0.0, 255.0) as u8));
    Some((it.next()??, it.next()??, it.next()??))
}

fn num(v: &str) -> Result<f64, String> {
    v.trim().parse().map_err(|_| format!("SVG: not a number: {v}"))
}

/// the paint of a shape from its `style`
fn paint(style: &str) -> (Option<Rgb8>, Option<Stroke>) {
    let mut fill = None;
    let (mut sc, mut width, mut dash, mut round) = (None, 1.0, None, false);
    for decl in style.split(';') {
        let Some((k, v)) = decl.split_once(':') else { continue };
        match k.trim() {
            "fill" => fill = color(v),
            "stroke" => sc = color(v),
            "stroke-width" => width = v.trim().parse().unwrap_or(1.0),
            "stroke-linejoin" => round = v.trim() == "round",
            "stroke-dasharray" => {
                let mut it = v.split(',').filter_map(|n| n.trim().parse::<f64>().ok());
                dash = it.next().zip(it.next());
            }
            _ => {}
        }
    }
    (fill, sc.map(|color| Stroke { color, width, dash, round }))
}

fn from_kurbo(p: &kurbo::BezPath) -> Vec<Seg> {
    use kurbo::PathEl;
    let mut segs = Vec::new();
    let mut cur = kurbo::Point::ZERO;
    let mut start = cur;
    for el in p.elements() {
        match *el {
            PathEl::MoveTo(a) => {
                segs.push(Seg::M(a.x, a.y));
                (cur, start) = (a, a);
            }
            PathEl::LineTo(a) => {
                segs.push(Seg::L(a.x, a.y));
                cur = a;
            }
            PathEl::QuadTo(q, a) => {
                let c1 = cur + (q - cur) * (2.0 / 3.0);
                let c2 = a + (q - a) * (2.0 / 3.0);
                segs.push(Seg::C(c1.x, c1.y, c2.x, c2.y, a.x, a.y));
                cur = a;
            }
            PathEl::CurveTo(c1, c2, a) => {
                segs.push(Seg::C(c1.x, c1.y, c2.x, c2.y, a.x, a.y));
                cur = a;
            }
            PathEl::ClosePath => {
                segs.push(Seg::Z);
                cur = start;
            }
        }
    }
    segs
}

/// the text of an element, with the entities Pikchr writes undone
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let ent = tail.find(';').filter(|&n| n <= 10).map(|semi| (&tail[1..semi], semi));
        let ch = ent.and_then(|(ent, _)| match ent {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => ent
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        });
        match (ch, ent) {
            (Some(c), Some((_, semi))) => {
                out.push(c);
                rest = &tail[semi + 1..];
            }
            _ => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// take Pikchr's SVG apart: paths, polygons, circles, ellipses and text,
/// all that it writes
pub fn drawing(svg: &str) -> Result<Drawing, String> {
    let start = svg.find("<svg").ok_or("SVG: no <svg>")?;
    let open_end = svg[start..].find('>').ok_or("SVG: <svg> not closed")? + start;
    let vb = attrs(&svg[start..open_end]).into_iter().find(|(k, _)| *k == "viewBox").map(|(_, v)| v).ok_or("SVG: no viewBox")?;
    let vb: Vec<f64> = vb.split_whitespace().map(num).collect::<Result<_, _>>()?;
    let [_, _, w, h] = vb[..] else { return Err("SVG: bad viewBox".into()) };
    let mut d = Drawing { w, h, ..Drawing::default() };
    let mut rest = &svg[open_end + 1..];
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        let gt = rest.find('>').ok_or("SVG: element not closed")?;
        let tag = &rest[..gt];
        rest = &rest[gt + 1..];
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        let a = attrs(tag);
        let get = |k: &str| a.iter().find(|(n, _)| *n == k).map(|(_, v)| *v);
        let shape = |segs: Vec<Seg>| {
            let (fill, stroke) = paint(get("style").unwrap_or(""));
            Shape { segs, fill, stroke }
        };
        match name {
            "path" => {
                let p = kurbo::BezPath::from_svg(get("d").unwrap_or("")).map_err(|e| format!("SVG path: {e}"))?;
                d.shapes.push(shape(from_kurbo(&p)));
            }
            "polygon" => {
                let n: Vec<f64> =
                    get("points").unwrap_or("").split([' ', ',']).filter(|s| !s.is_empty()).map(num).collect::<Result<_, _>>()?;
                let mut segs: Vec<Seg> =
                    n.chunks_exact(2).enumerate().map(|(i, p)| if i == 0 { Seg::M(p[0], p[1]) } else { Seg::L(p[0], p[1]) }).collect();
                segs.push(Seg::Z);
                d.shapes.push(shape(segs));
            }
            "circle" | "ellipse" => {
                use kurbo::Shape as _;
                let c = kurbo::Point::new(num(get("cx").unwrap_or("0"))?, num(get("cy").unwrap_or("0"))?);
                let (rx, ry) = match get("r") {
                    Some(r) => (num(r)?, num(r)?),
                    None => (num(get("rx").unwrap_or("0"))?, num(get("ry").unwrap_or("0"))?),
                };
                let p = kurbo::Ellipse::new(c, (rx, ry), 0.0).to_path(0.01);
                d.shapes.push(shape(from_kurbo(&p)));
            }
            "text" => {
                let end = rest.find("</text>").ok_or("SVG: <text> not closed")?;
                let text = unescape(&rest[..end]);
                rest = &rest[end + 7..];
                let rotate = get("transform").and_then(|t| {
                    let n: Vec<f64> = t
                        .strip_prefix("rotate(")?
                        .strip_suffix(')')?
                        .split([' ', ','])
                        .filter(|s| !s.is_empty())
                        .filter_map(|s| s.parse().ok())
                        .collect();
                    match n[..] {
                        [a, x, y] => Some((a, x, y)),
                        _ => None,
                    }
                });
                d.labels.push(Label {
                    x: num(get("x").unwrap_or("0"))?,
                    y: num(get("y").unwrap_or("0"))?,
                    anchor: match get("text-anchor") {
                        Some("start") => Anchor::Start,
                        Some("end") => Anchor::End,
                        _ => Anchor::Middle,
                    },
                    bold: get("font-weight") == Some("bold"),
                    italic: get("font-style") == Some("italic"),
                    mono: get("font-family") == Some("monospace"),
                    scale: get("font-size").and_then(|s| s.strip_suffix('%')?.parse::<f64>().ok()).map_or(1.0, |p| p / 100.0),
                    color: get("fill").and_then(color),
                    rotate,
                    text,
                });
            }
            _ => {}
        }
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_svg_apart() {
        let s = svg("box \"a<b\" bold; arrow dashed; circle fill red; ellipse \"x\" big; arc; line \"t\" aligned").unwrap();
        let d = drawing(&s).unwrap();
        let (w, h) = size_pt(&s);
        assert!((d.w / 2.0 - w).abs() < 0.01 && (d.h / 2.0 - h).abs() < 0.01);
        let b = &d.shapes[0];
        assert_eq!(b.segs.len(), 5);
        assert_eq!(b.fill, None);
        assert_eq!(b.stroke.as_ref().unwrap().color, (0, 0, 0));
        assert!((b.stroke.as_ref().unwrap().width - 2.16).abs() < 1e-9);
        // the arrow head: filled, not stroked; then its dashed line
        assert_eq!(d.shapes[1].fill, Some((0, 0, 0)));
        assert!(d.shapes[1].stroke.is_none());
        assert!(d.shapes[2].stroke.as_ref().unwrap().dash.is_some());
        assert_eq!(d.shapes[3].fill, Some((255, 0, 0)));
        assert!(d.shapes[3].segs.iter().any(|s| matches!(s, Seg::C(..))));
        assert_eq!(d.labels[0].text, "a<b");
        assert!(d.labels[0].bold && d.labels[0].anchor == Anchor::Middle);
        assert!((d.labels[1].scale - 1.25).abs() < 1e-9);
        assert!(d.labels[2].rotate.is_some());
    }

    #[test]
    fn unescapes_entities() {
        assert_eq!(unescape("a&lt;b&amp;c&#92;d&#x41;&bogus"), "a<b&c\\dA&bogus");
    }

    #[test]
    fn draws_and_measures() {
        let s = svg("box \"doc\"; arrow; ellipse \"parser\"").unwrap();
        let (w, h) = size_pt(&s);
        // a box 0.75in wide, half an inch high, plus the line width
        assert!((h - 38.16).abs() < 0.01, "{h}");
        assert!((w - 146.16).abs() < 0.01, "{w}");
        assert!(with_font(&s, "Alegreya").contains("font-family:\"Alegreya\",serif;"));
        assert!(for_html(&s).starts_with("<svg class=\"diagram\" width=\""));
    }

    #[test]
    fn makes_a_pdf_of_the_drawing() {
        let s = svg("box; arrow; circle").unwrap();
        let pdf = svg_to_pdf(&s, None).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        let text = String::from_utf8_lossy(&pdf);
        // one page, the SVG's size
        assert!(text.contains("/Type /Page"), "no page");
        assert!(svg_to_pdf("<svg", None).is_err());
    }

    #[test]
    fn errors_carry_their_position() {
        let e = svg("box \"unclosed\n").unwrap_err();
        assert_eq!((e.line, e.col), (1, 5));
    }

    #[test]
    fn backticks_come_back() {
        let t = Tree::Cat(Box::new(Tree::PreformattedLiteral("a".into())), Box::new(Tree::Literal("\\[ga]".into())));
        assert_eq!(code_source(&t), "a`");
    }
}
