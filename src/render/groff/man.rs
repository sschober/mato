use crate::Render;

pub struct ManRenderer {
    in_synopsis: bool,
    sy_open: bool,
}

pub fn new() -> ManRenderer {
    ManRenderer {
        in_synopsis: false,
        sy_open: false,
    }
}

impl Render for ManRenderer {
    fn render(&mut self, tree: crate::syntax::Tree) -> String {
        match tree {
            crate::syntax::Tree::Document(_, t) => {
                let out = self.render(*t);
                crate::render::groff::protect_apostrophe_lines(&out)
            }
            crate::syntax::Tree::Paragraph() => ".P\n".to_owned(),
            crate::syntax::Tree::PreformattedLiteral(s) => s,
            crate::syntax::Tree::Literal(l) => l,
            crate::syntax::Tree::EscapeLit(s) => match s.as_str() {
                "." => "\\&.".to_string(),
                "`" => "\\[ga]".to_string(),
                _ => s,
            },
            crate::syntax::Tree::DropCap(c, _) => c.to_string(),
            crate::syntax::Tree::Color(_) => String::new(),
            crate::syntax::Tree::ChapterMark(_) => String::new(),
            crate::syntax::Tree::Heading(t, level, _) => match level {
                0 => format!(".TH {}\n", self.render(*t)),
                1 => {
                    let section_header_name = self.render(*t);
                    let mut sy_closing = "";
                    if "SYNOPSIS" == section_header_name.to_uppercase() {
                        self.in_synopsis = true;
                    } else {
                        self.in_synopsis = false;
                        if self.sy_open {
                            sy_closing = ".YS\n";
                            self.sy_open = false;
                        }
                    };
                    format!("{sy_closing}.\n.SH {section_header_name}")
                }
                2 => format!(".SS {}\n", self.render(*t)),
                _ => self.render(*t),
            },
            crate::syntax::Tree::Bold(t) => format!("\\c\n.B {}\\c\n", self.render(*t)),
            crate::syntax::Tree::Italic(t) => {
                let italic_text = self.render(*t);
                format!("\\c\n.I {italic_text}\\c\n")
            }
            crate::syntax::Tree::BoldItalic(t) => format!("\\f[BI]{}\\f[]", self.render(*t)),
            // no small capitals in a man page: capitals instead
            crate::syntax::Tree::SmallCaps(t) => crate::render::groff::small_caps_as_capitals(&self.render(*t)),
            crate::syntax::Tree::CodeBlock(_, t) => format!("\n.PP\n.RS\n.EX\n{}.EE\n.RE\n", self.render(*t)),
            crate::syntax::Tree::Diagram(_) => String::new(),
            crate::syntax::Tree::InlineCode(t) => {
                if self.in_synopsis {
                    let mut sy_closing = "";
                    if self.sy_open {
                        sy_closing = ".YS\n";
                    }
                    self.sy_open = true;
                    format!("{}.SY {}\n", sy_closing, self.render(*t))
                } else {
                    self.render(*t)
                }
            }
            crate::syntax::Tree::Quote(t) => format!("\\(lq{}\\(rq", self.render(*t)),
            crate::syntax::Tree::Footnote(t) => format!(" ({})", self.render(*t).trim()),
            crate::syntax::Tree::RightSidenote(t) => format!("\n.RS\n{}\n.RE\n", self.render(*t).trim()),
            crate::syntax::Tree::HyperRef(text, url) => format!("\n.UR {}\n{}\n.UE\n", self.render(*url).trim(), self.render(*text).trim()),
            crate::syntax::Tree::DocRef(_, text) => self.render(*text),
            chain @ crate::syntax::Tree::Cat(..) => {
                let mut out = String::new();
                for p in chain.into_cat_parts() {
                    out.push_str(&self.render(p));
                }
                out
            }
            // bullets; a nested list is indented under its item
            crate::syntax::Tree::List(t, level) => {
                let items = self.render(*t);
                // back to the paragraph's indent after the list
                if level > 0 { format!(".RS\n{items}.RE\n") } else { format!("\n{items}.P\n") }
            }
            crate::syntax::Tree::ListItem(t, _) => format!(".IP \\(bu 2\n{}\n", self.render(*t).trim()),
            crate::syntax::Tree::MetaDataBlock(t) => self.render(*t),
            crate::syntax::Tree::MetaDataItem(key, value) => format!(".\\\" {key}: {}\n", value.trim()),
            crate::syntax::Tree::ImageSizeSpec(_, _) => String::new(),
            crate::syntax::Tree::Image(caption, _, _) => format!("\n.PP\n\\f[I]{}\\f[]\n", self.render(*caption).trim()),
            crate::syntax::Tree::LineBreak() => "\n".to_owned(),
            crate::syntax::Tree::VSpace() => "".to_owned(),
            crate::syntax::Tree::Empty() => "".to_owned(),
            crate::syntax::Tree::EmDash => "\\(em".to_owned(),
            crate::syntax::Tree::EnDash => "\\(en".to_owned(),
            crate::syntax::Tree::PassThrough(s) => s,
        }
    }
}
