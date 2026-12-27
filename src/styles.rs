//! mato's page styles: style sheets (see `css`) compiled into the program.
//! `mato --style NAME` sets a document in one; a `style.css` can start
//! from one with `@import "NAME";` and change what it likes below it.
//!
//! Each style uses only fonts `mato fonts install` provides. Its first
//! line is a comment with its name and what it is for.

pub struct Style {
    pub name: &'static str,
    pub css: &'static str,
    /// shown to users; `diary` is not: it is the page mato started with,
    /// and the tutorial's
    pub listed: bool,
}

macro_rules! style {
    ($name:literal, $listed:literal) => {
        Style { name: $name, css: include_str!(concat!("../styles/", $name, ".css")), listed: $listed }
    };
}

/// all styles
pub const STYLES: &[Style] = &[
    style!("classic", true),
    style!("book", true),
    style!("modern", true),
    style!("letter", true),
    style!("slides", true),
    style!("diary", false),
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

/// the styles to choose from
pub fn listed() -> impl Iterator<Item = &'static Style> {
    STYLES.iter().filter(|s| s.listed)
}

/// styles there were before 0.11, and the nearest there is
const GONE: [(&str, &str); 4] = [("notes", "modern"), ("swiss", "modern"), ("technical", "modern"), ("editorial", "classic")];

/// what to say about a name that is no style and no file
pub fn unknown(name: &str) -> String {
    match GONE.iter().find(|(old, _)| *old == name) {
        Some((_, new)) => format!("the style '{name}' is gone since mato 0.11, '{new}' comes nearest"),
        None => format!("no style '{name}': neither a file nor one of {}{}", names(), crate::suggest::hint(name, listed().map(|s| s.name))),
    }
}

/// the names of the styles to choose from, for messages
pub fn names() -> String {
    listed().map(|s| s.name).collect::<Vec<_>>().join(", ")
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

    #[test]
    fn styles_that_are_gone_name_another() {
        for (old, new) in GONE {
            assert!(get(old).is_none() && get(new).is_some_and(|s| s.listed));
            assert!(Sheet::named(old).unwrap_err().contains(new));
        }
        assert!(get("diary").is_some() && !names().contains("diary"));
    }
}
