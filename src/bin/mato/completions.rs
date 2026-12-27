//! `mato completions`: what a shell can offer after `mato <Tab>`
use std::fmt::Write;
use std::process::ExitCode;

const USAGE: &str = "usage: mato completions fish|bash|zsh
  prints what the shell needs to complete commands, options and styles:
    mato completions fish > ~/.config/fish/completions/mato.fish
    mato completions bash > ~/.local/share/bash-completion/completions/mato
    mato completions zsh  > a file _mato in a directory of $fpath";

/// the commands, what they do, and the words that can follow
pub const COMMANDS: [(&str, &str, &str); 16] = [
    ("html", "write a web page", "-o --watch --style --no-style --lang --justif --help"),
    ("epub", "write an e-book", "-o --style --lang --help"),
    ("new", "begin a document", "--style --lang --help"),
    ("lint", "report mistakes in the markup", "--help"),
    ("lsp", "language server for an editor", "--help"),
    ("fmt", "print the canonical form", "--width --help"),
    ("serve", "show the pages in a browser", "--lan --open --port --style --no-style --lang --help"),
    ("edit", "edit beside a live preview", "--help"),
    ("styles", "list the page styles", "list show samples convert --help"),
    ("fonts", "list or install fonts", "list install --help"),
    ("check", "is everything installed?", "--help"),
    ("man", "write a man page", "install -o --help"),
    ("completions", "completions for a shell", "fish bash zsh --help"),
    ("help", "print a summary", ""),
    ("version", "print the version", ""),
    ("pdf", "set a document", OPTIONS),
];

/// those of `mato <file.md>`
pub const OPTIONS: &str = "-o --watch --style --no-style --image-dpi --lang --help --version";

fn about(option: &str) -> &'static str {
    match option {
        "-o" => "name of the output",
        "--watch" => "again whenever it is saved",
        "--style" => "page style or style sheet",
        "--no-style" => "mato's defaults",
        "--image-dpi" => "photos with fewer pixels",
        "--lang" => "language",
        "--justif" => "script for better lines",
        "--lan" => "for others in the network",
        "--open" => "open the browser",
        "--port" => "port to listen at",
        "--width" => "columns to fill",
        "--version" => "print the version",
        "--help" => "print a summary",
        _ => "",
    }
}

pub fn cli(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => println!("{USAGE}"),
        Some("fish") => print!("{}", fish()),
        Some("bash") => print!("{}", bash()),
        Some("zsh") => print!("{}", zsh()),
        other => return crate::bad("completions", &format!("fish, bash or zsh, not '{}'", other.unwrap_or(""))),
    }
    ExitCode::SUCCESS
}

fn styles() -> String {
    mato::styles::listed().map(|s| s.name).collect::<Vec<_>>().join(" ")
}

const LANGS: &str = "en de fr es it nl";

fn shown() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str)> {
    COMMANDS.iter().filter(|c| c.0 != "pdf")
}

fn fish() -> String {
    let mut s = String::from("# mato, for fish (made by 'mato completions fish')\ncomplete -c mato -e\n");
    let first = "__fish_is_first_token";
    for (c, what, _) in shown() {
        let _ = writeln!(s, "complete -c mato -n {first} -a {c} -d '{what}'");
    }
    let all: Vec<&str> = shown().map(|c| c.0).collect();
    let none = format!("not __fish_seen_subcommand_from {}", all.join(" "));
    for (when, words) in std::iter::once((none, OPTIONS)).chain(shown().map(|(c, _, w)| (format!("__fish_seen_subcommand_from {c}"), *w))) {
        for w in words.split_whitespace() {
            let about = about(w).replace('\'', "\\'");
            let _ = match w {
                "-o" => writeln!(s, "complete -c mato -n '{when}' -s o -r -d '{about}'"),
                "--watch" => writeln!(s, "complete -c mato -n '{when}' -s w -l watch -d '{about}'"),
                "--style" => writeln!(s, "complete -c mato -n '{when}' -s s -l style -r -a '{} (__fish_complete_suffix .css)' -d '{about}'", styles()),
                "--lang" => writeln!(s, "complete -c mato -n '{when}' -s l -l lang -x -a '{LANGS}' -d '{about}'"),
                "--image-dpi" => writeln!(s, "complete -c mato -n '{when}' -l image-dpi -x -a '150 300 none' -d '{about}'"),
                "--width" => writeln!(s, "complete -c mato -n '{when}' -l width -x -d '{about}'"),
                "--port" => writeln!(s, "complete -c mato -n '{when}' -s p -l port -x -d '{about}'"),
                w if w.starts_with("--") => writeln!(s, "complete -c mato -n '{when}' -l {} -d '{about}'", &w[2..]),
                w => writeln!(s, "complete -c mato -n '{when}' -a {w}"),
            };
        }
    }
    let _ = writeln!(s, "complete -c mato -n '__fish_seen_subcommand_from show' -x -a '{}'", styles());
    s
}

fn bash() -> String {
    let mut s = String::from("# mato, for bash (made by 'mato completions bash')\n_mato() {\n    local cur=${COMP_WORDS[COMP_CWORD]} prev=${COMP_WORDS[COMP_CWORD-1]} words\n    COMPREPLY=()\n    case $prev in\n");
    let _ = writeln!(s, "        --style|-s) words='{0}' ;;\n        show) words='{0}' ;;\n        --lang|-l) words='{LANGS}' ;;\n        --image-dpi) words='150 300 none' ;;\n        -o) ;;\n        *)\n            case ${{COMP_WORDS[1]}} in", styles());
    for (c, _, words) in shown() {
        let _ = writeln!(s, "                {c}) words='{words}' ;;");
    }
    let all: Vec<&str> = shown().map(|c| c.0).collect();
    let _ = writeln!(s, "                *) words='{OPTIONS}' ;;\n            esac\n            [ \"$COMP_CWORD\" = 1 ] && words='{} {OPTIONS}' ;;\n    esac", all.join(" "));
    s.push_str("    mapfile -t COMPREPLY < <(compgen -W \"$words\" -- \"$cur\"; compgen -f -- \"$cur\")\n}\ncomplete -o filenames -F _mato mato\n");
    s
}

fn zsh() -> String {
    let mut s = String::from("#compdef mato\n# mato, for zsh (made by 'mato completions zsh')\n_mato() {\n    local -a commands words\n    commands=(\n");
    for (c, what, _) in shown() {
        let _ = writeln!(s, "        '{c}:{what}'");
    }
    let _ = write!(
        s,
        "    )\n    case $words[CURRENT-1] in\n        --style|-s|show) compadd -- {}; _files -g '*.css'; return ;;\n        --lang|-l) compadd -- {LANGS}; return ;;\n        --image-dpi) compadd -- 150 300 none; return ;;\n    esac\n    if (( CURRENT == 2 )); then\n        _describe command commands\n    fi\n    case $words[2] in\n",
        styles()
    );
    // (`words` is the shell's own array of the command line: not declared again)
    s = s.replace("local -a commands words", "local -a commands");
    for (c, _, words) in shown().filter(|c| !c.2.is_empty()) {
        let _ = writeln!(s, "        {c}) compadd -- {words} ;;");
    }
    let _ = write!(s, "        *) compadd -- {OPTIONS} ;;\n    esac\n    _files\n}}\nif [ \"$funcstack[1]\" = _mato ]; then _mato \"$@\"; else compdef _mato mato; fi\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_missing() {
        // the commands of `mato help`
        let help: Vec<&str> = crate::USAGE.split_once("commands:\n").unwrap().1.lines().filter(|l| l.starts_with("  ") && !l.starts_with("   ")).filter_map(|l| l.split_whitespace().next()).collect();
        for c in help {
            assert!(COMMANDS.iter().any(|k| k.0 == c.trim_end_matches(',')), "{c}");
        }
        for w in crate::USAGE.split_once("commands:\n").unwrap().0.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).filter(|w| w.starts_with("--") && w.len() > 2) {
            assert!(OPTIONS.split(' ').any(|o| o == w), "{w}");
        }
        assert!(fish().contains("-a 'classic book") && bash().contains("words='classic") && zsh().contains("compadd -- classic"));
    }
}
