//! mato: one program for everything mato does.
//!
//! `mato doc.md` typesets the file into `doc.pdf`; the other work is a
//! subcommand (`mato fmt`, `mato lint`, `mato fonts install`, ...). The
//! subcommands are the single programs (`matofmt`, `matolint`, ...),
//! which stay installed for scripts that call them by name.
use std::process::ExitCode;
use std::time::Instant;

use mato::topdf::Job;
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

usage: mato <file.md> [-o out.pdf] [-w] [--style NAME|file.css]... [--lang en|de]
       mato <command> [arguments]

  <file.md>         writes <file>.pdf next to it (-o: another name)
  -w, --watch       sets the file again whenever it is saved
  --style STYLE     a built-in page style (mato styles lists them) or a style
                    sheet; again for one that changes the first. Without it:
                    style.css next to the file, else ~/.config/mato/style.css,
                    else A4 with mato's fonts
  --no-style        mato's defaults, whatever style.css there is
  --lang en|de      hyphenation and quotes (default: the style's, English)

commands:
  styles            lists the page styles; styles show NAME prints one as a
                    style.css to start from; styles samples [DIR] sets a
                    sample page in each (DIR/NAME.pdf); styles convert
                    preamble.mom makes a style sheet of an old preamble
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
    let mut input = None;
    let mut watch = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => job.pdf_out = it.next().cloned(),
            "--no-style" => job.no_style = true,
            "--style" | "-s" => match it.next() {
                Some(s) => job.styles.push(s.clone()),
                None => {
                    eprintln!("mato: --style wants a name ({}) or a file", mato::styles::names());
                    return ExitCode::from(2);
                }
            },
            "--lang" | "-l" => match it.next().map(String::as_str) {
                Some(l @ ("en" | "de")) => job.lang = Some(l.into()),
                l => {
                    eprintln!("mato: --lang wants en or de, not '{}'", l.unwrap_or(""));
                    return ExitCode::from(2);
                }
            },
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
    for st in &job.styles {
        if let Err(e) = mato::css::Sheet::named(st) {
            eprintln!("mato: {e}");
            return ExitCode::from(2);
        }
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
            println!("\nmato --style NAME doc.md; 'mato styles show NAME > style.css' to change one");
            ExitCode::SUCCESS
        }
        Some("show") => match args.get(1).and_then(|n| get(n)) {
            Some(s) => {
                print!("{}", s.css);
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
                let job = Job {
                    input: md.to_string_lossy().into_owned(),
                    pdf_out: Some(out.to_string_lossy().into_owned()),
                    styles: vec![s.name.into()],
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
        Some("convert") => {
            let Some(f) = args.get(1) else {
                eprintln!("mato: styles convert preamble.mom");
                return ExitCode::from(2);
            };
            let mom = match std::fs::read_to_string(f) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("mato: cannot read '{f}': {e}");
                    return ExitCode::FAILURE;
                }
            };
            let setup: mato::css::Setup = mato::render::grout::preamble::parse(&mom).into();
            for w in &setup.warnings {
                eprintln!("mato: {w}");
            }
            print!("{}", mato::css::write(&setup));
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("mato: styles [show NAME | samples [DIR] | convert preamble.mom], not '{other}'");
            ExitCode::from(2)
        }
    }
}

/// the text of `mato styles samples`
const SAMPLE: &str = include_str!("../../styles/sample.md");
