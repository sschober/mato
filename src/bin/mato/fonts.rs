//! `mato fonts`: lists the fonts, and installs them and the hyphenation patterns
//! (see `mato::fontinstall`).
use std::path::PathBuf;
use std::process::exit;

const USAGE: &str = "usage: mato fonts [list]
  the font families there are, as font-family in a style.css names them

       mato fonts install [--reinstall] [--no-download] [--data DIR]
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
        None => return list(),
        Some("list") => match args.next().as_deref() {
            None => return list(),
            Some("-h" | "--help") => return println!("{USAGE}"),
            Some(a) => die(&format!("unknown argument '{a}'{}; see 'mato fonts -h'", mato::suggest::hint(a, ["install", "list"]))),
        },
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
            _ => die(&format!("unknown argument '{a}'{}; see 'mato fonts -h'", mato::suggest::hint(&a, ["install", "list"]))),
        }
    }
    match mato::fontinstall::install(&o, &mut |l| println!("{l}")) {
        Ok(n) => println!("\n{n} face(s) made in {}", o.target.display()),
        Err(e) => die(&e),
    }
}

/// `mato fonts`: a line for each family
fn list() {
    let installed = mato::css::installed_families();
    let missing: Vec<_> =
        mato::fontinstall::known().into_iter().filter(|(n, _)| !installed.iter().any(|i| i.name == *n)).collect();
    let width = installed.iter().map(|i| i.name.len()).chain(missing.iter().map(|(n, _)| n.len())).max().unwrap_or(0);
    for i in &installed {
        let faces: Vec<&str> = i
            .faces
            .iter()
            .map(|(f, _)| match *f {
                "R" => "regular",
                "I" => "italic",
                "B" => "bold",
                _ => "bold italic",
            })
            .collect();
        println!("{:<width$}  {}", i.name, faces.join(", "));
    }
    if installed.is_empty() {
        println!("no fonts are installed: run mato fonts install");
    }
    if !missing.is_empty() {
        println!("\nnot installed:");
        for (name, download) in missing {
            println!("{name:<width$}  {}", if download { "mato fonts install downloads it" } else { "mato fonts install takes it from your system" });
        }
    }
    match mato::fallback::math(None) {
        Some(m) => println!("\nfor formulas: {}", m.family),
        None => println!("\nno font for formulas: mato fonts install downloads one"),
    }
    println!("\nin a style.css: body {{ font-family: \"NAME\"; }}");
}
