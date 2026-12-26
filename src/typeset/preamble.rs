//! Reads the page setup mato had before its style sheets (`css`), a
//! `preamble.mom` of groff's mom macros: for `mato styles convert`, and for a document that still
//! has only such a file.
//!
//! Only the macros that matter for the layout are interpreted; known
//! macros without effect here are skipped quietly, anything else gives a
//! warning. Values not set in the preamble keep the diary defaults
//! (`PageStyle::diary()`), except the right margin: without `.PAGE` or
//! `.R_MARGIN` it is 1i on whatever paper the preamble chose.
use crate::lang::Lang;
use super::{Face, PageStyle, PT};
use crate::css::fit_line_height as adjust_lead;

/// basic units per inch
const INCH: f64 = 72_000.0;

/// a length like `5.8i`, `1.5m`, `4P`, `11` (in `default` units)
pub(super) fn length(s: &str, default: char, size: i32) -> Option<i32> {
    let s = s.trim();
    let (num, unit) = match s.chars().last()? {
        c if c.is_ascii_alphabetic() => (&s[..s.len() - 1], c),
        _ => (s, default),
    };
    let v: f64 = num.parse().ok()?;
    let per = match unit {
        'i' => INCH,
        'c' => INCH / 2.54,
        'p' => f64::from(PT),
        'P' => 12.0 * f64::from(PT),
        'm' => f64::from(size),
        'n' => f64::from(size) / 2.0,
        'u' => 1.0,
        _ => return None,
    };
    Some((v * per).round() as i32)
}

/// mom's PAPER names, in points
fn paper(name: &str) -> Option<(i32, i32)> {
    let (w, h) = match name.to_ascii_uppercase().as_str() {
        "LETTER" => (612.0, 792.0),
        "LEGAL" => (612.0, 1008.0),
        "STATEMENT" => (396.0, 612.0),
        "TABLOID" => (792.0, 1224.0),
        "LEDGER" => (1224.0, 792.0),
        "FOLIO" => (612.0, 936.0),
        "QUARTO" => (610.0, 780.0),
        "10X14" => (720.0, 1008.0),
        "EXECUTIVE" => (522.0, 756.0),
        "A3" => (842.0, 1190.0),
        "A4" => (595.0, 842.0),
        "A5" => (421.0, 595.0),
        "B4" => (709.0, 1002.0),
        "B5" => (501.0, 709.0),
        _ => return None,
    };
    Some(((w * 1000.0) as i32, (h * 1000.0) as i32))
}

fn face(name: &str) -> Option<Face> {
    Some(match name {
        "R" | "ROMAN" => Face::R,
        "I" | "ITALIC" => Face::I,
        "B" | "BOLD" => Face::B,
        "BI" | "BOLDITALIC" => Face::BI,
        _ => return None,
    })
}

/// a `+n`/`-n` size change in points (`SIZE`)
fn delta(s: &str) -> Option<i32> {
    length(s.trim_start_matches('+'), 'p', 0)
}

/// what a preamble sets, applied to the diary defaults
pub struct Setup {
    pub style: PageStyle,
    /// the lead before it is fitted to the page
    pub lead: i32,
    /// mato's hyphenation language (`.hla`), if set
    pub lang: Option<String>,
    pub warnings: Vec<String>,
}

impl From<Setup> for crate::css::Setup {
    fn from(s: Setup) -> Self {
        crate::css::Setup { style: s.style, line_height: s.lead, lang: s.lang.unwrap_or_else(|| "den".into()), citations: crate::config::Citations::AuthorYear, numbering: crate::config::Numbering::None, code_colors: true, warnings: s.warnings }
    }
}

pub fn parse(text: &str) -> Setup {
    let mut st = PageStyle::diary();
    let mut lang = None;
    let mut quotes: Option<bool> = None;
    let mut warnings = Vec::new();
    // right margin as given, applied at the end; None = line length set
    let mut right: Option<i32> = Some(72_000);
    let mut ll = st.line_length();
    let mut autolead: Option<i32> = Some(2 * PT);
    let mut lead: Option<i32> = None;
    // `.PARA_SPACE`: in lines, or a length turned into lines at the end
    let mut para_space: Option<Result<f64, i32>> = None;
    for (no, raw) in text.lines().enumerate() {
        let line = raw.split("\\\"").next().unwrap_or("").trim();
        let Some(rest) = line.strip_prefix('.').or_else(|| line.strip_prefix('\'')) else {
            continue;
        };
        let args = words(rest);
        let Some((mac, a)) = args.split_first() else {
            continue;
        };
        let a: Vec<&str> = a.iter().map(String::as_str).collect();
        let size = st.size;
        let len = |i: usize, unit: char| a.get(i).and_then(|v| length(v, unit, size));
        let mut bad = || warnings.push(format!("preamble line {}: cannot read '{line}'", no + 1));
        match mac.as_str() {
            "PAPER" => match a.first().and_then(|n| paper(n)) {
                Some((w, h)) => (st.paper_width, st.paper_height) = (w, h),
                None => bad(),
            },
            "PAGEWIDTH" => match len(0, 'i') {
                Some(w) => st.paper_width = w,
                None => bad(),
            },
            "PAGELENGTH" => match len(0, 'i') {
                Some(h) => st.paper_height = h,
                None => bad(),
            },
            "PAGE" => {
                // .PAGE width length left right top bottom
                let v: Vec<Option<i32>> = (0..6).map(|i| len(i, 'i')).collect();
                if a.is_empty() || v.iter().take(a.len()).any(Option::is_none) {
                    bad();
                    continue;
                }
                if let Some(w) = v[0] {
                    st.paper_width = w;
                }
                if let Some(h) = v[1] {
                    st.paper_height = h;
                }
                if let Some(l) = v[2] {
                    st.left = l;
                }
                if let Some(r) = v[3] {
                    ll = st.paper_width - st.left - r;
                    right = None;
                }
                if let Some(t) = v[4] {
                    st.top = t;
                }
                if let Some(b) = v[5] {
                    st.bottom = b;
                }
            }
            "L_MARGIN" => match len(0, 'i') {
                Some(l) => {
                    if right.is_none() {
                        // the right margin stays: the line gets shorter
                        ll -= l - st.left;
                    }
                    st.left = l;
                }
                None => bad(),
            },
            "R_MARGIN" => match len(0, 'i') {
                Some(r) => {
                    ll = st.paper_width - st.left - r;
                    right = None;
                }
                None => bad(),
            },
            "LINE_LENGTH" | "LL" => match len(0, 'i') {
                Some(l) => {
                    ll = l;
                    right = None;
                }
                None => bad(),
            },
            "T_MARGIN" => match len(0, 'i') {
                Some(t) => st.top = t,
                None => bad(),
            },
            "B_MARGIN" => match len(0, 'i') {
                Some(b) => st.bottom = b,
                None => bad(),
            },
            "FAMILY" | "FAM" | "DOC_FAMILY" => match a.first() {
                Some(f) => st.family = f.to_string(),
                None => bad(),
            },
            "PT_SIZE" | "PS" => match len(0, 'p') {
                Some(s) if s > 0 => st.size = s,
                _ => bad(),
            },
            "AUTOLEAD" => match len(0, 'p') {
                Some(v) => {
                    autolead = Some(v);
                    lead = None;
                }
                None => bad(),
            },
            "LS" | "DOC_LEAD" => match len(0, 'p') {
                Some(v) => {
                    lead = Some(v);
                    autolead = None;
                }
                None => bad(),
            },
            "PARA_INDENT" => match len(0, 'i') {
                Some(v) => st.para_indent = v,
                None => bad(),
            },
            "CODE_FAMILY" => match a.first() {
                Some(f) => st.code_font = format!("{f}R"),
                None => bad(),
            },
            "CODE_FONT" => match a.first() {
                Some(f) => st.code_font = f.to_string(),
                None => bad(),
            },
            "CODE_SIZE" => match a
                .first()
                .and_then(|v| v.trim_end_matches('%').parse::<i32>().ok())
            {
                Some(p) if p > 0 => st.code_size = p,
                _ => bad(),
            },
            "MN_INIT" => {
                let mut i = 0;
                while i < a.len() {
                    let v = a.get(i + 1).copied();
                    match a[i] {
                        "FONTSTYLE" => match v {
                            // the face's name before 0.3
                            Some("GrenzeGothisch") => st.note_font = "GrenzeGothischR".into(),
                            Some(f) => st.note_font = f.to_string(),
                            None => bad(),
                        },
                        "FAMILY" => match v {
                            Some(f) => st.note_font = format!("{f}R"),
                            None => bad(),
                        },
                        "SIZE" => match v.and_then(delta) {
                            Some(d) => st.note_size = d,
                            None => bad(),
                        },
                        "L_WIDTH" | "R_WIDTH" => match v.and_then(|v| length(v, 'i', size)) {
                            Some(w) => st.note_width = w,
                            None => bad(),
                        },
                        "GUTTER" | "L_GUTTER" | "R_GUTTER" => {
                            match v.and_then(|v| length(v, 'i', size)) {
                                Some(g) => st.note_gutter = g,
                                None => bad(),
                            }
                        }
                        // flags and settings without a value we use
                        "SYMMETRIC" | "RAGGED" | "QUAD" | "LEFT" | "RIGHT" | "JUSTIFY" => {
                            i += 1;
                            continue;
                        }
                        _ => {}
                    }
                    i += 2;
                }
            }
            "HEADING_STYLE" => {
                // (level n here is mato's n-1)
                let Some(level) = a
                    .first()
                    .and_then(|n| n.parse::<usize>().ok())
                    .filter(|n| (1..=3).contains(n))
                else {
                    bad();
                    continue;
                };
                let h = level - 1;
                let mut i = 1;
                while i < a.len() {
                    match a[i] {
                        "CAPS" => st.headings[h].caps = true,
                        // without capitals no letter spacing either (the diary's second
                        // level spaces its capitals)
                        "NO_CAPS" => {
                            st.headings[h].caps = false;
                            st.headings[h].tracking = 0;
                        }
                        "FONT" => {
                            match a.get(i + 1).and_then(|f| face(f)) {
                                Some(f) => st.headings[h].face = f,
                                None => bad(),
                            }
                            i += 1;
                        }
                        "SIZE" => {
                            match a.get(i + 1).and_then(|v| delta(v)) {
                                Some(d) => st.headings[h].size = d,
                                None => bad(),
                            }
                            i += 1;
                        }
                        "FAMILY" => {
                            match a.get(i + 1) {
                                Some(f) => st.headings[h].family = Some(f.to_string()),
                                None => bad(),
                            }
                            i += 1;
                        }
                        "COLOR" | "COLOUR" => {
                            let c = a.get(i + 1).and_then(|v| v.strip_prefix('#').map_or_else(|| st.color(v), rgb));
                            match c {
                                Some(c) => st.headings[h].color = Some(c),
                                None => bad(),
                            }
                            i += 1;
                        }
                        "SPACE_BEFORE" | "SPACE_AFTER" => {
                            match a.get(i + 1).and_then(|v| grid_lines(v)) {
                                Some(n) if a[i] == "SPACE_BEFORE" => st.headings[h].space_before = Some(n),
                                Some(n) => st.headings[h].space_after = n,
                                None => bad(),
                            }
                            i += 1;
                        }
                        "RULE" => st.headings[h].rule = true,
                        "NO_RULE" => st.headings[h].rule = false,
                        // keywords with one value and no effect here
                        "NEEDS" | "QUAD" | "BASELINE_ADJUST" => i += 1,
                        _ => {}
                    }
                    i += 1;
                }
            }
            "NEWCOLOR" => {
                // .NEWCOLOR name RGB #rrggbb (or just #rrggbb)
                let hex = a
                    .iter()
                    .find(|v| v.starts_with('#'))
                    .map(|v| v.trim_start_matches('#'));
                match (a.first(), hex.and_then(rgb)) {
                    (Some(n), Some(c)) => {
                        st.colors.retain(|(k, _)| k != n);
                        st.colors.push((n.to_string(), c));
                    }
                    _ => bad(),
                }
            }
            "PDF_LINK_COLOR" => {
                // .PDF_LINK_COLOR r g b (decimal 0..1), a color name or #rrggbb
                let dec: Vec<f64> = a.iter().filter_map(|v| v.parse().ok()).collect();
                let c = match (a.len(), dec.as_slice()) {
                    (3, [r, g, b]) => {
                        // 0.3 gives 19660, 0.9 gives 58982
                        let u = |v: &f64| (v.clamp(0.0, 1.0) * 65536.0).min(65535.0) as u16;
                        Some((u(r), u(g), u(b)))
                    }
                    (1, _) => a[0].strip_prefix('#').map_or_else(|| st.color(a[0]), rgb),
                    _ => None,
                };
                match c {
                    Some(c) => st.link_color = c,
                    None => bad(),
                }
            }
            // L(EFT) sets ragged right, J(USTIFY) justified; there is no
            // centred or flush right text
            "QUAD" => match a.first().map(|q| q.to_ascii_uppercase()) {
                Some(q) if q.starts_with('L') => st.ragged = true,
                Some(q) if q.starts_with('J') => st.ragged = false,
                Some(_) => {}
                None => bad(),
            },
            "JUSTIFY" => st.ragged = false,
            // space between paragraphs: a blank line, or as given (whole
            // lines: every line stays on the baseline grid)
            "PARA_SPACE" => match a.first() {
                None => para_space = Some(Ok(1.0)),
                Some(v) => match grid_lines(v).map(|n| Ok(f64::from(n))).or_else(|| len(0, 'p').map(Err)) {
                    Some(x) => para_space = Some(x),
                    None => bad(),
                },
            },
            "hla" => lang = a.first().map(|s| s.to_string()),
            // DE / DEG / ... ; ON or EN for English quotes
            "SMARTQUOTES" => quotes = Some(a.first().is_some_and(|q| q.to_ascii_uppercase().starts_with("DE"))),
            "hpf" => st.hyphenation_file = a.first().map(|s| s.to_string()),
            // no effect on the layout (or it is like this anyway)
            "PRINTSTYLE"
            | "HEADER_RULE"
            | "HEADERS"
            | "FOOTERS"
            | "CAPTIONS"
            | "LABELS"
            | "SOURCES"
            | "FOOTNOTE_MARKER_STYLE"
            | "DOC_LEAD_ADJUST"
            | "hym"
            | "hy"
            | "hys"
            | "hlm"
            | "ss"
            | "KERN"
            | "LIGATURES"
            | "PAGINATE"
            | "PAGENUM_STYLE"
            | "COLOR"
            | "XCOLOR"
            | "nr"
            | "ds"
            | "fam"
            | "ft" => {}
            _ => warnings.push(format!(
                "preamble line {}: .{mac} is not supported, ignored",
                no + 1
            )),
        }
    }
    if let Some(r) = right {
        ll = st.paper_width - st.left - r;
    }
    st.right = st.paper_width - st.left - ll;
    let base = lead.unwrap_or_else(|| st.size + autolead.unwrap_or(2 * PT));
    st.leading = adjust_lead(base, st.paper_height, st.top, st.bottom);
    st.para_space = match para_space {
        None => 0,
        Some(Ok(n)) => n as i32,
        // at least a line for any space at all
        Some(Err(len)) => ((f64::from(len) / f64::from(st.leading)).round() as i32).max(i32::from(len > 0)),
    };
    if st.line_length() <= 0 {
        warnings.push("preamble: margins leave no room for text, using the defaults".into());
        let d = PageStyle::diary();
        (st.left, st.right) = (d.left, d.right);
    }
    st.quotes = if quotes.unwrap_or_else(|| lang.as_deref().is_none_or(|l| l.starts_with("de"))) { Lang::De } else { Lang::En };
    Setup {
        style: st,
        lead: base,
        lang,
        warnings,
    }
}

/// a number of grid lines: `2`, `1v`, `0.5v` (rounded, at least one
/// when not zero)
fn grid_lines(s: &str) -> Option<i32> {
    let v: f64 = s.strip_suffix('v').unwrap_or(s).parse().ok()?;
    if v < 0.0 {
        return None;
    }
    Some((v.round() as i32).max(i32::from(v > 0.0)))
}

fn rgb(hex: &str) -> Option<(u16, u16, u16)> {
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let c = |i: usize| {
        u16::from_str_radix(&hex[i..i + 2], 16)
            .ok()
            .map(|v| v * 257)
    };
    Some((c(0)?, c(2)?, c(4)?))
}

/// split a request line into words; "double quotes" group
fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIARY: &str = r#".PRINTSTYLE TYPESET
.PAGE 5.8i 9i 1i 1i .75i .75i
.PAPER A5
.FAMILY Alegreya
.PT_SIZE 11
.AUTOLEAD 2
.HEADER_RULE OFF
.HEADING_STYLE 1 CAPS FONT R SIZE -1 NEEDS 4
.HEADING_STYLE 2 CAPS FONT B SIZE -4 NEEDS 4
.HEADING_STYLE 3 FONT I SIZE -1 NEEDS 4
.CODE_SIZE 80
.CODE_FAMILY IosevkaCurlySlab
.MN_INIT SYMMETRIC L_WIDTH 4P FONTSTYLE GrenzeGothisch SIZE -1
.PARA_INDENT 1.5m
.NEWCOLOR grey RGB #dddddd
.NEWCOLOR darkgrey RGB #888888
.NEWCOLOR lightgrey RGB #eeeeee
.NEWCOLOR mato_dark_red RGB #A62E44
.NEWCOLOR mdr RGB #A62E44
.NEWCOLOR mato_dark_blue RGB #127CA6
.NEWCOLOR mdb RGB #127CA6
.NEWCOLOR mato_dark_green RGB #86A614
.NEWCOLOR mdg RGB #86A614
.NEWCOLOR mato_dark_yellow RGB #D99518
.NEWCOLOR mdy RGB #D99518
.NEWCOLOR mato_dark_brown RGB #A67449
.CAPTIONS IMG FONT I SIZE -1 COLOR darkgrey QUAD CENTER
.LABELS IMG FONT I SIZE -1 COLOR darkgrey QUAD CENTER
.FOOTNOTE_MARKER_STYLE NUMBER
.hla den
.hpf hyphen.den
.hym 0
"#;

    #[test]
    fn diary_preamble_gives_the_diary_style() {
        let s = parse(DIARY);
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        let (got, want) = (s.style, PageStyle::diary());
        assert_eq!(format!("{got:?}"), format!("{want:?}"));
        assert_eq!(s.lang.as_deref(), Some("den"));
    }

    #[test]
    fn a4_with_other_fonts() {
        let s = parse(".PAPER A4\n.FAMILY Minion\n.PT_SIZE 10.5\n.CODE_FAMILY Iosevka\n.FOO bar\n")
            .style;
        assert_eq!((s.paper_width, s.paper_height), (595_000, 842_000));
        assert_eq!(s.line_length(), 595_000 - 2 * 72_000);
        assert_eq!(s.size, 10_500);
        assert_eq!(s.family, "Minion");
        assert_eq!(s.code_font, "IosevkaR");
        // 12.5pt lead stretched to fill the page
        assert!(s.leading > 12_500 && s.leading < 13_000, "{}", s.leading);
    }

    #[test]
    fn lengths_and_lead() {
        assert_eq!(length(".75i", 'i', 0), Some(54_000));
        assert_eq!(length("4P", 'i', 0), Some(48_000));
        assert_eq!(length("1.5m", 'i', 11_000), Some(16_500));
        assert_eq!(length("2c", 'i', 0), Some(56_693));
        assert_eq!(adjust_lead(13_000, 595_000, 54_000, 54_000), 13_167);
        assert_eq!(words("a \"b c\" d"), vec!["a", "b c", "d"]);
    }

    #[test]
    fn link_color() {
        assert_eq!(parse("").style.link_color, (0, 19660, 58982));
        assert_eq!(parse(".PDF_LINK_COLOR 0.0 0.3 0.9\n").style.link_color, (0, 19660, 58982));
        assert_eq!(parse(".PDF_LINK_COLOR #ff0000\n").style.link_color, (65535, 0, 0));
        assert_eq!(parse(".PDF_LINK_COLOR mdr\n").style.link_color, (42662, 11822, 17476));
        assert_eq!(parse(".PDF_LINK_COLOR nope\n").warnings.len(), 1);
    }

    #[test]
    fn smart_quotes() {
        assert!(parse("").style.quotes == Lang::De);
        assert!(parse(".hla den\n").style.quotes == Lang::De);
        assert!(parse(".hla en\n").style.quotes == Lang::En);
        assert!(parse(".hla den\n.SMARTQUOTES EN\n").style.quotes == Lang::En);
        assert!(parse(".hla en\n.SMARTQUOTES DE\n").style.quotes == Lang::De);
    }

    #[test]
    fn modern_settings() {
        let s = parse(".QUAD LEFT\n.PARA_SPACE\n.NEWCOLOR accent RGB #B0412E\n\
                       .HEADING_STYLE 1 FAMILY IBMPlexSans FONT B SIZE +8 NO_RULE SPACE_BEFORE 2 SPACE_AFTER 1v COLOR accent\n\
                       .HEADING_STYLE 2 COLOR #102030 NO_CAPS\n");
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        let st = s.style;
        assert!(st.ragged);
        assert_eq!(st.para_space, 1);
        let h = &st.headings[0];
        assert_eq!(h.family.as_deref(), Some("IBMPlexSans"));
        assert_eq!((h.face, h.size, h.rule), (Face::B, 8 * PT, false));
        assert_eq!((h.space_before, h.space_after), (Some(2), 1));
        assert_eq!(h.color, Some((0xB0 * 257, 0x41 * 257, 0x2E * 257)));
        assert_eq!(st.headings[1].color, Some((0x10 * 257, 0x20 * 257, 0x30 * 257)));
        assert!(!st.headings[1].caps);
        // the diary's: justified, no paragraph space, a rule under the date
        let d = parse(".QUAD JUSTIFY\n.PARA_SPACE 0\n").style;
        assert!(!d.ragged && d.para_space == 0 && d.headings[0].rule);
        // a length becomes whole grid lines
        assert_eq!(parse(".PT_SIZE 10\n.AUTOLEAD 2\n.PARA_SPACE 6p\n").style.para_space, 1);
    }

    #[test]
    fn unknown_macros_warn() {
        let s = parse(".PAPER A4\n.FOO bar\n.PAGE x\n");
        assert_eq!(s.warnings.len(), 2, "{:?}", s.warnings);
    }
}
