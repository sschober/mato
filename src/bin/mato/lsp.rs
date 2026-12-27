//! `mato lsp`: a language server. An editor that speaks the Language Server
//! Protocol shows what `mato lint` finds as the text is typed, completes
//! links, citations, commands and keys, and goes to what they name.
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;

use crate::json::{map, Json};
use mato::bibtex::Entry;
use mato::lint::{self, Heading, Texts};
use mato::parser::{Included, Parser};
use mato::process::bibliography;

const USAGE: &str = "usage: mato lsp
  a language server on stdin and stdout, for an editor to start: it shows the
  warnings of 'mato lint' in the text, completes links to headings and
  figures, citations, commands and meta data, and goes to what they name.
  'man mato-lsp' says how to set up Neovim, Helix, Emacs and Kate";

/// a message longer than this is none
const MESSAGE: usize = 64 << 20;

pub fn cli(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        // (some editors add it)
        None | Some("--stdio") => {}
        Some(a) => return crate::unknown_option("lsp", a, USAGE),
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        while let Some(m) = message(&mut input) {
            if let Some(m) = Json::read(&m) {
                if tx.send(m).is_err() {
                    break;
                }
            }
        }
    });
    let mut server = Server::default();
    let mut out = std::io::stdout().lock();
    let mut send = |all: Vec<Json>| {
        for m in all {
            let m = m.to_string();
            let _ = write!(out, "Content-Length: {}\r\n\r\n{m}", m.len());
        }
        out.flush().is_ok()
    };
    while let Ok(m) = rx.recv() {
        let mut next = Some(m);
        while let Some(m) = next {
            if m.str("method") == Some("exit") {
                return if server.shutdown { ExitCode::SUCCESS } else { ExitCode::FAILURE };
            }
            if !send(server.handle(&m)) {
                return ExitCode::FAILURE;
            }
            next = rx.try_recv().ok();
        }
        // checked when nobody waits: fast typing is one change
        if !send(server.check()) {
            return ExitCode::FAILURE;
        }
    }
    // the editor is gone
    ExitCode::SUCCESS
}

/// the next message's text; None: there are no more
fn message(input: &mut impl BufRead) -> Option<String> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse::<usize>().ok();
            }
        }
    }
    let mut body = vec![0; len.filter(|n| *n <= MESSAGE)?];
    input.read_exact(&mut body).ok()?;
    Some(String::from_utf8_lossy(&body).into_owned())
}

#[derive(Default)]
struct Server {
    /// the open documents, by their addresses
    texts: HashMap<String, String>,
    /// those to be checked
    changed: Vec<String>,
    shutdown: bool,
}

impl Server {
    fn handle(&mut self, m: &Json) -> Vec<Json> {
        let method = m.str("method").unwrap_or("");
        let uri = m.str("params.textDocument.uri").unwrap_or("").to_string();
        match method {
            "textDocument/didOpen" => {
                if let Some(t) = m.str("params.textDocument.text") {
                    self.change(&uri, t);
                }
            }
            "textDocument/didChange" => {
                // (the whole text, as asked for in `initialize`)
                if let Some(Json::List(l)) = m.get("params.contentChanges") {
                    if let Some(t) = l.last().and_then(|c| c.str("text")) {
                        self.change(&uri, t);
                    }
                }
            }
            // another file may be one that this one includes or cites from
            "textDocument/didSave" => self.changed = self.texts.keys().cloned().collect(),
            "textDocument/didClose" => {
                self.texts.remove(&uri);
                self.changed.retain(|u| *u != uri);
                return vec![diagnostics(&uri, Vec::new())];
            }
            _ => {}
        }
        // (what has no id wants no answer; what has no method is one)
        let (Some(id), false) = (m.get("id"), method.is_empty()) else { return Vec::new() };
        let result = match method {
            "initialize" => map! {
                "capabilities": map! {
                    "textDocumentSync": map! { "openClose": true, "change": 1usize, "save": true },
                    "completionProvider": map! { "triggerCharacters": vec!["#", "@", "(", "/", "!", " "] },
                    "definitionProvider": true,
                    "hoverProvider": true,
                    "documentSymbolProvider": true,
                },
                "serverInfo": map! { "name": "mato", "version": env!("CARGO_PKG_VERSION") },
            },
            "shutdown" => {
                self.shutdown = true;
                Json::Null
            }
            "textDocument/completion" | "textDocument/definition" | "textDocument/hover" | "textDocument/documentSymbol" => {
                let Some(text) = self.texts.get(&uri) else { return vec![answer(id, Json::Null)] };
                let (line, col) = (m.num("params.position.line").unwrap_or(0), m.num("params.position.character").unwrap_or(0));
                // (a mistake in here must not end the editor's server)
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let doc = Doc::new(text, &uri);
                    match method {
                        "textDocument/completion" => doc.completion(line, col),
                        "textDocument/definition" => doc.definition(line, col),
                        "textDocument/hover" => doc.hover(line, col),
                        _ => doc.symbols(),
                    }
                }))
                .unwrap_or(Json::Null)
            }
            _ => {
                let error = map! { "code": -32601.0, "message": format!("mato has no {method}") };
                return vec![map! { "jsonrpc": "2.0", "id": id.clone(), "error": error }];
            }
        };
        vec![answer(id, result)]
    }

    fn change(&mut self, uri: &str, text: &str) {
        self.texts.insert(uri.into(), text.replace("\r\n", "\n"));
        if !self.changed.iter().any(|u| u == uri) {
            self.changed.push(uri.into());
        }
    }

    /// the warnings of the documents that changed
    fn check(&mut self) -> Vec<Json> {
        let mut out = Vec::new();
        for uri in std::mem::take(&mut self.changed) {
            let Some(text) = self.texts.get(&uri) else { continue };
            let file = path_of(&uri);
            let found = std::panic::catch_unwind(|| lint::lint_file(text, &file)).unwrap_or_default();
            out.push(diagnostics(&uri, found.iter().map(|d| warning(text, d)).collect()));
        }
        out
    }
}

fn answer(id: &Json, result: Json) -> Json {
    map! { "jsonrpc": "2.0", "id": id.clone(), "result": result }
}

fn diagnostics(uri: &str, all: Vec<Json>) -> Json {
    map! { "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": map! { "uri": uri, "diagnostics": all } }
}

fn warning(text: &str, d: &mato::parser::Diagnostic) -> Json {
    // one in a file that the text includes stands at the line that does
    let (line, col, message) = match &d.file {
        None => (d.line - 1, d.col - 1, d.message.clone()),
        Some(f) => {
            let name = Path::new(f).file_name().unwrap_or_default().to_string_lossy().into_owned();
            let at = text.lines().position(|l| l.trim_start().starts_with("//include") && l.contains(&name)).unwrap_or(0);
            (at, 0, d.line_in(f).replace("warning: ", ""))
        }
    };
    let l = text.lines().nth(line).unwrap_or("");
    let from: String = l.chars().take(col).collect();
    let rest = &l[from.len()..];
    let word = if d.file.is_some() { rest } else { &rest[..rest.char_indices().skip(1).find(|(_, c)| c.is_whitespace()).map_or(rest.len(), |(i, _)| i)] };
    map! { "range": range(line, units(&from), units(&from) + units(word)), "severity": 2usize, "source": "mato", "message": message }
}

/// how the protocol counts a line's characters
fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// the byte that is `col` of them from the beginning
fn byte(line: &str, col: usize) -> usize {
    let mut n = 0;
    for (i, c) in line.char_indices() {
        if n >= col {
            return i;
        }
        n += c.len_utf16();
    }
    line.len()
}

fn range(line: usize, from: usize, to: usize) -> Json {
    let at = |col: usize| map! { "line": line, "character": col };
    map! { "start": at(from), "end": at(to) }
}

/// `file:///a/b%20c.md` as a path; "" for anything else
fn path_of(uri: &str) -> String {
    let Some(p) = uri.strip_prefix("file://") else { return String::new() };
    let mut out = Vec::new();
    let mut b = p.as_bytes().iter().copied();
    while let Some(c) = b.next() {
        let code = if c == b'%' { u8::from_str_radix(&b.clone().take(2).map(char::from).collect::<String>(), 16).ok() } else { None };
        if code.is_some() {
            b.nth(1);
        }
        out.push(code.unwrap_or(c));
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn uri_of(path: &Path) -> String {
    use std::fmt::Write;
    let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
    let mut out = String::from("file://");
    for b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(b) {
            out.push(char::from(*b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// a document with what can be named in it
struct Doc<'a> {
    text: &'a str,
    uri: &'a str,
    path: String,
    included: Vec<Included>,
    headings: Vec<Heading>,
    /// the names of figures, tables and formulas
    figures: Vec<String>,
    works: Vec<(PathBuf, Vec<Entry>)>,
}

/// what is at a place of the text
#[derive(Debug, PartialEq)]
enum Named<'t> {
    Anchor(&'t str),
    Work(&'t str),
    File(&'t str),
}

/// the commands, and what they do
const COMMANDS: [(&str, &str); 10] = [
    ("pagebreak", "a new page"),
    ("space", "room for so many lines: //space 2"),
    ("keep", "a new page, unless so many lines fit: //keep 5"),
    ("columns", "columns from here on: //columns 2"),
    ("toc", "the table of contents; //toc 2 for two levels"),
    ("figures", "the list of figures"),
    ("tables", "the list of tables"),
    ("index", "the index"),
    ("bibliography", "the works cited; all with //bibliography all"),
    ("include", "another file's text: //include chapter.md"),
];

const PICTURES: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "svg", "pdf"];

/// kinds of completion items: an editor's icons
const REFERENCE: usize = 18;
const KEYWORD: usize = 14;
const PROPERTY: usize = 10;
const VALUE: usize = 12;
const FILE: usize = 17;
const FOLDER: usize = 19;

impl<'a> Doc<'a> {
    fn new(text: &'a str, uri: &'a str) -> Doc<'a> {
        let path = path_of(uri);
        let (mut tree, included) = if path.is_empty() {
            (Parser::parse(text), Vec::new())
        } else {
            let p = Parser::parse_file(text, &path);
            (p.tree, p.included)
        };
        let (headings, figures) = lint::targets(&tree, Texts { text, included: &included });
        let works = if path.is_empty() { Vec::new() } else { bibliography::works(&mut tree, &path) };
        tree.dispose();
        Doc { text, uri, path, included, headings, figures, works }
    }

    fn line(&self, n: usize) -> &'a str {
        self.text.lines().nth(n).unwrap_or("")
    }

    /// is the line one of the meta data?
    fn in_meta(&self, line: usize) -> bool {
        let mut lines = self.text.lines();
        line > 0 && lines.next().is_some_and(|l| l.trim_end() == "---") && !lines.take(line).any(|l| l.trim_end() == "---")
    }

    fn in_code(&self, line: usize) -> bool {
        self.text.lines().take(line).filter(|l| l.trim_start().starts_with("```")).count() % 2 == 1
    }

    fn completion(&self, line: usize, col: usize) -> Json {
        let l = self.line(line);
        let before = &l[..byte(l, col)];
        // what is typed of it so far goes
        let items = |typed: &str, all: Vec<(String, usize, String)>| {
            let (from, to) = (units(&before[..before.len() - typed.len()]), units(before));
            let item = |(label, kind, detail): (String, usize, String)| {
                map! { "label": &label, "kind": kind, "detail": detail, "filterText": &label, "textEdit": map! { "range": range(line, from, to), "newText": &label } }
            };
            Json::from(all.into_iter().map(item).collect::<Vec<_>>())
        };
        if self.in_meta(line) {
            let Some((key, value)) = before.split_once(':') else {
                return items(before, lint::KEYS.iter().map(|k| (k.to_string(), PROPERTY, String::new())).collect());
            };
            let value = value.trim_start();
            return match key.trim() {
                "lang" => items(value, mato::lang::Lang::ALL.iter().map(|l| (l.code().to_string(), VALUE, String::new())).collect()),
                "style" => items(value, mato::styles::listed().map(|s| (s.name.to_string(), VALUE, s.summary().to_string())).chain(self.files(value, &["css"])).collect()),
                "bibliography" => items(value, self.files(value, &["bib"])),
                "cover" => items(value, self.files(value, &PICTURES[..5])),
                _ => Json::Null,
            };
        }
        if self.in_code(line) {
            return Json::Null;
        }
        if let Some(typed) = before.trim_start().strip_prefix("//") {
            if let Some(path) = typed.strip_prefix("include ") {
                return items(path.trim_start(), self.files(path.trim_start(), &["md", "markdown"]));
            }
            if !typed.contains(' ') {
                return items(typed, COMMANDS.map(|(c, what)| (c.to_string(), KEYWORD, what.to_string())).into());
            }
        }
        if let Some(typed) = before.trim_start().strip_prefix("> [!").filter(|t| !t.contains(']')) {
            return items(typed, ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"].map(|k| (k.to_string(), KEYWORD, String::new())).into());
        }
        if let Some((text, typed)) = before.rsplit_once("](").filter(|(_, t)| !t.contains(')')) {
            // (`[a [b](c) d](`: the bracket next before is near enough)
            if text.rfind('[').is_some_and(|i| text[..i].ends_with('!')) {
                return items(typed, self.files(typed, &PICTURES));
            }
            return match typed.strip_prefix('#') {
                Some(typed) => items(typed, self.anchors("")),
                None => items(typed, self.anchors("#").into_iter().chain(self.files(typed, &["md", "pdf"])).collect()),
            };
        }
        if let Some((text, typed)) = before.rsplit_once('@') {
            let word = text.chars().next_back().is_some_and(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '/' | '\\' | '+'));
            if !word && (typed.is_empty() || bibliography::key_len(typed) == Some(typed.trim_end_matches([':', '.', '-', '/', '+', '#']).len())) {
                return items(typed, self.works.iter().flat_map(|w| &w.1).map(|e| (e.key.clone(), REFERENCE, about(e))).collect());
            }
        }
        Json::Null
    }

    fn anchors(&self, sign: &str) -> Vec<(String, usize, String)> {
        let headings = self.headings.iter().filter(|h| !h.anchor.is_empty()).map(|h| (format!("{sign}{}", h.anchor), REFERENCE, h.text.clone()));
        headings.chain(self.figures.iter().map(|f| (format!("{sign}{f}"), REFERENCE, "figure, table or formula".into()))).collect()
    }

    /// the files with one of these endings where `typed` points, and the
    /// directories, as they are written in the document
    fn files(&self, typed: &str, endings: &[&str]) -> Vec<(String, usize, String)> {
        if self.path.is_empty() || typed.contains("://") {
            return Vec::new();
        }
        let shown = typed.rfind('/').map_or("", |i| &typed[..=i]);
        let mut out = Vec::new();
        for e in std::fs::read_dir(mato::parent_dir(&self.path).join(shown)).into_iter().flatten().flatten() {
            let Ok(name) = e.file_name().into_string() else { continue };
            if name.starts_with('.') {
                continue;
            }
            if e.path().is_dir() {
                out.push((format!("{shown}{name}/"), FOLDER, String::new()));
            } else if Path::new(&name).extension().is_some_and(|x| endings.iter().any(|w| x.eq_ignore_ascii_case(w))) {
                out.push((format!("{shown}{name}"), FILE, String::new()));
            }
        }
        out.sort();
        out
    }

    fn named(&self, line: usize, col: usize) -> Option<Named<'a>> {
        let l = self.line(line);
        if self.in_code(line) {
            return None;
        }
        if let Some(p) = l.trim_start().strip_prefix("//include ") {
            return Some(Named::File(p.trim()));
        }
        let at = byte(l, col);
        for (i, _) in l.match_indices("(#") {
            let end = l[i..].find(')').map_or(l.len(), |n| i + n);
            // (from anywhere in the link, its text too)
            let from = l[..i].rfind('[').unwrap_or(i);
            if (from..=end).contains(&at) {
                return Some(Named::Anchor(&l[i + 2..end]));
            }
        }
        l.match_indices('@').find_map(|(i, _)| {
            let n = bibliography::key_len(&l[i + 1..])?;
            (i..=i + 1 + n).contains(&at).then(|| Named::Work(&l[i + 1..i + 1 + n]))
        })
    }

    fn heading(&self, anchor: &str) -> Option<&Heading> {
        let name = mato::process::anchors::resolve(anchor, |n| self.headings.iter().any(|h| h.anchor == n))?;
        self.headings.iter().find(|h| h.anchor == name)
    }

    fn definition(&self, line: usize, col: usize) -> Json {
        let to = |file: Option<&Path>, line: usize| map! { "uri": file.map_or_else(|| self.uri.to_string(), uri_of), "range": range(line, 0, 0) };
        let found = match self.named(line, col) {
            Some(Named::Anchor(a)) => match self.heading(a) {
                Some(h) => h.at.as_ref().map(|(file, n)| to(file.as_deref().map(Path::new), n - 1)),
                None if self.figures.iter().any(|f| f == a) => {
                    // the name at the end of a caption, or a formula's label
                    let has = |l: &str| l.contains(&format!("/{a}/")) || l.contains(&format!("\\label{{{a}}}"));
                    let texts = std::iter::once((None, self.text)).chain(self.included.iter().map(|i| (Some(Path::new(&i.path)), i.text.as_str())));
                    texts.into_iter().find_map(|(file, t)| t.lines().position(has).map(|n| to(file, n)))
                }
                None => None,
            },
            Some(Named::Work(key)) => self.works.iter().find(|w| w.1.iter().any(|e| e.key == key)).and_then(|(file, _)| {
                let text = std::fs::read(file).ok()?;
                let text = String::from_utf8_lossy(&text);
                let is = |l: &str| l.trim_start().starts_with('@') && l.split_once('{').is_some_and(|(_, k)| k.trim().trim_end_matches(',') == key || k.trim_start().strip_prefix(key).is_some_and(|r| r.trim_start().starts_with(',')));
                let n = text.lines().position(is).unwrap_or(0);
                Some(to(Some(file), n))
            }),
            Some(Named::File(f)) => Some(mato::parent_dir(&self.path).join(f)).filter(|p| !self.path.is_empty() && p.is_file()).map(|p| to(Some(&p), 0)),
            None => None,
        };
        found.unwrap_or(Json::Null)
    }

    fn hover(&self, line: usize, col: usize) -> Json {
        let says = match self.named(line, col) {
            Some(Named::Anchor(a)) => self.heading(a).map(|h| h.text.clone()),
            Some(Named::Work(key)) => self.works.iter().flat_map(|w| &w.1).find(|e| e.key == key).map(about),
            _ => {
                let word = self.line(line).trim_start().strip_prefix("//").and_then(|l| l.split_whitespace().next());
                COMMANDS.iter().find(|c| Some(c.0) == word && !self.in_code(line)).map(|c| c.1.to_string())
            }
        };
        says.map_or(Json::Null, |s| map! { "contents": map! { "kind": "plaintext", "value": s } })
    }

    /// the headings of the document itself, as a tree
    fn symbols(&self) -> Json {
        let own: Vec<(&Heading, usize)> = self.headings.iter().filter_map(|h| h.at.as_ref().filter(|a| a.0.is_none()).map(|a| (h, a.1 - 1))).collect();
        self.tree(&own, self.text.lines().count())
    }

    fn tree(&self, all: &[(&Heading, usize)], end: usize) -> Json {
        let mut out = Vec::new();
        let mut i = 0;
        while i < all.len() {
            let (h, line) = all[i];
            let next = all[i + 1..].iter().position(|(o, _)| o.level <= h.level).map_or(all.len(), |n| i + 1 + n);
            let below = all.get(next).map_or(end, |n| n.1).max(line + 1);
            let name = if h.text.trim().is_empty() { "#" } else { h.text.as_str() };
            let whole = map! { "start": map! { "line": line, "character": 0usize }, "end": map! { "line": below, "character": 0usize } };
            // (15: a string, which editors show for a heading)
            out.push(map! { "name": name, "kind": 15usize, "range": whole, "selectionRange": range(line, 0, units(self.line(line))), "children": self.tree(&all[i + 1..next], below) });
            i = next;
        }
        out.into()
    }
}

/// "Knuth 1984: The TeXbook"
fn about(e: &Entry) -> String {
    let people = [e.names("author"), e.names("editor")].into_iter().find(|n| !n.names.is_empty());
    let who = people.map(|n| match &n.names[..] {
        [a] if !n.others => a.short(),
        [a, b] if !n.others => format!("{}, {}", a.short(), b.short()),
        [a, ..] => format!("{} et al.", a.short()),
        [] => String::new(),
    });
    let head: Vec<String> = [who, e.year()].into_iter().flatten().collect();
    let title = e.get(&["title"]).unwrap_or_default();
    if head.is_empty() { title } else { format!("{}: {title}", head.join(" ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a server with `text` open, in a directory with a bibliography
    fn open(text: &str) -> (Server, String, PathBuf) {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("mato lsp-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("references.bib"), "x\n@book{knuth1984,\n author = {Donald E. Knuth}, title = {The {\\TeX}book}, year = 1984}\n").unwrap();
        std::fs::write(dir.join("a b.png"), "").unwrap();
        std::fs::write(dir.join("two.md"), "## Zwei\n\n_open\n").unwrap();
        let uri = uri_of(&dir.join("a.md"));
        let mut s = Server::default();
        s.handle(&map! { "method": "textDocument/didOpen", "params": map! { "textDocument": map! { "uri": &uri, "text": text } } });
        (s, uri, dir)
    }

    /// what is offered at the `|` in the text
    fn offered(text: &str) -> Vec<String> {
        let (r, dir) = ask("completion", text);
        std::fs::remove_dir_all(dir).unwrap();
        let Json::List(l) = r else { return Vec::new() };
        l.iter().map(|i| i.str("textEdit.newText").unwrap().to_string()).collect()
    }

    fn ask(what: &str, text: &str) -> (Json, PathBuf) {
        let at = text.find('|').unwrap();
        let line = text[..at].matches('\n').count();
        let col = units(text[..at].rsplit('\n').next().unwrap());
        let (mut s, uri, dir) = open(&text.replacen('|', "", 1));
        let m = map! { "id": 7usize, "method": format!("textDocument/{what}"), "params": map! { "textDocument": map! { "uri": uri }, "position": map! { "line": line, "character": col } } };
        (s.handle(&m)[0].get("result").unwrap().clone(), dir)
    }

    #[test]
    fn completes() {
        assert_eq!(offered("# Über uns\n\n🍅 [x](#ü|\n"), ["über-uns"]);
        assert_eq!(offered("# A\n\n[x](|)\n"), ["#a", "two.md"]);
        assert_eq!(offered("so [@kn|\n"), ["knuth1984"]);
        assert!(offered("me@kn|\n").is_empty() && offered("```\n//to|\n```\n").is_empty());
        assert_eq!(offered("//|\n"), lint::COMMANDS);
        assert_eq!(offered("//include t|\n"), ["two.md"]);
        assert_eq!(offered("![x](|\n"), ["a b.png"]);
        assert_eq!(offered("---\nlang: |\n---\n"), ["en", "de", "fr", "es", "it", "nl"]);
        assert_eq!(offered("---\nti|\n---\n"), lint::KEYS);
        assert_eq!(offered("> [!W|\n").len(), 5);
    }

    #[test]
    fn what_is_typed_is_replaced_in_the_editors_units() {
        let (r, dir) = ask("completion", "# Ab c\n\n🍅ü [x](#ab-|\n");
        std::fs::remove_dir_all(dir).unwrap();
        let Json::List(l) = r else { panic!() };
        assert_eq!((l[0].num("textEdit.range.start.character"), l[0].num("textEdit.range.end.character")), (Some(9), Some(12)));
    }

    #[test]
    fn goes_there() {
        let to = |text: &str| {
            let (r, dir) = ask("definition", text);
            std::fs::remove_dir_all(dir).unwrap();
            r.str("uri").map(|u| (u.rsplit('/').next().unwrap().to_string(), r.num("range.start.line").unwrap()))
        };
        assert_eq!(to("[th|ere](#two)\n\n# Two\n"), Some(("a.md".into(), 2)));
        assert_eq!(to("See @knuth|1984.\n"), Some(("references.bib".into(), 1)));
        assert_eq!(to("//include tw|o.md\n"), Some(("two.md".into(), 0)));
        assert_eq!(to("//include two.md\n\n[x](#zw|ei)\n"), Some(("two.md".into(), 0)));
        assert_eq!(to("[figure #](#f|)\n\n![F/f/](a.svg)\n"), Some(("a.md".into(), 2)));
        assert_eq!(to("no|thing\n"), None);
    }

    #[test]
    fn says_what_it_is() {
        let (r, dir) = ask("hover", "See [@kn|uth1984].\n");
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(r.str("contents.value"), Some("Knuth 1984: The TeXbook"));
    }

    #[test]
    fn warnings_where_they_belong() {
        let (mut s, _, dir) = open("🍅 [x](#no) a\n\n//include two.md\n\n[@knuth1984]\n\n//bibliography\n");
        let all = s.check();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(all.len() == 1 && s.check().is_empty());
        let Some(Json::List(l)) = all[0].get("params.diagnostics") else { panic!() };
        let at = |d: &Json| (d.num("range.start.line").unwrap(), d.num("range.start.character").unwrap(), d.num("range.end.character").unwrap());
        assert_eq!(l.iter().map(at).collect::<Vec<_>>(), [(0, 6, 11), (2, 0, 16)], "{l:?}");
        assert!(l[1].str("message").unwrap().contains("two.md:3:"));
    }

    #[test]
    fn headings_as_a_tree() {
        let (mut s, uri, dir) = open("# A\n\n## B\n\n### C\n\n## D\n\n# E\n");
        let r = s.handle(&map! { "id": 1usize, "method": "textDocument/documentSymbol", "params": map! { "textDocument": map! { "uri": uri } } });
        std::fs::remove_dir_all(dir).unwrap();
        fn names(j: &Json) -> String {
            let Json::List(l) = j else { return String::new() };
            l.iter().map(|s| format!("{}{}({})", s.str("name").unwrap(), s.num("range.end.line").unwrap(), names(s.get("children").unwrap()))).collect()
        }
        assert_eq!(names(r[0].get("result").unwrap()), "A8(B6(C6())D8())E9()");
    }

    #[test]
    fn unknown_questions_have_an_answer_too() {
        let mut s = Server::default();
        assert!(s.handle(&map! { "id": 1usize, "method": "x/y" })[0].get("error").is_some());
        assert!(s.handle(&map! { "method": "$/x" }).is_empty() && s.handle(&map! { "id": 1usize, "result": Json::Null }).is_empty());
        assert_eq!(COMMANDS.map(|c| c.0), lint::COMMANDS);
        assert_eq!(path_of(&uri_of(Path::new("/a b/ü%.md"))), "/a b/ü%.md");
        assert_eq!(path_of("untitled:1"), "");
    }

    #[test]
    fn messages_from_a_stream() {
        let mut r = "Content-Type: x\r\nContent-Length: 2\r\n\r\n{}Content-Length: 4\r\n\r\nnullContent-Length: 9\r\n\r\n{".as_bytes();
        assert_eq!([message(&mut r), message(&mut r), message(&mut r)], [Some("{}".into()), Some("null".into()), None]);
    }
}
