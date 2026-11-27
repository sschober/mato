//! matogrout: typeset a mato markdown file directly to groff
//! intermediate output (grout), without troff/mom.
//!
//! usage: matogrout <file.md> [-o out.pdf]
//!
//! without -o the grout goes to stdout; with -o it is piped through
//! gropdf_zig (or gropdf) into the given PDF file.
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
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => pdf_out = it.next().cloned(),
            "-h" | "--help" => {
                println!("usage: matogrout <file.md> [-o out.pdf]");
                return Ok(());
            }
            _ => input = Some(a.clone()),
        }
    }
    let Some(input) = input else { die!("no markdown input file provided!") };

    let mut config = Config::default();
    config.source_file = input.clone();
    config.lang = "den".into();
    let mut chain = create_default_chain(&config, true);
    let renderer = grout::new(grout::PageStyle::diary()).unwrap_or_else(|e| die!("{e}"));
    let mut render: Box<dyn Render + '_> = Box::new(renderer);
    let text = read_input(&input);
    let out = transform(&mut render, &mut chain, &config, &text);

    match pdf_out {
        None => std::io::stdout().write_all(out.as_bytes())?,
        Some(pdf) => {
            let post = mato::find_in_path("gropdf_zig").map(|p| p.display().to_string()).unwrap_or_else(|| "gropdf".into());
            let mut child = Command::new(&post).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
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
