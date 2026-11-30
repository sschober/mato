//! matochk: checks that what `matogrout` needs is installed: gropdf_zig
//! (new enough for `-F`), mato's data directory (see `mato::data`) with
//! the fonts and hyphenation patterns of grout's default layout, and
//! lists what else is there. groff is only reported: just `matopdf` and
//! `matogro` still use it.
use std::fs;
use std::path::{Path, PathBuf};

use mato::data;
use mato::render::grout::font::Font;

/// the fonts grout's default layout (the diary's) uses: without a preamble
/// naming others, a document cannot be set without them
const REQUIRED_FONTS: &[&str] =
    &["AlegreyaR", "AlegreyaI", "AlegreyaB", "AlegreyaBI", "IosevkaCurlySlabR", "GrenzeGothisch"];

/// families mato-install-fonts.sh knows, for preambles that use them
const OPTIONAL_FONTS: &[&str] = &[
    "MinionR", "MinionI", "MinionB", "MinionBI",
    "IosevkaCurlySlabI", "IosevkaCurlySlabB", "IosevkaCurlySlabBI",
    "GrenzeGothischR", "GrenzeGothischB",
];

const REQUIRED_HYPHEN: &[&str] = &["hyphen.den"];
const OPTIONAL_HYPHEN: &[&str] = &["hyphen.en", "hyphenex.en"];

fn main() {
    let mut ok = true;

    ok &= check_gropdf_zig();
    println!();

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
        println!("❌ no mato data directory: run mato-install-fonts.sh");
        std::process::exit(1);
    }
    println!();

    println!("Fonts for grout's default layout:");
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

    report_groff();
    println!();

    if ok {
        println!("✅ matogrout has everything it needs");
    } else {
        println!("❌ something is missing — run mato-install-fonts.sh (and install gropdf_zig)");
        std::process::exit(1);
    }
}

fn check_gropdf_zig() -> bool {
    let Some(path) = mato::find_in_path("gropdf_zig") else {
        println!("❌ gropdf_zig: NOT FOUND in PATH (matogrout writes PDFs through it)");
        return false;
    };
    // -F (fonts from mato's data directory) arrived in gropdf-zig 252517b
    let help = std::process::Command::new(&path)
        .arg("-h")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout))
        .unwrap_or_default();
    if help.contains("-F dir") {
        println!("✅ gropdf_zig: {}", path.display());
        true
    } else {
        println!("❌ gropdf_zig: {} is too old, it has no -F (needs gropdf-zig 252517b or later)", path.display());
        false
    }
}

/// a font's description and its Type1 file, the way grout and gropdf_zig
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

/// gropdf_zig looks for `<internalname>` or `<name>`, plain or `.pfa`/`.pfb`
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

fn report_groff() {
    match mato::find_in_path("groff") {
        Some(path) => {
            let version = std::process::Command::new(&path)
                .arg("--version")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .unwrap_or_default();
            let first = version.lines().next().unwrap_or("(unknown version)").to_string();
            println!("ℹ️  groff: {first} — only matopdf and matogro use it");
        }
        None => println!("ℹ️  groff: not installed — only matopdf and matogro would need it"),
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
