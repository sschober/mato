//! `//include chapter.md`: another file in the place of the line. It is read
//! as a text of its own, with its own notes and links by name; what it is
//! made of then stands in the document as if it had been written there.
use std::path::{Path, PathBuf};

use super::blocks::{address, Defs};
use super::{Diagnostic, Parser};
use crate::syntax::{empty, Tree};

/// a file that a document includes
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Included {
    /// its path, from where the document's own is given
    pub path: String,
    /// "" if it cannot be read
    pub text: String,
}

/// a document with the files it includes
#[derive(Debug)]
pub struct Parsed {
    pub tree: Tree,
    pub diagnostics: Vec<Diagnostic>,
    /// in the order of the text; a file included twice is there twice
    pub included: Vec<Included>,
}

/// files within files, and files in all: more are a mistake
const DEEPEST: usize = 16;
const MOST: usize = 1000;
/// how many files are looked into for what a text goes on with: those
/// before may be empty, or begin with others
const LOOKED_INTO: usize = 20;

#[derive(Debug, Default)]
pub(super) struct Files {
    /// the file being read and those it is included by, as the system knows them
    open: Vec<PathBuf>,
    /// where the file being read is, as the document's path has it
    dir: PathBuf,
    included: Vec<Included>,
}

/// what stands behind the end of an included text
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) enum Next {
    #[default]
    End,
    Text,
    Heading,
}

/// the file that the command `line` (without its `//`) names
pub(super) fn command(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("include")?;
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let name = rest.trim();
    let quoted = name.strip_prefix('"').and_then(|n| n.strip_suffix('"')).or_else(|| name.strip_prefix('<').and_then(|n| n.strip_suffix('>')));
    Some(quoted.unwrap_or(name))
}

impl Parser<'_> {
    /// the text of the file `path` with the files it includes
    #[must_use]
    pub fn parse_file(text: &str, path: &str) -> Parsed {
        let mut files = Files { dir: crate::parent_dir(path).to_path_buf(), ..Files::default() };
        files.open.extend(std::fs::canonicalize(path));
        let (tree, diagnostics, files) = Parser::parse_with(text, Some(files));
        Parsed { tree, diagnostics, included: files.map(|f| f.included).unwrap_or_default() }
    }

    /// does a line at `pos` include a file?
    pub(super) fn include_at(&self, pos: usize) -> bool {
        self.files.is_some() && self.text.get(pos..).and_then(|t| t.strip_prefix("//")).is_some_and(|t| command(t.split('\n').next().unwrap_or("")).is_some())
    }

    /// what follows at `pos`, the beginning of a line
    pub(super) fn next_at(&self, pos: usize) -> Next {
        if pos >= self.input_len {
            self.next
        } else if self.heading_at(pos) {
            Next::Heading
        } else if let Some(files) = self.files.as_ref().filter(|f| f.included.len() < MOST && self.include_at(pos)) {
            // what the file begins with
            match begins_with(&self.text[pos..], &files.dir, &mut { LOOKED_INTO }) {
                Next::End => self.next,
                next => next,
            }
        } else {
            Next::Text
        }
    }

    /// an `//include` where none can be
    pub(super) fn misplaced_include(&mut self, line: &str) {
        self.warn(format!("'//{line}' in a list, a quotation or a line: a file is included between paragraphs, left out"));
    }

    /// the line `//include …` at the current position; its parts belong
    /// into the document one by one
    pub(super) fn parse_include(&mut self, line: &str) -> Tree {
        let name = command(line).unwrap_or("").to_string();
        let read = self.read_file(&name);
        self.go_past(line.len() + 2);
        while !self.at_end() && self.current_char == b'\n' {
            self.advance();
        }
        let next = self.next_at(self.current_position);
        let (text, file) = read.unwrap_or_default();
        let (skipped, body) = without_head(&text);
        if body.is_empty() {
            return empty();
        }
        // what is between two paragraphs of one text is between those of two
        let mut own = body.to_string();
        if next != Next::End {
            own.push_str("\n\n");
        }
        let mut files = self.files.take().unwrap_or_default();
        let within = Path::new(&name).parent().map(Path::to_path_buf).unwrap_or_default();
        let path = files.dir.join(&name).to_string_lossy().into_owned();
        let dir = files.dir.join(&within);
        let outer = std::mem::replace(&mut files.dir, dir);
        files.open.push(file);

        let mut p = Parser::new(&own);
        let defs = Defs::scan(&own);
        defs.take_macros(&self.defs);
        p.defs = std::rc::Rc::new(defs);
        p.includes = true;
        p.files = Some(files);
        p.next = next;
        let mut tree = p.parse_complete_until(b"");

        self.defs.take_macros(&p.defs);
        for mut d in p.diagnostics {
            if d.file.is_none() {
                d.file = Some(path.clone());
                d.line += skipped;
            }
            self.diagnostics.push(d);
        }
        self.files = p.files.map(|mut f| {
            f.open.pop();
            f.dir = outer;
            f
        });
        if !within.as_os_str().is_empty() {
            move_paths(&mut tree, &within);
        }
        tree
    }

    /// the text of a file to include, and which one it is; None: it cannot
    /// be, which is said
    fn read_file(&mut self, name: &str) -> Option<(String, PathBuf)> {
        if name.is_empty() {
            self.warn("'//include' wants the name of a file: '//include chapter.md'");
            return None;
        }
        let files = self.files.as_mut()?;
        let path = files.dir.join(name);
        let shown = path.to_string_lossy().into_owned();
        let known = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let problem = if files.open.contains(&known) {
            format!("'{shown}' includes itself, left out")
        } else if files.open.len() > DEEPEST {
            format!("'{shown}' left out: files are included in files {DEEPEST} deep at most")
        } else if files.included.len() >= MOST {
            format!("'{shown}' left out: {MOST} files at most are included")
        } else {
            let read = read(&path);
            files.included.push(Included { path: shown.clone(), text: read.as_ref().map(Clone::clone).unwrap_or_default() });
            match read {
                Ok(text) => return Some((text, known)),
                Err(e) => format!("cannot read '{shown}': {e}, left out"),
            }
        };
        self.warn(problem);
        None
    }
}

/// the text of a file, with `\n` at the line ends; of nothing else, such as a
/// device, which may have no end
fn read(path: &Path) -> std::io::Result<String> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(std::io::Error::other("not a file"));
    }
    let text = std::fs::read_to_string(path)?;
    Ok(if text.contains("\r\n") { text.replace("\r\n", "\n") } else { text })
}

/// what a text begins with, where that may be a file from `dir`
fn begins_with(text: &str, dir: &Path, left: &mut usize) -> Next {
    let mut text = text.trim_start_matches('\n');
    while !text.is_empty() {
        let (line, below) = text.split_once('\n').unwrap_or((text, ""));
        let Some(name) = line.strip_prefix("//").and_then(command) else {
            return if Parser::new(line).heading_at(0) { Next::Heading } else { Next::Text };
        };
        if *left == 0 {
            return Next::Text;
        }
        *left -= 1;
        let path = dir.join(name);
        let within = read(&path).map_or(Next::End, |t| begins_with(without_head(&t).1, path.parent().unwrap_or(dir), left));
        if within != Next::End {
            return within;
        }
        text = below.trim_start_matches('\n');
    }
    Next::End
}

/// a text without the meta data at its beginning, which is for when it is set
/// alone, and without the blank lines around it; and how many lines are gone
/// before it
fn without_head(text: &str) -> (usize, &str) {
    let mut rest = text.trim_start_matches('\u{feff}');
    if rest.starts_with("---") && Parser::new(rest).is_meta_data_block() {
        let end = rest.find("\n---").map_or(rest.len(), |i| i + 1);
        rest = rest[end..].split_once('\n').map_or("", |(_, r)| r);
    }
    while let Some((_, r)) = rest.split_once('\n').filter(|(l, _)| l.trim().is_empty()) {
        rest = r;
    }
    let skipped = text[..text.len() - rest.len()].matches('\n').count();
    (skipped, rest.trim_end())
}

/// pictures and links are written from where the file is that they are in
fn move_paths(tree: &mut Tree, dir: &Path) {
    let moved = |t: &mut Tree, link: bool| {
        let t = if let Tree::Titled(t, _) = t { t.as_mut() } else { t };
        if let Tree::Literal(p) = t {
            if is_relative(p) {
                if link {
                    let Tree::Literal(d) = address(&format!("{}/", dir.display())) else { return };
                    p.insert_str(0, &d);
                } else {
                    *p = dir.join(&*p).to_string_lossy().into_owned();
                }
            }
        }
    };
    tree.each(|t| match t {
        Tree::Image(_, path, _) => moved(path, false),
        Tree::HyperRef(_, path) => moved(path, true),
        _ => {}
    });
}

/// a path, and not from the root, nor an address
fn is_relative(p: &str) -> bool {
    let scheme = p.split(['/', '?', '#']).next().is_some_and(|s| s.contains(':'));
    !(p.is_empty() || p.starts_with(['/', '#', '?']) || scheme)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// files in a directory of their own; the first is the document
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str, files: &[(&str, &str)]) -> Dir {
            let dir = std::env::temp_dir().join(format!("mato-include-{name}-{}", std::process::id()));
            for (file, text) in files {
                let path = dir.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
            Dir(dir)
        }

        fn parse(&self, text: &str) -> Parsed {
            Parser::parse_file(text, &self.0.join("main.md").to_string_lossy())
        }

        /// file, line and message, the file without the directory
        fn problems(&self, text: &str) -> Vec<(String, usize, String)> {
            let dir = format!("{}/", self.0.display());
            let of = |d: Diagnostic| (d.file.unwrap_or_default().replace(&dir, ""), d.line, d.message.replace(&dir, ""));
            crate::lint::lint_file(text, &self.0.join("main.md").to_string_lossy()).into_iter().map(of).collect()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// the parts of a tree; joined pairs taken apart
    fn parts(t: &Tree) -> Vec<String> {
        fn go(t: &Tree, out: &mut Vec<String>) {
            match t {
                Tree::Document(b) => go(b, out),
                Tree::Cat(..) => t.cat_parts().into_iter().for_each(|p| go(p, out)),
                Tree::Empty() => {}
                _ => out.push(format!("{t:?}")),
            }
        }
        let mut out = Vec::new();
        go(t, &mut out);
        out
    }

    #[test]
    fn files_are_as_if_written_there() {
        let pieces = ["Some text,\non two lines.", "# One\n\nText.", "## Two\nText.", "```\ncode\n```", "| a |\n|---|\n| b |", "> quoted", "- a\n- b", "$$x$$", "Last*ly*", "Title\n=====", "---", "//pagebreak"];
        for a in pieces {
            for b in pieces {
                let d = Dir::new("same", &[("a.md", a), ("b.md", &format!("\n{b}\n\n")), ("ab.md", "//include a.md\n//include b.md\n"), ("none.md", "\n")]);
                // (two lists or quotations in a row are one only within a file)
                let whole = |t: &str| parts(&Parser::parse(t));
                if a == b || a == "---" || a.starts_with(['|', '>']) || b.starts_with(['|', '>']) {
                    continue;
                }
                for (text, want) in [
                    ("//include a.md\n\n//include b.md", format!("{a}\n\n{b}")),
                    ("//include a.md\n//include none.md\n//include b.md\n", format!("{a}\n\n{b}")),
                    ("//include ab.md", format!("{a}\n\n{b}")),
                    ("Before.\n\n//include ab.md\n\nAfter.", format!("Before.\n\n{a}\n\n{b}\n\nAfter.")),
                    ("Before.\n//include a.md\nAfter.", format!("Before.\n\n{a}\n\nAfter.")),
                    ("# H\n\n//include a.md\n\n# I", format!("# H\n\n{a}\n\n# I")),
                    ("# H\n\n//include ab.md\n\n# I\n\nx", format!("# H\n\n{a}\n\n{b}\n\n# I\n\nx")),
                ] {
                    assert_eq!(parts(&d.parse(text).tree), whole(&want), "{text:?} {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn each_file_has_its_own_names_and_paths() {
        let d = Dir::new(
            "names",
            &[
                ("ch/one.md", "---\ntitle: One\n---\n\nA[^1] [to](b.md) [web](http://a.b) [there](#x) ![P](p.png)\n\n[^1]: first\n\n//include more/in.md\n"),
                ("ch/more/in.md", "![Q](q.png \"T\") $\\R$ ![R](/r.png)\n\n$$\\newcommand{\\Q}{q}$$\n"),
                ("two.md", "B[^1] $\\Q$\n\n[^1]: second\n"),
            ],
        );
        let p = d.parse("$$\\newcommand{\\R}{x}$$\n\n//include \"ch/one.md\"\n\n//include <two.md>\n");
        let t = format!("{:?}", p.tree);
        for want in ["first", "second", "\"ch/b.md\"", "\"http://a.b\"", "\"ch/p.png\"", "\"ch/more/q.png\"", "\"/r.png\""] {
            assert!(t.contains(want), "{want}: {t}");
        }
        assert!(!t.contains("MetaData"), "{t}");
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        let files: Vec<_> = p.included.iter().map(|i| Path::new(&i.path).strip_prefix(&d.0).unwrap().to_str().unwrap()).collect();
        assert_eq!(files, ["ch/one.md", "ch/more/in.md", "two.md"]);
    }

    #[test]
    fn problems_name_the_file_and_line() {
        let d = Dir::new(
            "problems",
            &[
                ("a.md", "---\ntitle: x\n---\n\nAn *open one\n\n[x](#nowhere) [y](#main)\n\n```pikchr\nbox \"a\n```\n"),
                ("main.md", ""),
                ("loop.md", "//include loop.md\n\n//include main.md\n"),
                ("bin.md", ""),
            ],
        );
        fs::write(d.0.join("bin.md"), [0xff, 0xfe, b'a']).unwrap();
        let of = |text: &str| d.problems(text).into_iter().map(|(f, l, m)| format!("{f}:{l}: {}", m.split(" (").next().unwrap())).collect::<Vec<_>>();
        assert_eq!(
            of("# Main\n\n[z](#none)\n\n//include a.md\n"),
            [":3: link to unknown anchor '#none'", "a.md:5: unclosed italic '*', taken as text", "a.md:7: link to unknown anchor '#nowhere'", "a.md:10: diagram: unrecognized token, shown as code"]
        );
        assert_eq!(of("//include loop.md"), ["loop.md:1: 'loop.md' includes itself, left out", "loop.md:3: 'main.md' includes itself, left out"]);
        let gone = of("a\n\n//include gone.md\n\n//include bin.md\n\n//include\n");
        assert!(gone[0].starts_with(":3: cannot read 'gone.md'") && gone[1].starts_with(":5: cannot read 'bin.md'") && gone[2].starts_with(":7: '//include' wants"), "{gone:?}");
        for text in ["> //include a.md", "- a\n\n  //include a.md\n"] {
            let p = of(text);
            assert!(p.len() == 1 && p[0].contains("in a list, a quotation"), "{p:?}");
        }
        assert!(of("```\n//include gone.md\n```\n\n<!--\n//include gone.md\n-->\n\n//includes\n").is_empty());
    }

    #[test]
    fn a_text_alone_includes_nothing() {
        let (t, d) = Parser::parse_with_diagnostics("a\n\n//include x.md\n");
        assert!(format!("{t:?}").contains("PassThrough(\"include x.md\")") && d.is_empty());
    }

    #[test]
    fn files_that_multiply_come_to_an_end() {
        let twice = |n: usize| (format!("{n}.md"), format!("//include {0}.md\n//include {0}.md\n", n + 1));
        let files: Vec<_> = (0..14).map(twice).chain([("14.md".to_string(), "x\n".to_string())]).collect();
        let d = Dir::new("many", &files.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect::<Vec<_>>());
        assert_eq!(d.parse("//include 0.md\n").included.len(), MOST);
    }
}
