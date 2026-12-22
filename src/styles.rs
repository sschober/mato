//! mato's page styles: style sheets (see `css`) compiled into the program.
//! `mato --style NAME` sets a document in one; a `style.css` can start
//! from one with `@import "NAME";` and change what it likes below it.
//!
//! Each style uses only fonts `mato fonts install` provides. Its first
//! line is a comment with its name and what it is for.

pub struct Style {
    pub name: &'static str,
    pub css: &'static str,
}

macro_rules! style {
    ($name:literal) => {
        Style { name: $name, css: include_str!(concat!("../styles/", $name, ".css")) }
    };
}

/// all styles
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
    style!("slides"),
];

impl Style {
    /// what the style is for (its first line, after the name)
    pub fn summary(&self) -> &'static str {
        let first = self.css.lines().next().unwrap_or("");
        let text = first.trim_start_matches("/*").trim_end_matches("*/").trim();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::{read, Sheet};

    #[test]
    fn every_style_reads_without_warnings() {
        for s in STYLES {
            let setup = read(&[Sheet::named(s.name).unwrap()], None).unwrap();
            assert!(setup.warnings.is_empty(), "{}: {:?}", s.name, setup.warnings);
            assert!(!s.summary().is_empty() && s.css.starts_with(&format!("/* {}: ", s.name)), "{}", s.name);
            assert_eq!(setup.lang, if s.name == "diary" { "den" } else { "en" });
        }
    }
}
