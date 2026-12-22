//! A markdown file to its PDF (or its grout), in-process: what
//! `matogrout` does, for programs that link mato instead of running it
//! (the diary service). Fonts, hyphenation patterns and the PDF writer's
//! tables are kept for the life of the process (`grout::font`,
//! `grout::hyph`, `gropdf::fonts`) and read again when their files
//! change, so every document after the first skips reading them.
//!
//! A `Job` touches no process-wide state: several may run at once on
//! different threads.
use std::fs;

use crate::config::Config;
use crate::css::{self, Sheet};
use crate::render::grout;
use crate::{create_default_chain, transform, Render};

#[derive(Debug, Clone, Default)]
pub struct Job {
    /// the markdown file
    pub input: String,
    /// the PDF to write; None: the grout is returned instead
    pub pdf_out: Option<String>,
    /// style sheets, each a built-in style's name or a file, the later on
    /// top of the earlier. Empty: `style.css` next to the input, else
    /// ~/.config/mato/style.css, else mato's defaults
    pub styles: Vec<String>,
    /// mato's defaults, whatever files there are
    pub no_style: bool,
    /// `en` or `de`, whatever the style sheet says
    pub lang: Option<String>,
    /// the typography debug view: None off, Some(false) on, Some(true)
    /// with kerns (`grout::typo_from_env` reads MATO_DEBUG_TYPO)
    pub typo: Option<bool>,
}

#[derive(Debug, Default)]
pub struct Output {
    /// the grout, when there was no `pdf_out`
    pub grout: Option<String>,
    /// warnings about the style sheet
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

    /// sets the document; a panic in mato (a broken image, a bug) comes
    /// back as an error, so that it does not end a program that links mato
    pub fn run(&self) -> Result<Output, String> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.set())).unwrap_or_else(|p| {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "unknown panic".into());
            Err(format!("{}: {msg}", self.input))
        })
    }

    /// the page setup from the style sheets
    pub fn setup(&self) -> Result<css::Setup, String> {
        let lang = self.lang.as_deref();
        if !self.styles.is_empty() {
            let sheets: Vec<Sheet> = self.styles.iter().map(|s| Sheet::named(s)).collect::<Result<_, _>>()?;
            return css::read(&sheets, lang);
        }
        if self.no_style {
            return css::read(&[], lang);
        }
        if let Some(p) = crate::locate(&self.input, "style.css") {
            return css::read(&[Sheet::file(&p)?], lang);
        }
        // what mato read before it had style sheets
        if let Some(p) = crate::locate(&self.input, "preamble.mom") {
            let mom = fs::read_to_string(&p).map_err(|e| format!("cannot read '{}': {e}", p.display()))?;
            let mut setup: css::Setup = grout::preamble::parse(&mom).into();
            setup.warnings.insert(0, format!("{0} is in the old format; 'mato styles convert {0} > style.css' makes a style sheet of it", p.display()));
            return Ok(setup);
        }
        css::read(&[], lang)
    }

    fn set(&self) -> Result<Output, String> {
        let mut result = Output::default();
        let mut config = Config::default();
        config.source_file = self.input.clone();
        let setup = self.setup()?;
        result.warnings = setup.warnings;
        config.lang = setup.lang;
        let style = setup.style;
        let mut chain = create_default_chain(&config, true);
        let mut renderer = grout::new(style)?;
        renderer.typo = self.typo;
        let typography = renderer.typography.clone();
        let mut render: Box<dyn Render + '_> = Box::new(renderer);
        let text = fs::read_to_string(&self.input).map_err(|e| format!("cannot read '{}': {e}", self.input))?;
        let out = transform(&mut render, &mut chain, &config, &text);
        result.typography = typography.take();

        let Some(pdf) = &self.pdf_out else {
            result.grout = Some(out);
            return Ok(result);
        };
        let opts = crate::gropdf::Options { font_dirs: crate::data::dirs(), log: crate::gropdf::Log::default() };
        let bytes = crate::gropdf::grout_to_pdf(out.as_bytes(), &opts)?;
        // write next to the target and rename, so a viewer watching the
        // PDF never reads half a file
        let tmp = format!("{pdf}.matogrout-tmp");
        fs::write(&tmp, bytes).map_err(|e| format!("cannot write '{tmp}': {e}"))?;
        fs::rename(&tmp, pdf).map_err(|e| format!("cannot write '{pdf}': {e}"))?;
        Ok(result)
    }
}
