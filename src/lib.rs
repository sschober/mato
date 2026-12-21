//! markdown transformer toolkit

use config::Config;
use core::fmt::Debug;
use opts::ParserResult;
use parser::Parser;
use process::chain::Chain;
use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use syntax::Tree;

use crate::process::{canonicalize, chain, code_block, image_converter};

pub mod afm;
pub mod bincache;
pub mod config;
pub mod data;
pub mod diagram;
pub mod fontinstall;
pub mod gropdf;
pub mod lint;
pub mod log;
pub mod opts;
pub mod otf;
pub mod parser;
pub mod process;

pub mod render;
pub mod styles;
pub mod syntax;
pub mod type1;
pub mod alacritty_cli;
pub mod term_cli;
pub mod topdf;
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
/// `canonicalize -> image_converter -> code_block_converter`
///
/// and returns it
pub fn create_default_chain(config: &Config, replace_numerals: bool) -> Chain<'_> {
    m_trc!("constructing chain...");
    // diagrams first: canonicalize escapes the text of code blocks for groff
    let chain = chain::new(code_block::new(), canonicalize::new(replace_numerals))
        .append(image_converter::new(config));
    m_trc!("done");
    m_dbg!("chain: {:?}", chain);
    chain
}

/// the chain for HTML: like the default chain, but without the image
/// converter, which turns paths into ones relative to the working
/// directory and SVG into PDF for groff. A browser wants the path as
/// written, relative to the page next to the source.
pub fn create_html_chain(replace_numerals: bool) -> Chain<'static> {
    chain::new(code_block::new(), canonicalize::new(replace_numerals))
}

const MATO_CONFIG_DIR_NAME: &str = "mato";

/// locates and reads a preamble file.
///
/// algorithm for locating:
///
/// 1. a *sibbling* file, located side-by-side the input file is searched, named `name`
/// 2. if not found, a user-wide configuration under $XDG_CONFIG_HOME/mato/`name` is searched
/// 3. if not found, the `default_preamble` string is returned
pub fn locate_and_load_preamble(config: &Config, name: &str, default_preamble: &str) -> String {
    if config.skip_preamble {
        return "".to_string();
    }
    let sibbling_preamble = crate::parent_dir(&config.source_file).join(name);
    if sibbling_preamble.as_path().is_file() {
        m_dbg!("found sibbling preamble: {}", sibbling_preamble.display());
        fs::read_to_string(&sibbling_preamble)
            .unwrap_or_else(|e| die!("cannot read preamble '{}': {e}", sibbling_preamble.display()))
    } else {
        // no sibbling preamble
        // 1. try XDG_CONFIG_HOME
        let config_home = match env::var("XDG_CONFIG_HOME") {
            Ok(xdg_config_home) => {
                m_dbg!("XDG_CONFIG_HOME = {}", xdg_config_home);
                xdg_config_home
            }
            Err(_) => {
                m_dbg!("XDG_CONFIG_HOME not set");
                // 2. try $HOME/.config
                match env::var("HOME") {
                    Ok(home_path) => format!("{home_path}/.config"),
                    Err(_) => "".to_string(),
                }
            }
        };
        if !config_home.is_empty() {
            // construct mato config path
            let mato_config_path = Path::new(&config_home).join(MATO_CONFIG_DIR_NAME);
            if mato_config_path.exists() {
                m_dbg!("found mato config path {:?}: ", mato_config_path);
                let user_peamble_path = mato_config_path.join(name);
                if user_peamble_path.exists() {
                    m_dbg!("found user preamble: {:?}", user_peamble_path);
                    return fs::read_to_string(&user_peamble_path)
                        .unwrap_or_else(|e| die!("cannot read preamble '{}': {e}", user_peamble_path.display()));
                }
            } else {
                m_dbg!("mato config path not found: {:?}", mato_config_path);
            }
        }
        m_dbg!("preamble:\t\tbuilt-in");
        default_preamble.to_owned()
    }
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

/// top-level helper method to transform a given input string into a target language specified by the passed in renderer
pub fn transform<P: Process>(
    r: &mut Box<dyn Render + '_>,
    p: &mut P,
    config: &Config,
    input: &str,
) -> String {
    m_trc!("parsing...");
    let (mut tree, mut diagnostics) = Parser::parse_with_diagnostics(input);
    diagnostics.extend(lint::check_tree(&tree, input));
    diagnostics.sort_by_key(|d| (d.line, d.col));
    // the parser goes on after a problem; tell the author where it was
    let name = if config.source_file.is_empty() { "<stdin>" } else { &config.source_file };
    for d in &diagnostics {
        eprintln!("{name}:{}:{}: warning: {}", d.line, d.col, d.message);
    }
    m_trc!("parsed: {:?}", tree);
    tree = process(p, tree);
    m_trc!("{:?}", config);
    if config.dump_dot_file {
        let path_target_file = replace_file_extension(&config.source_file, "dot");
        m_trc!("dumping processed tree to: {:?}", path_target_file);
        fs::write(&path_target_file, format!("{tree}"))
            .unwrap_or_else(|e| die!("cannot write '{}': {e}", path_target_file.display()));
    } else {
        m_trc!("processed:\n{:?}", tree);
    }
    render(r, tree, p)
}

/// A processor processes the AST in some way
pub trait Process: Debug {
    fn process(&mut self, exp: Tree) -> Tree;
}

/// helper function for static dispatch
///
/// calls the passed in processor on the given exp
fn process<P: Process>(p: &mut P, exp: Tree) -> Tree {
    p.process(exp)
}

/// A renderer renders an Exp into a String
pub trait Render {
    /// render the passed-in expression into a string
    fn render(&mut self, tree: Tree) -> String;
}

/// helper function for static dispatch
///
/// calls the passed in renderer on the result created by the parser
fn render<P: Process>(r: &mut Box<dyn Render + '_>, exp: Tree, _p: &mut P) -> String {
    r.render(exp)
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
        use crate::render::{groff::mom, grout, html, markdown};
        let mut config = Config::default();
        config.skip_preamble = true;
        for run in ["{".repeat(100_000), "\n".repeat(100_000), "> ".repeat(50_000), "^(".repeat(50_000), "_x_ ".repeat(30_000)] {
            let _ = lint::lint(&run);
            let mut r: Box<dyn Render + '_> = Box::new(mom::new(&config));
            transform(&mut r, &mut create_default_chain(&config, true), &config, &run);
            let mut r: Box<dyn Render + '_> = Box::new(html::new(&config));
            transform(&mut r, &mut create_html_chain(true), &config, &run);
            let mut r: Box<dyn Render + '_> = Box::new(markdown::Renderer::new());
            transform(&mut r, &mut process::identity::Identity {}, &config, &run);
            // grout needs the installed fonts
            if let Ok(g) = grout::new(grout::PageStyle::diary()) {
                let mut r: Box<dyn Render + '_> = Box::new(g);
                transform(&mut r, &mut create_default_chain(&config, true), &config, &run);
            }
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
        let result = replace_file_extension("/home/user/docs/file.md", "groff");
        assert_eq!(
            result,
            std::path::PathBuf::from("/home/user/docs/file.groff")
        );
    }

    // --- parent_dir ---

    #[test]
    fn parent_dir_returns_containing_directory() {
        assert_eq!(parent_dir("/home/user/file.md"), std::path::Path::new("/home/user"));
    }

    // --- locate_and_load_preamble ---

    #[test]
    fn skip_preamble_returns_empty_string() {
        let mut config = Config::default();
        config.source_file = "/some/file.md".to_string();
        config.skip_preamble = true;
        let result = locate_and_load_preamble(&config, "preamble.mom", "DEFAULT");
        assert_eq!(result, "");
    }

    #[test]
    fn falls_back_to_default_preamble_when_no_file_found() {
        let mut config = Config::default();
        // Point to a directory that definitely has no preamble.mom
        config.source_file = "/nonexistent/path/file.md".to_string();
        config.skip_preamble = false;
        // Point XDG_CONFIG_HOME to a nonexistent path so neither it nor the
        // $HOME/.config fallback can accidentally pick up a real preamble.
        std::env::set_var("XDG_CONFIG_HOME", "/nonexistent/xdg_config_home");
        let result = locate_and_load_preamble(&config, "preamble.mom", "MY_DEFAULT");
        assert_eq!(result, "MY_DEFAULT");
    }

    #[test]
    fn loads_sibling_preamble_when_present() {
        let dir = std::env::temp_dir().join("mato_test_preamble");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("doc.md");
        let preamble = dir.join("preamble.mom");
        std::fs::write(&source, "# Hello").unwrap();
        std::fs::write(&preamble, "SIBLING_PREAMBLE").unwrap();

        let mut config = Config::default();
        config.source_file = source.to_str().unwrap().to_string();
        config.skip_preamble = false;

        let result = locate_and_load_preamble(&config, "preamble.mom", "DEFAULT");
        // Clean up
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(result, "SIBLING_PREAMBLE");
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
