//! `mato new`: a document to begin with
use std::io::Write;
use std::process::ExitCode;

use mato::lang::Lang;

const USAGE: &str = "usage: mato new <file.md> [--style NAME] [--lang en|de|fr]
  writes a short document to begin with: a letter, slides, a book or a plain
  text, as the style has it (mato styles lists them). The style is noted in
  the document, 'mato <file.md>' is all it takes to set it. A file that is
  there already is left alone. Without --lang the language is the system's";

/// one text for each style, `text` for those without one of their own
macro_rules! texts {
    ($($name:literal)*) => { [$(($name, [include_str!(concat!("../../../data/new/", $name, ".en.md")), include_str!(concat!("../../../data/new/", $name, ".de.md")), include_str!(concat!("../../../data/new/", $name, ".fr.md"))])),*] };
}
const TEXTS: [(&str, [&str; 3]); 4] = texts!("text" "letter" "slides" "book");

pub fn cli(args: &[String]) -> ExitCode {
    let bad = |e: &str| crate::bad("new", e);
    let (mut file, mut style, mut lang) = (None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--style" | "-s" => match it.next().map(|s| (s, mato::styles::get(s))) {
                Some((_, Some(s))) => style = Some(s.name),
                Some((s, None)) => return bad(&mato::styles::unknown(s)),
                None => return bad(&format!("--style wants a name ({})", mato::styles::names())),
            },
            "--lang" | "-l" => match it.next().and_then(|l| Lang::of(l)) {
                Some(l) => lang = Some(l),
                None => return bad(&format!("--lang wants {}", mato::lang::NAMES)),
            },
            a if a.starts_with('-') => return crate::unknown_option("new", a, USAGE),
            _ if file.is_some() => return bad(&format!("one file at a time ('{a}')")),
            _ => file = Some(a),
        }
    }
    let Some(file) = file else { return bad("no file named") };
    // `mato new letter` is `letter.md`
    let file = if std::path::Path::new(file).extension().is_none() { format!("{file}.md") } else { file.clone() };
    let text = text(style, lang.unwrap_or_else(system));
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(&file).and_then(|mut f| f.write_all(text.as_bytes()));
    match made {
        Ok(()) => {
            eprintln!("mato: {file} is there; 'mato {file}' sets it, 'mato -w {file}' again after every change");
            ExitCode::SUCCESS
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            eprintln!("mato: '{file}' is there already, left alone");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("mato: cannot write '{file}': {e}");
            ExitCode::FAILURE
        }
    }
}

fn text(style: Option<&str>, lang: Lang) -> String {
    let (_, texts) = TEXTS.iter().find(|(n, _)| Some(*n) == style).unwrap_or(&TEXTS[0]);
    let title = lang.pick("Title", "Titel", "Titre");
    let author = lang.pick("Your name", "Dein Name", "Votre nom");
    let style = style.map_or_else(String::new, |s| format!("style: {s}\n"));
    format!("---\ntitle: {title}\nauthor: {author}\nlang: {}\n{style}---\n\n{}", lang.code(), lang.pick(texts[0], texts[1], texts[2]))
}

/// the language of the system, if mato knows it
fn system() -> Lang {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty())
        .and_then(|v| Lang::of(&v.split('.').next().unwrap_or("").replace('_', "-")))
        .unwrap_or(Lang::En)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_beginning_is_clean() {
        for style in mato::styles::listed().map(|s| Some(s.name)).chain([None]) {
            for lang in [Lang::En, Lang::De, Lang::Fr] {
                let t = text(style, lang);
                assert_eq!(mato::lint::lint_file(&t, "new.md"), [], "{style:?} {lang:?}");
                let job = mato::topdf::Job { input: "new.md".into(), ..Default::default() };
                assert!(job.setup_of(&t).unwrap().warnings.is_empty());
            }
        }
    }
}
