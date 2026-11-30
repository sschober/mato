//! mato's own data directory: the fonts (groff font descriptions plus
//! their Type1 files, under `devpdf/`) and the hyphenation patterns
//! (under `hyphen/`) that grout and gropdf_zig need, so neither has to
//! look into a groff installation. `mato-install-fonts.sh` fills it.
//!
//! Searched in this order, every directory that exists:
//! 1. `$MATO_DATA_DIR` (colon-separated, for tests and odd setups)
//! 2. `$XDG_DATA_HOME/mato`, else `~/.local/share/mato`
//! 3. `/usr/local/share/mato`, `/usr/share/mato`
use std::env;
use std::path::PathBuf;

/// every candidate data directory, existing or not, in search order
pub fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(p) = env::var("MATO_DATA_DIR") {
        dirs.extend(p.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    }
    match env::var("XDG_DATA_HOME") {
        Ok(x) if !x.is_empty() => dirs.push(PathBuf::from(x).join("mato")),
        _ => {
            if let Ok(home) = env::var("HOME") {
                dirs.push(PathBuf::from(home).join(".local/share/mato"));
            }
        }
    }
    dirs.push(PathBuf::from("/usr/local/share/mato"));
    dirs.push(PathBuf::from("/usr/share/mato"));
    dirs
}

/// the data directories that exist, in search order
pub fn dirs() -> Vec<PathBuf> {
    candidate_dirs().into_iter().filter(|d| d.is_dir()).collect()
}

/// the directories holding hyphenation pattern files
pub fn hyphen_dirs() -> Vec<PathBuf> {
    dirs().into_iter().map(|d| d.join("hyphen")).collect()
}

/// `-F dir` for every data directory: font search options for
/// gropdf_zig (and groff, which passes them on to troff and gropdf)
pub fn font_args() -> Vec<String> {
    dirs().into_iter().flat_map(|d| ["-F".to_string(), d.display().to_string()]).collect()
}

/// options that point groff at mato's data: its fonts (`-F`) and its
/// hyphenation patterns (`-M`, where `.hpf hyphen.den` is looked up);
/// groff still searches its own directories after these
pub fn groff_args() -> Vec<String> {
    let mut args = font_args();
    for d in hyphen_dirs() {
        args.push("-M".to_string());
        args.push(d.display().to_string());
    }
    args
}

/// a hint for error messages: where mato looked, and how to fill it
pub fn missing_hint() -> String {
    let looked: Vec<String> = candidate_dirs().iter().map(|d| d.display().to_string()).collect();
    format!("looked in {}; run mato-install-fonts.sh to install fonts and hyphenation patterns", looked.join(", "))
}
