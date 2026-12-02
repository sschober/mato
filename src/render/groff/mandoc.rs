use crate::Render;

pub struct ManDocRenderer {
    in_title: bool,
    title_open: bool,
}

pub fn new() -> ManDocRenderer {
    ManDocRenderer {
        in_title: true,
        title_open: true,
    }
}

impl Render for ManDocRenderer {
    fn render(&mut self, tree: crate::syntax::Tree) -> String {
        match tree {
            crate::syntax::Tree::Document(_, t) => {
                let out = self.render(*t);
                format!(".Dd $Mdocdate$\n{}", crate::render::groff::protect_apostrophe_lines(&out))
            }
            crate::syntax::Tree::Paragraph() => ".Pp\n".to_owned(),
            crate::syntax::Tree::PreformattedLiteral(s) => s,
            crate::syntax::Tree::Literal(l) => l,
            crate::syntax::Tree::EscapeLit(s) => match s.as_str() {
                "." => "\\&.".to_string(),
                "`" => "\\[ga]".to_string(),
                _ => s,
            },
            crate::syntax::Tree::DropCap(c, _) => format!("{c}"),
            crate::syntax::Tree::Color(_) => "".to_owned(),
            crate::syntax::Tree::ChapterMark(_) => "".to_owned(),
            crate::syntax::Tree::Heading(t, level, _) => match level {
                0 => {
                    let title = self.render(*t);
                    format!(
                        ".Dt {} 7\n.Os\n.Sh Title\n.Nm {}\n",
                        title.to_uppercase(),
                        title
                    ) // TODO section number configurable
                }
                1 => {
                    let section_header_name = self.render(*t);
                    if self.in_title {
                        // the first level 1 (read ##) header ends the title section
                        self.in_title = false;
                        self.title_open = false;
                        format!(".Nd {section_header_name}")
                    } else {
                        format!(".Sh {section_header_name}")
                    }
                }
                2 => format!(".Ss {}", self.render(*t)),
                _ => self.render(*t),
            },
            // mdoc has no .B and .I (those are man's): font escapes
            crate::syntax::Tree::Bold(t) => format!("\\f[B]{}\\f[]", self.render(*t)),
            crate::syntax::Tree::Italic(t) => format!("\\f[I]{}\\f[]", self.render(*t)),
            crate::syntax::Tree::BoldItalic(t) => format!("\\f[BI]{}\\f[]", self.render(*t)),
            // no small capitals in a man page: capitals instead
            crate::syntax::Tree::SmallCaps(t) => crate::render::groff::small_caps_as_capitals(&self.render(*t)),
            crate::syntax::Tree::CodeBlock(_, t) => format!("\n.Bd -literal -offset indent\n{}.Ed\n", self.render(*t)),
            crate::syntax::Tree::Diagram(_) => String::new(),
            crate::syntax::Tree::InlineCode(t) => {
                if self.in_title {
                    let mut sy_closing = "";
                    if self.title_open {
                        sy_closing = ".YS\n";
                    }
                    self.title_open = true;
                    format!("{}.SY {}\n", sy_closing, self.render(*t))
                } else {
                    self.render(*t)
                }
            }
            crate::syntax::Tree::Quote(t) => format!("\\(lq{}\\(rq", self.render(*t)),
            crate::syntax::Tree::Footnote(t) => format!(" ({})", self.render(*t).trim()),
            crate::syntax::Tree::RightSidenote(t) => format!("\n.Bd -filled -offset indent\n{}\n.Ed\n", self.render(*t).trim()),
            crate::syntax::Tree::HyperRef(text, url) => format!("\n.Lk {} \"{}\"\n", self.render(*url).trim(), self.render(*text).trim().replace('"', "\\(dq")),
            crate::syntax::Tree::DocRef(_, text) => self.render(*text),
            chain @ crate::syntax::Tree::Cat(..) => {
                let mut out = String::new();
                for p in chain.into_cat_parts() {
                    out.push_str(&self.render(p));
                }
                out
            }
            crate::syntax::Tree::List(t, _) => format!("\n.Bl -bullet\n{}.El\n", self.render(*t)),
            crate::syntax::Tree::ListItem(t, _) => format!(".It\n{}\n", self.render(*t).trim()),
            crate::syntax::Tree::MetaDataBlock(t) => self.render(*t),
            crate::syntax::Tree::MetaDataItem(key, value) => format!(".\\\" {key}: {}\n", value.trim()),
            crate::syntax::Tree::ImageSizeSpec(_, _) => String::new(),
            crate::syntax::Tree::Image(caption, _, _) => format!("\n.PP\n\\f[I]{}\\f[]\n", self.render(*caption).trim()),
            crate::syntax::Tree::LineBreak() => {
                if self.in_title {
                    "".to_owned()
                } else {
                    "\n".to_owned()
                }
            }
            crate::syntax::Tree::VSpace() => "".to_owned(),
            crate::syntax::Tree::Empty() => "".to_owned(),
            crate::syntax::Tree::EmDash => "\\(em".to_owned(),
            crate::syntax::Tree::EnDash => "\\(en".to_owned(),
            crate::syntax::Tree::PassThrough(s) => s,
        }
    }
}
