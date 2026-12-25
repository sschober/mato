//! `mato lint`: checks mato markdown files for markup the parser had to guess at
//!
//! Prints `file:line:col: warning: message` per problem (the format editors
//! and `grep -n` use) and exits with 1 if there was any, 2 if a file could
//! not be read. Without arguments (or with `-`) it reads stdin.

use mato::lint::lint_file;
use std::io::Read;

/// the program with its arguments (`argv[0]` is its name)
pub fn cli(argv: Vec<String>) {
    let args: Vec<String> = argv.into_iter().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("usage: mato lint [FILE...]   (no FILE or '-': stdin)\n");
        println!("Reports unclosed markup (_ * \" {{ ^( >( [ ` \\{{), broken images, '---' lines");
        println!("that are no meta data block, stray drop caps, links to unknown #anchors,");
        println!("citations of works not in the bibliography and colors outside a chapter mark.");
        println!("Exit status: 0 clean, 1 warnings, 2 unreadable file.");
        return;
    }
    let files = if args.is_empty() { vec!["-".to_string()] } else { args };
    let mut status = 0;
    for file in &files {
        let text = if file == "-" {
            let mut s = String::new();
            match std::io::stdin().read_to_string(&mut s) {
                Ok(_) => s,
                Err(e) => {
                    eprintln!("mato: stdin: {e}");
                    status = 2;
                    continue;
                }
            }
        } else {
            match std::fs::read_to_string(file) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("mato: {file}: {e}");
                    status = 2;
                    continue;
                }
            }
        };
        let name = if file == "-" { "<stdin>" } else { file };
        for d in lint_file(&text, if file == "-" { "" } else { file }) {
            let name = d.file.as_deref().unwrap_or(name);
            println!("{name}:{}:{}: warning: {}", d.line, d.col, d.message);
            if status == 0 {
                status = 1;
            }
        }
    }
    std::process::exit(status);
}
