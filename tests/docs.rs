//! The showcase snippets and the tutorial in docs/ double as reference
//! tests: their groff (mom) and HTML output is kept in docs/expected/.
//! After an intended change, regenerate with
//!
//!     UPDATE_GOLDEN=1 cargo test --test docs
//!
//! and look at the diff. The PDFs (grout) are checked by eye through
//! docs/site/build.sh, since they depend on the installed fonts.

use mato::config::Config;
use mato::render::{groff, html};
use mato::{create_default_chain, create_html_chain, transform, Render};
use std::path::{Path, PathBuf};

fn render(md: &Path, html_out: bool) -> String {
    let mut config = Config::default();
    config.source_file = md.to_string_lossy().into_owned();
    config.lang = "en".into();
    let input = std::fs::read_to_string(md).unwrap();
    let mut chain = if html_out { create_html_chain(true) } else { create_default_chain(&config, true) };
    let mut r: Box<dyn Render + '_> = if html_out { Box::new(html::new(&config)) } else { Box::new(groff::mom::new(&config)) };
    without_cache_dir(&transform(&mut r, &mut chain, &config, &input))
}

/// a diagram is a PDF in the user's cache directory: its path is written
/// as `CACHE/mato/diagrams/...`, so the expected output is the same on
/// every machine
fn without_cache_dir(out: &str) -> String {
    out.lines()
        .map(|l| match (l.strip_prefix(".PDF_IMAGE "), l.find("/mato/diagrams/")) {
            (Some(_), Some(i)) => format!(".PDF_IMAGE CACHE{}", &l[i..]),
            _ => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
        + if out.ends_with('\n') { "\n" } else { "" }
}

fn sources() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir("docs/showcase")
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    v.sort();
    v.push("docs/tutorial/tutorial.md".into());
    v
}

#[test]
fn docs_match_their_expected_output() {
    // the parser recurses deeply on the tutorial; a debug build needs more
    // than the 2 MB a test thread gets (the programs run with 8 MB)
    std::thread::Builder::new().stack_size(16 << 20).spawn(check_docs).unwrap().join().unwrap();
}

fn check_docs() {
    let update = std::env::var("UPDATE_GOLDEN").is_ok();
    let mut failed = Vec::new();
    for md in sources() {
        for (html_out, ext) in [(false, "mom"), (true, "html")] {
            let actual = render(&md, html_out);
            let expected_path = Path::new("docs/expected").join(md.file_stem().unwrap()).with_extension(ext);
            if update {
                std::fs::create_dir_all("docs/expected").unwrap();
                std::fs::write(&expected_path, &actual).unwrap();
                continue;
            }
            match std::fs::read_to_string(&expected_path) {
                Ok(expected) if expected == actual => {}
                Ok(_) => failed.push(format!("{} differs", expected_path.display())),
                Err(_) => failed.push(format!("{} missing", expected_path.display())),
            }
        }
    }
    assert!(failed.is_empty(), "{}\nrun UPDATE_GOLDEN=1 cargo test --test docs after an intended change", failed.join("\n"));
}
