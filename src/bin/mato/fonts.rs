//! `mato fonts`: installs the fonts and hyphenation patterns mato needs
//! (see `mato::fontinstall`).
use std::path::PathBuf;
use std::process::exit;

const USAGE: &str = "usage: mato fonts install [--reinstall] [--no-download] [--data DIR]
  fills mato's data directory (MATO_DATA_DIR, else ~/.local/share/mato) with the
  hyphenation patterns and the fonts, made from the installed font files; free
  fonts that are not installed are downloaded (pinned versions, checked by SHA-256)
  --no-download only use font files installed on this machine
  --reinstall   make fonts again that are installed already
  --data DIR    mato's data/ with the patterns (default: the source tree's)";

fn die(msg: &str) -> ! {
    eprintln!("mato fonts: {msg}");
    exit(1)
}

/// the program with its arguments (`argv[0]` is its name)
pub fn cli(argv: Vec<String>) {
    let mut args = argv.into_iter().skip(1);
    match args.next().as_deref() {
        Some("install") => {}
        Some("-h" | "--help") => return println!("{USAGE}"),
        _ => die(USAGE),
    }
    let mut o = mato::fontinstall::InstallOptions {
        target: mato::data::candidate_dirs().into_iter().next().unwrap_or_else(|| die("no data directory (HOME unset)")),
        data_src: PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data")),
        reinstall: false,
        download: true,
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--reinstall" => o.reinstall = true,
            "--no-download" => o.download = false,
            "--data" => o.data_src = PathBuf::from(args.next().unwrap_or_else(|| die("--data needs a directory"))),
            "-h" | "--help" => return println!("{USAGE}"),
            _ => die(&format!("unknown argument '{a}'\n{USAGE}")),
        }
    }
    match mato::fontinstall::install(&o, &mut |l| println!("{l}")) {
        Ok(n) => println!("\n{n} face(s) made in {}", o.target.display()),
        Err(e) => die(&e),
    }
}
