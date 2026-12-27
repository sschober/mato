//! `mato man`: a document as a man page (see `mato::render::man`), and
//! mato's own, which are in the program
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use mato::config::Config;
use mato::render::man::Renderer;

const USAGE: &str = "usage: mato man <file.md> [-o out.1]
  the document as a man page on stdout; it starts with '# name(1)'

       mato man install [DIR]
  mato's own pages into DIR/man1 (default: ~/.local/share/man)";

macro_rules! pages {
    ($($name:literal)*) => { &[$(($name, include_str!(concat!("../../../docs/man/", $name, ".md")))),*] };
}
/// mato's man pages; all of section 1
const PAGES: &[(&str, &str)] =
    pages!("mato" "mato-check" "mato-completions" "mato-edit" "mato-epub" "mato-fmt" "mato-fonts" "mato-html" "mato-lint" "mato-lsp" "mato-man" "mato-new" "mato-serve" "mato-styles");

pub fn cli(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let done = |r: Result<(), String>| match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mato: {e}");
            ExitCode::FAILURE
        }
    };
    if args.first().is_some_and(|a| a == "install") {
        return match &args[1..] {
            [] => match std::env::var_os("XDG_DATA_HOME").filter(|x| !x.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))) {
                Some(d) => done(install(d.join("man"))),
                None => usage("HOME is not set: name a directory"),
            },
            [d] if !d.starts_with('-') => done(install(d.into())),
            _ => usage("install takes one directory"),
        };
    }
    let (mut input, mut out) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => match it.next() {
                Some(o) => out = Some(o),
                None => return usage("-o wants a file"),
            },
            a if a.starts_with('-') => return crate::unknown_option("man", a, USAGE),
            _ if input.is_some() => return usage("one file at a time"),
            _ => input = Some(a),
        }
    }
    let Some(input) = input else { return usage("no markdown file given") };
    done(fs::read_to_string(input).map_err(|e| format!("cannot read '{input}': {e}")).and_then(|text| page(input, &text, "", "")).and_then(
        |page| match out {
            Some(o) => fs::write(o, page).map_err(|e| format!("cannot write '{o}': {e}")),
            None => {
                print!("{page}");
                Ok(())
            }
        },
    ))
}

fn page(file: &str, text: &str, source: &str, manual: &str) -> Result<String, String> {
    let mut config = Config::default();
    config.source_file = file.into();
    config.includes = true;
    let tree = mato::prepare(&mut mato::create_html_chain(&config, false), &config, text);
    Renderer::new(source, manual).page(tree).map_err(|e| format!("{file}: {e}"))
}

fn install(dir: PathBuf) -> Result<(), String> {
    let man1 = dir.join("man1");
    fs::create_dir_all(&man1).map_err(|e| format!("{}: {e}", man1.display()))?;
    for (name, text) in PAGES {
        let file = man1.join(format!("{name}.1"));
        let page = page(&format!("{name}.md"), text, concat!("mato ", env!("CARGO_PKG_VERSION")), "mato manual")?;
        fs::write(&file, page).map_err(|e| format!("{}: {e}", file.display()))?;
        println!("{}", file.display());
    }
    // man finds what is beside the directories in PATH; else it has to be told
    let looked = std::process::Command::new("manpath").stderr(std::process::Stdio::null()).output();
    if let Ok(o) = looked {
        let path = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if !path.is_empty() && !path.split(':').any(|p| PathBuf::from(p) == dir) {
            println!("\nman does not look there yet. In your shell's profile:\n  export MANPATH=\"{}:\"", dir.display());
        }
    }
    Ok(())
}

fn usage(e: &str) -> ExitCode {
    crate::bad("man", e)
}
