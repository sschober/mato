//! capture the essence of a markdown abstract syntax tree
//!

use crate::lang::Lang;
use crate::process::image_converter::Place;
use std::fmt;

/// what a quotation that begins with `[!NOTE]` or the like is, as on GitHub
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alert {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl Alert {
    pub const ALL: [Alert; 5] = [Alert::Note, Alert::Tip, Alert::Important, Alert::Warning, Alert::Caution];

    /// in small letters, as in `--alert-note`
    #[must_use]
    pub fn name(self) -> &'static str {
        ["note", "tip", "important", "warning", "caution"][self as usize]
    }

    /// the kind that a line begins with, `[!NOTE]`, and what stands behind
    /// it; capitals do not matter
    #[must_use]
    pub fn of(line: &str) -> Option<(Alert, &str)> {
        let (name, rest) = line.trim().strip_prefix("[!")?.split_once(']')?;
        // (`[!NOTE](url)` is a link)
        if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
            return None;
        }
        let alert = Alert::ALL.into_iter().find(|a| a.name().eq_ignore_ascii_case(name))?;
        Some((alert, rest.trim_start()))
    }

    /// what stands above its text
    #[must_use]
    pub fn title(self, lang: Lang) -> &'static str {
        let titles = match lang {
            Lang::En => ["Note", "Tip", "Important", "Warning", "Caution"],
            Lang::De => ["Hinweis", "Tipp", "Wichtig", "Warnung", "Vorsicht"],
            Lang::Fr => ["Note", "Astuce", "Important", "Avertissement", "Attention"],
            Lang::Es => ["Nota", "Consejo", "Importante", "Advertencia", "Precaución"],
            Lang::It => ["Nota", "Suggerimento", "Importante", "Avvertenza", "Attenzione"],
            Lang::Nl => ["Opmerking", "Tip", "Belangrijk", "Waarschuwing", "Let op"],
        };
        titles[self as usize]
    }
}

/// Expressions are the building blocks of an abstract syntax tree
#[derive(Debug)]
pub enum Tree {
    Document(Box<Tree>),
    /// Separate consequential paragraphs
    Paragraph(),
    /// code and stuff
    PreformattedLiteral(String),
    /// A literal is a string rendered as is
    Literal(String),
    /// An escaped literal probably has to be treated in a special
    /// way, depending on the rendering backend
    EscapeLit(String),
    /// A dropping capital, usually found at the beginning of chapters
    /// lowering down given amount of lines
    DropCap(char, u8),
    // A color specification
    Color(Box<Tree>),
    /// Most often a single digit signifying the chapter number, and a color
    ChapterMark(Box<Tree>),
    /// Section headers with a separate parameter specifying the level
    Heading(Box<Tree>, u8, String),
    /// Encapsulates boldness; can contain various other formattings
    Bold(Box<Tree>),
    /// Encapsulates cursiveness; can contain varios other formattings
    Italic(Box<Tree>),
    /// Bold and Italic at the same time - nesting does not work here
    /// as we ne a special escape sequence to activate this: \*[BDI]
    BoldItalic(Box<Tree>),
    SmallCaps(Box<Tree>),
    /// `$a$`, `$$a$$`
    Math(Box<Math>),
    /// Encapsulates code placed as a separate block, set apart from
    /// normal, flowing text
    CodeBlock(Box<Tree>, Box<Tree>),
    /// a diagram drawn from a `pikchr` code block: its SVG
    Diagram(String),
    /// Encapsulates text rendered in non-proportional font, usually
    /// used for computer code, placed in line with normal text
    InlineCode(Box<Tree>),
    Quote(Box<Tree>),
    Footnote(Box<Tree>),
    RightSidenote(Box<Tree>),
    /// `<(…)`: beside the first line of the paragraph it is in
    LeftSidenote(Box<Tree>),
    // web-link
    HyperRef(Box<Tree>, Box<Tree>),
    /// the address of a link that has a title, `[text](address "title")`
    Titled(Box<Tree>, String),
    // document internal link
    DocRef(String, Box<Tree>),
    // this enables composition, forming the tree
    Cat(Box<Tree>, Box<Tree>),
    // Lists, should contain ListItems
    List(Box<Tree>, u8),
    // singular items of lists
    ListItem(Box<Tree>, u8),
    // captures a meta data block, basically a list of key values
    // like title, author etc.
    MetaDataBlock(Box<Tree>),
    // a singular meta data item
    MetaDataItem(String, String),
    // captures size specification in the of XxY
    ImageSizeSpec(Box<Tree>, Box<Tree>),
    /// image with caption, path, and image size spec
    Image(Box<Tree>, Box<Tree>, Box<Tree>),
    /// new line
    LineBreak(),
    /// some vertical space, inserted after headings
    VSpace(),
    // this is a neutral element, yielding no ouput
    Empty(),
    /// typographic em dash (---)
    EmDash,
    /// typographic en dash (--)
    EnDash,
    /// a `'` that is a quotation mark, not an apostrophe: does it open?
    SingleQuote(bool),
    /// a `//` line: a command to the typesetter (`//pagebreak`)
    PassThrough(String),
    /// a numbered list: its level and first number
    OrderedList(Box<Tree>, u8, u32),
    /// at the start of a list item, `[x]` or `[ ]`
    Checkbox(bool),
    /// `>`; with a first line such as `[!NOTE]` it is an alert
    BlockQuote(Option<Alert>, Box<Tree>),
    Table(Box<Table>),
    /// a horizontal rule
    Rule,
    /// a line end that stays one
    HardBreak,
    Strike(Box<Tree>),
    /// `[@key, p. 3]` or `@key`: as the text it is without a bibliography,
    /// and as written
    Cite(Box<Tree>, String),
    /// the list of works cited, for `//bibliography`
    Bibliography(Vec<Reference>),
    /// in a link, the number of the page the heading with this name is on
    PageNumber(String),
    /// in front of a heading's text: its number, "2.1", and what stands
    /// above a chapter's, "Chapter 2" (see `process::numbering`)
    HeadingNumber(String, String),
    /// a picture, a table or a diagram with a caption or a number
    Figure(Box<Figure>),
    /// the table of contents, for `//toc`
    Toc(Vec<TocEntry>),
    /// `#(text = term > below it)`: a term for the index, with the text as
    /// it is; without levels the text is the term
    IndexMark(Box<Tree>, Vec<Tree>),
    /// a place with a name, which takes no space
    Place(String),
    /// for `//index`
    Index(Vec<IndexEntry>),
    /// a tree and how it was written, where that is not what `mato fmt`
    /// would write for it; [`Tree::resolve`] leaves only the tree
    Source(Box<Tree>, String),
}

/// a formula as LaTeX has it (see `crate::math`)
#[derive(Debug, Clone)]
pub struct Math {
    pub tex: String,
    /// on a line of its own
    pub display: bool,
    /// what stands behind it as `/name/`
    pub name: String,
    /// its names and numbers, that one's too, and those of its lines
    pub labels: Vec<crate::math::Label>,
    /// what was read from `tex`, once for all who need it
    pub node: std::rc::Rc<crate::math::Node>,
}

/// see `process::figures`
#[derive(Debug)]
pub struct Figure {
    pub body: Tree,
    /// with its number; a picture has its own
    pub caption: Tree,
    /// what links lead to; "": it has no number either
    pub name: String,
    /// "1", or "2.1" in a chapter
    pub number: String,
    /// "Figure 1"
    pub label: String,
    /// where a table or a diagram goes; a picture has its own
    pub place: Place,
}

/// a heading in the table of contents
#[derive(Debug)]
pub struct TocEntry {
    pub anchor: String,
    /// from 0
    pub level: u8,
    pub text: Tree,
    /// "" without one
    pub number: String,
}

/// a term in the index
#[derive(Debug)]
pub struct IndexEntry {
    /// from 0
    pub level: u8,
    pub text: Tree,
    /// in the order of the text
    pub places: Vec<IndexPlace>,
    /// it starts with another letter than the one before
    pub new_letter: bool,
}

#[derive(Debug)]
pub struct IndexPlace {
    /// a `Tree::Place`
    pub anchor: String,
    /// the heading it is under
    pub section: Option<String>,
}

/// a work in the list of those cited
#[derive(Debug)]
pub struct Reference {
    /// what the citations link to
    pub anchor: String,
    /// `[1]`, where they are numbered
    pub label: Option<String>,
    pub text: Tree,
}

/// `rows[0]` is the head; every row has as many cells as `align`
#[derive(Debug, Default)]
pub struct Table {
    pub align: Vec<Align>,
    pub rows: Vec<Vec<Tree>>,
    /// the cells that take the room of others: row, column, and over how
    /// many rows and columns
    pub spans: Vec<[usize; 4]>,
}

impl Table {
    /// over how many rows and columns a cell goes; None: another one is there
    #[must_use]
    pub fn span(&self, row: usize, col: usize) -> Option<(usize, usize)> {
        let here = self.spans.iter().find(|[r, c, rows, cols]| (*r..r + rows).contains(&row) && (*c..c + cols).contains(&col));
        match here {
            Some([r, c, rows, cols]) if (*r, *c) == (row, col) => Some((*rows, *cols)),
            Some(_) => None,
            None => Some((1, 1)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Tree {
    /// constructs new Exp of self and expr
    #[must_use]
    pub fn cat(self, expr: Self) -> Self {
        Self::Cat(Box::new(self), Box::new(expr))
    }
    pub fn cat_box(self, expr: Box<Self>) -> Box<Self> {
        Box::new(Self::Cat(Box::new(self), expr))
    }

    /// A chain of `Cat`s split down its left side: `Cat(Cat(a, b), c)`
    /// gives a, b, c. The parser joins every piece of a paragraph to what
    /// came before, so such a chain is as deep as the paragraph is long;
    /// walking it in a loop and recursing into the parts only keeps the
    /// recursion as deep as the markup is nested (at most 64 levels).
    #[must_use]
    pub fn cat_parts(&self) -> Vec<&Tree> {
        let mut parts = Vec::new();
        let mut t = self;
        while let Tree::Cat(a, b) = t {
            parts.push(b.as_ref());
            t = a;
        }
        parts.push(t);
        parts.reverse();
        parts
    }

    /// [`Tree::cat_parts`], by value
    #[must_use]
    pub fn into_cat_parts(self) -> Vec<Tree> {
        let mut parts = Vec::new();
        let mut t = self;
        loop {
            match t {
                Tree::Cat(a, b) => {
                    parts.push(*b);
                    t = *a;
                }
                other => {
                    parts.push(other);
                    break;
                }
            }
        }
        parts.reverse();
        parts
    }

    /// `f` on every part of a chain, joined again in the same shape
    #[must_use]
    pub fn map_cat_parts(self, mut f: impl FnMut(Tree) -> Tree) -> Tree {
        let mut parts = self.into_cat_parts().into_iter();
        let mut acc = f(parts.next().expect("a chain has a first part"));
        for p in parts {
            acc = acc.cat(f(p));
        }
        acc
    }

    /// the trees a node holds
    pub(crate) fn children_mut(&mut self) -> Vec<&mut Tree> {
        match self {
            Tree::Cat(a, b) | Tree::HyperRef(a, b) | Tree::CodeBlock(a, b) | Tree::ImageSizeSpec(a, b) => vec![a, b],
            Tree::Image(a, b, c) => vec![a, b, c],
            Tree::Document(b) | Tree::Color(b) | Tree::ChapterMark(b) | Tree::Heading(b, ..) | Tree::Bold(b) | Tree::Italic(b)
            | Tree::BoldItalic(b) | Tree::SmallCaps(b) | Tree::InlineCode(b) | Tree::Quote(b) | Tree::Footnote(b)
            | Tree::RightSidenote(b) | Tree::LeftSidenote(b) | Tree::DocRef(_, b) | Tree::List(b, _) | Tree::ListItem(b, _) | Tree::MetaDataBlock(b)
            | Tree::OrderedList(b, ..) | Tree::BlockQuote(_, b) | Tree::Strike(b) | Tree::Source(b, _) | Tree::Titled(b, _) | Tree::Cite(b, _) | Tree::IndexMark(b, _) => vec![b],
            Tree::Index(e) => e.iter_mut().map(|e| &mut e.text).collect(),
            Tree::Bibliography(r) => r.iter_mut().map(|r| &mut r.text).collect(),
            Tree::Toc(e) => e.iter_mut().map(|e| &mut e.text).collect(),
            Tree::Figure(f) => vec![&mut f.body, &mut f.caption],
            Tree::Table(t) => t.rows.iter_mut().flatten().collect(),
            _ => Vec::new(),
        }
    }

    /// [`Tree::children_mut`], to read
    pub(crate) fn children(&self) -> Vec<&Tree> {
        match self {
            Tree::Cat(a, b) | Tree::HyperRef(a, b) | Tree::CodeBlock(a, b) | Tree::ImageSizeSpec(a, b) => vec![a, b],
            Tree::Image(a, b, c) => vec![a, b, c],
            Tree::Document(b) | Tree::Color(b) | Tree::ChapterMark(b) | Tree::Heading(b, ..) | Tree::Bold(b) | Tree::Italic(b)
            | Tree::BoldItalic(b) | Tree::SmallCaps(b) | Tree::InlineCode(b) | Tree::Quote(b) | Tree::Footnote(b)
            | Tree::RightSidenote(b) | Tree::LeftSidenote(b) | Tree::DocRef(_, b) | Tree::List(b, _) | Tree::ListItem(b, _) | Tree::MetaDataBlock(b)
            | Tree::OrderedList(b, ..) | Tree::BlockQuote(_, b) | Tree::Strike(b) | Tree::Source(b, _) | Tree::Titled(b, _) | Tree::Cite(b, _) | Tree::IndexMark(b, _) => vec![b],
            Tree::Index(e) => e.iter().map(|e| &e.text).collect(),
            Tree::Bibliography(r) => r.iter().map(|r| &r.text).collect(),
            Tree::Toc(e) => e.iter().map(|e| &e.text).collect(),
            Tree::Figure(f) => vec![&f.body, &f.caption],
            Tree::Table(t) => t.rows.iter().flatten().collect(),
            _ => Vec::new(),
        }
    }

    /// what is meant instead of how it was written, as in [`Tree::resolve`]
    pub(crate) fn meant(&self) -> &Tree {
        let mut t = self;
        while let Tree::Source(inner, _) = t {
            t = inner;
        }
        t
    }

    /// [`Tree::cat_parts`] of the resolved tree
    pub(crate) fn meant_parts(&self) -> Vec<&Tree> {
        let mut parts = Vec::new();
        let mut t = self.meant();
        while let Tree::Cat(a, b) = t {
            parts.push(b.meant());
            t = a.meant();
        }
        parts.push(t);
        parts.reverse();
        parts
    }

    /// `f` on every node, the outer ones first (in a loop, like
    /// [`Tree::cat_parts`])
    pub fn each(&mut self, mut f: impl FnMut(&mut Tree)) {
        let mut stack = vec![self];
        while let Some(t) = stack.pop() {
            f(t);
            stack.extend(t.children_mut());
        }
    }

    /// `f` on every node in the order of the text, the outer ones first
    pub fn each_in_order(&mut self, mut f: impl FnMut(&mut Tree)) {
        let mut stack = vec![self];
        while let Some(t) = stack.pop() {
            f(t);
            stack.extend(t.children_mut().into_iter().rev());
        }
    }

    /// what is meant instead of how it was written: no [`Tree::Source`]
    #[must_use]
    pub fn resolve(mut self) -> Tree {
        self.each(|t| {
            while let Tree::Source(inner, _) = t {
                *t = std::mem::replace(inner, Tree::Empty());
            }
        });
        self
    }

    /// Drops the tree without recursing down its `Cat` chains, as the drop
    /// the compiler writes would, once per link. (Tree cannot implement
    /// Drop itself: the walkers move its parts out by matching.)
    pub fn dispose(self) {
        let mut stack = vec![self];
        while let Some(t) = stack.pop() {
            match t {
                Tree::Cat(a, b) | Tree::HyperRef(a, b) | Tree::CodeBlock(a, b) | Tree::ImageSizeSpec(a, b) => {
                    stack.push(*a);
                    stack.push(*b);
                }
                Tree::Document(b)
                | Tree::Color(b)
                | Tree::ChapterMark(b)
                | Tree::Heading(b, _, _)
                | Tree::Bold(b)
                | Tree::Italic(b)
                | Tree::BoldItalic(b)
                | Tree::SmallCaps(b)
                | Tree::InlineCode(b)
                | Tree::Quote(b)
                | Tree::Footnote(b)
                | Tree::RightSidenote(b)
                | Tree::LeftSidenote(b)
                | Tree::DocRef(_, b)
                | Tree::List(b, _)
                | Tree::ListItem(b, _)
                | Tree::OrderedList(b, ..)
                | Tree::BlockQuote(_, b)
                | Tree::Strike(b)
                | Tree::Source(b, _)
                | Tree::Titled(b, _)
                | Tree::Cite(b, _)
                | Tree::MetaDataBlock(b) => stack.push(*b),
                Tree::Bibliography(r) => stack.extend(r.into_iter().map(|r| r.text)),
                Tree::Toc(e) => stack.extend(e.into_iter().map(|e| e.text)),
                Tree::Index(e) => stack.extend(e.into_iter().map(|e| e.text)),
                Tree::IndexMark(b, levels) => {
                    stack.push(*b);
                    stack.extend(levels);
                }
                Tree::Figure(f) => stack.extend([f.body, f.caption]),
                Tree::Table(t) => stack.extend(t.rows.into_iter().flatten()),
                Tree::Image(a, b, c) => {
                    stack.push(*a);
                    stack.push(*b);
                    stack.push(*c);
                }
                _ => {}
            }
        }
    }
}

fn address_of(t: &Tree) -> String {
    format!("{t:p}").strip_prefix('0').unwrap().to_owned()
}

/// incomplete display impl that generates graphviz dot
/// notation tree
impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Tree::Cat(..) => {
                // what writing each link with its two halves gave: the
                // links' headers from the top down, then the parts
                let mut t = self;
                while let Tree::Cat(t1, t2) = t {
                    writeln!(f, "{}[label=\"||\"];\n{} -> {{{},{}}};", address_of(t), address_of(t), address_of(t1), address_of(t2))?;
                    t = t1;
                }
                for (i, p) in self.cat_parts().into_iter().enumerate() {
                    if i > 0 {
                        writeln!(f)?;
                    }
                    write!(f, "{p}")?;
                }
                Ok(())
            }
            Tree::Literal(s) => write!(
                f,
                "{} [label=\"l('{}')\"];",
                address_of(self),
                s.replace("\"", "")
            ),
            Tree::Document(t) => write!(
                f,
                "digraph graphname {{\n{}[label=\"Root\"];\n{} ->{};\n{}\n}}",
                address_of(self),
                address_of(self),
                address_of(t),
                t
            ),
            Tree::Paragraph() => write!(f, "{} [label=\"P\"];", address_of(self)),
            Tree::PreformattedLiteral(_) => todo!(),
            Tree::EscapeLit(s) => write!(
                f,
                "{} [label=\"el('{}')\"];",
                address_of(self),
                s.replace("\"", "")
            ),
            Tree::DropCap(_, _) => todo!(),
            Tree::Color(_) => todo!(),
            Tree::ChapterMark(_) => todo!(),
            Tree::Heading(t, lvl, _) => {
                write!(
                    f,
                    "{} [label=\"H {}\"];\n{} -> {};\n{}",
                    address_of(self),
                    lvl,
                    address_of(self),
                    address_of(t),
                    *t
                )
            }
            Tree::Bold(t) => write!(
                f,
                "{} [label=\"B\"];\n{} -> {};\n{}",
                address_of(self),
                address_of(self),
                address_of(t),
                *t
            ),
            Tree::Italic(t) => write!(
                f,
                "{} [label=\"I\"];\n{} -> {};\n{}",
                address_of(self),
                address_of(self),
                address_of(t),
                *t
            ),
            Tree::BoldItalic(_) => todo!(),
            Tree::SmallCaps(_) => todo!(),
            Tree::CodeBlock(_, _) => todo!(),
            Tree::Diagram(_) | Tree::Math(_) => todo!(),
            Tree::InlineCode(t) => write!(
                f,
                "{} [label=\"C\"]; {} -> {};\n{}",
                address_of(self),
                address_of(self),
                address_of(t),
                *t
            ),
            Tree::Quote(_) => todo!(),
            Tree::Footnote(_) => todo!(),
            Tree::RightSidenote(_) => todo!(),
            Tree::HyperRef(_, _) => todo!(),
            Tree::DocRef(_, _) => todo!(),
            Tree::List(t, l) => write!(
                f,
                "{} [label=\"L {}\"];\n{} -> {};\n{}",
                address_of(self),
                l,
                address_of(self),
                address_of(t),
                *t
            ),
            Tree::ListItem(t, l) => write!(
                f,
                "{} [label=\"Li {}\"];\n{} -> {};\n{}",
                address_of(self),
                l,
                address_of(self),
                address_of(t),
                *t
            ),
            Tree::MetaDataBlock(_) => todo!(),
            Tree::MetaDataItem(_, _) => todo!(),
            Tree::ImageSizeSpec(_, _) => todo!(),
            Tree::Image(_, _, _) => todo!(),
            Tree::LineBreak() => write!(f, "{} [label=\"\\\\n\"]", address_of(self)),
            Tree::VSpace() => write!(f, "{} [label=\"V\"]", address_of(self)),
            Tree::Empty() => write!(f, "{} [label=\"\"]", address_of(self)),
            Tree::EmDash => write!(f, "{} [label=\"---\"]", address_of(self)),
            Tree::EnDash => write!(f, "{} [label=\"--\"]", address_of(self)),
            Tree::SingleQuote(_) => write!(f, "{} [label=\"'\"]", address_of(self)),
            Tree::PassThrough(_) => write!(f, "{} [label=\"//\"]", address_of(self)),
            Tree::Source(t, _) | Tree::Titled(t, _) | Tree::Cite(t, _) | Tree::IndexMark(t, _) => t.fmt(f),
            Tree::OrderedList(t, ..) | Tree::BlockQuote(_, t) | Tree::Strike(t) | Tree::LeftSidenote(t) => {
                write!(f, "{} [label=\"\"];\n{} -> {};\n{t}", address_of(self), address_of(self), address_of(t))
            }
            Tree::Table(_) | Tree::Bibliography(_) | Tree::Toc(_) | Tree::Index(_) | Tree::Place(_) | Tree::Figure(_) | Tree::PageNumber(_) | Tree::HeadingNumber(..) | Tree::Rule | Tree::HardBreak | Tree::Checkbox(_) => write!(f, "{} [label=\"\"]", address_of(self)),
        }
    }
}

// TODO all these to_string invocation incur a copy!
#[must_use]
pub fn lit(s: &str) -> Tree {
    Tree::Literal(s.to_string())
}
#[must_use]
pub fn prelit(s: &str) -> Tree {
    Tree::PreformattedLiteral(s.to_string())
}
#[must_use]
pub fn escape_lit(s: &str) -> Tree {
    Tree::EscapeLit(s.to_string())
}
#[must_use]
pub fn heading(exp: Tree, lvl: u8, name: &str) -> Tree {
    Tree::Heading(Box::new(exp), lvl, name.to_string())
}
#[must_use]
pub fn color(exp: Tree) -> Tree {
    Tree::Color(Box::new(exp))
}
#[must_use]
pub fn footnote(exp: Tree) -> Tree {
    Tree::Footnote(Box::new(exp))
}
#[must_use]
pub fn hyperref(exp1: Tree, exp2: Tree) -> Tree {
    Tree::HyperRef(Box::new(exp1), Box::new(exp2))
}
#[must_use]
pub fn bold(exp: Tree) -> Tree {
    Tree::Bold(Box::new(exp))
}
#[must_use]
pub fn list(exp: Tree, level: u8) -> Tree {
    Tree::List(Box::new(exp), level)
}
#[must_use]
pub fn list_item(exp: Tree, level: u8) -> Tree {
    Tree::ListItem(Box::new(exp), level)
}
#[must_use]
pub fn meta_data_item(key: String, value: String) -> Tree {
    Tree::MetaDataItem(key, value)
}
#[must_use]
pub fn meta_data_block(exp: Tree) -> Tree {
    Tree::MetaDataBlock(Box::new(exp))
}
#[must_use]
pub fn image_size(x: Tree, y: Tree) -> Tree {
    Tree::ImageSizeSpec(Box::new(x), Box::new(y))
}
#[must_use]
pub fn image(caption: Tree, path: Tree, size_spec: Tree) -> Tree {
    Tree::Image(Box::new(caption), Box::new(path), Box::new(size_spec))
}
#[must_use]
pub fn empty() -> Tree {
    Tree::Empty()
}
pub fn cat(t1: Tree, t2: Tree) -> Tree {
    Tree::Cat(Box::new(t1), Box::new(t2))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the dot output of a chain is what writing each link with its two
    /// halves, recursively, gave
    #[test]
    fn dot_of_a_chain_as_before() {
        fn recursive(t: &Tree) -> String {
            match t {
                Tree::Cat(t1, t2) => format!(
                    "{}[label=\"||\"];\n{} -> {{{},{}}};\n{}\n{}",
                    address_of(t),
                    address_of(t),
                    address_of(t1),
                    address_of(t2),
                    recursive(t1),
                    recursive(t2)
                ),
                other => format!("{other}"),
            }
        }
        let make = || lit("a").cat(lit("b").cat(lit("c"))).cat(Tree::Empty()).cat(lit("d"));
        let t = make();
        assert_eq!(format!("{t}"), recursive(&t));
        let parts: Vec<String> = t.cat_parts().iter().map(|p| format!("{p:?}")).collect();
        assert_eq!(parts, ["Literal(\"a\")", "Cat(Literal(\"b\"), Literal(\"c\"))", "Empty", "Literal(\"d\")"]);
        assert_eq!(format!("{:?}", make().map_cat_parts(|p| p)), format!("{t:?}"));
        t.dispose();
    }
}
