//! `mato check`: is what mato needs installed? Its data directory (see
//! `mato::data`) with the fonts and hyphenation patterns of the default
//! layout; lists what else is there.
use mato::font::Font;
use mato::data;

/// the fonts of mato's default layout:
/// without a style sheet naming others, a document cannot be set without
/// them. `mato fonts install` downloads them.
const REQUIRED_FONTS: &[&str] =
    &["AlegreyaR", "AlegreyaI", "AlegreyaB", "AlegreyaBI", "IBMPlexMonoR", "GrenzeGothischR"];

/// families `mato fonts install` knows, for style sheets that use them
const OPTIONAL_FONTS: &[&str] = &[
    "IosevkaCurlySlabR", "IosevkaCurlySlabI", "IosevkaCurlySlabB", "IosevkaCurlySlabBI",
    "IBMPlexSansR", "IBMPlexSansI", "IBMPlexSansB", "IBMPlexSansBI",
    "InterR", "InterI", "InterB", "InterBI",
    "RobotoCondensedR", "RobotoCondensedI", "RobotoCondensedB", "RobotoCondensedBI",
    "IBMPlexSerifR", "IBMPlexSerifI", "IBMPlexSerifB", "IBMPlexSerifBI",
    "IBMPlexMonoI", "IBMPlexMonoB", "IBMPlexMonoBI",
    "SourceSerifR", "SourceSerifI", "SourceSerifB", "SourceSerifBI",
    "MinionR", "MinionI", "MinionB", "MinionBI",
    "GrenzeGothischB",
];

const REQUIRED_HYPHEN: &[&str] = &["hyphen.en", "hyphen.den"];
const OPTIONAL_HYPHEN: &[&str] = &["hyphenex.en"];

/// the program with its arguments (`argv[0]` is its name)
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
        ok &= check_font(f, true);
    }
    println!("Other fonts (for style sheets that use them):");
    for f in OPTIONAL_FONTS {
        check_font(f, false);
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

/// prints one line about a font; returns whether it can be used
fn check_font(name: &str, required: bool) -> bool {
    let missing = if required { "❌" } else { "·  " };
    let path = match Font::locate(name) {
        Ok(p) => p,
        Err(_) => {
            println!("  {missing} {name}{}", if required { "" } else { " (not installed)" });
            return false;
        }
    };
    let problem = match Font::read(&path) {
        Ok(f) if f.file.is_file() => {
            println!("  ✅ {name}  ({}; {} glyphs, {} kerning pairs)", path.display(), f.glyphs.len(), f.kern_pairs.len());
            return true;
        }
        Ok(f) => format!("{} is missing: run `mato fonts install --reinstall`", f.file.display()),
        Err(e) => e,
    };
    println!("  ❌ {name}  {problem}");
    false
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
