//! French typography: a narrow space before `;`, `!` and `?`, a wide one
//! before `:` and inside « », none of which breaks a line, whether they are
//! typed or not; no line ends between a number or a title and what it
//! belongs to; quotations within others get “ ”.

use crate::config::Config;
use crate::lang::Lang;
use crate::syntax::{lit, Tree};
use crate::Process;

const WIDE: char = '\u{a0}';
const NARROW: char = '\u{202f}';

#[derive(Debug)]
pub struct French {
    /// the spaces
    text: bool,
    /// the quotation marks, which the style sheet can change: a language with
    /// « », whose quotations within others get “ ” (Spanish and Italian, too)
    quotes: Option<Lang>,
    /// the last character so far in the paragraph
    last: char,
    /// how many quotations are open
    depth: usize,
}

pub fn new(config: &Config) -> Box<dyn Process> {
    Box::new(French { text: Lang::of(&config.lang) == Some(Lang::Fr), quotes: Some(config.quotes).filter(|l| matches!(l, Lang::Fr | Lang::Es | Lang::It)), last: ' ', depth: 0 })
}

impl Process for French {
    fn process(&mut self, t: Tree) -> Tree {
        if !self.text && self.quotes.is_none() {
            return t;
        }
        (self.last, self.depth) = (' ', 0);
        self.walk(t)
    }
}

impl French {
    fn walk(&mut self, mut t: Tree) -> Tree {
        match t {
            Tree::Cat(..) => {
                // (what the parser took apart, "Oui " and "!", is one text)
                let mut parts: Vec<Tree> = Vec::new();
                for p in t.into_cat_parts() {
                    match (parts.last_mut(), p) {
                        (Some(Tree::Literal(a)), Tree::Literal(b)) => a.push_str(&b),
                        (_, p) => parts.push(p),
                    }
                }
                let mut parts = parts.into_iter();
                let first = parts.next().map_or(Tree::Empty(), |p| self.walk(p));
                parts.fold(first, |all, p| all.cat(self.walk(p)))
            }
            Tree::Literal(s) if self.text => {
                let s = spaced(&s, self.last);
                self.last = s.chars().next_back().unwrap_or(self.last);
                Tree::Literal(s)
            }
            Tree::EscapeLit(ref s) => {
                self.last = s.chars().next_back().unwrap_or(self.last);
                t
            }
            Tree::Quote(b) if self.quotes.is_some() => {
                let (open, close) = self.quotes.unwrap_or_default().inner_quotes();
                self.last = ' ';
                self.depth += 1;
                let b = self.walk(*b);
                self.depth -= 1;
                self.last = '»';
                if self.depth == 0 { Tree::Quote(Box::new(b)) } else { lit(open).cat(b).cat(lit(close)) }
            }
            Tree::HyperRef(b, to) => {
                // (an address stays as it is)
                let address = matches!(b.meant(), Tree::Literal(s) if s.contains("://") || s.contains('@'));
                let b = if address { b } else { Box::new(self.walk(*b)) };
                self.last = 'x';
                Tree::HyperRef(b, to)
            }
            Tree::Image(caption, path, size) => {
                self.last = ' ';
                let caption = Box::new(self.walk(*caption));
                self.last = ' ';
                Tree::Image(caption, path, size)
            }
            Tree::InlineCode(_) | Tree::Math(_) => {
                self.last = 'x';
                t
            }
            Tree::CodeBlock(..) | Tree::PassThrough(_) | Tree::MetaDataBlock(_) | Tree::ImageSizeSpec(..) | Tree::Color(_) | Tree::ChapterMark(_) => t,
            // a text of its own within another
            Tree::Footnote(_) | Tree::RightSidenote(_) | Tree::LeftSidenote(_) => {
                let outer = (std::mem::replace(&mut self.last, ' '), std::mem::take(&mut self.depth));
                self.inside(&mut t);
                (self.last, self.depth) = outer;
                t
            }
            Tree::Bold(_) | Tree::Italic(_) | Tree::BoldItalic(_) | Tree::SmallCaps(_) | Tree::Strike(_) | Tree::Source(..) | Tree::Titled(..)
            | Tree::Cite(..) | Tree::DocRef(..) | Tree::IndexMark(..) => {
                self.inside(&mut t);
                t
            }
            // a paragraph, a list, a table ...
            _ => {
                self.last = ' ';
                self.inside(&mut t);
                self.last = ' ';
                t
            }
        }
    }

    fn inside(&mut self, t: &mut Tree) {
        let apart = matches!(t, Tree::Table(_) | Tree::Toc(_) | Tree::Index(_) | Tree::Bibliography(_) | Tree::Figure(_));
        for c in t.children_mut() {
            if apart {
                self.last = ' ';
            }
            let text = std::mem::replace(c, Tree::Empty());
            *c = self.walk(text);
        }
    }
}

/// the text with French spaces; `last`: what is before it
fn spaced(s: &str, last: char) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 8);
    let mut prev = last;
    for (i, &ch) in c.iter().enumerate() {
        let next = c.get(i + 1).copied();
        let space = |c: char| matches!(c, ' ' | WIDE | NARROW);
        match ch {
            // the sign ends a word: not 10:30, a::b, or :-)
            ';' | ':' | '!' | '?' if next.is_none_or(|n| n.is_whitespace() || "!?»”\"')],.…*".contains(n)) => {
                let own = if ch == ':' { WIDE } else { NARROW };
                if prev == ' ' && out.ends_with(' ') && out.trim_end_matches(' ').chars().next_back().is_none_or(|c| !c.is_whitespace()) {
                    out.truncate(out.trim_end_matches(' ').len());
                    out.push(own);
                } else if prev.is_alphanumeric() || ")]»”’'\"%€$°…".contains(prev) {
                    out.push(own);
                }
                out.push(ch);
            }
            '»' => {
                if prev == ' ' && out.ends_with(' ') {
                    out.truncate(out.trim_end_matches(' ').len());
                    out.push(WIDE);
                } else if !space(prev) {
                    out.push(WIDE);
                }
                out.push(ch);
            }
            '«' => {
                out.push(ch);
                if !next.is_some_and(space) {
                    out.push(WIDE);
                }
            }
            ' ' if prev == '«' => out.push(WIDE),
            ' ' => out.push(between(&c, i)),
            ch => out.push(ch),
        }
        prev = ch;
    }
    out
}

/// the space at `i`: one that does not break in "M. Dupont", "n° 5",
/// "3 mai", "10 000"
fn between(c: &[char], i: usize) -> char {
    const TITLES: [&str; 9] = ["M.", "MM.", "Mme", "Mmes", "Mlle", "Dr", "Pr", "Me", "St"];
    const NUMBERED: [&str; 13] = ["n°", "nº", "p.", "pp.", "page", "pages", "chap.", "fig.", "tabl.", "vol.", "art.", "§", "t."];
    const MONTHS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
    const UNITS: [&str; 9] = ["h", "heures", "minutes", "euros", "francs", "millions", "milliards", "mètres", "kilomètres"];
    // (the longest word that matters has eleven letters)
    let from = c[..i].iter().rev().take(12).take_while(|c| !c.is_whitespace()).count();
    let to = c[i + 1..].iter().take(12).take_while(|c| !c.is_whitespace()).count();
    let (a, b): (String, String) = (c[i - from..i].iter().collect(), c[i + 1..i + 1 + to].iter().collect());
    let a = a.trim_start_matches(['(', '[', '«', WIDE]);
    let word = b.trim_end_matches(|c: char| !c.is_alphanumeric());
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let number = digits(a) || a.split_once(',').is_some_and(|(x, y)| digits(x) && digits(y));
    // "10 000", "1 250 000 €", but not "en 2019 300"
    if digits(a) && a.len() <= 3 && word.len() == 3 && digits(word) && !a.starts_with('0') || digits(a) && a.len() == 3 && word.len() == 3 && digits(word) && c[..i - from].ends_with(&[' ']) && c[..i - from - 1].last().is_some_and(char::is_ascii_digit) {
        return NARROW;
    }
    let ties = TITLES.contains(&a) && b.starts_with(char::is_uppercase)
        || NUMBERED.contains(&a) && b.starts_with(|c: char| c.is_ascii_digit())
        || (number || a == "1er") && MONTHS.contains(&word)
        || number && UNITS.contains(&word)
        || word == "siècle" && a.starts_with(['I', 'V', 'X']) && a.ends_with(['e', 'r']);
    if ties { WIDE } else { ' ' }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(s: &str) -> String {
        spaced(s, ' ').replace(WIDE, "~").replace(NARROW, "'")
    }

    #[test]
    fn signs_have_their_spaces() {
        for (text, want) in [
            ("Oui ! Non? Voilà : ceci; cela.", "Oui'! Non'? Voilà~: ceci'; cela."),
            ("Quoi ?! (Vraiment!)", "Quoi'?! (Vraiment'!)"),
            ("«Oui», dit-il. « Non ! »", "«~Oui~», dit-il. «~Non'!~»"),
            // no signs that end a word
            ("À 10:30, std::vec, http://a.b/c?d=1 et :-)", "À 10:30, std::vec, http://a.b/c?d=1 et :-)"),
            ("(!) et (?)", "(!) et (?)"),
            // typed as they should be
            ("Oui\u{202f}! Là\u{a0}: «\u{a0}ici\u{a0}»", "Oui'! Là~: «~ici~»"),
            ("deux  !", "deux'!"),
        ] {
            assert_eq!(show(text), want);
            // (twice is as once)
            assert_eq!(spaced(&spaced(text, ' '), ' '), spaced(text, ' '), "{text}");
        }
        assert_eq!(spaced("!", 'x'), "\u{202f}!");
        assert_eq!(spaced("!", '('), "!");
    }

    #[test]
    fn what_belongs_together_stays_on_a_line() {
        for (text, want) in [
            ("M. Dupont, le 3 mai 1968, p. 12", "M.~Dupont, le 3~mai 1968, p.~12"),
            ("le 1er janvier, au XIXe siècle.", "le 1er~janvier, au XIXe~siècle."),
            ("10 000 ou 1 250 000 habitants", "10'000 ou 1'250'000 habitants"),
            ("en 2019 300 personnes", "en 2019 300 personnes"),
            ("à 10 h ou 20 heures", "à 10~h ou 20~heures"),
        ] {
            assert_eq!(show(text), want);
        }
    }
}
