//! the languages mato knows: its quotation marks and the words it adds to a
//! text. Another one needs a line in each of these, its hyphenation patterns
//! (`data/hyphen/`) and, where it has rules of its own for spaces, what
//! `process::french` is for French.

/// a language. Its name in a document or a style sheet is that of
/// [`Lang::code`], also with a country (`de-AT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    De,
    Fr,
}

/// the names there are, for messages
pub const NAMES: &str = "en, de or fr";

impl Lang {
    /// the language of that name; also mato's older ones, `den` and `det`
    #[must_use]
    pub fn of(name: &str) -> Option<Lang> {
        Some(match name.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase().as_str() {
            "en" => Lang::En,
            "de" | "den" | "det" => Lang::De,
            "fr" => Lang::Fr,
            _ => return None,
        })
    }

    #[must_use]
    pub fn code(self) -> &'static str {
        self.pick("en", "de", "fr")
    }

    /// the name of its hyphenation patterns, `hyphen.den`; also what
    /// `Config::lang` has
    #[must_use]
    pub fn patterns(self) -> &'static str {
        self.pick("en", "den", "fr")
    }

    /// what is different from language to language
    #[must_use]
    pub fn pick(self, en: &'static str, de: &'static str, fr: &'static str) -> &'static str {
        match self {
            Lang::En => en,
            Lang::De => de,
            Lang::Fr => fr,
        }
    }

    /// what stands before and after a quotation
    #[must_use]
    pub fn quotes(self) -> (&'static str, &'static str) {
        match self {
            Lang::En => ("“", "”"),
            Lang::De => ("„", "“"),
            Lang::Fr => ("«\u{a0}", "\u{a0}»"),
        }
    }

    /// ... and one within another
    #[must_use]
    pub fn inner_quotes(self) -> (&'static str, &'static str) {
        match self {
            Lang::En => ("‘", "’"),
            Lang::De => ("‚", "‘"),
            Lang::Fr => ("“", "”"),
        }
    }
}
