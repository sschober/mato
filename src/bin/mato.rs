//! mato: one program for everything mato does.
//!
//! `mato doc.md` typesets the file into `doc.pdf`; the other work is a
//! subcommand (`mato fmt`, `mato lint`, `mato fonts install`, ...). The
//! subcommands are the single programs (`matofmt`, `matolint`, ...),
//! which stay installed for scripts that call them by name.
use std::process::ExitCode;
use std::time::Instant;

use mato::topdf::{Job, NEUTRAL_PREAMBLE};
use mato::watch;

// the single programs, each with its `cli(argv)`
#[allow(dead_code)]
#[path = "matochk.rs"]
mod chk;
#[allow(dead_code)]
#[path = "matoedit.rs"]
mod edit;
#[allow(dead_code)]
#[path = "matofmt.rs"]
mod fmt;
#[allow(dead_code)]
#[path = "matofont.rs"]
mod font;
#[allow(dead_code)]
#[path = "matogro.rs"]
mod gro;
#[allow(dead_code)]
#[path = "matogropdf.rs"]
mod gropdf;
#[allow(dead_code)]
#[path = "matogrout.rs"]
mod grout;
#[allow(dead_code)]
#[path = "matohtml.rs"]
mod html;
#[allow(dead_code)]
#[path = "matolint.rs"]
mod lint;

const USAGE: &str = "\
mato - typesets Markdown into PDF

usage: mato <file.md> [-o out.pdf] [-w] [--style NAME] [--lang en|de] [--preamble file.mom | --no-preamble]
       mato <command> [arguments]

  <file.md>         writes <file>.pdf next to it (-o: another name)
  -w, --watch       sets the file again whenever it is saved
  --style NAME      a built-in page style (mato styles lists them); with
                    --preamble, that file's lines change the style
  --lang en|de      hyphenation and quotes (default en; a preamble.mom decides itself)
  --preamble FILE   page setup in mom syntax (default: preamble.mom next to the file,
                    else ~/.config/mato/preamble.mom, else A4 with mato's fonts)

commands:
  styles            lists the page styles; styles show NAME prints one as a
                    preamble.mom to start from; styles samples [DIR] sets
                    a sample page in each (DIR/NAME.pdf)
  check             is everything installed that mato needs?
  fonts install     installs the fonts and hyphenation patterns
  html <file.md>    HTML on stdout
  fmt <file.md>     the file in canonical form on stdout (--width N)
  lint [file...]    reports unclosed markup and other mistakes
  edit <file.md>    an editor beside a live preview (WezTerm or Alacritty)
  grout <file.md>   groff's intermediate output on stdout (mato's typesetter)
  groff <file.md>   groff source with the mom macros, for comparison with groff
  gropdf            the PDF writer as a filter: groff -Z ... | mato gropdf > out.pdf
  help, version

Each command takes -h.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(first) = args.first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    // the single program's argv: its name, then the rest
    let sub = |name: &str| -> Vec<String> {
        let mut v = vec![format!("mato {name}")];
        v.extend(args[1..].iter().cloned());
        v
    };
    let io = |r: std::io::Result<()>| match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mato: {e}");
            ExitCode::FAILURE
        }
    };
    match first.as_str() {
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        "-v" | "--version" | "version" => {
            println!("mato {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "check" => {
            chk::cli(sub("check"));
            ExitCode::SUCCESS
        }
        "fonts" | "font" => {
            font::cli(sub("fonts"));
            ExitCode::SUCCESS
        }
        "lint" => {
            lint::cli(sub("lint"));
            ExitCode::SUCCESS
        }
        "styles" | "style" => styles(&args[1..]),
        "html" => io(html::cli(sub("html"))),
        "fmt" => io(fmt::cli(sub("fmt"))),
        "edit" => io(edit::cli(sub("edit"))),
        "grout" => io(grout::cli(sub("grout"))),
        "groff" => io(gro::cli(sub("groff"))),
        "gropdf" => gropdf::cli(sub("gropdf")),
        "pdf" => pdf(&args[1..]),
        _ => pdf(&args),
    }
}

/// `mato <file.md>`: the PDF
fn pdf(args: &[String]) -> ExitCode {
    let mut job = Job { typo: mato::render::grout::typo_from_env(), ..Job::default() };
    let mut lang = "en".to_string();
    let mut style = None;
    let mut input = None;
    let mut watch = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => job.pdf_out = it.next().cloned(),
            "--preamble" => job.preamble_file = it.next().cloned(),
            "--no-preamble" => job.no_preamble = true,
            "--style" | "-s" => style = it.next().cloned(),
            "--lang" | "-l" => lang = it.next().cloned().unwrap_or_default(),
            "-w" | "--watch" => watch = true,
            "--debug-typo" => job.typo = Some(false),
            "--debug-typo=kern" => job.typo = Some(true),
            a if a.starts_with('-') && a.len() > 1 => {
                eprintln!("mato: unknown option '{a}'\n\n{USAGE}");
                return ExitCode::from(2);
            }
            _ if input.is_some() => {
                eprintln!("mato: one file at a time ('{a}')\n\n{USAGE}");
                return ExitCode::from(2);
            }
            _ => input = Some(a.clone()),
        }
    }
    let Some(input) = input else {
        eprintln!("mato: no markdown file given\n\n{USAGE}");
        return ExitCode::from(2);
    };
    if !std::path::Path::new(&input).is_file() {
        eprintln!("mato: '{input}' is neither a file nor a command (mato help)");
        return ExitCode::from(2);
    }
    let german = match lang.as_str() {
        "en" => false,
        "de" | "den" => true,
        other => {
            eprintln!("mato: --lang wants en or de, not '{other}'");
            return ExitCode::from(2);
        }
    };
    let lang_of = |p: &str| if german { mato::styles::german(p) } else { p.to_string() };
    job.default_preamble = Some(lang_of(NEUTRAL_PREAMBLE));
    if let Some(name) = style {
        let Some(st) = mato::styles::get(&name) else {
            eprintln!("mato: no style '{name}' (there are {})", mato::styles::names());
            return ExitCode::from(2);
        };
        // the style, then the lines of --preamble that change it
        let mut text = lang_of(st.preamble);
        if let Some(f) = job.preamble_file.take() {
            match std::fs::read_to_string(&f) {
                Ok(t) => text.push_str(&t),
                Err(e) => {
                    eprintln!("mato: cannot read preamble '{f}': {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        job.preamble_text = Some(text);
    }
    let out = job.pdf_out.clone().unwrap_or_else(|| pdf_name(&input));
    job.pdf_out = Some(out.clone());
    job.input = input;

    let run = |job: &Job| -> Result<(), String> {
        let start = Instant::now();
        let o = job.run()?;
        for w in &o.warnings {
            eprintln!("mato: {w}");
        }
        for t in &o.typography {
            eprintln!("typography: {t}");
        }
        eprintln!("mato: {out} in {} ms", start.elapsed().as_millis());
        Ok(())
    };
    if !watch {
        return match run(&job) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("mato: {e}");
                if e.contains("font") || e.contains("hyphen") {
                    eprintln!("mato: is everything installed? see 'mato check'");
                }
                ExitCode::FAILURE
            }
        };
    }
    let kqueue = watch::Kqueue::create();
    loop {
        if let Err(e) = run(&job) {
            eprintln!("mato: {e}");
        }
        if let Err(e) = kqueue.wait_for_write_on_file_name(&job.input) {
            eprintln!("mato: {e}");
            return ExitCode::FAILURE;
        }
    }
}

/// `doc.md` -> `doc.pdf` (next to it)
fn pdf_name(input: &str) -> String {
    let p = std::path::Path::new(input);
    p.with_extension("pdf").to_string_lossy().into_owned()
}

/// `mato styles`: the styles, one of them, or a sample page in each
fn styles(args: &[String]) -> ExitCode {
    use mato::styles::{get, names, STYLES};
    match args.first().map(String::as_str) {
        None => {
            for s in STYLES {
                println!("{:<10} {}", s.name, s.summary());
            }
            println!("\nmato --style NAME doc.md; 'mato styles show NAME > preamble.mom' to change one");
            ExitCode::SUCCESS
        }
        Some("show") => match args.get(1).and_then(|n| get(n)) {
            Some(s) => {
                print!("{}", s.preamble);
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("mato: styles show NAME, one of {}", names());
                ExitCode::from(2)
            }
        },
        Some("samples") => {
            let dir = std::path::PathBuf::from(args.get(1).map_or("mato-styles", String::as_str));
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!("mato: {}: {e}", dir.display());
                return ExitCode::FAILURE;
            }
            let md = dir.join("sample.md");
            if let Err(e) = std::fs::write(&md, SAMPLE) {
                eprintln!("mato: {}: {e}", md.display());
                return ExitCode::FAILURE;
            }
            let mut failed = false;
            for s in STYLES {
                let out = dir.join(format!("{}.pdf", s.name));
                let preamble = s.preamble.to_string();
                let job = Job {
                    input: md.to_string_lossy().into_owned(),
                    pdf_out: Some(out.to_string_lossy().into_owned()),
                    preamble_text: Some(preamble),
                    ..Job::default()
                };
                match job.run() {
                    Ok(_) => println!("{}", out.display()),
                    Err(e) => {
                        eprintln!("mato: {}: {e}", s.name);
                        failed = true;
                    }
                }
            }
            let _ = std::fs::remove_file(&md);
            if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
        }
        Some(other) => {
            eprintln!("mato: styles [show NAME | samples [DIR]], not '{other}'");
            ExitCode::from(2)
        }
    }
}

/// the text of `mato styles samples`
const SAMPLE: &str = include_str!("../../styles/sample.md");
