//! reads bibliography files (`.bib`): BibTeX as Zotero, JabRef and library
//! catalogues write it, the common part of BibLaTeX too. What it does not
//! know, macros of LaTeX above all, is left out rather than guessed at.
use std::collections::HashMap;

/// an entry; its fields' names are in lower case, their values as written
/// but for the outer braces or quotes
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub kind: String,
    pub key: String,
    fields: HashMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Name {
    /// "von" and the like, before the family name
    pub particle: String,
    pub family: String,
    pub given: String,
    /// "Jr."
    pub suffix: String,
}

impl Name {
    /// "van Gogh"
    #[must_use]
    pub fn short(&self) -> String {
        joined(&[&self.particle, &self.family], " ")
    }

    /// "van Gogh, Vincent"
    #[must_use]
    pub fn inverted(&self) -> String {
        joined(&[&self.short(), &self.suffix, &self.given], ", ")
    }

    /// "Vincent van Gogh"
    #[must_use]
    pub fn natural(&self) -> String {
        joined(&[&self.given, &self.short(), &self.suffix], " ")
    }
}

fn joined(parts: &[&str], by: &str) -> String {
    parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(by)
}

/// the people of an `author` or `editor` field
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Names {
    pub names: Vec<Name>,
    /// "and others"
    pub others: bool,
}

impl Entry {
    /// a field as text; the first of `names` that is there and not empty
    #[must_use]
    pub fn get(&self, names: &[&str]) -> Option<String> {
        names.iter().filter_map(|n| self.fields.get(*n)).map(|v| plain(v)).find(|v| !v.is_empty())
    }

    /// a field where every character counts, an address
    #[must_use]
    pub fn verbatim(&self, name: &str) -> Option<String> {
        let v = self.fields.get(name)?.trim();
        let v = v.strip_prefix("\\url{").and_then(|v| v.strip_suffix('}')).unwrap_or(v);
        let v: String = v.replace("\\_", "_").replace("\\%", "%").replace("\\&", "&").replace("\\#", "#").replace("\\~{}", "~");
        (!v.is_empty()).then_some(v)
    }

    #[must_use]
    pub fn names(&self, field: &str) -> Names {
        self.fields.get(field).map(|v| names(v)).unwrap_or_default()
    }

    /// `year`, or the year of a `date`
    #[must_use]
    pub fn year(&self) -> Option<String> {
        if let Some(y) = self.get(&["year"]) {
            return Some(y);
        }
        let date = self.get(&["date"])?;
        let year: String = date.chars().take_while(|c| *c != '-' && *c != '/').collect();
        (!year.is_empty()).then_some(year)
    }
}

/// what a file holds, and what could not be read: line and message
#[derive(Debug, Default)]
pub struct File {
    pub entries: Vec<Entry>,
    pub problems: Vec<(usize, String)>,
}

#[must_use]
pub fn read(text: &str) -> File {
    let mut r = Reader { text, at: 0, strings: HashMap::new() };
    let mut file = File::default();
    // between the entries anything may stand: it is a comment
    while let Some(i) = text[r.at..].find('@') {
        let start = r.at + i;
        r.at = start + 1;
        match r.entry() {
            Ok(Some(e)) => file.entries.push(e),
            Ok(None) => {}
            Err(message) => {
                let line = |at: usize| text[..at].matches('\n').count() + 1;
                file.problems.push((line(start), message));
                // go on with the next entry at the start of a line
                r.at = text[start + 1..].find("\n@").map_or(text.len(), |i| start + 1 + i);
            }
        }
    }
    file
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    /// `@string{name = "…"}`
    strings: HashMap<String, String>,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn space(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
    }

    /// `c`, after any space
    fn take(&mut self, c: char) -> bool {
        self.space();
        let there = self.peek() == Some(c);
        if there {
            self.at += c.len_utf8();
        }
        there
    }

    fn word(&mut self) -> String {
        self.space();
        let rest = &self.text[self.at..];
        let n = rest.find(|c: char| c.is_whitespace() || matches!(c, '{' | '}' | '(' | ')' | ',' | '=' | '#' | '"' | '@')).unwrap_or(rest.len());
        self.at += n;
        rest[..n].to_string()
    }

    /// after an `@`; None: a comment, a preamble or an abbreviation
    fn entry(&mut self) -> Result<Option<Entry>, String> {
        let kind = self.word().to_lowercase();
        self.space();
        // an address in the text between the entries
        if kind.is_empty() || !matches!(self.peek(), Some('{' | '(')) {
            return Ok(None);
        }
        if kind == "comment" || kind == "preamble" {
            if self.peek() == Some('{') {
                self.braced()?;
            }
            return Ok(None);
        }
        let close = if self.take('{') { '}' } else { self.at += 1; ')' };
        if kind == "string" {
            let name = self.word().to_lowercase();
            if !self.take('=') {
                return Err("@string without a '='".into());
            }
            let value = self.value()?;
            self.strings.insert(name, value);
            self.take(close);
            return Ok(None);
        }
        self.space();
        let rest = &self.text[self.at..];
        let n = rest.find([',', close, '\n']).unwrap_or(rest.len());
        let key = rest[..n].trim().to_string();
        self.at += n;
        if key.is_empty() || key.contains('=') {
            return Err(format!("@{kind} without a key"));
        }
        let mut fields = HashMap::new();
        loop {
            while self.take(',') {}
            if self.take(close) {
                break;
            }
            let name = self.word().to_lowercase();
            if name.is_empty() || !self.take('=') {
                return Err(format!("'{key}': a field wants 'name = {{value}}', and a comma after it"));
            }
            let value = self.value().map_err(|e| format!("'{key}', {name}: {e}"))?;
            fields.entry(name).or_insert(value);
            self.space();
            if !matches!(self.peek(), Some(c) if c == ',' || c == close) {
                return Err(format!("'{key}': no comma or '{close}' after a field"));
            }
        }
        Ok(Some(Entry { kind, key, fields }))
    }

    /// values joined with `#`
    fn value(&mut self) -> Result<String, String> {
        let mut out = String::new();
        loop {
            self.space();
            match self.peek() {
                Some('{') => out.push_str(self.braced()?),
                Some('"') => out.push_str(self.quoted()?),
                _ => {
                    let w = self.word();
                    if w.is_empty() {
                        return Err("no value".into());
                    }
                    out.push_str(self.strings.get(&w.to_lowercase()).unwrap_or(&w));
                }
            }
            if !self.take('#') {
                return Ok(out);
            }
        }
    }

    /// `{…}` without its outer braces
    fn braced(&mut self) -> Result<&str, String> {
        let n = group(&self.text[self.at..]).ok_or("'{' without closing '}'")?;
        let inner = &self.text[self.at + 1..self.at + n - 1];
        self.at += n;
        Ok(inner)
    }

    fn quoted(&mut self) -> Result<&str, String> {
        let start = self.at + 1;
        let mut depth = 0usize;
        let mut escaped = false;
        for (i, c) in self.text[start..].char_indices() {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                '"' if depth == 0 => {
                    self.at = start + i + 1;
                    return Ok(&self.text[start..start + i]);
                }
                _ => {}
            }
        }
        Err("'\"' without a closing one".into())
    }
}

/// the length of the `{…}` that `s` starts with
fn group(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// `s` cut at each `mark` that is not within braces
fn split_outside<'a>(s: &'a str, mark: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let (mut depth, mut start, mut skip) = (0usize, 0, 0);
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 && i >= skip && s[i..].starts_with(mark) => {
                parts.push(&s[start..i]);
                start = i + mark.len();
                skip = start;
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

fn names(field: &str) -> Names {
    // (a line end or two spaces around the "and" are a space)
    let field = field.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = Names::default();
    for n in split_outside(&field, " and ") {
        let n = n.trim();
        if n == "others" {
            out.others = true;
        } else if !n.is_empty() {
            out.names.push(name(n));
        }
    }
    out
}

fn name(n: &str) -> Name {
    // an institution: {World Health Organization}
    if group(n) == Some(n.len()) {
        return Name { family: plain(n), ..Name::default() };
    }
    let small = |w: &str| plain(w).chars().next().is_some_and(char::is_lowercase);
    let join = |w: &[&str]| plain(&w.join(" "));
    let parts: Vec<&str> = split_outside(n, ",").into_iter().map(str::trim).collect();
    if let [family, rest @ ..] = &parts[..] {
        if let Some(given) = rest.last() {
            let words = split_outside(family, " ");
            let from = words.iter().take(words.len() - 1).take_while(|w| small(w)).count();
            let suffix = if rest.len() > 1 { plain(rest[0]) } else { String::new() };
            return Name { particle: join(&words[..from]), family: join(&words[from..]), given: plain(given), suffix };
        }
    }
    // Vincent van Gogh: the family name is the last word, and what is in
    // small letters before it goes with it
    let words = split_outside(n, " ");
    let last = words.len() - 1;
    let from = words[..last].iter().position(|w| small(w)).unwrap_or(last);
    let to = words[..last].iter().rposition(|w| small(w)).map_or(last, |i| i + 1);
    Name { particle: join(&words[from..to]), family: join(&words[to..]), given: join(&words[..from]), suffix: String::new() }
}

/// a value's text: LaTeX's accents and signs as characters, no braces, one
/// space where there are several
#[must_use]
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '{' | '}' | '$' => {}
            '~' => out.push('\u{a0}'),
            '-' if it.peek() == Some(&'-') => {
                it.next();
                let em = it.next_if_eq(&'-').is_some();
                out.push(if em { '\u{2014}' } else { '\u{2013}' });
            }
            '`' if it.next_if_eq(&'`').is_some() => out.push('"'),
            '\'' if it.next_if_eq(&'\'').is_some() => out.push('"'),
            '\\' => {
                let Some(c) = it.next() else { break };
                if !c.is_ascii_alphabetic() {
                    match c {
                        '"' | '\'' | '`' | '^' | '~' | '=' | '.' => accent(c, &mut it, &mut out),
                        '\\' => out.push(' '),
                        '-' | '/' => {}
                        c => out.push(c),
                    }
                    continue;
                }
                let mut name = c.to_string();
                while let Some(c) = it.next_if(char::is_ascii_alphabetic) {
                    name.push(c);
                }
                if name.len() == 1 && "cvHukrbd".contains(c) {
                    accent(c, &mut it, &mut out);
                    continue;
                }
                // the space after a command only ends its name
                while it.next_if(|c| c.is_whitespace()).is_some() {}
                out.push_str(match name.as_str() {
                    "ss" => "ß",
                    "ae" => "æ",
                    "AE" => "Æ",
                    "oe" => "œ",
                    "OE" => "Œ",
                    "o" => "ø",
                    "O" => "Ø",
                    "l" => "ł",
                    "L" => "Ł",
                    "aa" => "å",
                    "AA" => "Å",
                    "i" => "i",
                    "j" => "j",
                    "dh" => "ð",
                    "th" => "þ",
                    "textendash" => "–",
                    "textemdash" => "—",
                    "ldots" | "dots" | "textellipsis" => "…",
                    "copyright" => "©",
                    "textregistered" => "®",
                    "texttrademark" => "™",
                    "S" => "§",
                    "times" => "×",
                    "TeX" => "TeX",
                    "LaTeX" => "LaTeX",
                    // \emph{…}: the text without it
                    _ => "",
                });
            }
            c => out.push(c),
        }
    }
    // (a no-break space stays one)
    out.split([' ', '\t', '\n', '\r']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// the letter after an accent's command, `{\"u}`, `\"{u}` or `\c c`
fn accent(mark: char, it: &mut std::iter::Peekable<std::str::Chars>, out: &mut String) {
    while it.next_if(|c| *c == ' ' || *c == '{').is_some() {}
    let base = match it.next() {
        // \'{\i}
        Some('\\') => it.next(),
        Some('}') | None => return,
        c => c,
    };
    let Some(base) = base else { return };
    let (from, to, combining) = match mark {
        '"' => ("aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ", '\u{308}'),
        '\'' => ("aeiouycnszlrgAEIOUYCNSZLRG", "áéíóúýćńśźĺŕǵÁÉÍÓÚÝĆŃŚŹĹŔǴ", '\u{301}'),
        '`' => ("aeiounAEIOUN", "àèìòùǹÀÈÌÒÙǸ", '\u{300}'),
        '^' => ("aeiouwycghjsAEIOUWYCGHJS", "âêîôûŵŷĉĝĥĵŝÂÊÎÔÛŴŶĈĜĤĴŜ", '\u{302}'),
        '~' => ("anoiuANOIU", "ãñõĩũÃÑÕĨŨ", '\u{303}'),
        '=' => ("aeiouAEIOU", "āēīōūĀĒĪŌŪ", '\u{304}'),
        '.' => ("zcegIZCEG", "żċėġİŻĊĖĠ", '\u{307}'),
        'c' => ("cstknlgCSTKNLG", "çşţķņļģÇŞŢĶŅĻĢ", '\u{327}'),
        'v' => ("cszrentdCSZRENTD", "čšžřěňťďČŠŽŘĚŇŤĎ", '\u{30c}'),
        'H' => ("ouOU", "őűŐŰ", '\u{30b}'),
        'u' => ("aegioAEGIOu", "ăĕğĭŏĂĔĞĬŎŭ", '\u{306}'),
        'r' => ("auAU", "åůÅŮ", '\u{30a}'),
        'k' => ("aeiuAEIU", "ąęįųĄĘĮŲ", '\u{328}'),
        'd' => ("", "", '\u{323}'),
        _ => ("", "", '\u{331}'),
    };
    match from.chars().zip(to.chars()).find(|(f, _)| *f == base) {
        Some((_, c)) => out.push(c),
        None => out.extend([base, combining]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries() {
        let f = read(
            "Exported by a program, me@example.com\n\
             @comment{jabref-meta: {x}}\n@preamble{\"\\newcommand\"}\n@string{aw = \"Addison-Wesley\"}\n\
             @Book{knuth1984,\n  author = {Donald E. Knuth},\n  title = \"The {\\TeX}book\",\n  publisher = aw # \", Reading\",\n  year = 1984\n}\n\
             @article(k, title={A {B} c},)\n",
        );
        assert!(f.problems.is_empty(), "{:?}", f.problems);
        assert_eq!(f.entries.len(), 2);
        let e = &f.entries[0];
        assert_eq!((e.kind.as_str(), e.key.as_str()), ("book", "knuth1984"));
        assert_eq!(e.get(&["title"]).unwrap(), "The TeXbook");
        assert_eq!(e.get(&["publisher"]).unwrap(), "Addison-Wesley, Reading");
        assert_eq!(e.year().unwrap(), "1984");
        assert_eq!(f.entries[1].get(&["title"]).unwrap(), "A B c");
    }

    #[test]
    fn a_broken_entry_costs_only_itself() {
        let f = read("@book{a,\n title = {A}\n year = 1999\n}\n@book{b, title = {B}}\n@book{c, title = {C");
        assert_eq!(f.entries.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(), ["b"]);
        assert_eq!(f.problems.iter().map(|p| p.0).collect::<Vec<_>>(), [1, 6], "{:?}", f.problems);
    }

    #[test]
    fn never_panics_on_any_prefix() {
        let s = "@string{a = \"x\"}@book{kä, author = {{\\\"U}ber, \\v{S}. and others}, title = \"T {\\'\\i} \\c c\" # a, url = {\\url{x}}}";
        for (i, _) in s.char_indices() {
            for e in read(&s[..i]).entries {
                let _ = (e.names("author"), e.get(&["title"]), e.verbatim("url"));
            }
        }
        for (i, _) in s.char_indices() {
            let _ = (plain(&s[i..]), names(&s[i..]));
        }
    }

    #[test]
    fn letters() {
        for (tex, text) in [
            ("M{\\\"u}ller, Gr\\\"o{\\ss}e, \\\"{U}ber", "Müller, Größe, Über"),
            ("Fran\\c{c}ois \\c Citroen", "François Çitroen"),
            ("\\'{\\i}, \\v{S}, \\H{o}, \\o{}re, \\aa", "í, Š, ő, øre, å"),
            ("pages 11--19 --- and ``so''", "pages 11–19 — and \"so\""),
            ("R\\&D, 5\\% \\emph{of} {NASA}", "R&D, 5% of NASA"),
            ("D.~E.\n   Knuth", "D.\u{a0}E. Knuth"),
        ] {
            assert_eq!(plain(tex), text);
        }
    }

    #[test]
    fn people() {
        let n = |s: &str| {
            let n = names(s);
            (n.names.iter().map(Name::inverted).collect::<Vec<_>>().join("; "), n.others)
        };
        assert_eq!(n("Donald E. Knuth and Plass, Michael F."), ("Knuth, Donald E.; Plass, Michael F.".into(), false));
        assert_eq!(n("Vincent van Gogh and de la Fontaine, Jean"), ("van Gogh, Vincent; de la Fontaine, Jean".into(), false));
        assert_eq!(n("{Barnes and Noble} and others"), ("Barnes and Noble".into(), true));
        assert_eq!(n("King, Jr., Martin Luther\n  and Plato"), ("King, Jr., Martin Luther; Plato".into(), false));
        assert_eq!(n("{\\\"O}zg{\\\"u}r {\\c{S}}ahin"), ("Şahin, Özgür".into(), false));
        assert_eq!(names("Vincent van Gogh").names[0].natural(), "Vincent van Gogh");
    }

    #[test]
    fn addresses_and_dates() {
        let f = read("@online{a, url = {https://a.b/c_d--e~f?x=\\%20}, date = {2021-05-03}}");
        assert_eq!(f.entries[0].verbatim("url").unwrap(), "https://a.b/c_d--e~f?x=%20");
        assert_eq!(f.entries[0].year().unwrap(), "2021");
    }
}
