//! citations and the list of what they cite: `[@knuth1984, p. 3]` and
//! `@knuth1984` become text with a link, `//bibliography` the works cited,
//! from the `.bib` file the document names (`bibliography: books.bib`) or
//! that lies next to it (`references.bib`, `quellen.bib`).
//!
//! The one format there is keeps to what most readers know from books:
//! no CSL, no journal's own rules.
use super::canonicalize::replace_old_style_figures;
use crate::bibtex::{self, Entry, Name, Names};
use crate::lang::Lang;
use crate::config::{Citations, Config};
use crate::syntax::{lit, Reference, Tree};
use crate::{m_trc, parent_dir, Process};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const FILES: [&str; 2] = ["references.bib", "quellen.bib"];

/// one work in a citation: `see @key, p. 3`
#[derive(Debug, Clone, PartialEq)]
struct Cited {
    before: String,
    /// `-@key`: the year alone
    year_only: bool,
    key: String,
    after: String,
}

/// the length of the key at the start of `s`, which follows an `@`: letters,
/// digits and `_`, within it also `: . - / + #`
#[must_use]
pub fn key_len(s: &str) -> Option<usize> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    if !s.starts_with(word) {
        return None;
    }
    let n = s.find(|c: char| !word(c) && !":.-/+#".contains(c)).unwrap_or(s.len());
    Some(s[..n].trim_end_matches(|c| !word(c)).len())
}

/// where a key's `@` is in `s`: not within a word, as in `me@example.com`
fn key_at(s: &str) -> Option<(usize, usize)> {
    s.match_indices('@').find_map(|(i, _)| {
        let within = s[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '/' | '\\' | '+'));
        if within { None } else { key_len(&s[i + 1..]).map(|n| (i, n)) }
    })
}

/// is this, the text between two brackets, a citation?
#[must_use]
pub fn is_citation(inner: &str) -> bool {
    inner.contains('@') && inner.split(';').all(|p| key_at(p).is_some())
}

/// the works of a citation as written, `[…]`, `@key` or `@key [p. 3]`, and
/// whether it is one in brackets
fn cited(raw: &str) -> (Vec<Cited>, bool) {
    let raw = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(inner) = raw.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        let one = |p: &str| {
            let (i, n) = key_at(p)?;
            let before = p[..i].trim_start();
            let (before, year_only) = before.strip_suffix('-').map_or((before, false), |b| (b, true));
            let after = p[i + 1 + n..].trim();
            let after = after.strip_prefix(',').unwrap_or(after).trim();
            Some(Cited { before: before.trim().into(), year_only, key: p[i + 1..i + 1 + n].into(), after: after.into() })
        };
        return (inner.split(';').filter_map(one).collect(), true);
    }
    let n = key_len(&raw[1..]).unwrap_or(0);
    let after = raw[1 + n..].trim().trim_start_matches('[').trim_end_matches(']').trim();
    (vec![Cited { before: String::new(), year_only: false, key: raw[1..=n].into(), after: after.into() }], false)
}

/// what a document says about its bibliography
#[derive(Default)]
struct Found {
    /// `bibliography:` in the meta data
    named: Option<String>,
    /// every citation as written
    citations: Vec<String>,
    /// there is a `//bibliography`, and it wants every entry
    list: Option<bool>,
}

/// `//bibliography` or `//bibliography all`
fn list_command(line: &str) -> Option<bool> {
    match line.split_whitespace().collect::<Vec<_>>()[..] {
        ["bibliography"] => Some(false),
        ["bibliography", "all"] => Some(true),
        _ => None,
    }
}

fn find(tree: &mut Tree) -> Found {
    let mut f = Found::default();
    tree.each_in_order(|t| match t {
        Tree::MetaDataItem(k, v) if k.trim().eq_ignore_ascii_case("bibliography") => f.named = Some(v.trim().trim_matches(['"', '\'']).to_string()),
        Tree::Cite(_, raw) => f.citations.push(raw.clone()),
        Tree::PassThrough(line) => {
            if let Some(all) = list_command(line) {
                f.list = Some(f.list.unwrap_or(false) || all);
            }
        }
        _ => {}
    });
    f
}

/// the names of the document's files, relative to it
fn names(found: &Found, dir: &Path) -> Vec<String> {
    match &found.named {
        Some(n) => n.split(',').map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect(),
        None => FILES.iter().filter(|f| dir.join(f).is_file()).take(1).map(|f| f.to_string()).collect(),
    }
}

/// the files the citations of a text come from; none if it has no citations
#[must_use]
pub fn files(tree: &mut Tree, source_file: &str) -> Vec<PathBuf> {
    let found = find(tree);
    if found.citations.is_empty() && found.list.is_none() {
        return Vec::new();
    }
    let dir = parent_dir(source_file);
    names(&found, &dir).into_iter().map(|n| dir.join(n)).collect()
}

/// the document's bibliography, cited or not: its files as far as they can
/// be read, and their entries
#[must_use]
pub fn works(tree: &mut Tree, source_file: &str) -> Vec<(PathBuf, Vec<Entry>)> {
    let dir = parent_dir(source_file);
    let read = |n: String| {
        let path = dir.join(n);
        let bytes = std::fs::read(&path).ok()?;
        Some((path, bibtex::read(&String::from_utf8_lossy(&bytes)).entries))
    };
    names(&find(tree), dir).into_iter().filter_map(read).collect()
}

/// the entries of the document's files; None: it has no such file
struct Library {
    entries: Vec<Entry>,
    problems: Vec<String>,
}

fn library(found: &Found, source_file: &str) -> Option<Library> {
    let dir = parent_dir(source_file);
    let files = names(found, &dir);
    if files.is_empty() {
        return None;
    }
    let mut lib = Library { entries: Vec::new(), problems: Vec::new() };
    for name in files {
        match std::fs::read(dir.join(&name)) {
            Ok(bytes) => {
                let f = bibtex::read(&String::from_utf8_lossy(&bytes));
                lib.problems.extend(f.problems.into_iter().map(|(line, m)| format!("{name}:{line}: {m}, left out")));
                for e in f.entries {
                    if lib.entries.iter().any(|o| o.key == e.key) {
                        lib.problems.push(format!("{name}: a second entry '{}', left out", e.key));
                    } else {
                        lib.entries.push(e);
                    }
                }
            }
            Err(e) => lib.problems.push(format!("cannot read the bibliography '{name}': {e}")),
        }
    }
    Some(lib)
}

/// what is wrong with the document's citations: a piece of its text to
/// find the place by, and the message; `in_notes`: do the works stand in
/// notes, so that there may be no list?
#[must_use]
pub fn check(tree: &mut Tree, source_file: &str, in_notes: impl FnOnce() -> bool) -> Vec<(String, String)> {
    let found = find(tree);
    if found.citations.is_empty() && found.list.is_none() {
        return Vec::new();
    }
    let brackets = found.citations.iter().find(|c| c.starts_with('['));
    let Some(lib) = library(&found, source_file) else {
        // (an @name in a text without one is just that)
        let at = if found.list.is_some() { Some("//bibliography".to_string()) } else { brackets.cloned() };
        let message = format!("no bibliography: name its file in the meta data ('bibliography: books.bib') or call it {}", FILES[0]);
        return at.map(|at| (at, message)).into_iter().collect();
    };
    let mut out: Vec<(String, String)> = lib.problems.into_iter().map(|m| ("bibliography:".to_string(), m)).collect();
    let mut any = false;
    for raw in &found.citations {
        for c in cited(raw).0 {
            if lib.entries.iter().any(|e| e.key == c.key) {
                any = true;
            } else {
                let more = if raw.starts_with('[') { "" } else { " ('\\@' is just the sign)" };
                let problem = (raw.clone(), format!("no entry '{}' in the bibliography, taken as text{more}", c.key));
                if !out.contains(&problem) {
                    out.push(problem);
                }
            }
        }
    }
    if any && found.list.is_none() && !in_notes() {
        out.push((found.citations[0].clone(), "citations, but no '//bibliography' line for the list of works".into()));
    }
    out
}

#[derive(Debug)]
pub struct Bibliography {
    source_file: String,
    how: Citations,
    lang: Lang,
    old_style: bool,
}

/// `old_style`: figures as in the running text
pub fn new(config: &Config, old_style: bool) -> Box<dyn Process> {
    Box::new(Bibliography {
        source_file: config.source_file.clone(),
        how: config.citations,
        lang: Lang::of(&config.lang).unwrap_or_default(),
        old_style,
    })
}

impl Process for Bibliography {
    fn process(&mut self, mut exp: Tree) -> Tree {
        m_trc!("{:?}", self);
        let found = find(&mut exp);
        if found.citations.is_empty() && found.list.is_none() {
            return exp;
        }
        let lib = library(&found, &self.source_file).map(|l| l.entries).unwrap_or_default();
        let words = Words { lang: self.lang, old_style: self.old_style };
        let list = List::new(&lib, &found, self.how == Citations::Numbers, words);
        if self.how.in_notes() {
            let mut notes = Notes { list: &list, margin: self.how == Citations::MarginNotes, seen: HashSet::new() };
            exp = notes.set(exp, false);
        }
        let mut place = Some(());
        exp.each_in_order(|t| match t {
            Tree::Cite(as_text, raw) => {
                let new = list.citation(raw).unwrap_or_else(|| std::mem::replace(as_text, Tree::Empty()));
                *t = new;
            }
            Tree::PassThrough(line) if list_command(line).is_some() => {
                // (one list, or the links would have two ends)
                *t = match place.take() {
                    Some(()) if !list.works.is_empty() => Tree::Bibliography(list.references()),
                    _ => Tree::Empty(),
                };
            }
            _ => {}
        });
        exp
    }
}

/// the works a document cites, in the order of the list
struct List<'a> {
    works: Vec<Work<'a>>,
    at: HashMap<&'a str, usize>,
    numbers: bool,
    /// there is a list the citations can lead to
    links: bool,
    words: Words,
}

struct Work<'a> {
    entry: &'a Entry,
    /// "Knuth and Plass"
    who: String,
    /// "1984b"
    year: String,
}

impl<'a> List<'a> {
    fn new(lib: &'a [Entry], found: &Found, numbers: bool, words: Words) -> List<'a> {
        let by_key: HashMap<&str, &Entry> = lib.iter().map(|e| (e.key.as_str(), e)).collect();
        let mut entries: Vec<&Entry> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for c in found.citations.iter().flat_map(|raw| cited(raw).0) {
            if let Some(e) = by_key.get(c.key.as_str()) {
                if seen.insert(e.key.as_str()) {
                    entries.push(e);
                }
            }
        }
        let in_order = entries.len();
        if found.list == Some(true) {
            entries.extend(lib.iter().filter(|e| !seen.contains(e.key.as_str())));
        }
        // numbers go by the text, names by the alphabet
        let from = if numbers { in_order } else { 0 };
        entries[from..].sort_by_cached_key(|e| name_key(e));
        let mut works: Vec<Work> =
            entries.into_iter().map(|entry| Work { entry, who: words.who(entry), year: entry.year().unwrap_or_else(|| words.no_year().into()) }).collect();
        if !numbers {
            // two works of the same people and year: 1984a, 1984b
            let mut same: HashMap<(String, String), Vec<usize>> = HashMap::new();
            for (i, w) in works.iter().enumerate() {
                same.entry((w.who.clone(), w.year.clone())).or_default().push(i);
            }
            for group in same.into_values().filter(|g| g.len() > 1) {
                for (n, i) in group.into_iter().enumerate() {
                    works[i].year.push_str(&letters(n));
                }
            }
        }
        let at = works.iter().enumerate().map(|(i, w)| (w.entry.key.as_str(), i)).collect();
        List { works, at, numbers, links: found.list.is_some(), words }
    }

    /// a citation's text; None: it names no work there is
    fn citation(&self, raw: &str) -> Option<Tree> {
        let (cited, brackets) = cited(raw);
        let known: Vec<Option<(usize, &Work)>> = cited.iter().map(|c| self.at.get(c.key.as_str()).map(|&i| (i, &self.works[i]))).collect();
        if known.iter().all(Option::is_none) {
            return None;
        }
        let mut out = Out::new(self.words);
        let (open, close) = if self.numbers { ("[", "]") } else { ("(", ")") };
        if !brackets {
            let (i, w) = known[0]?;
            // Knuth (1984, p. 3)
            out.text(&w.who);
            out.text("\u{a0}");
            out.text(open);
            let mark = if self.numbers { (i + 1).to_string() } else { w.year.clone() };
            self.link(&mut out, w, &mark);
            self.after(&mut out, &cited[0].after);
            out.text(close);
            return Some(out.tree());
        }
        // [1, 2], but (Knuth 1984; Plass 1981)
        let by = if self.numbers && cited.iter().all(|c| c.after.is_empty() && c.before.is_empty()) { ", " } else { "; " };
        out.text(open);
        for (n, (c, k)) in cited.iter().zip(known).enumerate() {
            if n > 0 {
                out.text(by);
            }
            if !c.before.is_empty() {
                out.marked(&c.before);
                out.text(" ");
            }
            match k {
                Some((i, _)) if self.numbers => self.link(&mut out, &self.works[i], &(i + 1).to_string()),
                Some((_, w)) if c.year_only => self.link(&mut out, w, &w.year),
                Some((_, w)) => self.link(&mut out, w, &format!("{}\u{a0}{}", w.who, w.year)),
                None => out.text(&format!("@{}", c.key)),
            }
            self.after(&mut out, &c.after);
        }
        out.text(close);
        Some(out.tree())
    }

    fn link(&self, out: &mut Out, w: &Work, text: &str) {
        let text = out.words.literal(text);
        out.push(if self.links { Tree::DocRef(anchor(w.entry), Box::new(text)) } else { text });
    }

    fn after(&self, out: &mut Out, after: &str) {
        if !after.is_empty() {
            out.text(", ");
            let pages = self.words.pages(after);
            out.marked(&pages);
        }
    }

    fn references(&self) -> Vec<Reference> {
        self.works
            .iter()
            .enumerate()
            .map(|(i, w)| Reference {
                anchor: anchor(w.entry),
                label: self.numbers.then(|| format!("[{}]", i + 1)),
                text: self.words.reference(w.entry, &w.year, None),
            })
            .collect()
    }
}

/// citations as notes: at the foot of the page or in the margin
struct Notes<'a> {
    list: &'a List<'a>,
    margin: bool,
    /// the works a note has named in full
    seen: HashSet<&'a str>,
}

impl Notes<'_> {
    /// the tree with notes for its citations; `plain`: where no note can
    /// be, in a heading, a caption or another note, they stay in the text
    fn set(&mut self, t: Tree, plain: bool) -> Tree {
        let mut out: Vec<Tree> = Vec::new();
        let mut parts = flat(t).into_iter().peekable();
        while let Some(mut t) = parts.next() {
            let note = match &t {
                Tree::Cite(_, raw) if !plain => self.note(raw),
                _ => None,
            };
            let Some((name, note)) = note else {
                let caption = matches!(t, Tree::Figure(_));
                let within = plain
                    || match t {
                        Tree::Heading(..) | Tree::Footnote(_) | Tree::RightSidenote(_) | Tree::LeftSidenote(_) | Tree::ChapterMark(_) | Tree::Image(..)
                        | Tree::HyperRef(..) | Tree::DocRef(..) => true,
                        // (a cell has no margin)
                        Tree::Table(_) => self.margin,
                        _ => false,
                    };
                for (i, c) in t.children_mut().into_iter().enumerate() {
                    *c = self.set(std::mem::replace(c, Tree::Empty()), within || caption && i == 1);
                }
                out.push(t);
                continue;
            };
            match name {
                Some(name) => out.push(name),
                None => close_up(&mut out),
            }
            // the note follows the punctuation after it
            let after = |c: char| ".,;:!?…".contains(c) || self.margin && c == ')';
            while let Some(Tree::Literal(s) | Tree::EscapeLit(s)) = parts.peek_mut() {
                let n = s.find(|c| !after(c)).unwrap_or(s.len());
                if n > 0 && n == s.len() {
                    out.extend(parts.next());
                    continue;
                }
                if n > 0 {
                    out.push(Tree::Literal(s.drain(..n).collect()));
                }
                // (a margin note is a space itself)
                if self.margin && s.starts_with(' ') {
                    s.remove(0);
                }
                break;
            }
            if self.margin {
                // (a line end right after a margin note ends the paragraph)
                out.extend([Tree::RightSidenote(Box::new(note)), Tree::EscapeLit(String::new())]);
            } else {
                out.push(Tree::Footnote(Box::new(note)));
            }
        }
        let mut out = out.into_iter();
        let first = out.next().unwrap_or(Tree::Empty());
        out.fold(first, Tree::cat)
    }

    /// what a citation leaves in the text, for `@key` the name, and its
    /// note; None: it names no work there is
    fn note(&mut self, raw: &str) -> Option<(Option<Tree>, Tree)> {
        let list = self.list;
        let (cited, brackets) = cited(raw);
        let known: Vec<Option<&Work>> = cited.iter().map(|c| list.at.get(c.key.as_str()).map(|&i| &list.works[i])).collect();
        if known.iter().all(Option::is_none) {
            return None;
        }
        let name = if brackets { None } else { known[0].map(|w| list.words.literal(&w.who)) };
        let mut out = Out::new(list.words);
        for (n, (c, w)) in cited.iter().zip(known).enumerate() {
            if n > 0 {
                out.text("; ");
            }
            if !c.before.is_empty() {
                out.marked(&if n == 0 { capital(&c.before) } else { c.before.clone() });
                out.text(" ");
            }
            match w {
                // where there is a list the note leads to it, and where
                // there is none the first says it all
                Some(w) if !list.links && self.seen.insert(w.entry.key.as_str()) => {
                    let mut full = Out::new(list.words);
                    full.reference(w.entry, &w.year, Some(&c.after));
                    full.unstop();
                    out.last = full.last;
                    out.push(full.tree());
                }
                Some(w) => {
                    list.link(&mut out, w, &format!("{}\u{a0}{}", w.who, w.year));
                    out.last = w.year.chars().next_back().unwrap_or(' ');
                    list.after(&mut out, &c.after);
                }
                None => {
                    out.text(&format!("@{}", c.key));
                    list.after(&mut out, &c.after);
                }
            }
        }
        out.stop();
        Some((name, out.tree()))
    }
}

/// the parts of a chain, and of the chains in it
fn flat(t: Tree) -> Vec<Tree> {
    let mut out = Vec::new();
    let mut stack = vec![t];
    while let Some(t) = stack.pop() {
        match t {
            Tree::Cat(a, b) => stack.extend([*b, *a]),
            t => out.push(t),
        }
    }
    out
}

/// no space before a note's mark, nor a line end
fn close_up(out: &mut Vec<Tree>) {
    if let Some(Tree::Literal(s)) = out.last_mut() {
        s.truncate(s.trim_end_matches(' ').len());
    } else if let [.., before, Tree::LineBreak()] = &out[..] {
        if !matches!(before, Tree::LineBreak() | Tree::Heading(..) | Tree::VSpace()) {
            out.pop();
        }
    }
}

fn anchor(e: &Entry) -> String {
    format!("ref-{}", e.key)
}

/// a, b, … z, aa, ab …
fn letters(mut n: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, char::from(b'a' + (n % 26) as u8));
        if n < 26 {
            return out;
        }
        n = n / 26 - 1;
    }
}

/// those who made it: authors, else editors
fn makers(e: &Entry) -> (Names, bool) {
    let authors = e.names("author");
    if !authors.names.is_empty() {
        return (authors, false);
    }
    (e.names("editor"), true)
}

/// what works are sorted by
fn name_key(e: &Entry) -> (String, String, String, String) {
    let title = e.get(&["title"]).unwrap_or_default();
    let who = makers(e).0.names.iter().map(Name::inverted).collect::<Vec<_>>().join(" ");
    let who = if who.is_empty() { e.get(&["organization", "institution"]).unwrap_or_else(|| title.clone()) } else { who };
    (sorting(&who), e.year().unwrap_or_default(), sorting(&title), e.key.clone())
}

/// letters as in a dictionary: no case, no accents, no punctuation
pub fn sorting(s: &str) -> String {
    const PLAIN: [(&str, &str); 22] = [
        ("äàáâãåāăą", "a"), ("çćčĉċ", "c"), ("ďđð", "d"), ("èéêëēĕėęě", "e"), ("ĝğġģ", "g"), ("ĥħ", "h"), ("ìíîïĩīĭįı", "i"),
        ("ĵ", "j"), ("ķ", "k"), ("ĺļľł", "l"), ("ñńņňǹ", "n"), ("öòóôõøōŏő", "o"), ("ŕŗř", "r"), ("śŝşšș", "s"), ("ţťț", "t"),
        ("üùúûũūŭůűų", "u"), ("ŵ", "w"), ("ýÿŷ", "y"), ("źżž", "z"), ("ß", "ss"), ("æ", "ae"), ("œ", "oe"),
    ];
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        match PLAIN.iter().find(|(from, _)| from.contains(c)) {
            Some((_, to)) => out.push_str(to),
            None if c.is_alphanumeric() => out.push(c),
            None if c.is_whitespace() => out.push(' '),
            None => {}
        }
    }
    out
}

/// what depends on the language
#[derive(Debug, Clone, Copy)]
struct Words {
    lang: Lang,
    old_style: bool,
}

impl Words {
    fn pick(self, words: [&'static str; 6]) -> &'static str {
        self.lang.pick(words)
    }

    /// (Spanish has another one before the sound of an i)
    fn and(self, next: &str) -> &'static str {
        let next = next.to_lowercase();
        if self.lang == Lang::Es && ["i", "í", "hi", "hí"].iter().any(|i| next.starts_with(i)) && !next.starts_with("hie") {
            return " e ";
        }
        self.pick([" and ", " und ", " et ", " y ", " e ", " en "])
    }

    fn others(self) -> &'static str {
        self.pick([" et\u{a0}al.", " u.\u{a0}a.", " et\u{a0}al.", " et\u{a0}al.", " et\u{a0}al.", " e.a."])
    }

    fn no_year(self) -> &'static str {
        self.pick(["n.d.", "o.\u{a0}J.", "s.\u{a0}d.", "s.\u{a0}f.", "s.\u{a0}d.", "z.j."])
    }

    /// a text as a tree: a backslash is one, figures are the text's
    fn literal(self, s: &str) -> Tree {
        self.marked(&s.replace('\\', "\\\\"))
    }

    /// a text that may hold mato's escapes
    fn marked(self, s: &str) -> Tree {
        lit(&if self.old_style { replace_old_style_figures(s.to_string()) } else { s.to_string() })
    }

    /// "Knuth", "Knuth and Plass", "Knuth et al."
    fn who(self, e: &Entry) -> String {
        let (n, _) = makers(e);
        match &n.names[..] {
            [] => e.get(&["organization", "institution", "title"]).unwrap_or_else(|| e.key.clone()),
            [a, _, _, ..] => a.short() + self.others(),
            [a, ..] if n.others => a.short() + self.others(),
            [a] => a.short(),
            [a, b] => a.short() + self.and(&b.short()) + &b.short(),
        }
    }

    /// "3" → "p. 3", "3-5" → "pp. 3–5"; words are left as they are
    fn pages(self, s: &str) -> String {
        let figures = |s: &str| s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || " ,-–f.".contains(c));
        let s = range(s);
        if figures(&s) {
            let one = s.chars().all(|c| c.is_ascii_digit());
            return format!("{}\u{a0}{s}", {
                let pp = if one { "p." } else { "pp." };
                self.pick([pp, "S.", "p.", pp, pp, "p."])
            });
        }
        for p in ["pp. ", "p. ", "S. "] {
            if let Some(rest) = s.strip_prefix(p) {
                return format!("{}\u{a0}{rest}", p.trim_end());
            }
        }
        s
    }

    fn natural(self, n: &Names) -> String {
        self.row(n, Name::natural)
    }

    /// "Knuth, Donald E., Michael F. Plass and …"
    fn row(self, n: &Names, first: fn(&Name) -> String) -> String {
        let mut out = String::new();
        for (i, name) in n.names.iter().enumerate() {
            let name = if i == 0 { first(name) } else { name.natural() };
            if i > 0 {
                out.push_str(if i + 1 == n.names.len() && !n.others { self.and(&name) } else { ", " });
            }
            out.push_str(&name);
        }
        if n.others {
            out.push_str(self.others());
        }
        out
    }

    fn editors(self, n: &Names) -> &'static str {
        let ed = if n.names.len() == 1 && !n.others { " (ed.)" } else { " (eds.)" };
        self.pick([ed, " (Hrsg.)", " (éd.)", ed, " (a cura di)", " (red.)"])
    }

    fn edition(self, e: &str) -> String {
        let n = e.trim_end_matches('.');
        if self.lang == Lang::Fr {
            return match n.parse::<u32>() {
                Ok(1) => "1re\u{a0}éd.".into(),
                Ok(i) => format!("{i}e\u{a0}éd."),
                Err(_) if n.to_lowercase().split(' ').any(|w| w == "éd" || w == "édition") => e.into(),
                Err(_) => format!("{n} éd."),
            };
        }
        if self.lang == Lang::De {
            return if n.chars().all(|c| c.is_ascii_digit()) {
                format!("{n}.\u{a0}Aufl.")
            } else if n.contains("Auf") {
                e.into()
            } else {
                format!("{n} Aufl.")
            };
        }
        if self.lang != Lang::En {
            return match n.parse::<u32>() {
                Ok(i) => format!("{i}{}", self.pick(["", "", "", ".ª\u{a0}ed.", "ª\u{a0}ed.", "e\u{a0}druk"])),
                Err(_) if n.to_lowercase().split(' ').any(|w| matches!(w, "ed" | "edición" | "edizione" | "druk" | "editie")) => e.into(),
                Err(_) => format!("{n} {}", self.pick(["", "", "", "ed.", "ed.", "druk"])),
            };
        }
        match n.parse::<u32>() {
            Ok(i) => {
                let th = match (i % 10, i % 100) {
                    (_, 11..=13) => "th",
                    (1, _) => "st",
                    (2, _) => "nd",
                    (3, _) => "rd",
                    _ => "th",
                };
                format!("{i}{th}\u{a0}ed.")
            }
            Err(_) if n.to_lowercase().split(' ').any(|w| w == "ed" || w == "edition") => e.into(),
            Err(_) => format!("{n} ed."),
        }
    }

    /// 2026-12-22 as it is, 22.12.2026, or 22/12/2026
    fn date(self, d: &str) -> String {
        let p: Vec<&str> = d.split('-').collect();
        match p[..] {
            [y, m, d] if self.lang == Lang::De && y.len() == 4 => format!("{}.{}.{y}", d.trim_start_matches('0'), m.trim_start_matches('0')),
            [y, m, d] if self.lang == Lang::Fr && y.len() == 4 => format!("{d}/{m}/{y}"),
            [y, m, d] if matches!(self.lang, Lang::Es | Lang::It | Lang::Nl) && y.len() == 4 => {
                [d.trim_start_matches('0'), m.trim_start_matches('0'), y].join(if self.lang == Lang::Nl { "-" } else { "/" })
            }
            _ => d.into(),
        }
    }

    /// an entry in the list; `at`: the place in it that is cited
    fn reference(self, e: &Entry, year: &str, at: Option<&str>) -> Tree {
        let mut o = Out::new(self);
        o.reference(e, year, at);
        o.tree()
    }
}

/// a hyphen between figures is a range's dash
fn range(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let figure = |i: Option<usize>| i.and_then(|i| c.get(i)).is_some_and(char::is_ascii_digit);
    let mut out = String::new();
    for (i, &ch) in c.iter().enumerate() {
        match ch {
            '-' if i > 0 && c[i - 1] == '-' && figure(Some(i + 1)) => {}
            '-' if figure(i.checked_sub(1)) && (figure(Some(i + 1)) || c.get(i + 1) == Some(&'-') && figure(Some(i + 2))) => out.push('\u{2013}'),
            ch => out.push(ch),
        }
    }
    out
}

fn capital(s: &str) -> String {
    let mut it = s.chars();
    it.next().map_or_else(String::new, |c| c.to_uppercase().chain(it).collect())
}

/// a text in pieces, which knows how it ends so far
struct Out {
    parts: Vec<Tree>,
    last: char,
    words: Words,
}

impl Out {
    fn new(words: Words) -> Out {
        Out { parts: Vec::new(), last: '.', words }
    }

    /// an entry as in the list; `at`: the place in it that is cited
    fn reference(&mut self, e: &Entry, year: &str, at: Option<&str>) {
        let words = self.words;
        let title = e.get(&["title"]).map(|t| match e.get(&["subtitle"]) {
            Some(s) => format!("{t}: {s}"),
            None => t,
        });
        let inside = e.get(&["booktitle", "journal", "journaltitle"]);
        // a part of something stands in quotes, a work of its own in italics
        let part = inside.is_some();
        let (n, editors) = makers(e);
        let organization = e.get(&["organization", "institution"]);
        let mut title_done = false;
        if !n.names.is_empty() {
            self.text(&words.row(&n, Name::inverted));
            if editors {
                self.text(words.editors(&n));
            }
        } else if let Some(org) = &organization {
            self.text(org);
        } else if let Some(t) = &title {
            self.title(t, part);
            title_done = true;
        }
        self.text(&format!("{}({year})", if self.parts.is_empty() { "" } else { " " }));
        self.stop();
        if let (Some(t), false) = (&title, title_done) {
            self.title(t, part);
            self.stop();
        }
        let pages = e.get(&["pages"]).map(|p| words.pages(&p));
        let place = e.get(&["location", "address"]);
        let kind = e.kind.as_str();
        let house = match kind {
            "phdthesis" | "mastersthesis" | "thesis" => e.get(&["school", "institution"]),
            _ => e.get(&["publisher", "school"]).or_else(|| if n.names.is_empty() { None } else { organization.clone() }),
        };
        if let Some(journal) = e.get(&["journal", "journaltitle"]) {
            self.italic(&journal);
            let number = e.get(&["number", "issue"]);
            match (e.get(&["volume"]), number) {
                (Some(v), Some(n)) => self.text(&format!(" {v}({n})")),
                (Some(v), None) => self.text(&format!(" {v}")),
                (None, Some(n)) => self.text(&format!(" {n}")),
                (None, None) => {}
            }
            self.next(", ", pages.as_deref());
            self.stop();
        } else {
            if let Some(book) = &inside {
                self.text(words.pick(["In: ", "In: ", "Dans\u{a0}: ", "En: ", "In: ", "In: "]));
                let ed = e.names("editor");
                if !editors && !ed.names.is_empty() {
                    self.text(&(words.natural(&ed) + words.editors(&ed) + ", "));
                }
                self.italic(book);
            }
            let volume = e.get(&["volume"]).map(|v| format!("{}\u{a0}{v}", words.pick(["vol.", "Bd.", "vol.", "vol.", "vol.", "dl."])));
            let edition = e.get(&["edition"]).map(|e| words.edition(&e));
            let sort = match kind {
                "phdthesis" => Some(words.pick(["PhD thesis", "Dissertation", "thèse de doctorat", "tesis doctoral", "tesi di dottorato", "proefschrift"]).to_string()),
                "mastersthesis" => Some(words.pick(["Master’s thesis", "Masterarbeit", "mémoire de master", "trabajo de fin de máster", "tesi di laurea magistrale", "masterscriptie"]).to_string()),
                _ => e.get(&["type", "howpublished"]).filter(|t| !t.starts_with("http")),
            };
            let mut first = inside.is_none();
            for piece in [volume, pages, edition, sort].into_iter().flatten() {
                self.next(if first { "" } else { ", " }, Some(&if first { capital(&piece) } else { piece }));
                first = false;
            }
            self.stop();
            match (place, house) {
                (Some(p), Some(h)) => self.text(&format!("{p}: {h}")),
                (p, h) => self.next("", p.or(h).as_deref()),
            }
            self.stop();
        }
        self.next("", e.get(&["note"]).as_deref());
        self.stop();
        if let Some(at) = at.filter(|a| !a.is_empty()) {
            self.unstop();
            self.text(", ");
            if e.get(&["pages"]).is_some() {
                self.text(words.pick(["here ", "hier ", "ici ", "aquí ", "qui ", "hier "]));
            }
            self.marked(&words.pages(at));
            self.stop();
        }
        let url = match e.verbatim("doi") {
            Some(d) if d.starts_with("http") => Some(d),
            Some(d) => Some(format!("https://doi.org/{d}")),
            None => e.verbatim("url").or_else(|| e.verbatim("howpublished").filter(|h| h.starts_with("http"))),
        };
        if let Some(u) = url {
            self.space();
            let address = lit(&u.replace('\\', "\\\\"));
            self.push(Tree::HyperRef(Box::new(address), Box::new(lit(&u.replace('\\', "\\\\")))));
            if let (Some(d), None) = (e.get(&["urldate"]), e.get(&["doi"])) {
                self.text(&format!(" ({}\u{a0}{})", words.pick(["accessed", "besucht am", "consulté le", "consultado el", "consultato il", "geraadpleegd op"]), words.date(&d)));
            }
            self.last = 'x';
            self.stop();
        }
    }

    fn push(&mut self, t: Tree) {
        self.parts.push(t);
    }

    fn text(&mut self, s: &str) {
        if let Some(c) = s.chars().next_back() {
            self.last = c;
            self.push(self.words.literal(s));
        }
    }

    fn marked(&mut self, s: &str) {
        self.last = s.chars().next_back().unwrap_or(self.last);
        self.push(self.words.marked(s));
    }

    /// the full stop at the end is taken back, if it was not a word's
    fn unstop(&mut self) {
        if let Some(Tree::Literal(s)) = self.parts.last_mut() {
            let stop = s == ". ";
            s.truncate(if stop { 0 } else { s.trim_end_matches(' ').len() });
            self.last = if stop { 'x' } else { '.' };
        }
    }

    fn space(&mut self) {
        if !self.parts.is_empty() && !self.last.is_whitespace() {
            self.push(lit(" "));
        }
    }

    fn italic(&mut self, s: &str) {
        self.last = s.chars().next_back().unwrap_or(self.last);
        let s = self.quotes(s, false);
        self.push(Tree::Italic(Box::new(self.words.literal(&s))));
    }

    fn title(&mut self, s: &str, part: bool) {
        self.space();
        if part {
            self.last = s.chars().next_back().unwrap_or(self.last);
            let s = self.quotes(s, true);
            self.push(Tree::Quote(Box::new(self.words.literal(&s))));
        } else {
            self.italic(s);
        }
    }

    /// the straight quotes in a title as the language has them, single ones
    /// within others
    fn quotes(&self, s: &str, within: bool) -> String {
        let (open, close) = if within { self.words.lang.inner_quotes() } else { self.words.lang.quotes() };
        let mut n = 0;
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            if c == '"' {
                n += 1;
                out.push_str(if n % 2 == 1 { open } else { close });
            } else {
                out.push(c);
            }
        }
        out
    }

    /// a piece that may be missing, and what goes before it
    fn next(&mut self, before: &str, s: Option<&str>) {
        if let Some(s) = s {
            self.text(before);
            self.text(s);
        }
    }

    /// a full stop and a space, unless the sentence has ended already
    fn stop(&mut self) {
        match self.last {
            ' ' => {}
            '.' | '?' | '!' | '…' => {
                if !self.parts.is_empty() {
                    self.text(" ");
                }
            }
            _ => self.text(". "),
        }
        self.last = ' ';
    }

    fn tree(mut self) -> Tree {
        // no space at the end
        if let Some(Tree::Literal(s)) = self.parts.last_mut() {
            s.truncate(s.trim_end_matches(' ').len());
        }
        let mut parts = self.parts.into_iter();
        let first = parts.next().unwrap_or(Tree::Empty());
        parts.fold(first, Tree::cat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Parser;

    const BIB: &str = r#"
@article{kp81, author = {Donald E. Knuth and Plass, Michael F.}, title = {Breaking Paragraphs into Lines},
  journal = {Software: Practice and Experience}, volume = 11, number = 11, pages = {1119--1184}, year = 1981, doi = {10.1002/spe.4380111102}}
@book{tex, author = {Knuth, Donald E.}, title = {The {\TeX}book}, publisher = {Addison-Wesley}, address = {Reading}, year = 1984}
@book{mf, author = {Knuth, Donald E.}, title = {The {METAFONT}book}, publisher = {Addison-Wesley}, year = 1984}
@book{bring, author = {Bringhurst, Robert}, title = {The Elements of Typographic Style}, edition = {4}, year = {2012}, location = {Vancouver}, publisher = {Hartley \& Marks}}
@incollection{part, author = {Anna {\"O}st and B. Zwei and C. Drei}, title = {What is a "page"?}, booktitle = {On Books}, editor = {Ed Itor}, pages = {7}, year = 2001}
@online{web, title = {Pikchr}, url = {https://pikchr.org/}, urldate = {2026-12-02}}
"#;

    fn words(german: bool) -> Words {
        Words { lang: if german { Lang::De } else { Lang::En }, old_style: false }
    }

    fn run(text: &str, numbers: bool, german: bool) -> Tree {
        run_as(text, if numbers { Citations::Numbers } else { Citations::AuthorYear }, german)
    }

    fn run_as(text: &str, how: Citations, german: bool) -> Tree {
        let dir = std::env::temp_dir().join(format!("mato-bib-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("references.bib"), BIB).unwrap();
        let mut p = Bibliography { source_file: dir.join("a.md").display().to_string(), how, lang: if german { Lang::De } else { Lang::En }, old_style: false };
        let t = p.process(Parser::parse(text).resolve());
        std::fs::remove_dir_all(&dir).unwrap();
        t
    }

    /// a tree's text; links as {text}, italics as _text_
    fn show(t: &Tree) -> String {
        match t {
            Tree::Document(b) => show(b),
            Tree::Cat(..) => t.cat_parts().into_iter().map(show).collect(),
            Tree::Literal(s) => s.replace('\u{a0}', " "),
            Tree::EscapeLit(s) => s.clone(),
            Tree::Italic(b) => format!("_{}_", show(b)),
            Tree::Quote(b) => format!("“{}”", show(b)),
            Tree::DocRef(_, b) => format!("{{{}}}", show(b)),
            Tree::HyperRef(b, _) => show(b),
            Tree::Footnote(b) => format!("^({})", show(b)),
            Tree::RightSidenote(b) => format!(">({})", show(b)),
            Tree::Heading(b, ..) | Tree::BlockQuote(_, b) => show(b),
            Tree::LineBreak() => " ".into(),
            Tree::Bibliography(r) => r.iter().map(|r| format!("\n{}{}", r.label.as_deref().map(|l| format!("{l} ")).unwrap_or_default(), show(&r.text))).collect(),
            _ => String::new(),
        }
    }

    fn cites(text: &str, numbers: bool, german: bool) -> String {
        show(&run(&format!("{text}\n\n//bibliography\n"), numbers, german)).split('\n').next().unwrap().trim_end().to_string()
    }

    #[test]
    fn by_author_and_year() {
        for (text, set) in [
            ("a [@kp81, p. 1119].", "a ({Knuth and Plass 1981}, p. 1119)."),
            ("a [see @bring, 12-15; @kp81].", "a (see {Bringhurst 2012}, pp. 12–15; {Knuth and Plass 1981})."),
            ("@bring says", "Bringhurst ({2012}) says"),
            ("(@bring [ch. 2]) says", "(Bringhurst ({2012}, ch. 2)) says"),
            ("Bringhurst [-@bring] says", "Bringhurst ({2012}) says"),
            ("[@part] and @web.", "({Öst et al. 2001}) and Pikchr ({n.d.})."),
            ("[@tex; @mf]", "({Knuth 1984b}; {Knuth 1984a})"),
            ("[@bring;\n@kp81]", "({Bringhurst 2012}; {Knuth and Plass 1981})"),
        ] {
            assert_eq!(cites(text, false, false), set, "{text}");
        }
        assert_eq!(cites("[@kp81, 1119] [@part]", false, true), "({Knuth und Plass 1981}, S. 1119) ({Öst u. a. 2001})");
    }

    #[test]
    fn by_number_in_the_order_of_the_text() {
        assert_eq!(cites("[@tex] [@bring; @tex] [@kp81, p. 3; @tex] @bring", true, false), "[{1}] [{2}, {1}] [{3}, p. 3; {1}] Bringhurst [{2}]");
        let all = show(&run("[@tex] [@bring]\n\n//bibliography", true, false));
        assert!(all.contains("\n[1] Knuth") && all.contains("\n[2] Bringhurst") && !all.contains("Pikchr"), "{all}");
    }

    #[test]
    fn in_notes() {
        const TEX: &str = "Knuth, Donald E. (1984b). _The TeXbook_. Reading: Addison-Wesley";
        const KP: &str = "Knuth, Donald E. and Michael F. Plass (1981). “Breaking Paragraphs into Lines”. _Software: Practice and Experience_ 11(11), pp. 1119–1184";
        let foot = |t: &str| show(&run_as(t, Citations::Footnotes, false));
        // without a list the first note says it all
        assert_eq!(foot("[@mf] a [@tex, 3]. b [@tex; @mf]"), format!("^(Knuth, Donald E. (1984a). _The METAFONTbook_. Addison-Wesley.) a.^({TEX}, p. 3.) b^(Knuth 1984b; Knuth 1984a.)"));
        assert_eq!(foot("a [see @kp81, 1119], b"), format!("a,^(See {KP}, here p. 1119. https://doi.org/10.1002/spe.4380111102.) b"));
        assert_eq!(foot("a\n[@bring]."), "a.^(Bringhurst, Robert (2012). _The Elements of Typographic Style_. 4th ed. Vancouver: Hartley & Marks.)");
        // with one it is short and leads there
        let first = |t: &str, how, german| show(&run_as(&format!("{t}\n\n//bibliography\n"), how, german)).split('\n').next().unwrap().trim_end().to_string();
        assert_eq!(first("a [@tex, 3-5]: b", Citations::Footnotes, true), "a:^({Knuth 1984}, S. 3–5.) b");
        assert_eq!(first("@web and @bring [ch. 2] say", Citations::Footnotes, false), "Pikchr^({Pikchr n.d.}) and Bringhurst^({Bringhurst 2012}, ch. 2.) say");
        assert_eq!(first("a [@nobody] b [@nobody; @tex]", Citations::Footnotes, false), "a [@nobody] b^(@nobody; {Knuth 1984}.)");
        assert_eq!(first("a (b [@tex]) c", Citations::Footnotes, false), "a (b^({Knuth 1984}.)) c");
        assert_eq!(first("a (b [@tex]) c [@bring]. d", Citations::MarginNotes, false), "a (b)>({Knuth 1984}.)c.>({Bringhurst 2012}.)d");
        // no note in a note or a heading
        assert_eq!(first("a^(b [@tex])", Citations::Footnotes, false), "a^(b ({Knuth 1984}))");
        assert_eq!(first("# a [@tex]", Citations::Footnotes, false), "a ({Knuth 1984})");
    }

    #[test]
    fn what_is_no_citation() {
        for text in ["me@example.com", "[@nobody]", "@nobody", "`[@tex]`", "\\@tex", "[@tex](https://a.b)", "[me@tex.org]", "[a @ b]"] {
            let t = cites(text, false, false);
            assert!(!t.contains('(') || text.contains("https"), "{text}: {t}");
        }
        assert_eq!(cites("[@nobody, _x_; @tex]", false, false), "(@nobody, _x_; {Knuth 1984})");
        assert_eq!(cites("[@nobody, _x_]", false, false), "[@nobody, _x_]");
    }

    #[test]
    fn no_list_no_links() {
        assert_eq!(show(&run("[@bring]", false, false)), "(Bringhurst 2012)");
    }

    #[test]
    fn the_list() {
        let list = show(&run("[@tex]\n\n//bibliography all", false, false));
        let want = "\
Bringhurst, Robert (2012). _The Elements of Typographic Style_. 4th ed. Vancouver: Hartley & Marks.
Knuth, Donald E. (1984a). _The METAFONTbook_. Addison-Wesley.
Knuth, Donald E. (1984b). _The TeXbook_. Reading: Addison-Wesley.
Knuth, Donald E. and Michael F. Plass (1981). “Breaking Paragraphs into Lines”. _Software: Practice and Experience_ 11(11), pp. 1119–1184. https://doi.org/10.1002/spe.4380111102.
Öst, Anna, B. Zwei and C. Drei (2001). “What is a ‘page’?” In: Ed Itor (ed.), _On Books_, p. 7.
_Pikchr_ (n.d.). https://pikchr.org/ (accessed 2026-12-02).";
        assert_eq!(list.split_once('\n').unwrap().1, want);
        let list = show(&run("[@tex]\n\n//bibliography all", false, true));
        for part in ["4. Aufl. Vancouver", "Knuth, Donald E. und Michael F. Plass", "S. 1119–1184", "Ed Itor (Hrsg.), _On Books_, S. 7.", "_Pikchr_ (o. J.). https://pikchr.org/ (besucht am 2.12.2026)."] {
            assert!(list.contains(part), "no '{part}' in {list}");
        }
    }

    #[test]
    fn sparse_entries() {
        for bib in ["@book{x}", "@book{x, year = 1999}", "@article{x, journal = {J}}", "@misc{x, note = {n}}", "@inbook{x, booktitle = {B}, volume = 2}", "@phdthesis{x, author={A B}, school={S}}"] {
            let f = bibtex::read(bib);
            let s = show(&words(false).reference(&f.entries[0], "1999", None));
            assert!(s.ends_with('.') && !s.contains("..") && !s.contains("  ") && !s.starts_with(' '), "{bib}: '{s}'");
        }
    }

    #[test]
    fn small_things() {
        assert_eq!((letters(0), letters(25), letters(26), letters(27)), ("a".into(), "z".into(), "aa".into(), "ab".into()));
        assert_eq!((words(false).edition("Second"), words(false).edition("2nd"), words(true).edition("3")), ("Second ed.".into(), "2nd ed.".into(), "3.\u{a0}Aufl.".into()));
        assert_eq!(range("11--19, 3-4, a-b"), "11–19, 3–4, a-b");
        assert_eq!(key_len("knuth:84. And"), Some(8));
    }

    #[test]
    fn what_is_wrong() {
        let nowhere = "/nonexistent/a.md";
        let of = |text: &str| check(&mut Parser::parse(text), nowhere, || false).into_iter().map(|p| p.1).collect::<Vec<_>>();
        // a list is missed, but not where the works stand in notes
        let dir = std::env::temp_dir().join(format!("mato-bib-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("references.bib"), BIB).unwrap();
        let at = dir.join("a.md").display().to_string();
        let missed = |notes| check(&mut Parser::parse("a [@tex]"), &at, || notes).len();
        assert_eq!((missed(false), missed(true)), (1, 0));
        let from = |text: &str| files(&mut Parser::parse(text), &at);
        assert_eq!(from("a [@tex]"), [dir.join("references.bib")]);
        assert_eq!(from("---\nbibliography: a.bib, b.bib\n---\n\n@tex"), [dir.join("a.bib"), dir.join("b.bib")]);
        assert!(from("no citation").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(of("Hello @you, me@you.com").is_empty());
        assert!(of("[@x]")[0].starts_with("no bibliography"));
        assert!(of("//bibliography")[0].starts_with("no bibliography"));
        let d = of("---\nbibliography: b.bib\n---\n[@x]");
        assert!(d[0].starts_with("cannot read the bibliography 'b.bib'") && d[1].starts_with("no entry 'x'"), "{d:?}");
    }
}
