//! Chemistry and quantities within a formula: `\ce{2 H2 + O2 -> 2 H2O}`, as
//! LaTeX's package mhchem and GitHub read it, and `\pu{9.81 m/s2}`,
//! `\qty{9.81}{\metre\per\second\squared}` and the like. Each is written out
//! as an ordinary formula, which is then read.

/// what stands before the next sign of a chemical formula
#[derive(Clone, Copy, PartialEq)]
enum Before {
    /// nothing: a number is an amount
    Nothing,
    /// an element or a bracket: a number is how many of them
    Atom,
    /// the same with its numbers and charges
    Counted,
}

/// longest first
const ARROWS: [(&str, &str); 9] = [
    ("<-->", "xrightleftarrows"), ("<=>>", "xrightleftharpoons"), ("<<=>", "xrightleftharpoons"), ("<=>", "xrightleftharpoons"), ("<->", "xleftrightarrow"),
    ("-->", "xrightarrow"), ("->", "xrightarrow"), ("<-", "xleftarrow"), ("→", "xrightarrow"),
];

/// the text up to the bracket that closes the one at `at`, and what is after it
fn within(c: &[char], at: usize) -> (&[char], usize) {
    let (open, close) = (c[at], match c[at] { '[' => ']', '(' => ')', _ => '}' });
    let mut depth = 0;
    let mut i = at;
    while i < c.len() {
        match c[i] {
            '\\' => i += 1,
            x if x == open => depth += 1,
            x if x == close => {
                depth -= 1;
                if depth == 0 {
                    return (&c[at + 1..i], i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    (&c[at + 1..], c.len())
}

/// how many digits there are from `at` on; with a decimal point or comma
fn digits(c: &[char], at: usize, decimals: bool) -> usize {
    let run = |from: usize| c[from.min(c.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let n = run(at);
    if n > 0 && decimals && matches!(c.get(at + n), Some('.' | ',')) {
        let more = run(at + n + 1);
        if more > 0 {
            return n + 1 + more;
        }
    }
    n
}

/// what is raised or lowered: `{…}`, or as far as signs like these go
fn script(c: &[char], at: usize) -> (String, usize) {
    if c.get(at) == Some(&'{') {
        let (inner, end) = within(c, at);
        return (charge(inner), end);
    }
    let n = c[at..].iter().take_while(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | '•' | '*')).count();
    let end = (at + n.max(1)).min(c.len());
    (charge(&c[at..end]), end)
}

/// `2-`, `.`, `n+`
fn charge(c: &[char]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '$' => {
                let end = c[i + 1..].iter().position(|c| *c == '$').map_or(c.len(), |n| i + 1 + n);
                out.push_str(r"\mathnormal{");
                out.extend(&c[i + 1..end]);
                out.push('}');
                i = end;
            }
            '.' | '*' | '•' if !c.get(i + 1).is_some_and(char::is_ascii_digit) || i == 0 => out.push('•'),
            '+' => out.push_str("{+}"),
            '-' => out.push_str("{-}"),
            // (a number that is not known yet)
            x if x.is_ascii_lowercase() && c.len() < 6 && !c.contains(&'\\') && !c.iter().any(|c| c.is_ascii_uppercase()) => {
                out.push_str(r"\mathnormal{");
                out.push(x);
                out.push('}');
            }
            x => out.push(x),
        }
        i += 1;
    }
    out
}

/// `\ce{…}`
pub fn ce(c: &[char]) -> String {
    let mut out = String::with_capacity(4 * c.len());
    let mut before = Before::Nothing;
    let mut space = true;
    let mut i = 0;
    while i < c.len() {
        let x = c[i];
        if x.is_whitespace() {
            space = true;
            i += 1;
            continue;
        }
        let next = c.get(i + 1).copied();
        let ends = |n: Option<char>| n.is_none_or(|n| n.is_whitespace());
        let spaced = std::mem::take(&mut space);
        if spaced {
            // what goes up as a gas, and what falls out
            let sign = match x { '^' => r"\uparrow", 'v' => r"\downarrow", _ => "" };
            if !sign.is_empty() && ends(next) && before != Before::Nothing {
                out.push_str(r"\mathord{");
                out.push_str(sign);
                out.push('}');
                i += 1;
                continue;
            }
        }
        if let Some((sign, name)) = ARROWS.iter().find(|(s, _)| s.chars().enumerate().all(|(k, s)| c.get(i + k) == Some(&s))) {
            i += sign.chars().count();
            let mut words = [String::new(), String::new()];
            for w in &mut words {
                if c.get(i) == Some(&'[') {
                    let (inner, end) = within(c, i);
                    *w = if inner.first() == Some(&'{') { format!(r"\text{{{}}}", within(inner, 0).0.iter().collect::<String>()) } else { ce(inner) };
                    i = end;
                }
            }
            // (one without words has some length as well)
            if words.iter().all(String::is_empty) {
                words[0] = r"\hspace{1.4em}".into();
            }
            out.push_str(&format!(r"\;\{name}[{{{}}}]{{{}}}\;", words[1], words[0]));
            (before, space) = (Before::Nothing, true);
            continue;
        }
        if spaced && before != Before::Nothing && !matches!(x, '+' | '-' | '=' | '*' | '.' | ',' | ';' | ')' | ']' | '}') {
            out.push_str(r"\,");
            before = Before::Nothing;
        }
        match x {
            '0'..='9' if before == Before::Nothing => {
                let n = digits(c, i, true);
                let number = |from: usize, n: usize| c[from..from + n].iter().map(|c| if *c == ',' { "{,}".into() } else { c.to_string() }).collect::<String>();
                let under = if c.get(i + n) == Some(&'/') { digits(c, i + n + 1, false) } else { 0 };
                if under > 0 {
                    out.push_str(&format!(r"\tfrac{{{}}}{{{}}}", number(i, n), number(i + n + 1, under)));
                    i += n + 1 + under;
                } else {
                    out.push_str(&number(i, n));
                    i += n;
                }
                out.push_str(r"\,");
                continue;
            }
            '0'..='9' => {
                // (`CuSO4.5H2O` has a point that is none of a number)
                let n = digits(c, i, x == '0');
                out.push_str(&format!("_{{{}}}", c[i..i + n].iter().collect::<String>()));
                before = Before::Counted;
                i += n;
                continue;
            }
            // `+` and `-` between two, or a charge, or a bond
            '+' | '-' => {
                let charged = before != Before::Nothing && !spaced;
                let more = next.is_some_and(|n| n.is_alphanumeric() || matches!(n, '[' | '{' | '\\'));
                if charged && !more {
                    out.push_str(&format!("^{{{x}}}"));
                    before = Before::Counted;
                    i += 1;
                    continue;
                }
                out.push_str(if x == '-' && charged { r"\mathord{-}" } else if x == '+' { r"\mathbin{+}" } else { r"\mathbin{-}" });
                before = Before::Nothing;
            }
            '=' | '#' if !spaced && !ends(next) => {
                out.push_str(if x == '=' { r"\mathord{=}" } else { r"\mathord{\equiv}" });
                before = Before::Nothing;
            }
            '*' | '.' | '·' | '•' => {
                out.push_str(r"\,\mathord{\cdot}\,");
                (before, space) = (Before::Nothing, true);
            }
            '^' | '_' => {
                let (first, mut end) = script(c, i + 1);
                let mut other = String::new();
                let both = matches!(c.get(end), Some('^' | '_')) && c[end] != x && !c.get(end + 1).is_none_or(|c| c.is_whitespace());
                if both {
                    (other, end) = script(c, end + 1);
                }
                let (mut up, mut down) = if x == '^' { (first, other) } else { (other, first) };
                if before == Before::Nothing {
                    // an isotope's numbers end at the element
                    let (u, d) = (up.chars().count(), down.chars().count());
                    let filled = |s: &str, n: usize| if s.is_empty() || n == 0 { s.to_string() } else { format!(r"\phantom{{{}}}{s}", "0".repeat(n)) };
                    if up.chars().chain(down.chars()).all(|c| c.is_ascii_digit()) {
                        (up, down) = (filled(&up, d.saturating_sub(u)), filled(&down, u.saturating_sub(d)));
                    }
                    out.push_str(&format!(r"\prescript{{{up}}}{{{down}}}{{}}"));
                } else {
                    for (sign, s) in [('_', down), ('^', up)] {
                        if !s.is_empty() {
                            out.push_str(&format!("{sign}{{{s}}}"));
                        }
                    }
                    before = Before::Counted;
                }
                i = end;
                continue;
            }
            '$' => {
                let end = c[i + 1..].iter().position(|c| *c == '$').map_or(c.len(), |n| i + 1 + n);
                out.push_str(r"\mathnormal{");
                out.extend(&c[i + 1..end]);
                out.push('}');
                before = Before::Atom;
                i = end;
            }
            // words
            '{' => {
                let (inner, end) = within(c, i);
                out.push_str(r"\text{");
                out.extend(inner);
                out.push('}');
                before = Before::Atom;
                i = end;
                continue;
            }
            '\\' => {
                // a command with what belongs to it
                let n = c[i + 1..].iter().take_while(|c| c.is_ascii_alphabetic()).count().max(1);
                let mut end = (i + 1 + n).min(c.len());
                while c.get(end) == Some(&'{') {
                    end = within(c, end).1;
                }
                out.push('{');
                out.extend(&c[i..end]);
                out.push('}');
                before = Before::Atom;
                i = end;
                continue;
            }
            '(' | '[' => {
                // (aq), (s): how it is there
                let state = c[i + 1..].iter().take_while(|c| c.is_ascii_lowercase()).count();
                if x == '(' && before != Before::Nothing && (1..4).contains(&state) && c.get(i + 1 + state) == Some(&')') {
                    out.push_str(r"\,(\text{");
                    out.extend(&c[i + 1..i + 1 + state]);
                    out.push_str("})");
                    before = Before::Atom;
                    i += state + 2;
                    continue;
                }
                // (n+1): an amount
                let (sum, end) = within(c, i);
                let amount = sum.iter().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, '+' | '-' | '/')) && sum.iter().any(|c| matches!(c, '+' | '-' | '/'));
                if x == '(' && before == Before::Nothing && amount && end < c.len() {
                    out.push_str(r"\mathnormal{");
                    out.extend(&c[i..end]);
                    out.push_str(r"}\,");
                    i = end;
                    continue;
                }
                out.push(x);
                before = Before::Nothing;
            }
            ')' | ']' => {
                out.push(x);
                before = Before::Atom;
            }
            _ if x.is_alphabetic() => {
                // (`n H2O`: any number of them)
                if x.is_lowercase() && before == Before::Nothing && (ends(next) || next.is_some_and(|n| n.is_uppercase())) && x.is_ascii() {
                    out.push_str(&format!(r"\mathnormal{{{x}}}"));
                    if ends(next) {
                        out.push_str(r"\,");
                        space = true;
                        i += 1;
                        continue;
                    }
                    before = Before::Nothing;
                } else {
                    // an element: a capital with the small letters after it
                    let n = 1 + c[i + 1..].iter().take_while(|c| c.is_lowercase()).count();
                    out.push('{');
                    out.extend(&c[i..i + n]);
                    out.push('}');
                    before = Before::Atom;
                    i += n;
                    continue;
                }
            }
            '%' | '&' => {
                out.push('\\');
                out.push(x);
            }
            _ => {
                out.push(x);
                before = Before::Nothing;
            }
        }
        i += 1;
    }
    out
}

/// a number: `1.5e3`, `1,5`, `+-2`; with `grouped` in threes from five digits on
pub fn number(c: &[char], grouped: bool) -> String {
    let mut out = String::new();
    let mut i = 0;
    let mut decimals = false;
    while i < c.len() {
        match c[i] {
            '0'..='9' => {
                let n = digits(c, i, false);
                for k in 0..n {
                    if grouped && n > 4 && k > 0 && (if decimals { k } else { n - k }) % 3 == 0 {
                        out.push_str(r"\,");
                    }
                    out.push(c[i + k]);
                }
                i += n;
                continue;
            }
            ',' => (out, decimals) = (out + "{,}", true),
            '.' => (out, decimals) = (out + ".", true),
            'e' | 'E' => {
                let sign = usize::from(matches!(c.get(i + 1), Some('-' | '+')));
                let n = digits(c, i + 1 + sign, false);
                if n > 0 {
                    let minus = if c.get(i + 1) == Some(&'-') { "-" } else { "" };
                    let power: String = c[i + 1 + sign..i + 1 + sign + n].iter().collect();
                    out.push_str(&format!(r"{}10^{{{minus}{power}}}", if out.is_empty() { "" } else { r"\times " }));
                    i += 1 + sign + n;
                    continue;
                }
                out.push(c[i]);
            }
            '+' if c.get(i + 1) == Some(&'-') => {
                out.push_str(r"\pm ");
                (decimals, i) = (false, i + 1);
            }
            x if x.is_whitespace() => {}
            x => out.push(x),
        }
        i += 1;
    }
    out
}

/// `\pu{…}`: a number and its unit
pub fn pu(c: &[char]) -> String {
    let start = c.iter().take_while(|c| c.is_whitespace()).count();
    let c = &c[start..];
    let mut n = 0;
    while let Some(x) = c.get(n) {
        let exponent = matches!(x, 'e' | 'E') && n > 0 && (digits(c, n + 1, false) > 0 || matches!(c.get(n + 1), Some('-' | '+')) && digits(c, n + 2, false) > 0);
        if !(x.is_ascii_digit() || matches!(x, '.' | ',' | '+' | '-') || exponent) {
            break;
        }
        n += 1;
    }
    let unit = &c[n + c[n..].iter().take_while(|c| c.is_whitespace()).count()..];
    quantity(&number(&c[..n], false), &units(unit))
}

/// `9.81`, `m/s^2` with the space between them
pub fn quantity(number: &str, unit: &str) -> String {
    let close = number.is_empty() || unit.is_empty() || matches!(unit, "°" | "′" | "″");
    format!("{number}{}{unit}", if close { "" } else { r"\," })
}

/// siunitx's names for them
const UNITS: [(&str, &str); 62] = [
    ("metre", "m"), ("meter", "m"), ("gram", "g"), ("second", "s"), ("ampere", "A"), ("kelvin", "K"), ("mole", "mol"), ("candela", "cd"), ("hertz", "Hz"), ("newton", "N"),
    ("pascal", "Pa"), ("joule", "J"), ("watt", "W"), ("coulomb", "C"), ("volt", "V"), ("farad", "F"), ("ohm", "Ω"), ("siemens", "S"), ("weber", "Wb"), ("tesla", "T"),
    ("henry", "H"), ("celsius", "°C"), ("degreeCelsius", "°C"), ("lumen", "lm"), ("lux", "lx"), ("becquerel", "Bq"), ("gray", "Gy"), ("sievert", "Sv"), ("radian", "rad"), ("steradian", "sr"),
    ("degree", "°"), ("arcminute", "′"), ("arcsecond", "″"), ("percent", r"\%"), ("minute", "min"), ("hour", "h"), ("day", "d"), ("litre", "L"), ("liter", "L"), ("tonne", "t"),
    ("bar", "bar"), ("electronvolt", "eV"), ("dalton", "Da"), ("hectare", "ha"), ("decibel", "dB"), ("bit", "bit"), ("byte", "B"), ("angstrom", "Å"), ("kilogram", "kg"), ("bel", "B"),
    ("kg", "kg"), ("km", "km"), ("cm", "cm"), ("mm", "mm"), ("um", "µm"), ("nm", "nm"), ("ms", "ms"), ("us", "µs"), ("kW", "kW"), ("kWh", "kWh"), ("eV", "eV"), ("K", "K"),
];
/// what stands before them
const PREFIXES: [(&str, &str); 16] = [
    ("nano", "n"), ("micro", "µ"), ("milli", "m"), ("centi", "c"), ("deci", "d"), ("hecto", "h"), ("kilo", "k"), ("mega", "M"), ("giga", "G"), ("tera", "T"),
    ("pico", "p"), ("femto", "f"), ("atto", "a"), ("deca", "da"), ("peta", "P"), ("exa", "E"),
];

/// a unit, with its names or as it is written: `\kilo\gram\per\cubic\metre`,
/// `kg/m^3`, `kg m-3`
pub fn units(c: &[char]) -> String {
    let mut out = String::new();
    let mut i = 0;
    // what is to come: `\per`, `\square`; and that a prefix waits for its unit
    let (mut per, mut power, mut prefixed) = (false, 1, false);
    while i < c.len() {
        let x = c[i];
        if x == '\\' && c.get(i + 1).is_some_and(char::is_ascii_alphabetic) {
            let n = c[i + 1..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
            let name: String = c[i + 1..i + 1 + n].iter().collect();
            i += 1 + n;
            let after = |i: usize| -> (i32, usize) {
                let text = |j: usize| c[i + 1 + usize::from(c.get(i + 1) == Some(&'\\'))..j].iter().collect::<String>();
                let n = c[i.min(c.len())..].iter().skip(1).take_while(|c| c.is_ascii_alphabetic()).count();
                if c.get(i) == Some(&'\\') {
                    match text(i + 1 + n).as_str() {
                        "squared" => return (2, i + 1 + n),
                        "cubed" => return (3, i + 1 + n),
                        "tothe" if c.get(i + 1 + n) == Some(&'{') => {
                            let (p, end) = within(c, i + 1 + n);
                            return (p.iter().collect::<String>().trim().parse().unwrap_or(1), end);
                        }
                        _ => {}
                    }
                }
                (1, i)
            };
            match name.as_str() {
                "per" => per = true,
                "square" => power = 2,
                "cubic" => power = 3,
                "squared" | "cubed" | "tothe" | "of" => {}
                _ => {
                    let of = |all: &[(&str, &'static str)]| all.iter().find(|(n, _)| *n == name).map(|u| u.1);
                    let (unit, prefix) = (of(&UNITS), of(&PREFIXES));
                    let Some(sign) = unit.or(prefix) else {
                        // (a command of formulas, like \Omega)
                        out.push_str(&format!(r"\{name} "));
                        continue;
                    };
                    if !out.is_empty() && !prefixed {
                        out.push_str(r"\,");
                    }
                    out.push_str(sign);
                    prefixed = prefix.is_some();
                    if !prefixed {
                        let (p, end) = after(i);
                        i = end;
                        let p = p * power * if per { -1 } else { 1 };
                        if p != 1 {
                            out.push_str(&format!("^{{{p}}}"));
                        }
                        (per, power) = (false, 1);
                    }
                }
            }
            continue;
        }
        match x {
            '.' | '*' | '·' => out.push_str(r"\mathord{\cdot}"),
            '/' => out.push('/'),
            '~' => out.push_str(r"\,"),
            _ if x.is_whitespace() => {
                if !out.is_empty() && c[i..].iter().any(|c| !c.is_whitespace()) && !c[i - 1].is_whitespace() {
                    out.push_str(r"\,");
                }
            }
            '^' | '_' => {
                out.push(x);
                if c.get(i + 1) == Some(&'{') {
                    let (inner, end) = within(c, i + 1);
                    out.push('{');
                    out.extend(inner);
                    out.push('}');
                    i = end;
                    continue;
                }
                let sign = usize::from(matches!(c.get(i + 1), Some('-' | '+')));
                let n = sign + digits(c, i + 1 + sign, false);
                out.push('{');
                out.extend(&c[i + 1..i + 1 + n]);
                out.push('}');
                i += n;
            }
            // `s-1`, `m2`
            '0'..='9' | '-' if i > 0 && (c[i - 1].is_alphabetic() || c[i - 1] == '°') => {
                let sign = usize::from(x == '-');
                let n = sign + digits(c, i + sign, false);
                out.push_str(&format!("^{{{}}}", c[i..i + n].iter().collect::<String>()));
                i += n;
                continue;
            }
            '%' | '&' => {
                out.push('\\');
                out.push(x);
            }
            _ => out.push(x),
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    fn of(f: impl Fn(&[char]) -> String, s: &str) -> String {
        f(&s.chars().collect::<Vec<_>>())
    }

    #[test]
    fn substances() {
        let ce = |s| of(super::ce, s);
        assert_eq!(ce("H2O"), "{H}_{2}{O}");
        assert_eq!(ce("SO4^2-"), "{S}{O}_{4}^{2{-}}");
        assert_eq!(ce("Na+"), "{Na}^{+}");
        assert_eq!(ce("[Fe(CN)6]^{4-}"), "[{Fe}({C}{N})_{6}]^{4{-}}");
        assert_eq!(ce("CuSO4.5H2O"), r"{Cu}{S}{O}_{4}\,\mathord{\cdot}\,5\,{H}_{2}{O}");
        assert_eq!(ce("CuSO4 * 5 H2O"), ce("CuSO4.5H2O"));
        assert_eq!(ce("^{14}_{6}C"), r"\prescript{14}{\phantom{0}6}{}{C}");
        assert_eq!(ce("C#N-"), r"{C}\mathord{\equiv}{N}^{-}");
        assert_eq!(ce("CH3-CH=CH2"), r"{C}{H}_{3}\mathord{-}{C}{H}\mathord{=}{C}{H}_{2}");
        assert_eq!(ce("NaCl(aq)"), r"{Na}{Cl}\,(\text{aq})");
        assert_eq!(ce("C_nH_{2n+2}"), r"{C}_{\mathnormal{n}}{H}_{2\mathnormal{n}{+}2}");
    }

    #[test]
    fn reactions() {
        let ce = |s| of(super::ce, s);
        assert_eq!(ce("2 H2 + O2 -> 2 H2O"), r"2\,{H}_{2}\mathbin{+}{O}_{2}\;\xrightarrow[{}]{\hspace{1.4em}}\;2\,{H}_{2}{O}");
        assert_eq!(ce("A ->[H2O][{heat}] B"), r"{A}\;\xrightarrow[{\text{heat}}]{{H}_{2}{O}}\;{B}");
        assert_eq!(ce("Na+ + Cl-"), r"{Na}^{+}\mathbin{+}{Cl}^{-}");
        assert_eq!(ce("1/2 O2"), r"\tfrac{1}{2}\,{O}_{2}");
        assert_eq!(ce("BaSO4 v"), r"{Ba}{S}{O}_{4}\mathord{\downarrow}");
        assert_eq!(ce("(n+1) H2O"), r"\mathnormal{(n+1)}\,{H}_{2}{O}");
        assert_eq!(ce("n H2O"), r"\mathnormal{n}\,{H}_{2}{O}");
    }

    #[test]
    fn quantities() {
        let (pu, unit) = (|s| of(super::pu, s), |s: &str| super::units(&s.chars().collect::<Vec<_>>()));
        assert_eq!(pu("9.81 m/s2"), r"9.81\,m/s^{2}");
        assert_eq!(pu("1.5e-3 mol*L-1"), r"1.5\times 10^{-3}\,mol\mathord{\cdot}L^{-1}");
        assert_eq!(pu("20 °C"), r"20\,°C");
        assert_eq!(unit(r"\kilo\gram\per\cubic\metre"), r"kg\,m^{-3}");
        assert_eq!(unit(r"\metre\per\second\squared"), r"m\,s^{-2}");
        assert_eq!(unit("kg.m/s^2"), r"kg\mathord{\cdot}m/s^{2}");
        assert_eq!(super::number(&"1234567,12345".chars().collect::<Vec<_>>(), true), r"1\,234\,567{,}123\,45");
    }

    #[test]
    fn nothing_stops_them() {
        for s in ["", "^", "_", "{", "[", "->[", "->[a", "H^", "H_", "H^{", "$", "$x", "\\", "\\x{", "1/", "1.", "-", "+", "e", "1e", "^^", "\\per", "\\tothe{", "\\metre\\tothe", " ^", "H ^", "é2", "(aq"] {
            let c: Vec<char> = s.chars().collect();
            super::ce(&c);
            super::pu(&c);
            super::units(&c);
            super::number(&c, true);
        }
    }
}
