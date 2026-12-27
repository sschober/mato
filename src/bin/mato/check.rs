//! `mato check`: is what mato needs installed? Its data directory (see
//! `mato::data`) with the fonts and hyphenation patterns of the default
//! layout, and are the other fonts in order? `mato fonts` lists those.
use mato::font::Font;
use mato::data;

/// the fonts of mato's default layout:
/// without a style sheet naming others, a document cannot be set without
/// them. `mato fonts install` downloads them.
const REQUIRED_FONTS: &[&str] =
    &["AlegreyaR", "AlegreyaI", "AlegreyaB", "AlegreyaBI", "IBMPlexMonoR", "GrenzeGothischR"];

const USAGE: &str = "\
usage: mato check
  says whether mato's data directory, its default fonts and the hyphenation
  patterns are there, and whether each installed font can be read";

const REQUIRED_HYPHEN: &[&str] = &["hyphen.en", "hyphen.den"];
const OPTIONAL_HYPHEN: &[&str] = &["hyphenex.en", "hyphen.fr", "hyphen.es", "hyphen.it", "hyphen.nl"];

/// the program with its arguments (`argv[0]` is its name)
pub fn cli(argv: Vec<String>) {
    if let Some(a) = argv.get(1) {
        if a == "-h" || a == "--help" {
            return println!("{USAGE}");
        }
        eprintln!("mato: check takes no '{a}'; 'mato lint {a}' checks a document");
        std::process::exit(2);
    }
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
        ok &= check_font(f);
    }
    // of the others only what is wrong with them
    let others: Vec<String> = mato::css::installed_families()
        .into_iter()
        .flat_map(|i| i.faces)
        .map(|(_, font)| font)
        .filter(|f| !REQUIRED_FONTS.contains(&f.as_str()))
        .collect();
    let broken: Vec<(&String, String)> = others.iter().filter_map(|f| Some((f, font(f).err()?))).collect();
    println!("Other fonts: {} in order (mato fonts lists them)", others.len() - broken.len());
    for (f, problem) in &broken {
        println!("  ❌ {f}  {problem}");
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

/// the font, if it can be used, and where it is
fn font(name: &str) -> Result<(std::path::PathBuf, Font), String> {
    let path = Font::locate(name).map_err(|_| "is not installed".to_string())?;
    let f = Font::read(&path)?;
    if !f.file.is_file() {
        return Err(format!("{} is missing: run `mato fonts install --reinstall`", f.file.display()));
    }
    Ok((path, f))
}

/// prints one line about a font; returns whether it can be used
fn check_font(name: &str) -> bool {
    match font(name) {
        Ok((path, f)) => {
            println!("  ✅ {name}  ({}; {} glyphs, {} kerning pairs)", path.display(), f.glyphs.len(), f.kern_pairs.len());
            true
        }
        Err(problem) => {
            println!("  ❌ {name}  {problem}");
            false
        }
    }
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
