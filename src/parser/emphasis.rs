//! `*italic*`, `**bold**`, `***both***` and the same with `_`: which marks
//! belong together, by the rules of CommonMark. A mark opens where text follows
//! it and closes where text is before it, so `5 * 3` has none; `**a *b* c**`
//! nests, and a `_` within a word is text.

use std::collections::HashMap;

use super::blocks;

/// where a pair opens: how many marks (1 or 2) it has on either side, and
/// where the closing ones start
pub(super) type Pairs = HashMap<usize, (usize, usize)>;

/// how many open runs a closing one looks back at
const LOOK_BACK: usize = 32;

/// marks that may still open a pair; `len` of `all` are left, from `start`
struct Run {
    mark: u8,
    start: usize,
    len: usize,
    all: usize,
    closes: bool,
}

/// may the run from `from` to `to` open, may it close?
pub(super) fn flanks(text: &str, from: usize, to: usize) -> (bool, bool) {
    let before = text[..from].chars().next_back().unwrap_or(' ');
    let after = text[to..].chars().next().unwrap_or(' ');
    let punctuation = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
    let open = !after.is_whitespace() && (!punctuation(after) || before.is_whitespace() || punctuation(before));
    let close = !before.is_whitespace() && (!punctuation(before) || after.is_whitespace() || punctuation(after));
    if text.as_bytes()[from] == b'_' {
        return (open && (!close || punctuation(before)), close && (!open || punctuation(after)));
    }
    (open, close)
}

/// does a block of its own start with this line of a paragraph?
pub(super) fn starts_block(line: &str, in_list: bool) -> bool {
    let l = line.trim_start();
    let hashes = l.bytes().take_while(|c| *c == b'#').count();
    match blocks::numbered(l) {
        Some(_) if in_list || l.starts_with("1.") || l.starts_with("1)") => return true,
        _ => {}
    }
    ["- ", "* ", "+ ", "-\t", "*\t", "+\t", "```", "~~~"].iter().any(|m| l.starts_with(m))
        || (1..=6).contains(&hashes) && l[hashes..].starts_with([' ', '\t'])
        || blocks::is_quote(l)
}

/// does a block of its own start in the line at `at`, which goes on with a
/// paragraph otherwise? A number other than 1 does so only in a list.
pub(super) fn block_at(text: &str, at: usize) -> bool {
    let line = |at: usize| {
        let end = memchr::memchr(b'\n', &text.as_bytes()[at..]).map_or(text.len(), |n| at + n);
        &text[at..end]
    };
    if starts_block(line(at), false) {
        return true;
    }
    if blocks::numbered(line(at).trim_start()).is_none() {
        return false;
    }
    let (mut at, mut next) = (at, line(at));
    // (a list's items are not long)
    for _ in 0..200 {
        let Some(end) = at.checked_sub(1) else { break };
        at = memchr::memrchr(b'\n', &text.as_bytes()[..end]).map_or(0, |n| n + 1);
        let l = &text[at..end];
        if l.is_empty() && !next.starts_with([' ', '\t']) {
            return false;
        }
        if starts_block(l, true) {
            return blocks::numbered(l.trim_start()).is_some() || starts_list(l);
        }
        next = l;
    }
    false
}

fn starts_list(line: &str) -> bool {
    line.trim_start().starts_with(['-', '*', '+'])
}

/// the block of code whose fence of `n` marks is at `at`: where it ends, None
/// if these are none. What closes it may have more marks.
fn fenced(text: &str, at: usize, n: usize) -> Option<usize> {
    // (what is further in than this is not at the start of its line)
    const FURTHEST: usize = 1000;
    let input = text.as_bytes();
    let near = at.saturating_sub(FURTHEST);
    let from = memchr::memrchr(b'\n', &input[near..at]).map(|i| near + i + 1).or((near == 0).then_some(0))?;
    if n < 3 || !input[from..at].iter().all(|c| c.is_ascii_digit() || b" \t-*+.)[]xX".contains(c)) {
        return None;
    }
    let mut lines = text[at..].split_inclusive('\n');
    let first = lines.next()?;
    let fence = blocks::fence(first)?;
    let mut end = at + first.len();
    for l in lines {
        end += l.len();
        if blocks::closes_fence(l, fence) {
            // (the `\n` after it is the next line's)
            return Some(end - usize::from(l.ends_with('\n')));
        }
    }
    Some(text.len())
}

/// the end of the code at `at`, in a line or a block, that starts with `n`
/// backticks
pub(super) fn code_at(text: &str, at: usize, n: usize) -> Option<usize> {
    fenced(text, at, n).or_else(|| code_end(text, at + n, n))
}

/// `<https://…>` at `from`: where it ends
pub(super) fn address_end(input: &[u8], from: usize) -> Option<usize> {
    let rest = &input[from + 1..input.len().min(from + 2000)];
    let scheme = rest.iter().position(|c| !(c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-')))?;
    if scheme < 2 || rest[scheme] != b':' {
        return None;
    }
    let n = rest.iter().position(|c| c.is_ascii_whitespace() || matches!(c, b'<' | b'>'))?;
    (rest[n] == b'>').then_some(from + n + 2)
}

/// `[text](address)`: from where each starts to where its text and it end
fn links(text: &str) -> HashMap<usize, (usize, usize)> {
    let mut found = HashMap::new();
    if !text.contains("](") {
        return found;
    }
    let input = text.as_bytes();
    let mut open: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < input.len() {
        match input[i] {
            b'\\' => i += 2,
            b'\n' if input.get(i + 1) == Some(&b'\n') => {
                open.clear();
                i += 1;
            }
            b'`' => {
                let n = input[i..].iter().take_while(|c| **c == b'`').count();
                i = code_at(text, i, n).unwrap_or(i + n);
            }
            b'<' => i = address_end(input, i).unwrap_or(i + 1),
            b'[' => {
                open.push(i);
                i += 1;
            }
            b']' => {
                let start = open.pop();
                let target = start.filter(|_| input.get(i + 1) == Some(&b'(')).and_then(|s| Some((s, blocks::target(text.get(i + 2..)?)?.1)));
                if let Some((start, n)) = target {
                    let end = i + 3 + n;
                    found.insert(start, (i, end));
                    // a link holds no other: what is around this one is text
                    if start == 0 || input[start - 1] != b'!' {
                        open.clear();
                    }
                    i = end;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    found
}

pub(super) fn pairs(text: &str) -> Pairs {
    let input = text.as_bytes();
    let mut found = Pairs::new();
    let mut open: Vec<Run> = Vec::new();
    let mut in_list = false;
    // the links that `i` is in: where the text and the link end, and what was open before
    let links = links(text);
    let mut within: Vec<(usize, usize, Vec<Run>)> = Vec::new();
    // up to where nothing closes a formula
    let mut no_math = 0;
    let mut i = 0;
    while i < input.len() {
        if let Some((_, end, before)) = within.pop_if(|(close, ..)| i >= *close) {
            open = before;
            i = i.max(end);
            continue;
        }
        if i == 0 || input[i - 1] == b'\n' {
            let line = text[i..].split('\n').next().unwrap_or("");
            if line.is_empty() {
                in_list = false;
                open.clear();
            } else if starts_block(line, in_list) {
                open.clear();
                in_list |= blocks::numbered(line.trim_start()).is_some();
                // the star of a list
                let indent = line.len() - line.trim_start().len();
                if line[indent..].starts_with("* ") {
                    i += indent + 1;
                    continue;
                }
            }
        }
        match input[i] {
            b'\\' => i += 2,
            b'[' if links.contains_key(&i) => {
                let (close, end) = links[&i];
                within.push((close, end, std::mem::take(&mut open)));
                i += 1;
            }
            b'<' => i = address_end(input, i).unwrap_or(i + 1),
            // nor does a formula
            b'$' if i >= no_math => match math(input, i) {
                Ok(m) => i = m.end,
                Err(none) => {
                    if none {
                        no_math = input[i..].windows(2).position(|w| w == b"\n\n").map_or(input.len(), |n| i + n);
                    }
                    i += 1;
                }
            },
            // code holds no marks
            b'`' => {
                let n = input[i..].iter().take_while(|c| **c == b'`').count();
                i = code_at(text, i, n).unwrap_or(i + n);
            }
            c @ (b'*' | b'_') => {
                let n = input[i..].iter().take_while(|d| **d == c).count();
                run(text, i, n, &mut open, &mut found);
                i += n;
            }
            _ => i += 1,
        }
    }
    found
}

/// a formula: what is in it, where it ends, and whether it stands by itself
pub(super) struct Formula {
    pub tex: std::ops::Range<usize>,
    pub end: usize,
    pub display: bool,
}

/// the formula that starts with the `$` at `from`. `$5 and $6` is none: after
/// the first sign comes no space, before the last one neither, and no figure
/// after it (Pandoc's rule). Err(true): nothing further on closes one.
pub(super) fn math(input: &[u8], from: usize) -> Result<Formula, bool> {
    let display = input.get(from + 1) == Some(&b'$');
    let start = from + 1 + usize::from(display);
    let first = *input.get(start).ok_or(true)?;
    if !display && first.is_ascii_whitespace() {
        return Err(false);
    }
    let mut i = start;
    while let Some(&c) = input.get(i) {
        match c {
            // `\text{if $x$}`: what is in there closes nothing
            b'\\' if matches!(input.get(i + 1), Some(b't' | b'm')) => i = words_end(input, i).unwrap_or(i + 2),
            b'\\' => i += 2,
            // (an empty line ends the paragraph)
            b'\n' if input.get(i + 1) == Some(&b'\n') => break,
            b'$' if display && input.get(i + 1) == Some(&b'$') => {
                let empty = input[start..i].iter().all(u8::is_ascii_whitespace);
                return if empty { Err(false) } else { Ok(Formula { tex: start..i, end: i + 2, display }) };
            }
            b'$' if !display && !input[i - 1].is_ascii_whitespace() && !input.get(i + 1).is_some_and(u8::is_ascii_digit) => {
                return if i == start { Err(false) } else { Ok(Formula { tex: start..i, end: i + 1, display }) };
            }
            _ => i += 1,
        }
    }
    Err(true)
}

/// the end of a `\text{…}` that starts at `from`
fn words_end(input: &[u8], from: usize) -> Option<usize> {
    let rest = &input[from + 1..];
    let word = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
    if !matches!(&rest[..word], b"text" | b"textrm" | b"textbf" | b"textit" | b"mbox") || rest.get(word) != Some(&b'{') {
        return None;
    }
    let (mut depth, mut i) = (0, from + 1 + word);
    // (words are short: what is not closed is not looked for up to the end)
    let last = input.len().min(i + 1000);
    while i < last {
        match input[i] {
            b'\\' => i += 1,
            b'{' => depth += 1,
            b'}' if depth == 1 => return Some(i + 1),
            b'}' => depth -= 1,
            b'\n' if input.get(i + 1) == Some(&b'\n') => return None,
            _ => {}
        }
        i += 1;
    }
    None
}

/// the end of the code that `n` backticks before `from` have opened, if it
/// closes on the same or one of the next lines of the paragraph
pub(super) fn code_end(text: &str, from: usize, n: usize) -> Option<usize> {
    let input = text.as_bytes();
    let mut i = from;
    while i < input.len() {
        i += memchr::memchr2(b'`', b'\n', &input[i..])?;
        if input[i] == b'\n' {
            i += 1;
            if input.get(i) == Some(&b'\n') || block_at(text, i) {
                return None;
            }
            continue;
        }
        let m = input[i..].iter().take_while(|c| **c == b'`').count();
        if m == n {
            return Some(i + n);
        }
        i += m;
    }
    None
}

fn run(text: &str, start: usize, n: usize, open: &mut Vec<Run>, found: &mut Pairs) {
    let (opens, closes) = flanks(text, start, start + n);
    let (mut at, mut left) = (start, n);
    let mark = text.as_bytes()[start];
    while closes && left > 0 {
        // a run that may do both does not close one it makes a multiple of
        // three with: in `*a**b**c*` the `**` belong together
        let fits = |r: &Run| r.mark == mark && !((r.closes || opens) && (r.all + n) % 3 == 0 && !(r.all % 3 == 0 && n % 3 == 0));
        let Some(back) = open.iter().rev().take(LOOK_BACK).position(fits) else { break };
        let k = open.len() - 1 - back;
        open.truncate(k + 1);
        let r = &mut open[k];
        let m = if r.len >= 2 && left >= 2 { 2 } else { 1 };
        r.len -= m;
        found.insert(r.start + r.len, (m, at));
        at += m;
        left -= m;
        if r.len == 0 {
            open.pop();
        }
    }
    if opens && left > 0 {
        open.push(Run { mark, start: at, len: left, all: n, closes });
    }
}

#[cfg(test)]
mod tests {
    use crate::parser::Parser;
    use crate::render::markdown;
    use crate::Render;

    /// the tree in short, and the number of warnings
    fn read(s: &str) -> (String, usize) {
        let (_, d) = Parser::parse_with_diagnostics(s);
        let config = crate::config::Config::default();
        let mut r: Box<dyn Render + '_> = Box::new(crate::render::html::new(&config));
        let page = crate::transform(&mut r, &mut crate::process::code_block::CodeBlockProcessor {}, &config, s);
        let page = page.split("<article>").nth(1).unwrap().split("</article>").next().unwrap().trim();
        (page.trim_start_matches("<p>").trim_end_matches("</p>").trim().to_string(), d.len())
    }

    #[test]
    fn as_on_github() {
        for (src, html) in [
            ("*a*", "<em>a</em>"),
            ("**a**", "<strong>a</strong>"),
            ("**a *b* c**", "<strong>a <em>b</em> c</strong>"),
            ("*a **b** c*", "<em>a <strong>b</strong> c</em>"),
            ("*a **b***", "<em>a <strong>b</strong></em>"),
            ("**a *b***", "<strong>a <em>b</em></strong>"),
            ("un*frei*willig", "un<em>frei</em>willig"),
            ("*a**b**c*", "<em>a<strong>b</strong>c</em>"),
            ("5 * 3 * 2", "5 * 3 * 2"),
            ("_a_ __b__", "<em>a</em> <strong>b</strong>"),
            ("_a __b__ c_", "<em>a <strong>b</strong> c</em>"),
            ("_*a* b_", "<em><em>a</em> b</em>"),
            ("_foo_bar_baz_", "<em>foo_bar_baz</em>"),
            ("snake_case_name", "snake_case_name"),
            ("a_ b _ c", "a_ b _ c"),
            ("5 * 3*", "5 * 3*"),
            ("*a `*` b*", "<em>a <code>*</code> b</em>"),
            ("*a \\* b*", "<em>a * b</em>"),
        ] {
            assert_eq!(read(src), (html.to_string(), 0), "{src:?}");
        }
    }

    #[test]
    fn a_mark_without_its_other_ends_with_its_block() {
        for (src, html) in [
            // a list's items, a heading
            ("- a `b\n- `c` d", "<ul><li>a `b</li><li><code>c</code> d</li></ul>"),
            ("- [a\n- b](c)", "<ul><li>[a</li><li>b](c)</li></ul>"),
            ("3. a `b\n4. `c` d", "<ol start=\"3\"><li>a `b</li><li><code>c</code> d</li></ol>"),
            // in a line of text a number is text
            ("a `b\n4. c` d", "a <code>b\n4. c</code> d"),
            // code whose lower fence is longer
            ("```\na ` b\n`````\n**c**", "<pre><code>a ` b\n</code></pre>\n<p><strong>c</strong>"),
            ("- ```\n  a\n  ````\n- **c**", "<ul><li><pre><code>a\n</code></pre></li><li><strong>c</strong></li></ul>"),
        ] {
            assert_eq!(read(src).0, html, "{src:?}");
        }
    }

    #[test]
    fn unclosed() {
        for src in ["*a", "**a", "_a", "*a\n\nb*", "*a\n- b*"] {
            let (html, n) = read(src);
            assert!(html.contains(['*', '_']) && !html.contains("<em>") && n >= 1, "{src:?}: {html}, {n}");
        }
        // the first star of two is one too many
        assert_eq!(read("**a*").0, "*<em>a</em>");
        // it does not reach out of a note or a link
        assert!(!read("x^(a *b) c*").0.contains("<em>"));
        assert!(!read("[a *b](u) c*").0.contains("<em>"));
    }

    #[test]
    fn fmt_keeps_the_meaning() {
        for (src, out) in [
            ("*a*", "_a_"),
            ("**a**", "**a**"),
            ("***a***", "_**a**_"),
            ("un*frei*willig", "un*frei*willig"),
            ("_*a*_", "*_a_*"),
        ] {
            let once = markdown::Renderer::new().render(Parser::parse(src));
            assert_eq!(once.trim_end(), out, "{src:?}");
        }
    }
}
