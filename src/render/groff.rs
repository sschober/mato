pub mod man;
pub mod mandoc;
pub mod mom;

/// small capitals as man pages can have them: the `\[x.sc]` glyphs the
/// canonicalizer writes become capital letters
#[must_use]
pub fn small_caps_as_capitals(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("\\[") {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let mut chars = tail[2..].chars();
        match (chars.next(), tail[2..].get(1..5)) {
            (Some(c), Some(".sc]")) if c.is_ascii_alphabetic() => {
                out.push(c.to_ascii_uppercase());
                rest = &tail[7..];
            }
            _ => {
                out.push_str("\\[");
                rest = &tail[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod small_caps_tests {
    #[test]
    fn glyphs_become_capitals() {
        assert_eq!(super::small_caps_as_capitals("\\[A.sc]\\[b.sc] x \\[em]"), "AB x \\[em]");
    }
}

/// a text line that starts with `'` would be a troff request (the
/// diary's `'rum` for "herum"): `\&` before it keeps it text
#[must_use]
pub fn protect_apostrophe_lines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if line.starts_with('\'') {
            out.push_str("\\&");
        }
        out.push_str(line);
    }
    out
}
