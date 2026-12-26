//! `mato html`: a document as a web page
use std::fs;
use std::process::ExitCode;

use mato::topdf::Job;
use mato::watch;

const USAGE: &str = "usage: mato html <file.md> [-o out.html] [-w] [--style NAME|file.css]... [--lang en|de|fr] [--justif]
  the page goes to stdout, or into the file -o names; -w writes it again
  whenever the document, its style sheet or its sources are saved (needs -o);
  --justif lets the page load a script from cdn.jsdelivr.net that breaks the
  lines of whole paragraphs, as the PDF has them";

pub fn cli(args: &[String]) -> ExitCode {
    let mut job = Job::default();
    let (mut out, mut watch) = (None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-o" => out = it.next().cloned(),
            "-w" | "--watch" => watch = true,
            "--no-style" => job.no_style = true,
            "--justif" => job.justif = true,
            "--style" | "-s" => job.styles.extend(it.next().cloned()),
            "--lang" | "-l" => job.lang = it.next().cloned(),
            a if a.starts_with('-') => return usage(&format!("unknown option '{a}'")),
            _ if !job.input.is_empty() => return usage("one file at a time"),
            _ => job.input.clone_from(a),
        }
    }
    if job.input.is_empty() {
        return usage("no markdown file given");
    }
    if watch && out.is_none() {
        return usage("-w needs -o out.html");
    }
    let run = || -> Result<(), String> {
        let page = job.html()?;
        match &out {
            Some(o) => fs::write(o, page).map_err(|e| format!("cannot write '{o}': {e}")),
            None => {
                print!("{page}");
                Ok(())
            }
        }
    };
    if !watch {
        return match run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("mato: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let kqueue = watch::Kqueue::create();
    loop {
        if let Err(e) = run() {
            eprintln!("mato: {e}");
        }
        if let Err(e) = kqueue.wait_for_write_on_files(&job.sources()) {
            eprintln!("mato: {e}");
            return ExitCode::FAILURE;
        }
    }
}

fn usage(e: &str) -> ExitCode {
    eprintln!("mato: {e}\n\n{USAGE}");
    ExitCode::from(2)
}
