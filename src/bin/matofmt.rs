
use std::path::Path;
use std::time::Instant;

use mato::config::Config;
use mato::process::identity;
use mato::render::markdown;
use mato::{die, mato_dbg, mato_trc, Render};

fn main() -> std::io::Result<()> {
    cli(std::env::args().collect())
}

/// the program with its arguments (`argv[0]` is the program name);
/// `mato` calls it for its subcommand
pub fn cli(argv: Vec<String>) -> std::io::Result<()> {
    // `--width N`: the column paragraphs are filled to (default 42, the
    // diary's); the rest goes to the common options
    let mut args = argv;
    let mut width = markdown::Renderer::DEFAULT_WIDTH;
    if let Some(i) = args.iter().position(|a| a == "--width") {
        let n = args.get(i + 1).and_then(|v| v.parse::<usize>().ok()).filter(|&n| n > 0);
        let Some(n) = n else { die!("--width wants a number of columns") };
        width = n;
        args.drain(i..i + 2);
    }
    let config = Config::from(args)?;
    mato_trc!("config: {:#?}", config);

    // open source file to be able watch it (we need a file descriptor)
    mato_dbg!("source file:\t\t{}", &config.source_file);
    if !config.source_file.is_empty() && !Path::new(&config.source_file).exists() {
        die!("Could not open source file: {}", config.source_file);
    }
    let input = mato::read_input(&config.source_file);
    println!("{}", matofmt(&config, &input, width));
    Ok(())
}

fn matofmt(config: &Config, input: &str, width: usize) -> String {
    let start = Instant::now();
    let mut processor = identity::Identity {};
    let mut renderer: Box<dyn Render + '_> = Box::new(markdown::Renderer::with_width(width));
    let output = mato::transform(&mut renderer, &mut processor, config, input);
    mato_dbg!("transformed in:\t\t{:?}", start.elapsed());
    output
}

#[cfg(test)]
mod tests {
    use mato::config::Config;

    fn matofmt(input: &str) -> String {
        super::matofmt(&Config::default(), input, 42)
    }

    #[test]
    fn literal() {
        assert_eq!(matofmt("hallo"), "hallo");
    }
}
