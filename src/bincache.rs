//! A binary cache of what is read from a data file (a font description,
//! hyphenation patterns), in `$XDG_CACHE_HOME/mato` or `~/.cache/mato`.
//!
//! Reading a groff font description of 40,000 kerning pairs takes
//! milliseconds; reading the same tables back from their binary form a
//! fraction of that. A cache file starts with a header naming its kind,
//! the format and the data file's size and modification time; when any
//! of them does not match, the data file is read again and the cache file
//! rewritten (to a temporary name, then renamed, so that parallel runs
//! never see half a file). A cache file that cannot be written is no
//! error, nor is one that cannot be read: the data file is read as
//! before. `MATO_NO_FONT_CACHE=1` turns the cache off.
//!
//! The encoding is little-endian, lengths as u32, strings as UTF-8.
use std::fs;
use std::hash::Hasher;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// bumped whenever an encoding, or what is cached, changes
const FORMAT: u32 = 3;
const MAGIC: &[u8; 8] = b"MATOBIN\0";

/// the cache directory, None when the cache is off
fn dir() -> Option<PathBuf> {
    if std::env::var_os("MATO_NO_FONT_CACHE").is_some_and(|v| v == "1") {
        return None;
    }
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("mato"))
}

/// what identifies a data file's state: its size and modification time
fn stamp(data: &Path) -> Option<(u64, u128)> {
    let m = fs::metadata(data).ok()?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    Some((m.len(), t))
}

/// the cache file for a data file: its name and a hash of its full path
/// (the same font may sit in several data directories), plus the kind
fn cache_path(dir: &Path, data: &Path, kind: &str) -> PathBuf {
    let mut h = crate::render::grout::font::Fnv::default();
    h.write(data.as_os_str().as_encoded_bytes());
    let name = data.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    dir.join(format!("{name}.{:016x}.{kind}", h.finish()))
}

/// the tables of `data`, from the cache when it is current, else built
/// with `build` (which reads the data file) and written to the cache.
/// `kind` names what is cached ("grout", "grout-nf", "gropdf", ...).
pub fn cached<T>(data: &Path, kind: &str, build: impl FnOnce() -> Option<T>, encode: impl Fn(&T, &mut Writer), decode: impl Fn(&mut Reader) -> Option<T>) -> Option<T> {
    cached_in(dir(), data, kind, build, encode, decode)
}

fn cached_in<T>(dir: Option<PathBuf>, data: &Path, kind: &str, build: impl FnOnce() -> Option<T>, encode: impl Fn(&T, &mut Writer), decode: impl Fn(&mut Reader) -> Option<T>) -> Option<T> {
    let (Some(dir), Some(stamp)) = (dir, stamp(data)) else { return build() };
    let path = cache_path(&dir, data, kind);
    if let Ok(bytes) = fs::read(&path) {
        let mut r = Reader { b: &bytes, pos: 0 };
        if r.header(kind, stamp) {
            if let Some(v) = decode(&mut r) {
                if r.pos == bytes.len() {
                    return Some(v);
                }
            }
        }
    }
    let v = build()?;
    // the data file changed while it was read: don't cache that state
    if self::stamp(data) == Some(stamp) {
        let mut w = Writer(Vec::new());
        w.bytes(MAGIC);
        w.u32(FORMAT);
        w.str(kind);
        w.u64(stamp.0);
        w.u64((stamp.1 >> 64) as u64);
        w.u64(stamp.1 as u64);
        encode(&v, &mut w);
        let tmp = path.with_extension(format!("{kind}.tmp{}", std::process::id()));
        let ok = fs::create_dir_all(&dir).is_ok() && fs::write(&tmp, &w.0).is_ok() && fs::rename(&tmp, &path).is_ok();
        if !ok {
            let _ = fs::remove_file(&tmp);
        }
    }
    Some(v)
}

pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn bytes(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn len(&mut self, n: usize) {
        self.u32(n as u32);
    }
    pub fn str(&mut self, s: &str) {
        self.len(s.len());
        self.bytes(s.as_bytes());
    }
    pub fn char(&mut self, c: char) {
        self.u32(c as u32);
    }
}

pub struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Reader { b, pos: 0 }
    }
    fn header(&mut self, kind: &str, stamp: (u64, u128)) -> bool {
        let mut ok = || -> Option<bool> {
            let magic_ok = self.bytes(MAGIC.len())? == MAGIC;
            let format_ok = self.u32()? == FORMAT;
            let kind_ok = self.str()? == kind;
            let len_ok = self.u64()? == stamp.0;
            let hi = self.u64()? as u128;
            let lo = self.u64()? as u128;
            Some(magic_ok && format_ok && kind_ok && len_ok && (hi << 64 | lo) == stamp.1)
        };
        ok().unwrap_or(false)
    }
    /// how far it has read
    pub fn pos(&self) -> usize {
        self.pos
    }
    pub fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.pos..self.pos.checked_add(n)?)?;
        self.pos += n;
        Some(s)
    }
    pub fn u8(&mut self) -> Option<u8> {
        Some(self.bytes(1)?[0])
    }
    pub fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }
    pub fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }
    pub fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.bytes(8)?.try_into().ok()?))
    }
    /// a length, checked against what is left (a damaged file must not
    /// make us reserve gigabytes)
    pub fn len(&mut self) -> Option<usize> {
        let n = self.u32()? as usize;
        (n <= self.b.len() - self.pos).then_some(n)
    }
    pub fn str(&mut self) -> Option<&'a str> {
        let n = self.len()?;
        std::str::from_utf8(self.bytes(n)?).ok()
    }
    pub fn string(&mut self) -> Option<String> {
        self.str().map(str::to_string)
    }
    pub fn char(&mut self) -> Option<char> {
        char::from_u32(self.u32()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_invalidation() {
        let tmp = std::env::temp_dir().join(format!("mato-bincache-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let dir = || Some(tmp.join("cache/mato"));
        let data = tmp.join("data.txt");
        fs::write(&data, "1 2 3").unwrap();
        let parse = |calls: &std::cell::Cell<u32>| {
            calls.set(calls.get() + 1);
            Some(fs::read_to_string(&data).ok()?.split(' ').map(|s| s.parse().unwrap()).collect::<Vec<u32>>())
        };
        let enc = |v: &Vec<u32>, w: &mut Writer| {
            w.len(v.len());
            v.iter().for_each(|&x| w.u32(x));
        };
        let dec = |r: &mut Reader| -> Option<Vec<u32>> { (0..r.len()?).map(|_| r.u32()).collect() };
        let calls = std::cell::Cell::new(0);
        assert_eq!(cached_in(dir(), &data, "t", || parse(&calls), enc, dec), Some(vec![1, 2, 3]));
        assert_eq!(cached_in(dir(), &data, "t", || parse(&calls), enc, dec), Some(vec![1, 2, 3]));
        assert_eq!(calls.get(), 1, "second reading from the cache");
        // another kind: its own file
        assert_eq!(cached_in(dir(), &data, "u", || parse(&calls), enc, dec), Some(vec![1, 2, 3]));
        assert_eq!(calls.get(), 2);
        // the data file changes (size): read again
        fs::write(&data, "1 2 3 4").unwrap();
        assert_eq!(cached_in(dir(), &data, "t", || parse(&calls), enc, dec), Some(vec![1, 2, 3, 4]));
        assert_eq!(calls.get(), 3);
        // a damaged cache file: read again, no panic
        let cache_dir = tmp.join("cache/mato");
        for e in fs::read_dir(&cache_dir).unwrap() {
            let p = e.unwrap().path();
            let b = fs::read(&p).unwrap();
            fs::write(&p, &b[..b.len() - 3]).unwrap();
        }
        assert_eq!(cached_in(dir(), &data, "t", || parse(&calls), enc, dec), Some(vec![1, 2, 3, 4]));
        assert_eq!(calls.get(), 4);
        fs::remove_dir_all(&tmp).unwrap();
    }
}
