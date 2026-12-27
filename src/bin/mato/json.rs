//! JSON, as much as the language server needs
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

/// deeper than this nothing is read
const DEPTH: usize = 64;

impl Json {
    pub fn read(text: &str) -> Option<Json> {
        let mut r = Reader { text, at: 0 };
        let v = r.value(0)?;
        r.space();
        (r.at == text.len()).then_some(v)
    }

    /// `v.get("params.position.line")`
    pub fn get(&self, path: &str) -> Option<&Json> {
        path.split('.').try_fold(self, |v, key| match v {
            Json::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        })
    }

    pub fn str(&self, path: &str) -> Option<&str> {
        if let Some(Json::Str(s)) = self.get(path) { Some(s) } else { None }
    }

    pub fn num(&self, path: &str) -> Option<usize> {
        if let Some(Json::Num(n)) = self.get(path) { Some(*n as usize) } else { None }
    }
}

impl std::fmt::Display for Json {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Json::Null => f.write_str("null"),
            Json::Bool(b) => write!(f, "{b}"),
            Json::Num(n) => write!(f, "{n}"),
            Json::Str(s) => quoted(s, f),
            Json::List(l) => {
                f.write_char('[')?;
                for (i, v) in l.iter().enumerate() {
                    write!(f, "{}{v}", if i > 0 { "," } else { "" })?;
                }
                f.write_char(']')
            }
            Json::Map(m) => {
                f.write_char('{')?;
                for (i, (k, v)) in m.iter().enumerate() {
                    f.write_str(if i > 0 { "," } else { "" })?;
                    quoted(k, f)?;
                    write!(f, ":{v}")?;
                }
                f.write_char('}')
            }
        }
    }
}

fn quoted(t: &str, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_char('"')?;
    for c in t.chars() {
        match c {
            '"' | '\\' => write!(f, "\\{c}")?,
            c if c < ' ' => write!(f, "\\u{:04x}", c as u32)?,
            c => f.write_char(c)?,
        }
    }
    f.write_char('"')
}

impl From<&str> for Json {
    fn from(s: &str) -> Json {
        Json::Str(s.into())
    }
}
impl From<String> for Json {
    fn from(s: String) -> Json {
        Json::Str(s)
    }
}
impl From<&String> for Json {
    fn from(s: &String) -> Json {
        Json::Str(s.clone())
    }
}
impl From<usize> for Json {
    fn from(n: usize) -> Json {
        Json::Num(n as f64)
    }
}
impl From<f64> for Json {
    fn from(n: f64) -> Json {
        Json::Num(n)
    }
}
impl From<u64> for Json {
    fn from(n: u64) -> Json {
        Json::Num(n as f64)
    }
}
impl From<bool> for Json {
    fn from(b: bool) -> Json {
        Json::Bool(b)
    }
}
impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(l: Vec<T>) -> Json {
        Json::List(l.into_iter().map(Into::into).collect())
    }
}

/// `map! { "line": 1, "text": "a" }`
macro_rules! map {
    ($($k:literal : $v:expr),* $(,)?) => { $crate::json::Json::Map(vec![$(($k.to_string(), $crate::json::Json::from($v))),*]) };
}
pub(crate) use map;

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start_matches([' ', '\n', '\r', '\t']).len();
    }

    fn takes(&mut self, word: &str) -> bool {
        self.space();
        let is = self.text[self.at..].starts_with(word);
        if is {
            self.at += word.len();
        }
        is
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > DEPTH {
            return None;
        }
        self.space();
        match self.text.as_bytes().get(self.at)? {
            b'"' => self.string().map(Json::Str),
            b'[' => {
                self.at += 1;
                let mut l = Vec::new();
                while !self.takes("]") {
                    if !l.is_empty() && !self.takes(",") {
                        return None;
                    }
                    l.push(self.value(depth + 1)?);
                }
                Some(Json::List(l))
            }
            b'{' => {
                self.at += 1;
                let mut m = Vec::new();
                while !self.takes("}") {
                    if !m.is_empty() && !self.takes(",") {
                        return None;
                    }
                    self.space();
                    let k = self.string()?;
                    if !self.takes(":") {
                        return None;
                    }
                    m.push((k, self.value(depth + 1)?));
                }
                Some(Json::Map(m))
            }
            _ => {
                for (word, v) in [("null", Json::Null), ("true", Json::Bool(true)), ("false", Json::Bool(false))] {
                    if self.takes(word) {
                        return Some(v);
                    }
                }
                let rest = &self.text[self.at..];
                let n = rest.find(|c: char| !(c.is_ascii_digit() || "+-.eE".contains(c))).unwrap_or(rest.len());
                self.at += n;
                rest[..n].parse().ok().map(Json::Num)
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        if self.text.as_bytes().get(self.at) != Some(&b'"') {
            return None;
        }
        self.at += 1;
        let mut out = String::new();
        loop {
            let rest = &self.text[self.at..];
            let n = rest.find(['"', '\\'])?;
            out.push_str(&rest[..n]);
            self.at += n + 1;
            if rest.as_bytes()[n] == b'"' {
                return Some(out);
            }
            let c = *self.text.as_bytes().get(self.at)?;
            self.at += 1;
            out.push(match c {
                b'"' | b'\\' | b'/' => char::from(c),
                b'n' => '\n',
                b't' => '\t',
                b'r' => '\r',
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'u' => {
                    let a = self.unit()?;
                    // a character beyond U+FFFF is written as two
                    if (0xD800..0xDC00).contains(&a) && self.text[self.at..].starts_with("\\u") {
                        self.at += 2;
                        let b = self.unit()?;
                        char::decode_utf16([a, b]).next()?.unwrap_or('\u{FFFD}')
                    } else {
                        char::from_u32(a.into()).unwrap_or('\u{FFFD}')
                    }
                }
                _ => return None,
            });
        }
    }

    fn unit(&mut self) -> Option<u16> {
        let v = u16::from_str_radix(self.text.get(self.at..self.at + 4)?, 16).ok()?;
        self.at += 4;
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let text = r#"{"a":[1,-2.5,true,null,{}],"b":{"c":"x\"\\ü"}}"#;
        let v = Json::read(text).unwrap();
        assert_eq!(v.to_string(), text);
        assert_eq!((v.str("b.c"), v.num("b.c"), v.get("b.x")), (Some("x\"\\ü"), None, None));
        assert_eq!(Json::read(r#" "\ud83c\udf45\u00fc\n" "#), Some("🍅ü\n".into()));
    }

    #[test]
    fn what_is_none() {
        for t in ["", "[", "[1 2]", "{\"a\"}", "\"a", "\"\\x\"", "\"\\u12", "tru", "1 2", &"[".repeat(100_000)] {
            assert_eq!(Json::read(t), None, "{}", &t[..t.len().min(9)]);
        }
    }
}
