//! mato's escapes for characters: `\(en` and `\[bu]`, short names for
//! signs a keyboard lacks, `\[u2192]` for any other by its code point.
//! (The names are those of roff, which mato's documents have used from
//! the start.)

/// the character an escape's name stands for
#[must_use]
pub fn char_of(name: &str) -> Option<char> {
    Some(match name {
        "en" => '\u{2013}',
        "em" => '\u{2014}',
        "hy" => '-',
        "mi" => '\u{2212}',
        "lq" => '\u{201C}',
        "rq" => '\u{201D}',
        "Bq" => '\u{201E}',
        "bq" => '\u{201A}',
        "oq" => '\u{2018}',
        "cq" => '\u{2019}',
        "aq" => '\'',
        "dq" => '"',
        "Fo" => '\u{AB}',
        "Fc" => '\u{BB}',
        "fo" => '\u{2039}',
        "fc" => '\u{203A}',
        "bu" => '\u{2022}',
        "de" => '\u{B0}',
        "sc" => '\u{A7}',
        "dg" => '\u{2020}',
        "dd" => '\u{2021}',
        "ct" => '\u{A2}',
        "co" => '\u{A9}',
        "rg" => '\u{AE}',
        "tm" => '\u{2122}',
        "ga" => '`',
        "ha" => '^',
        "ti" => '~',
        "rs" => '\\',
        "sl" => '/',
        "pl" => '+',
        "eq" => '=',
        "mu" => '\u{D7}',
        "di" => '\u{F7}',
        "+-" => '\u{B1}',
        "->" => '\u{2192}',
        "<-" => '\u{2190}',
        "Eu" | "eu" => '\u{20AC}',
        "Po" => '\u{A3}',
        "Ye" => '\u{A5}',
        "12" => '\u{BD}',
        "14" => '\u{BC}',
        "34" => '\u{BE}',
        "ff" => '\u{FB00}',
        "fi" => '\u{FB01}',
        "fl" => '\u{FB02}',
        "Fi" => '\u{FB03}',
        "Fl" => '\u{FB04}',
        "ss" => '\u{DF}',
        "ae" => '\u{E6}',
        "AE" => '\u{C6}',
        "oe" => '\u{153}',
        "OE" => '\u{152}',
        "/o" => '\u{F8}',
        "/O" => '\u{D8}',
        "oa" => '\u{E5}',
        "oA" => '\u{C5}',
        ",c" => '\u{E7}',
        ",C" => '\u{C7}',
        "~n" => '\u{F1}',
        "~N" => '\u{D1}',
        _ => return by_code(name).or_else(|| accented(name)),
    })
}

/// inline code as a literal: there a backslash is a backslash and starts
/// no escape. Two of them are one, as they always were.
pub fn code(t: &crate::Tree) -> Option<String> {
    let crate::Tree::Literal(s) = t else { return None };
    s.contains('\\').then(|| s.replace("\\\\", "\\").replace('\\', "\\\\"))
}

fn by_code(name: &str) -> Option<char> {
    let hex = name.strip_prefix('u').filter(|h| (4..=6).contains(&h.len()))?;
    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
}

/// `:a` is ä, `'e` é, `` `e `` è, `^e` ê
fn accented(name: &str) -> Option<char> {
    const PLAIN: &str = "aeiouAEIOU";
    let mut it = name.chars();
    let (accent, letter, None) = (it.next()?, it.next()?, it.next()) else { return None };
    let with = match accent {
        ':' => "äëïöüÄËÏÖÜ",
        '\'' => "áéíóúÁÉÍÓÚ",
        '`' => "àèìòùÀÈÌÒÙ",
        '^' => "âêîôûÂÊÎÔÛ",
        _ => return None,
    };
    with.chars().nth(PLAIN.find(letter)?)
}

const DIGITS: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];

/// the figure of `one.oldstyle`
#[must_use]
pub fn oldstyle(name: &str) -> Option<char> {
    let base = name.strip_suffix(".oldstyle")?;
    DIGITS.iter().position(|d| *d == base).map(|i| char::from(b'0' + i as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(char_of("en"), Some('–'));
        assert_eq!(char_of("u2192"), Some('→'));
        assert_eq!((char_of(":u"), char_of("'E"), char_of("^x")), (Some('ü'), Some('É'), None));
        assert_eq!((char_of("a.sc"), char_of("us"), char_of("")), (None, None, None));
        assert_eq!((oldstyle("nine.oldstyle"), oldstyle("ten.oldstyle"), oldstyle("one")), (Some('9'), None, None));
    }
}
