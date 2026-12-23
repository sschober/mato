//! The line breaking held to numbers: the bench's documents (and the
//! diary's, below `$MATO_BENCH_PRIVATE`, default `~/src/writing/bench`)
//! set, and the share of loose, hyphenated and short-ended lines
//! checked against limits a little above what they are now. A change that
//! makes the typesetting worse fails here; one that makes it better
//! should lower the limits.

use mato::config::Config;
use mato::typeset::{self, TypoStats};
use mato::{create_default_chain, prepare};
use std::path::{Path, PathBuf};

fn dirs() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/bench")];
    let private = std::env::var_os("MATO_BENCH_PRIVATE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("src/writing/bench")));
    roots.extend(private);
    let mut out: Vec<PathBuf> = roots
        .iter()
        .filter_map(|r| std::fs::read_dir(r).ok())
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("style.css").is_file())
        .collect();
    out.sort();
    out
}

fn stats_of(md: &Path) -> TypoStats {
    let mut config = Config::default();
    config.source_file = md.to_string_lossy().into_owned();
    let setup = mato::topdf::Job { input: config.source_file.clone(), ..Default::default() }.setup().unwrap();
    config.lang = setup.lang;
    let mut chain = create_default_chain(&config, true);
    let mut t = typeset::new(setup.style).unwrap();
    let tree = prepare(&mut chain, &config, &std::fs::read_to_string(md).unwrap());
    t.typeset(&tree);
    let s = t.stats.borrow().clone();
    s
}

fn typography() {
    let mut t = TypoStats::default();
    let mut docs = 0;
    for dir in dirs() {
        let mut mds: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "md")).collect();
        mds.sort();
        for md in mds {
            let s = stats_of(&md);
            docs += 1;
            t.justified += s.justified;
            t.over_125 += s.over_125;
            t.over_16 += s.over_16;
            t.over_2 += s.over_2;
            t.hyphenated += s.hyphenated;
            t.hyphen_runs += s.hyphen_runs;
            t.edge_hyphens += s.edge_hyphens;
            t.rivers += s.rivers;
            t.weak_hyphens += s.weak_hyphens;
            t.short_last += s.short_last;
            t.paragraphs += s.paragraphs;
        }
    }
    assert!(t.justified > 0, "no documents");
    let pct = |n: usize, of: usize| 100.0 * n as f64 / of.max(1) as f64;
    let (o125, o16, o2) = (pct(t.over_125, t.justified), pct(t.over_16, t.justified), pct(t.over_2, t.justified));
    let hy = pct(t.hyphenated, t.justified + t.paragraphs);
    let short = pct(t.short_last, t.paragraphs);
    let edge = pct(t.edge_hyphens, t.hyphenated);
    eprintln!(
        "typography: {docs} documents, {} justified lines: beyond 1.25x {o125:.1}%, 1.6x {o16:.2}%, 2x {o2:.2}%; \
         hyphenated {hy:.1}%, runs of 3+ {}, near a word's edge {edge:.1}% of them, inside a compound's part {}; short last lines {short:.1}% of {} paragraphs; rivers {}",
        t.justified, t.hyphen_runs, t.weak_hyphens, t.paragraphs, t.rivers
    );
    // the limits are those of the whole bench: the few lines of the public
    // part alone say little
    if t.justified < 1000 {
        eprintln!("typography: too few lines to judge, limits not checked");
        return;
    }
    let limits = [
        ("lines beyond 1.25x (%)", o125, LIMIT_125),
        ("lines beyond 1.6x (%)", o16, LIMIT_16),
        ("lines beyond 2x (%)", o2, LIMIT_2),
        ("hyphenated lines (%)", hy, LIMIT_HYPHEN),
        ("short last lines (%)", short, LIMIT_SHORT),
        ("hyphens near a word's edge (% of hyphens)", edge, LIMIT_EDGE),
        ("rivers (per 1000 justified lines)", 1000.0 * t.rivers as f64 / t.justified.max(1) as f64, LIMIT_RIVERS),
    ];
    let over: Vec<String> = limits.iter().filter(|(_, v, l)| v > l).map(|(n, v, l)| format!("{n}: {v:.2} > {l}")).collect();
    assert!(over.is_empty(), "the typesetting got worse:\n{}", over.join("\n"));
}

// a little above the values of mato 0.2.60 (213 documents with the diary:
// 27.2%, 1.98%, 0.49%, 11.7%, 3.0%; 0.2.61 short last lines: 27.6%, 1.99%,
// 0.49%, 12.1%, 2.0%; 0.2.61 fewer hyphens near a word's edge: 28.3%, 2.16%,
// 0.49%, 11.6%, 2.3%, and 201 of them, a quarter fewer)
// 0.18.0 (spaces shrink by a third, the letters give first): 16.7%, 1.81%,
// 0.40%, 8.4%, 2.3%, and 16.6% of the hyphens near a word's edge
const LIMIT_125: f64 = 18.0;
const LIMIT_16: f64 = 2.0;
const LIMIT_2: f64 = 0.5;
const LIMIT_HYPHEN: f64 = 9.2;
const LIMIT_EDGE: f64 = 19.0;
// 0.2.63: 85 rivers in 3479 justified lines, 24.4 per 1000
const LIMIT_RIVERS: f64 = 27.0;
const LIMIT_SHORT: f64 = 2.6;

#[test]
fn line_breaking_stays_good() {
    // the parser recurses deeply; debug builds need more than a test thread's 2 MB
    if let Err(e) = std::thread::Builder::new().stack_size(64 << 20).spawn(typography).unwrap().join() {
        std::panic::resume_unwind(e);
    }
}
