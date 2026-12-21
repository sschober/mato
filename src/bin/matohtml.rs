use std::fs;

use mato::config::Config;
use mato::create_html_chain;
use mato::die;
use mato::establish_log_level;
use mato::mato_dbg;
use mato::mato_inf;
use mato::opt_flag;
use mato::opt_val;
use mato::opts;
use mato::Render;
use mato::{render::html, watch};

const TARGET_FILE_EXTENSION_HTML: &str = "html";

fn main() -> std::io::Result<()> {
    cli(std::env::args().collect())
}

/// the program with its arguments (`argv[0]` is the program name);
/// `mato` calls it for its subcommand
pub fn cli(argv: Vec<String>) -> std::io::Result<()> {
    let mut config = Config::default();
    let mut p = opts::Parser::new();

    let opt_lang = p.add_opt(opt_val!("l", "lang", "Set document language.", "den"));
    let opt_watch = p.add_opt(opt_flag!(
        "w",
        "watch",
        "watch file for changes and retransform"
    ));

    let parsed_opts = p.parse(argv);
    parsed_opts.handle_standard_flags("matohtml", env!("CARGO_PKG_VERSION"));
    mato::log::set_log_level(establish_log_level(&parsed_opts));

    if parsed_opts.params.is_empty() {
        die!("no markdown input file provided! please provide one.");
    }
    config.source_file = parsed_opts.params.first().unwrap().clone();
    config.lang = opt_lang.val(&parsed_opts);
    config.watch = opt_watch.is_set(&parsed_opts);
    mato_dbg!("config: {:#?}", config);

    if config.watch {
        let kqueue = watch::Kqueue::create();
        loop {
            matohtml(&config);
            kqueue.wait_for_write_on_file_name(&config.source_file)?;
        }
    } else {
        matohtml(&config);
    }
    Ok(())
}

/// MD -> HTML, single pass, no external process: the whole pipeline is
/// in-process Rust, so this is just parse + render + write.
fn matohtml(config: &Config) {
    let input = mato::read_input(&config.source_file);
    let mut chain = create_html_chain(true);
    let mut render: Box<dyn Render + '_> = Box::new(html::new(config));
    let html_output = mato::transform(&mut render, &mut chain, config, &input);

    let target_file = mato::replace_file_extension(&config.source_file, TARGET_FILE_EXTENSION_HTML);
    mato_dbg!("writing to:\t\t{}", target_file.display());
    fs::write(&target_file, html_output)
        .unwrap_or_else(|e| die!("cannot write HTML '{}': {e}", target_file.display()));
    mato_inf!("written:\t\t{}", target_file.display());
}
