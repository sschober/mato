//! turns `pikchr` (and `pic`) code blocks into diagrams; see
//! crate::diagram. A block Pikchr cannot draw stays a code block, and
//! the linter reports the error.

use crate::diagram;
use crate::syntax::Tree;
use crate::{m_trc, Process};

#[derive(Default, Debug)]
pub struct CodeBlockProcessor {}

fn walk(exp: Tree) -> Tree {
    match exp {
        Tree::Document(dt, be) => Tree::Document(dt, Box::new(walk(*be))),
        chain @ Tree::Cat(..) => chain.map_cat_parts(walk),
        Tree::CodeBlock(kind, content) if diagram::is_diagram(&kind) => draw(kind, content),
        _ => exp,
    }
}

/// kept out of `walk`, which recurses once per node: its stack frame
/// stays small (debug builds of the tests run on 2 MB stacks)
#[inline(never)]
fn draw(kind: Box<Tree>, content: Box<Tree>) -> Tree {
    match diagram::svg(&diagram::code_source(&content)) {
        Ok(svg) => Tree::Diagram(svg),
        Err(_) => Tree::CodeBlock(kind, content),
    }
}

impl Process for CodeBlockProcessor {
    fn process(&mut self, exp: Tree) -> Tree {
        m_trc!("{:?}", self);
        walk(exp)
    }
}

pub fn new() -> Box<dyn Process> {
    Box::new(CodeBlockProcessor {})
}
