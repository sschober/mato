//! A small fuzzer without nightly Rust: it mutates real documents and
//! sends them through what `matogrout -o` does (parser, lint, processing,
//! grout, `mato::gropdf`), and now and then mutates the grout itself for
//! the PDF writer alone.
//!
//!   cargo run --release --example fuzz -- SECONDS SEED FILE.md...
//!
//! Every case is written to `fuzz-case.md` (or `fuzz-case.grout`) in the
//! current directory before it runs (what it finds goes to `fuzz.log`,
//! stderr has the parser's warnings), so that a stack overflow, which ends
//! the process, leaves its input behind; `tests/fuzz.sh` runs several of
//! these and keeps what they find. A panic is kept in `crashes/`, so is a
//! case that takes longer than ten seconds (and ends the run): a hundred
//! thousand unclosed openers or a paragraph of a whole document take
//! well under a second, unless something has become quadratic again.

use mato::config::Config;
use mato::render::grout;
use mato::{create_default_chain, transform, Render};
use std::panic;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    "*", "_", "\"", "'", "{", "}", "(", ")", "[", "]", "<", ">", "#", "##", "####", "`", "```", "```pikchr\n",
    "~", "-", "--", "---", "^", "^(", ">(", "<(", "|", "\\", "\\{", "\n", "\n\n", "![", "](", ":", "::", "&", "%",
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

fn mutate_grout(rng: &mut Rng, g: &str) -> String {
    let mut lines: Vec<String> = g.lines().map(str::to_string).collect();
    for _ in 0..1 + rng.below(6) {
        if lines.is_empty() {
            break;
        }
        let i = rng.below(lines.len());
        match rng.below(7) {
            0 => {
                lines.remove(i);
            }
            1 => {
                let l = lines[i].clone();
                lines.insert(rng.below(lines.len()), l);
            }
            2 => {
                // a number, other
                let l = &lines[i];
                if let Some(p) = l.find(|c: char| c.is_ascii_digit()) {
                    let n = ["0", "-1", "-5000", "99999999999999999999", "1z", "z", ""][rng.below(7)];
                    let end = l[p..].find(|c: char| !c.is_ascii_digit()).map_or(l.len(), |e| p + e);
                    lines[i] = format!("{}{n}{}", &l[..p], &l[end..]);
                }
            }
            3 => {
                let l = &lines[i];
                let cut = rng.below(l.len() + 1);
                let cut = (0..=cut).rev().find(|&c| l.is_char_boundary(c)).unwrap_or(0);
                lines[i] = l[..cut].to_string();
            }
            4 => {
                let c = b"pfxCDmstuwnVhvHz+"[rng.below(17)] as char;
                let rest = lines[i].get(1..).unwrap_or("").to_string();
                lines[i] = format!("{c}{rest}");
            }
            5 => {
                let extra = [
                    "x X pdf: markstart 1 2 3 /Subtype /Link",
                    "x X pdf: markend",
                    "x X pdf: actualtext 0047",
                    "x X pdf: actualtextend",
                    "x X ps:exec [/Dest /a /Title (x) /Level -3 /OUT pdfmark",
                    "x X ps:exec [/Dest /a /View [/FitH -99999999 u] /DEST pdfmark",
                    "x X pdf: pdfpic nonexistent.pdf -L 1000z 1000z",
                    "x font 99 nonesuch",
                    "Cu1F600",
                    "Dt -1",
                    "Fr 1 2",
                    "x res 0 1 1",
                    "x res 1 1 1",
                ];
                lines.insert(i, extra[rng.below(extra.len())].to_string());
            }
            _ => lines.truncate(i),
        }
    }
    lines.join("\n") + "\n"
}

fn typeset(md: &str) -> String {
    let mut config = Config::default();
    config.lang = "den".into();
    let mut chain = create_default_chain(&config, true);
    let renderer = grout::new(grout::PageStyle::diary()).expect("grout");
    let mut render: Box<dyn Render + '_> = Box::new(renderer);
    transform(&mut render, &mut chain, &config, md)
}

/// the other renderers: man, mdoc and matofmt's markdown, for panics.
/// (Whether matofmt's output formats to itself is not asked here: on
/// broken markup it does not always yet, see the handover.)
fn other_renderers(md: &str) {
    use mato::render::{groff, markdown};
    let config = Config::default();
    let mut chain = create_default_chain(&config, false);
    let mut r: Box<dyn Render + '_> = Box::new(groff::man::new());
    let _ = transform(&mut r, &mut chain, &config, md);
    let mut r: Box<dyn Render + '_> = Box::new(groff::mandoc::new());
    let _ = transform(&mut r, &mut chain, &config, md);
    let _ = markdown::Renderer::new().render(mato::parser::Parser::parse(md));
}

fn to_pdf(g: &str) {
    let log = mato::gropdf::Log::recording();
    let opts = mato::gropdf::Options { font_dirs: mato::data::dirs(), log };
    let _ = mato::gropdf::grout_to_pdf(g.as_bytes(), &opts);
}

/// to `fuzz.log`: stderr is full of the parser's warnings
fn note(s: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("fuzz.log") {
        let _ = writeln!(f, "{s}");
    }
}

fn keep(kind: &str, ext: &str, data: &[u8], why: &str) {
    let _ = std::fs::create_dir_all("crashes");
    let h = data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    let name = format!("crashes/{kind}-{h:016x}.{ext}");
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
                for f in ["fuzz-case.md", "fuzz-case.grout"] {
                    if let Ok(d) = std::fs::read(f) {
                        if !d.is_empty() {
                            keep("hang", &f[10..], &d, "longer than 10 s");
                        }
                    }
                }
                std::process::exit(3);
            }
        });
    }

    let (mut cases, mut found) = (0u64, 0u64);
    let counted: u64 = std::fs::read_to_string("fuzz.count").ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    while t0.elapsed().as_secs() < secs {
        let doc = &corpus[rng.below(corpus.len())];
        let grout_only = rng.below(4) == 0;
        let input: Vec<u8> = mutate(&mut rng, doc, &corpus);
        let md = String::from_utf8_lossy(&input).into_owned();
        // the grout case: the document's grout, mutated
        let (file, other) = if grout_only { ("fuzz-case.grout", "fuzz-case.md") } else { ("fuzz-case.md", "fuzz-case.grout") };
        let _ = std::fs::write(other, b"");
        let mut grout_case = String::new();
        if grout_only {
            let base = String::from_utf8_lossy(doc).into_owned();
            let g = std::thread::Builder::new().stack_size(8 << 20).spawn(move || panic::catch_unwind(|| typeset(&base)));
            let Ok(Ok(Ok(g))) = g.map(|h| h.join()) else { continue };
            grout_case = mutate_grout(&mut rng, &g);
            std::fs::write(file, &grout_case).expect("write case");
        } else {
            std::fs::write(file, &md).expect("write case");
        }
        started.store(t0.elapsed().as_secs().max(1), Ordering::Relaxed);
        // as the programs run: on a thread with the 8 MB of a main thread
        let handle = std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(move || {
                panic::catch_unwind(|| {
                    if grout_only {
                        to_pdf(&grout_case);
                    } else {
                        let g = typeset(&md);
                        to_pdf(&g);
                        other_renderers(&md);
                    }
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
            let data = std::fs::read(file).unwrap_or_default();
            keep("panic", &file[10..], &data, &why);
        }
    }
    let _ = std::fs::write("fuzz-case.md", b"");
    let _ = std::fs::write("fuzz-case.grout", b"");
    note(&format!("{cases} cases, {found} panics"));
}
