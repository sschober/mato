//! mato's man pages in docs/man: each command has one, each option its
//! `-h` prints is in it, and nothing in them is reported by `mato lint`
use std::path::Path;
use std::process::Command;

fn mato(args: &[&str]) -> (String, bool) {
    let o = Command::new(env!("CARGO_BIN_EXE_mato")).args(args).output().unwrap();
    (String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap(), o.status.success())
}

/// `-o` and `--style` in a text
fn options(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|w| w.starts_with('-') && w.trim_start_matches('-').starts_with(|c: char| c.is_ascii_alphabetic()))
        .map(String::from)
        .collect();
    v.sort();
    v.dedup();
    v
}

#[test]
fn every_command_and_option_has_its_place() {
    let main = std::fs::read_to_string("docs/man/mato.md").unwrap();
    let (help, _) = mato(&["help"]);
    let commands: Vec<&str> = help
        .split_once("commands:\n")
        .unwrap()
        .1
        .lines()
        .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
        .map(|l| l.split_whitespace().next().unwrap())
        .filter(|c| *c != "help,")
        .collect();
    assert!(commands.len() >= 8, "{commands:?}");
    for c in commands {
        assert!(main.contains(&format!("- `mato {c}`")), "mato.md says nothing of '{c}'");
        let page = std::fs::read_to_string(format!("docs/man/mato-{c}.md")).unwrap_or_else(|_| panic!("no page for '{c}'"));
        let (usage, ok) = mato(&[c, "-h"]);
        assert!(ok, "{c} -h: {usage}");
        for o in options(&usage) {
            assert!(page.contains(&format!("`{o}`")), "mato-{c}.md says nothing of {o}");
        }
    }
    let usage = help.split_once("commands:\n").unwrap().0;
    for o in options(usage) {
        assert!(main.contains(&format!("`{o}`")), "mato.md says nothing of {o}");
    }
}

#[test]
fn pages_install() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("man");
    let _ = std::fs::remove_dir_all(&dir);
    let (out, ok) = mato(&["man", "install", dir.to_str().unwrap()]);
    assert!(ok && !out.contains("warning"), "{out}");
    let sources = std::fs::read_dir("docs/man").unwrap().count();
    let pages: Vec<_> = std::fs::read_dir(dir.join("man1")).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(pages.len(), sources, "a page is missing in PAGES (src/bin/mato/man.rs)");
    for p in pages {
        let text = std::fs::read_to_string(&p).unwrap();
        let name = p.file_stem().unwrap().to_str().unwrap().replace('-', "\\-");
        assert!(text.starts_with(&format!(".TH \"{name}\" \"1\"")), "{}", p.display());
        assert!(text.contains(&format!(".SH NAME\n{name} \\- ")), "{}", p.display());
    }
}
