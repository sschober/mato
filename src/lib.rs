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
use std::process::{Command, Stdio};
use std::time::Instant;
use syntax::Tree;

use crate::process::{canonicalize, chain, code_block, image_converter};

pub mod config;
pub mod data;
pub mod diagram;
pub mod lint;
pub mod log;
pub mod opts;
pub mod parser;
pub mod process;

pub mod render;
pub mod syntax;
pub mod alacritty_cli;
pub mod term_cli;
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

/// renders `input` to PDF using `groff` and its `mom` package. returns
/// the PDF source as a result.
///
/// forks out a new process and sets command-line arguments accordingly.
/// `stdout` and `stderr` are piped and if an error occurs, it is written to `stderr` of the
/// parent process.
///
/// When `custom_gropdf` is `Some(path)`, a two-stage pipeline is used:
/// `groff -Z` produces intermediate ditroff output which is then piped into the
/// provided postprocessor binary instead of the standard `gropdf` perl implementation.
pub fn grotopdf(config: &Config, input: &str, custom_gropdf: Option<&Path>) -> (Vec<u8>, Vec<std::time::Duration>) {
    // calling `groff` directly instead of `mompdf` has a performance
    // adavantage, but will handle forwar references not correctly.
    // see https://www.schaffter.ca/mom/pdf/mom-pdf.pdf and there
    // section 6.1
    // I switched to `groff` as `pdfmom` would always call `groff`
    // three times, even when it is not necessary, because the document
    // being processed does not contain any references.
    if let Some(gropdf_path) = custom_gropdf {
        // Stage 1: run groff with -Z to produce intermediate ditroff output
        // without invoking the postprocessor.
        let start = Instant::now();
        let mut troff_child = Command::new("/usr/bin/env")
            .arg("groff")
            .arg("-Z")
            .arg("-Tpdf")
            .args(crate::data::groff_args())
            .arg("-mom")
            .arg(format!("-m{}", config.lang))
            .args(["-K", "UTF-8"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| die!("failed to spawn groff -Z: {e}"));

        {
            let mut stdin = troff_child
                .stdin
                .take()
                .unwrap_or_else(|| die!("failed to open stdin for groff -Z"));
            stdin
                .write_all(input.as_bytes())
                .unwrap_or_else(|e| die!("failed to write to groff -Z stdin: {e}"));
        }

        let troff_output = troff_child
            .wait_with_output()
            .unwrap_or_else(|e| die!("failed to read groff -Z output: {e}"));
        if !troff_output.stderr.is_empty() {
            let _ = io::stderr().write(&troff_output.stderr);
        }
        let groff_z_time = start.elapsed();
        if crate::log::get_log_level() >= 1 { eprintln!("groff -Z:\t\t{:?}", groff_z_time); }

        // Stage 2: pipe the ditroff output into the custom gropdf binary.
        let start = Instant::now();
        let mut gropdf_cmd = Command::new(gropdf_path);
        gropdf_cmd.args(crate::data::font_args());
        if config.gropdf_zig_debug {
            gropdf_cmd.arg("-d");
        }
        let mut gropdf_child = gropdf_cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| die!("failed to spawn gropdf_zig: {e}"));

        {
            let mut stdin = gropdf_child
                .stdin
                .take()
                .unwrap_or_else(|| die!("failed to open stdin for gropdf_zig"));
            stdin
                .write_all(&troff_output.stdout)
                .unwrap_or_else(|e| die!("failed to write to gropdf_zig stdin: {e}"));
        }

        let output = gropdf_child
            .wait_with_output()
            .unwrap_or_else(|e| die!("failed to read gropdf_zig output: {e}"));
        if !output.stderr.is_empty() {
            let _ = io::stderr().write(&output.stderr);
        }
        let gropdf_time = start.elapsed();
        if crate::log::get_log_level() >= 1 { eprintln!("gropdf_zig:\t\t{:?}", gropdf_time); }
        (output.stdout, vec![groff_z_time, gropdf_time])
    } else {
        let start = Instant::now();
        let mut child = Command::new("/usr/bin/env")
            .arg("groff")
            .arg("-Tpdf")
            .args(crate::data::groff_args())
            .arg("-mom")
            .arg(format!("-m{}", config.lang))
            .args(["-K", "UTF-8"]) // process with preconv to support utf-8
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| die!("failed to spawn groff: {e}"));

        {
            // this lexical block is only here to let stdin run out of scope to be closed...
            let mut stdin = child.stdin.take()
                .unwrap_or_else(|| die!("failed to open stdin for groff"));
            stdin
                .write_all(input.as_bytes())
                .unwrap_or_else(|e| die!("failed to write to groff stdin: {e}"));
        }
        // ... otherwise this call would not terminate
        let output = child.wait_with_output()
            .unwrap_or_else(|e| die!("failed to read groff output: {e}"));
        if !output.stderr.is_empty() {
            let _ = io::stderr().write(&output.stderr);
        }
        let groff_time = start.elapsed();
        if crate::log::get_log_level() >= 1 { eprintln!("groff:\t\t\t{:?}", groff_time); }
        (output.stdout, vec![groff_time])
    }
}
