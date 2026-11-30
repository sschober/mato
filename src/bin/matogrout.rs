//! matogrout: typeset a mato markdown file directly to groff
//! intermediate output (grout), without troff/mom.
//!
//! usage: matogrout <file.md> [-o out.pdf] [--preamble file.mom | --no-preamble]
//!
//! without -o the grout goes to stdout; with -o it is piped through
//! gropdf_zig into the given PDF file. Fonts and hyphenation patterns
//! come from mato's data directory (see `mato::data`), for grout and
//! gropdf_zig alike (`-F`); groff is not involved.
//!
//! The page setup (paper, margins, fonts, sizes, colors) comes from the
//! same `preamble.mom` the groff back-end uses: next to the input file,
//! else ~/.config/mato/preamble.mom, else the diary's built-in setup.
use std::env;
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

use mato::config::Config;
use mato::render::grout;
use mato::{create_default_chain, die, read_input, transform, Render};

fn main() -> std::io::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut input = None;
    let mut pdf_out = None;
    let mut preamble_file = None;
    let mut no_preamble = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => pdf_out = it.next().cloned(),
            "--preamble" => preamble_file = it.next().cloned(),
            "--no-preamble" => no_preamble = true,
            "-h" | "--help" => {
                println!("usage: matogrout <file.md> [-o out.pdf] [--preamble file.mom | --no-preamble]");
                return Ok(());
            }
            _ => input = Some(a.clone()),
        }
    }
    let Some(input) = input else { die!("no markdown input file provided!") };

    let mut config = Config::default();
    config.source_file = input.clone();
    config.lang = "den".into();
    config.skip_preamble = no_preamble;
    let text_preamble = match &preamble_file {
        Some(f) => fs::read_to_string(f).unwrap_or_else(|e| die!("cannot read preamble '{f}': {e}")),
        None => mato::locate_and_load_preamble(&config, "preamble.mom", ""),
    };
    let style = if text_preamble.trim().is_empty() {
        grout::PageStyle::diary()
    } else {
        let setup = grout::preamble::parse(&text_preamble);
        for w in &setup.warnings {
            eprintln!("matogrout: {w}");
        }
        if let Some(l) = setup.lang {
            config.lang = l;
        }
        setup.style
    };
    let mut chain = create_default_chain(&config, true);
    let renderer = grout::new(style).unwrap_or_else(|e| die!("{e}"));
    let mut render: Box<dyn Render + '_> = Box::new(renderer);
    let text = read_input(&input);
    let out = transform(&mut render, &mut chain, &config, &text);

    match pdf_out {
        None => std::io::stdout().write_all(out.as_bytes())?,
        Some(pdf) => {
            let Some(post) = mato::find_in_path("gropdf_zig") else {
                die!("gropdf_zig not found in PATH: matogrout needs it to write a PDF (or leave out -o for the grout)")
            };
            let post = post.display().to_string();
            let mut child = Command::new(&post)
                .args(mato::data::font_args())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            child.stdin.take().unwrap().write_all(out.as_bytes())?;
            let res = child.wait_with_output()?;
            if !res.status.success() {
                die!("{post} failed");
            }
            fs::write(&pdf, res.stdout)?;
        }
    }
    Ok(())
}
