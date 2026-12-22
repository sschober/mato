//! A small fuzzer without nightly Rust: it mutates real documents and
//! sends them through what `mato FILE.md` does (parser, lint, processing,
//! typesetter, PDF writer) and through the HTML and Markdown renderers.
//!
//!   cargo run --release --example fuzz -- SECONDS SEED FILE.md...
//!
//! Every case is written to `fuzz-case.md` in the current directory before
//! it runs (what it finds goes to `fuzz.log`, stderr has the parser's
//! warnings), so that a stack overflow, which ends
//! the process, leaves its input behind; `tests/fuzz.sh` runs several of
//! these and keeps what they find. A panic is kept in `crashes/`, so is a
//! case that takes longer than ten seconds (and ends the run): a hundred
//! thousand unclosed openers or a paragraph of a whole document take
//! well under a second, unless something has become quadratic again.

use mato::config::Config;
use mato::render::{html, markdown};
use mato::{create_default_chain, create_html_chain, pdf, prepare, transform, typeset, Render};
use std::panic;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// the case being run
const CASE: &str = "fuzz-case.md";

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

/// what markup is made of
const TOKENS: &[&str] = &[
    "*", "_", "\"", "'", "{", "}", "(", ")", "[", "]", "<", ">", "#", "##", "####", "<(", "`", "```", "```pikchr\n",
    "~", "-", "--", "---", "^", "^(", ">(", "<(", "|", "\\", "\\{", "\n", "\n\n", "![", "](", ":", "::", "&", "%",
    "~~", "~~~\n", "***", "__", "\n| a | b |\n|---|--:|\n| ", "\n1. ", "   - ", "- [x] ", "\n> ", "\n> > ", "[^1]", "\n[^1]: ",
    "[a][b]", "[page #](#a)", "\n\n: c/a/\n\n", "![c/a/](x.svg)", "\n\n//toc\n\n", "\n\n# a\n\n", "\n\n[b]: u\n", "<!--", "-->", "<br>", "&copy;", "https://a.b/", "<a@b.c>", "\\\n", "  \n", "\n===\n", "\n---\n", "\\[bu]", "``",
    ".", "1. ", "- ", "> ", "  ", "\t", "§", "ä", "ﬁ", "❯", "\u{200b}", "\u{FEFF}", "0", "9999999999",
];

fn mutate(rng: &mut Rng, doc: &[u8], corpus: &[Vec<u8>]) -> Vec<u8> {
    let mut d = doc.to_vec();
    for _ in 0..1 + rng.below(8) {
        let at = rng.below(d.len() + 1);
        match rng.below(9) {
            0 | 1 => {
                let t = TOKENS[rng.below(TOKENS.len())].as_bytes();
                d.splice(at..at, t.iter().copied());
            }
            2 => {
                let end = (at + rng.below(64)).min(d.len());
                d.drain(at..end);
            }
            3 => {
                // a piece of this or another document
                let other = &corpus[rng.below(corpus.len())];
                let s = rng.below(other.len() + 1);
                let e = (s + rng.below(400)).min(other.len());
                d.splice(at..at, other[s..e].iter().copied());
            }
            4 => {
                // deep nesting or long runs
                let t = TOKENS[rng.below(TOKENS.len())].as_bytes();
                let n = [10, 100, 1000, 10_000, 100_000][rng.below(5)];
                let run: Vec<u8> = t.iter().copied().cycle().take(t.len() * n).collect();
                d.splice(at..at, run);
            }
            5 => {
                if at < d.len() {
                    d[at] = rng.next() as u8;
                }
            }
            6 => {
                let end = (at + rng.below(200)).min(d.len());
                let piece = d[at..end].to_vec();
                d.splice(at..at, piece);
            }
            7 => d.truncate(at),
            _ => {
                // the whole document one paragraph: what is linear in
                // the paragraph's length shows up
                for i in 1..d.len() {
                    if d[i - 1] == b'\n' && d[i] == b'\n' {
                        d[i - 1] = b' ';
                    }
                }
            }
        }
    }
    d
}

fn to_pdf(md: &str) {
    let mut config = Config::default();
    config.lang = "den".into();
    let tree = prepare(&mut create_default_chain(&config, true), &config, md);
    let doc = typeset::new(typeset::PageStyle::diary()).expect("fonts").typeset(&tree);
    tree.dispose();
    let _ = pdf::write(&doc);
}

/// the other renderers: HTML and `mato fmt`'s markdown, for panics.
/// (Whether `mato fmt`'s output formats to itself is not asked here: on
/// broken markup it does not always yet, see the handover.)
fn other_renderers(md: &str) {
    let mut config = Config::default();
    config.skip_preamble = true;
    let mut r: Box<dyn Render + '_> = Box::new(html::new(&config));
    let _ = transform(&mut r, &mut create_html_chain(&config, true), &config, md);
    let _ = markdown::Renderer::new().render(mato::parser::Parser::parse(md));
}

/// to `fuzz.log`: stderr is full of the parser's warnings
fn note(s: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("fuzz.log") {
        let _ = writeln!(f, "{s}");
    }
}

fn keep(kind: &str, data: &[u8], why: &str) {
    let _ = std::fs::create_dir_all("crashes");
    let h = data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    let name = format!("crashes/{kind}-{h:016x}.md");
    let _ = std::fs::write(&name, data);
    let _ = std::fs::write(format!("{name}.why"), why);
    note(&format!("{kind}: {name}: {}", why.lines().next().unwrap_or("")));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let secs: u64 = args[0].parse().expect("seconds");
    let mut rng = Rng(args[1].parse::<u64>().expect("seed") | 1);
    let corpus: Vec<Vec<u8>> = args[2..].iter().filter_map(|f| std::fs::read(f).ok()).collect();
    assert!(!corpus.is_empty(), "no documents");

    // a panic's message, for the file that keeps the case
    let last_panic = Arc::new(Mutex::new(String::new()));
    let lp = last_panic.clone();
    panic::set_hook(Box::new(move |info| {
        *lp.lock().unwrap() = info.to_string();
    }));
    // a case that takes too long: keep it and stop
    let started = Arc::new(AtomicU64::new(0));
    let t0 = Instant::now();
    {
        let started = started.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            let s = started.load(Ordering::Relaxed);
            if s > 0 && t0.elapsed().as_secs() > s + 10 {
                if let Ok(d) = std::fs::read(CASE) {
                    keep("hang", &d, "longer than 10 s");
                }
                std::process::exit(3);
            }
        });
    }

    let (mut cases, mut found) = (0u64, 0u64);
    let counted: u64 = std::fs::read_to_string("fuzz.count").ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    while t0.elapsed().as_secs() < secs {
        let doc = &corpus[rng.below(corpus.len())];
        let md = String::from_utf8_lossy(&mutate(&mut rng, doc, &corpus)).into_owned();
        std::fs::write(CASE, &md).expect("write case");
        started.store(t0.elapsed().as_secs().max(1), Ordering::Relaxed);
        // as the programs run: on a thread with the 8 MB of a main thread
        let handle = std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(move || {
                panic::catch_unwind(|| {
                    to_pdf(&md);
                    other_renderers(&md);
                })
            })
            .expect("thread");
        let res = handle.join();
        started.store(0, Ordering::Relaxed);
        cases += 1;
        // counted as it goes: a missing image ends the process (`die!`)
        let _ = std::fs::write("fuzz.count", (counted + cases).to_string());
        if !matches!(res, Ok(Ok(()))) {
            found += 1;
            let why = last_panic.lock().unwrap().clone();
            let data = std::fs::read(CASE).unwrap_or_default();
            keep("panic", &data, &why);
        }
    }
    let _ = std::fs::write(CASE, b"");
    note(&format!("{cases} cases, {found} panics"));
}
