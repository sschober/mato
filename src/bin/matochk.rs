//! matochk: checks that what `matogrout` needs is installed: mato's data
//! directory (see `mato::data`) with the fonts and hyphenation patterns
//! of grout's default layout, and lists what else is there.
use std::fs;
use std::path::{Path, PathBuf};

use mato::data;
use mato::render::grout::font::Font;

/// the fonts of `mato`'s default layout (`topdf::NEUTRAL_PREAMBLE`):
/// without a preamble naming others, a document cannot be set without
/// them. `mato fonts install` downloads them.
const REQUIRED_FONTS: &[&str] =
    &["AlegreyaR", "AlegreyaI", "AlegreyaB", "AlegreyaBI", "IBMPlexMonoR", "GrenzeGothisch"];

/// families `mato fonts install` knows, for preambles and styles that use
/// them; IosevkaCurlySlabR is the code font of the diary's layout
/// (`matogrout` without a preamble)
const OPTIONAL_FONTS: &[&str] = &[
    "IosevkaCurlySlabR", "IosevkaCurlySlabI", "IosevkaCurlySlabB", "IosevkaCurlySlabBI",
    "IBMPlexSansR", "IBMPlexSansI", "IBMPlexSansB", "IBMPlexSansBI",
    "InterR", "InterI", "InterB", "InterBI",
    "IBMPlexSerifR", "IBMPlexSerifI", "IBMPlexSerifB", "IBMPlexSerifBI",
    "IBMPlexMonoI", "IBMPlexMonoB", "IBMPlexMonoBI",
    "SourceSerifR", "SourceSerifI", "SourceSerifB", "SourceSerifBI",
    "MinionR", "MinionI", "MinionB", "MinionBI",
    "GrenzeGothischR", "GrenzeGothischB",
];

const REQUIRED_HYPHEN: &[&str] = &["hyphen.en", "hyphen.den"];
const OPTIONAL_HYPHEN: &[&str] = &["hyphenex.en"];

fn main() {
    cli(std::env::args().collect())
}

/// the program with its arguments (`argv[0]` is the program name);
/// `mato` calls it for its subcommand
pub fn cli(_argv: Vec<String>) {
    let mut ok = true;


    println!("📂 mato data directories (first match wins):");
    let dirs = data::dirs();
    for d in data::candidate_dirs() {
        if d.is_dir() {
            println!("  ✅ {}", d.display());
        } else {
            println!("  ·  {} (not there)", d.display());
        }
    }
    if dirs.is_empty() {
        println!("❌ no mato data directory: run mato fonts install");
        std::process::exit(1);
    }
    println!();

    println!("Fonts of mato's default layout:");
    for f in REQUIRED_FONTS {
        ok &= check_font(f, &dirs, true);
    }
    println!("Other fonts (only for preambles that use them):");
    for f in OPTIONAL_FONTS {
        check_font(f, &dirs, false);
    }
    println!();

    println!("Hyphenation patterns:");
    for f in REQUIRED_HYPHEN {
        ok &= check_hyphen(f, true);
    }
    for f in OPTIONAL_HYPHEN {
        check_hyphen(f, false);
    }
    println!();

    if ok {
        println!("✅ mato has everything it needs");
    } else {
        println!("❌ something is missing — run mato fonts install");
        std::process::exit(1);
    }
}

/// a font's description and its Type1 file, the way grout and `mato::gropdf`
/// find them; prints one line, returns whether both are there
fn check_font(name: &str, dirs: &[PathBuf], required: bool) -> bool {
    let missing = if required { "❌" } else { "·  " };
    let desc = match Font::locate(name) {
        Ok(p) => p,
        Err(_) => {
            println!("  {missing} {name}{}", if required { "" } else { " (not installed)" });
            return false;
        }
    };
    match type1_file(name, &desc, dirs) {
        Some(t1) => {
            println!("  ✅ {name}  ({}, {})", desc.display(), file_name(&t1));
            true
        }
        None => {
            println!("  {missing} {name}  ({}) — its Type1 file (.pfa) is missing", desc.display());
            false
        }
    }
}

/// `mato::gropdf` looks for `<internalname>` or `<name>`, plain or `.pfa`/`.pfb`
fn type1_file(name: &str, desc: &Path, dirs: &[PathBuf]) -> Option<PathBuf> {
    let text = fs::read_to_string(desc).unwrap_or_default();
    let internal = text
        .lines()
        .take_while(|l| l.trim() != "charset")
        .find_map(|l| l.strip_prefix("internalname "))
        .map(|s| s.trim().to_string());
    let names: Vec<String> = internal.into_iter().chain([name.to_string()]).collect();
    for d in dirs {
        for n in &names {
            for ext in [".pfa", ".pfb"] {
                let p = d.join("devpdf").join(format!("{n}{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn check_hyphen(file: &str, required: bool) -> bool {
    match data::hyphen_dirs().into_iter().map(|d| d.join(file)).find(|p| p.is_file()) {
        Some(p) => {
            println!("  ✅ {file}  ({})", p.display());
            true
        }
        None => {
            println!("  {} {file}", if required { "❌" } else { "·  " });
            false
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
