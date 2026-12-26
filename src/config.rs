use crate::lang::Lang;
use crate::typeset::PageStyle;
use std::rc::Rc;
use std::path::Path;

/// captures configuration parsed from command line arguments
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Config {
    /// source file that is to be processed
    pub source_file: String,
    /// should watch mode be activated?
    pub watch: bool,
    /// `//include` puts another file in; else it stays as it is written, as
    /// for `mato fmt`
    pub includes: bool,
    /// write a graphviz dot representation to a file?
    pub dump_dot_file: bool,
    /// language
    pub lang: String,
    /// the language the quotation marks are those of
    pub quotes: Lang,
    pub skip_preamble: bool,
    /// the web page's style sheet; None: the one next to the source
    pub css: Option<String>,
    pub citations: Citations,
    /// the page, where there is one: pictures that find no room as they
    /// want it are reported
    pub page: Option<PageRef>,
    pub numbering: Numbering,
    /// code in colors, unless a style sheet says `--code-colors: none`
    pub code_colors: bool,
    /// a web page's colors for code on a ground the style sheet gives it
    pub code_css: String,
    /// a web page loads the Justif script from a public server
    pub justif: bool,
}

/// the page a document is set on
#[derive(Debug, Clone)]
pub struct PageRef(pub Rc<PageStyle>);

/// (the same one, not one like it)
impl PartialEq for PageRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PageRef {}

/// how works are cited, `--citations` in a style sheet
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Citations {
    /// (Knuth 1984)
    #[default]
    AuthorYear,
    /// [1]
    Numbers,
    /// in a note at the foot of the page
    Footnotes,
    /// in a note in the right margin
    MarginNotes,
}

/// numbers for the headings, `--numbering` in a style sheet
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Numbering {
    #[default]
    None,
    /// "Chapter 1" above a heading, 1.1 below it; "Figure 1.1"
    Chapters,
    /// 1, 1.1
    Sections,
}

impl Citations {
    /// do the works stand in notes, which need no list?
    #[must_use]
    pub fn in_notes(self) -> bool {
        matches!(self, Citations::Footnotes | Citations::MarginNotes)
    }
}

impl Config {
    pub const fn default() -> Self {
        Config {
            source_file: String::new(),
            watch: false,
            includes: false,
            dump_dot_file: false,
            lang: String::new(),
            quotes: Lang::En,
            skip_preamble: false,
            css: None,
            citations: Citations::AuthorYear,
            page: None,
            numbering: Numbering::None,
            code_colors: true,
            code_css: String::new(),
            justif: false,
        }
    }

    /// create a configuration struct directly from `env::args.collect()`
    pub fn from(args: Vec<String>) -> Result<Config, std::io::Error> {
        let mut result = Self::default();
        result.lang = "den".to_string();
        if args.len() > 1 {
            for arg in args {
                match arg.as_str() {
                    "-w" => result.watch = true,
                    "-len" | "-l en" => result.lang = "en".to_string(),
                    "-" => result.source_file = String::new(),
                    _ => result.source_file = arg,
                }
            }
        }
        if !result.source_file.is_empty() && !Path::new(&result.source_file).exists() {
            eprintln!("Could not open source file: {}", result.source_file);
            std::process::exit(1);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::Config;
    #[test]
    fn empty_args() {
        let config = Config::from(vec![]).unwrap();
        assert_eq!(config.source_file, "");
    }
    #[test]
    fn many_args() {
        // test gets called in ./mato/ working directory
        let readme = format!(
            "{}/README.md",
            std::env::current_dir().unwrap().to_str().unwrap()
        );
        let config = Config::from(vec![
            "-w".to_string(),
            readme.to_string(),
        ])
        .unwrap();
        assert_eq!(config.source_file, readme);
        assert!(config.watch);
    }
}
