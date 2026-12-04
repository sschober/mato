//! The bench: grout measured against troff-kp, without troff.
//!
//! A fixture directory holds documents (`NAME.md`), their `preamble.mom`,
//! optionally `lang` (the hyphenation language, default `den`) and, per
//! document, `NAME.ref.lines`: troff-kp's output lines, frozen once by
//! `tests/bench/freeze.sh`. The test sets every document with grout,
//! replays both into lines (`mato::render::grout::replay`) and compares
//! them: the text of every line must be the same, positions may differ by
//! up to `TOLERANCE` units (a hundredth of a point).
//!
//! `allow` in a directory lists the known, intended deviations, one per
//! line: `NAME * reason` for a whole document, `NAME p1 V541179 reason`
//! for one output line. A listed line that matches again is reported, so
//! the list can shrink. `MATO_BENCH_SUGGEST=1` prints the lines that
//! differ in this form, to review and copy.
//!
//! Directories: every `tests/bench/*` of the repository (public documents
//! only: the repository has a public remote), and every directory below
//! `$MATO_BENCH_PRIVATE` (default `~/src/writing/bench`) when there is one,
//! for the diary.
//!
//! grout runs with `MATO_NO_FORMS=1`: troff knows neither the font's own
//! ligatures and contextual forms nor kerning after a hyphen it may break
//! after.

use mato::config::Config;
use mato::render::grout::{self, replay};
use mato::{create_default_chain, transform, Render};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const TOLERANCE: i32 = 9;

fn fixture_dirs() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/bench")];
    match std::env::var_os("MATO_BENCH_PRIVATE") {
        Some(p) => roots.push(PathBuf::from(p)),
        None => {
            if let Some(home) = std::env::var_os("HOME") {
                roots.push(PathBuf::from(home).join("src/writing/bench"));
            }
        }
    }
    let mut dirs: Vec<PathBuf> = roots
        .iter()
        .filter_map(|r| std::fs::read_dir(r).ok())
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("preamble.mom").is_file())
        .collect();
    dirs.sort();
    dirs
}

/// set a document as matogrout does, with the directory's preamble
fn typeset(md: &Path, lang: &str) -> String {
    let dir = md.parent().unwrap();
    let mut config = Config::default();
    config.source_file = md.to_string_lossy().into_owned();
    config.lang = lang.into();
    let setup = grout::preamble::parse(&std::fs::read_to_string(dir.join("preamble.mom")).unwrap());
    if let Some(l) = setup.lang {
        config.lang = l;
    }
    let mut chain = create_default_chain(&config, true);
    // troff's own line breaking: the bench measures everything else
    let mut style = setup.style;
    style.troff_breaking = true;
    // the frozen troff output has mom's default (English) quotes; the
    // preambles predate .SMARTQUOTES DE
    style.german_quotes = false;
    let renderer = grout::new(style).unwrap();
    let mut render: Box<dyn Render + '_> = Box::new(renderer);
    transform(&mut render, &mut chain, &config, &std::fs::read_to_string(md).unwrap())
}

/// the allow list: per document, None for all of it, else the lines
fn allowed(dir: &Path) -> BTreeMap<String, Option<Vec<(u32, i32)>>> {
    let mut map: BTreeMap<String, Option<Vec<(u32, i32)>>> = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(dir.join("allow")) else { return map };
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut it = l.split_whitespace();
        let (Some(name), Some(what)) = (it.next(), it.next()) else { continue };
        if what == "*" {
            map.insert(name.into(), None);
            continue;
        }
        let page = what.strip_prefix('p').and_then(|p| p.parse().ok());
        let v = it.next().and_then(|v| v.strip_prefix('V')?.parse().ok());
        if let (Some(page), Some(v)) = (page, v) {
            if let Some(Some(lines)) = map.entry(name.into()).or_insert_with(|| Some(Vec::new())).as_mut().map(Some) {
                lines.push((page, v));
            }
        }
    }
    map
}

fn bench() {
    let mut failures = Vec::new();
    let mut notes = Vec::new();
    let mut total = 0;
    for dir in fixture_dirs() {
        let lang = std::fs::read_to_string(dir.join("lang")).map_or("den".into(), |s| s.trim().to_string());
        let allow = allowed(&dir);
        let mut mds: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .collect();
        mds.sort();
        for md in mds {
            let name = md.file_stem().unwrap().to_string_lossy().into_owned();
            let Ok(reference) = std::fs::read_to_string(dir.join(format!("{name}.ref.lines"))) else {
                failures.push(format!("{}: no {name}.ref.lines (tests/bench/freeze.sh)", dir.display()));
                continue;
            };
            total += 1;
            let new = replay::lines(&typeset(&md, &lang));
            let diffs: Vec<replay::Diff> = replay::compare(&replay::parse(&reference), &new)
                .into_iter()
                .filter(|d| !matches!(d, replay::Diff::Pos { dev, .. } if *dev <= TOLERANCE))
                .collect();
            let label = format!("{}/{name}", dir.file_name().unwrap().to_string_lossy());
            match allow.get(&name) {
                Some(None) => {
                    if diffs.is_empty() {
                        notes.push(format!("{label}: allowed to differ, but matches troff now"));
                    }
                }
                listed => {
                    let lines = listed.cloned().flatten().unwrap_or_default();
                    let unexpected: Vec<_> = diffs.iter().filter(|d| !lines.contains(&d.key())).collect();
                    for l in &lines {
                        if !diffs.iter().any(|d| d.key() == *l) {
                            notes.push(format!("{label}: allowed line p{} V{} matches troff now", l.0, l.1));
                        }
                    }
                    if !unexpected.is_empty() && std::env::var_os("MATO_BENCH_SUGGEST").is_some() {
                        for d in &unexpected {
                            let (p, v) = d.key();
                            eprintln!("allow? {}: {name} p{p} V{v}", dir.display());
                        }
                    }
                    if !unexpected.is_empty() {
                        let shown: Vec<String> = unexpected.iter().take(4).map(|d| format!("    {d}")).collect();
                        failures.push(format!("{label}: {} line(s) differ from troff\n{}", unexpected.len(), shown.join("\n")));
                    }
                }
            }
        }
    }
    for n in &notes {
        eprintln!("note: {n}");
    }
    assert!(total > 0, "no bench fixtures found");
    assert!(failures.is_empty(), "{} of {total} documents differ from troff-kp:\n{}", failures.len(), failures.join("\n"));
    eprintln!("bench: {total} documents match troff-kp");
}

#[test]
fn grout_matches_frozen_troff_output() {
    // only what troff does: not the font's own ligatures and contextual
    // forms, no kern after a hyphen (see grout::font::no_forms)
    std::env::set_var("MATO_NO_FORMS", "1");
    // the parser recurses deeply; debug builds need more than a test thread's 2 MB
    if let Err(e) = std::thread::Builder::new().stack_size(64 << 20).spawn(bench).unwrap().join() {
        std::panic::resume_unwind(e);
    }
}
