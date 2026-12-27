//! The bench: what mato sets, held to what it set before.
//!
//! A directory holds documents (`NAME.md`), their `style.css` and, per
//! document, `NAME.lines`: the words of every output line with their
//! positions. The test sets every document and compares: the text of every
//! line must be the same, positions may differ by up to `TOLERANCE` units
//! (thousandths of a point; the fonts are installed separately, so theirs
//! may be of another version). After an intended change, regenerate with
//!
//!     UPDATE_GOLDEN=1 cargo test --release --test bench
//!
//! and look at the diff.
//!
//! Besides `tests/bench` it reads the directories below
//! `$MATO_BENCH_PRIVATE` (default `~/src/writing/bench`), if there are any:
//! documents that are not for publishing.

use mato::config::Config;
use mato::typeset::{self, Document, Mark, Pic};
use mato::{create_default_chain, prepare};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const TOLERANCE: i32 = 9;

/// by page and baseline: the words, each with its x
type Lines = BTreeMap<(usize, i32), Vec<(i32, String)>>;

/// the words of a document. Glyphs further apart than a tenth of their size
/// belong to two words.
fn lines(doc: &Document) -> Lines {
    let mut out = Lines::new();
    for (page, p) in (1..).zip(&doc.pages) {
        for m in &p.marks {
            match m {
                Mark::Line { y, x, line, .. } | Mark::Under { y, x, line, .. } => {
                    let mut end = (0, i32::MIN);
                    for (gx, g) in &line.glyphs {
                        let (gy, gx) = (y + g.rise, x + line.x0 + gx);
                        let words = out.entry((page, gy)).or_default();
                        let text = doc.fonts.text_of(g);
                        match words.last_mut() {
                            Some((_, w)) if end.0 == gy && end.1 != i32::MIN && gx - end.1 <= g.size / 10 => w.push_str(text),
                            _ => words.push((gx, text.to_string())),
                        }
                        end = (gy, gx + g.w);
                    }
                }
                Mark::Image { y, x, w, h, path, .. } => {
                    let kind = if matches!(path, Pic::File(_)) { "image" } else { "drawing" };
                    out.entry((page, *y)).or_default().push((*x, format!("[{kind}:{w}x{h}]")));
                }
                Mark::Rule { y, x, len, .. } => out.entry((page, *y)).or_default().push((*x, format!("[rule:{len}]"))),
                Mark::Bookmark { .. } | Mark::Link { .. } => {}
            }
        }
    }
    for words in out.values_mut() {
        words.sort();
    }
    out
}

/// one line each: `p1 80334 | A@72000 paragraph@81565`
fn format(lines: &Lines) -> String {
    let mut s = String::new();
    for ((page, y), words) in lines {
        let _ = write!(s, "p{page} {y} |");
        for (x, w) in words {
            let _ = write!(s, " {w}@{x}");
        }
        s.push('\n');
    }
    s
}

fn parse(text: &str) -> Lines {
    let mut out = Lines::new();
    for l in text.lines() {
        let read = || {
            let (head, words) = l.split_once(" |")?;
            let (page, y) = head.strip_prefix('p')?.split_once(' ')?;
            let words = words.split(' ').filter(|w| !w.is_empty()).map(|w| {
                let (t, x) = w.rsplit_once('@')?;
                Some((x.parse().ok()?, t.to_string()))
            });
            Some(((page.parse().ok()?, y.parse().ok()?), words.collect::<Option<Vec<_>>>()?))
        };
        let (k, v) = read().unwrap_or_else(|| panic!("not a line of a reference: {l}"));
        out.insert(k, v);
    }
    out
}

/// what differs, a line each
fn compare(old: &Lines, new: &Lines) -> Vec<String> {
    let text = |words: &[(i32, String)]| {
        let t: Vec<&str> = words.iter().map(|(_, w)| w.as_str()).collect();
        t.join(" ").chars().take(60).collect::<String>()
    };
    let mut out = Vec::new();
    for (k @ (page, y), o) in old {
        let Some(n) = new.get(k) else {
            out.push(format!("p{page} {y}: gone: {}", text(o)));
            continue;
        };
        if o.iter().map(|w| &w.1).ne(n.iter().map(|w| &w.1)) {
            out.push(format!("p{page} {y}: {} | {}", text(o), text(n)));
            continue;
        }
        let off = o.iter().zip(n).map(|(a, b)| (a.0 - b.0).abs()).max().unwrap_or(0);
        if off > TOLERANCE {
            out.push(format!("p{page} {y}: off by {off}: {}", text(o)));
        }
    }
    out.extend(new.iter().filter(|(k, _)| !old.contains_key(k)).map(|((page, y), n)| format!("p{page} {y}: new: {}", text(n))));
    out
}

fn dirs() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/bench")];
    let private = std::env::var_os("MATO_BENCH_PRIVATE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("src/writing/bench")));
    roots.extend(private);
    let mut dirs: Vec<PathBuf> =
        roots.iter().filter_map(|r| std::fs::read_dir(r).ok()).flatten().flatten().map(|e| e.path()).filter(|p| p.join("style.css").is_file()).collect();
    dirs.sort();
    dirs
}

/// a document set with its directory's style sheet
fn set(md: &Path) -> Lines {
    let mut config = Config::default();
    config.source_file = md.to_string_lossy().into_owned();
    let setup = mato::topdf::Job { input: config.source_file.clone(), ..Default::default() }.setup().unwrap();
    config.lang = setup.lang;
    let mut t = typeset::new(setup.style).unwrap();
    let tree = prepare(&mut create_default_chain(&config, true), &config, &std::fs::read_to_string(md).unwrap());
    lines(&t.typeset(&tree))
}

fn bench() {
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    let (mut total, mut failures) = (0, Vec::new());
    for dir in dirs() {
        let mut mds: Vec<PathBuf> =
            std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "md")).collect();
        mds.sort();
        for md in mds {
            total += 1;
            let (new, reference) = (set(&md), md.with_extension("lines"));
            assert_eq!(parse(&format(&new)), new, "{} does not survive its file", md.display());
            if update {
                std::fs::write(&reference, format(&new)).unwrap();
                continue;
            }
            let Ok(old) = std::fs::read_to_string(&reference) else {
                failures.push(format!("{}: no {}", md.display(), reference.display()));
                continue;
            };
            let diffs = compare(&parse(&old), &new);
            if !diffs.is_empty() {
                let shown: Vec<String> = diffs.iter().take(4).map(|d| format!("    {d}")).collect();
                failures.push(format!("{}: {} line(s) differ\n{}", md.display(), diffs.len(), shown.join("\n")));
            }
        }
    }
    assert!(total > 0, "no documents");
    assert!(failures.is_empty(), "{} of {total} documents differ:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn documents_are_set_as_before() {
    // debug builds need more than a test thread's 2 MB
    if let Err(e) = std::thread::Builder::new().stack_size(64 << 20).spawn(bench).unwrap().join() {
        std::panic::resume_unwind(e);
    }
}
