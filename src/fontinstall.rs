//! `mato fonts install`: fills mato's data directory (see `mato::data`)
//! with the hyphenation patterns and the fonts of mato's styles, made from
//! the OpenType and TrueType files installed on the machine, or downloaded:
//! for each face the tables mato reads and the font it embeds (see
//! `mato::font`).
//!
//! The fonts are a table (`FAMILIES`): where to look, which file is which
//! face and which glyphs to keep. A family's faces are taken from the
//! first search directory that holds any of them.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::font::Font;
use crate::otf::{self, Subset};

/// Iosevka has some 48,800 glyphs, most of them
/// variants and scripts code never shows: keep Latin with its accents,
/// spacing and combining marks, Greek, punctuation, super- and subscripts,
/// currency, letterlike symbols, arrows, mathematics, technical symbols,
/// control pictures, enclosed alphanumerics, box drawing, blocks, shapes,
/// dingbats, Powerline symbols and the f-ligatures
pub const IOSEVKA_UNICODE: &str =
    "0-24F,2B0-3FF,2000-218F,2190-23FF,2400-24FF,2500-27BF,27C0-27FF,2900-29FF,2B00-2BFF,E0A0-E0D7,FB00-FB06,FFFD";

/// Alegreya kerns Greek and Cyrillic too: 930,000 pairs in the four faces,
/// read on every run. Keep Latin with its accents and marks, punctuation,
/// super- and subscripts, currency, letterlike symbols, arrows,
/// mathematics, shapes and the f-ligatures, with their variants (small caps
/// a.sc, old style figures two.tosf have no code point of their own)
pub const ALEGREYA_UNICODE: &str = "0-24F,2B0-36F,2000-209F,20A0-20CF,2100-22FF,25A0-25FF,FB00-FB06,FFFD";

/// a file to download (see `DL_*`)
pub struct Download {
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    /// a ZIP archive: the members to take out of it (into the family's
    /// directory, without their paths); the archive is deleted after
    pub extract: &'static [&'static str],
}

/// where `install` downloads a family that is not installed: file name,
/// URL (pinned to a commit) and SHA-256. All under the SIL Open Font
/// License; the licence file is downloaded with the fonts.
const DL_ALEGREYA: &[Download] = &[
    Download { file: "Alegreya-Regular.otf", url: "https://raw.githubusercontent.com/huertatipografica/Alegreya/254c16b651af6926154b9af159c7af8eb908a6ea/fonts/otf/Alegreya-Regular.otf", sha256: "a19a3a5de693727692ca6616ae497bd6ddc9b16bcbb8a80ab0d022ace34d6b1e", extract: &[] },
    Download { file: "Alegreya-Italic.otf", url: "https://raw.githubusercontent.com/huertatipografica/Alegreya/254c16b651af6926154b9af159c7af8eb908a6ea/fonts/otf/Alegreya-Italic.otf", sha256: "a309df39a1dd414bce7473977e73c97995f8bd5fa055f82730568027b43ef090", extract: &[] },
    Download { file: "Alegreya-Bold.otf", url: "https://raw.githubusercontent.com/huertatipografica/Alegreya/254c16b651af6926154b9af159c7af8eb908a6ea/fonts/otf/Alegreya-Bold.otf", sha256: "76cc505bbd6d3d611451082b16224196b5be3c9e127d5dec8e2311a9792f7496", extract: &[] },
    Download { file: "Alegreya-BoldItalic.otf", url: "https://raw.githubusercontent.com/huertatipografica/Alegreya/254c16b651af6926154b9af159c7af8eb908a6ea/fonts/otf/Alegreya-BoldItalic.otf", sha256: "bbce71963f29f954b60d2eacfecf6f5bbc56d4a58549a91d2d58d1cdc99d704f", extract: &[] },
    Download { file: "OFL.txt", url: "https://raw.githubusercontent.com/huertatipografica/Alegreya/254c16b651af6926154b9af159c7af8eb908a6ea/OFL.txt", sha256: "f6f60d5d4cf4f4b1fc4e41353c897a2f5a16e6396c0cd8fa8bdfd2f4586a9a68", extract: &[] },
];
const DL_GRENZE: &[Download] = &[
    Download { file: "GrenzeGotisch[wght].ttf", url: "https://raw.githubusercontent.com/google/fonts/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9/ofl/grenzegotisch/GrenzeGotisch%5Bwght%5D.ttf", sha256: "701b299d8dc002a2b4bea2ff0f1272c0e4081a2835914354804565c410d0c637", extract: &[] },
    Download { file: "OFL.txt", url: "https://raw.githubusercontent.com/google/fonts/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9/ofl/grenzegotisch/OFL.txt", sha256: "bca29af2c3c9e142d11f523f414902ab8fb9ab8ffa3c34c63b6b72aa4e7d6acc", extract: &[] },
];
const DL_PLEX_SANS: &[Download] = &[
    Download { file: "IBMPlexSans-Regular.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-sans/fonts/complete/otf/IBMPlexSans-Regular.otf", sha256: "ddbbb4cf24c2d4297cb9ba36dd00c27cea3e9065bfb1777809c49ae18809da93", extract: &[] },
    Download { file: "IBMPlexSans-Italic.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-sans/fonts/complete/otf/IBMPlexSans-Italic.otf", sha256: "d53c7dd829098aba22956eb51d502d5df459b3b241827fc6c05ecfa3c4578f35", extract: &[] },
    Download { file: "IBMPlexSans-Bold.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-sans/fonts/complete/otf/IBMPlexSans-Bold.otf", sha256: "ccc611754dfd57859d66e75cd530e3d23aa94bba1a6ce34913ee6d98818b4899", extract: &[] },
    Download { file: "IBMPlexSans-BoldItalic.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-sans/fonts/complete/otf/IBMPlexSans-BoldItalic.otf", sha256: "ca79a477072cd68cfd97977929a12b469b4db01f523a479da80202e3a80df2eb", extract: &[] },
    Download { file: "LICENSE.txt", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-sans/LICENSE.txt", sha256: "7e6b2818edbd8f6a01ae80641cc8f16a51080d08fb4e532be3a0b6f74adb07da", extract: &[] },
];
const DL_PLEX_MONO: &[Download] = &[
    Download { file: "IBMPlexMono-Regular.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-mono/fonts/complete/otf/IBMPlexMono-Regular.otf", sha256: "372fe8f8a459baef84ee346b0a478084e80c46bd299a0c27bcb0f3412f5a9d28", extract: &[] },
    Download { file: "IBMPlexMono-Italic.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-mono/fonts/complete/otf/IBMPlexMono-Italic.otf", sha256: "71a52792168111d6ed4263151fee8a2de652bd3623846ac14ad9d4234294d119", extract: &[] },
    Download { file: "IBMPlexMono-Bold.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-mono/fonts/complete/otf/IBMPlexMono-Bold.otf", sha256: "27a69e26eb871f52431f45fef5e938acd45e752d9132faaf38aa4a045168b3b6", extract: &[] },
    Download { file: "IBMPlexMono-BoldItalic.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-mono/fonts/complete/otf/IBMPlexMono-BoldItalic.otf", sha256: "f94a7d994e5aed3364744a9f9b047f1151a5bf69e380d2ff9abd4da51412f726", extract: &[] },
    Download { file: "LICENSE.txt", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-mono/LICENSE.txt", sha256: "7e6b2818edbd8f6a01ae80641cc8f16a51080d08fb4e532be3a0b6f74adb07da", extract: &[] },
];
const DL_SOURCE_SERIF: &[Download] = &[
    Download { file: "SourceSerif4-Regular.otf", url: "https://raw.githubusercontent.com/adobe-fonts/source-serif/80d3f8894c09c937bebfa9011247d2e1c79fd6f4/OTF/SourceSerif4-Regular.otf", sha256: "edf160d0d584deee8a3bb2c3371b2a7624ca63580fbe02c57c1f4c91e84d8787", extract: &[] },
    Download { file: "SourceSerif4-It.otf", url: "https://raw.githubusercontent.com/adobe-fonts/source-serif/80d3f8894c09c937bebfa9011247d2e1c79fd6f4/OTF/SourceSerif4-It.otf", sha256: "f8062257f4693e438a8e317c9fe2b4393f0d4eed84d897edcbfd733c30a1c1a1", extract: &[] },
    Download { file: "SourceSerif4-Bold.otf", url: "https://raw.githubusercontent.com/adobe-fonts/source-serif/80d3f8894c09c937bebfa9011247d2e1c79fd6f4/OTF/SourceSerif4-Bold.otf", sha256: "f5fb9a7b1611353fdfebcf8b1e46c7d9108470f25999b841816d8b643b1856ff", extract: &[] },
    Download { file: "SourceSerif4-BoldIt.otf", url: "https://raw.githubusercontent.com/adobe-fonts/source-serif/80d3f8894c09c937bebfa9011247d2e1c79fd6f4/OTF/SourceSerif4-BoldIt.otf", sha256: "ebb5394e1e11e09480619c9bb10f020aded9530833edcbdb735a4702ae6fa09e", extract: &[] },
    Download { file: "LICENSE.md", url: "https://raw.githubusercontent.com/adobe-fonts/source-serif/80d3f8894c09c937bebfa9011247d2e1c79fd6f4/LICENSE.md", sha256: "c21d7293d87b6d7ab1d0229a2f55b77f33a7613a6a4e66f6693d68d7d8d09464", extract: &[] },
];

/// Roboto Condensed 3.016, only within the archive of all of Roboto (29 MB)
const DL_ROBOTO_CONDENSED: &[Download] = &[
    Download {
        file: "Roboto_v3.016.zip",
        url: "https://github.com/googlefonts/roboto-3-classic/releases/download/v3.016/Roboto_v3.016.zip",
        sha256: "1653dbe12f248da8fb0b9920db7b9496cd677ed3981154f6f15285c8bd4e334f",
        extract: &["unhinted/static/RobotoCondensed-Regular.ttf", "unhinted/static/RobotoCondensed-Italic.ttf", "unhinted/static/RobotoCondensed-Bold.ttf", "unhinted/static/RobotoCondensed-BoldItalic.ttf"],
    },
    Download { file: "OFL.txt", url: "https://raw.githubusercontent.com/google/fonts/ae50998cbcab558ae1f047ad5c724ec7261980ca/ofl/robotocondensed/OFL.txt", sha256: "0e4cc6ece88573545be2ed25835363662a6182ba4a4c1b5c8feda52add30e8a6", extract: &[] },
];

/// one face: the suffix of mato's name and the file names it may have
struct Face {
    suffix: &'static str,
    files: &'static [&'static str],
}

/// a font family to install
struct Family {
    title: &'static str,
    /// mato's names are prefix + suffix (`AlegreyaR`)
    prefix: &'static str,
    faces: &'static [Face],
    /// the faces a layout expects (warned about when missing)
    expected: &'static [&'static str],
    subset: Option<(&'static str, bool)>,
    /// faces in font collections: file name and the PostScript name per
    /// suffix, tried when no single file was found
    collections: &'static [(&'static str, &'static [(&'static str, &'static str)])],
    /// extra search directories on macOS
    mac_dirs: &'static [&'static str],
    hint: &'static str,
    /// fetched into the data directory's `sources/` when no font files
    /// are found (empty: the family must be installed by hand)
    download: &'static [Download],
}

const FACES4: [&str; 4] = ["R", "I", "B", "BI"];

const FAMILIES: &[Family] = &[
    Family {
        title: "Minion Pro",
        prefix: "Minion",
        faces: &[
            Face { suffix: "R", files: &["MinionPro-Regular.otf"] },
            Face { suffix: "B", files: &["MinionPro-Bold.otf"] },
            Face { suffix: "I", files: &["MinionPro-It.otf"] },
            Face { suffix: "BI", files: &["MinionPro-BoldIt.otf"] },
        ],
        expected: &FACES4,
                        subset: None,
        collections: &[],
        mac_dirs: &[
            "~/Library/Application Support/Adobe/Fonts",
            "/Library/Application Support/Adobe/Fonts",
            "~/Downloads/Dev-Tools/minion-pro",
        ],
        hint: "Minion Pro is a commercial font: put MinionPro-*.otf into ~/.local/share/fonts and run again.",
        download: &[],
    },
    Family {
        title: "Iosevka Curly Slab",
        prefix: "IosevkaCurlySlab",
        faces: &[
            Face { suffix: "R", files: &["IosevkaCurlySlab-Regular.ttf"] },
            Face { suffix: "I", files: &["IosevkaCurlySlab-Italic.ttf"] },
            Face { suffix: "B", files: &["IosevkaCurlySlab-Bold.ttf"] },
            Face { suffix: "BI", files: &["IosevkaCurlySlab-BoldItalic.ttf"] },
        ],
        expected: &FACES4,
                        subset: Some((IOSEVKA_UNICODE, false)),
        collections: &[
            ("IosevkaCurlySlab.ttc", &[("R", "IosevkaCurlySlab"), ("I", "IosevkaCurlySlab-Italic"), ("B", "IosevkaCurlySlab-Bold"), ("BI", "IosevkaCurlySlab-BoldItalic")]),
            ("IosevkaCurlySlab-Regular.ttc", &[("R", "IosevkaCurlySlab"), ("I", "IosevkaCurlySlab-Italic")]),
            ("IosevkaCurlySlab-Bold.ttc", &[("B", "IosevkaCurlySlab-Bold"), ("BI", "IosevkaCurlySlab-BoldItalic")]),
        ],
        mac_dirs: &[],
        hint: "Install it (e.g. sudo pacman -S ttf-iosevka-curly-slab) and run again.",
        download: &[],
    },
    Family {
        title: "Alegreya",
        prefix: "Alegreya",
        faces: &[
            Face { suffix: "R", files: &["Alegreya-Regular.otf"] },
            Face { suffix: "B", files: &["Alegreya-Bold.otf"] },
            Face { suffix: "I", files: &["Alegreya-Italic.otf"] },
            Face { suffix: "BI", files: &["Alegreya-BoldItalic.otf"] },
        ],
        expected: &FACES4,
                        subset: Some((ALEGREYA_UNICODE, true)),
        collections: &[],
        mac_dirs: &[],
        hint: "Install it (e.g. sudo pacman -S otf-alegreya) and run again.",
        download: DL_ALEGREYA,
    },
    Family {
        title: "Grenze Gothisch",
        prefix: "GrenzeGothisch",
        faces: &[
            Face {
                suffix: "R",
                files: &[
                    "GrenzeGothisch-Regular.otf",
                    "GrenzeGotisch-Regular.otf",
                    "GrenzeGothisch-Regular.ttf",
                    "GrenzeGotisch-Regular.ttf",
                    "GrenzeGotisch[wght].ttf",
                    "GrenzeGothisch[wght].ttf",
                    "GrenzeGotisch.ttf",
                    "GrenzeGothisch.ttf",
                ],
            },
            Face { suffix: "B", files: &["GrenzeGothisch-Bold.otf", "GrenzeGotisch-Bold.otf", "GrenzeGothisch-Bold.ttf", "GrenzeGotisch-Bold.ttf"] },
            Face { suffix: "I", files: &["GrenzeGothisch-Italic.otf", "GrenzeGotisch-Italic.otf"] },
            Face { suffix: "BI", files: &["GrenzeGothisch-BoldItalic.otf", "GrenzeGotisch-BoldItalic.otf"] },
        ],
        expected: &FACES4,
                        subset: None,
        collections: &[],
        mac_dirs: &[],
        hint: "Install it (e.g. sudo pacman -S otf-grenze-gotisch) and run again.",
        download: DL_GRENZE,
    },
    Family {
        title: "IBM Plex Sans",
        prefix: "IBMPlexSans",
        faces: &[
            Face { suffix: "R", files: &["IBMPlexSans-Regular.otf"] },
            Face { suffix: "I", files: &["IBMPlexSans-Italic.otf"] },
            Face { suffix: "B", files: &["IBMPlexSans-Bold.otf"] },
            Face { suffix: "BI", files: &["IBMPlexSans-BoldItalic.otf"] },
        ],
        expected: &FACES4,
                        subset: None,
        collections: &[],
        mac_dirs: &[],
        hint: "Run again with a network connection, or install the family yourself.",
        download: DL_PLEX_SANS,
    },
    Family {
        title: "Inter",
        prefix: "Inter",
        faces: &[
            Face { suffix: "R", files: &["Inter-Regular.otf"] },
            Face { suffix: "I", files: &["Inter-Italic.otf"] },
            Face { suffix: "B", files: &["Inter-Bold.otf"] },
            Face { suffix: "BI", files: &["Inter-BoldItalic.otf"] },
        ],
        expected: &FACES4,
                        subset: None,
        collections: &[],
        mac_dirs: &[],
        hint: "No style of mato's own uses it. Install it and run again if your style sheet does.",
        download: &[],
    },
    Family {
        title: "Roboto Condensed",
        prefix: "RobotoCondensed",
        faces: &[
            Face { suffix: "R", files: &["RobotoCondensed-Regular.ttf"] },
            Face { suffix: "I", files: &["RobotoCondensed-Italic.ttf"] },
            Face { suffix: "B", files: &["RobotoCondensed-Bold.ttf"] },
            Face { suffix: "BI", files: &["RobotoCondensed-BoldItalic.ttf"] },
        ],
        expected: &FACES4,
        subset: Some((ALEGREYA_UNICODE, true)),
        collections: &[],
        mac_dirs: &[],
        hint: "Run again with a network connection, or install the family yourself.",
        download: DL_ROBOTO_CONDENSED,
    },
    Family {
        title: "IBM Plex Serif",
        prefix: "IBMPlexSerif",
        faces: &[
            Face { suffix: "R", files: &["IBMPlexSerif-Regular.otf"] },
            Face { suffix: "I", files: &["IBMPlexSerif-Italic.otf"] },
            Face { suffix: "B", files: &["IBMPlexSerif-Bold.otf"] },
            Face { suffix: "BI", files: &["IBMPlexSerif-BoldItalic.otf"] },
        ],
        expected: &FACES4,
                        subset: None,
        collections: &[],
        mac_dirs: &[],
        hint: "No style of mato's own uses it. Install it and run again if your style sheet does.",
        download: &[],
    },
    Family {
        title: "IBM Plex Mono",
        prefix: "IBMPlexMono",
        faces: &[
            Face { suffix: "R", files: &["IBMPlexMono-Regular.otf"] },
            Face { suffix: "I", files: &["IBMPlexMono-Italic.otf"] },
            Face { suffix: "B", files: &["IBMPlexMono-Bold.otf"] },
            Face { suffix: "BI", files: &["IBMPlexMono-BoldItalic.otf"] },
        ],
        expected: &FACES4,
                        subset: None,
        collections: &[],
        mac_dirs: &[],
        hint: "Run again with a network connection, or install the family yourself.",
        download: DL_PLEX_MONO,
    },
    Family {
        title: "Source Serif 4",
        prefix: "SourceSerif",
        faces: &[
            Face { suffix: "R", files: &["SourceSerif4-Regular.otf"] },
            Face { suffix: "I", files: &["SourceSerif4-It.otf"] },
            Face { suffix: "B", files: &["SourceSerif4-Bold.otf"] },
            Face { suffix: "BI", files: &["SourceSerif4-BoldIt.otf"] },
        ],
        expected: &FACES4,
                        subset: None,
        collections: &[],
        mac_dirs: &[],
        hint: "Run again with a network connection, or install the family yourself.",
        download: DL_SOURCE_SERIF,
    },
];

/// the font for formulas, which stays a file as it is: they need tables
/// that mato's own font files do not have
const MATH: Family = Family {
    title: "STIX Two Math",
    prefix: "STIXTwoMath",
    faces: &[Face { suffix: "", files: &[MATH_FILE, "STIXTwoMath.otf"] }],
    expected: &[],
    subset: None,
    collections: &[],
    mac_dirs: &["/System/Library/Fonts/Supplemental"],
    hint: "Run again with a network connection, or install the family yourself.",
    download: &[
        Download { file: MATH_FILE, url: "https://raw.githubusercontent.com/stipub/stixfonts/744a22a4dd626cd14d75728aef34fc8ad7c85db0/fonts/static_otf/STIXTwoMath-Regular.otf", sha256: "3a5f3f26f40d5698b3c62dd085d48d6663696a3f80825aab8b553d5097518e8c", extract: &[] },
        Download { file: "OFL.txt", url: "https://raw.githubusercontent.com/stipub/stixfonts/744a22a4dd626cd14d75728aef34fc8ad7c85db0/OFL.txt", sha256: "0c8825913b60d858aacdb33c4ca6660a7d64b0d6464702efbb19313f5765861a", extract: &[] },
    ],
};
pub(crate) const MATH_FILE: &str = "STIXTwoMath-Regular.otf";

/// what `install` does
/// the families `mato fonts install` knows: the name in a style sheet, and
/// whether it downloads them
pub fn known() -> Vec<(&'static str, bool)> {
    FAMILIES.iter().map(|f| (crate::css::css_name(f.prefix), !f.download.is_empty())).collect()
}

pub struct InstallOptions {
    /// mato's data directory to fill
    pub target: PathBuf,
    /// `data/` of mato's source tree (hyphenation patterns)
    pub data_src: PathBuf,
    /// make fonts again that are installed already
    pub reinstall: bool,
    /// download a family that is not installed (see `Family::download`)
    pub download: bool,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(p),
    }
}

fn search_dirs(fam: &Family) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = if cfg!(target_os = "macos") {
        ["~/Library/Fonts", "/Library/Fonts"].iter().map(|d| expand(d)).collect()
    } else {
        ["~/.fonts", "~/.local/share/fonts", "/usr/share/fonts", "/usr/local/share/fonts"].iter().map(|d| expand(d)).collect()
    };
    if cfg!(target_os = "macos") {
        v.extend(fam.mac_dirs.iter().map(|d| expand(d)));
    }
    v
}

/// every file below `dir` by name (the first of a name found wins)
fn files_below(dir: &Path) -> HashMap<String, PathBuf> {
    let mut out = HashMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        let mut entries: Vec<_> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                stack.push(p);
            } else if let Some(n) = p.file_name().and_then(|n| n.to_str()) {
                out.entry(n.to_string()).or_insert(p);
            }
        }
    }
    out
}

/// a PostScript name as the collections list it: without hyphens and a
/// final "Regular" (IosevkaCurlySlab matches Iosevka-Curly-Slab)
fn norm(ps: &str) -> String {
    let s: String = ps.chars().filter(|c| *c != '-').collect();
    s.strip_suffix("Regular").map(str::to_string).unwrap_or(s)
}

/// the faces of a family found, suffix -> (file, index in a collection)
fn find_family(fam: &Family, sources: &Path, log: &mut dyn FnMut(String)) -> Vec<(&'static str, PathBuf, u32)> {
    // the system's fonts first; what `fetch` downloaded last
    let mut dirs = search_dirs(fam);
    dirs.push(sources.join(fam.prefix));
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        let files = files_below(&dir);
        let mut found = Vec::new();
        for face in fam.faces {
            if let Some(p) = face.files.iter().find_map(|f| files.get(*f)) {
                found.push((face.suffix, p.clone(), 0));
            }
        }
        if found.is_empty() {
            for (file, names) in fam.collections {
                let Some(p) = files.get(*file) else { continue };
                let Ok(bytes) = fs::read(p) else { continue };
                let faces = otf::faces(&bytes);
                let mut matched = false;
                for (suffix, ps) in *names {
                    if found.iter().any(|(s, _, _)| s == suffix) {
                        continue;
                    }
                    if let Some((i, _)) = faces.iter().find(|(_, n)| n.as_deref().is_some_and(|n| norm(n) == norm(ps))) {
                        found.push((*suffix, p.clone(), *i));
                        matched = true;
                    }
                }
                if !matched {
                    log(format!("  found {} but no face matched; its faces:", p.display()));
                    for (_, n) in &faces {
                        log(format!("    {}", n.as_deref().unwrap_or("?")));
                    }
                }
            }
        }
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

/// downloads a family's files into `dir` with curl (there on Linux,
/// macOS and Windows 10 and later), each checked against its SHA-256
fn fetch(fam: &Family, dir: &Path, log: &mut dyn FnMut(String)) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    log(format!("downloading {} ({} files, SIL Open Font License) into {}", fam.title, fam.download.len(), dir.display()));
    for d in fam.download {
        let dest = dir.join(d.file);
        let tmp = dir.join(format!("{}.part", d.file));
        let status = std::process::Command::new("curl")
            .args(["-fsSL", "--retry", "2", "-o"])
            .arg(&tmp)
            .arg(d.url)
            .status()
            .map_err(|e| format!("cannot run curl: {e}"))?;
        if !status.success() {
            let _ = fs::remove_file(&tmp);
            return Err(format!("curl failed for {}", d.url));
        }
        let bytes = fs::read(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let sum: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if sum != d.sha256 {
            let _ = fs::remove_file(&tmp);
            return Err(format!("{}: checksum {sum}, expected {}", d.file, d.sha256));
        }
        fs::rename(&tmp, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        log(format!("  {} ({} kB)", d.file, bytes.len() / 1024));
        if !d.extract.is_empty() {
            // the members only, without their directories
            let status = std::process::Command::new("unzip")
                .args(["-o", "-j", "-q"])
                .arg(&dest)
                .args(d.extract)
                .arg("-d")
                .arg(dir)
                .status()
                .map_err(|e| format!("cannot run unzip: {e}"))?;
            if !status.success() {
                return Err(format!("unzip failed for {}", dest.display()));
            }
            let _ = fs::remove_file(&dest);
            for m in d.extract {
                log(format!("    {}", m.rsplit('/').next().unwrap_or(m)));
            }
        }
    }
    Ok(())
}

/// install every font and the hyphenation patterns; returns the faces made
pub fn install(o: &InstallOptions, log: &mut dyn FnMut(String)) -> Result<usize, String> {
    let fonts = o.target.join("fonts");
    let hyphen = o.target.join("hyphen");
    for d in [&fonts, &hyphen] {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    log(format!("install target: {}", o.target.display()));

    // hyphen.LANG plus the hyphenex.LANG exception lists they load
    let mut n = 0;
    let src = o.data_src.join("hyphen");
    let rd = fs::read_dir(&src).map_err(|e| format!("{}: {e} (pass --data: mato's source tree's data/)", src.display()))?;
    for e in rd.filter_map(Result::ok) {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("hyphen.") || name.starts_with("hyphenex.") {
            fs::copy(e.path(), hyphen.join(&name)).map_err(|err| format!("{name}: {err}"))?;
            n += 1;
        }
    }
    log(format!("installed {n} pattern files into {}", hyphen.display()));

    let mut made = 0;

    for fam in FAMILIES {
        log(String::new());
        log(format!("── {} ──", fam.title));
        let sources = o.target.join("sources");
        let mut found = find_family(fam, &sources, log);
        if found.is_empty() && o.download && !fam.download.is_empty() {
            match fetch(fam, &sources.join(fam.prefix), log) {
                Ok(()) => found = find_family(fam, &sources, log),
                Err(e) => log(format!("{}: download failed: {e}", fam.title)),
            }
        }
        if found.is_empty() {
            log(format!("{}: no font files found, skipping. {}", fam.title, fam.hint));
            continue;
        }
        let names: Vec<String> = found.iter().map(|(s, _, _)| format!("{}{s}", fam.prefix)).collect();
        log(format!("found {} face(s): {}", found.len(), names.join(" ")));
        for e in fam.expected {
            if !found.iter().any(|(s, _, _)| s == e) {
                log(format!("warning: {}{e} not found (the layout may fall back to another face)", fam.prefix));
            }
        }
        for (suffix, path, index) in &found {
            let name = format!("{}{suffix}", fam.prefix);
            let (table, file) = (fonts.join(format!("{name}.font")), fonts.join(format!("{name}.otf")));
            let current = file.is_file() && fs::read(&table).is_ok_and(|b| Font::is_current(&b));
            if current && !o.reinstall {
                log(format!("  {name} already installed, skipping (--reinstall to make it again)"));
                continue;
            }
            log(format!("  {name} from {}{}", path.display(), if *index > 0 { format!(" ({index})") } else { String::new() }));
            let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let subset = match fam.subset {
                Some((ranges, variants)) => Some(Subset { ranges: otf::parse_ranges(ranges)?, variants }),
                None => None,
            };
            let (font, embed) = match otf::face(&bytes, *index, subset.as_ref()) {
                Ok(f) => f,
                Err(e) => {
                    log(format!("    {e}, skipping"));
                    continue;
                }
            };
            log(format!(
                "    {} glyphs, {} kerning pairs, {} ligatures, {} contextual forms",
                font.glyphs.len(),
                font.kern_pairs.len(),
                font.ligatures.len(),
                font.before.len()
            ));
            // written aside and renamed: a program reading them (the
            // diary service) never sees half a file
            for (p, b) in [(&file, &embed), (&table, &font.encode())] {
                let tmp = p.with_extension("part");
                fs::write(&tmp, b).and_then(|()| fs::rename(&tmp, p)).map_err(|e| format!("{}: {e}", p.display()))?;
            }
            made += 1;
        }
        log(format!("{} done.", fam.title));
    }
    log(format!("\n── {} ──", MATH.title));
    match install_math(o, log) {
        Ok(n) => made += n,
        Err(e) => log(format!("{}: {e}", MATH.title)),
    }
    Ok(made)
}

/// puts the font for formulas into the directory `math`; returns how many it made
fn install_math(o: &InstallOptions, log: &mut dyn FnMut(String)) -> Result<usize, String> {
    let dir = o.target.join("math");
    let file = dir.join(MATH_FILE);
    if file.is_file() && !o.reinstall {
        log("  already installed, skipping (--reinstall to make it again)".into());
        return Ok(0);
    }
    let sources = o.target.join("sources");
    let mut found = find_family(&MATH, &sources, log);
    if found.is_empty() && o.download {
        fetch(&MATH, &sources.join(MATH.prefix), log).map_err(|e| format!("download failed: {e}"))?;
        found = find_family(&MATH, &sources, log);
    }
    let Some((_, path, _)) = found.first() else { return Err(format!("no font file found, skipping. {}", MATH.hint)) };
    let tmp = dir.join("part");
    fs::create_dir_all(&dir).and_then(|()| fs::copy(path, &tmp)).and_then(|_| fs::rename(&tmp, &file)).map_err(|e| format!("{}: {e}", file.display()))?;
    log(format!("  for formulas, from {}", path.display()));
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_without_hyphens() {
        assert_eq!(norm("Iosevka-Curly-Slab"), norm("IosevkaCurlySlab"));
        assert_eq!(norm("Iosevka-Curly-Slab-Regular"), norm("IosevkaCurlySlab"));
        assert_ne!(norm("Iosevka-Curly-Slab-Italic"), norm("IosevkaCurlySlab"));
    }
}
