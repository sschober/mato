//! groff's intermediate output to PDF, as a filter:
//! `groff -Z … | matogropdf > out.pdf`. The arguments are gropdf_zig's.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use mato::gropdf::{grout_to_pdf, Log, Options};

const HELP: &str = "matogropdf: groff PDF output device

Usage:
  groff -Z ... | matogropdf [options] > out.pdf

Options:
  -F dir          Search dir/devpdf for fonts first (repeatable)
  -d              Enable debug output (written to stderr)
  -w              Enable warning output (written to stderr)
  -v, --version   Print version and exit
  -h, --help      Show this help message and exit
";

fn main() -> ExitCode {
    cli(std::env::args().collect())
}

/// the program with its arguments (`argv[0]` is the program name);
/// `mato` calls it for its subcommand
pub fn cli(argv: Vec<String>) -> ExitCode {
    let mut opts = Options { font_dirs: Vec::new(), log: Log::default() };
    let mut args = argv.into_iter().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-F" => {
                let Some(dir) = args.next() else {
                    eprintln!("error: -F needs a directory");
                    return ExitCode::from(1);
                };
                opts.font_dirs.push(PathBuf::from(dir));
            }
            "-d" => {
                eprintln!("enabling debugging output");
                opts.log.debug = true;
            }
            "-w" => opts.log.warn = true,
            "-v" | "--version" => {
                eprintln!("matogropdf {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" => {
                eprint!("{HELP}");
                return ExitCode::SUCCESS;
            }
            a if a.starts_with("-F") => opts.font_dirs.push(PathBuf::from(&a[2..])),
            a => eprintln!("warning: unknown argument: {a}"),
        }
    }
    let mut input = Vec::new();
    if let Err(e) = std::io::stdin().lock().read_to_end(&mut input) {
        eprintln!("error: {e}");
        return ExitCode::from(1);
    }
    match grout_to_pdf(&input, &opts) {
        Ok(pdf) => {
            if let Err(e) = std::io::stdout().lock().write_all(&pdf) {
                eprintln!("error: {e}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}
