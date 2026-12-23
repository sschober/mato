//! Formulas as LaTeX writes them, `E = mc^2`: what is in them, and
//! MathML for web pages and e-books. How they are set is in
//! `typeset::math`.
//!
//! It is the part of LaTeX's mathematics that most texts need; a command
//! that is not known stands in the formula as it was written, with a
//! warning.
use std::fmt::Write as _;

/// what a sign is to its neighbours: this decides the space between them
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ord,
    Op,
    Bin,
    Rel,
    Open,
    Close,
    Punct,
    Inner,
}

/// the letters' form
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alphabet {
    /// italic letters, upright figures and capital Greek
    Normal,
    Upright,
    Bold,
    BoldItalic,
    Italic,
    Blackboard,
    Script,
    Fraktur,
    Sans,
    Mono,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Row(Vec<Node>),
    /// a character, as it is written; the alphabet says which form it has
    Sign(char, Kind, Alphabet),
    /// a sum, an integral: larger when displayed; whether its limits are
    /// above and below it then
    Big(char, bool),
    /// `\sin`, `\lim`: a word that is an operator, and whether it takes limits
    Name(String, bool),
    /// `\text{…}`
    Text(String),
    Scripts { base: Box<Node>, sub: Option<Box<Node>>, sup: Option<Box<Node>>, limits: Option<bool> },
    /// with a bar or without
    Fraction { over: Box<Node>, under: Box<Node>, bar: bool, display: Option<bool> },
    Root { index: Option<Box<Node>>, of: Box<Node> },
    /// between brackets that grow with what they hold; None for `.`
    Fenced { open: Option<char>, close: Option<char>, parts: Vec<Node>, middle: Vec<char> },
    /// a bracket of a given size (`\big(` 1 to 4)
    Bracket(char, Kind, u8),
    /// a sign above it (`\vec`), or below; wide ones grow with it
    Accent { sign: char, of: Box<Node>, wide: bool, below: bool },
    /// a line above or below
    Lined { of: Box<Node>, below: bool },
    Table { rows: Vec<Vec<Node>>, align: Vec<Align>, open: Option<char>, close: Option<char>, display: bool },
    /// in eighteenths of an em
    Space(i32),
    /// `\displaystyle` and the like: 0 displayed, 1 as in text, 2 and 3 smaller
    Styled(u8, Box<Node>),
    /// `\not` before a sign
    Not(Box<Node>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// a formula, and what is wrong with it
#[derive(Debug)]
pub struct Formula {
    pub node: Node,
    pub warnings: Vec<String>,
}

/// commands that stand for one sign
#[rustfmt::skip]
const SIGNS: &[(&str, char, Kind)] = {
    use Kind::{Bin, Close, Inner, Open, Ord, Punct, Rel};
    &[
    ("alpha", 'α', Ord), ("beta", 'β', Ord), ("gamma", 'γ', Ord), ("delta", 'δ', Ord), ("epsilon", 'ϵ', Ord), ("varepsilon", 'ε', Ord),
    ("zeta", 'ζ', Ord), ("eta", 'η', Ord), ("theta", 'θ', Ord), ("vartheta", 'ϑ', Ord), ("iota", 'ι', Ord), ("kappa", 'κ', Ord), ("varkappa", 'ϰ', Ord),
    ("lambda", 'λ', Ord), ("mu", 'μ', Ord), ("nu", 'ν', Ord), ("xi", 'ξ', Ord), ("omicron", 'ο', Ord), ("pi", 'π', Ord), ("varpi", 'ϖ', Ord),
    ("rho", 'ρ', Ord), ("varrho", 'ϱ', Ord), ("sigma", 'σ', Ord), ("varsigma", 'ς', Ord), ("tau", 'τ', Ord), ("upsilon", 'υ', Ord),
    ("phi", 'ϕ', Ord), ("varphi", 'φ', Ord), ("chi", 'χ', Ord), ("psi", 'ψ', Ord), ("omega", 'ω', Ord),
    ("Gamma", 'Γ', Ord), ("Delta", 'Δ', Ord), ("Theta", 'Θ', Ord), ("Lambda", 'Λ', Ord), ("Xi", 'Ξ', Ord), ("Pi", 'Π', Ord), ("Sigma", 'Σ', Ord),
    ("Upsilon", 'Υ', Ord), ("Phi", 'Φ', Ord), ("Psi", 'Ψ', Ord), ("Omega", 'Ω', Ord),
    ("infty", '∞', Ord), ("partial", '∂', Ord), ("nabla", '∇', Ord), ("hbar", 'ℏ', Ord), ("ell", 'ℓ', Ord), ("Re", 'ℜ', Ord), ("Im", 'ℑ', Ord),
    ("wp", '℘', Ord), ("aleph", 'ℵ', Ord), ("emptyset", '∅', Ord), ("varnothing", '∅', Ord), ("angle", '∠', Ord), ("triangle", '△', Ord), ("square", '□', Ord),
    ("forall", '∀', Ord), ("exists", '∃', Ord), ("nexists", '∄', Ord), ("neg", '¬', Ord), ("lnot", '¬', Ord), ("top", '⊤', Ord), ("bot", '⊥', Ord),
    ("prime", '′', Ord), ("degree", '°', Ord), ("dagger", '†', Bin), ("ddagger", '‡', Bin), ("imath", 'ı', Ord), ("jmath", 'ȷ', Ord),
    ("ldots", '…', Inner), ("dots", '…', Inner), ("dotsc", '…', Inner), ("cdots", '⋯', Inner), ("dotsb", '⋯', Inner), ("vdots", '⋮', Ord), ("ddots", '⋱', Inner),
    ("pm", '±', Bin), ("mp", '∓', Bin), ("times", '×', Bin), ("div", '÷', Bin), ("cdot", '⋅', Bin), ("ast", '∗', Bin), ("star", '⋆', Bin),
    ("circ", '∘', Bin), ("bullet", '∙', Bin), ("cap", '∩', Bin), ("cup", '∪', Bin), ("sqcap", '⊓', Bin), ("sqcup", '⊔', Bin), ("uplus", '⊎', Bin),
    ("vee", '∨', Bin), ("lor", '∨', Bin), ("wedge", '∧', Bin), ("land", '∧', Bin), ("setminus", '∖', Bin), ("wr", '≀', Bin),
    ("oplus", '⊕', Bin), ("ominus", '⊖', Bin), ("otimes", '⊗', Bin), ("oslash", '⊘', Bin), ("odot", '⊙', Bin), ("amalg", '⨿', Bin),
    ("leq", '≤', Rel), ("le", '≤', Rel), ("geq", '≥', Rel), ("ge", '≥', Rel), ("leqslant", '⩽', Rel), ("geqslant", '⩾', Rel), ("neq", '≠', Rel), ("ne", '≠', Rel),
    ("ll", '≪', Rel), ("gg", '≫', Rel), ("equiv", '≡', Rel), ("sim", '∼', Rel), ("simeq", '≃', Rel), ("approx", '≈', Rel), ("cong", '≅', Rel),
    ("propto", '∝', Rel), ("asymp", '≍', Rel), ("doteq", '≐', Rel), ("prec", '≺', Rel), ("succ", '≻', Rel), ("preceq", '⪯', Rel), ("succeq", '⪰', Rel),
    ("subset", '⊂', Rel), ("supset", '⊃', Rel), ("subseteq", '⊆', Rel), ("supseteq", '⊇', Rel), ("subsetneq", '⊊', Rel), ("supsetneq", '⊋', Rel),
    ("sqsubseteq", '⊑', Rel), ("sqsupseteq", '⊒', Rel), ("in", '∈', Rel), ("notin", '∉', Rel), ("ni", '∋', Rel), ("perp", '⟂', Rel), ("parallel", '∥', Rel),
    ("mid", '∣', Rel), ("nmid", '∤', Rel), ("vdash", '⊢', Rel), ("dashv", '⊣', Rel), ("models", '⊨', Rel), ("vDash", '⊨', Rel), ("bowtie", '⋈', Rel), ("coloneqq", '≔', Rel),
    ("to", '→', Rel), ("rightarrow", '→', Rel), ("leftarrow", '←', Rel), ("gets", '←', Rel), ("leftrightarrow", '↔', Rel), ("uparrow", '↑', Rel), ("downarrow", '↓', Rel), ("updownarrow", '↕', Rel),
    ("Rightarrow", '⇒', Rel), ("Leftarrow", '⇐', Rel), ("Leftrightarrow", '⇔', Rel), ("Uparrow", '⇑', Rel), ("Downarrow", '⇓', Rel),
    ("implies", '⟹', Rel), ("impliedby", '⟸', Rel), ("iff", '⟺', Rel), ("longrightarrow", '⟶', Rel), ("longleftarrow", '⟵', Rel), ("longleftrightarrow", '⟷', Rel),
    ("Longrightarrow", '⟹', Rel), ("Longleftarrow", '⟸', Rel), ("Longleftrightarrow", '⟺', Rel),
    ("mapsto", '↦', Rel), ("longmapsto", '⟼', Rel), ("hookrightarrow", '↪', Rel), ("hookleftarrow", '↩', Rel), ("rightleftharpoons", '⇌', Rel), ("leadsto", '⇝', Rel),
    ("rightharpoonup", '⇀', Rel), ("leftharpoonup", '↼', Rel), ("nearrow", '↗', Rel), ("searrow", '↘', Rel), ("swarrow", '↙', Rel), ("nwarrow", '↖', Rel),
    ("therefore", '∴', Rel), ("because", '∵', Rel), ("colon", ':', Punct),
    ("langle", '⟨', Open), ("rangle", '⟩', Close), ("lfloor", '⌊', Open), ("rfloor", '⌋', Close), ("lceil", '⌈', Open), ("rceil", '⌉', Close),
    ("lbrace", '{', Open), ("rbrace", '}', Close), ("lbrack", '[', Open), ("rbrack", ']', Close), ("lvert", '|', Open), ("rvert", '|', Close),
    ("lVert", '‖', Open), ("rVert", '‖', Close), ("vert", '|', Ord), ("Vert", '‖', Ord), ("|", '‖', Ord), ("backslash", '\\', Ord),
    ("{", '{', Open), ("}", '}', Close), ("%", '%', Ord), ("$", '$', Ord), ("#", '#', Ord), ("&", '&', Ord), ("_", '_', Ord),
    ]
};

/// signs that grow, and whether their limits are above and below
const BIG: &[(&str, char, bool)] = &[
    ("sum", '∑', true), ("prod", '∏', true), ("coprod", '∐', true), ("bigcup", '⋃', true), ("bigcap", '⋂', true), ("bigvee", '⋁', true), ("bigwedge", '⋀', true),
    ("bigoplus", '⨁', true), ("bigotimes", '⨂', true), ("bigodot", '⨀', true), ("biguplus", '⨄', true), ("bigsqcup", '⨆', true),
    ("int", '∫', false), ("iint", '∬', false), ("iiint", '∭', false), ("oint", '∮', false),
];

const NAMES: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "coth", "exp", "log", "ln", "lg", "deg", "dim", "hom", "ker", "arg",
];
const LIMIT_NAMES: &[&str] = &["lim", "max", "min", "sup", "inf", "det", "gcd", "Pr", "limsup", "liminf", "argmax", "argmin"];

/// accents: the sign, whether it grows, whether it is below
const ACCENTS: &[(&str, char, bool, bool)] = &[
    ("hat", '\u{302}', false, false), ("check", '\u{30c}', false, false), ("tilde", '\u{303}', false, false), ("acute", '\u{301}', false, false), ("grave", '\u{300}', false, false),
    ("dot", '\u{307}', false, false), ("ddot", '\u{308}', false, false), ("breve", '\u{306}', false, false), ("bar", '\u{304}', false, false), ("vec", '\u{20d7}', false, false), ("mathring", '\u{30a}', false, false),
    ("widehat", '\u{302}', true, false), ("widetilde", '\u{303}', true, false), ("overrightarrow", '\u{20d7}', true, false), ("overleftarrow", '\u{20d6}', true, false),
    ("overbrace", '⏞', true, false), ("underbrace", '⏟', true, true),
];

const ALPHABETS: &[(&str, Alphabet)] = &[
    ("mathrm", Alphabet::Upright), ("mathbf", Alphabet::Bold), ("mathit", Alphabet::Italic), ("mathbb", Alphabet::Blackboard), ("mathcal", Alphabet::Script), ("mathscr", Alphabet::Script),
    ("mathfrak", Alphabet::Fraktur), ("mathsf", Alphabet::Sans), ("mathtt", Alphabet::Mono), ("boldsymbol", Alphabet::BoldItalic), ("bm", Alphabet::BoldItalic), ("mathnormal", Alphabet::Normal),
];

/// how deep a formula may be nested
const DEEPEST: usize = 60;

struct Parser {
    c: Vec<char>,
    at: usize,
    alphabet: Alphabet,
    depth: usize,
    warnings: Vec<String>,
}

/// where a row ends
#[derive(Clone, Copy, PartialEq)]
enum Until {
    End,
    Brace,
    /// `\right` or `\middle`
    Right,
    /// `&`, `\\` or `\end`
    Cell,
    /// an optional argument
    Square,
}

/// reads a formula; it always gives one
#[must_use]
pub fn parse(tex: &str) -> Formula {
    let mut p = Parser { c: tex.chars().collect(), at: 0, alphabet: Alphabet::Normal, depth: 0, warnings: Vec::new() };
    let mut rows = vec![p.row(Until::End)];
    // (what is left over after a brace too many)
    while p.at < p.c.len() {
        p.warn("a closing brace too many");
        p.at += 1;
        rows.push(p.row(Until::End));
    }
    let node = if rows.len() == 1 { rows.remove(0) } else { Node::Row(rows) };
    Formula { node, warnings: p.warnings }
}

impl Parser {
    fn warn(&mut self, w: &str) {
        if !self.warnings.iter().any(|x| x == w) {
            self.warnings.push(w.to_string());
        }
    }

    fn spaces(&mut self) {
        while self.c.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.spaces();
        self.c.get(self.at).copied()
    }

    /// the command at this place (`\` is there), without reading it
    fn command(&self) -> String {
        let rest = &self.c[self.at + 1..];
        let n = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
        rest[..n.max(1).min(rest.len())].iter().collect()
    }

    /// `\operatorname*`: with the star
    fn star(&mut self) -> bool {
        let star = self.c.get(self.at) == Some(&'*');
        self.at += usize::from(star);
        star
    }

    fn row(&mut self, until: Until) -> Node {
        let mut out: Vec<Node> = Vec::new();
        let outer = self.alphabet;
        while let Some(c) = self.peek() {
            let ends = match c {
                '}' => true,
                ']' => until == Until::Square,
                '&' => until == Until::Cell,
                '\\' => match (self.command().as_str(), until) {
                    ("right" | "middle", Until::Right) => true,
                    ("\\" | "end" | "cr", Until::Cell) => true,
                    ("displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle", _) => {
                        let name = self.command();
                        self.at += name.len() + 1;
                        let level = match name.as_str() { "displaystyle" => 0, "textstyle" => 1, "scriptstyle" => 2, _ => 3 };
                        let rest = self.nested(|p| p.row(until));
                        out.push(Node::Styled(level, Box::new(rest)));
                        break;
                    }
                    _ => false,
                },
                _ => false,
            };
            if ends {
                break;
            }
            match c {
                '^' | '_' => self.script(&mut out),
                '\'' => {
                    let n = self.c[self.at..].iter().take_while(|c| **c == '\'').count();
                    self.at += n;
                    let primes = Node::Row(vec![Node::Sign('′', Kind::Ord, Alphabet::Normal); n]);
                    self.attach(&mut out, primes, true);
                }
                _ => {
                    if let Some(n) = self.item() {
                        out.push(n);
                    }
                }
            }
        }
        self.alphabet = outer;
        if out.len() == 1 { out.remove(0) } else { Node::Row(out) }
    }

    fn nested(&mut self, f: impl FnOnce(&mut Parser) -> Node) -> Node {
        if self.depth >= DEEPEST {
            self.warn("nested too deeply");
            self.at = self.c.len();
            return Node::Row(Vec::new());
        }
        self.depth += 1;
        let n = f(self);
        self.depth -= 1;
        n
    }

    /// `^x` or `_x`
    fn script(&mut self, out: &mut Vec<Node>) {
        let above = self.c[self.at] == '^';
        self.at += 1;
        let n = self.argument();
        self.attach(out, n, above);
    }

    fn attach(&mut self, out: &mut Vec<Node>, script: Node, above: bool) {
        let before = out.pop().unwrap_or(Node::Row(Vec::new()));
        let (base, mut sub, mut sup, limits) = match before {
            Node::Scripts { base, sub, sup, limits } if if above { sup.as_ref().is_none_or(|s| is_primes(s)) } else { sub.is_none() } => (base, sub, sup, limits),
            other => (Box::new(other), None, None, None),
        };
        let place = if above { &mut sup } else { &mut sub };
        *place = Some(Box::new(match place.take() {
            // f'^2
            Some(primes) => Node::Row(vec![*primes, script]),
            None => script,
        }));
        out.push(Node::Scripts { base, sub, sup, limits });
    }

    /// what a command is given: a group, or the next sign
    fn argument(&mut self) -> Node {
        self.nested(|p| match p.peek() {
            Some('{') => p.group(),
            Some('^' | '_' | '}' | '&') | None => {
                p.warn("something is missing after a command, `^` or `_`");
                Node::Row(Vec::new())
            }
            _ => p.item().unwrap_or(Node::Row(Vec::new())),
        })
    }

    /// `{…}`
    fn group(&mut self) -> Node {
        self.at += 1;
        let n = self.nested(|p| p.row(Until::Brace));
        if self.c.get(self.at) == Some(&'}') {
            self.at += 1;
        } else {
            self.warn("a `{` is not closed");
        }
        n
    }

    /// the text in `{…}` as it is
    fn words(&mut self) -> String {
        if self.peek() != Some('{') {
            return self.c.get(self.at).map(|c| { self.at += 1; c.to_string() }).unwrap_or_default();
        }
        let from = self.at + 1;
        let mut depth = 0;
        while let Some(c) = self.c.get(self.at) {
            match c {
                '\\' => self.at += 1,
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            self.at += 1;
            if depth == 0 {
                return self.c[from..self.at - 1].iter().collect::<String>().replace("\\", "");
            }
        }
        self.warn("a `{` is not closed");
        self.at = self.c.len();
        self.c[from.min(self.at)..].iter().collect()
    }

    /// a bracket after `\left` and the like; None for `.`
    fn bracket(&mut self) -> Option<char> {
        let c = self.peek()?;
        if c == '\\' {
            let name = self.command();
            self.at += name.chars().count() + 1;
            let found = SIGNS.iter().find(|(n, ..)| *n == name).map(|(_, c, _)| *c).filter(|c| is_bracket(*c));
            if found.is_none() {
                self.warn(&format!("`\\{name}` is no bracket"));
            }
            return found;
        }
        self.at += 1;
        match c {
            '.' => None,
            '<' => Some('⟨'),
            '>' => Some('⟩'),
            c if is_bracket(c) => Some(c),
            c => {
                self.warn(&format!("`{c}` is no bracket"));
                None
            }
        }
    }

    fn item(&mut self) -> Option<Node> {
        let c = self.peek()?;
        if c == '{' {
            return Some(match self.group() {
                // (a group is an ordinary sign to its neighbours)
                n @ (Node::Row(_) | Node::Scripts { .. }) => n,
                Node::Sign(c, _, a) => Node::Sign(c, Kind::Ord, a),
                n => n,
            });
        }
        if c == '\\' && self.at + 1 < self.c.len() {
            return self.named();
        }
        self.at += 1;
        let a = self.alphabet;
        let sign = |c, k| Some(Node::Sign(c, k, a));
        match c {
            '&' => {
                self.warn("`&` outside of a table");
                None
            }
            '~' => Some(Node::Space(6)),
            '%' => sign('%', Kind::Ord),
            '-' => sign('−', Kind::Bin),
            '*' => sign('∗', Kind::Bin),
            '+' => sign('+', Kind::Bin),
            '/' => sign('/', Kind::Ord),
            '=' | '<' | '>' | ':' => sign(c, Kind::Rel),
            '(' | '[' => sign(c, Kind::Open),
            ')' | ']' | '!' | '?' => sign(c, Kind::Close),
            ',' | ';' => {
                // 1,000 and 3,14 are numbers
                let digit = |i: Option<usize>| i.and_then(|i| self.c.get(i)).is_some_and(char::is_ascii_digit);
                let number = c == ',' && digit(self.at.checked_sub(2)) && digit(Some(self.at));
                sign(c, if number { Kind::Ord } else { Kind::Punct })
            }
            '|' | '‖' => sign(c, Kind::Ord),
            c => {
                // typed as it is: ≤, α
                let kind = SIGNS.iter().find(|(_, s, _)| *s == c).map_or(Kind::Ord, |(.., k)| *k);
                match BIG.iter().find(|(_, s, _)| *s == c) {
                    Some((_, c, limits)) => Some(Node::Big(*c, *limits)),
                    None => sign(c, kind),
                }
            }
        }
    }

    fn named(&mut self) -> Option<Node> {
        let name = self.command();
        self.at += name.chars().count() + 1;
        let n = name.as_str();
        if let Some((_, c, k)) = SIGNS.iter().find(|(s, ..)| *s == n) {
            return Some(Node::Sign(*c, *k, self.alphabet));
        }
        if let Some((_, c, limits)) = BIG.iter().find(|(s, ..)| *s == n) {
            return Some(Node::Big(*c, *limits));
        }
        if NAMES.contains(&n) || LIMIT_NAMES.contains(&n) {
            let word = match n { "limsup" => "lim sup", "liminf" => "lim inf", "argmax" => "arg max", "argmin" => "arg min", n => n };
            return Some(Node::Name(word.into(), LIMIT_NAMES.contains(&n)));
        }
        if let Some((_, sign, wide, below)) = ACCENTS.iter().find(|(s, ..)| *s == n) {
            let of = Box::new(self.argument());
            return Some(Node::Accent { sign: *sign, of, wide: *wide, below: *below });
        }
        if let Some((_, a)) = ALPHABETS.iter().find(|(s, _)| *s == n) {
            let outer = std::mem::replace(&mut self.alphabet, *a);
            let of = self.argument();
            self.alphabet = outer;
            return Some(of);
        }
        Some(match n {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let over = Box::new(self.argument());
                let under = Box::new(self.argument());
                Node::Fraction { over, under, bar: true, display: match n { "dfrac" | "cfrac" => Some(true), "tfrac" => Some(false), _ => None } }
            }
            "binom" => {
                let over = Box::new(self.argument());
                let under = Box::new(self.argument());
                Node::Fenced { open: Some('('), close: Some(')'), parts: vec![Node::Fraction { over, under, bar: false, display: None }], middle: Vec::new() }
            }
            "sqrt" => {
                let index = (self.peek() == Some('[')).then(|| {
                    self.at += 1;
                    let i = self.nested(|p| p.row(Until::Square));
                    if self.c.get(self.at) == Some(&']') { self.at += 1 } else { self.warn("a `[` is not closed") }
                    Box::new(i)
                });
                Node::Root { index, of: Box::new(self.argument()) }
            }
            "left" => {
                let open = self.bracket();
                let (mut parts, mut middle) = (Vec::new(), Vec::new());
                loop {
                    parts.push(self.nested(|p| p.row(Until::Right)));
                    if self.c.get(self.at) != Some(&'\\') {
                        self.warn("a `\\left` has no `\\right`");
                        return Some(Node::Fenced { open, close: None, parts, middle });
                    }
                    let end = self.command();
                    self.at += end.len() + 1;
                    let b = self.bracket();
                    if end == "right" {
                        return Some(Node::Fenced { open, close: b, parts, middle });
                    }
                    middle.push(b.unwrap_or('|'));
                }
            }
            "right" | "middle" => {
                self.warn(&format!("a `\\{n}` has no `\\left`"));
                return self.bracket().map(|b| Node::Sign(b, Kind::Close, Alphabet::Normal));
            }
            "text" | "textrm" | "mbox" | "textit" | "textbf" => Node::Text(self.words()),
            "operatorname" => {
                let limits = self.star();
                Node::Name(self.words(), limits)
            }
            "overline" => Node::Lined { of: Box::new(self.argument()), below: false },
            "underline" => Node::Lined { of: Box::new(self.argument()), below: true },
            "overset" | "stackrel" | "underset" => {
                let script = Some(Box::new(self.argument()));
                let base = Box::new(self.argument());
                if n == "underset" {
                    Node::Scripts { base, sub: script, sup: None, limits: Some(true) }
                } else {
                    Node::Scripts { base, sub: None, sup: script, limits: Some(true) }
                }
            }
            "not" => Node::Not(Box::new(self.argument())),
            "mod" | "pmod" | "bmod" => match n {
                "bmod" => Node::Row(vec![Node::Space(4), Node::Text("mod".into()), Node::Space(4)]),
                _ => {
                    let of = self.argument();
                    let mut row = vec![Node::Space(8), Node::Text("mod".into()), Node::Space(6), of];
                    if n == "pmod" {
                        row.insert(1, Node::Sign('(', Kind::Open, Alphabet::Normal));
                        row.push(Node::Sign(')', Kind::Close, Alphabet::Normal));
                    }
                    Node::Row(row)
                }
            },
            "," | "thinspace" => Node::Space(3),
            ":" | ">" | "medspace" => Node::Space(4),
            ";" | "thickspace" => Node::Space(5),
            "!" => Node::Space(-3),
            " " | "\n" | "enspace" => Node::Space(if n == "enspace" { 9 } else { 6 }),
            "quad" => Node::Space(18),
            "qquad" => Node::Space(36),
            "limits" | "nolimits" => {
                // (what comes before is in the row: `attach` finds it)
                return Some(Node::Styled(if n == "limits" { 10 } else { 11 }, Box::new(Node::Row(Vec::new()))));
            }
            "begin" => return Some(self.table()),
            "end" => {
                let name = self.words();
                self.warn(&format!("`\\end{{{name}}}` without its `\\begin`"));
                return None;
            }
            "\\" | "cr" => {
                self.warn("a line ends outside of a table: `\\begin{aligned}` … `\\end{aligned}` sets several");
                return None;
            }
            "nonumber" | "notag" | "displaylines" => return None,
            "label" | "tag" => {
                self.words();
                self.warn(&format!("`\\{n}` does nothing here: a formula has its name after it, `$$ … $$/name/`"));
                return None;
            }
            _ => {
                let sizes = [("big", 1), ("Big", 2), ("bigg", 3), ("Bigg", 4)];
                let (stem, kind) = [("l", Kind::Open), ("r", Kind::Close), ("m", Kind::Rel), ("", Kind::Ord)].into_iter().find_map(|(end, k)| n.strip_suffix(end).filter(|s| sizes.iter().any(|(n, _)| n == s)).map(|s| (s, k))).unwrap_or(("", Kind::Ord));
                if let Some((_, size)) = sizes.iter().find(|(n, _)| *n == stem) {
                    return self.bracket().map(|b| Node::Bracket(b, kind, *size));
                }
                self.warn(&format!("`\\{name}` is not known"));
                Node::Text(format!("\\{name}"))
            }
        })
    }

    /// `\begin{…}`: rows of cells
    fn table(&mut self) -> Node {
        let name = self.words();
        let base = name.trim_end_matches('*');
        let (open, close) = match base {
            "pmatrix" => (Some('('), Some(')')),
            "bmatrix" => (Some('['), Some(']')),
            "Bmatrix" => (Some('{'), Some('}')),
            "vmatrix" => (Some('|'), Some('|')),
            "Vmatrix" => (Some('‖'), Some('‖')),
            "cases" => (Some('{'), None),
            _ => (None, None),
        };
        let mut align = Vec::new();
        match base {
            "array" => align = self.words().chars().filter_map(|c| match c { 'l' => Some(Align::Left), 'c' => Some(Align::Center), 'r' => Some(Align::Right), _ => None }).collect(),
            "cases" => align = vec![Align::Left; 2],
            "aligned" | "align" | "split" | "eqnarray" | "alignat" => align = [Align::Right, Align::Left].repeat(8),
            "matrix" | "pmatrix" | "bmatrix" | "Bmatrix" | "vmatrix" | "Vmatrix" | "smallmatrix" | "gathered" | "gather" | "equation" => {}
            _ => self.warn(&format!("`\\begin{{{name}}}` is not known: set as a table")),
        }
        let display = matches!(base, "aligned" | "align" | "split" | "gathered" | "gather" | "equation" | "eqnarray" | "alignat");
        let mut rows = vec![Vec::new()];
        loop {
            let cell = self.nested(|p| p.row(Until::Cell));
            rows.last_mut().expect("there is a first row").push(cell);
            match self.peek() {
                Some('&') => self.at += 1,
                Some('\\') => {
                    let c = self.command();
                    self.at += c.chars().count() + 1;
                    if c == "end" {
                        let end = self.words();
                        if end != name {
                            self.warn(&format!("`\\begin{{{name}}}` ends with `\\end{{{end}}}`"));
                        }
                        break;
                    }
                    // (the space after a row, `\\[4pt]`, is the reader's to imagine)
                    if self.c.get(self.at) == Some(&'[') {
                        while self.c.get(self.at).is_some_and(|c| *c != ']') {
                            self.at += 1;
                        }
                        self.at += 1;
                        self.at = self.at.min(self.c.len());
                    }
                    rows.push(Vec::new());
                }
                _ => {
                    self.warn(&format!("`\\begin{{{name}}}` has no `\\end{{{name}}}`"));
                    break;
                }
            }
        }
        // (a `\\` after the last row)
        if rows.len() > 1 && rows.last().is_some_and(|r| r.iter().all(|c| *c == Node::Row(Vec::new()))) {
            rows.pop();
        }
        Node::Table { rows, align, open, close, display }
    }
}

fn is_primes(n: &Node) -> bool {
    matches!(n, Node::Row(r) if !r.is_empty() && r.iter().all(|n| matches!(n, Node::Sign('′', ..))))
}

/// what `\left` takes
fn is_bracket(c: char) -> bool {
    matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '|' | '‖' | '/' | '\\' | '⟨' | '⟩' | '⌊' | '⌋' | '⌈' | '⌉' | '↑' | '↓' | '↕' | '⇑' | '⇓')
}

/// `\limits` after an operator belongs to it
#[must_use]
pub fn with_limits(mut nodes: Vec<Node>) -> Vec<Node> {
    let mut i = 1;
    while i < nodes.len() {
        let on = match &nodes[i] {
            // `\sum\limits_a^b`: the scripts are the marker's
            Node::Scripts { base, .. } => match **base { Node::Styled(l @ (10 | 11), _) => Some(l == 10), _ => None },
            Node::Styled(l @ (10 | 11), _) => Some(*l == 10),
            _ => None,
        };
        if let Some(on) = on {
            let marker = nodes.remove(i);
            if let Node::Scripts { sub, sup, .. } = marker {
                let base = Box::new(std::mem::replace(&mut nodes[i - 1], Node::Space(0)));
                nodes[i - 1] = Node::Scripts { base, sub, sup, limits: Some(on) };
            }
        } else {
            i += 1;
        }
    }
    nodes
}

/// a letter or figure in another form: 𝑥, 𝐱, ℝ
#[must_use]
pub fn form(c: char, a: Alphabet) -> char {
    use Alphabet::*;
    // where a letter has been in Unicode for longer
    let old = match (a, c) {
        (Normal | Italic, 'h') => 'ℎ',
        (Script, 'B') => 'ℬ', (Script, 'E') => 'ℰ', (Script, 'F') => 'ℱ', (Script, 'H') => 'ℋ', (Script, 'I') => 'ℐ', (Script, 'L') => 'ℒ', (Script, 'M') => 'ℳ', (Script, 'R') => 'ℛ',
        (Script, 'e') => 'ℯ', (Script, 'g') => 'ℊ', (Script, 'o') => 'ℴ',
        (Fraktur, 'C') => 'ℭ', (Fraktur, 'H') => 'ℌ', (Fraktur, 'I') => 'ℑ', (Fraktur, 'R') => 'ℜ', (Fraktur, 'Z') => 'ℨ',
        (Blackboard, 'C') => 'ℂ', (Blackboard, 'H') => 'ℍ', (Blackboard, 'N') => 'ℕ', (Blackboard, 'P') => 'ℙ', (Blackboard, 'Q') => 'ℚ', (Blackboard, 'R') => 'ℝ', (Blackboard, 'Z') => 'ℤ',
        _ => '\0',
    };
    if old != '\0' {
        return old;
    }
    let at = |base: u32, from: char| char::from_u32(base + c as u32 - from as u32).unwrap_or(c);
    match c {
        'A'..='Z' | 'a'..='z' => {
            let base = match a { Upright => return c, Normal | Italic => 0x1D434, Bold => 0x1D400, BoldItalic => 0x1D468, Script => 0x1D49C, Fraktur => 0x1D504, Blackboard => 0x1D538, Sans => 0x1D5A0, Mono => 0x1D670 };
            if c.is_ascii_uppercase() { at(base, 'A') } else { at(base + 26, 'a') }
        }
        '0'..='9' => match a { Bold | BoldItalic => at(0x1D7CE, '0'), Blackboard => at(0x1D7D8, '0'), Sans => at(0x1D7E2, '0'), Mono => at(0x1D7F6, '0'), _ => c },
        'Α'..='Ω' => match a { Bold => at(0x1D6A8, 'Α'), Italic => at(0x1D6E2, 'Α'), BoldItalic => at(0x1D71C, 'Α'), _ => c },
        'α'..='ω' => match a { Bold => at(0x1D6C2, 'α'), Upright => c, BoldItalic => at(0x1D736, 'α'), _ => at(0x1D6FC, 'α') },
        'ϵ' | 'ϑ' | 'ϰ' | 'ϕ' | 'ϱ' | 'ϖ' | '∂' => {
            let n = match c { '∂' => 0, 'ϵ' => 1, 'ϑ' => 2, 'ϰ' => 3, 'ϕ' => 4, 'ϱ' => 5, _ => 6 };
            let base = match a { Bold => 0x1D6DB, BoldItalic => 0x1D74F, Upright => return c, _ => 0x1D715 };
            char::from_u32(base + n).unwrap_or(c)
        }
        _ => c,
    }
}

// ---- MathML ----

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// the formula for a web page
#[must_use]
pub fn mathml(tex: &str, display: bool) -> String {
    let mut out = format!("<math{} alttext=\"{}\">", if display { " display=\"block\"" } else { "" }, escaped(&tex.split_whitespace().collect::<Vec<_>>().join(" ")));
    write(&parse(tex).node, &mut out);
    out + "</math>"
}

/// as one element
fn one(n: &Node, out: &mut String) {
    match n {
        Node::Row(_) => {
            out.push_str("<mrow>");
            write(n, out);
            out.push_str("</mrow>");
        }
        n => write(n, out),
    }
}

fn sign(c: char, attributes: &str, out: &mut String) {
    let _ = write!(out, "<mo{attributes}>{}</mo>", escaped(c.encode_utf8(&mut [0; 4])));
}

fn write(n: &Node, out: &mut String) {
    match n {
        Node::Row(all) => {
            let all = with_limits(all.clone());
            let mut i = 0;
            while i < all.len() {
                // a number is one element
                let digits = all[i..].iter().take_while(|n| matches!(n, Node::Sign('0'..='9' | '.' | ',', Kind::Ord, Alphabet::Normal | Alphabet::Upright))).count();
                if digits > 0 && matches!(all[i], Node::Sign('0'..='9', ..)) {
                    let text: String = all[i..i + digits].iter().filter_map(|n| if let Node::Sign(c, ..) = n { Some(*c) } else { None }).collect();
                    let _ = write!(out, "<mn>{text}</mn>");
                    i += digits;
                    continue;
                }
                write(&all[i], out);
                i += 1;
            }
        }
        Node::Sign(c, k, a) => {
            let letter = c.is_alphabetic() || matches!(c, '∂' | '∞' | '∅' | '∇' | '…' | '⋯' | '⋮' | '⋱' | '°');
            match k {
                _ if c.is_ascii_digit() => {
                    let _ = write!(out, "<mn>{}</mn>", form(*c, *a));
                }
                Kind::Ord | Kind::Inner if letter => {
                    // (a browser sets a single letter in italics by itself)
                    let upright = *a == Alphabet::Upright || *a == Alphabet::Normal && form(*c, *a) == *c;
                    let shown = if *a == Alphabet::Normal { *c } else { form(*c, *a) };
                    let _ = write!(out, "<mi{}>{shown}</mi>", if upright && c.is_alphabetic() { " mathvariant=\"normal\"" } else { "" });
                }
                Kind::Open | Kind::Close => sign(*c, " stretchy=\"false\"", out),
                Kind::Punct => sign(*c, " separator=\"true\"", out),
                Kind::Ord => sign(*c, " lspace=\"0\" rspace=\"0\" stretchy=\"false\"", out),
                _ => sign(*c, if is_bracket(*c) || "→←↔⇒⇐⇔".contains(*c) { " stretchy=\"false\"" } else { "" }, out),
            }
        }
        Node::Big(c, _) => sign(*c, "", out),
        Node::Name(s, _) => {
            // (with the space after it that a function has)
            let _ = write!(out, "<mi{}>{}</mi><mo>\u{2061}</mo>", if s.chars().count() == 1 { " mathvariant=\"normal\"" } else { "" }, escaped(s));
        }
        Node::Text(s) => {
            let _ = write!(out, "<mtext>{}</mtext>", escaped(&s.replace(' ', "\u{a0}")));
        }
        Node::Scripts { base, sub, sup, limits } => {
            let own = matches!(**base, Node::Big(_, true) | Node::Name(_, true)) || matches!(**base, Node::Accent { sign: '⏞' | '⏟', .. });
            let (tag, forced) = match (sub.is_some(), sup.is_some(), limits.unwrap_or(own)) {
                (true, true, false) => ("msubsup", false),
                (true, false, false) => ("msub", false),
                (_, _, false) => ("msup", false),
                (true, true, true) => ("munderover", true),
                (true, false, true) => ("munder", true),
                (_, _, true) => ("mover", true),
            };
            let _ = write!(out, "<{tag}>");
            match &**base {
                Node::Name(s, _) => {
                    let _ = write!(out, "<mo{}>{}</mo>", if forced && *limits != Some(true) { " movablelimits=\"true\"" } else { "" }, escaped(s));
                }
                Node::Big(c, _) if *limits == Some(true) => sign(*c, " movablelimits=\"false\"", out),
                b => one(b, out),
            }
            for s in [sub, sup].into_iter().flatten() {
                one(s, out);
            }
            let _ = write!(out, "</{tag}>");
        }
        Node::Fraction { over, under, bar, display } => {
            let style = match display { Some(d) => format!(" displaystyle=\"{d}\""), None => String::new() };
            let _ = write!(out, "<mfrac{}{style}>", if *bar { "" } else { " linethickness=\"0\"" });
            one(over, out);
            one(under, out);
            out.push_str("</mfrac>");
        }
        Node::Root { index: None, of } => {
            out.push_str("<msqrt>");
            write(of, out);
            out.push_str("</msqrt>");
        }
        Node::Root { index: Some(i), of } => {
            out.push_str("<mroot>");
            one(of, out);
            one(i, out);
            out.push_str("</mroot>");
        }
        Node::Fenced { open, close, parts, middle } => {
            out.push_str("<mrow>");
            if let Some(c) = open {
                sign(*c, " fence=\"true\" form=\"prefix\" stretchy=\"true\"", out);
            }
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    sign(middle[i - 1], " stretchy=\"true\"", out);
                }
                write(p, out);
            }
            if let Some(c) = close {
                sign(*c, " fence=\"true\" form=\"postfix\" stretchy=\"true\"", out);
            }
            out.push_str("</mrow>");
        }
        Node::Bracket(c, k, size) => {
            let em = ["1.2em", "1.8em", "2.4em", "3em"][usize::from(size.saturating_sub(1)).min(3)];
            let form = match k { Kind::Open => " form=\"prefix\"", Kind::Close => " form=\"postfix\"", _ => "" };
            sign(*c, &format!("{form} stretchy=\"true\" minsize=\"{em}\" maxsize=\"{em}\""), out);
        }
        Node::Accent { sign: s, of, wide, below } => {
            // (MathML takes the sign itself, not the one that combines)
            let shown = match s { _ if *wide => *s, '\u{302}' => '^', '\u{30c}' => 'ˇ', '\u{303}' => '~', '\u{301}' => '´', '\u{300}' => '`', '\u{307}' => '˙', '\u{308}' => '¨', '\u{306}' => '˘', '\u{304}' => '¯', '\u{20d7}' => '→', '\u{20d6}' => '←', '\u{30a}' => '˚', c => *c };
            let tag = if *below { "munder" } else { "mover" };
            let _ = write!(out, "<{tag} accent{}=\"true\">", if *below { "under" } else { "" });
            one(of, out);
            sign(shown, if *wide { " stretchy=\"true\"" } else { " stretchy=\"false\"" }, out);
            let _ = write!(out, "</{tag}>");
        }
        Node::Lined { of, below } => {
            let tag = if *below { "munder" } else { "mover" };
            let _ = write!(out, "<{tag}>");
            one(of, out);
            sign(if *below { '_' } else { '‾' }, " stretchy=\"true\"", out);
            let _ = write!(out, "</{tag}>");
        }
        Node::Table { rows, align, open, close, display } => {
            out.push_str("<mrow>");
            if let Some(c) = open {
                sign(*c, " fence=\"true\" form=\"prefix\" stretchy=\"true\"", out);
            }
            let _ = write!(out, "<mtable{}>", if *display { " displaystyle=\"true\"" } else { "" });
            for r in rows {
                out.push_str("<mtr>");
                for (i, c) in r.iter().enumerate() {
                    let side = match align.get(i) { Some(Align::Left) => " style=\"text-align:left\"", Some(Align::Right) => " style=\"text-align:right\"", _ => "" };
                    let _ = write!(out, "<mtd{side}>");
                    write(c, out);
                    out.push_str("</mtd>");
                }
                out.push_str("</mtr>");
            }
            out.push_str("</mtable>");
            if let Some(c) = close {
                sign(*c, " fence=\"true\" form=\"postfix\" stretchy=\"true\"", out);
            }
            out.push_str("</mrow>");
        }
        Node::Space(mu) => {
            let _ = write!(out, "<mspace width=\"{:.3}em\"/>", f64::from(*mu) / 18.0);
        }
        Node::Styled(10 | 11, _) => {}
        Node::Styled(level, of) => {
            let _ = write!(out, "<mstyle displaystyle=\"{}\" scriptlevel=\"{}\">", *level == 0, level.saturating_sub(1));
            write(of, out);
            out.push_str("</mstyle>");
        }
        Node::Not(of) => match &**of {
            Node::Sign(c, k, _) => {
                let text = negated(*c).map_or_else(|| format!("{c}\u{338}"), String::from);
                let _ = write!(out, "<mo{}>{}</mo>", if *k == Kind::Rel { "" } else { " stretchy=\"false\"" }, escaped(&text));
            }
            n => one(n, out),
        },
    }
}

/// a relation struck through that has a sign of its own
#[must_use]
pub fn negated(c: char) -> Option<char> {
    Some(match c {
        '=' => '≠', '∈' => '∉', '∋' => '∌', '≡' => '≢', '∼' => '≁', '≈' => '≉', '≅' => '≇', '<' => '≮', '>' => '≯', '≤' => '≰', '≥' => '≱',
        '⊂' => '⊄', '⊃' => '⊅', '⊆' => '⊈', '⊇' => '⊉', '∣' => '∤', '∥' => '∦', '∃' => '∄', '→' => '↛', '←' => '↚', '⇒' => '⇏', '⊢' => '⊬', '⊨' => '⊭',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ml(tex: &str) -> String {
        let m = mathml(tex, false);
        m.split_once('>').unwrap().1.strip_suffix("</math>").unwrap().to_string()
    }

    fn warnings(tex: &str) -> usize {
        parse(tex).warnings.len()
    }

    #[test]
    fn formulas_as_mathml() {
        assert_eq!(ml("E = mc^2"), "<mi>E</mi><mo>=</mo><mi>m</mi><msup><mi>c</mi><mn>2</mn></msup>");
        assert_eq!(ml(r"\frac{1}{2}"), "<mfrac><mn>1</mn><mn>2</mn></mfrac>");
        assert_eq!(ml(r"\sqrt[3]{x+1}"), "<mroot><mrow><mi>x</mi><mo>+</mo><mn>1</mn></mrow><mn>3</mn></mroot>");
        assert_eq!(ml(r"\sum_{i=1}^n i"), "<munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><mi>i</mi>");
        assert_eq!(ml(r"\int\limits_0^1"), "<munderover><mo movablelimits=\"false\">∫</mo><mn>0</mn><mn>1</mn></munderover>");
        assert_eq!(ml(r"\mathbb{R} \not= 3.14"), "<mi>ℝ</mi><mo>≠</mo><mn>3.14</mn>");
        assert_eq!(ml("f'^2_a"), "<msubsup><mi>f</mi><mi>a</mi><mrow><mo lspace=\"0\" rspace=\"0\" stretchy=\"false\">′</mo><mn>2</mn></mrow></msubsup>");
        assert_eq!(ml(r"\Gamma"), "<mi mathvariant=\"normal\">Γ</mi>");
    }

    #[test]
    fn mistakes_are_named_and_nothing_stops() {
        for good in [r"\left( \frac{a}{b} \middle| c \right]", r"\begin{pmatrix} a & b \\ c & d \\ \end{pmatrix}", r"a\,b\quad c \{ x \mid x > 0 \}", r"\text{if } x", "1,000 + f''(x)", r"\big( x \big)", r"\hat{x} \overline{ab} \binom nk"] {
            assert_eq!(parse(good).warnings, Vec::<String>::new(), "{good}");
        }
        for bad in ["{a", "a}b", r"\foo", r"\left( a", r"a \right)", "x^", r"\begin{matrix} a", r"\frac", r"\\", "&", r"\left", r"\", r"\begin", r"\end{x}", r"\text{a", r"\sqrt[3", r"\left q \right z", r"\big"] {
            let w = warnings(bad);
            assert!(w > 0 || matches!(bad, "\\" | "\\big"), "{bad}");
            let _ = mathml(bad, true);
        }
        // deep, and long
        for deep in ["{", "\\sqrt", "x^{", "\\left(", "\\begin{matrix}", "\\displaystyle "] {
            let _ = mathml(&deep.repeat(5000), false);
        }
    }

    #[test]
    fn wide_signs_grow() {
        assert_eq!(ml(r"\overline{AB}"), "<mover><mrow><mi>A</mi><mi>B</mi></mrow><mo stretchy=\"true\">‾</mo></mover>");
        assert_eq!(ml(r"\hat x"), "<mover accent=\"true\"><mi>x</mi><mo stretchy=\"false\">^</mo></mover>");
    }

    #[test]
    fn letters_have_forms() {
        assert_eq!([form('x', Alphabet::Normal), form('h', Alphabet::Normal), form('A', Alphabet::Bold), form('α', Alphabet::Normal), form('Γ', Alphabet::Normal), form('7', Alphabet::Bold)], ['𝑥', 'ℎ', '𝐀', '𝛼', 'Γ', '𝟕']);
    }
}
