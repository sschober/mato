//! which quotation marks open and which close, where that is not plain:
//! `"a "b" c"` has a quotation in another, `'a'` is one in single marks,
//! while the `'` of `don't`, `'tis` and `the dogs' bowl` is an apostrophe.

use std::collections::{HashMap, HashSet};

use super::{blocks, emphasis};

#[derive(Default)]
pub(super) struct Marks {
    /// the `"` that open a quotation within another
    pub nested: HashSet<usize>,
    /// the `'` that are quotation marks: do they open?
    pub single: HashMap<usize, bool>,
}

/// what may be cut off at the start of a word (rock 'n' roll, 'tis, 's
/// Morgens, 't huis): one of these opens a quotation only by itself
const CUT: [&str; 31] = [
    "n", "s", "t", "m", "k", "d", "tis", "twas", "twere", "em", "cause", "cos", "bout", "til", "till",
    "ne", "nen", "nem", "ner", "mal", "rum", "ran", "rauf", "raus", "rein", "rüber", "runter", "nauf", "naus", "nunter", "nüber",
];

/// where the paragraph ends that `from` is in
fn para_end(input: &[u8], from: usize) -> usize {
    memchr::memmem::find(&input[from..], b"\n\n").map_or(input.len(), |n| from + n)
}

/// may the `"` or `'` at `at` begin a quotation, by what is around it?
/// (one that also ends one: no)
pub(super) fn opens(text: &str, at: usize) -> bool {
    let b = text.as_bytes();
    let emphasis = |c: &u8| matches!(c, b'*' | b'_');
    let before = b[..at].iter().rev().take(4).take_while(|c| emphasis(c)).count();
    let after = b[at + 1..].iter().take(8).take_while(|c| emphasis(c) || matches!(c, b'"' | b'\'')).count();
    let (before, after) = (text[..at - before].chars().next_back(), text[at + 1 + after..].chars().next());
    before.is_none_or(|c| c.is_whitespace() || "([{>|/-–—„“«‚‘\"'".contains(c)) && after.is_some_and(|c| c.is_alphanumeric() || "([{`$„“«‚‘¿¡…\\<&#@".contains(c))
}

/// ... and may the `'` end one?
fn closes(text: &str, at: usize) -> bool {
    !text[..at].ends_with(char::is_whitespace) && !text[at + 1..].starts_with(char::is_alphanumeric)
}

/// is this an apostrophe that only looks like an opening mark, unless the
/// quotation ends right after the word?
fn cut(text: &str, at: usize) -> bool {
    let word = |c: &char| c.is_alphanumeric();
    let first: String = text[at + 1..].chars().take_while(word).take(16).collect();
    first.starts_with(|c: char| c.is_ascii_digit()) || CUT.contains(&first.to_lowercase().as_str())
}

/// has a line of text a quotation in single marks?
pub(super) fn any_single(text: &str) -> bool {
    memchr::memchr_iter(b'\'', text.as_bytes()).any(|at| opens(text, at)) && !marks(text).single.is_empty()
}

/// a `'` that may open a quotation
struct Open {
    at: usize,
    /// how many double ones are open there
    depth: usize,
    cut: bool,
}

pub(super) fn marks(text: &str) -> Marks {
    let input = text.as_bytes();
    let mut found = Marks::default();
    // the double marks open in this paragraph, the nested ones in it
    let (mut open, mut nested): (Vec<usize>, Vec<usize>) = Default::default();
    let mut single: Option<Open> = None;
    let mut row = false;
    // up to where nothing closes a formula, or code of so many backticks
    let mut no_math = 0;
    let mut no_code: HashMap<usize, usize> = HashMap::new();
    let mut i = 0;
    while i < input.len() {
        if i == 0 || input[i - 1] == b'\n' {
            let line = text[i..].split('\n').next().unwrap_or("");
            row = line.trim_start().starts_with('|');
            if line.is_empty() {
                // what is not in pairs is read from left to right
                if open.is_empty() {
                    found.nested.extend(&nested);
                }
                open.clear();
                nested.clear();
                single = None;
            } else if row || emphasis::starts_block(line, true) {
                single = None;
            }
        }
        match input[i] {
            b'\\' => i += 2,
            b'<' => i = emphasis::address_end(input, i).unwrap_or(i + 1),
            b'$' if i >= no_math => match emphasis::math(input, i) {
                Ok(m) => i = m.end,
                Err(none) => {
                    if none {
                        no_math = para_end(input, i);
                    }
                    i += 1;
                }
            },
            b'`' => {
                let n = input[i..].iter().take_while(|c| **c == b'`').count();
                let end = if no_code.get(&n).is_some_and(|&e| i < e) { None } else { emphasis::code_end(input, i + n, n) };
                if end.is_none() {
                    no_code.insert(n, if n < 3 { para_end(input, i) } else { input.len() });
                }
                i = end.unwrap_or(i + n);
            }
            // (the title of a link is none of the text)
            b']' if input.get(i + 1) == Some(&b'(') => i = blocks::target(&text[i + 2..]).map_or(i + 1, |(_, n)| i + 3 + n),
            b'|' if row => {
                single = None;
                i += 1;
            }
            b'"' => {
                if open.is_empty() {
                    open.push(i);
                } else if opens(text, i) && (input[i - 1] != b'"' || open.last() == Some(&(i - 1))) {
                    open.push(i);
                    nested.push(i);
                } else {
                    open.pop();
                    single.take_if(|s| s.depth > open.len());
                }
                i += 1;
            }
            b'\'' => {
                let depth = open.len();
                if opens(text, i) {
                    single = Some(Open { at: i, depth, cut: cut(text, i) });
                } else if let Some(s) = single.as_ref().filter(|s| s.depth == depth && closes(text, i)) {
                    // ('n' is no quotation, 'was' is one)
                    let word = &text[s.at + 1..i];
                    if !s.cut || word != "n" && word.chars().all(char::is_alphanumeric) {
                        found.single.insert(s.at, true);
                        found.single.insert(i, false);
                    }
                    single = None;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    if open.is_empty() {
        found.nested.extend(&nested);
    }
    found
}

#[cfg(test)]
mod tests {
    use crate::lang::Lang;
    use crate::Render;

    fn page(text: &str, lang: Lang) -> String {
        let config = crate::config::Config { quotes: lang, ..crate::config::Config::default() };
        let mut r: Box<dyn Render + '_> = Box::new(crate::render::html::new(&config));
        let page = crate::transform(&mut r, &mut crate::process::code_block::CodeBlockProcessor {}, &config, text);
        let page = page.split("<article>").nth(1).unwrap().split("</article>").next().unwrap();
        let page = [("&bdquo;", "„"), ("&ldquo;", "“"), ("&rdquo;", "”"), ("<p>", ""), ("</p>", "")].iter().fold(page.to_string(), |p, (a, b)| p.replace(a, b));
        page.trim().to_string()
    }

    #[test]
    fn quotations_within_others() {
        for (src, en, de) in [
            (r#""a "b" c""#, "“a ‘b’ c”", "„a ‚b‘ c“"),
            (r#""a 'b' c""#, "“a ‘b’ c”", "„a ‚b‘ c“"),
            (r#""a "b "c" d"""#, "“a ‘b “c” d’”", "„a ‚b „c“ d‘“"),
            (r#"""a" b""#, "“‘a’ b”", "„‚a‘ b“"),
            (r#""a *"b"* c""#, "“a <em>‘b’</em> c”", "„a <em>‚b‘</em> c“"),
            (r#""a" and "b" and "c""#, "“a” and “b” and “c”", "„a“ and „b“ and „c“"),
        ] {
            assert_eq!(page(src, Lang::En), en, "{src}");
            assert_eq!(page(src, Lang::De), de, "{src}");
        }
        assert_eq!(page(r#"("a ("b") c")"#, Lang::En), "(“a (‘b’) c”)");
        assert_eq!(page(r#""a "b" c""#, Lang::Fr), "«\u{a0}a “b” c\u{a0}»");
        assert!(page(r#""a [b](c "d") "e" f""#, Lang::En).ends_with("</a> ‘e’ f”"));
        // one too many: from left to right
        assert_eq!(page(r#""a "b" c"#, Lang::En), "“a ”b\" c");
        assert_eq!(page(r#"5" by 3" and "a""#, Lang::En), "5“ by 3” and “a”");
    }

    #[test]
    fn single_marks() {
        for (src, want) in [
            ("'a b' c", "‘a b’ c"),
            ("He said: 'don't go', 'yes'.", "He said: ‘don't go’, ‘yes’."),
            ("'*a*' ('b') *'c'*", "‘<em>a</em>’ (‘b’) <em>‘c’</em>"),
            ("a 'b \n c' d", "a ‘b \n c’ d"),
            ("# The 'a' of b", "<h1 class=\"heading-1\">The ‘a’ of b</h1>"),
            ("'was' and 'rum'", "‘was’ and ‘rum’"),
        ] {
            assert_eq!(page(src, Lang::En), want, "{src}");
        }
        assert_eq!(page("Das 'er' ist", Lang::De), "Das ‚er‘ ist");
        for same in ["rock 'n' roll", "'tis the dogs' bowl", "the '90s and the girls' day", "don't", "'rum und die Kinder' da", "a 'b", "'a\n\nb'", "5' 3", "`'a'`", "l'homme d'or", "'s morgens de jongens' huis"] {
            assert!(!page(same, Lang::De).contains(['‘', '‚', '’']), "{same}: {}", page(same, Lang::De));
        }
    }

    #[test]
    fn quick_however_many() {
        for s in ["\"a ", "'a ", "\"a \"b\" ", "`'a ", "``'a ", "$'a ", "\"(", "\"*'a* ", "'a' "] {
            crate::parser::Parser::parse(&s.repeat(20_000)).dispose();
        }
    }

    #[test]
    fn written_as_they_were() {
        let src = "\"a \"b\" 'c' d\" 'tis";
        assert_eq!(crate::render::markdown::Renderer::new().render(crate::parser::Parser::parse(src)), src);
    }
}
