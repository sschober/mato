//! `mato new`: a document to begin with
use std::io::Write;
use std::process::ExitCode;

use mato::lang::Lang;

const USAGE: &str = "usage: mato new <file.md> [--style NAME] [--lang LANG]
  writes a short document to begin with: a letter, slides, a book or a plain
  text, as the style has it (mato styles lists them). The style is noted in
  the document, 'mato <file.md>' is all it takes to set it. A file that is
  there already is left alone. Without --lang the language is the system's";

/// one text for each style, `text` for those without one of their own
macro_rules! texts {
    ($($name:literal)*) => { [$(($name, texts!($name, "en" "de" "fr" "es" "it" "nl"))),*] };
    ($name:literal, $($lang:literal)*) => { [$(include_str!(concat!("../../../data/new/", $name, ".", $lang, ".md"))),*] };
}
const TEXTS: [(&str, [&str; 6]); 4] = texts!("text" "letter" "slides" "book");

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
    let title = lang.pick(["Title", "Titel", "Titre", "Título", "Titolo", "Titel"]);
    let author = lang.pick(["Your name", "Dein Name", "Votre nom", "Tu nombre", "Il tuo nome", "Je naam"]);
    let text = lang.pick(*texts);
    let code = lang.code();
    if style == Some("letter") {
        // (the first lines of its text belong to the meta data)
        let (head, text) = text.split_once("\n\n").unwrap_or(("", text));
        let subject = lang.pick(["What this letter is about", "Worum es geht", "Objet de la lettre", "Asunto de la carta", "Oggetto della lettera", "Waar deze brief over gaat"]);
        return format!("---\ntitle: {subject}\nlang: {code}\nstyle: letter\n{head}\ndate: {}\n---\n\n{text}", date(today(), lang));
    }
    let style = style.map_or_else(String::new, |s| format!("style: {s}\n"));
    format!("---\ntitle: {title}\nauthor: {author}\nlang: {code}\n{style}---\n\n{text}")
}

/// day, month and year, here and now
fn today() -> (i32, i32, i32) {
    extern "C" {
        fn localtime_r(time: *const i64, tm: *mut [i32; 32]) -> *mut [i32; 32];
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    // (C's `struct tm`: seconds, minutes, hours, day, month, year, and less
    // than there is room for)
    let mut tm = [0; 32];
    unsafe { localtime_r(&now, &mut tm) };
    (tm[3], tm[4] + 1, tm[5] + 1900)
}

/// a date as a letter has it
fn date((day, month, year): (i32, i32, i32), lang: Lang) -> String {
    let months = lang.pick([
        "January February March April May June July August September October November December",
        "Januar Februar März April Mai Juni Juli August September Oktober November Dezember",
        "janvier février mars avril mai juin juillet août septembre octobre novembre décembre",
        "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre",
        "gennaio febbraio marzo aprile maggio giugno luglio agosto settembre ottobre novembre dicembre",
        "januari februari maart april mei juni juli augustus september oktober november december",
    ]);
    let month = months.split(' ').nth(month as usize - 1).unwrap_or("");
    match lang {
        Lang::De => format!("{day}. {month} {year}"),
        Lang::Fr if day == 1 => format!("1er {month} {year}"),
        Lang::It if day == 1 => format!("1º {month} {year}"),
        Lang::Es => format!("{day} de {month} de {year}"),
        _ => format!("{day} {month} {year}"),
    }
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
    fn dates() {
        assert_eq!(date((1, 1, 2027), Lang::Fr), "1er janvier 2027");
        assert_eq!(date((27, 12, 2026), Lang::De), "27. Dezember 2026");
        assert_eq!(date((3, 5, 2027), Lang::Es), "3 de mayo de 2027");
        assert!((2025..2200).contains(&today().2) && (1..=31).contains(&today().0) && (1..=12).contains(&today().1));
    }

    #[test]
    fn every_beginning_is_clean() {
        for style in mato::styles::listed().map(|s| Some(s.name)).chain([None]) {
            for lang in Lang::ALL {
                let t = text(style, lang);
                assert_eq!(mato::lint::lint_file(&t, "new.md"), [], "{style:?} {lang:?}");
                let job = mato::topdf::Job { input: "new.md".into(), ..Default::default() };
                assert!(job.setup_of(&t).unwrap().warnings.is_empty());
            }
        }
    }
}
