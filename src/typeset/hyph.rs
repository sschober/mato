//! Liang hyphenation with TeX pattern files (`hyphen.den`),
//! read from mato's data directory (`hyphen/`, see `crate::data`).
use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use crate::font::FnvMap;

/// patterns that are in the program, too
const OWN: [(&str, &str); 4] = [
    ("hyphen.fr", include_str!("../../data/hyphen/hyphen.fr")),
    ("hyphen.es", include_str!("../../data/hyphen/hyphen.es")),
    ("hyphen.it", include_str!("../../data/hyphen/hyphen.it")),
    ("hyphen.nl", include_str!("../../data/hyphen/hyphen.nl")),
];

pub struct Hyphenator {
    /// a pattern's letters to its values: `values[start..start + len]`
    patterns: FnvMap<String, (u32, u8)>,
    values: Vec<u8>,
    max_len: usize,
    /// minimum characters before the first / after the last break
    pub left_min: usize,
    pub right_min: usize,
    /// a word can have apostrophes in it, as the patterns do (l'homme)
    pub elides: bool,
    /// the list of words is of this language (German and English)
    pub listed: bool,
}


impl Hyphenator {
    /// the patterns, read once per process (see `Font::shared`); a file
    /// rewritten on disk is read again
    pub fn shared(file: &str) -> Result<Arc<Hyphenator>, String> {
        type Cache = Mutex<HashMap<String, (SystemTime, Arc<Hyphenator>)>>;
        static CACHE: OnceLock<Cache> = OnceLock::new();
        let mtime = crate::data::hyphen_dirs().into_iter().find_map(|d| fs::metadata(d.join(file)).ok()?.modified().ok());
        let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        if let (Some(m), Some((cm, h))) = (mtime, cache.get(file)) {
            if m == *cm {
                return Ok(h.clone());
            }
        }
        let h = Arc::new(Hyphenator::load(file)?);
        if let Some(m) = mtime {
            cache.insert(file.to_string(), (m, h.clone()));
        }
        Ok(h)
    }

    /// the patterns from their file, or from the binary cache of it when
    /// that is current (`crate::bincache`)
    pub fn load(file: &str) -> Result<Hyphenator, String> {
        let mut h = Hyphenator::read(file)?;
        h.elides = matches!(file, "hyphen.fr" | "hyphen.it");
        h.listed = OWN.iter().all(|(f, _)| *f != file);
        Ok(h)
    }

    fn read(file: &str) -> Result<Hyphenator, String> {
        let Some(p) = crate::data::hyphen_dirs().into_iter().map(|d| d.join(file)).find(|p| p.is_file()) else {
            // (newer than the data directory of many)
            if let Some((_, text)) = OWN.iter().find(|(f, _)| *f == file) {
                return Ok(Hyphenator::with_exceptions(file, text));
            }
            return Err(format!("hyphenation file '{file}' not found; {}", crate::data::missing_hint()));
        };
        let read = || {
            // the older pattern files are latin-1
            let bytes = fs::read(&p).ok()?;
            let text = String::from_utf8(bytes).unwrap_or_else(|e| e.as_bytes().iter().map(|&b| b as char).collect());
            Some(Hyphenator::with_exceptions(file, &text))
        };
        crate::bincache::cached(&p, "hyph", read, Hyphenator::encode, Hyphenator::decode)
            .ok_or_else(|| format!("cannot read hyphenation file '{}'", p.display()))
    }

    fn encode(&self, w: &mut crate::bincache::Writer) {
        w.u32(self.max_len as u32);
        w.u32(self.left_min as u32);
        w.u32(self.right_min as u32);
        w.len(self.values.len());
        w.bytes(&self.values);
        // sorted, so that the same patterns give the same file
        let mut v: Vec<_> = self.patterns.iter().collect();
        v.sort_by_key(|&(_, &(start, _))| start);
        w.len(v.len());
        for (k, &(start, len)) in v {
            w.str(k);
            w.u32(start);
            w.u8(len);
        }
    }

    fn decode(r: &mut crate::bincache::Reader) -> Option<Hyphenator> {
        let (max_len, left_min, right_min) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
        let n = r.len()?;
        let values = r.bytes(n)?.to_vec();
        let m = r.len()?;
        let mut patterns = FnvMap::with_capacity_and_hasher(m, Default::default());
        for _ in 0..m {
            let k = r.string()?;
            let (start, len) = (r.u32()?, r.u8()?);
            if start as usize + len as usize > values.len() {
                return None;
            }
            patterns.insert(k, (start, len));
        }
        Some(Hyphenator { patterns, values, max_len, left_min, right_min, elides: false, listed: true })
    }

    /// the patterns, and for Dutch the words they get wrong, listed below them:
    /// each is a pattern for the whole word, stronger than all others
    fn with_exceptions(file: &str, text: &str) -> Hyphenator {
        let mut h = Hyphenator::parse(text);
        let Some((_, words)) = text.split_once("\n\\hyphenation{").filter(|_| file == "hyphen.nl") else { return h };
        for word in words.split('}').next().unwrap_or("").split_whitespace() {
            let start = h.values.len() as u32;
            let mut letters = String::from(".");
            // (before the first letter there is no break to forbid)
            h.values.extend([0, 0]);
            for c in word.chars() {
                if c == '-' {
                    *h.values.last_mut().unwrap() = 9;
                } else {
                    letters.push(c);
                    h.values.push(8);
                }
            }
            letters.push('.');
            h.values.push(0);
            let n = letters.chars().count();
            h.max_len = h.max_len.max(n);
            h.patterns.insert(letters, (start, (n + 1) as u8));
        }
        h
    }

    pub fn parse(text: &str) -> Hyphenator {
        let mut h = Hyphenator {
            // German has some 25,000 patterns of about 6 bytes each
            patterns: FnvMap::with_capacity_and_hasher(text.len() / 6, Default::default()),
            values: Vec::with_capacity(text.len()),
            max_len: 0,
            left_min: 2,
            right_min: 2,
            elides: false,
            listed: true,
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
                let mut letters = String::with_capacity(tok.len());
                let start = h.values.len();
                h.values.push(0);
                for c in tok.chars() {
                    if let Some(d) = c.to_digit(10) {
                        *h.values.last_mut().unwrap() = d as u8;
                    } else {
                        letters.push(c);
                        h.values.push(0);
                    }
                }
                let n = letters.chars().count();
                h.max_len = h.max_len.max(n);
                if letters.is_empty() {
                    h.values.truncate(start);
                } else {
                    // a pattern given twice: the later one wins, as before
                    h.patterns.insert(letters, (start as u32, (n + 1) as u8));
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
        // a thousand letters are no word; each break point costs time over
        // the word's whole length
        if n < left_min + right_min || n > 1000 {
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
                if let Some(&(start, len)) = self.patterns.get(&key) {
                    let v = &self.values[start as usize..start as usize + len as usize];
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
    fn french_words_and_their_apostrophes() {
        let h = Hyphenator::parse(include_str!("../../data/hyphen/hyphen.fr"));
        let show = |w: &str| {
            let points = h.hyphenate(w);
            w.chars().enumerate().flat_map(|(i, c)| points.contains(&i).then_some('-').into_iter().chain([c])).collect::<String>()
        };
        for want in ["ty-po-gra-phie", "im-pri-me-rie", "construc-tion", "cœur", "ma-nœuvre", "chan-teur", "l'homme", "au-jour-d'hui"] {
            assert_eq!(show(&want.replace('-', "")), want);
        }
    }

    #[test]
    fn spanish_italian_dutch() {
        for (file, words) in [
            ("hyphen.es", &["ti-po-gra-fía", "im-pren-ta", "es-pa-ñol", "ca-rre-te-ra", "cons-truc-ción"][..]),
            ("hyphen.it", &["ti-po-gra-fia", "stam-pa", "co-stru-zio-ne", "bi-glioz-zo", "ar-chi-tet-tu-ra"]),
            ("hyphen.nl", &["ty-po-gra-fie", "boek-druk-kunst", "aan-dachts-trek-ker", "ver-kinds-te", "ge-schie-de-nis"]),
        ] {
            let h = Hyphenator::with_exceptions(file, OWN.iter().find(|(f, _)| *f == file).unwrap().1);
            for want in words {
                let w = want.replace('-', "");
                let points = h.hyphenate(&w);
                let got: String = w.chars().enumerate().flat_map(|(i, c)| points.contains(&i).then_some('-').into_iter().chain([c])).collect();
                assert_eq!(got, *want);
            }
        }
    }

    #[test]
    fn liang_basics() {
        // classic example from Liang's thesis, simplified pattern set
        let h = Hyphenator::parse("\\patterns{\n1na\nn2at\n1tio\n2io\n}\n");
        assert_eq!(h.hyphenate("nation"), vec![2]);
    }
}
