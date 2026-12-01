//! Diagrams: a code block of type `pikchr` (or `pic`, the language Pikchr
//! descends from) is drawn with pikchr-rs, a pure Rust Pikchr, as SVG.
//! HTML takes the SVG as it is; the PDF renderers embed it as a PDF, like
//! an SVG image, at Pikchr's own scale (144 units to the inch, so a point
//! is two units). The PDF is made by `svg_to_pdf`, in Rust.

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

/// a PDF of the SVG, made once and kept in the cache directory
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

#[cfg(test)]
mod tests {
    use super::*;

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
