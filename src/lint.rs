//! checks on top of the parser's own diagnostics: things that parse fine
//! but will not come out as the author meant

use crate::parser::{Diagnostic, Parser};
use crate::syntax::Tree;
use std::collections::BTreeSet;

/// all problems in `text`: parser diagnostics plus tree checks, by position
#[must_use]
pub fn lint(text: &str) -> Vec<Diagnostic> {
    let (tree, mut diags) = Parser::parse_with_diagnostics(text);
    diags.extend(check_tree(&tree, text));
    tree.dispose();
    diags.sort_by_key(|d| (d.line, d.col));
    diags
}

/// checks on a parsed tree; `text` is its source, for positions
#[must_use]
pub fn check_tree(tree: &Tree, text: &str) -> Vec<Diagnostic> {
    let mut w = Walk::default();
    w.walk(tree, false);
    let mut diags = Vec::new();
    for target in &w.refs {
        if !w.anchors.contains(target) {
            let (line, col) = find(text, &format!("(#{target})"), "");
            diags.push(Diagnostic {
                line,
                col,
                message: format!("link to unknown anchor '#{target}' (a heading names one as '# Title/{target}/')"),
            });
        }
    }
    // diagrams Pikchr cannot draw: the position inside the block, counted
    // from the line of its opening fence
    let fences: Vec<usize> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.strip_prefix("```").is_some_and(|k| matches!(k.trim(), "pikchr" | "pic")))
        .map(|(i, _)| i + 1)
        .collect();
    for (i, src) in w.diagrams.iter().enumerate() {
        if let Err(e) = crate::diagram::svg(src) {
            diags.push(Diagnostic {
                line: fences.get(i).map_or(1, |f| f + e.line),
                col: e.col,
                message: format!("diagram: {}, shown as code", e.message),
            });
        }
    }
    for name in &w.stray_colors {
        let (line, col) = find(text, &format!("\\{{{name}}}"), ">>(");
        diags.push(Diagnostic {
            line,
            col,
            message: format!("color '\\{{{name}}}' only works at the start of a chapter mark '>>(\\{{{name}}}X)' or a margin note '>(\\{{{name}}}…)'"),
        });
    }
    diags
}

#[derive(Default)]
struct Walk {
    anchors: BTreeSet<String>,
    refs: Vec<String>,
    stray_colors: Vec<String>,
    /// the source of every diagram block, in order
    diagrams: Vec<String>,
}

impl Walk {
    fn walk(&mut self, t: &Tree, in_mark: bool) {
        match t {
            Tree::Heading(b, _, name) => {
                if !name.is_empty() {
                    self.anchors.insert(name.clone());
                }
                self.walk(b, in_mark);
            }
            Tree::DocRef(target, b) => {
                self.refs.push(target.clone());
                self.walk(b, in_mark);
            }
            Tree::Color(b) => {
                if !in_mark {
                    if let Tree::Literal(name) = b.as_ref() {
                        self.stray_colors.push(name.clone());
                    }
                }
            }
            Tree::ChapterMark(b) | Tree::RightSidenote(b) | Tree::LeftSidenote(b) => self.walk(b, true),
            Tree::CodeBlock(kind, b) if crate::diagram::is_diagram(kind) => self.diagrams.push(crate::diagram::code_source(b)),
            Tree::Document(b) | Tree::Bold(b) | Tree::Italic(b) | Tree::BoldItalic(b) | Tree::SmallCaps(b)
            | Tree::InlineCode(b) | Tree::Quote(b) | Tree::Footnote(b) | Tree::List(b, _)
            | Tree::ListItem(b, _) | Tree::MetaDataBlock(b) | Tree::OrderedList(b, ..) | Tree::BlockQuote(b)
            | Tree::Strike(b) | Tree::Source(b, _) => self.walk(b, in_mark),
            Tree::Table(t) => t.rows.iter().flatten().for_each(|c| self.walk(c, in_mark)),
            Tree::Cat(..) => {
                for p in t.cat_parts() {
                    self.walk(p, in_mark);
                }
            }
            Tree::HyperRef(a, b) | Tree::CodeBlock(a, b) | Tree::ImageSizeSpec(a, b) => {
                self.walk(a, in_mark);
                self.walk(b, in_mark);
            }
            Tree::Image(a, b, c) => {
                self.walk(a, in_mark);
                self.walk(b, in_mark);
                self.walk(c, in_mark);
            }
            _ => {}
        }
    }
}

/// 1-based line and column of the first `needle` in `text` not directly
/// preceded by `not_after`
fn find(text: &str, needle: &str, not_after: &str) -> (usize, usize) {
    let hit = text
        .match_indices(needle)
        .map(|(i, _)| i)
        .find(|&i| not_after.is_empty() || !text[..i].ends_with(not_after));
    let Some(i) = hit else { return (1, 1) };
    let before = &text[..i];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, col)
}

#[cfg(test)]
mod tests {
    use super::lint;

    #[test]
    fn diagram_errors_point_into_the_block() {
        let d = lint("Text.\n\n```pikchr\nbox \"ok\"\nbox \"unclosed\n```\n");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!((d[0].line, d[0].col), (5, 5));
        assert!(lint("```pikchr\nbox \"fine\"; arrow\n```\n").is_empty());
    }

    #[test]
    fn clean_text() {
        assert!(lint("# A/a/\n\n>>(\\{red}s)\nSee [there](#a), _fine_.\n").is_empty());
    }

    #[test]
    fn unknown_anchor() {
        let d = lint("# A/a/\n\nSee [x](#b).\n");
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].line, d[0].col), (3, 8));
    }

    #[test]
    fn color_outside_chapter_mark() {
        let d = lint(">>(\\{red}s)\ntext \\{red}more\n");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!((d[0].line, d[0].col), (2, 6));
    }

    #[test]
    fn sorted_by_position() {
        let d = lint("x [y](#nope)\n\n_open\n\n*open\n");
        let lines: Vec<usize> = d.iter().map(|d| d.line).collect();
        assert_eq!(lines, vec![1, 3, 5]);
    }
}
