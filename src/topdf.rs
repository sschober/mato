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
use crate::render::grout;
use crate::{create_default_chain, transform, Render};

#[derive(Debug, Clone, Default)]
pub struct Job {
    /// the markdown file
    pub input: String,
    /// the PDF to write; None: the grout is returned instead
    pub pdf_out: Option<String>,
    /// the page setup; None: `preamble.mom` next to the input, else
    /// ~/.config/mato/preamble.mom, else the diary's built-in setup
    pub preamble_file: Option<String>,
    /// the page setup itself (mom syntax), instead of any file; `mato
    /// --style` passes a style here
    pub preamble_text: Option<String>,
    pub no_preamble: bool,
    /// the setup when no preamble file is found (mom syntax, as a
    /// `preamble.mom`); None: the diary's (`grout::PageStyle::diary`).
    /// The `mato` program passes `NEUTRAL_PREAMBLE`
    pub default_preamble: Option<String>,
    /// the typography debug view: None off, Some(false) on, Some(true)
    /// with kerns (`grout::typo_from_env` reads MATO_DEBUG_TYPO)
    pub typo: Option<bool>,
}

#[derive(Debug, Default)]
pub struct Output {
    /// the grout, when there was no `pdf_out`
    pub grout: Option<String>,
    /// warnings about the preamble
    pub warnings: Vec<String>,
    /// the typography debug view's summary, one line each (empty when
    /// the view is off)
    pub typography: Vec<String>,
}

/// the page setup of the `mato` program when there is no `preamble.mom`:
/// A4, Alegreya with IBM Plex Mono for code (both downloaded by
/// `mato fonts install`), English hyphenation and quotes. (`matogrout` and the diary keep
/// the diary's A5 setup.) `--lang de` swaps the last two lines.
pub const NEUTRAL_PREAMBLE: &str = "\
.PAPER A4
.L_MARGIN 1.25i
.R_MARGIN 1.25i
.T_MARGIN 1i
.B_MARGIN 1i
.PT_SIZE 11
.AUTOLEAD 2
.CODE_FAMILY IBMPlexMono
.hla en
.hpf hyphen.en
";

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

    fn set(&self) -> Result<Output, String> {
        let mut result = Output::default();
        let mut config = Config::default();
        config.source_file = self.input.clone();
        config.lang = "den".into();
        config.skip_preamble = self.no_preamble;
        let mut text_preamble = match (&self.preamble_text, &self.preamble_file) {
            (Some(t), _) => t.clone(),
            (None, Some(f)) => fs::read_to_string(f).map_err(|e| format!("cannot read preamble '{f}': {e}"))?,
            (None, None) => crate::locate_and_load_preamble(&config, "preamble.mom", ""),
        };
        // `.STYLE NAME`: a built-in style, changed by the lines after it
        text_preamble = crate::styles::expand(&text_preamble)?;
        if text_preamble.trim().is_empty() && !self.no_preamble {
            if let Some(d) = &self.default_preamble {
                text_preamble = d.clone();
            }
        }
        let style = if text_preamble.trim().is_empty() {
            grout::PageStyle::diary()
        } else {
            let setup = grout::preamble::parse(&text_preamble);
            result.warnings.extend(setup.warnings.iter().map(|w| w.to_string()));
            if let Some(l) = setup.lang {
                config.lang = l;
            }
            setup.style
        };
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
