//! `matofont install`: fills mato's data directory (see `mato::data`) with
//! the hyphenation patterns and the fonts of grout's layouts, made from the
//! OpenType and TrueType files installed on the machine: for each face a
//! groff font description (`otf` + `afm`, as fontforge and afmtodit would
//! write it) and the Type 1 font the PDF writer embeds (`type1`). No groff,
//! fontforge or fontconfig is needed. It replaces `mato-install-fonts.sh`.
//!
//! The fonts are a table (`FAMILIES`): where to look, which file is which
//! face, the afmtodit options and which glyphs to keep. A family's faces are
//! taken from the first search directory that holds any of them.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::afm::{convert, Desc, Options, Tables};
use crate::otf::{self, Subset};

/// Iosevka has some 48,800 glyphs (and a 17 MB Type 1 file), most of them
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
const DL_PLEX_SERIF: &[Download] = &[
    Download { file: "IBMPlexSerif-Regular.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-serif/fonts/complete/otf/IBMPlexSerif-Regular.otf", sha256: "7c4b1adfb874ac4190cc8cb68c2dd282e7a73f8ac6c7822d98bd89b9a534633e", extract: &[] },
    Download { file: "IBMPlexSerif-Italic.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-serif/fonts/complete/otf/IBMPlexSerif-Italic.otf", sha256: "cf47ee3d19497d67f73a20578a8ab915cbfc107b68c07197b8bf4e1f0af47df0", extract: &[] },
    Download { file: "IBMPlexSerif-Bold.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-serif/fonts/complete/otf/IBMPlexSerif-Bold.otf", sha256: "d1f84bef08b08400c45db0bd937e6014953f2561e8f140ec7a747484d8b1e56c", extract: &[] },
    Download { file: "IBMPlexSerif-BoldItalic.otf", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-serif/fonts/complete/otf/IBMPlexSerif-BoldItalic.otf", sha256: "977d902a36ad0ddd0e363241115a5da0ce807177b2a40d3430b870592583b7ca", extract: &[] },
    Download { file: "LICENSE.txt", url: "https://raw.githubusercontent.com/IBM/plex/73100777cf169aeaf7a71a2648dbc936d1defbaf/packages/plex-serif/LICENSE.txt", sha256: "7e6b2818edbd8f6a01ae80641cc8f16a51080d08fb4e532be3a0b6f74adb07da", extract: &[] },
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

/// Inter 4.1 (rsms/inter), only as a release archive
const DL_INTER: &[Download] = &[Download {
    file: "Inter-4.1.zip",
    url: "https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip",
    sha256: "9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e",
    extract: &["extras/otf/Inter-Regular.otf", "extras/otf/Inter-Italic.otf", "extras/otf/Inter-Bold.otf", "extras/otf/Inter-BoldItalic.otf", "LICENSE.txt"],
}];

/// one face: the groff name's suffix and the file names it may have
struct Face {
    suffix: &'static str,
    files: &'static [&'static str],
}

/// a font family to install
struct Family {
    title: &'static str,
    /// the groff names are prefix + suffix (`AlegreyaR`)
    prefix: &'static str,
    faces: &'static [Face],
    /// the faces a layout expects (warned about when missing)
    expected: &'static [&'static str],
    /// afmtodit's -m (no negative left italic correction) for upright faces
    upright_math: bool,
    /// -i for upright faces (italic ones get 50)
    italic_upright: f64,
    /// -i for italic faces
    italic_italic: f64,
    italic_math: bool,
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
        upright_math: true,
        italic_upright: 0.0,
        italic_italic: 50.0,
        italic_math: false,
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
        // monospaced: no italic correction for any face
        upright_math: true,
        italic_upright: 0.0,
        italic_italic: 0.0,
        italic_math: true,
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
        upright_math: false,
        italic_upright: 0.0,
        italic_italic: 50.0,
        italic_math: false,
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
        upright_math: false,
        italic_upright: 0.0,
        italic_italic: 50.0,
        italic_math: false,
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
        upright_math: false,
        italic_upright: 0.0,
        italic_italic: 50.0,
        italic_math: false,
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
        upright_math: false,
        italic_upright: 0.0,
        italic_italic: 50.0,
        italic_math: false,
        subset: None,
        collections: &[],
        mac_dirs: &[],
        hint: "Run again with a network connection, or install the family yourself.",
        download: DL_INTER,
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
        upright_math: false,
        italic_upright: 0.0,
        italic_italic: 50.0,
        italic_math: false,
        subset: None,
        collections: &[],
        mac_dirs: &[],
        hint: "Run again with a network connection, or install the family yourself.",
        download: DL_PLEX_SERIF,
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
        upright_math: false,
        italic_upright: 0.0,
        italic_italic: 50.0,
        italic_math: false,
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
        upright_math: false,
        italic_upright: 0.0,
        italic_italic: 50.0,
        italic_math: false,
        subset: None,
        collections: &[],
        mac_dirs: &[],
        hint: "Run again with a network connection, or install the family yourself.",
        download: DL_SOURCE_SERIF,
    },
];

/// what `install` does
pub struct InstallOptions {
    /// mato's data directory to fill
    pub target: PathBuf,
    /// `data/` of mato's source tree (afm tables, hyphenation patterns)
    pub data_src: PathBuf,
    /// make fonts again that are installed already
    pub reinstall: bool,
    /// first copy the fonts an older version installed into groff's
    /// site-font (same files, so the same metrics)
    pub from_groff: bool,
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

const DIGITS: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];

/// groff's text.map plus the old style figures under the names mato's
/// `\[eight.oldstyle]` uses. The figures are the glyphs the font's own
/// `onum` and `pnum` features choose (`forms.oldstyle`): in Alegreya the
/// plain `one`, its default; before 0.2.66 mato guessed by the name and
/// took Alegreya's tabular `one.tosf`. Without `onum` (and for the other
/// signs) by the name: `.oldstyle` (Minion), `.taboldstyle` (Minion,
/// tabular), `.tosf`. The glyphs of the font's ligatures and contextual
/// forms get their own name as groff name, so the description keeps them.
fn extended_text_map(text_map: &str, forms: &otf::Forms) -> String {
    let mut m = text_map.to_string();
    if !m.ends_with('\n') {
        m.push('\n');
    }
    for (d, glyph) in &forms.oldstyle {
        let base = DIGITS[*d as usize - '0' as usize];
        m.push_str(&format!("{glyph} {base}.oldstyle\n"));
    }
    for base in DIGITS.iter().filter(|_| forms.oldstyle.is_empty()).chain(&[
        "cent", "dollar", "Euro", "franc", "lira", "sterling", "yen", "colonmonetary", "florin", "franc", "numbersign", "percent",
        "perthousand", "estimated",
    ]) {
        m.push_str(&format!("{base}.oldstyle    {base}.oldstyle\n{base}.taboldstyle {base}.taboldstyle\n{base}.tosf        {base}.oldstyle\n"));
    }
    let mapped: std::collections::HashSet<&str> = text_map.lines().filter_map(|l| l.split_whitespace().next()).collect();
    let glyphs = forms.ligatures.iter().map(|(_, g)| g).chain(forms.before.iter().map(|(_, _, g)| g));
    let mut seen = std::collections::HashSet::new();
    for g in glyphs {
        // afmtodit names the others itself (`fi` by its code point,
        // `f_j` as u0066_006A), only a name with a dot it leaves unnamed
        if g.contains('.') && !mapped.contains(g.as_str()) && seen.insert(g) {
            m.push_str(&format!("{g} {g}\n"));
        }
    }
    m
}

/// a character in a `matoligature`/`matobefore` line: itself when ASCII,
/// else `uXXXX`
fn form_char(c: char) -> String {
    if c.is_ascii_graphic() {
        c.to_string()
    } else {
        format!("u{:04X}", c as u32)
    }
}

/// Put the font's own ligatures and contextual forms into a description
/// `convert` wrote: troff's `ligatures` line keeps only those of groff's
/// five the font's `liga` makes (Alegreya: fi, not fl, whose f it narrows
/// instead), the others go into lines troff ignores and grout reads:
/// `matoligature T h T_h.liga` (letters, glyph) and `matobefore f t f.t`
/// (a letter, the next one, the first one's glyph). Glyphs the
/// description does not keep are left out.
fn apply_forms(desc: &str, forms: &otf::Forms) -> String {
    // PostScript name -> groff name
    let mut groff: HashMap<&str, &str> = HashMap::new();
    // every groff name, aliases (`fi\t"`) included
    let mut names: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut in_charset = false;
    for l in desc.lines() {
        if l == "charset" {
            in_charset = true;
            continue;
        }
        if in_charset {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() >= 5 && f[0] != "---" {
                groff.entry(f[4]).or_insert(f[0]);
            }
            if f.len() >= 2 && f[0] != "---" {
                names.insert(f[0]);
            }
        }
    }
    let mut std_ligs = Vec::new();
    let mut extra = Vec::new();
    for (text, glyph) in &forms.ligatures {
        // one of groff's five, which the description has under its name
        // (Minion's liga makes f_i, the same as its fi at U+FB01)
        if ["ff", "fi", "fl", "ffi", "ffl"].contains(&text.as_str()) && names.contains(text.as_str()) {
            std_ligs.push(text.as_str());
            continue;
        }
        let Some(&g) = groff.get(glyph.as_str()) else { continue };
        {
            let cs: Vec<String> = text.chars().map(form_char).collect();
            extra.push(format!("matoligature {} {g}", cs.join(" ")));
        }
    }
    for (a, b, glyph) in &forms.before {
        if let Some(&g) = groff.get(glyph.as_str()) {
            extra.push(format!("matobefore {} {} {g}", form_char(*a), form_char(*b)));
        }
    }
    std_ligs.sort_by_key(|l| ["ff", "ffi", "ffl", "fi", "fl"].iter().position(|x| x == l));
    let lig_line = if std_ligs.is_empty() { String::new() } else { format!("ligatures {} 0\n", std_ligs.join(" ")) };
    let mut out = String::new();
    let mut placed = false;
    for l in desc.split_inclusive('\n') {
        if l.starts_with("ligatures ") {
            continue;
        }
        // before the kerning pairs (or the charset): the end of the header
        if !placed && (l == "kernpairs\n" || l == "charset\n") {
            // the blank line before the section
            let blank = out.ends_with("\n\n");
            if blank {
                out.pop();
            }
            out.push_str(&lig_line);
            if !extra.is_empty() {
                out.push_str("# the font's own ligatures and contextual forms (liga, calt), for grout\n");
                for e in &extra {
                    out.push_str(e);
                    out.push('\n');
                }
            }
            if blank {
                out.push('\n');
            }
            placed = true;
        }
        out.push_str(l);
    }
    out
}

/// put `ps -> pfa` into the download file (replacing an entry for `ps`)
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

fn set_download(download: &Path, ps: &str, pfa: &Path, log: &mut dyn FnMut(String)) -> Result<(), String> {
    let text = fs::read_to_string(download).unwrap_or_default();
    let entry = format!("\t{ps}\t{}", pfa.display());
    let mut found = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with(&format!("\t{ps}\t")) {
                found = true;
                entry.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if found {
        log(format!("    updated download entry for {ps} -> {}", pfa.display()));
    } else {
        lines.push(entry);
        log(format!("    added download entry for {ps} -> {}", pfa.display()));
    }
    fs::write(download, lines.join("\n") + "\n").map_err(|e| format!("{}: {e}", download.display()))
}

/// install every font and the hyphenation patterns; returns the faces made
pub fn install(o: &InstallOptions, log: &mut dyn FnMut(String)) -> Result<usize, String> {
    let fonts = o.target.join("devpdf");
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

    if o.from_groff {
        from_groff(&fonts, o.reinstall, log)?;
    }

    let afm_dir = o.data_src.join("afm");
    let tables = Tables::load(&afm_dir).map_err(|e| format!("cannot read the tables in {}: {e}", afm_dir.display()))?;
    let enc_path = afm_dir.join("text.enc");
    let enc = fs::read_to_string(&enc_path).map_err(|e| format!("{}: {e}", enc_path.display()))?;
    let text_map = fs::read_to_string(afm_dir.join("text.map")).map_err(|e| format!("text.map: {e}"))?;
    let download = fonts.join("download");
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
            let groff = format!("{}{suffix}", fam.prefix);
            let italic = suffix.ends_with('I');
            let dest = fonts.join(&groff);
            let pfa = fonts.join(format!("{groff}.pfa"));
            let (otf_path, gid_path) = (fonts.join(format!("{groff}.otf")), fonts.join(format!("{groff}.gid")));
            // a broken symlink (a font file removed since) makes open() fail
            for p in [&dest, &pfa] {
                if p.is_symlink() && !p.exists() {
                    let _ = fs::remove_file(p);
                }
            }
            if dest.exists() {
                if !o.reinstall {
                    log(format!("  {groff} already installed, skipping (--reinstall to make it again)"));
                    continue;
                }
                for p in [&dest, &pfa, &otf_path, &gid_path] {
                    let _ = fs::remove_file(p);
                }
            }
            let spec = if *index > 0 || path.extension().is_some_and(|e| e == "ttc") {
                format!("{}({index})", path.display())
            } else {
                path.display().to_string()
            };
            log(format!("  processing {groff} ({spec})..."));
            let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let subset = match fam.subset {
                Some((ranges, variants)) => Some(Subset { ranges: otf::parse_ranges(ranges)?, variants }),
                None => None,
            };
            // what the font's features do (no GSUB, as in old fonts: nothing)
            let forms = otf::forms(&bytes, *index).unwrap_or_default();
            let map = extended_text_map(&text_map, &forms);
            let afm = match otf::afm(&bytes, *index, subset.as_ref()) {
                Ok(a) => a,
                Err(e) => {
                    log(format!("    failed to read {groff}: {e}, skipping"));
                    continue;
                }
            };
            let type1 = crate::type1::pfa(&bytes, *index, subset.as_ref())?;
            let (otf_font, gid_map) = otf::opentype(&bytes, *index, subset.as_ref())?;
            let opt = Options {
                encoding: Some((enc.clone(), enc_path.display().to_string())),
                italic: Some(if italic { fam.italic_italic } else { fam.italic_upright }),
                math: if italic { fam.italic_math } else { fam.upright_math },
                ..Options::default()
            };
            let mut shown = vec![format!("-e {}", enc_path.display())];
            shown.push(format!("-i {}", opt.italic.unwrap_or(0.0)));
            if opt.math {
                shown.push("-m".into());
            }
            if let Some((ranges, variants)) = fam.subset {
                shown.push(format!("--unicode {ranges}{}", if variants { " --variants" } else { "" }));
            }
            let header = vec![
                format!("# generated by matofont install (mato {}), as groff's afmtodit would", env!("CARGO_PKG_VERSION")),
                format!("#   font file: {spec}"),
                "#   map file: data/afm/text.map with the old style figures (onum, pnum) and the glyphs of the font's ligatures and contextual forms".to_string(),
                format!("#   with options \"{}\"", shown.join(" ")),
                "#".to_string(),
            ];
            let desc = convert(&afm, &map, &groff, &header, &Desc::default(), &opt, &tables, &mut |_| {});
            let desc = if forms == otf::Forms::default() { desc } else { apply_forms(&desc, &forms) };
            if !forms.before.is_empty() || !forms.ligatures.is_empty() {
                log(format!("    the font's forms: {} ligatures, {} contextual forms", forms.ligatures.len(), forms.before.len()));
            }
            fs::write(&pfa, type1).map_err(|e| format!("{}: {e}", pfa.display()))?;
            log(format!("    installed {}", pfa.display()));
            fs::write(&otf_path, otf_font).map_err(|e| format!("{}: {e}", otf_path.display()))?;
            fs::write(&gid_path, gid_map).map_err(|e| format!("{}: {e}", gid_path.display()))?;
            log(format!("    installed {} and {}", otf_path.display(), gid_path.display()));
            fs::write(&dest, &desc).map_err(|e| format!("{}: {e}", dest.display()))?;
            log(format!("    installed {}", dest.display()));
            if let Some(ps) = desc.lines().find_map(|l| l.strip_prefix("internalname ")) {
                set_download(&download, ps.trim(), &pfa, log)?;
            }
            made += 1;
        }
        if fam.prefix == "GrenzeGothisch" {
            grenze_aliases(&fonts, log)?;
        }
        log(format!("{} done.", fam.title));
    }
    Ok(made)
}

/// `.MN_INIT FONTSTYLE GrenzeGothisch` names the family without a face: a
/// copy of the regular face under that name. The PDF writer looks for a font's
/// Type 1 file by its internal name, GrenzeGotisch-Regular (no h): a link.
fn grenze_aliases(fonts: &Path, log: &mut dyn FnMut(String)) -> Result<(), String> {
    let r = fonts.join("GrenzeGothischR");
    if let Ok(text) = fs::read_to_string(&r) {
        let alias: String = text
            .lines()
            .map(|l| if l == "name GrenzeGothischR" { "name GrenzeGothisch".to_string() } else { l.to_string() })
            .collect::<Vec<_>>()
            .join("\n")
            + if text.ends_with('\n') { "\n" } else { "" };
        fs::write(fonts.join("GrenzeGothisch"), alias).map_err(|e| format!("GrenzeGothisch: {e}"))?;
        log("  installed alias GrenzeGothisch -> GrenzeGothischR".into());
        // and its OpenType file, by the same name
        for ext in ["otf", "gid"] {
            let (target, link) = (format!("GrenzeGothischR.{ext}"), fonts.join(format!("GrenzeGothisch.{ext}")));
            if fonts.join(&target).exists() {
                let _ = fs::remove_file(&link);
                #[cfg(unix)]
                std::os::unix::fs::symlink(&target, &link).map_err(|e| format!("{}: {e}", link.display()))?;
                #[cfg(not(unix))]
                fs::copy(fonts.join(&target), &link).map_err(|e| format!("{}: {e}", link.display()))?;
            }
        }
    }
    if fonts.join("GrenzeGothischR.pfa").exists() {
        let link = fonts.join("GrenzeGotisch-Regular.pfa");
        let _ = fs::remove_file(&link);
        #[cfg(unix)]
        std::os::unix::fs::symlink("GrenzeGothischR.pfa", &link).map_err(|e| format!("{}: {e}", link.display()))?;
        #[cfg(not(unix))]
        fs::copy(fonts.join("GrenzeGothischR.pfa"), &link).map_err(|e| format!("{}: {e}", link.display()))?;
        log("  installed PFA alias GrenzeGotisch-Regular.pfa -> GrenzeGothischR.pfa".into());
    }
    Ok(())
}

/// where older versions installed into groff
fn old_site_font() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let groff = crate::find_in_path("groff")?;
        Some(groff.parent()?.parent()?.join("etc/groff/site-font/devpdf"))
    } else {
        Some(PathBuf::from("/usr/local/share/groff/site-font/devpdf"))
    }
}

/// copy each font description with its .pfa (and the PFA aliases) from an
/// older install into groff's site-font, and the download entries
fn from_groff(fonts: &Path, reinstall: bool, log: &mut dyn FnMut(String)) -> Result<(), String> {
    let Some(old) = old_site_font().filter(|d| d.is_dir()) else {
        log("── fonts from groff's site-font: nothing there, skipping".into());
        return Ok(());
    };
    log(format!("── fonts from {} ──", old.display()));
    let mut entries: Vec<PathBuf> = fs::read_dir(&old).map_err(|e| e.to_string())?.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    for p in &entries {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if name == "download" || name.ends_with(".pfa") || name.ends_with(".afm") || !p.is_file() {
            continue;
        }
        if !fs::read_to_string(p).is_ok_and(|t| t.lines().any(|l| l.starts_with("name "))) {
            continue;
        }
        if fonts.join(&name).exists() && !reinstall {
            log(format!("  {name} already installed, skipping"));
            continue;
        }
        fs::copy(p, fonts.join(&name)).map_err(|e| format!("{name}: {e}"))?;
        let pfa = old.join(format!("{name}.pfa"));
        if pfa.exists() {
            fs::copy(&pfa, fonts.join(format!("{name}.pfa"))).map_err(|e| format!("{name}.pfa: {e}"))?;
        }
        log(format!("  copied {name}"));
    }
    for p in entries.iter().filter(|p| p.extension().is_some_and(|e| e == "pfa")) {
        let dest = fonts.join(p.file_name().unwrap_or_default());
        if !dest.exists() {
            fs::copy(p, &dest).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    if let Ok(text) = fs::read_to_string(old.join("download")) {
        let download = fonts.join("download");
        for l in text.lines() {
            let mut it = l.trim_start_matches('\t').splitn(2, '\t');
            let (Some(ps), Some(path)) = (it.next(), it.next()) else { continue };
            let new = fonts.join(Path::new(path).file_name().unwrap_or_default());
            let have = fs::read_to_string(&download).unwrap_or_default();
            if ps.is_empty() || !new.exists() || have.lines().any(|x| x.starts_with(&format!("\t{ps}\t"))) {
                continue;
            }
            fs::write(&download, format!("{have}\t{ps}\t{}\n", new.display())).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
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

    #[test]
    fn the_map_knows_old_style_figures() {
        let m = extended_text_map("a a\n", &otf::Forms::default());
        assert!(m.starts_with("a a\n"));
        assert!(m.contains("two.tosf        two.oldstyle\n"));
        // the font's own: its proportional old style figures, its forms named
        let forms = otf::Forms {
            ligatures: vec![("fi".into(), "fi".into()), ("Th".into(), "T_h.liga".into())],
            before: vec![('f', 't', "f.t".into())],
            oldstyle: vec![('2', "two".into())],
        };
        let m = extended_text_map("fi fi\n", &forms);
        assert!(m.contains("two two.oldstyle\n") && !m.contains("two.tosf"));
        assert!(m.contains("cent.tosf        cent.oldstyle\n"));
        assert!(m.contains("T_h.liga T_h.liga\n") && m.contains("f.t f.t\n") && !m.contains("fi fi\nfi fi"));
        let forms = otf::Forms { ligatures: vec![("fi".into(), "f_i".into())], ..Default::default() };
        assert!(!extended_text_map("", &forms).contains("f_i"));
    }

    #[test]
    fn forms_go_into_the_header() {
        let desc = "name X\nspacewidth 200\nligatures ff fi fl 0\n\nkernpairs\nA V -40\n\ncharset\nf\t300\t0\t102\tf\t-- 0066\nfi\t500\t0\t140\tfi\t-- FB01\nf.t\t280\t0\t300\tf.t\nT_h.liga\t900\t0\t301\tT_h.liga\n:a\t400\t0\t228\tadieresis\t-- 00E4\nf.x\t290\t0\t302\tf.x\n";
        let forms = otf::Forms {
            ligatures: vec![("fi".into(), "fi".into()), ("Th".into(), "T_h.liga".into()), ("Qu".into(), "Q_u".into())],
            before: vec![('f', 't', "f.t".into()), ('f', '\u{e4}', "f.x".into())],
            oldstyle: vec![],
        };
        let out = apply_forms(desc, &forms);
        assert!(out.contains("spacewidth 200\nligatures fi 0\n# the font's"), "{out}");
        assert!(out.contains("matoligature T h T_h.liga\nmatobefore f t f.t\nmatobefore f u00E4 f.x\n\nkernpairs\n"), "{out}");
        // a glyph the description lacks: left out
        assert!(!out.contains("Q_u"));
    }

    #[test]
    fn download_entries_are_replaced_or_added() {
        let d = std::env::temp_dir().join(format!("mato-download-test-{}", std::process::id()));
        fs::write(&d, "\tA-Regular\t/old/AR.pfa\n").unwrap();
        set_download(&d, "A-Regular", Path::new("/new/AR.pfa"), &mut |_| {}).unwrap();
        set_download(&d, "B-Bold", Path::new("/new/BB.pfa"), &mut |_| {}).unwrap();
        assert_eq!(fs::read_to_string(&d).unwrap(), "\tA-Regular\t/new/AR.pfa\n\tB-Bold\t/new/BB.pfa\n");
        let _ = fs::remove_file(d);
    }
}
