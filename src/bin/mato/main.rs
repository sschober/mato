//! mato: one program for everything mato does.
//!
//! `mato doc.md` typesets the file into `doc.pdf`; the other work is a
//! subcommand (`mato fmt`, `mato lint`, `mato fonts install`, ...).
use std::process::ExitCode;
use std::time::Instant;

use mato::lang::Lang;
use mato::topdf::Job;
use mato::watch;

mod check;
mod completions;
mod edit;
mod epub;
mod fmt;
mod fonts;
mod html;
mod json;
mod lint;
mod lsp;
mod man;
mod new;
mod serve;

const USAGE: &str = "\
mato - typesets Markdown into PDF

usage: mato <file.md> [-o out.pdf] [-w] [--style NAME|file.css]... [--lang LANG] [--image-dpi N]
       mato <command> [arguments]

  <file.md>         writes <file>.pdf next to it (-o: another name)
  -w, --watch       sets the file again whenever it or a file it uses is saved
  --style STYLE     a built-in page style (mato styles lists them) or a style
                    sheet; again for one that changes the first. Without it:
                    style.css next to the file, else ~/.config/mato/style.css,
                    else A4 with mato's fonts
  --no-style        mato's defaults, whatever style.css there is
  --image-dpi 300   photos with no more pixels than that: smaller PDFs
  --lang LANG       en, de, fr, es, it or nl: hyphenation and quotes (default:
                    the document's, the style's, that of its words)

commands:
  new <file.md>     a document to begin with: --style letter, slides, book, ...
  styles            lists the page styles; styles show NAME prints one as a
                    style.css to start from; styles samples [DIR] sets a
                    sample page in each (DIR/NAME.pdf); styles convert
                    preamble.mom makes a style sheet of an old preamble
  fonts             lists the fonts for a style.css; fonts install installs
                    them and the hyphenation patterns
  check             is everything installed that mato needs, and in order?
  html <file.md>    the document as a web page on stdout (-o file, -w)
  epub <file.md>    the document as an e-book, <file>.epub (-o: another name)
  fmt <file.md>     the file in canonical form on stdout (--width N)
  lint [file...]    reports unclosed markup and other mistakes
  serve <file.md>   the pages in a browser, again after every save; --lan for
                    a phone or tablet in the same network
  lsp               a language server: warnings and suggestions in an editor
  edit <file.md>    an editor beside a live preview (WezTerm or Alacritty)
  man <file.md>     the file as a man page on stdout (-o file); man install
                    installs mato's own
  completions SHELL what fish, bash or zsh needs to complete all this
  help, version

Each command takes -h.";

const FMT_USAGE: &str = "\
usage: mato fmt [--width N] [file.md]
  the document in canonical form on stdout: paragraphs filled to N columns
  (default 42), one way of writing each mark; without a file it reads stdin";

const STYLES_USAGE: &str = "\
usage: mato styles [list]           the page styles
       mato styles show NAME        one as a style.css, to start from
       mato styles samples [DIR]    a sample page in each, DIR/NAME.pdf
       mato styles convert FILE     an old preamble.mom as a style sheet";

const EDIT_USAGE: &str = "\
usage: mato edit <file.md>
  opens $EDITOR with the PDF beside it, set again after every save; for
  WezTerm (with termpdf.py) and Alacritty. The file is made if it is not there";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(first) = args.first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    // a subcommand's argv: its name, then the rest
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
            check::cli(sub("check"));
            ExitCode::SUCCESS
        }
        "fonts" | "font" => {
            fonts::cli(sub("fonts"));
            ExitCode::SUCCESS
        }
        "lsp" => lsp::cli(&args[1..]),
        "lint" => {
            lint::cli(sub("lint"));
            ExitCode::SUCCESS
        }
        "styles" | "style" => styles(&args[1..]),
        "new" => new::cli(&args[1..]),
        "completions" => completions::cli(&args[1..]),
        "serve" => serve::cli(&args[1..]),
        "html" => html::cli(&args[1..]),
        "epub" => epub::cli(&args[1..]),
        "man" => man::cli(&args[1..]),
        "fmt" | "edit" if args[1..].iter().any(|a| a == "-h" || a == "--help") => {
            println!("{}", if first == "fmt" { FMT_USAGE } else { EDIT_USAGE });
            ExitCode::SUCCESS
        }
        "fmt" => io(fmt::cli(sub("fmt"))),
        "edit" => io(edit::cli(sub("edit"))),
        "pdf" => pdf(&args[1..]),
        _ => pdf(&args),
    }
}

/// a command line that is wrong: what is, and where to read more
fn bad(command: &str, message: &str) -> ExitCode {
    let (space, command) = if command.is_empty() { ("", "") } else { (" ", command) };
    eprintln!("mato: {message}; see 'mato{space}{command} -h'");
    ExitCode::from(2)
}

/// ... an option that is none of those in `usage`
fn unknown_option(command: &str, option: &str, usage: &str) -> ExitCode {
    let known = usage.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).filter(|w| w.starts_with("--") && w.len() > 2);
    bad(command, &format!("unknown option '{option}'{}", mato::suggest::hint(option, known)))
}

/// ... a word that is no command, or a file that is not there
fn no_such(input: &str) -> ExitCode {
    let path = std::path::Path::new(input);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if path.extension().is_none() && !input.contains('/') {
        let hint = mato::suggest::hint(input, completions::COMMANDS.iter().map(|c| c.0));
        if !hint.is_empty() {
            return bad("", &format!("no command '{input}'{hint}"));
        }
    }
    let near: Vec<String> = std::fs::read_dir(mato::parent_dir(input).join("."))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|f| f.ends_with(".md") || f.ends_with(".markdown"))
        .collect();
    let hint = if near.iter().any(|f| *f == format!("{name}.md")) { format!(" (is '{name}.md' meant?)") } else { mato::suggest::hint(&name, near.iter().map(String::as_str)) };
    bad("", &format!("'{input}' is neither a file nor a command{hint}"))
}

/// `mato <file.md>`: the PDF
fn pdf(args: &[String]) -> ExitCode {
    let mut job = Job { typo: mato::typeset::typo_from_env(), ..Job::default() };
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
                Some(l) if Lang::of(l).is_some() => job.lang = Some(l.into()),
                l => {
                    eprintln!("mato: --lang wants {}, not '{}'", mato::lang::NAMES, l.unwrap_or(""));
                    return ExitCode::from(2);
                }
            },
            "--image-dpi" => match it.next().map(|n| (n, mato::css::image_dpi(n))) {
                Some((_, Some(dpi))) => job.image_dpi = Some(dpi),
                n => {
                    eprintln!("mato: --image-dpi wants a number from 36 to 2400 or none, not '{}'", n.map_or("", |n| n.0));
                    return ExitCode::from(2);
                }
            },
            "-w" | "--watch" => watch = true,
            "--debug-typo" => job.typo = Some(false),
            "--debug-typo=kern" => job.typo = Some(true),
            a if a.starts_with('-') && a.len() > 1 => {
                return unknown_option("", a, USAGE);
            }
            _ if input.is_some() => return bad("", &format!("one file at a time ('{a}')")),
            _ => input = Some(a.clone()),
        }
    }
    let Some(input) = input else {
        return bad("", "no markdown file given");
    };
    if !std::path::Path::new(&input).is_file() {
        return no_such(&input);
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
    job.last = !watch;

    let run = |job: &Job| -> Result<(), String> {
        let start = Instant::now();
        let o = job.run()?;
        for p in &o.problems {
            eprintln!("{p}");
        }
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
        if let Err(e) = kqueue.wait_for_write_on_files(&job.sources()) {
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
    use mato::styles::{get, listed, unknown};
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => {
            println!("{STYLES_USAGE}");
            ExitCode::SUCCESS
        }
        None | Some("list") => {
            for s in listed() {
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
                match args.get(1) {
                    Some(n) => eprintln!("mato: {}", unknown(n)),
                    None => eprintln!("mato: styles show NAME, one of {}", mato::styles::names()),
                }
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
            for s in listed() {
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
            let setup: mato::css::Setup = mato::typeset::preamble::parse(&mom).into();
            for w in &setup.warnings {
                eprintln!("mato: {w}");
            }
            print!("{}", mato::css::write(&setup));
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("mato: styles [list | show NAME | samples [DIR] | convert preamble.mom], not '{other}'");
            ExitCode::from(2)
        }
    }
}

/// the text of `mato styles samples`
const SAMPLE: &str = include_str!("../../../styles/sample.md");
