//! matogrout: typeset a mato markdown file directly to groff
//! intermediate output (grout), without troff/mom.
//!
//! usage: matogrout <file.md> [-o out.pdf] [-w] [--preamble file.mom | --no-preamble] [--debug-typo[=kern]] [-v]
//!
//! without -o the grout goes to stdout; with -o it becomes the given PDF
//! file (`mato::gropdf`, in-process). Fonts and hyphenation patterns
//! come from mato's data directory (see `mato::data`); groff is not
//! involved. The work itself is `mato::topdf`, which programs can link
//! instead of running this one.
//!
//! `-w` sets the file again after every write to it (needs `-o`): the
//! preview pane of `matoedit`.
//!
//! The page setup (paper, margins, fonts, sizes, colors) comes from the
//! same `preamble.mom` the groff back-end uses: next to the input file,
//! else ~/.config/mato/preamble.mom, else the diary's built-in setup.
use std::io::Write;
use std::time::Instant;

use mato::render::grout;
use mato::topdf::Job;
use mato::{die, watch};

fn main() -> std::io::Result<()> {
    cli(std::env::args().collect())
}

/// the program with its arguments (`argv[0]` is the program name);
/// `mato` calls it for its subcommand
pub fn cli(argv: Vec<String>) -> std::io::Result<()> {
    let args: Vec<String> = argv.into_iter().skip(1).collect();
    let mut job = Job { typo: grout::typo_from_env(), ..Job::default() };
    let mut input = None;
    let mut watch = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => job.pdf_out = it.next().cloned(),
            "--preamble" => job.preamble_file = it.next().cloned(),
            "--no-preamble" => job.no_preamble = true,
            "-w" | "--watch" => watch = true,
            // the typography debug view (see `grout::TypoDebug`)
            "--debug-typo" => job.typo = Some(false),
            "--debug-typo=kern" => job.typo = Some(true),
            "-v" | "--version" => {
                println!("matogrout - {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => input = Some(a.clone()),
        }
    }
    let Some(input) = input else { die!("no markdown input file provided!") };
    job.input = input;
    if watch && job.pdf_out.is_none() {
        die!("--watch needs -o out.pdf");
    }

    if !watch {
        if let Err(e) = run(&job) {
            die!("{e}");
        }
        return Ok(());
    }
    // watch mode (matoedit's preview pane): set the file again after every
    // write; an error is reported and the next write tried, never fatal
    let kqueue = watch::Kqueue::create();
    loop {
        let start = Instant::now();
        match run(&job) {
            Ok(()) => eprintln!("matogrout: {} in {} ms", job.pdf_out.as_deref().unwrap_or("-"), start.elapsed().as_millis()),
            Err(e) => eprintln!("matogrout: {e}"),
        }
        kqueue.wait_for_write_on_file_name(&job.input)?;
    }
}

const USAGE: &str = "usage: matogrout <file.md> [-o out.pdf] [-w] [--preamble file.mom | --no-preamble] [--debug-typo[=kern]] [-v]";

/// the job, with its messages on stderr and the grout (without -o) on stdout
fn run(job: &Job) -> Result<(), String> {
    let out = job.run()?;
    for w in &out.warnings {
        eprintln!("matogrout: {w}");
    }
    for t in &out.typography {
        eprintln!("typography: {t}");
    }
    if let Some(g) = out.grout {
        std::io::stdout().write_all(g.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(())
}
