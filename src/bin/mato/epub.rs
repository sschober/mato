//! `mato epub`: a document as an e-book
use std::process::ExitCode;

use mato::lang::Lang;
use mato::topdf::Job;

const USAGE: &str = "usage: mato epub <file.md> [-o out.epub] [--style file.css]... [--lang en|de|fr]
  writes the document as an e-book, <file>.epub next to it (-o: another name);
  every # heading begins a chapter; title, author and cover (a picture) come
  from the block at the start; --style adds a style sheet to the book's own";

pub fn cli(args: &[String]) -> ExitCode {
    let mut job = Job::default();
    let mut out = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-o" => match it.next() {
                Some(o) => out = Some(o.clone()),
                None => return usage("-o wants a name"),
            },
            "--style" | "-s" => match it.next() {
                Some(s) => job.styles.push(s.clone()),
                None => return usage("--style wants a file"),
            },
            "--lang" | "-l" => match it.next().map(String::as_str) {
                Some(l) if Lang::of(l).is_some() => job.lang = Some(l.into()),
                _ => return usage("--lang wants en, de or fr"),
            },
            a if a.starts_with('-') => return usage(&format!("unknown option '{a}'")),
            _ if !job.input.is_empty() => return usage("one file at a time"),
            _ => job.input.clone_from(a),
        }
    }
    if job.input.is_empty() {
        return usage("no markdown file given");
    }
    let out = out.unwrap_or_else(|| std::path::Path::new(&job.input).with_extension("epub").to_string_lossy().into_owned());
    match job.epub().and_then(|b| std::fs::write(&out, &b.bytes).map(|()| b.warnings).map_err(|e| format!("cannot write '{out}': {e}"))) {
        Ok(warnings) => {
            for w in warnings {
                eprintln!("mato: {w}");
            }
            eprintln!("mato: {out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("mato: {e}");
            ExitCode::FAILURE
        }
    }
}

fn usage(e: &str) -> ExitCode {
    eprintln!("mato: {e}\n\n{USAGE}");
    ExitCode::from(2)
}
