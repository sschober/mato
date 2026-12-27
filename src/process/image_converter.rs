use std::path::Path;

use crate::{
    config::Config,
    m_dbg, m_trc,
    syntax::{image, lit, Tree},
};

use crate::Process;

/// one side of a picture's size
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    Points(f64),
    /// of the line's width
    Percent(f64),
}

/// `200` (points), `8cm`, `50%`
#[must_use]
pub fn side(s: &str) -> Option<Side> {
    let s = s.trim();
    let at = s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len());
    let n = s[..at].parse::<f64>().ok().filter(|n| *n > 0.0)?;
    Some(Side::Points(n * match s[at..].trim_start() {
        "" | "pt" => 1.0,
        "px" => 0.75,
        "mm" => 72.0 / 25.4,
        "cm" => 72.0 / 2.54,
        "in" => 72.0,
        "%" => return Some(Side::Percent(n)),
        _ => return None,
    }))
}

/// where a picture stands
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    /// where it is written, or at the top of the next page
    #[default]
    Flow,
    /// where it is written, on the next page if need be
    Here,
    Top,
    Bottom,
    /// on a page of its own
    Page,
    /// with the text beside it
    Left,
    Right,
}

impl Place {
    fn named(s: &str) -> Option<Place> {
        Some(match s {
            "here" => Place::Here,
            "top" => Place::Top,
            "bottom" => Place::Bottom,
            "page" => Place::Page,
            "left" => Place::Left,
            "right" => Place::Right,
            _ => return None,
        })
    }

    /// the word for it
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Place::Flow => "",
            Place::Here => "here",
            Place::Top => "top",
            Place::Bottom => "bottom",
            Place::Page => "page",
            Place::Left => "left",
            Place::Right => "right",
        }
    }

    /// does the text go on beside it?
    #[must_use]
    pub fn beside(self) -> bool {
        matches!(self, Place::Left | Place::Right)
    }

    /// does it go to a part of the page, or to a page, that is not where it is written?
    #[must_use]
    pub fn elsewhere(self) -> bool {
        matches!(self, Place::Top | Place::Bottom | Place::Page)
    }
}

/// the caption of a table or a diagram with a place at its end, `Prices|top`
#[must_use]
pub fn caption_place(s: &str) -> Option<(&str, Place)> {
    let (text, word) = s.trim_end().rsplit_once('|')?;
    Some((text, Place::named(word.trim())?))
}

/// what is written behind the `|` of a picture
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spec {
    pub place: Place,
    pub w: Option<Side>,
    pub h: Option<Side>,
}

/// ... from the tree
#[must_use]
pub fn spec(size: &Tree) -> Spec {
    let Tree::ImageSizeSpec(w, h) = size else { return Spec::default() };
    let (Tree::Literal(w), Tree::Literal(h)) = (&**w, &**h) else { return Spec::default() };
    let (word, rest) = w.split_once(' ').unwrap_or((w, ""));
    let (place, w) = Place::named(word).map_or((Place::Flow, w.as_str()), |p| (p, rest));
    Spec { place, w: side(w), h: side(h).filter(|h| matches!(h, Side::Points(_))) }
}

/// what is behind a picture's `|`: a place, a size, or both, as the two parts of
/// [`Tree::ImageSizeSpec`], the place in front of the width
#[must_use]
pub fn spec_parts(s: &str) -> Option<(String, String)> {
    let s = s.trim();
    let first = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    let last = s.rsplit_once(char::is_whitespace).map(|(size, place)| (place, size));
    let Some((place, size)) = std::iter::once(first).chain(last).find(|(p, _)| Place::named(p).is_some()) else {
        return size_parts(s).map(|(w, h)| (w.into(), h.into()));
    };
    if size.is_empty() {
        return Some((place.into(), String::new()));
    }
    size_parts(size).map(|(w, h)| (format!("{place} {w}"), h.into()))
}

/// width and height in a picture's `|size`, where one may be missing; a
/// width can stand alone. What is in them is not looked at.
#[must_use]
pub fn size_parts(s: &str) -> Option<(&str, &str)> {
    let s = s.trim();
    if side(s).is_some() {
        return Some((s, ""));
    }
    // (the x of px is none)
    let at = s.char_indices().find(|(i, c)| *c == 'x' && !(s[..*i].ends_with('p') && side(&s[..=*i]).is_some()))?.0;
    Some((s[..at].trim(), s[at + 1..].trim()))
}

/// ImageConverter processor currently only transforms
/// path information in the image expression.
/// Ultimately, we want it to do conversion and caching.
#[derive(Debug)]
pub struct ImageConverter<'a> {
    config: &'a Config,
}

impl ImageConverter<'_> {
    /// walks the tree until it find Tree::Image nodes, uses recursive descent
    fn walk(&mut self, exp: Tree) -> Tree {
        match exp {
            Tree::Document(be) => Tree::Document(Box::new(self.walk(*be))),
            chain @ Tree::Cat(..) => chain.map_cat_parts(|p| self.walk(p)),
            Tree::List(b, l) => Tree::List(Box::new(self.walk(*b)), l),
            Tree::OrderedList(b, l, n) => Tree::OrderedList(Box::new(self.walk(*b)), l, n),
            Tree::ListItem(b, l) => Tree::ListItem(Box::new(self.walk(*b)), l),
            Tree::BlockQuote(k, b) => Tree::BlockQuote(k, Box::new(self.walk(*b))),
            Tree::HyperRef(b, url) => Tree::HyperRef(Box::new(self.walk(*b)), url),
            Tree::DocRef(to, b) => Tree::DocRef(to, Box::new(self.walk(*b))),
            Tree::Figure(mut f) => {
                f.body = self.walk(std::mem::replace(&mut f.body, Tree::Empty()));
                Tree::Figure(f)
            }
            Tree::Image(caption, path, size_spec) => self.resolve_path(*caption, *path, *size_spec),
            _ => exp,
        }
    }

    /// resolves path specs in image references using the source file making them absolute
    fn resolve_path(&mut self, caption: Tree, path: Tree, size_spec: Tree) -> Tree {
        if let Tree::Titled(path, title) = path {
            let mut t = self.resolve_path(caption, *path, size_spec);
            if let Tree::Image(_, path, _) = &mut t {
                *path = Box::new(Tree::Titled(std::mem::replace(path, Box::new(Tree::Empty())), title));
            }
            return t;
        }
        let path = match path {
            Tree::Literal(p) => {
                let mut resolved_path = p.clone();
                if !p.starts_with('/') {
                    let parent_dir_path = crate::parent_dir(&self.config.source_file);
                    let joined = parent_dir_path.join(&p);
                    resolved_path = joined
                        .to_str()
                        .unwrap_or_else(|| panic!("image path contains invalid UTF-8: {}", joined.display()))
                        .to_string();
                }
                m_dbg!("resolved path: {}", resolved_path);
                let resolved_path = if crate::raster::is_raster(&resolved_path) {
                    crate::raster::to_pdf(&resolved_path).unwrap_or_else(|e| {
                        if Path::new(&resolved_path).exists() {
                            eprintln!("mato: image {resolved_path}: {e}");
                        }
                        resolved_path
                    })
                } else {
                    self.convert_svg_if_needed(&resolved_path)
                };
                lit(&resolved_path)
            }
            _ => path,
        };
        image(caption, path, size_spec)
    }

    /// if `path` points to an SVG file, converts it to PDF (see
    /// `diagram::svg_to_pdf`) and returns the PDF path. skips conversion when the PDF is already up to date.
    fn convert_svg_if_needed(&self, path: &str) -> String {
        if !path.to_lowercase().ends_with(".svg") {
            return path.to_string();
        }
        let svg_path = Path::new(path);
        let pdf_path = svg_path.with_extension("pdf");

        let needs_conversion = if pdf_path.exists() {
            let svg_mtime = svg_path.metadata().and_then(|m| m.modified()).ok();
            let pdf_mtime = pdf_path.metadata().and_then(|m| m.modified()).ok();
            match (svg_mtime, pdf_mtime) {
                (Some(svg_t), Some(pdf_t)) => svg_t > pdf_t,
                _ => true,
            }
        } else {
            true
        };

        if needs_conversion {
            m_dbg!("converting svg to pdf: {}", path);
            let made = std::fs::read_to_string(svg_path)
                .map_err(|e| e.to_string())
                .and_then(|svg| crate::diagram::svg_to_pdf(&svg, svg_path.parent()))
                .and_then(|pdf| std::fs::write(&pdf_path, pdf).map_err(|e| format!("cannot write {}: {e}", pdf_path.display())));
            if let Err(e) = made {
                // its space stays empty
                if svg_path.exists() {
                    eprintln!("mato: image {path}: {e}");
                }
                return path.to_string();
            }
        } else {
            m_dbg!("svg pdf cache hit: {}", pdf_path.display());
        }

        pdf_path.to_string_lossy().into_owned()
    }
}
impl Process for ImageConverter<'_> {
    fn process(&mut self, exp: crate::syntax::Tree) -> crate::syntax::Tree {
        m_trc!("{:?}", self);
        self.walk(exp)
    }
}

pub fn new<'a>(c: &'a Config) -> Box<dyn Process + 'a> {
    Box::new(ImageConverter { config: c })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::syntax::{image, image_size, lit};
    use crate::Tree;
    use crate::Process;

    fn make_config(source_file: &str) -> Config {
        let mut c = Config::default();
        c.source_file = source_file.to_string();
        c
    }

    fn run(config: &Config, exp: Tree) -> Tree {
        let mut conv = ImageConverter { config };
        conv.process(exp)
    }

    // --- Path resolution ---

    #[test]
    fn absolute_path_is_unchanged() {
        let config = make_config("/docs/file.md");
        let input = Tree::Document(
            Box::new(image(lit("alt"), lit("/images/pic.png"), image_size(lit("100"), lit("100")))),
        );
        let result = run(&config, input);
        // The absolute path should pass through unchanged
        assert!(format!("{result:?}").contains("\"/images/pic.png\""));
    }

    #[test]
    fn relative_path_is_joined_with_source_dir() {
        let config = make_config("/docs/subdir/file.md");
        let input = Tree::Document(
            Box::new(image(lit("alt"), lit("pic.png"), image_size(lit("100"), lit("100")))),
        );
        let result = run(&config, input);
        // Relative path should be prefixed with the source file's parent directory
        assert!(format!("{result:?}").contains("/docs/subdir/pic.png"));
    }

    #[test]
    fn sizes() {
        for (s, parts) in [
            ("200x120", Some(("200", "120"))), ("200x", Some(("200", ""))), ("x120", Some(("", "120"))), ("50%", Some(("50%", ""))),
            (" 8cm ", Some(("8cm", ""))), ("300px", Some(("300px", ""))), ("300pxx2in", Some(("300px", "2in"))), ("4cmx3cm", Some(("4cm", "3cm"))),
            ("200", Some(("200", ""))), ("wide", None),
        ] {
            assert_eq!(super::size_parts(s), parts, "{s}");
        }
        assert_eq!(super::side("2in"), Some(super::Side::Points(144.0)));
        assert_eq!(super::side("50%"), Some(super::Side::Percent(50.0)));
        assert_eq!((super::side("0"), super::side("3 em"), super::side("")), (None, None, None));
    }

    #[test]
    fn places() {
        use super::{spec_parts, Place};
        let parts = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        for (s, p) in [
            ("right", parts("right", "")), (" right  40% ", parts("right 40%", "")), ("40% right", parts("right 40%", "")), ("left 200x100", parts("left 200", "100")),
            ("top x9cm", parts("top ", "9cm")), ("50%", parts("50%", "")), ("rightmost", None), ("right wide", None), ("sideways 40%", None),
        ] {
            assert_eq!(spec_parts(s), p, "{s}");
        }
        let s = super::spec(&image_size(lit("left "), lit("9cm")));
        assert!(s.place == Place::Left && s.w.is_none() && s.h.is_some());
        assert_eq!(super::spec(&image_size(lit("200"), lit("100"))).place, Place::Flow);
    }

    #[test]
    fn images_in_links_too() {
        let config = make_config("/docs/subdir/file.md");
        let pic = image(lit("alt"), lit("pic.png"), image_size(lit("100"), lit("100")));
        let input = Tree::Document(Box::new(crate::syntax::hyperref(pic, lit("https://a.b"))));
        assert!(format!("{:?}", run(&config, input)).contains("/docs/subdir/pic.png"));
    }

    #[test]
    fn non_image_nodes_are_passed_through() {
        let config = make_config("/docs/file.md");
        let input = Tree::Document(Box::new(lit("hello")));
        let result = run(&config, input);
        assert_eq!(format!("{result:?}"), "Document(Literal(\"hello\"))");
    }

    #[test]
    fn cat_is_walked_recursively() {
        let config = make_config("/docs/file.md");
        let inner = image(lit("alt"), lit("pic.png"), image_size(lit("100"), lit("100")));
        let input = Tree::Document(Box::new(lit("text").cat(inner)));
        let result = run(&config, input);
        // The relative path inside Cat should still be resolved
        assert!(format!("{result:?}").contains("/docs/pic.png"));
    }
}
