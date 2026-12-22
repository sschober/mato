//! The showcase snippets and the tutorial in docs/ double as reference
//! tests: their HTML is kept in docs/expected/. After an intended change,
//! regenerate with
//!
//!     UPDATE_GOLDEN=1 cargo test --test docs
//!
//! and look at the diff. The PDFs are checked by eye through
//! docs/site/build.sh, since they depend on the installed fonts.

use std::path::{Path, PathBuf};

fn render(md: &Path) -> String {
    let job = mato::topdf::Job { input: md.to_string_lossy().into_owned(), lang: Some("en".into()), ..Default::default() };
    job.html().unwrap()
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
        let actual = render(&md);
        let expected_path = Path::new("docs/expected").join(md.file_stem().unwrap()).with_extension("html");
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
    assert!(failed.is_empty(), "{}\nrun UPDATE_GOLDEN=1 cargo test --test docs after an intended change", failed.join("\n"));
}
