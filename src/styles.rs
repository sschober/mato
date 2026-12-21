//! mato's page styles: preambles (mom syntax, see `render::grout::preamble`)
//! compiled into the program. `mato --style NAME` sets a document in one;
//! a `preamble.mom` can start from one with `.STYLE NAME` and change what
//! it likes in the lines after it.
//!
//! Each style uses only fonts `mato fonts install` provides. Its first
//! line is a comment with its name and what it is for; its last two set
//! English hyphenation, which `--lang de` swaps for German (the diary
//! style is German).

pub struct Style {
    pub name: &'static str,
    pub preamble: &'static str,
}

macro_rules! style {
    ($name:literal) => {
        Style { name: $name, preamble: include_str!(concat!("../styles/", $name, ".mom")) }
    };
}

/// all styles, the default first
pub const STYLES: &[Style] = &[
    style!("classic"),
    style!("book"),
    style!("diary"),
    style!("modern"),
    style!("swiss"),
    style!("technical"),
    style!("editorial"),
    style!("letter"),
    style!("notes"),
];

impl Style {
    /// what the style is for (its first line, after the name)
    pub fn summary(&self) -> &'static str {
        let first = self.preamble.lines().next().unwrap_or("");
        let text = first.trim_start_matches(".\\\"").trim();
        text.split_once(':').map_or(text, |(_, s)| s.trim())
    }
}

pub fn get(name: &str) -> Option<&'static Style> {
    STYLES.iter().find(|s| s.name == name)
}

/// the names of all styles, for messages
pub fn names() -> String {
    STYLES.iter().map(|s| s.name).collect::<Vec<_>>().join(", ")
}

/// `text` with each `.STYLE NAME` line replaced by that style's preamble
pub fn expand(text: &str) -> Result<String, String> {
    if !text.lines().any(|l| l.trim_start().starts_with(".STYLE")) {
        return Ok(text.to_string());
    }
    let mut out = String::new();
    for line in text.lines() {
        let mut w = line.split_whitespace();
        if w.next() == Some(".STYLE") {
            let name = w.next().unwrap_or("");
            let st = get(name).ok_or_else(|| format!("preamble: no style '{name}' (there are {})", names()))?;
            out.push_str(st.preamble);
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    Ok(out)
}

/// `preamble` with German hyphenation and quotes instead of English
pub fn german(preamble: &str) -> String {
    preamble.replace(".hla en\n.hpf hyphen.en", ".hla den\n.hpf hyphen.den")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_reads_without_warnings() {
        for s in STYLES {
            let setup = crate::render::grout::preamble::parse(s.preamble);
            assert!(setup.warnings.is_empty(), "{}: {:?}", s.name, setup.warnings);
            assert!(!s.summary().is_empty(), "{}", s.name);
            assert!(s.name == "diary" || s.preamble.ends_with(".hla en\n.hpf hyphen.en\n"), "{}", s.name);
        }
    }

    #[test]
    fn a_preamble_starts_from_a_style() {
        let t = expand(".STYLE modern\n.PT_SIZE 12\n").unwrap();
        assert!(t.starts_with(get("modern").unwrap().preamble));
        let st = crate::render::grout::preamble::parse(&t).style;
        assert!(st.ragged);
        assert_eq!(st.size, 12 * crate::render::grout::PT);
        assert!(expand(".STYLE nosuch\n").is_err());
        assert_eq!(expand(".PT_SIZE 9\n").unwrap(), ".PT_SIZE 9\n");
    }
}
