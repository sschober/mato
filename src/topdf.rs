//! A markdown file to its PDF or its HTML, in-process: what the program
//! `mato` does, for programs that link it instead of running it. Fonts and
//! hyphenation patterns are kept for the life of the process and read
//! again when their files change, so every document after the first skips
//! reading them.
//!
//! A `Job` touches no process-wide state: several may run at once on
//! different threads.
use std::fs;
use std::path::PathBuf;

use crate::lang::Lang;
use crate::config::Config;
use crate::css::{self, Sheet};
use crate::render::html;
use crate::{create_default_chain, create_html_chain, pdf, prepare_quietly, transform, typeset, Render};

#[derive(Debug, Clone, Default)]
pub struct Job {
    /// the markdown file
    pub input: String,
    /// the PDF to write; None: it is returned (`Output::pdf`)
    pub pdf_out: Option<String>,
    /// style sheets, each a built-in style's name or a file, the later on
    /// top of the earlier. Empty: `style.css` next to the input, else
    /// ~/.config/mato/style.css, else mato's defaults
    pub styles: Vec<String>,
    /// mato's defaults, whatever files there are
    pub no_style: bool,
    /// `en` or `de`, whatever the style sheet says
    pub lang: Option<String>,
    /// photos with no more pixels to the inch than these (0: with all),
    /// whatever the style sheet says
    pub image_dpi: Option<u32>,
    /// the typography debug view: None off, Some(false) on, Some(true)
    /// with kerns (`typeset::typo_from_env` reads MATO_DEBUG_TYPO)
    pub typo: Option<bool>,
    /// the web page loads the Justif script for better lines; else it loads
    /// nothing from elsewhere
    pub justif: bool,
    /// the program ends after this one: the PDF's parts are left for the system
    /// to clear away, which is quicker than giving their memory back
    pub last: bool,
}

#[derive(Debug, Default)]
pub struct Output {
    /// the PDF, when there was no `pdf_out`
    pub pdf: Option<Vec<u8>>,
    /// what is odd about the document, `file:line:column: warning: ...`
    pub problems: Vec<String>,
    /// warnings: about the style sheet, characters a font does not have,
    /// pictures that cannot be embedded
    pub warnings: Vec<String>,
    /// the typography debug view's summary, one line each (empty when
    /// the view is off)
    pub typography: Vec<String>,
}

impl Job {
    /// a job for `input` writing `pdf`
    pub fn pdf(input: &str, pdf: &str) -> Job {
        Job { input: input.into(), pdf_out: Some(pdf.into()), ..Job::default() }
    }

    /// the typography debug view on (`kern`: pair kerns too) or off
    pub fn with_typo(mut self, typo: Option<bool>) -> Job {
        self.typo = typo;
        self
    }

    /// sets the document
    pub fn run(&self) -> Result<Output, String> {
        guarded(&self.input, || self.set())
    }

    /// the page setup from the style sheets
    /// (a `lang` in the document's meta data goes before the style's, `self.lang`
    /// before both)
    pub fn setup(&self) -> Result<css::Setup, String> {
        let text = if self.lang.is_none() || self.styles.is_empty() { self.text().unwrap_or_default() } else { String::new() };
        self.setup_of(&text)
    }

    /// the same for a document with this text
    pub fn setup_of(&self, text: &str) -> Result<css::Setup, String> {
        let own = if self.lang.is_none() { language(text) } else { None };
        let styled = self.styled(text);
        let job = styled.as_ref().unwrap_or(self);
        match own {
            // (`lint` says so)
            Some(Err(_)) => job.setup_in(None, text),
            Some(Ok(l)) => job.setup_in(Some(l), text),
            None => job.setup_in(self.lang.as_deref(), text),
        }
    }

    /// the job with the style the document names (`style: letter`, or a style
    /// sheet next to it), which counts unless there is one on the command line
    fn styled(&self, text: &str) -> Option<Job> {
        if !self.styles.is_empty() || self.no_style {
            return None;
        }
        let name = meta(text, "style")?;
        let style = if crate::styles::get(&name).is_some() {
            name
        } else if name.ends_with(".css") {
            crate::parent_dir(&self.input).join(name).to_string_lossy().into_owned()
        } else {
            // (`lint` says that there is none)
            return None;
        };
        Some(Job { styles: vec![style], ..self.clone() })
    }

    fn setup_in(&self, lang: Option<&str>, text: &str) -> Result<css::Setup, String> {
        if !self.styles.is_empty() {
            let sheets: Vec<Sheet> = self.styles.iter().map(|s| Sheet::named(s)).collect::<Result<_, _>>()?;
            return css::read_for(&sheets, lang, text);
        }
        if self.no_style {
            return css::read_for(&[], lang, text);
        }
        if let Some(p) = crate::locate(&self.input, "style.css") {
            return css::read_for(&[Sheet::file(&p)?], lang, text);
        }
        // what mato read before it had style sheets
        if let Some(p) = crate::locate(&self.input, "preamble.mom") {
            let mom = fs::read_to_string(&p).map_err(|e| format!("cannot read '{}': {e}", p.display()))?;
            let mut setup: css::Setup = typeset::preamble::parse(&mom).into();
            setup.warnings.insert(0, format!("{0} is in the old format; 'mato styles convert {0} > style.css' makes a style sheet of it", p.display()));
            return Ok(setup);
        }
        css::read_for(&[], lang, text)
    }

    /// the document's pages as pictures for a browser
    pub fn preview(&self, by: &mut crate::preview::Previewer) -> Result<(crate::preview::Preview, Output), String> {
        guarded(&self.input, || {
            let mut result = Output::default();
            let (doc, _) = self.typeset(&mut result)?;
            result.warnings = join_missing(std::mem::take(&mut result.warnings));
            Ok((by.preview(&doc), result))
        })
    }

    /// the document with everything in its place, and what set it; what is odd
    /// about it goes into `result`
    fn typeset(&self, result: &mut Output) -> Result<(typeset::Document, typeset::Renderer), String> {
        let mut config = Config::default();
        config.source_file = self.input.clone();
        config.includes = true;
        let setup = self.setup()?;
        result.warnings = setup.warnings;
        let lang = Lang::of(&setup.lang).map_or_else(|| setup.lang.clone(), |l| l.code().to_string());
        config.lang = setup.lang;
        config.citations = setup.citations;
        config.numbering = setup.numbering;
        config.quotes = setup.style.quotes;
        let mut style = setup.style;
        style.image_dpi = self.image_dpi.unwrap_or(style.image_dpi);
        config.page = Some(crate::config::PageRef(std::rc::Rc::new(style.clone())));
        let mut typesetter = typeset::new(style)?;
        typesetter.typo = self.typo;
        let text = self.text()?;
        let (tree, problems) = prepare_quietly(&mut create_default_chain(&config, true), &config, &text);
        result.problems = problems;
        let mut doc = typesetter.typeset(&tree);
        if !lang.is_empty() {
            doc.lang = lang;
        }
        if self.last {
            std::mem::forget(tree);
        } else {
            tree.dispose();
        }
        result.typography = typesetter.typography.take();
        result.warnings.append(&mut typesetter.warnings);
        Ok((doc, typesetter))
    }

    fn set(&self) -> Result<Output, String> {
        let mut result = Output::default();
        let (doc, typesetter) = self.typeset(&mut result)?;
        let (bytes, warnings) = if self.last { pdf::write_last(&doc)? } else { pdf::write(&doc)? };
        if self.last {
            std::mem::forget((doc, typesetter));
        }
        result.warnings.extend(warnings);
        result.warnings = join_missing(result.warnings);

        let Some(out) = &self.pdf_out else {
            result.pdf = Some(bytes);
            return Ok(result);
        };
        // write next to the target and rename, so a viewer watching the
        // PDF never reads half a file
        let tmp = format!("{out}.mato-tmp");
        fs::write(&tmp, bytes).map_err(|e| format!("cannot write '{tmp}': {e}"))?;
        fs::rename(&tmp, out).map_err(|e| format!("cannot write '{out}': {e}"))?;
        Ok(result)
    }

    /// the files the document is made of: its text, which is the first,
    /// the files it includes, those of the works it cites, and its style sheets
    #[must_use]
    pub fn sources(&self) -> Vec<String> {
        let mut all = vec![self.input.clone()];
        let text = self.text();
        let styled = text.as_ref().ok().and_then(|t| self.styled(t));
        let styles = &styled.as_ref().unwrap_or(self).styles;
        if let Ok(text) = text {
            let crate::parser::Parsed { mut tree, included, .. } = crate::parser::Parser::parse_file(&text, &self.input);
            for file in included {
                if !all.contains(&file.path) {
                    all.push(file.path);
                }
            }
            all.extend(crate::process::bibliography::files(&mut tree, &self.input).into_iter().map(|p| p.to_string_lossy().into_owned()));
            tree.dispose();
        }
        let sheets: Vec<PathBuf> = if !styles.is_empty() {
            styles.iter().filter(|s| crate::styles::get(s).is_none()).map(PathBuf::from).collect()
        } else if self.no_style {
            Vec::new()
        } else {
            ["style.css", "preamble.mom"].iter().find_map(|n| crate::locate(&self.input, n)).into_iter().collect()
        };
        all.extend(css::files(sheets).into_iter().map(|p| p.to_string_lossy().into_owned()));
        all
    }

    /// the document as an e-book
    pub fn epub(&self) -> Result<crate::epub::Book, String> {
        let mut about = crate::epub::About { source: self.input.clone(), ..Default::default() };
        let tree = crate::parser::Parser::parse(&self.text()?);
        for (key, value) in crate::typeset::meta_data(&tree) {
            let value = Some(value.trim().trim_matches(['"', '\'']).to_string()).filter(|v| !v.is_empty());
            match key.as_str() {
                "title" => about.title = value,
                "author" => about.author = value,
                "cover" => about.cover = value,
                _ => {}
            }
        }
        tree.dispose();
        let setup = self.setup()?;
        about.lang = Lang::of(&setup.lang).map_or(setup.lang, |l| l.code().to_string());
        for s in &self.styles {
            about.css.push_str(&css::inline_imports(&Sheet::named(s)?)?);
        }
        let modified = fs::metadata(&self.input).and_then(|m| m.modified()).ok();
        about.modified = modified.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let page = self.html()?;
        guarded(&self.input, || Ok(crate::epub::write(&page, &about)))
    }

    /// the document as a web page, with the style sheet next to it; in the
    /// language of its style unless `lang` says another
    pub fn html(&self) -> Result<String, String> {
        guarded(&self.input, || {
            let mut config = Config::default();
            config.source_file = self.input.clone();
            config.includes = true;
            let setup = self.setup()?;
            config.lang = setup.lang;
            config.quotes = setup.style.quotes;
            config.citations = setup.citations;
            config.numbering = setup.numbering;
            config.code_colors = setup.code_colors;
            if setup.style.code_background.is_some() {
                config.code_css = crate::highlight::page_css(css::dark_code(&setup.style));
            }
            config.skip_preamble = self.no_style;
            config.justif = self.justif;
            let text = self.text()?;
            let styled = self.styled(&text);
            let styles = &styled.as_ref().unwrap_or(self).styles;
            if !styles.is_empty() {
                let css: Result<Vec<String>, String> = styles.iter().map(|s| css::inline_imports(&Sheet::named(s)?)).collect();
                config.css = Some(css?.join("\n"));
            }
            let mut render: Box<dyn Render + '_> = Box::new(html::new(&config));
            Ok(transform(&mut render, &mut create_html_chain(&config, true), &config, &text))
        })
    }

    fn text(&self) -> Result<String, String> {
        fs::read_to_string(&self.input).map_err(|e| format!("cannot read '{}': {e}", self.input))
    }
}

/// the language in the meta data at a text's beginning, `lang: de` (or
/// `de-AT`), as its `Lang::code`; Err: one that mato does not know
#[must_use]
pub fn language(text: &str) -> Option<Result<&'static str, String>> {
    let value = meta(text, "lang")?;
    Some(Lang::of(&value).map(Lang::code).ok_or(value))
}

/// the value of a key in the meta data at a text's beginning
fn meta(text: &str, key: &str) -> Option<String> {
    let head = text.strip_prefix("---")?;
    let block = &text[..3 + head.find("\n---")? + 4];
    let tree = crate::parser::Parser::parse(block);
    let value = typeset::meta_data(&tree).into_iter().find(|(k, _)| k == key).map(|(_, v)| v.trim().trim_matches(['"', '\'']).trim().to_string());
    tree.dispose();
    value.filter(|v| !v.is_empty())
}

/// what mato says to it
#[must_use]
pub fn unknown_language(l: &str) -> String {
    format!("lang: {}, not '{l}'", crate::lang::NAMES)
}

/// the characters one font does not have in one warning, not in one each:
/// a word in Hebrew would give half a dozen
fn join_missing(warnings: Vec<String>) -> Vec<String> {
    // "FONT has no C (U+XXXX), WHY: left out" (typeset::para)
    fn parts(w: &str) -> Option<(&str, &str, &str)> {
        let (font, rest) = w.split_once(" has no ")?;
        let (ch, why) = rest.split_once("), ")?;
        (ch.contains(" (U+") && why.ends_with("left out")).then_some((font, ch, why))
    }
    let mut out: Vec<String> = Vec::new();
    let mut groups: Vec<(usize, String, String, Vec<String>)> = Vec::new();
    for w in warnings {
        match parts(&w) {
            Some((font, ch, why)) => match groups.iter_mut().find(|g| g.1 == font && g.2 == why) {
                Some(g) => g.3.push(ch.into()),
                None => {
                    groups.push((out.len(), font.into(), why.into(), vec![ch.into()]));
                    out.push(w);
                }
            },
            None => out.push(w),
        }
    }
    for (at, font, why, chars) in groups.iter().filter(|g| g.3.len() > 1) {
        let chars: Vec<&str> = chars.iter().filter_map(|c| c.split(' ').next()).collect();
        out[*at] = format!("{font} has no {}, {why}", chars.join(" "));
    }
    out
}

/// runs `f`; a panic in mato (a broken image, a bug) comes back as an
/// error, so that it does not end a program that links mato
fn guarded<T>(input: &str, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| {
        let msg = p
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "unknown panic".into());
        Err(format!("{input}: {msg}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_characters_share_a_warning() {
        let w = |s: &str| s.to_string();
        let one = w("AlegreyaR has no ש (U+05E9), no other font either: left out");
        assert_eq!(join_missing(vec![one.clone()]), [one.clone()]);
        let all = join_missing(vec![w("image x.jpg: no such file, space left empty"), one, w("unknown color x"), w("AlegreyaR has no ל (U+05DC), no other font either: left out")]);
        assert_eq!(all, ["image x.jpg: no such file, space left empty", "AlegreyaR has no ש ל, no other font either: left out", "unknown color x"]);
    }

    #[test]
    fn language_of_the_document() {
        for (text, want) in [
            ("---\nlang: de\n---\nx", Some(Ok("de"))),
            ("---\ntitle: a\nLang: \"de-AT\"\n---\n", Some(Ok("de"))),
            ("---\nlang: en_GB\n---", Some(Ok("en"))),
            ("---\nlang: fr-CA\n---\n", Some(Ok("fr"))),
            ("---\nlang: xx\n---\n", Some(Err("xx".to_string()))),
            ("---\nlang:\n---\n", None),
            ("---\ntitle: a\n---\nlang: de\n", None),
            ("x\n\n---\nlang: de\n---\n", None),
            ("---\nlang: de\n", None),
            ("", None),
        ] {
            assert_eq!(language(text), want, "{text}");
        }
    }

    #[test]
    fn included_files_are_sources() {
        let dir = std::env::temp_dir().join(format!("mato-sources-{}", std::process::id()));
        fs::create_dir_all(dir.join("ch")).unwrap();
        let file = |n: &str, t: &str| fs::write(dir.join(n), t).unwrap();
        file("m.md", "//include ch/a.md\n\n//include ch/a.md\n");
        file("ch/a.md", "Text [@k].\n\n//include b.md\n");
        file("ch/b.md", "More.\n");
        file("references.bib", "");
        let job = Job { input: dir.join("m.md").to_string_lossy().into_owned(), no_style: true, ..Job::default() };
        let names: Vec<String> = job.sources().iter().map(|s| s.replace(&format!("{}/", dir.display()), "")).collect();
        assert_eq!(names, ["m.md", "ch/a.md", "ch/b.md", "references.bib"]);
        assert_eq!(job.html().unwrap().matches("More.").count(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_document_goes_before_its_style() {
        let dir = std::env::temp_dir().join(format!("mato-lang-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let md = dir.join("a.md");
        let job = |text: &str, lang: Option<&str>| {
            fs::write(&md, text).unwrap();
            Job { input: md.to_string_lossy().into_owned(), no_style: true, lang: lang.map(Into::into), ..Job::default() }.setup().unwrap()
        };
        let german = "---\nlang: de\n---\n";
        assert!(job(german, None).style.quotes == Lang::De);
        assert_eq!(job(german, Some("en")).lang, "en");
        let french = job("---\nlang: fr\n---\n", None);
        assert_eq!((french.lang.as_str(), french.style.quotes, french.warnings), ("fr", Lang::Fr, vec![]));
        // by its words, if nothing else says it
        let words = "Das ist ein Text, der nicht sagt, in welcher Sprache er ist, und die Wörter sagen es doch.";
        assert_eq!(job(words, None).style.quotes, Lang::De);
        assert_eq!(job(words, Some("en")).lang, "en");
        assert_eq!(job(&format!("---\nlang: fr\n---\n{words}"), None).lang, "fr");
        let other = job("---\nlang: xx\n---\n", None);
        assert_eq!((other.lang.as_str(), other.warnings), ("en", Vec::new()));
        fs::remove_dir_all(&dir).unwrap();
    }
}
