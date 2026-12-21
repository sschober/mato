use std::env;

use mato::{
    config::Config, create_default_chain, die, establish_log_level, mato_dbg, mato_trc, opt_flag,
    opt_val, opts, process::chain::Chain, render::groff, Render,
};

/// command close to groffs idea, which renders output to
/// standard out and is configured via `-T<device>`, with
/// a default of `mom`.
fn main() -> std::io::Result<()> {
    cli(std::env::args().collect())
}

/// the program with its arguments (`argv[0]` is the program name);
/// `mato` calls it for its subcommand
pub fn cli(argv: Vec<String>) -> std::io::Result<()> {
    let mut config = Config::default();
    let mut p = opts::Parser::new();
    let opt_dump_dot_file = p.add_opt(opt_flag!(
        "X",
        "dump-dot-file",
        "Write graphviz dot representation of parse tree to file."
    ));
    let opt_lang = p.add_opt(opt_val!("l", "lang", "Set document language.", "den"));
    let opt_device = p.add_opt(opt_val!(
        "T",
        "device",
        "Backend device to be used for rendering.",
        "mom"
    ));

    let parsed_opts = p.parse(argv);
    parsed_opts.handle_standard_flags("mato", env!("CARGO_PKG_VERSION"));
    mato::log::set_log_level(establish_log_level(&parsed_opts));
    if parsed_opts.params.is_empty() {
        die!("no markdown input file provided! please provide one.");
    }

    config.lang = opt_lang.val(&parsed_opts);

    config.dump_dot_file = opt_dump_dot_file.is_set(&parsed_opts);

    config.source_file = parsed_opts.params.first().unwrap().clone();
    mato_dbg!("source file:\t\t{}", &config.source_file);

    mato_trc!("{:?}", config);

    let mut render: Box<dyn Render + '_>;
    let mut chain: Chain;
    let device = opt_device.val(&parsed_opts);
    match device.as_str() {
        "mom" => {
            chain = create_default_chain(&config, true);
            render = Box::new(groff::mom::new(&config));
        }
        "man" => {
            // no old-style figures: a man page has no such glyphs
            chain = create_default_chain(&config, false);
            render = Box::new(groff::man::new());
        }
        "mdoc" => {
            chain = create_default_chain(&config, false);
            render = Box::new(groff::mandoc::new());
        }
        _ => {
            die!("Unknown device: {}", device);
        }
    };
    let input = mato::read_input(&config.source_file);
    println!(
        "{}",
        mato::transform(&mut render, &mut chain, &config, &input)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use mato::{config::Config, Render};

    fn matogro(input: &str) -> String {
        let mut config = Config::default();
        config.skip_preamble = true;
        let mut chain = super::create_default_chain(&config, true);
        let mut render: Box<dyn Render + '_> = Box::new(super::groff::mom::new(&config));
        mato::transform(&mut render, &mut chain, &config, input)
    }

    #[test]
    fn literal() {
        assert_eq!(matogro("hallo"), ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\nhallo\n.kp_final_br\n");
    }
    #[test]
    fn italic() {
        assert_eq!(
            matogro("_hallo_"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\n\\*[IT]hallo\\*[ROM]\n.kp_final_br\n"
        );
    }
    #[test]
    fn bold() {
        assert_eq!(
            matogro("*hallo*"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\n\\*[BD]hallo\\*[ROM]\n.kp_final_br\n"
        );
    }

    #[test]
    fn complex_code() {
        assert_eq!(
            matogro("`    -P /opt/homebrew/Cellar/groff/1.22.4_1/share/groff/`"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\n\\*[CODE]    -P /opt/homebrew/Cellar/groff/1.22.4_1/share/groff/\\*[CODE OFF]\n.kp_final_br\n"
        );
    }

    #[test]
    fn link() {
        assert_eq!(
            matogro("some text [link text](http://example.com)"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\nsome text \\c\n.PDF_WWW_LINK http://example.com \"link text\"\\c\n.kp_final_br\n"
        );
    }
    #[test]
    fn not_link() {
        assert_eq!(
            matogro("some text [link text]"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\nsome text [link text]\n.kp_final_br\n"
        );
    }

    #[test]
    fn heading_and_subheading() {
        assert_eq!(
            matogro(
                "# heading\n\n## subheading"
            ),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.FT B\n.EW 2\n.HEADING 1 \"heading\"\n.EW 0\n.FT R\n.DRH\n.FT B\n.EW 2\n.WS +12\n.HEADING 2 \"subheading\"\n.WS -12\n.EW 0\n.FT R\n.kp_final_br\n"
        );
    }

    #[test]
    fn heading_and_paragraph() {
        assert_eq!(
            matogro("# heading\n\nA new paragraph"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.FT B\n.EW 2\n.HEADING 1 \"heading\"\n.EW 0\n.FT R\n.DRH\n.SP 1v\n.PP\nA new paragraph\n.kp_final_br\n"
        );
    }
    #[test]
    fn paragraph_and_heading() {
        assert_eq!(
            matogro("A new paragraph\n\n# heading"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\nA new paragraph\n.FT B\n.EW 2\n.HEADING 1 \"heading\"\n.EW 0\n.FT R\n.DRH\n.kp_final_br\n"
        );
    }

    #[test]
    fn code_block() {
        assert_eq!(
            matogro("```\nPP\n```\n"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.QUOTE_STYLE INDENT 1\n.QUOTE\n.CODE\nPP\n.QUOTE OFF\n.kp_final_br\n"
        );
    }
    #[test]
    fn code_escape_literal() {
        assert_eq!(
            matogro("`.PP`"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\n\\*[CODE]\\&.PP\\*[CODE OFF]\n.kp_final_br\n"
        );
    }
    #[test]
    fn chapter_mark() {
        assert_eq!(
            matogro(">>(c)\n"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.MN RIGHT\n.PT_SIZE +48\nc\n.MN OFF\n.COLOR lightgrey\n\\Z'\\v'15c'\\s[500]c\\s[0]'\n.COLOR black\n.kp_final_br\n"
        );
    }
    #[test]
    fn drop_cap_after_paragraph_gets_space() {
        let out = matogro("a\n\n%Bb\n\n# H\n\n%Cc\n");
        assert!(out.contains("a\n.SP 1v\n.PP\n\n.DROPCAP B 2\n"), "{out}");
        // after a heading the space is there already, and stays single
        assert!(out.contains("\n.SP 1v\n.PP\n\n.DROPCAP C 2\n"), "{out}");
        assert!(!out.contains(".SP 1v\n.SP 1v"), "{out}");
    }
    #[test]
    fn small_caps_get_a_troff_fallback() {
        let out = matogro("{Ab} {b}\n");
        assert!(out.contains(".if !c\\[A.sc] .char \\[A.sc] A\n.if !c\\[b.sc] .char \\[b.sc] \\s-2B\\s+2\n"), "{out}");
        assert_eq!(out.matches(".char").count(), 2, "{out}");
        assert!(!matogro("plain\n").contains(".char"));
    }
    #[test]
    fn link_punctuation_goes_into_the_suffix() {
        let out = matogro("See [a](https://a.b), then [b](https://c.d).\nNext [c](#x)\nline.\n");
        assert!(out.contains(".PDF_WWW_LINK https://a.b SUFFIX , \"a\"\\c\nthen \\c\n"), "{out}");
        assert!(out.contains(".PDF_WWW_LINK https://c.d SUFFIX . \"b\"\\c\nNext"), "{out}");
        // no empty input line after a link at the end of a source line
        assert!(out.contains(".PDF_LINK x \"c\"\\c\nline"), "{out}");
    }
    #[test]
    fn not_chapter_mark() {
        assert_eq!(matogro(">>c"), ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\n>>c\n.kp_final_br\n");
    }
    #[test]
    fn right_side_note() {
        assert_eq!(
            matogro(">(side)\n"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n\n.MN RIGHT\n.PT_SIZE -2\nside\n.MN OFF\n\n.kp_final_br\n"
        );
    }
    #[test]
    fn not_right_side_note() {
        assert_eq!(matogro(">side"), ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\n>side\n.kp_final_br\n");
    }
    #[test]
    fn foot_note() {
        assert_eq!(
            matogro("^(side)\n"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\n\\c\n.FOOTNOTE\nside\n.FOOTNOTE END\n\n.kp_final_br\n"
        );
    }
    #[test]
    fn em_dash() {
        assert_eq!(
            matogro("word---word"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\nword\\(emword\n.kp_final_br\n"
        );
    }
    #[test]
    fn en_dash() {
        assert_eq!(
            matogro("word--word"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.PP\nword\\(enword\n.kp_final_br\n"
        );
    }
    #[test]
    fn list_1() {
        assert_eq!(
            matogro("* list item\n"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.nr mato-pp-indent \\n[#PP_INDENT]\n.LIST\n.SHIFT_LIST 18p\n.PARA_INDENT 0\n.ITEM\n.PP\nlist item\n.LIST OFF\n.PARA_INDENT \\n[mato-pp-indent]u\n.kp_final_br\n"
        );
    }
    #[test]
    fn list_2() {
        assert_eq!(
            matogro("* list item 1\n* list item 2\n"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.nr mato-pp-indent \\n[#PP_INDENT]\n.LIST\n.SHIFT_LIST 18p\n.PARA_INDENT 0\n.ITEM\n.PP\nlist item 1\n.ITEM\n.PP\nlist item 2\n.LIST OFF\n.PARA_INDENT \\n[mato-pp-indent]u\n.kp_final_br\n"
        );
    }
    #[test]
    fn nested_list() {
        assert_eq!(matogro("* list item 1\n  * list item 2\n"), ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.nr mato-pp-indent \\n[#PP_INDENT]\n.LIST\n.SHIFT_LIST 18p\n.PARA_INDENT 0\n.ITEM\n.PP\nlist item 1\n.LIST\n.SHIFT_LIST 18p\n.PARA_INDENT 0\n.ITEM\n.PP\nlist item 2\n.LIST OFF\n.LIST OFF\n.PARA_INDENT \\n[mato-pp-indent]u\n.kp_final_br\n");
    }
    #[test]
    fn list_1_multiline_item() {
        assert_eq!(
            matogro("* list item\n  which continues on next line\n"),
            ".DOCTYPE DEFAULT\n.START\n.hym 0\n.hy 1\n.kp 1\n.nr mato-pp-indent \\n[#PP_INDENT]\n.LIST\n.SHIFT_LIST 18p\n.PARA_INDENT 0\n.ITEM\n.PP\nlist item\nwhich continues on next line\n.LIST OFF\n.PARA_INDENT \\n[mato-pp-indent]u\n.kp_final_br\n"
        );
    }
}

#[cfg(test)]
mod golden_tests {
    use mato::{config::Config, Render};
    use std::path::{Path, PathBuf};

    /// Transform a sample `.md` file to groff using the mom renderer,
    /// including any sibling preamble file found next to the source.
    fn to_groff(md_path: &str) -> String {
        let mut config = Config::default();
        config.source_file = md_path.to_string();
        let input = std::fs::read_to_string(md_path)
            .unwrap_or_else(|e| panic!("could not read {md_path}: {e}"));
        let mut chain = super::create_default_chain(&config, true);
        let mut render: Box<dyn Render + '_> = Box::new(super::groff::mom::new(&config));
        mato::transform(&mut render, &mut chain, &config, &input)
    }

    fn golden_path(md_path: &str) -> PathBuf {
        Path::new(md_path).with_extension("mom")
    }

    /// Assert that transforming `md_path` produces the content of the paired
    /// `.mom` golden file.  Set `UPDATE_GOLDEN=1` to regenerate golden files
    /// after an intentional output change.
    fn assert_golden(md_path: &str) {
        let actual = to_groff(md_path);
        let golden = golden_path(md_path);

        if std::env::var("UPDATE_GOLDEN").is_ok() {
            std::fs::write(&golden, &actual)
                .unwrap_or_else(|e| panic!("could not write {}: {e}", golden.display()));
            return;
        }

        let expected = std::fs::read_to_string(&golden).unwrap_or_else(|_| {
            panic!(
                "golden file {} not found — run with UPDATE_GOLDEN=1 to create it",
                golden.display()
            )
        });
        assert_eq!(actual, expected, "groff output changed for {md_path}");
    }

    // simple/
    #[test] fn simple_minimal()            { assert_golden("samples/simple/minimal.md"); }
    #[test] fn simple_doc()                { assert_golden("samples/simple/doc.md"); }
    #[test] fn simple_list()               { assert_golden("samples/simple/list.md"); }
    #[test] fn simple_heading()            { assert_golden("samples/simple/heading.md"); }
    #[test] fn simple_footnote()           { assert_golden("samples/simple/footnote.md"); }
    #[test] fn simple_sidenote()           { assert_golden("samples/simple/sidenote.md"); }
    #[test] fn simple_codeblock()          { assert_golden("samples/simple/codeblock.md"); }
    #[test] fn simple_missing_dot()        { assert_golden("samples/simple/missing-dot.md"); }
    #[test] fn simple_paragraph_no_break() { assert_golden("samples/simple/paragraph-no-break.md"); }

    // font-features/
    #[test] fn font_bold_italics_code()    { assert_golden("samples/font-features/bold-italics-code.md"); }
    #[test] fn font_drop_caps()            { assert_golden("samples/font-features/drop-caps.md"); }
    #[test] fn font_old_style_figures()    { assert_golden("samples/font-features/old-style-figures.md"); }
    #[test] fn font_small_caps()           { assert_golden("samples/font-features/small-caps.md"); }

    // references/
    #[test] fn references()               { assert_golden("samples/references/references.md"); }

    // showcase/
    #[test] fn showcase()                 { assert_golden("samples/showcase/doc.md"); }

    // refactorings/
    #[test] fn refactoring_lose_context() { assert_golden("samples/refactorings/lose_the_context.md"); }
    #[test] fn refactoring_warp_at()      { assert_golden("samples/refactorings/warp_at.md"); }

    // chapters/ — CHAPTER doctype with custom sibling preamble.mom
    #[test] fn chapters()                 { assert_golden("samples/chapters/chapters.md"); }

    // slides/ — SLIDES doctype with custom sibling preamble.mom
    #[test] fn slides()                   { assert_golden("samples/slides/presentation.md"); }

    // Skipped: samples/images/ — image paths are resolved to absolute paths,
    // making the groff output machine-specific.

    // Skipped: samples/drawings/ — code blocks of type "pic" spawn an external
    // `pic` process which may not be present in all environments.

    // Skipped: samples/man/ — uses the man/mandoc renderer, not the mom renderer.
}

/// Smoke tests: verify that the `.mom` golden files produced by mato are
/// accepted by `groff` without errors (exit 0, no stderr output).
///
/// These tests are marked `#[ignore]` because they require `groff` in
/// PATH.
/// Run them explicitly with:
///
///   cargo test --bin matogro -- --ignored
#[cfg(test)]
mod groff_smoke_tests {
    use mato::{config::Config, Render};
    use std::process::{Command, Stdio};
    use std::io::Write;

    /// Render `md_path` to groff mom source, set it with `groff -Z` and make
    /// the PDF with `mato::gropdf`, as the comparisons do (docs/site/build.sh).
    /// Panics if either fails or reports anything.
    fn assert_groff_accepts(md_path: &str) {
        for tool in ["groff"] {
            if mato::find_in_path(tool).is_none() {
                eprintln!("skipping {md_path}: {tool} not found in PATH");
                return;
            }
        }

        let mut config = Config::default();
        config.source_file = md_path.to_string();
        config.lang = "den".to_string();
        let input = std::fs::read_to_string(md_path)
            .unwrap_or_else(|e| panic!("could not read {md_path}: {e}"));
        let mut chain = super::create_default_chain(&config, true);
        let mut render: Box<dyn Render + '_> = Box::new(super::groff::mom::new(&config));
        let groff_src = mato::transform(&mut render, &mut chain, &config, &input);

        let run = |cmd: &mut Command, stdin: &[u8]| -> (Vec<u8>, String, bool) {
            let mut child = cmd
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("failed to spawn");
            let mut pipe = child.stdin.take().unwrap();
            let data = stdin.to_vec();
            let writer = std::thread::spawn(move || {
                let _ = pipe.write_all(&data);
            });
            let out = child.wait_with_output().expect("failed to wait");
            writer.join().unwrap();
            (out.stdout, String::from_utf8_lossy(&out.stderr).into_owned(), out.status.success())
        };

        let (grout, err, ok) = run(
            Command::new("groff")
                .args(["-Z", "-Tpdf"])
                .args(mato::data::groff_args())
                .args(["-mom", &format!("-m{}", config.lang), "-K", "UTF-8"]),
            groff_src.as_bytes(),
        );
        assert!(ok && err.is_empty(), "groff reported errors for {md_path}:\n{err}");
        let log = mato::gropdf::Log::recording();
        let opts = mato::gropdf::Options { font_dirs: mato::data::dirs(), log: log.clone() };
        let pdf = mato::gropdf::grout_to_pdf(&grout, &opts);
        let err = log.messages();
        assert!(pdf.is_ok() && err.is_empty(), "mato::gropdf reported errors for {md_path}:\n{err}{:?}", pdf.as_ref().err());
    }

    // simple/
    #[test] #[ignore] fn simple_minimal()            { assert_groff_accepts("samples/simple/minimal.md"); }
    #[test] #[ignore] fn simple_doc()                { assert_groff_accepts("samples/simple/doc.md"); }
    #[test] #[ignore] fn simple_list()               { assert_groff_accepts("samples/simple/list.md"); }
    #[test] #[ignore] fn simple_heading()            { assert_groff_accepts("samples/simple/heading.md"); }
    #[test] #[ignore] fn simple_footnote()           { assert_groff_accepts("samples/simple/footnote.md"); }
    #[test] #[ignore] fn simple_sidenote()           { assert_groff_accepts("samples/simple/sidenote.md"); }
    #[test] #[ignore] fn simple_codeblock()          { assert_groff_accepts("samples/simple/codeblock.md"); }
    #[test] #[ignore] fn simple_missing_dot()        { assert_groff_accepts("samples/simple/missing-dot.md"); }
    #[test] #[ignore] fn simple_paragraph_no_break() { assert_groff_accepts("samples/simple/paragraph-no-break.md"); }

    // font-features/
    #[test] #[ignore] fn font_bold_italics_code()    { assert_groff_accepts("samples/font-features/bold-italics-code.md"); }
    #[test] #[ignore] fn font_drop_caps()            { assert_groff_accepts("samples/font-features/drop-caps.md"); }
    #[test] #[ignore] fn font_old_style_figures()    { assert_groff_accepts("samples/font-features/old-style-figures.md"); }
    #[test] #[ignore] fn font_small_caps()           { assert_groff_accepts("samples/font-features/small-caps.md"); }

    // references/
    #[test] #[ignore] fn references()               { assert_groff_accepts("samples/references/references.md"); }

    // showcase/
    #[test] #[ignore] fn showcase()                 { assert_groff_accepts("samples/showcase/doc.md"); }

    // refactorings/
    #[test] #[ignore] fn refactoring_lose_context() { assert_groff_accepts("samples/refactorings/lose_the_context.md"); }
    #[test] #[ignore] fn refactoring_warp_at()      { assert_groff_accepts("samples/refactorings/warp_at.md"); }

    // chapters/
    #[test] #[ignore] fn chapters()                 { assert_groff_accepts("samples/chapters/chapters.md"); }

    // slides/
    #[test] #[ignore] fn slides()                   { assert_groff_accepts("samples/slides/presentation.md"); }
}
