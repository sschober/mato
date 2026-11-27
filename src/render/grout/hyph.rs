//! Liang hyphenation with groff's TeX-style pattern files (`hyphen.den`).
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub struct Hyphenator {
    patterns: HashMap<String, Vec<u8>>,
    max_len: usize,
    /// minimum characters before the first / after the last break
    pub left_min: usize,
    pub right_min: usize,
}

fn tmac_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(p) = std::env::var("GROFF_TMAC_PATH") {
        dirs.extend(p.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    }
    for d in [
        "/usr/local/share/groff/site-tmac",
        "/usr/share/groff/current/tmac",
        "/usr/share/groff/site-tmac",
    ] {
        dirs.push(PathBuf::from(d));
    }
    dirs
}

impl Hyphenator {
    pub fn load(file: &str) -> Result<Hyphenator, String> {
        for d in tmac_dirs() {
            if let Ok(bytes) = fs::read(d.join(file)) {
                // groff pattern files are latin-1
                let text: String = bytes.iter().map(|&b| b as char).collect();
                return Ok(Hyphenator::parse(&text));
            }
        }
        Err(format!("hyphenation file '{file}' not found in {:?}", tmac_dirs()))
    }

    pub fn parse(text: &str) -> Hyphenator {
        let mut h = Hyphenator {
            patterns: HashMap::new(),
            max_len: 0,
            left_min: 2,
            right_min: 2,
        };
        let mut in_patterns = false;
        for line in text.lines() {
            let line = line.split('%').next().unwrap_or("");
            for tok in line.split_whitespace() {
                if tok.starts_with("\\patterns{") {
                    in_patterns = true;
                    continue;
                }
                if !in_patterns {
                    continue;
                }
                if tok == "}" {
                    in_patterns = false;
                    continue;
                }
                let closes = tok.ends_with('}');
                let tok = tok.trim_end_matches('}');
                if closes {
                    in_patterns = false;
                }
                let mut letters = String::new();
                let mut values = vec![0u8];
                for c in tok.chars() {
                    if let Some(d) = c.to_digit(10) {
                        *values.last_mut().unwrap() = d as u8;
                    } else {
                        letters.push(c);
                        values.push(0);
                    }
                }
                let n = letters.chars().count();
                h.max_len = h.max_len.max(n);
                if !letters.is_empty() {
                    h.patterns.insert(letters, values);
                }
            }
        }
        h
    }

    /// returns the positions `k` (number of chars before the break) where
    /// `word` may be hyphenated. `word` must consist of letters only.
    pub fn hyphenate(&self, word: &str) -> Vec<usize> {
        self.hyphenate_min(word, self.left_min, self.right_min)
    }

    /// like `hyphenate`, with explicit minimum lengths before the first
    /// and after the last break
    pub fn hyphenate_min(&self, word: &str, left_min: usize, right_min: usize) -> Vec<usize> {
        let w: Vec<char> = word.chars().flat_map(char::to_lowercase).collect();
        let n = w.len();
        if n < left_min + right_min {
            return Vec::new();
        }
        let mut d: Vec<char> = Vec::with_capacity(n + 2);
        d.push('.');
        d.extend(&w);
        d.push('.');
        let mut points = vec![0u8; d.len() + 1];
        let mut key = String::new();
        for i in 0..d.len() {
            key.clear();
            for l in 1..=self.max_len.min(d.len() - i) {
                key.push(d[i + l - 1]);
                if let Some(v) = self.patterns.get(&key) {
                    for (k, &val) in v.iter().enumerate() {
                        if val > points[i + k] {
                            points[i + k] = val;
                        }
                    }
                }
            }
        }
        (left_min..=n - right_min)
            .filter(|&k| points[k + 1] % 2 == 1)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liang_basics() {
        // classic example from Liang's thesis, simplified pattern set
        let h = Hyphenator::parse("\\patterns{\n1na\nn2at\n1tio\n2io\n}\n");
        assert_eq!(h.hyphenate("nation"), vec![2]);
    }
}
