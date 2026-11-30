//! matogrout: typeset a mato markdown file directly to groff
//! intermediate output (grout), without troff/mom.
//!
//! usage: matogrout <file.md> [-o out.pdf] [-w] [--preamble file.mom | --no-preamble] [-v]
//!
//! without -o the grout goes to stdout; with -o it is piped through
//! gropdf_zig into the given PDF file. Fonts and hyphenation patterns
//! come from mato's data directory (see `mato::data`), for grout and
//! gropdf_zig alike (`-F`); groff is not involved.
//!
//! `-w` sets the file again after every write to it (needs `-o`): the
//! preview pane of `matoedit`.
//!
//! The page setup (paper, margins, fonts, sizes, colors) comes from the
//! same `preamble.mom` the groff back-end uses: next to the input file,
//! else ~/.config/mato/preamble.mom, else the diary's built-in setup.
use std::env;
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

use mato::config::Config;
use mato::render::grout;
use mato::{create_default_chain, die, transform, watch, Render};
use std::time::Instant;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut input = None;
    let mut pdf_out = None;
    let mut preamble_file = None;
    let mut no_preamble = false;
    let mut watch = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => pdf_out = it.next().cloned(),
            "--preamble" => preamble_file = it.next().cloned(),
            "--no-preamble" => no_preamble = true,
            "-w" | "--watch" => watch = true,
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
    if watch && pdf_out.is_none() {
        die!("--watch needs -o out.pdf");
    }
    let job = Job { input, pdf_out, preamble_file, no_preamble };

    if !watch {
        if let Err(e) = job.run() {
            die!("{e}");
        }
        return Ok(());
    }
    // watch mode (matoedit's preview pane): set the file again after every
    // write; an error is reported and the next write tried, never fatal
    let kqueue = watch::Kqueue::create();
    loop {
        let start = Instant::now();
        match job.run() {
            Ok(()) => eprintln!("matogrout: {} in {} ms", job.pdf_out.as_deref().unwrap_or("-"), start.elapsed().as_millis()),
            Err(e) => eprintln!("matogrout: {e}"),
        }
        kqueue.wait_for_write_on_file_name(&job.input)?;
    }
}

const USAGE: &str = "usage: matogrout <file.md> [-o out.pdf] [-w] [--preamble file.mom | --no-preamble] [-v]";

struct Job {
    input: String,
    pdf_out: Option<String>,
    preamble_file: Option<String>,
    no_preamble: bool,
}

impl Job {
    fn run(&self) -> Result<(), String> {
        let mut config = Config::default();
        config.source_file = self.input.clone();
        config.lang = "den".into();
        config.skip_preamble = self.no_preamble;
        let text_preamble = match &self.preamble_file {
            Some(f) => fs::read_to_string(f).map_err(|e| format!("cannot read preamble '{f}': {e}"))?,
            None => mato::locate_and_load_preamble(&config, "preamble.mom", ""),
        };
        let style = if text_preamble.trim().is_empty() {
            grout::PageStyle::diary()
        } else {
            let setup = grout::preamble::parse(&text_preamble);
            for w in &setup.warnings {
                eprintln!("matogrout: {w}");
            }
            if let Some(l) = setup.lang {
                config.lang = l;
            }
            setup.style
        };
        let mut chain = create_default_chain(&config, true);
        let renderer = grout::new(style)?;
        let mut render: Box<dyn Render + '_> = Box::new(renderer);
        let text = fs::read_to_string(&self.input).map_err(|e| format!("cannot read '{}': {e}", self.input))?;
        let out = transform(&mut render, &mut chain, &config, &text);

        let Some(pdf) = &self.pdf_out else {
            return std::io::stdout().write_all(out.as_bytes()).map_err(|e| e.to_string());
        };
        let Some(post) = mato::find_in_path("gropdf_zig") else {
            return Err("gropdf_zig not found in PATH: matogrout needs it to write a PDF (or leave out -o for the grout)".into());
        };
        let mut child = Command::new(&post)
            .args(mato::data::font_args())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot run {}: {e}", post.display()))?;
        child.stdin.take().unwrap().write_all(out.as_bytes()).map_err(|e| e.to_string())?;
        let res = child.wait_with_output().map_err(|e| e.to_string())?;
        if !res.status.success() {
            return Err(format!("{} failed", post.display()));
        }
        // write next to the target and rename, so a viewer watching the
        // PDF never reads half a file
        let tmp = format!("{pdf}.matogrout-tmp");
        fs::write(&tmp, res.stdout).map_err(|e| format!("cannot write '{tmp}': {e}"))?;
        fs::rename(&tmp, pdf).map_err(|e| format!("cannot write '{pdf}': {e}"))
    }
}
