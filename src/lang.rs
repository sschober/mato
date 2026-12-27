//! the languages mato knows: its quotation marks and the words it adds to a
//! text. Another one needs a line in each of these, its common words
//! (`lang::guess`), its hyphenation patterns (`data/hyphen/`) and, where it has rules of its own for spaces, what
//! `process::french` is for French.

mod guess;

pub use guess::guess;

/// a language. Its name in a document or a style sheet is that of
/// [`Lang::code`], also with a country (`de-AT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    De,
    Fr,
    Es,
    It,
    Nl,
}

/// the names there are, for messages
pub const NAMES: &str = "en, de, fr, es, it or nl";

impl Lang {
    /// the language of that name; also mato's older ones, `den` and `det`
    #[must_use]
    pub fn of(name: &str) -> Option<Lang> {
        Some(match name.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase().as_str() {
            "en" => Lang::En,
            "de" | "den" | "det" => Lang::De,
            "fr" => Lang::Fr,
            "es" => Lang::Es,
            "it" => Lang::It,
            "nl" => Lang::Nl,
            _ => return None,
        })
    }

    #[must_use]
    pub fn code(self) -> &'static str {
        self.pick(["en", "de", "fr", "es", "it", "nl"])
    }

    /// the name of its hyphenation patterns, `hyphen.den`; also what
    /// `Config::lang` has
    #[must_use]
    pub fn patterns(self) -> &'static str {
        self.pick(["en", "den", "fr", "es", "it", "nl"])
    }

    /// all of them
    pub const ALL: [Lang; 6] = [Lang::En, Lang::De, Lang::Fr, Lang::Es, Lang::It, Lang::Nl];

    /// what is different from language to language, in the order of `ALL`
    #[must_use]
    pub fn pick(self, words: [&'static str; 6]) -> &'static str {
        words[self as usize]
    }

    /// what stands before and after a quotation
    #[must_use]
    pub fn quotes(self) -> (&'static str, &'static str) {
        match self {
            Lang::En | Lang::Nl => ("“", "”"),
            Lang::De => ("„", "“"),
            Lang::Fr => ("«\u{a0}", "\u{a0}»"),
            Lang::Es | Lang::It => ("«", "»"),
        }
    }

    /// ... and one within another
    #[must_use]
    pub fn inner_quotes(self) -> (&'static str, &'static str) {
        match self {
            Lang::En | Lang::Nl => ("‘", "’"),
            Lang::De => ("‚", "‘"),
            Lang::Fr | Lang::Es | Lang::It => ("“", "”"),
        }
    }

    /// what stands before and after a quotation that is in `depth` others
    #[must_use]
    pub fn quotes_at(self, depth: usize) -> (&'static str, &'static str) {
        if depth % 2 == 0 { self.quotes() } else { self.inner_quotes() }
    }

    /// what `'` is where it stands before or after a quotation
    #[must_use]
    pub fn single_quote(self, opens: bool) -> char {
        match (self, opens) {
            (Lang::De, true) => '‚',
            (Lang::De, false) | (_, true) => '‘',
            _ => '’',
        }
    }
}
