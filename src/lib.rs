//! mato typesets Markdown into PDF: the parser makes a syntax tree
//! (`parser`, `syntax`), the typesetter sets it into pages (`typeset`),
//! `pdf` writes them. `topdf` is all of it in one call.

use config::Config;
use core::fmt::Debug;
use opts::ParserResult;
use parser::{Parsed, Parser};
use process::chain::Chain;
use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use syntax::Tree;

use crate::process::{anchors, bibliography, canonicalize, chain, code_block, figures, french, image_converter, index, numbering, page_refs};

pub mod bibtex;
pub mod bincache;
pub mod config;
pub mod css;
pub mod data;
pub mod diagram;
pub mod epub;
pub mod escapes;
pub mod fallback;
pub mod font;
pub mod fontinstall;
pub mod highlight;
pub mod lang;
pub mod lint;
pub mod log;
pub mod math;
pub mod opts;
pub mod otf;
pub mod parser;
pub mod pdf;
pub mod preview;
pub mod process;
pub mod raster;

pub mod render;
pub mod styles;
pub mod suggest;
pub mod syntax;
pub mod alacritty_cli;
pub mod term_cli;
pub mod topdf;
pub mod typeset;
pub mod watch;
pub mod wezterm_cli;

pub fn establish_log_level(parsed_opts: &ParserResult) -> u8 {
    if parsed_opts.get_flag("verbose") {
        1
    } else if parsed_opts.get_flag("debug") {
        2
    } else if parsed_opts.get_flag("trace") {
        3
    } else {
        0
    }
}

fn read_all_from_stdin() -> String {
    let lines = io::stdin().lines();
    let mut result = String::new();
    for line in lines {
        result.push_str(line.unwrap_or_else(|e| die!("error reading stdin: {e}")).as_str());
        result.push('\n');
    }
    result
}

pub fn read_input(source_file: &str) -> String {
    let start = Instant::now();
    let input = if source_file.is_empty() {
        read_all_from_stdin()
    } else {
        std::fs::read_to_string(source_file)
            .unwrap_or_else(|e| die!("cannot read '{}': {e}", source_file))
    };
    m_dbg!("input read in:\t\t{:?}", start.elapsed());
    input
}

/// constructs what is considered by us to be a default chain:
///
/// `code_block -> numbering -> index -> anchors -> figures -> page_refs -> bibliography -> french -> canonicalize -> image_converter`
///
/// and returns it
pub fn create_default_chain(config: &Config, replace_numerals: bool) -> Chain<'_> {
    m_trc!("constructing chain...");
    let chain = chain::new(code_block::new(), numbering::new(config))
        .append(index::new())
        .append(anchors::new())
        .append(figures::new(config))
        .append(page_refs::new(false))
        .append(bibliography::new(config, replace_numerals))
        .append(french::new(config))
        .append(canonicalize::new(replace_numerals))
        .append(image_converter::new(config));
    m_trc!("done");
    m_dbg!("chain: {:?}", chain);
    chain
}

/// the chain for HTML: like the default chain, but without the image
/// converter, which turns paths into ones relative to the working
/// directory and SVG into PDF. A browser wants the path as
/// written, relative to the page next to the source.
pub fn create_html_chain(config: &Config, replace_numerals: bool) -> Chain<'static> {
    chain::new(code_block::new(), numbering::new(config))
        .append(index::new())
        .append(anchors::new())
        .append(figures::new(config))
        .append(page_refs::new(true))
        .append(bibliography::new(config, replace_numerals))
        .append(french::new(config))
        .append(canonicalize::new(replace_numerals))
}

const MATO_CONFIG_DIR_NAME: &str = "mato";

/// the file `name` that goes with a document: next to it, else the user's
/// own in `$XDG_CONFIG_HOME/mato` (`~/.config/mato`)
pub fn locate(source_file: &str, name: &str) -> Option<PathBuf> {
    let config_home = env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|x| !x.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var("HOME").ok().map(|h| Path::new(&h).join(".config")));
    let own = config_home.map(|c| c.join(MATO_CONFIG_DIR_NAME).join(name));
    let found = [Some(parent_dir(source_file).join(name)), own].into_iter().flatten().find(|p| p.is_file());
    m_dbg!("{name}: {found:?}");
    found
}

pub fn parent_dir(file_name: &str) -> &Path {
    Path::new(file_name).parent().unwrap_or(Path::new("."))
}

/// replaces file extension in `file_name` with `extension`
pub fn replace_file_extension(file_name: &str, extension: &str) -> PathBuf {
    let path_source_file = Path::new(&file_name);
    let mut path_target_file = path_source_file.to_path_buf();
    path_target_file.set_extension(extension);
    path_target_file
}

pub fn create_if_not_exists(file_name: &str) {
    let path_source_file = Path::new(file_name);
    if !path_source_file.is_file() {
        m_dbg!("creating {}", file_name);
        File::create(file_name)
            .unwrap_or_else(|e| die!("cannot create '{}': {e}", file_name));
    }
}

const EMPTY_PDF: &[u8] = include_bytes!("empty.pdf");

pub fn create_empty_if_not_exists(file_name: &str) {
    let path_source_file = Path::new(file_name);
    if !path_source_file.is_file() {
        m_dbg!("creating empty pdf {}", file_name);
        let mut pdf = File::create(file_name)
            .unwrap_or_else(|e| die!("cannot create '{}': {e}", file_name));
        pdf.write_all(EMPTY_PDF)
            .unwrap_or_else(|e| die!("cannot write '{}': {e}", file_name));
    }
}

/// executes the given `cmd` as a sub process, blocks and
/// returns its output as a string
fn spawn(cmd: Vec<&str>) {
    m_dbg!("exec: {:?}", cmd);
    Command::new("/usr/bin/env")
        .args(cmd)
        .status()
        .unwrap_or_else(|e| die!("failed to execute command: {e}"));
}

/// executes the given `cmd` as a sub process, blocks and
/// returns its output as a string
fn exec(cmd: Vec<&str>) -> String {
    m_dbg!("exec: {:?}", cmd);
    let out = Command::new("/usr/bin/env")
        .args(cmd)
        .output()
        .unwrap_or_else(|e| die!("failed to execute command: {e}"))
        .stdout;
    if out.is_empty() {
        return String::new();
    }
    let s = String::from_utf8(out)
        .unwrap_or_else(|e| die!("command output is not valid UTF-8: {e}"));
    s.strip_suffix('\n').unwrap_or(&s).to_string()
}

/// the text rendered as HTML or Markdown
pub fn transform<P: Process>(r: &mut Box<dyn Render + '_>, p: &mut P, config: &Config, input: &str) -> String {
    r.render(prepare(p, config, input))
}

/// the syntax tree of a text, gone through the chain; what is odd about
/// its markup is reported on stderr
pub fn prepare<P: Process>(p: &mut P, config: &Config, input: &str) -> Tree {
    let (tree, problems) = prepare_quietly(p, config, input);
    for problem in problems {
        eprintln!("{problem}");
    }
    tree
}

/// the same, with what is odd as lines, `file:line:column: warning: ...`
pub fn prepare_quietly<P: Process>(p: &mut P, config: &Config, input: &str) -> (Tree, Vec<String>) {
    m_trc!("parsing...");
    let Parsed { mut tree, mut diagnostics, included } = if config.includes {
        Parser::parse_file(input, &config.source_file)
    } else {
        let (tree, diagnostics) = Parser::parse_with_diagnostics(input);
        Parsed { tree, diagnostics, included: Vec::new() }
    };
    let texts = lint::Texts { text: input, included: &included };
    diagnostics.extend(lint::check_tree(&tree, texts));
    diagnostics.extend(lint::check_citations(&mut tree, texts, &config.source_file, || config.citations.in_notes()));
    if config.includes {
        diagnostics.extend(lint::check_pictures(&tree, texts, &config.source_file, config.page.is_some()));
    }
    if let Some(page) = &config.page {
        diagnostics.extend(lint::check_places(&tree, texts, || Some(page.0.clone())));
    }
    lint::sort(&mut diagnostics, &included);
    // the parser goes on after a problem; tell the author where it was
    let name = if config.source_file.is_empty() { "<stdin>" } else { &config.source_file };
    let problems = diagnostics.iter().map(|d| d.line_in(name)).collect();
    m_trc!("parsed: {:?}", tree);
    tree = p.process(tree);
    m_trc!("{:?}", config);
    if config.dump_dot_file {
        let path_target_file = replace_file_extension(&config.source_file, "dot");
        m_trc!("dumping processed tree to: {:?}", path_target_file);
        fs::write(&path_target_file, format!("{tree}"))
            .unwrap_or_else(|e| die!("cannot write '{}': {e}", path_target_file.display()));
    } else {
        m_trc!("processed:\n{:?}", tree);
    }
    (tree, problems)
}

/// A processor processes the AST in some way
pub trait Process: Debug {
    fn process(&mut self, exp: Tree) -> Tree;
}

/// A renderer renders an Exp into a String
pub trait Render {
    /// render the passed-in expression into a string
    fn render(&mut self, tree: Tree) -> String;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long run of markup makes a `Cat` chain as deep as it is long.
    /// Every stage walks such chains in a loop, so all of them get through
    /// on the 2 MB stack of a test thread (a hundred thousand links took
    /// some 50 MB when they recursed). Before 0.2.44 the programs needed a
    /// thread with 512 MB of stack for this.
    #[test]
    fn long_runs_on_a_small_stack() {
        use crate::render::{html, markdown};
        let mut config = Config::default();
        config.skip_preamble = true;
        let french = Config { lang: "fr".into(), quotes: lang::Lang::Fr, ..config.clone() };
        for run in ["{".repeat(100_000), format!("x {}", "*".repeat(100_000)), "_".repeat(100_000), "\n".repeat(100_000), "> ".repeat(50_000), "^(".repeat(50_000), "_x_ ".repeat(30_000), "@x ".repeat(30_000), "http://a.b ".repeat(30_000), "[@x; ".repeat(30_000), "@x [".repeat(30_000), format!("[{}@x]", "@x;".repeat(30_000)), "[@x] ".repeat(30_000)] {
            let _ = lint::lint(&run);
            let mut r: Box<dyn Render + '_> = Box::new(html::new(&config));
            transform(&mut r, &mut create_html_chain(&config, true), &config, &run);
            let mut r: Box<dyn Render + '_> = Box::new(html::new(&french));
            transform(&mut r, &mut create_html_chain(&french, true), &french, &run);
            let mut r: Box<dyn Render + '_> = Box::new(markdown::Renderer::new());
            transform(&mut r, &mut process::identity::Identity {}, &config, &run);
            // the typesetter needs the installed fonts
            if let Ok(mut t) = typeset::new(typeset::PageStyle::diary()) {
                let tree = prepare(&mut create_default_chain(&config, true), &config, &run);
                t.typeset(&tree);
                tree.dispose();
            }
        }
    }

    #[test]
    fn a_french_page() {
        let config = Config { lang: "fr".into(), quotes: lang::Lang::Fr, skip_preamble: true, ..Config::default() };
        let page = |text: &str| {
            let mut r: Box<dyn Render + '_> = Box::new(crate::render::html::new(&config));
            let html = transform(&mut r, &mut create_html_chain(&config, false), &config, text);
            let body = html[html.find("<article>").unwrap()..].replace('\u{a0}', "~").replace('\u{202f}', "'");
            body[..body.find("</article>").unwrap()].to_string()
        };
        for (text, want) in [
            ("\"Oui!\" *Non* ! **Quoi**?", "«~Oui'!~» <em>Non</em>'! <strong>Quoi</strong>'?"),
            ("Il dit: \"c'est *vrai*\".", "Il dit~: «~c'est <em>vrai</em>~»."),
            ("`a ? b : c;` et http://a.b/c?d", "<code>a ? b : c;</code> et <a href=\"http://a.b/c?d\">http://a.b/c?d</a>"),
            ("Mot[^1] !\n\n[^1]: Une note!", "Une note'!"),
            ("> [!TIP]\n> Oui!", "Astuce</p><p>Oui'!"),
            ("| a ! |\n|---|\n| b: |\n\n: Prix: tous/prix/", "Tableau~1~: Prix~: tous"),
        ] {
            assert!(page(text).contains(want), "{want}\n{}", page(text));
        }
    }

    use crate::opts;

    // --- establish_log_level ---

    fn parse_flags(flags: &[&str]) -> opts::ParserResult {
        let p = opts::Parser::new();
        let mut args = vec!["cmd".to_string()];
        args.extend(flags.iter().map(|s| s.to_string()));
        p.parse(args)
    }

    #[test]
    fn log_level_default_is_zero() {
        let r = parse_flags(&[]);
        assert_eq!(establish_log_level(&r), 0);
    }

    #[test]
    fn log_level_verbose_is_one() {
        let r = parse_flags(&["--verbose"]);
        assert_eq!(establish_log_level(&r), 1);
    }

    #[test]
    fn log_level_debug_is_two() {
        let r = parse_flags(&["--debug"]);
        assert_eq!(establish_log_level(&r), 2);
    }

    #[test]
    fn log_level_trace_is_three() {
        let r = parse_flags(&["--trace"]);
        assert_eq!(establish_log_level(&r), 3);
    }

    // --- replace_file_extension ---

    #[test]
    fn replace_extension_changes_suffix() {
        let result = replace_file_extension("doc.md", "pdf");
        assert_eq!(result, std::path::PathBuf::from("doc.pdf"));
    }

    #[test]
    fn replace_extension_on_path_with_dirs() {
        let result = replace_file_extension("/home/user/docs/file.md", "html");
        assert_eq!(
            result,
            std::path::PathBuf::from("/home/user/docs/file.html")
        );
    }

    // --- parent_dir ---

    #[test]
    fn parent_dir_returns_containing_directory() {
        assert_eq!(parent_dir("/home/user/file.md"), std::path::Path::new("/home/user"));
    }

}

/// Searches the directories in `PATH` for an executable named `name`.
/// Returns the full path if found, `None` otherwise.
pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}
