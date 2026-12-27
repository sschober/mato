//! A document as an e-book: EPUB 3, which is web pages in a zip file.
//!
//! The text is what the HTML renderer writes. Here it is divided into
//! chapters, one file for each, and made XML; links find their way from
//! file to file, notes stand at the end of their chapter, where a reader
//! can show them in a window, and the pictures go into the book.
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use sha2::{Digest, Sha256};

/// what the book says about itself
#[derive(Default)]
pub struct About {
    pub title: Option<String>,
    pub author: Option<String>,
    /// a picture's path
    pub cover: Option<String>,
    pub lang: String,
    /// seconds since 1970
    pub modified: u64,
    /// the file the document is from
    pub source: String,
    /// CSS after the book's own
    pub css: String,
}

/// the finished file, and what could not go into it
pub struct Book {
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
}

const CSS: &str = include_str!("epub.css");
const COLORS: &str = include_str!("epub-colors.css");

/// a chapter longer than this (in bytes) is divided at its sections, too:
/// some readers are slow with long files
const LONG: usize = 250_000;

/// a piece of the page
enum Part<'a> {
    Text(&'a str),
    Start { name: &'a str, attributes: Vec<(&'a str, &'a str)>, empty: bool },
    End(&'a str),
}

/// the pieces of a page as the HTML renderer writes it: every `<` begins
/// a tag, and every value is in quotes (in diagrams in single ones)
fn parts(html: &str) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        if at > 0 {
            out.push(Part::Text(&rest[..at]));
        }
        rest = &rest[at + 1..];
        // (a `>` may be in a value)
        let mut quote = None;
        let end = rest.bytes().position(|b| {
            match quote {
                Some(q) if q == b => quote = None,
                None if matches!(b, b'"' | b'\'') => quote = Some(b),
                _ => {}
            }
            b == b'>' && quote.is_none()
        });
        let Some(end) = end else { return out };
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            out.push(Part::End(name.trim()));
            continue;
        }
        if tag.starts_with(['!', '?']) {
            continue;
        }
        let (tag, closed) = tag.strip_suffix('/').map_or((tag, false), |t| (t, true));
        let (name, mut more) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let mut attributes = Vec::new();
        loop {
            more = more.trim_start();
            let Some(end) = more.find(|c: char| c == '=' || c.is_whitespace()) else {
                if !more.is_empty() {
                    attributes.push((more, more));
                }
                break;
            };
            let key = &more[..end];
            let value = more[end..].strip_prefix('=').and_then(|v| v.strip_prefix(['"', '\'']).and_then(|w| w.split_once(&v[..1])));
            match value {
                Some((value, after)) => {
                    attributes.push((key, value));
                    more = after;
                }
                // `checked`: its value is its name
                None => {
                    attributes.push((key, key));
                    more = more[end..].trim_start_matches('=');
                }
            }
        }
        out.push(Part::Start { name, attributes, empty: closed || matches!(name, "br" | "hr" | "img" | "input" | "wbr") });
    }
    if !rest.is_empty() {
        out.push(Part::Text(rest));
    }
    out
}

/// text and values in XML, which knows five names of characters and no
/// control characters
fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let name = rest[1..].split_once(';').map(|(n, _)| n).filter(|n| n.len() < 9 && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#'));
        let known = match name {
            Some("mdash") => "\u{2014}",
            Some("ndash") => "\u{2013}",
            Some("bdquo") => "\u{201e}",
            Some("ldquo") => "\u{201c}",
            Some("rdquo") => "\u{201d}",
            Some("nbsp") => "\u{a0}",
            Some(n) if n.starts_with('#') || matches!(n, "amp" | "lt" | "gt" | "quot" | "apos") => {
                out.push_str(&rest[..n.len() + 2]);
                rest = &rest[n.len() + 2..];
                continue;
            }
            _ => {
                out.push_str("&amp;");
                rest = &rest[1..];
                continue;
            }
        };
        out.push_str(known);
        rest = &rest[name.map_or(0, str::len) + 2..];
    }
    out.push_str(rest);
    out.retain(|c| c >= ' ' && !matches!(c, '\u{7f}' | '\u{fffe}' | '\u{ffff}') || matches!(c, '\n' | '\t'));
    out
}

/// plain text for XML
fn escaped(text: &str) -> String {
    xml(&text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;"))
}

/// a name as XML allows it for an anchor: no digit first, and no signs
fn anchor(id: &str) -> String {
    let mut out: String = id.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' }).collect();
    if !out.starts_with(|c: char| c.is_alphabetic() || c == '_') {
        out.insert_str(0, "x-");
    }
    out
}

/// an address with `%20` and the like, and `&amp;`, as a path
fn path_of(address: &str) -> String {
    let address = address.replace("&amp;", "&").replace("&quot;", "\"");
    let mut out = Vec::with_capacity(address.len());
    let b = address.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| address.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

struct Chapter {
    body: String,
    drawings: bool,
    formulas: bool,
}

struct Heading {
    level: usize,
    text: String,
    file: usize,
    anchor: String,
}

struct Picture {
    name: String,
    kind: &'static str,
    bytes: Vec<u8>,
}

/// the kind of a picture that a book may hold, and its ending
fn picture_kind(b: &[u8]) -> Option<(&'static str, &'static str)> {
    Some(match b {
        [0x89, b'P', b'N', b'G', ..] => ("image/png", "png"),
        [0xff, 0xd8, 0xff, ..] => ("image/jpeg", "jpg"),
        [b'G', b'I', b'F', b'8', ..] => ("image/gif", "gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ("image/webp", "webp"),
        _ if memchr::memmem::find(&b[..b.len().min(4096)], b"<svg").is_some() => ("image/svg+xml", "svg"),
        _ => return None,
    })
}

/// the pictures of the book, each of them once
struct Pictures<'a> {
    source: &'a str,
    all: Vec<Picture>,
    names: HashMap<String, Option<usize>>,
    warnings: Vec<String>,
}

impl Pictures<'_> {
    fn add(&mut self, path: &str) -> Option<usize> {
        if let Some(known) = self.names.get(path) {
            return *known;
        }
        let read = if path.contains("://") || path.starts_with("data:") {
            Err("a book holds only pictures from files".to_string())
        } else {
            let at = Path::new(self.source).parent().unwrap_or(Path::new("")).join(path);
            std::fs::read(at).map_err(|e| e.to_string())
        };
        let found = read.and_then(|bytes| picture_kind(&bytes).map(|k| (bytes, k)).ok_or_else(|| "a book can hold PNG, JPEG, GIF, WebP and SVG".to_string()));
        let index = match found {
            Ok((bytes, (kind, ending))) => {
                self.all.push(Picture { name: format!("picture{}.{ending}", self.all.len() + 1), kind, bytes });
                Some(self.all.len() - 1)
            }
            Err(e) => {
                self.warnings.push(format!("picture '{path}' left out: {e}"));
                None
            }
        };
        self.names.insert(path.to_string(), index);
        index
    }
}

/// a page's text as chapters
struct Divided<'a> {
    chapters: Vec<Chapter>,
    headings: Vec<Heading>,
    pictures: Pictures<'a>,
    /// the file each anchor is in
    files: HashMap<String, usize>,
    /// the notes of the chapter so far
    notes: Vec<usize>,
    noted: HashSet<usize>,
    texts: Vec<&'a str>,
    no_alt: bool,
}

/// what a link's address is until all anchors are known
const PENDING: char = '\u{1}';

impl<'a> Divided<'a> {
    fn here(&mut self) -> &mut Chapter {
        let last = self.chapters.len() - 1;
        &mut self.chapters[last]
    }

    fn warn(&mut self, w: String) {
        if !self.pictures.warnings.contains(&w) {
            self.pictures.warnings.push(w);
        }
    }

    /// `html` at the end of the last chapter; only the text itself is
    /// `divided`, not a note
    fn add(&mut self, html: &'a str, divided: bool) {
        // the elements that are open; one that was left out has no name
        let mut open: Vec<(&str, String)> = Vec::new();
        let mut heading: Option<Heading> = None;
        // (the number of a note is not part of the heading)
        let mut quiet = 0usize;
        for part in parts(html) {
            match part {
                Part::Text(t) => {
                    let t = xml(t);
                    if let Some(h) = heading.as_mut().filter(|_| quiet == 0) {
                        h.text.push_str(&t);
                    }
                    self.here().body.push_str(&t);
                }
                Part::End(name) => {
                    let Some(at) = open.iter().rposition(|(n, _)| *n == name) else { continue };
                    // (what is still open in it ends with it)
                    for (n, tag) in open.drain(at..).rev() {
                        if !tag.is_empty() {
                            let _ = write!(self.here().body, "</{n}>");
                        }
                        quiet = quiet.saturating_sub(usize::from(quiet > 0 && n == "sup"));
                    }
                    if name.len() == 2 && name.starts_with('h') {
                        self.headings.extend(heading.take().filter(|h| !h.text.trim().is_empty()));
                    }
                }
                Part::Start { name, attributes, empty } => {
                    let level = name.strip_prefix('h').and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=6).contains(n));
                    let columns = open.iter().all(|(n, tag)| *n == "div" && !tag.is_empty() && !tag.contains("\"alert "));
                    if let Some(level) = level.filter(|_| divided && columns) {
                        let long = self.here().body.len() > LONG;
                        if (level == 1 || level == 2 && long) && !blank(&self.here().body) {
                            // a new chapter, in the same columns
                            for (n, _) in open.iter().rev() {
                                let _ = write!(self.here().body, "</{n}>");
                            }
                            self.end_chapter();
                            let again: String = open.iter().map(|(_, tag)| tag.as_str()).collect();
                            self.here().body = again;
                        }
                    }
                    let tag = self.tag(name, &attributes, empty, open.iter().any(|(n, t)| *n == "a" && !t.is_empty()));
                    if let Some(level) = level {
                        let id = attributes.iter().find(|(k, _)| *k == "id").map(|(_, v)| anchor(v));
                        let anchor = id.unwrap_or_else(|| format!("heading-{}", self.headings.len() + 1));
                        heading = Some(Heading { level, text: String::new(), file: self.chapters.len() - 1, anchor });
                    }
                    // (one without an anchor gets one)
                    let tag = match &heading {
                        Some(h) if level.is_some() && !tag.contains(" id=\"") => {
                            self.files.insert(h.anchor.clone(), h.file);
                            tag.replacen('>', &format!(" id=\"{}\">", h.anchor), 1)
                        }
                        _ => tag,
                    };
                    self.here().body.push_str(&tag);
                    if !empty {
                        if name == "sup" && (quiet > 0 || tag.contains("footnote-ref")) {
                            quiet += 1;
                        }
                        open.push((name, tag));
                    }
                }
            }
        }
        while let Some((n, tag)) = open.pop() {
            if !tag.is_empty() {
                let _ = write!(self.here().body, "</{n}>");
            }
        }
    }

    /// an element's start; nothing for one that stays out
    fn tag(&mut self, name: &str, attributes: &[(&str, &str)], empty: bool, in_link: bool) -> String {
        // (nor the space that a page needs in some places)
        if name == "a" && in_link || attributes == [("class", "vspace")] {
            return String::new();
        }
        let file = self.chapters.len() - 1;
        let mut out = format!("<{name}");
        let mut add = |k: &str, v: &str| {
            let _ = write!(out, " {k}=\"{v}\"");
        };
        for (i, (k, v)) in attributes.iter().enumerate() {
            // (XML has each once: a browser takes the first, styles add up)
            if attributes[..i].iter().any(|(earlier, _)| earlier == k) {
                continue;
            }
            if *k == "style" {
                let all: Vec<&str> = attributes.iter().filter(|(k, _)| *k == "style").map(|(_, v)| v.trim_end_matches(';')).collect();
                add("style", &xml(&all.join(";")).replace('"', "&quot;").replace('<', "&lt;"));
                continue;
            }
            match (name, *k) {
                (_, "id") => {
                    let id = anchor(v);
                    // (an anchor is there once)
                    if !self.files.contains_key(&id) {
                        add("id", &id);
                        self.files.insert(id, file);
                    }
                }
                ("a", "href") => {
                    if let Some(target) = v.strip_prefix('#') {
                        if let Some(n) = target.strip_prefix("fn-").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=self.texts.len()).contains(n)) {
                            if self.noted.insert(n) {
                                self.notes.push(n);
                            }
                            add("epub:type", "noteref");
                            add("role", "doc-noteref");
                        }
                        add("href", &format!("{PENDING}{}{PENDING}", anchor(target)));
                    } else if ["http://", "https://", "mailto:", "tel:"].iter().any(|s| v.starts_with(s)) {
                        add("href", &xml(v));
                    } else {
                        self.warn(format!("link to '{}' left out: it is not in the book", path_of(v)));
                    }
                }
                ("img", "src") => match self.pictures.add(&path_of(v)) {
                    Some(i) => add("src", &self.pictures.all[i].name),
                    None => return String::new(),
                },
                _ => {
                    self.no_alt |= name == "img" && *k == "alt" && v.is_empty();
                    add(k, &xml(v).replace('"', "&quot;").replace('<', "&lt;"));
                }
            }
        }
        if name == "svg" {
            self.here().drawings = true;
            if !attributes.iter().any(|(k, _)| *k == "xmlns") {
                add("xmlns", "http://www.w3.org/2000/svg");
            }
        }
        if name == "math" {
            self.here().formulas = true;
            add("xmlns", "http://www.w3.org/1998/Math/MathML");
        }
        out.push_str(if empty { "/>" } else { ">" });
        out
    }

    /// the chapter's notes below it, and a new chapter
    fn end_chapter(&mut self) {
        if !self.notes.is_empty() {
            self.here().body.push_str("\n<section class=\"footnotes\" epub:type=\"footnotes\">\n");
            let mut i = 0;
            // (a note may have notes)
            while let Some(&n) = self.notes.get(i) {
                let file = self.chapters.len() - 1;
                self.files.insert(format!("fn-{n}"), file);
                let _ = write!(self.here().body, "<aside id=\"fn-{n}\" epub:type=\"footnote\" role=\"doc-footnote\"><p><a href=\"{PENDING}fnref-{n}{PENDING}\">{n}</a> ");
                let mut paragraphs = self.texts[n - 1].split("</p>\n<p>");
                self.add(paragraphs.next().unwrap_or(""), false);
                for p in paragraphs {
                    self.here().body.push_str("</p>\n<p>");
                    self.add(p, false);
                }
                self.here().body.push_str("</p></aside>\n");
                i += 1;
            }
            self.here().body.push_str("</section>");
            self.notes.clear();
        }
        self.chapters.push(Chapter { body: String::new(), drawings: false, formulas: false });
    }
}

/// nothing to read or see in it
fn blank(html: &str) -> bool {
    !html.contains("<img") && !html.contains("<svg") && parts(html).iter().all(|p| !matches!(p, Part::Text(t) if !t.trim().is_empty()))
}

/// the text of each note of the page, as it is in the list at the end
fn notes(list: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = list;
    while let Some((_, after)) = rest.split_once(&format!("<li id=\"fn-{}\">", out.len() + 1)) {
        let Some((text, after)) = after.split_once(&format!(" <a href=\"#fnref-{}\">&#8617;</a></li>", out.len() + 1)) else { break };
        out.push(text);
        rest = after;
    }
    out
}

/// the links know now where they lead; one that leads nowhere is none
fn resolved(body: &str, files: &HashMap<String, usize>, file: usize) -> String {
    let mut out = String::with_capacity(body.len());
    for (i, piece) in body.split(PENDING).enumerate() {
        if i % 2 == 0 {
            out.push_str(piece);
            continue;
        }
        match files.get(piece) {
            Some(f) if *f == file => {
                let _ = write!(out, "#{piece}");
            }
            Some(f) => {
                let _ = write!(out, "{}#{piece}", file_name(*f));
            }
            // (to its own place)
            None => {
                let _ = write!(out, "{}", file_name(file));
            }
        }
    }
    out
}

fn file_name(chapter: usize) -> String {
    format!("text{}.xhtml", chapter + 1)
}

/// an XHTML file of the book
fn page(lang: &str, title: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{lang}\" xml:lang=\"{lang}\">\n\
         <head>\n<meta charset=\"UTF-8\"/>\n<title>{title}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"colors.css\"/>\n</head>\n{body}\n</html>\n"
    )
}

/// the headings as lists in lists
fn contents(headings: &[Heading]) -> String {
    let mut out = String::from("<ol>");
    let mut levels: Vec<usize> = Vec::new();
    for h in headings {
        // (a level may be left out)
        while levels.len() > 1 && levels.last().is_some_and(|l| *l > h.level) && levels[levels.len() - 2] >= h.level {
            levels.pop();
            out.push_str("</li></ol>");
        }
        match levels.last_mut() {
            None => levels.push(h.level),
            Some(l) if *l < h.level => {
                out.push_str("<ol>");
                levels.push(h.level);
            }
            Some(l) => {
                *l = h.level;
                out.push_str("</li>\n");
            }
        }
        let text = h.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let _ = write!(out, "<li><a href=\"{}#{}\">{text}</a>", file_name(h.file), h.anchor);
    }
    out.push_str(&"</li></ol>".repeat(levels.len().max(1)));
    out
}

/// an entry of the older contents
fn point(n: usize, text: &str, target: &str, more: &str) -> String {
    format!("<navPoint id=\"point{n}\" playOrder=\"{n}\"><navLabel><text>{text}</text></navLabel><content src=\"{target}\"/>{more}</navPoint>\n")
}

/// the headings as entries in entries
fn points(headings: &[Heading]) -> String {
    let mut out = String::new();
    let mut levels: Vec<usize> = Vec::new();
    for (i, h) in headings.iter().enumerate() {
        while levels.last().is_some_and(|l| *l >= h.level) {
            levels.pop();
            out.push_str("</navPoint>\n");
        }
        levels.push(h.level);
        let text = h.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let p = point(i + 1, &text, &format!("{}#{}", file_name(h.file), h.anchor), "");
        out.push_str(p.trim_end().trim_end_matches("</navPoint>"));
    }
    out + &"</navPoint>".repeat(levels.len())
}

/// a page of `mato html` as a book
#[must_use]
pub fn write(html: &str, about: &About) -> Book {
    let article = html.split_once("<article>").map_or(html, |(_, a)| a);
    let article = article.rsplit_once("</article>").map_or(article, |(a, _)| a);
    let (text, list) = article.rsplit_once("<section class=\"footnotes\">").unwrap_or((article, ""));
    let mut d = Divided {
        chapters: vec![Chapter { body: String::new(), drawings: false, formulas: false }],
        headings: Vec::new(),
        pictures: Pictures { source: &about.source, all: Vec::new(), names: HashMap::new(), warnings: Vec::new() },
        files: HashMap::new(),
        notes: Vec::new(),
        noted: HashSet::new(),
        texts: notes(list),
        no_alt: false,
    };
    let cover = about.cover.as_ref().and_then(|c| d.pictures.add(c));
    d.add(text, true);
    d.end_chapter();
    d.chapters.pop();

    let lang = escaped(if about.lang.is_empty() { "en" } else { &about.lang });
    let first = d.headings.first().map(|h| h.text.split_whitespace().collect::<Vec<_>>().join(" "));
    let stem = Path::new(&about.source).file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let title = about.title.as_deref().map(escaped).or(first).unwrap_or_else(|| escaped(&stem));
    let author = about.author.as_deref().map(escaped);

    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let (mut manifest, mut spine) = (String::new(), String::new());
    let mut item = |id: &str, name: &str, kind: &str, properties: &str, read: bool| {
        let properties = if properties.is_empty() { String::new() } else { format!(" properties=\"{properties}\"") };
        let _ = writeln!(manifest, "<item id=\"{id}\" href=\"{name}\" media-type=\"{kind}\"{properties}/>");
        if read {
            let _ = writeln!(spine, "<itemref idref=\"{id}\"/>");
        }
    };
    const XHTML: &str = "application/xhtml+xml";
    item("contents", "contents.xhtml", XHTML, "nav", false);
    item("style", "style.css", "text/css", "", false);
    item("colors", "colors.css", "text/css", "", false);
    item("ncx", "contents.ncx", "application/x-dtbncx+xml", "", false);
    if let Some(c) = cover {
        let body = format!("<body class=\"cover\" epub:type=\"cover\"><img src=\"{}\" alt=\"{title}\"/></body>", d.pictures.all[c].name);
        files.push(("cover.xhtml".into(), page(&lang, &title, &body).into_bytes()));
        item("cover", "cover.xhtml", XHTML, "", true);
    }
    // (not for a document that begins with its title)
    let begins = d.headings.first().is_some_and(|h| h.level == 1 && h.file == 0 && h.text.trim() == title);
    if about.title.is_some() && !begins {
        let author = author.as_ref().map_or_else(String::new, |a| format!("<p class=\"author\">{a}</p>"));
        let body = format!("<body class=\"title-page\" epub:type=\"titlepage\"><p class=\"title\">{title}</p>{author}</body>");
        files.push(("title.xhtml".into(), page(&lang, &title, &body).into_bytes()));
        item("title", "title.xhtml", XHTML, "", true);
    }
    for (i, c) in d.chapters.iter().enumerate() {
        let name = file_name(i);
        let named = d.headings.iter().find(|h| h.file == i).map_or(title.clone(), |h| h.text.trim().to_string());
        let body = format!("<body>\n{}\n</body>", resolved(&c.body, &d.files, i).trim());
        files.push((name.clone(), page(&lang, &named, &body).into_bytes()));
        item(&format!("text{}", i + 1), &name, XHTML, match (c.formulas, c.drawings) { (true, true) => "mathml svg", (true, _) => "mathml", (_, true) => "svg", _ => "" }, true);
    }
    for (i, p) in d.pictures.all.iter_mut().enumerate() {
        item(&format!("picture{}", i + 1), &p.name, p.kind, if cover == Some(i) { "cover-image" } else { "" }, false);
        files.push((p.name.clone(), std::mem::take(&mut p.bytes)));
    }
    let heading = crate::lang::Lang::of(&about.lang).unwrap_or_default().pick(["Contents", "Inhalt", "Table des matières", "Índice", "Indice", "Inhoud"]);
    let list = if d.headings.is_empty() { format!("<ol><li><a href=\"{}\">{title}</a></li></ol>", file_name(0)) } else { contents(&d.headings) };
    let nav = format!("<body>\n<nav epub:type=\"toc\" role=\"doc-toc\" id=\"toc\">\n<h1>{heading}</h1>\n{list}\n</nav>\n</body>");
    files.push(("contents.xhtml".into(), page(&lang, heading, &nav).into_bytes()));
    files.push(("colors.css".into(), COLORS.into()));
    files.push(("style.css".into(), format!("{CSS}{}", about.css).into_bytes()));

    // the same book when it is written again: from its names, not its text
    let id = Sha256::digest(format!("{title}\n{}\n{stem}", author.as_deref().unwrap_or("")).as_bytes());
    let id: String = id.iter().take(16).enumerate().map(|(i, b)| {
        let b = match i { 6 => b & 0x0f | 0x80, 8 => b & 0x3f | 0x80, _ => *b };
        format!("{}{b:02x}", if matches!(i, 4 | 6 | 8 | 10) { "-" } else { "" })
    }).collect();
    // (the contents once more, for readers from before EPUB 3)
    let points = if d.headings.is_empty() { point(1, &title, &file_name(0), "") } else { points(&d.headings) };
    let ncx = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\" xml:lang=\"{lang}\">\n<head>\n<meta name=\"dtb:uid\" content=\"urn:uuid:{id}\"/>\n</head>\n\
         <docTitle><text>{title}</text></docTitle>\n<navMap>\n{points}\n</navMap>\n</ncx>\n"
    );
    files.push(("contents.ncx".into(), ncx.into_bytes()));
    let creator = author.map_or_else(String::new, |a| format!("<dc:creator>{a}</dc:creator>\n"));
    let pictures = d.pictures.all.iter().enumerate().any(|(i, _)| cover != Some(i)) || d.chapters.iter().any(|c| c.drawings);
    // (this one, too)
    let cover_name = if cover.is_some() { format!("<meta name=\"cover\" content=\"picture{}\"/>\n", cover.map_or(0, |c| c + 1)) } else { String::new() };
    let mut access = String::from("<meta property=\"schema:accessMode\">textual</meta>\n");
    if pictures {
        access.push_str("<meta property=\"schema:accessMode\">visual</meta>\n");
    }
    if !d.no_alt && !d.chapters.iter().any(|c| c.drawings) {
        access.push_str("<meta property=\"schema:accessModeSufficient\">textual</meta>\n");
        if pictures {
            access.push_str("<meta property=\"schema:accessibilityFeature\">alternativeText</meta>\n");
        }
    }
    let package = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"id\" xml:lang=\"{lang}\">\n\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n<dc:identifier id=\"id\">urn:uuid:{id}</dc:identifier>\n<dc:title>{title}</dc:title>\n{creator}<dc:language>{lang}</dc:language>\n\
         <meta property=\"dcterms:modified\">{}</meta>\n{cover_name}{access}\
         <meta property=\"schema:accessibilityFeature\">tableOfContents</meta>\n<meta property=\"schema:accessibilityFeature\">readingOrder</meta>\n\
         <meta property=\"schema:accessibilityFeature\">structuralNavigation</meta>\n<meta property=\"schema:accessibilityHazard\">none</meta>\n\
         </metadata>\n<manifest>\n{manifest}</manifest>\n<spine toc=\"ncx\">\n{spine}</spine>\n</package>\n",
        date(about.modified)
    );
    files.push(("book.opf".into(), package.into_bytes()));

    let container = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n<rootfiles>\n\
                     <rootfile full-path=\"book/book.opf\" media-type=\"application/oebps-package+xml\"/>\n</rootfiles>\n</container>\n";
    let mut zip = Zip::default();
    // first and not compressed: a program can tell the kind of the file by it
    zip.add("mimetype", b"application/epub+zip", false);
    zip.add("META-INF/container.xml", container.as_bytes(), true);
    for (name, bytes) in &files {
        zip.add(&format!("book/{name}"), bytes, true);
    }
    Book { bytes: zip.finish(), warnings: d.pictures.warnings }
}

/// seconds since 1970 as `2026-12-23T14:05:00Z`
fn date(seconds: u64) -> String {
    let (days, s) = ((seconds / 86_400) as i64, seconds % 86_400);
    // (years that begin in March: the leap day is the last)
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let m = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

/// a zip file
#[derive(Default)]
struct Zip {
    out: Vec<u8>,
    directory: Vec<u8>,
    count: u16,
}

impl Zip {
    fn add(&mut self, name: &str, data: &[u8], compress: bool) {
        // zlib's stream without its head and its sum is what a zip file holds
        let packed = compress.then(|| crate::pdf::compress(data)).map(|z| z[2..z.len() - 4].to_vec()).filter(|z| z.len() < data.len());
        let method: u16 = if packed.is_some() { 8 } else { 0 };
        let body = packed.as_deref().unwrap_or(data);
        let sum = unsafe { libz_sys::crc32(0, data.as_ptr(), data.len() as libz_sys::uInt) } as u32;
        let mut head = Vec::new();
        head.extend(20u16.to_le_bytes());
        head.extend(0u16.to_le_bytes());
        head.extend(method.to_le_bytes());
        // 1 January 1980: the same text gives the same file
        head.extend([0, 0, 0x21, 0]);
        head.extend(sum.to_le_bytes());
        head.extend((body.len() as u32).to_le_bytes());
        head.extend((data.len() as u32).to_le_bytes());
        head.extend((name.len() as u16).to_le_bytes());
        head.extend(0u16.to_le_bytes());
        let at = self.out.len() as u32;
        self.out.extend(b"PK\x03\x04");
        self.out.extend(&head);
        self.out.extend(name.as_bytes());
        self.out.extend(body);
        self.directory.extend(b"PK\x01\x02");
        self.directory.extend(20u16.to_le_bytes());
        self.directory.extend(&head);
        self.directory.extend([0; 10]);
        self.directory.extend(at.to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.count += 1;
    }

    fn finish(mut self) -> Vec<u8> {
        let at = self.out.len() as u32;
        self.out.extend(&self.directory);
        self.out.extend(b"PK\x05\x06\0\0\0\0");
        self.out.extend(self.count.to_le_bytes());
        self.out.extend(self.count.to_le_bytes());
        self.out.extend((self.directory.len() as u32).to_le_bytes());
        self.out.extend(at.to_le_bytes());
        self.out.extend([0, 0]);
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(md: &str, about: &About) -> (HashMap<String, String>, Vec<String>) {
        let config = crate::config::Config::default();
        let mut render: Box<dyn crate::Render + '_> = Box::new(crate::render::html::new(&config));
        let html = crate::transform(&mut render, &mut crate::create_html_chain(&config, true), &config, md);
        let b = write(&html, about);
        (unzipped(&b.bytes), b.warnings)
    }

    /// the files of a zip file, found through its directory
    fn unzipped(b: &[u8]) -> HashMap<String, String> {
        let n = |at: usize, len: usize| (0..len).fold(0usize, |s, i| s | usize::from(b[at + i]) << (8 * i));
        let end = b.len() - 22;
        assert_eq!(&b[end..end + 4], b"PK\x05\x06");
        let mut at = n(end + 16, 4);
        let mut out = HashMap::new();
        for i in 0..n(end + 10, 2) {
            assert_eq!(&b[at..at + 4], b"PK\x01\x02");
            let (packed, len, name) = (n(at + 20, 4), n(at + 24, 4), n(at + 28, 2));
            let file = String::from_utf8(b[at + 46..at + 46 + name].to_vec()).unwrap();
            let from = n(at + 42, 4);
            assert_eq!(&b[from..from + 4], b"PK\x03\x04");
            assert!(i > 0 || file == "mimetype" && from == 0 && packed == len);
            let data = &b[from + 30 + name..from + 30 + name + packed];
            if n(at + 10, 2) == 0 {
                out.insert(file, String::from_utf8_lossy(data).into_owned());
            } else {
                assert!(packed < len);
                out.insert(file, String::from("(packed)"));
            }
            at += 46 + name;
        }
        out
    }

    fn chapters(md: &str) -> Vec<String> {
        let config = crate::config::Config::default();
        let mut render: Box<dyn crate::Render + '_> = Box::new(crate::render::html::new(&config));
        let html = crate::transform(&mut render, &mut crate::create_html_chain(&config, true), &config, md);
        let article = html.split_once("<article>").unwrap().1.rsplit_once("</article>").unwrap().0;
        let (text, list) = article.rsplit_once("<section class=\"footnotes\">").unwrap_or((article, ""));
        let mut d = Divided {
            chapters: vec![Chapter { body: String::new(), drawings: false, formulas: false }],
            headings: Vec::new(),
            pictures: Pictures { source: "", all: Vec::new(), names: HashMap::new(), warnings: Vec::new() },
            files: HashMap::new(), notes: Vec::new(), noted: HashSet::new(), texts: notes(list), no_alt: false,
        };
        d.add(text, true);
        d.end_chapter();
        d.chapters.pop();
        d.chapters.iter().enumerate().map(|(i, c)| resolved(&c.body, &d.files, i).trim().to_string()).collect()
    }

    #[test]
    fn a_heading_begins_a_chapter_and_links_find_it() {
        let c = chapters("Before.\n\n# One\n\nSee [two](#two) and [here](#one).\n\n## Part\n\n# Two\n\nText.\n");
        assert_eq!(c.len(), 3, "{c:?}");
        assert!(c[1].contains("href=\"text3.xhtml#two\"") && c[1].contains("href=\"#one\""), "{}", c[1]);
        let last: String = c[2].split_whitespace().collect();
        assert!(last.contains("</h1><p>Text."), "{last}");
        assert!(c[1].contains(">Part</h2>") && c[2].starts_with("<h1"), "{c:?}");
    }

    #[test]
    fn notes_stand_at_the_end_of_their_chapter() {
        let c = chapters("# One\n\nA^(First.) b^(Second.)\n\n# Two\n\nC^(Third.)\n");
        assert!(c[0].contains("role=\"doc-noteref\" href=\"#fn-1\">1</a>") && c[0].contains("First.") && c[0].contains("Second.") && !c[0].contains("Third."), "{}", c[0]);
        assert!(c[1].contains("<aside id=\"fn-3\" epub:type=\"footnote\" role=\"doc-footnote\"><p><a href=\"#fnref-3\">3</a> Third.</p></aside>"), "{}", c[1]);
    }

    #[test]
    fn formulas_say_what_they_are() {
        let c = chapters("$x^2$\n");
        assert!(c[0].contains("xmlns=\"http://www.w3.org/1998/Math/MathML\""), "{}", c[0]);
    }

    #[test]
    fn it_is_xml() {
        assert_eq!(xml("a &mdash; b &amp; c &#8617; & &x; \u{1}\u{b}"), "a \u{2014} b &amp; c &#8617; &amp; &amp;x; ");
        assert_eq!(anchor("1 a&b"), "x-1-a-b");
        let c = chapters("```pikchr\nbox \"a < b\"\n```\n");
        assert!(c[0].contains("xmlns=\"http://www.w3.org/2000/svg\"") && c[0].contains("max-width:100%;height:auto;font-size:initial\"") && c[0].ends_with("</svg></figure>") || c[0].contains("</svg>\n</figure>"), "{}", c[0]);
        let c = chapters("- [x] done\\\nmore\n\n---\n");
        assert!(c[0].contains("<input type=\"checkbox\" disabled=\"disabled\" checked=\"checked\"/>") && c[0].contains("<br/>") && c[0].contains("<hr/>"), "{}", c[0]);
    }

    #[test]
    fn a_book_says_what_it_is() {
        let about = About { title: Some("A & B".into()), author: Some("C".into()), lang: "de".into(), cover: Some("none.png".into()), ..About::default() };
        let (files, warnings) = book("# One\n\n![x](https://a.org/b.png) and [b](b.md)\n", &about);
        assert_eq!(files["mimetype"], "application/epub+zip");
        for f in ["META-INF/container.xml", "book/book.opf", "book/contents.xhtml", "book/title.xhtml", "book/text1.xhtml", "book/style.css", "book/colors.css", "book/contents.ncx"] {
            assert!(files.contains_key(f), "no {f}");
        }
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert_eq!(date(1_798_034_700), "2026-12-23T14:05:00Z");
        assert_eq!(date(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn contents_are_lists_in_lists() {
        let h = |level, text: &str| Heading { level, text: text.into(), file: 0, anchor: text.into() };
        let shape = |l: &[Heading]| contents(l).replace("text1.xhtml", "").replace('\n', "");
        let a = |t: &str| format!("<li><a href=\"#{t}\">{t}</a>");
        assert_eq!(shape(&[h(1, "a"), h(2, "b"), h(2, "c"), h(1, "d")]), format!("<ol>{}<ol>{}</li>{}</li></ol></li>{}</li></ol>", a("a"), a("b"), a("c"), a("d")));
        // a level left out, and one above the first
        for l in [[2, 4, 3, 1], [1, 3, 2, 3], [3, 1, 2, 1]] {
            let heads: Vec<Heading> = l.iter().map(|n| h(*n, "x")).collect();
            let s = shape(&heads);
            assert_eq!((s.matches("<ol>").count(), s.matches("<li>").count()), (s.matches("</ol>").count(), s.matches("</li>").count()), "{s}");
        }
    }
}
