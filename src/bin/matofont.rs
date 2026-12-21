//! matofont: makes a groff font description (for `matogrout` and its
//! PDF writer, `mato::gropdf`) from an AFM file, as groff's afmtodit does, without groff:
//!
//!   matofont [-e enc] [-i n] [-m] [-n] [-k] [-s] [-x] [-w n] [-f name]
//!            [-d DESC] [-t tables] afm-or-font-file map-file font-file
//!
//! The first file is an AFM file or the font itself, OpenType (CFF) or
//! TrueType, `file.ttc(N)` for the Nth font of a collection: then its
//! metrics are read as fontforge would write them (see `mato::otf`), and
//! neither fontforge nor an AFM file is needed.
//!
//! `--pfa FILE` (with a font as the first file) also writes the font's
//! outlines as a Type 1 font, which the PDF writer embeds (see `mato::type1`).
//! `--unicode RANGES` keeps only the glyphs of those Unicode ranges (hex,
//! comma-separated: `0-24F,2000-206F,276F`) in both, for a font with far
//! more glyphs than a document will use; `--variants` also keeps their
//! variants without a code point (`a.sc`, `two.tosf`).
//! `matofont install` fills mato's data directory with every font and the
//! hyphenation patterns (see `mato::fontinstall`).
//! `matofont --faces FONT` lists the faces of a font file, a collection's
//! too, as `index<TAB>PostScript name`, for `file.ttc(N)`.
//!
//! The options are afmtodit's. `-t` names the directory with `agl.txt`
//! and `decomposed.txt` (default: `data/afm` of mato's source tree, which
//! also holds groff's `text.map` and `text.enc`). Without `-d` the values
//! of groff's devpdf `DESC` are used. See `mato::afm`.
use std::path::PathBuf;
use std::process::exit;

use mato::afm::{convert, Desc, Options, Tables};

const USAGE: &str = "usage: matofont [-e enc] [-i n] [-m] [-n] [-k] [-s] [-x] [-w n] [-f name] \
[-d DESC] [-t tables] [--pfa file.pfa] [--unicode ranges [--variants]] afm-or-font-file map-file font-file\n       matofont --faces font-file";

fn die(msg: &str) -> ! {
    eprintln!("matofont: {msg}");
    exit(1)
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| die(&format!("cannot open '{path}': {e}")))
}

/// a font file's path and the index within a collection (`file.ttc(N)`)
fn font_spec(path: &str) -> (&str, u32) {
    match path.strip_suffix(')').and_then(|p| p.rsplit_once('(')) {
        Some((f, n)) if n.parse::<u32>().is_ok() => (f, n.parse().unwrap()),
        _ => (path, 0),
    }
}

/// the AFM text of `path`: the file itself, or the metrics of a font
/// (`file.ttc(N)`: the Nth of a collection)
fn metrics(path: &str, subset: Option<&mato::otf::Subset>) -> String {
    let (file, index) = font_spec(path);
    let bytes = std::fs::read(file).unwrap_or_else(|e| die(&format!("cannot open '{file}': {e}")));
    if mato::otf::is_font(&bytes) {
        mato::otf::afm(&bytes, index, subset).unwrap_or_else(|e| die(&format!("{file}: {e}")))
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// `matofont install [--reinstall] [--from-groff] [--data DIR]`
fn install(args: impl Iterator<Item = String>) {
    let mut o = mato::fontinstall::InstallOptions {
        target: mato::data::candidate_dirs().into_iter().next().unwrap_or_else(|| die("no data directory (HOME unset)")),
        data_src: PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data")),
        reinstall: false,
        from_groff: false,
        download: true,
    };
    let mut args = args;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--reinstall" => o.reinstall = true,
            "--from-groff" => o.from_groff = true,
            "--no-download" => o.download = false,
            "--data" => o.data_src = PathBuf::from(args.next().unwrap_or_else(|| die("--data needs a directory"))),
            "-h" | "--help" => {
                println!("{INSTALL_USAGE}");
                return;
            }
            _ => die(&format!("unknown argument '{a}'\n{INSTALL_USAGE}")),
        }
    }
    match mato::fontinstall::install(&o, &mut |l| println!("{l}")) {
        Ok(n) => println!("\n{n} face(s) made in {}", o.target.display()),
        Err(e) => die(&e),
    }
}

const INSTALL_USAGE: &str = "usage: matofont install [--reinstall] [--no-download] [--from-groff] [--data DIR]\n\
  fills mato's data directory (MATO_DATA_DIR, else ~/.local/share/mato) with the\n\
  hyphenation patterns and the fonts made from the installed font files; free\n\
  fonts that are not installed are downloaded (pinned versions, checked by SHA-256)\n\
  --no-download only use font files installed on this machine\n\
  --reinstall   make fonts again that are installed already\n\
  --from-groff  first copy fonts an older version installed into groff's site-font\n\
  --data DIR    mato's data/ (tables and patterns; default: the source tree's)";

fn main() {
    cli(std::env::args().collect())
}

/// the program with its arguments (`argv[0]` is the program name);
/// `mato` calls it for its subcommand
pub fn cli(argv: Vec<String>) {
    if argv.get(1).map(String::as_str) == Some("install") {
        install(argv.into_iter().skip(2));
        return;
    }
    let mut opt = Options::default();
    let mut enc_path: Option<String> = None;
    let mut desc_path: Option<String> = None;
    let mut tables = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data/afm"));
    let mut shown: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    let mut pfa_path: Option<String> = None;
    let mut ranges: Option<Vec<(u32, u32)>> = None;
    let mut variants = false;
    // as Perl's getopts: flags may be bundled (-km), a value may follow
    // its letter directly (-i50) or come as the next argument (-i 50)
    let mut args = argv.into_iter().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            "-v" | "--version" => {
                println!("matofont - {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--faces" => {
                let file = args.next().unwrap_or_else(|| die(&format!("--faces needs a font file\n{USAGE}")));
                let bytes = std::fs::read(&file).unwrap_or_else(|e| die(&format!("cannot open '{file}': {e}")));
                if !mato::otf::is_font(&bytes) {
                    die(&format!("'{file}' is not a font"));
                }
                for (i, name) in mato::otf::faces(&bytes) {
                    println!("{i}\t{}", name.unwrap_or_default());
                }
                return;
            }
            "--unicode" => {
                let v = args.next().unwrap_or_else(|| die(&format!("--unicode needs ranges\n{USAGE}")));
                ranges = Some(mato::otf::parse_ranges(&v).unwrap_or_else(|e| die(&e)));
            }
            "--variants" => variants = true,
            "--pfa" => pfa_path = Some(args.next().unwrap_or_else(|| die(&format!("--pfa needs a file\n{USAGE}")))),
            "--" => {
                files.extend(args.by_ref());
                break;
            }
            s if s.starts_with('-') && s.len() > 1 => {
                let letters: Vec<char> = s[1..].chars().collect();
                let mut k = 0;
                while k < letters.len() {
                    let c = letters[k];
                    k += 1;
                    if "edtiwf".contains(c) {
                        let rest: String = letters[k..].iter().collect();
                        let v = if rest.is_empty() {
                            args.next().unwrap_or_else(|| die(&format!("-{c} needs a value\n{USAGE}")))
                        } else {
                            rest
                        };
                        let number = |v: &str| -> f64 {
                            v.parse().unwrap_or_else(|_| die(&format!("-{c} needs a number")))
                        };
                        match c {
                            'e' => enc_path = Some(v),
                            'd' => desc_path = Some(v),
                            't' => tables = PathBuf::from(v),
                            'i' => opt.italic = Some(number(&v)),
                            'w' => opt.space_width = Some(number(&v)),
                            _ => opt.internal_name = Some(v),
                        }
                        break;
                    }
                    match c {
                        'm' => opt.math = true,
                        'n' => opt.no_ligatures = true,
                        'k' => opt.no_kerning = true,
                        's' => opt.special = true,
                        'x' => opt.no_unicode = true,
                        _ => die(&format!("unknown option -{c}\n{USAGE}")),
                    }
                }
            }
            _ => files.push(a),
        }
    }
    if files.len() != 3 {
        die(USAGE);
    }
    // the options in afmtodit's order, for the header
    if let Some(e) = &enc_path {
        shown.push(format!("-e {e}"));
    }
    if let Some(f) = &opt.internal_name {
        shown.push(format!("-f {f}"));
    }
    if let Some(i) = opt.italic {
        shown.push(format!("-i {i}"));
    }
    for (on, flag) in [(opt.no_kerning, "-k"), (opt.math, "-m"), (opt.no_ligatures, "-n"), (opt.special, "-s")] {
        if on {
            shown.push(flag.into());
        }
    }
    if let Some(w) = opt.space_width {
        shown.push(format!("-w {w}"));
    }
    if opt.no_unicode {
        shown.push("-x".into());
    }

    let (afm_path, map_path, out) = (&files[0], &files[1], &files[2]);
    let t = Tables::load(&tables)
        .unwrap_or_else(|e| die(&format!("cannot read the tables in {}: {e}", tables.display())));
    let desc = desc_path.as_deref().map(|p| Desc::parse(&read(p))).unwrap_or_default();
    opt.encoding = enc_path.map(|p| (read(&p), p));
    if variants && ranges.is_none() {
        die("--variants needs --unicode");
    }
    let subset = ranges.map(|ranges| mato::otf::Subset { ranges, variants });
    let afm = metrics(afm_path, subset.as_ref());
    let map = read(map_path);
    let name = out.rsplit('/').next().unwrap_or(out);

    let mut header = vec![
        format!("# generated by matofont (mato {}), as groff's afmtodit would", env!("CARGO_PKG_VERSION")),
        format!("#   {} file: {afm_path}", if afm.starts_with("StartFontMetrics") && !afm_path.ends_with(".afm") { "font" } else { "AFM" }),
        format!("#   map file: {map_path}"),
    ];
    if !shown.is_empty() {
        header.push(format!("#   with options \"{}\"", shown.join(" ")));
    }
    header.push("#".into());

    if let Some(pfa) = &pfa_path {
        let (file, index) = font_spec(afm_path);
        let bytes = std::fs::read(file).unwrap_or_else(|e| die(&format!("cannot open '{file}': {e}")));
        if !mato::otf::is_font(&bytes) {
            die(&format!("--pfa needs a font, not '{file}'"));
        }
        let text = mato::type1::pfa(&bytes, index, subset.as_ref()).unwrap_or_else(|e| die(&format!("{file}: {e}")));
        std::fs::write(pfa, text).unwrap_or_else(|e| die(&format!("cannot write '{pfa}': {e}")));
    }

    let text = convert(&afm, &map, name, &header, &desc, &opt, &t, &mut |w| eprintln!("matofont: warning: {w}"));
    std::fs::write(out, text).unwrap_or_else(|e| die(&format!("cannot write '{out}': {e}")));
}
