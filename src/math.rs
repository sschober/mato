//! Formulas as LaTeX writes them, `E = mc^2`: what is in them, and
//! MathML for web pages and e-books. How they are set is in
//! `typeset::math`.
//!
//! It is what LaTeX itself and amsmath have, with commands of one's own
//! (`\newcommand`); a command that is not known stands in the formula as it
//! was written, with a warning.
mod chem;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;
use std::sync::LazyLock;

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
    Text(String, Look),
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
    Table(Box<Table>),
    /// in eighteenths of an em
    Space(i32),
    /// `\displaystyle` and the like: 0 displayed, 1 as in text, 2 and 3 smaller
    Styled(u8, Box<Node>),
    /// `\not` before a sign
    Not(Box<Node>),
    /// to its neighbours like a sign of this kind: `\mathrel{…}`
    As(Kind, Box<Node>),
    /// takes the room of `of`, or none, in its width and height; seen or not
    Phantom { of: Box<Node>, seen: bool, wide: bool, high: bool },
    /// in a frame
    Boxed(Box<Node>),
    /// struck out from the lower left to the upper right, and the other way
    Cancel { of: Box<Node>, up: bool, down: bool },
    /// an arrow as long as what stands above and below it
    Arrow { sign: char, above: Box<Node>, below: Option<Box<Node>> },
    Color(Rgb, Box<Node>),
}

type Rgb = (u16, u16, u16);

/// the font of words in a formula
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Plain,
    Italic,
    Bold,
    Code,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub rows: Vec<Vec<Node>>,
    pub align: Vec<Align>,
    pub open: Option<char>,
    pub close: Option<char>,
    pub shape: Shape,
    /// lines before a column, one or two
    pub bars: Vec<(usize, u8)>,
    /// lines above a row (or below the last), from a column to before another
    pub rules: Vec<(usize, usize, usize)>,
    /// more room below a row, in eighteenths of an em
    pub gaps: Vec<(usize, i32)>,
    /// rows that are words between the lines (`\intertext`)
    pub words: Vec<usize>,
}

/// how far apart things are in a table, and how large
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Matrix,
    /// `smallmatrix`, `\substack`
    Small,
    /// `dcases`: a matrix of displayed formulas
    Shown,
    /// `aligned`: pairs of columns
    Lines,
    /// `alignedat`: pairs without room between them
    Close,
    /// `eqnarray`: the sign between two columns
    Equations,
    /// `multline`: the first line on the left, the last on the right
    Stairs,
}

impl Shape {
    /// are its formulas set as those on lines of their own?
    #[must_use]
    pub fn display(self) -> bool {
        !matches!(self, Shape::Matrix | Shape::Small)
    }
}

/// a line of a formula with a name (`\label`) or a number of its own (`\tag`)
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Label {
    /// the row of the table that the formula is; None: the whole formula
    pub row: Option<usize>,
    pub name: String,
    /// "": to be counted
    pub number: String,
    /// `\tag*`: without brackets
    pub bare: bool,
}

impl Label {
    #[must_use]
    pub fn shown(&self) -> String {
        if self.bare { self.number.clone() } else { format!("({})", self.number) }
    }
}

/// a command the document defines
#[derive(Debug)]
struct Macro {
    arguments: usize,
    /// of the first one
    default: Option<Vec<char>>,
    body: Vec<char>,
}

/// the commands a document has defined so far, by name
#[derive(Debug, Default)]
pub struct Macros(HashMap<String, Rc<Macro>>);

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
    pub labels: Vec<Label>,
    /// it only defines commands
    pub unseen: bool,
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
    ("beth", 'ℶ', Ord), ("gimel", 'ℷ', Ord), ("daleth", 'ℸ', Ord), ("digamma", 'ϝ', Ord), ("eth", 'ð', Ord), ("mho", '℧', Ord), ("Finv", 'Ⅎ', Ord), ("Game", '⅁', Ord), ("hslash", 'ℏ', Ord), ("Bbbk", '𝕜', Ord),
    ("varGamma", '𝛤', Ord), ("varDelta", '𝛥', Ord), ("varTheta", '𝛩', Ord), ("varLambda", '𝛬', Ord), ("varXi", '𝛯', Ord), ("varPi", '𝛱', Ord), ("varSigma", '𝛴', Ord), ("varPhi", '𝛷', Ord), ("varPsi", '𝛹', Ord), ("varOmega", '𝛺', Ord),
    ("complement", '∁', Ord), ("checkmark", '✓', Ord), ("maltese", '✠', Ord), ("circledR", '®', Ord), ("circledS", 'Ⓢ', Ord), ("surd", '√', Ord), ("backprime", '‵', Ord),
    ("measuredangle", '∡', Ord), ("sphericalangle", '∢', Ord), ("blacksquare", '■', Ord), ("Box", '□', Ord), ("Diamond", '◇', Ord), ("lozenge", '◊', Ord), ("blacklozenge", '⧫', Ord), ("bigstar", '★', Ord),
    ("triangledown", '▽', Ord), ("blacktriangle", '▲', Ord), ("blacktriangledown", '▼', Ord), ("diagup", '╱', Ord), ("diagdown", '╲', Ord),
    ("clubsuit", '♣', Ord), ("diamondsuit", '♢', Ord), ("heartsuit", '♡', Ord), ("spadesuit", '♠', Ord), ("flat", '♭', Ord), ("natural", '♮', Ord), ("sharp", '♯', Ord), ("S", '§', Ord), ("P", '¶', Ord), ("pounds", '£', Ord), ("copyright", '©', Ord),
    ("dotsm", '⋯', Inner), ("dotsi", '⋯', Inner), ("dotso", '…', Inner), ("iddots", '⋰', Inner), ("adots", '⋰', Inner), ("ldotp", '.', Punct), ("cdotp", '·', Punct),
    ("diamond", '⋄', Bin), ("bigtriangleup", '△', Bin), ("bigtriangledown", '▽', Bin), ("triangleleft", '◃', Bin), ("triangleright", '▹', Bin), ("bigcirc", '◯', Bin),
    ("boxplus", '⊞', Bin), ("boxminus", '⊟', Bin), ("boxtimes", '⊠', Bin), ("boxdot", '⊡', Bin), ("ltimes", '⋉', Bin), ("rtimes", '⋊', Bin), ("leftthreetimes", '⋋', Bin), ("rightthreetimes", '⋌', Bin),
    ("dotplus", '∔', Bin), ("divideontimes", '⋇', Bin), ("intercal", '⊺', Bin), ("smallsetminus", '∖', Bin), ("Cap", '⋒', Bin), ("Cup", '⋓', Bin), ("barwedge", '⊼', Bin), ("doublebarwedge", '⩞', Bin), ("veebar", '⊻', Bin),
    ("curlyvee", '⋎', Bin), ("curlywedge", '⋏', Bin), ("circledast", '⊛', Bin), ("circledcirc", '⊚', Bin), ("circleddash", '⊝', Bin), ("centerdot", '⋅', Bin), ("lhd", '⊲', Bin), ("rhd", '⊳', Bin), ("unlhd", '⊴', Bin), ("unrhd", '⊵', Bin),
    ("leqq", '≦', Rel), ("geqq", '≧', Rel), ("lesssim", '≲', Rel), ("gtrsim", '≳', Rel), ("lessapprox", '⪅', Rel), ("gtrapprox", '⪆', Rel), ("lessgtr", '≶', Rel), ("gtrless", '≷', Rel), ("lesseqgtr", '⋚', Rel), ("gtreqless", '⋛', Rel),
    ("eqslantless", '⪕', Rel), ("eqslantgtr", '⪖', Rel), ("lll", '⋘', Rel), ("ggg", '⋙', Rel), ("lessdot", '⋖', Rel), ("gtrdot", '⋗', Rel), ("approxeq", '≊', Rel), ("thicksim", '∼', Rel), ("thickapprox", '≈', Rel), ("backsim", '∽', Rel), ("backsimeq", '⋍', Rel),
    ("precsim", '≾', Rel), ("succsim", '≿', Rel), ("precapprox", '⪷', Rel), ("succapprox", '⪸', Rel), ("preccurlyeq", '≼', Rel), ("succcurlyeq", '≽', Rel), ("curlyeqprec", '⋞', Rel), ("curlyeqsucc", '⋟', Rel),
    ("subseteqq", '⫅', Rel), ("supseteqq", '⫆', Rel), ("Subset", '⋐', Rel), ("Supset", '⋑', Rel), ("sqsubset", '⊏', Rel), ("sqsupset", '⊐', Rel), ("subsetneqq", '⫋', Rel), ("supsetneqq", '⫌', Rel), ("owns", '∋', Rel),
    ("triangleq", '≜', Rel), ("circeq", '≗', Rel), ("eqcirc", '≖', Rel), ("bumpeq", '≏', Rel), ("Bumpeq", '≎', Rel), ("doteqdot", '≑', Rel), ("Doteq", '≑', Rel), ("fallingdotseq", '≒', Rel), ("risingdotseq", '≓', Rel), ("questeq", '≟', Rel),
    ("trianglelefteq", '⊴', Rel), ("trianglerighteq", '⊵', Rel), ("vartriangleleft", '⊲', Rel), ("vartriangleright", '⊳', Rel), ("blacktriangleleft", '◀', Rel), ("blacktriangleright", '▶', Rel), ("vartriangle", '△', Rel),
    ("Vdash", '⊩', Rel), ("Vvdash", '⊪', Rel), ("shortmid", '∣', Rel), ("shortparallel", '∥', Rel), ("between", '≬', Rel), ("pitchfork", '⋔', Rel), ("varpropto", '∝', Rel), ("backepsilon", '϶', Rel), ("smile", '⌣', Rel), ("frown", '⌢', Rel), ("Join", '⋈', Rel),
    ("eqqcolon", '≕', Rel), ("coloneq", '≔', Rel), ("eqcolon", '≕', Rel), ("Coloneqq", '⩴', Rel), ("vcentcolon", ':', Rel), ("dblcolon", '∷', Rel),
    ("nless", '≮', Rel), ("ngtr", '≯', Rel), ("nleq", '≰', Rel), ("ngeq", '≱', Rel), ("lneq", '⪇', Rel), ("gneq", '⪈', Rel), ("lneqq", '≨', Rel), ("gneqq", '≩', Rel), ("lnsim", '⋦', Rel), ("gnsim", '⋧', Rel), ("lnapprox", '⪉', Rel), ("gnapprox", '⪊', Rel),
    ("nprec", '⊀', Rel), ("nsucc", '⊁', Rel), ("npreceq", '⋠', Rel), ("nsucceq", '⋡', Rel), ("precnsim", '⋨', Rel), ("succnsim", '⋩', Rel), ("precneqq", '⪵', Rel), ("succneqq", '⪶', Rel), ("nsim", '≁', Rel), ("ncong", '≇', Rel),
    ("nsubseteq", '⊈', Rel), ("nsupseteq", '⊉', Rel), ("nparallel", '∦', Rel), ("nvdash", '⊬', Rel), ("nvDash", '⊭', Rel), ("nVdash", '⊮', Rel), ("nVDash", '⊯', Rel),
    ("ntriangleleft", '⋪', Rel), ("ntriangleright", '⋫', Rel), ("ntrianglelefteq", '⋬', Rel), ("ntrianglerighteq", '⋭', Rel),
    ("nrightarrow", '↛', Rel), ("nleftarrow", '↚', Rel), ("nRightarrow", '⇏', Rel), ("nLeftarrow", '⇍', Rel), ("nleftrightarrow", '↮', Rel), ("nLeftrightarrow", '⇎', Rel),
    ("Updownarrow", '⇕', Rel), ("twoheadrightarrow", '↠', Rel), ("twoheadleftarrow", '↞', Rel), ("rightarrowtail", '↣', Rel), ("leftarrowtail", '↢', Rel), ("rightsquigarrow", '⇝', Rel), ("leftrightsquigarrow", '↭', Rel),
    ("rightharpoondown", '⇁', Rel), ("leftharpoondown", '↽', Rel), ("leftrightharpoons", '⇋', Rel), ("upharpoonright", '↾', Rel), ("upharpoonleft", '↿', Rel), ("downharpoonright", '⇂', Rel), ("downharpoonleft", '⇃', Rel), ("restriction", '↾', Rel),
    ("rightrightarrows", '⇉', Rel), ("leftleftarrows", '⇇', Rel), ("leftrightarrows", '⇆', Rel), ("rightleftarrows", '⇄', Rel), ("upuparrows", '⇈', Rel), ("downdownarrows", '⇊', Rel), ("Rrightarrow", '⇛', Rel), ("Lleftarrow", '⇚', Rel),
    ("curvearrowright", '↷', Rel), ("curvearrowleft", '↶', Rel), ("circlearrowright", '↻', Rel), ("circlearrowleft", '↺', Rel), ("looparrowright", '↬', Rel), ("looparrowleft", '↫', Rel), ("dashrightarrow", '⇢', Rel), ("dashleftarrow", '⇠', Rel),
    ("multimap", '⊸', Rel), ("Lsh", '↰', Rel), ("Rsh", '↱', Rel), ("longmapsfrom", '⟻', Rel), ("mapsfrom", '↤', Rel),
    ("ulcorner", '⌜', Open), ("urcorner", '⌝', Close), ("llcorner", '⌞', Open), ("lrcorner", '⌟', Close), ("lgroup", '⟮', Open), ("rgroup", '⟯', Close), ("lmoustache", '⎰', Open), ("rmoustache", '⎱', Close), ("llbracket", '⟦', Open), ("rrbracket", '⟧', Close),
    ("{", '{', Open), ("}", '}', Close), ("%", '%', Ord), ("$", '$', Ord), ("#", '#', Ord), ("&", '&', Ord), ("_", '_', Ord),
    ]
};

/// signs that grow, and whether their limits are above and below
const BIG: &[(&str, char, bool)] = &[
    ("sum", '∑', true), ("prod", '∏', true), ("coprod", '∐', true), ("bigcup", '⋃', true), ("bigcap", '⋂', true), ("bigvee", '⋁', true), ("bigwedge", '⋀', true),
    ("bigoplus", '⨁', true), ("bigotimes", '⨂', true), ("bigodot", '⨀', true), ("biguplus", '⨄', true), ("bigsqcup", '⨆', true),
    ("int", '∫', false), ("iint", '∬', false), ("iiint", '∭', false), ("oint", '∮', false),
    ("iiiint", '⨌', false), ("oiint", '∯', false), ("oiiint", '∰', false), ("bigsqcap", '⨅', true),
];

const NAMES: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "coth", "exp", "log", "ln", "lg", "deg", "dim", "hom", "ker", "arg",
];
const LIMIT_NAMES: &[&str] = &["lim", "max", "min", "sup", "inf", "det", "gcd", "Pr", "limsup", "liminf", "argmax", "argmin", "injlim", "projlim"];

/// accents: the sign, whether it grows, whether it is below
const ACCENTS: &[(&str, char, bool, bool)] = &[
    ("hat", '\u{302}', false, false), ("check", '\u{30c}', false, false), ("tilde", '\u{303}', false, false), ("acute", '\u{301}', false, false), ("grave", '\u{300}', false, false),
    ("dot", '\u{307}', false, false), ("ddot", '\u{308}', false, false), ("breve", '\u{306}', false, false), ("bar", '\u{304}', false, false), ("vec", '\u{20d7}', false, false), ("mathring", '\u{30a}', false, false),
    ("widehat", '\u{302}', true, false), ("widetilde", '\u{303}', true, false), ("overrightarrow", '\u{20d7}', true, false), ("overleftarrow", '\u{20d6}', true, false),
    ("overbrace", '⏞', true, false), ("underbrace", '⏟', true, true), ("overbracket", '⎴', true, false), ("underbracket", '⎵', true, true), ("overparen", '⏜', true, false), ("underparen", '⏝', true, true),
    ("dddot", '\u{20db}', false, false), ("ddddot", '\u{20dc}', false, false),
    ("overleftrightarrow", '↔', true, false), ("underrightarrow", '→', true, true), ("underleftarrow", '←', true, true), ("underleftrightarrow", '↔', true, true),
];

const ALPHABETS: &[(&str, Alphabet)] = &[
    ("mathrm", Alphabet::Upright), ("mathbf", Alphabet::Bold), ("mathit", Alphabet::Italic), ("mathbb", Alphabet::Blackboard), ("mathcal", Alphabet::Script), ("mathscr", Alphabet::Script),
    ("mathfrak", Alphabet::Fraktur), ("mathsf", Alphabet::Sans), ("mathtt", Alphabet::Mono), ("boldsymbol", Alphabet::BoldItalic), ("bm", Alphabet::BoldItalic), ("mathnormal", Alphabet::Normal),
];

/// arrows that grow with what stands on them
const ARROWS: &[(&str, char)] = &[
    ("xrightarrow", '→'), ("xleftarrow", '←'), ("xleftrightarrow", '↔'), ("xRightarrow", '⇒'), ("xLeftarrow", '⇐'), ("xLeftrightarrow", '⇔'), ("xmapsto", '↦'),
    ("xhookrightarrow", '↪'), ("xhookleftarrow", '↩'), ("xrightharpoonup", '⇀'), ("xleftharpoonup", '↼'), ("xrightleftharpoons", '⇌'), ("xrightleftarrows", '⇄'), ("xlongequal", '='),
];

/// the old ones, which hold up to the end of the group
const SWITCHES: &[(&str, Alphabet)] = &[("rm", Alphabet::Upright), ("bf", Alphabet::Bold), ("it", Alphabet::Italic), ("cal", Alphabet::Script), ("sf", Alphabet::Sans), ("tt", Alphabet::Mono)];

/// what a command is, looked up in one step however many there are
#[derive(Clone, Copy)]
enum Known {
    Sign(char, Kind),
    Big(char, bool),
    Name { limits: bool },
    Accent(char, bool, bool),
    Alphabet(Alphabet),
    Switch(Alphabet),
    Arrow(char),
}

static KNOWN: LazyLock<HashMap<&'static str, Known>> = LazyLock::new(|| {
    let mut m = HashMap::with_capacity(700);
    m.extend(SIGNS.iter().map(|(n, c, k)| (*n, Known::Sign(*c, *k))));
    m.extend(BIG.iter().map(|(n, c, l)| (*n, Known::Big(*c, *l))));
    m.extend(NAMES.iter().map(|n| (*n, Known::Name { limits: false })));
    m.extend(LIMIT_NAMES.iter().map(|n| (*n, Known::Name { limits: true })));
    m.extend(ACCENTS.iter().map(|(n, c, w, b)| (*n, Known::Accent(*c, *w, *b))));
    m.extend(ALPHABETS.iter().map(|(n, a)| (*n, Known::Alphabet(*a))));
    m.extend(SWITCHES.iter().map(|(n, a)| (*n, Known::Switch(*a))));
    m.extend(ARROWS.iter().map(|(n, c)| (*n, Known::Arrow(*c))));
    m
});

/// a sign typed as it is: ≤, α, ∑. (The first of a sign's names says what it is.)
static TYPED: LazyLock<HashMap<char, Known>> = LazyLock::new(|| {
    let mut m = HashMap::with_capacity(600);
    for (_, c, k) in SIGNS {
        m.entry(*c).or_insert(Known::Sign(*c, *k));
    }
    m.extend(BIG.iter().map(|(_, c, l)| (*c, Known::Big(*c, *l))));
    m
});

/// so many commands of its own a formula may use, and so long it may get
const MOST_USES: usize = 2000;
const LONGEST: usize = 100_000;

/// how deep a formula may be nested
const DEEPEST: usize = 60;

struct Parser<'m> {
    c: Vec<char>,
    at: usize,
    alphabet: Alphabet,
    depth: usize,
    warnings: Vec<String>,
    macros: &'m mut Macros,
    /// how often one was used
    uses: usize,
    defined: bool,
    /// there is a `\limits`
    limits: bool,
    /// the tables around this place, and the row of the first
    tables: usize,
    line: usize,
    labels: Vec<Label>,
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

/// reads a formula with the commands that the document has defined before,
/// and adds those that are defined in it; it always gives one
#[must_use]
pub fn parse(tex: &str, macros: &mut Macros) -> Formula {
    let mut p = Parser {
        c: tex.chars().collect(), at: 0, alphabet: Alphabet::Normal, depth: 0, warnings: Vec::new(), macros, uses: 0, defined: false, limits: false, tables: 0, line: 0, labels: Vec::new(),
    };
    let node = p.all();
    let lines = matches!(&node, Node::Table(t) if t.shape.display());
    if !lines {
        // (one number is enough for what is one formula)
        p.labels.iter_mut().for_each(|l| l.row = None);
    }
    let mut labels: Vec<Label> = Vec::new();
    for l in std::mem::take(&mut p.labels) {
        match labels.iter_mut().find(|o| o.row == l.row) {
            // `\tag` and `\label` for the same line
            Some(o) if o.name.is_empty() && l.number.is_empty() => o.name = l.name,
            Some(o) if o.number.is_empty() && l.name.is_empty() => (o.number, o.bare) = (l.number, l.bare),
            Some(_) => p.warn("a line has one `\\label` and one `\\tag`"),
            None => labels.push(l),
        }
    }
    let unseen = p.defined && node == Node::Row(Vec::new());
    Formula { node, warnings: p.warnings, labels, unseen }
}

impl Parser<'_> {
    fn all(&mut self) -> Node {
        let mut rows = vec![self.row(Until::End)];
        // (what is left over after a brace too many)
        while self.at < self.c.len() {
            self.warn("a closing brace too many");
            self.at += 1;
            rows.push(self.row(Until::End));
        }
        if rows.len() == 1 { rows.remove(0) } else { Node::Row(rows) }
    }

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
                    ("color", _) => {
                        self.at += 6;
                        let color = self.color();
                        let rest = self.nested(|p| p.row(until));
                        out.push(match color { Some(c) => Node::Color(c, Box::new(rest)), None => rest });
                        break;
                    }
                    // {n \choose k}: what is before it is above
                    (name @ ("over" | "choose" | "atop" | "brack" | "brace"), _) => {
                        self.at += name.len() + 1;
                        let brackets = match name { "choose" => Some(('(', ')')), "brack" => Some(('[', ']')), "brace" => Some(('{', '}')), _ => None };
                        let bar = name == "over";
                        let over = Box::new(self.done(std::mem::take(&mut out)));
                        let under = Box::new(self.nested(|p| p.row(until)));
                        out.push(stacked(over, under, bar, None, brackets));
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
        self.done(out)
    }

    fn done(&self, mut out: Vec<Node>) -> Node {
        if self.limits {
            out = with_limits(out);
        }
        if out.len() == 1 { out.remove(0) } else { Node::Row(out) }
    }

    /// puts what a command of the document stands for in its place; as a
    /// group where it is an argument
    fn expand(&mut self, group: bool) -> bool {
        if self.macros.0.is_empty() {
            return false;
        }
        let name = self.command();
        let Some(m) = self.macros.0.get(&name).cloned() else { return false };
        if self.uses >= MOST_USES {
            self.warn(&format!("`\\{name}` is defined by itself, or used too often"));
            return false;
        }
        self.uses += 1;
        let from = self.at;
        self.at += name.chars().count() + 1;
        let mut given: Vec<Vec<char>> = Vec::with_capacity(m.arguments);
        if let Some(d) = &m.default {
            given.push(self.option().unwrap_or_else(|| d.clone()));
        }
        while given.len() < m.arguments {
            given.push(self.raw_argument());
        }
        // (a command's name ends where the next letter is no part of it)
        let push = |out: &mut Vec<char>, more: &[char]| {
            if more.first().is_some_and(char::is_ascii_alphabetic) {
                let word = out.iter().rev().take_while(|c| c.is_ascii_alphabetic()).count();
                if word > 0 && out.len() > word && out[out.len() - word - 1] == '\\' {
                    out.push(' ');
                }
            }
            out.extend_from_slice(more);
        };
        let mut out = Vec::with_capacity(m.body.len() + 2);
        if group {
            out.push('{');
        }
        let mut i = 0;
        while i < m.body.len() && out.len() < LONGEST {
            let place = if m.body[i] == '#' { m.body.get(i + 1).and_then(|c| c.to_digit(10)) } else { None };
            if let Some(n) = place {
                push(&mut out, given.get((n as usize).wrapping_sub(1)).map_or(&[], Vec::as_slice));
                i += 2;
                if m.body.get(i).is_some_and(char::is_ascii_alphabetic) {
                    let next = m.body[i];
                    push(&mut out, &[next]);
                    i += 1;
                }
            } else {
                out.push(m.body[i]);
                i += 1;
            }
        }
        if group {
            out.push('}');
        } else if let Some(&next) = self.c.get(self.at).filter(|c| c.is_ascii_alphabetic()) {
            push(&mut out, &[next]);
            out.pop();
        }
        if self.c.len() + out.len() > LONGEST {
            self.warn(&format!("`\\{name}` makes the formula too long"));
            self.uses = MOST_USES;
            return true;
        }
        self.c.splice(from..self.at, out);
        self.at = from;
        true
    }

    /// `{…}`, a command or a sign, as it is written
    fn raw_argument(&mut self) -> Vec<char> {
        match self.peek() {
            Some('{') => self.raw(),
            Some('\\') => {
                let from = self.at;
                self.at += self.command().chars().count() + 1;
                self.at = self.at.min(self.c.len());
                self.c[from..self.at].to_vec()
            }
            Some(c) => {
                self.at += 1;
                vec![c]
            }
            None => {
                self.warn("something is missing after a command, `^` or `_`");
                Vec::new()
            }
        }
    }

    /// `[…]`, as it is written
    fn option(&mut self) -> Option<Vec<char>> {
        if self.peek() != Some('[') {
            return None;
        }
        let from = self.at + 1;
        let mut depth = 0;
        for i in from..self.c.len() {
            match self.c[i] {
                '{' => depth += 1,
                '}' => depth -= 1,
                ']' if depth <= 0 => {
                    self.at = i + 1;
                    return Some(self.c[from..i].to_vec());
                }
                _ => {}
            }
        }
        self.warn("a `[` is not closed");
        self.at = self.c.len();
        Some(self.c[from..].to_vec())
    }

    /// `\newcommand{\R}[1][x]{…}`, `\def\R#1{…}`, `\DeclareMathOperator{\rk}{rk}`
    fn define(&mut self, how: &str) {
        let star = self.star();
        let name = self.raw_argument();
        let name: String = name.into_iter().collect::<String>().trim().strip_prefix('\\').unwrap_or_default().into();
        let (mut arguments, mut default) = (0, None);
        if how == "def" {
            while self.peek().is_some_and(|c| c != '{') {
                arguments += usize::from(self.c[self.at] == '#');
                self.at += 1;
            }
        } else if how != "DeclareMathOperator" {
            if let Some(n) = self.option() {
                arguments = n.into_iter().collect::<String>().trim().parse().unwrap_or(0);
                default = self.option();
            }
        }
        let mut body = self.raw_argument();
        if how == "DeclareMathOperator" {
            let word = if star { "\\operatorname*{" } else { "\\operatorname{" };
            body = word.chars().chain(body).chain(['}']).collect();
        }
        self.defined = true;
        if name.is_empty() || arguments > 9 {
            self.warn(&format!("`\\{how}` needs the command it defines: `\\{how}{{\\name}}{{…}}`"));
        } else if how != "providecommand" || !self.macros.0.contains_key(&name) && !KNOWN.contains_key(name.as_str()) {
            self.macros.0.insert(name, Rc::new(Macro { arguments, default, body }));
        }
    }

    /// `{red}`, `[HTML]{FF8800}`, `[rgb]{1,.5,0}`
    fn color(&mut self) -> Option<Rgb> {
        let model: String = self.option().unwrap_or_default().into_iter().collect();
        let name = self.words();
        let parts: Vec<f64> = name.split(',').filter_map(|v| v.trim().parse().ok()).collect();
        let part = |v: f64| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
        let found = match (model.as_str(), parts.as_slice()) {
            ("HTML", _) => crate::css::color(&format!("#{}", name.trim())),
            ("rgb", [r, g, b]) => Some((part(*r), part(*g), part(*b))),
            ("RGB", [r, g, b]) => Some((part(r / 255.0), part(g / 255.0), part(b / 255.0))),
            ("gray", [v]) => Some((part(*v), part(*v), part(*v))),
            ("", _) => crate::css::color(&name),
            _ => None,
        };
        if found.is_none() {
            self.warn(&format!("the color `{name}` is not known"));
        }
        found
    }

    /// `2em`, `-3pt`, `4mu` in eighteenths of an em
    fn length(&mut self) -> Option<i32> {
        self.spaces();
        let from = self.at;
        while self.c.get(self.at).is_some_and(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | ' ')) {
            self.at += 1;
        }
        let number: String = self.c[from..self.at].iter().filter(|c| **c != ' ').collect();
        let unit: String = self.c[self.at..].iter().take(2).collect();
        let one = match unit.as_str() { "em" => 18.0, "ex" => 8.0, "mu" => 1.0, "pt" => 1.8, "bp" | "dd" => 1.81, "px" => 1.35, "pc" => 21.6, "mm" => 5.12, "cm" => 51.2, "in" => 130.0, _ => 0.0 };
        let v: Option<f64> = number.parse().ok().filter(|_| one > 0.0);
        let Some(v) = v else {
            self.warn("a length is a number with a unit: `2em`, `3mu`, `5pt`");
            return None;
        };
        self.at += 2;
        Some((v * one).clamp(-2000.0, 2000.0).round() as i32)
    }

    /// `length`, the argument of a command
    fn length_in(&mut self, text: Vec<char>) -> Option<i32> {
        self.within(text, Parser::length)
    }

    /// reads another text for a moment
    fn within<T>(&mut self, text: Vec<char>, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = (std::mem::replace(&mut self.c, text), std::mem::replace(&mut self.at, 0));
        let out = f(self);
        (self.c, self.at) = outer;
        out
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
            other => {
                // (x^a^b hangs on x^a; a long chain of them does not get deeper and deeper)
                let mut under = &other;
                let mut deep = 0;
                while let Node::Scripts { base, .. } = under {
                    (under, deep) = (base, deep + 1);
                }
                let base = if deep < 8 { other } else { out.push(other); Node::Row(Vec::new()) };
                (Box::new(base), None, None, None)
            }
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
            Some('\\') if p.expand(true) => p.argument(),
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

    /// what is in `{…}`, as it is written
    fn raw(&mut self) -> Vec<char> {
        if self.peek() != Some('{') {
            return self.c.get(self.at).map(|c| { self.at += 1; vec![*c] }).unwrap_or_default();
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
                return self.c[from..self.at - 1].to_vec();
            }
        }
        self.warn("a `{` is not closed");
        self.at = self.c.len();
        self.c[from.min(self.at)..].to_vec()
    }

    /// the text in `{…}`
    fn words(&mut self) -> String {
        let raw = self.raw();
        self.plain(&raw)
    }

    /// words as they are printed: `\&` is a sign, `\,` a space
    fn plain(&mut self, raw: &[char]) -> String {
        let mut out = String::with_capacity(raw.len());
        let mut i = 0;
        while let Some(&c) = raw.get(i) {
            i += 1;
            match (c, raw.get(i)) {
                ('\\', Some(' ' | ',' | ';' | ':')) => out.push('\u{a0}'),
                ('\\', Some('!' | '/')) => {}
                ('\\', Some(n)) if n.is_ascii_alphabetic() => {
                    let name: String = raw[i..].iter().take_while(|c| c.is_ascii_alphabetic()).collect();
                    self.warn(&format!("`\\{name}` is not known among words"));
                    continue;
                }
                ('\\', Some(n)) => out.push(*n),
                ('\\', None) | ('{' | '}', _) => continue,
                ('~', _) => {
                    out.push('\u{a0}');
                    continue;
                }
                _ => {
                    out.push(c);
                    continue;
                }
            }
            i += 1;
        }
        out
    }

    /// `\text{…}`, which may have formulas between `$`
    fn text(&mut self, look: Look) -> Node {
        let raw = self.raw();
        if !raw.contains(&'$') {
            return Node::Text(self.plain(&raw), look);
        }
        let mut parts = vec![Vec::new()];
        let mut i = 0;
        while let Some(&c) = raw.get(i) {
            match c {
                '$' => parts.push(Vec::new()),
                _ => {
                    let last = parts.last_mut().expect("there is a first one");
                    last.push(c);
                    if c == '\\' && i + 1 < raw.len() {
                        i += 1;
                        last.push(raw[i]);
                    }
                }
            }
            i += 1;
        }
        if parts.len() % 2 == 0 {
            self.warn("a `$` among words is not closed");
        }
        let nodes = parts.into_iter().enumerate().filter(|(_, p)| !p.is_empty()).map(|(i, p)| {
            if i % 2 == 0 {
                return Node::Text(self.plain(&p), look);
            }
            let outer = std::mem::replace(&mut self.alphabet, Alphabet::Normal);
            let n = self.nested(|s| s.within(p, Parser::all));
            self.alphabet = outer;
            n
        });
        Node::Row(nodes.collect())
    }

    /// a bracket after `\left` and the like; None for `.`
    fn bracket(&mut self) -> Option<char> {
        let mut c = self.peek()?;
        while c == '\\' && self.expand(false) {
            c = self.peek()?;
        }
        if c == '\\' {
            let name = self.command();
            self.at += name.chars().count() + 1;
            let found = KNOWN.get(name.as_str()).and_then(|k| if let Known::Sign(c, _) = k { Some(*c) } else { None }).filter(|c| is_bracket(*c));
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
            return if self.expand(false) { None } else { self.named() };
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
            c if c.is_ascii() => sign(c, Kind::Ord),
            c => match TYPED.get(&c) {
                Some(Known::Big(c, limits)) => Some(Node::Big(*c, *limits)),
                Some(Known::Sign(_, kind)) => sign(c, *kind),
                _ => sign(c, Kind::Ord),
            },
        }
    }

    fn named(&mut self) -> Option<Node> {
        let name = self.command();
        self.at += name.chars().count() + 1;
        let n = name.as_str();
        match KNOWN.get(n).copied() {
            Some(Known::Sign(c, k)) => return Some(Node::Sign(c, k, self.alphabet)),
            Some(Known::Big(c, limits)) => return Some(Node::Big(c, limits)),
            Some(Known::Name { limits }) => {
                let word = match n { "limsup" => "lim sup", "liminf" => "lim inf", "argmax" => "arg max", "argmin" => "arg min", "injlim" => "inj lim", "projlim" => "proj lim", n => n };
                return Some(Node::Name(word.into(), limits));
            }
            Some(Known::Accent(sign, wide, below)) => return Some(Node::Accent { sign, of: Box::new(self.argument()), wide, below }),
            Some(Known::Alphabet(a)) => {
                let outer = std::mem::replace(&mut self.alphabet, a);
                let of = self.argument();
                self.alphabet = outer;
                return Some(of);
            }
            Some(Known::Switch(a)) => {
                self.alphabet = a;
                return None;
            }
            Some(Known::Arrow(sign)) => {
                let below = self.option().map(|o| Box::new(self.nested(|p| p.within(o, Parser::all))));
                return Some(Node::Arrow { sign, above: Box::new(self.argument()), below });
            }
            None => {}
        }
        Some(match n {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let over = Box::new(self.argument());
                let under = Box::new(self.argument());
                Node::Fraction { over, under, bar: true, display: match n { "dfrac" | "cfrac" => Some(true), "tfrac" => Some(false), _ => None } }
            }
            "binom" | "dbinom" | "tbinom" => {
                let over = Box::new(self.argument());
                let under = Box::new(self.argument());
                stacked(over, under, false, match n { "dbinom" => Some(true), "tbinom" => Some(false), _ => None }, Some(('(', ')')))
            }
            "genfrac" => {
                // {(}{)}{0pt}{0}{n}{k}
                let mut bracket = || { let c = self.raw(); if c.is_empty() { None } else { self.within(c, Parser::bracket) } };
                let (open, close) = (bracket(), bracket());
                let line = self.raw();
                let bar = line.is_empty() || self.length_in(line) != Some(0);
                let level = self.words();
                let over = Box::new(self.argument());
                let under = Box::new(self.argument());
                let f = Node::Fraction { over, under, bar, display: match level.trim() { "0" => Some(true), "1" => Some(false), _ => None } };
                if open.is_none() && close.is_none() { f } else { Node::Fenced { open, close, parts: vec![f], middle: Vec::new() } }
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
            "text" | "textrm" | "textnormal" | "textup" | "mbox" | "hbox" | "textsf" => self.text(Look::Plain),
            "textit" | "emph" | "textsl" => self.text(Look::Italic),
            "textbf" => self.text(Look::Bold),
            "texttt" => self.text(Look::Code),
            "newcommand" | "renewcommand" | "providecommand" | "def" | "DeclareMathOperator" => {
                self.define(n);
                return None;
            }
            "boxed" | "fbox" => Node::Boxed(Box::new(if n == "fbox" { self.text(Look::Plain) } else { self.argument() })),
            "cancel" | "bcancel" | "xcancel" => Node::Cancel { of: Box::new(self.argument()), up: n != "bcancel", down: n != "cancel" },
            "cancelto" => {
                let sup = Some(Box::new(self.argument()));
                let of = Box::new(self.argument());
                Node::Scripts { base: Box::new(Node::Cancel { of, up: true, down: false }), sub: None, sup, limits: None }
            }
            "phantom" | "hphantom" | "vphantom" | "smash" => {
                if n == "smash" {
                    // (only the top or the bottom: both, here)
                    self.option();
                }
                Node::Phantom { of: Box::new(self.argument()), seen: n == "smash", wide: n != "vphantom", high: matches!(n, "phantom" | "vphantom") }
            }
            "mathstrut" | "strut" => Node::Phantom { of: Box::new(Node::Sign('(', Kind::Ord, Alphabet::Upright)), seen: false, wide: false, high: true },
            "textcolor" => {
                let color = self.color();
                let of = self.argument();
                match color { Some(c) => Node::Color(c, Box::new(of)), None => of }
            }
            "mathop" | "mathbin" | "mathrel" | "mathord" | "mathopen" | "mathclose" | "mathpunct" | "mathinner" => {
                let kind = match n { "mathop" => Kind::Op, "mathbin" => Kind::Bin, "mathrel" => Kind::Rel, "mathopen" => Kind::Open, "mathclose" => Kind::Close, "mathpunct" => Kind::Punct, "mathinner" => Kind::Inner, _ => Kind::Ord };
                Node::As(kind, Box::new(self.argument()))
            }
            "varlimsup" | "varliminf" | "varinjlim" | "varprojlim" => {
                let of = Box::new(Node::Name("lim".into(), false));
                let of = match n { "varlimsup" | "varliminf" => Node::Lined { of, below: n == "varliminf" }, _ => Node::Accent { sign: if n == "varinjlim" { '→' } else { '←' }, of, wide: true, below: true } };
                Node::As(Kind::Op, Box::new(of))
            }
            "substack" => {
                let raw = self.raw();
                return Some(self.nested(|p| p.within(raw, |p| p.rows("", Table { shape: Shape::Small, ..table(Vec::new()) }))));
            }
            "prescript" => {
                let sup = Some(Box::new(self.argument()));
                let sub = Some(Box::new(self.argument()));
                let of = self.argument();
                Node::Row(vec![Node::Scripts { base: Box::new(Node::Row(Vec::new())), sub, sup, limits: None }, of])
            }
            "hspace" | "mspace" => {
                self.star();
                let raw = self.raw();
                return self.length_in(raw).map(Node::Space);
            }
            "hskip" | "mskip" | "kern" | "mkern" => return self.length().map(Node::Space),
            // chemistry and quantities, written out as formulas
            "ce" | "cf" | "pu" | "num" | "unit" | "si" | "qty" | "SI" | "ang" => {
                let mut raw = || {
                    self.option();
                    self.raw()
                };
                let first = raw();
                let tex = match n {
                    "ce" | "cf" => chem::ce(&first),
                    "pu" => chem::pu(&first),
                    "num" => chem::number(&first, true),
                    "ang" => chem::quantity(&chem::number(&first, true), "°"),
                    "unit" | "si" => chem::units(&first),
                    _ => {
                        let unit = raw();
                        chem::quantity(&chem::number(&first, true), &chem::units(&unit))
                    }
                };
                if self.c.len() + tex.len() > LONGEST {
                    self.warn(&format!("`\\{n}` makes the formula too long"));
                    return None;
                }
                let outer = std::mem::replace(&mut self.alphabet, Alphabet::Upright);
                let of = self.nested(|p| p.within(tex.chars().collect(), Parser::all));
                self.alphabet = outer;
                of
            }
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
                "bmod" => Node::Row(vec![Node::Space(4), Node::Text("mod".into(), Look::Plain), Node::Space(4)]),
                _ => {
                    let of = self.argument();
                    let mut row = vec![Node::Space(8), Node::Text("mod".into(), Look::Plain), Node::Space(6), of];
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
            "!" | "negthinspace" => Node::Space(-3),
            "negmedspace" => Node::Space(-4),
            "negthickspace" => Node::Space(-5),
            " " | "\n" | "enspace" => Node::Space(if n == "enspace" { 9 } else { 6 }),
            "quad" => Node::Space(18),
            "qquad" => Node::Space(36),
            "limits" | "nolimits" => {
                self.limits = true;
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
            "nonumber" | "notag" | "displaylines" | "/" | "relax" | "displaylimits" | "allowbreak" | "nobreak" | "hfill" | "hfil" | "allowdisplaybreaks" => return None,
            "label" | "tag" => {
                let bare = n == "tag" && self.star();
                let raw = self.raw();
                let text: String = if n == "tag" { self.plain(&raw).replace('$', "") } else { raw.into_iter().collect() };
                let text = text.trim().to_string();
                if text.is_empty() || n == "label" && text.contains(char::is_whitespace) {
                    self.warn(&format!("`\\{n}{{…}}` needs {}", if n == "tag" { "what stands in the brackets" } else { "a name without spaces" }));
                    return None;
                }
                let (name, number) = if n == "label" { (text, String::new()) } else { (String::new(), text) };
                self.labels.push(Label { row: Some(self.line), name, number, bare });
                return None;
            }
            "ref" | "eqref" => {
                let name = self.words();
                self.warn(&format!("a reference stands in the text, not in a formula: `[(#)](#{name})`"));
                Node::Text(name, Look::Plain)
            }
            _ => {
                let sizes = [("big", 1), ("Big", 2), ("bigg", 3), ("Bigg", 4)];
                let (stem, kind) = [("l", Kind::Open), ("r", Kind::Close), ("m", Kind::Rel), ("", Kind::Ord)].into_iter().find_map(|(end, k)| n.strip_suffix(end).filter(|s| sizes.iter().any(|(n, _)| n == s)).map(|s| (s, k))).unwrap_or(("", Kind::Ord));
                if let Some((_, size)) = sizes.iter().find(|(n, _)| *n == stem) {
                    return self.bracket().map(|b| Node::Bracket(b, kind, *size));
                }
                self.warn(&format!("`\\{name}` is not known"));
                Node::Text(format!("\\{name}"), Look::Plain)
            }
        })
    }

    /// `\begin{…}`: rows of cells
    fn table(&mut self) -> Node {
        let name = self.words();
        let base = name.trim_end_matches('*');
        let small = base.strip_suffix("smallmatrix");
        let (open, close) = match small.unwrap_or(base.strip_suffix("matrix").unwrap_or(base)) {
            "p" => (Some('('), Some(')')),
            "b" => (Some('['), Some(']')),
            "B" => (Some('{'), Some('}')),
            "v" => (Some('|'), Some('|')),
            "V" => (Some('‖'), Some('‖')),
            "cases" | "dcases" => (Some('{'), None),
            "rcases" | "drcases" => (None, Some('}')),
            _ => (None, None),
        };
        let mut t = Table { open, close, ..table(Vec::new()) };
        match base {
            "array" | "subarray" => {
                let columns = self.raw();
                self.columns(&columns, &mut t);
                if base == "subarray" {
                    t.shape = Shape::Small;
                }
            }
            "cases" | "rcases" => t.align = vec![Align::Left; 2],
            "dcases" | "drcases" => (t.align, t.shape) = (vec![Align::Left; 2], Shape::Shown),
            "aligned" | "align" | "split" | "flalign" | "alignat" | "alignedat" | "xalignat" => {
                t.shape = if base.ends_with("at") { Shape::Close } else { Shape::Lines };
                if base.ends_with("at") {
                    // (how many pairs: that can be seen)
                    self.raw();
                } else if base == "aligned" {
                    self.place();
                }
            }
            "eqnarray" => (t.align, t.shape) = (vec![Align::Right, Align::Center, Align::Left], Shape::Equations),
            "multline" | "multlined" => t.shape = Shape::Stairs,
            "gathered" | "gather" | "equation" => {
                t.shape = Shape::Lines;
                if base == "gathered" {
                    self.place();
                }
            }
            _ if small.is_some_and(|s| matches!(s, "" | "p" | "b" | "B" | "v" | "V")) => t.shape = Shape::Small,
            "matrix" | "pmatrix" | "bmatrix" | "Bmatrix" | "vmatrix" | "Vmatrix" => {}
            _ => self.warn(&format!("`\\begin{{{name}}}` is not known: set as a table")),
        }
        if matches!(t.shape, Shape::Lines | Shape::Close) && !base.starts_with("gather") && base != "equation" {
            t.align = [Align::Right, Align::Left].repeat(8);
        }
        // [c|c], as many add it to a matrix
        if base.ends_with("matrix") && self.c.get(self.at) == Some(&'[') {
            let end = self.c[self.at..].iter().take(40).position(|c| *c == ']').map(|n| self.at + n);
            if let Some(end) = end.filter(|&e| e > self.at + 1 && self.c[self.at + 1..e].iter().all(|c| matches!(c, 'l' | 'c' | 'r' | '|' | ' '))) {
                let columns = self.c[self.at + 1..end].to_vec();
                self.at = end + 1;
                self.columns(&columns, &mut t);
                if t.align.len() == 1 && t.bars.is_empty() {
                    t.align = [t.align[0]].repeat(40);
                }
            }
        }
        self.rows(&name, t)
    }

    /// `[t]` after `\begin{aligned}`: where it stands in its line
    fn place(&mut self) {
        if self.c.get(self.at) == Some(&'[') && self.c.get(self.at + 2) == Some(&']') && matches!(self.c[self.at + 1], 't' | 'b' | 'c') {
            self.at += 3;
        }
    }

    /// the columns of an `array`: `{l|cr}`, `*{3}{c}`, `@{}`, `p{3cm}`
    fn columns(&mut self, spec: &[char], t: &mut Table) {
        let mut spec = spec.to_vec();
        self.within(std::mem::take(&mut spec), |p| {
            let mut times = 0;
            while let Some(c) = p.peek() {
                p.at += 1;
                match c {
                    'l' => t.align.push(Align::Left),
                    'c' => t.align.push(Align::Center),
                    'r' => t.align.push(Align::Right),
                    '|' | ':' => {
                        let at = t.align.len();
                        match t.bars.last_mut() {
                            Some((i, n)) if *i == at => *n = 2,
                            _ => t.bars.push((at, 1)),
                        }
                    }
                    'p' | 'm' | 'b' => {
                        p.raw();
                        t.align.push(Align::Left);
                    }
                    '@' | '!' | '>' | '<' => {
                        p.raw();
                    }
                    '*' if times < 20 => {
                        times += 1;
                        let n: usize = p.raw().into_iter().collect::<String>().trim().parse().unwrap_or(1);
                        let more = p.raw();
                        let all: Vec<char> = more.iter().copied().cycle().take(more.len() * n.min(40)).collect();
                        if p.c.len() + all.len() < 2000 {
                            let at = p.at;
                            p.c.splice(at..at, all);
                        }
                    }
                    c => p.warn(&format!("`{c}` is no column: `l`, `c` and `r` are, and `|` is a line between them")),
                }
            }
        });
    }

    /// what stands between two rows: lines, and words
    fn between_rows(&mut self, t: &mut Table) {
        while self.peek() == Some('\\') {
            let name = self.command();
            let row = t.rows.len() - 1;
            match name.as_str() {
                "hline" | "hdashline" | "toprule" | "midrule" | "bottomrule" => {
                    self.at += name.len() + 1;
                    t.rules.push((row, 0, usize::MAX));
                }
                "cline" | "cmidrule" => {
                    self.at += name.len() + 1;
                    let which = self.words();
                    let ends: Vec<usize> = which.split('-').filter_map(|n| n.trim().parse().ok()).collect();
                    match ends[..] {
                        [a, b] if a > 0 && b >= a => t.rules.push((row, a - 1, b)),
                        _ => self.warn("`\\cline{2-3}` names the first and the last column"),
                    }
                }
                "intertext" | "shortintertext" => {
                    self.at += name.len() + 1;
                    let words = self.text(Look::Plain);
                    t.words.push(row);
                    *t.rows.last_mut().expect("there is a first row") = vec![words];
                    t.rows.push(Vec::new());
                }
                _ => break,
            }
        }
    }

    /// the rows up to `\end{name}`; "": up to the end
    fn rows(&mut self, name: &str, mut t: Table) -> Node {
        self.tables += 1;
        let whole = name.is_empty();
        t.rows.push(Vec::new());
        self.between_rows(&mut t);
        loop {
            if self.tables == 1 {
                self.line = t.rows.len() - 1;
            }
            let cell = self.nested(|p| p.row(Until::Cell));
            t.rows.last_mut().expect("there is a first row").push(cell);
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
                    self.star();
                    // the space after a row, `\\[4pt]`
                    if self.c.get(self.at) == Some(&'[') {
                        let gap = self.option().unwrap_or_default();
                        if let Some(gap) = self.length_in(gap) {
                            t.gaps.push((t.rows.len() - 1, gap));
                        }
                    }
                    t.rows.push(Vec::new());
                    self.between_rows(&mut t);
                }
                None if whole => break,
                _ => {
                    if whole {
                        self.warn("a closing brace too many");
                    } else {
                        self.warn(&format!("`\\begin{{{name}}}` has no `\\end{{{name}}}`"));
                    }
                    break;
                }
            }
        }
        // (a `\\` after the last row)
        if t.rows.len() > 1 && t.rows.last().is_some_and(|r| r.iter().all(|c| *c == Node::Row(Vec::new()))) {
            t.rows.pop();
        }
        self.tables -= 1;
        Node::Table(Box::new(t))
    }
}

/// one above the other, between brackets or not
fn stacked(over: Box<Node>, under: Box<Node>, bar: bool, display: Option<bool>, brackets: Option<(char, char)>) -> Node {
    let f = Node::Fraction { over, under, bar, display };
    match brackets {
        Some((open, close)) => Node::Fenced { open: Some(open), close: Some(close), parts: vec![f], middle: Vec::new() },
        None => f,
    }
}

fn table(rows: Vec<Vec<Node>>) -> Table {
    Table { rows, align: Vec::new(), open: None, close: None, shape: Shape::Matrix, bars: Vec::new(), rules: Vec::new(), gaps: Vec::new(), words: Vec::new() }
}

fn is_primes(n: &Node) -> bool {
    matches!(n, Node::Row(r) if !r.is_empty() && r.iter().all(|n| matches!(n, Node::Sign('′', ..))))
}

/// what `\left` takes
fn is_bracket(c: char) -> bool {
    matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '|' | '‖' | '/' | '\\' | '⟨' | '⟩' | '⌊' | '⌋' | '⌈' | '⌉' | '↑' | '↓' | '↕' | '⇑' | '⇓' | '⇕' | '⌜' | '⌝' | '⌞' | '⌟' | '⟮' | '⟯' | '⎰' | '⎱' | '⟦' | '⟧')
}

/// `\limits` after an operator belongs to it
fn with_limits(mut nodes: Vec<Node>) -> Vec<Node> {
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

/// the formula for a web page; `labels` are the numbers of its lines
#[must_use]
pub fn mathml(node: &Node, tex: &str, display: bool, labels: &[Label]) -> String {
    let mut out = format!("<math{} alttext=\"{}\">", if display { " display=\"block\"" } else { "" }, escaped(&tex.split_whitespace().collect::<Vec<_>>().join(" ")));
    match node {
        Node::Table(t) => write_table(t, labels, &mut out),
        n => write(n, &mut out),
    }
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

/// an arrow as long as its words, as a background: there is hardly a font
/// in which the double signs grow, and without a font for mathematics the
/// browser leaves the single ones short, too. (Lengths in em from the top
/// of a box 0.6em high, whose line for one arrow is on the axis.)
fn drawn_arrow(c: char) -> Option<String> {
    const AXIS: f64 = 0.3;
    const LINE: &str = "linear-gradient(currentColor,currentColor)";
    // (one stroke of a tip, 0.28em long, at the left or the right end)
    let stroke = |right: bool, above: bool, at: f64| {
        let to = if right == above { "top right" } else { "bottom right" };
        let y = if above { at - 0.1775 } else { at - 0.0125 };
        format!("linear-gradient(to {to},transparent 38%,currentColor 43%,currentColor 57%,transparent 62%) {} {y:.4}em/0.28em 0.19em", if right { "100%" } else { "0" })
    };
    let line = |at: f64| format!("{LINE} 0 {:.4}em/100% 0.045em", at - 0.0225);
    let both = |right: bool, at: f64| [stroke(right, true, at), stroke(right, false, at)];
    let mut parts = vec![];
    match c {
        '→' | '←' | '↔' | '↦' => {
            parts.push(line(AXIS));
            if c != '←' { parts.extend(both(true, AXIS)); }
            if matches!(c, '←' | '↔') { parts.extend(both(false, AXIS)); }
            if c == '↦' { parts.push(format!("{LINE} 0 0.15em/0.045em 0.3em")); }
        }
        '=' => parts.extend([line(AXIS - 0.065), line(AXIS + 0.065)]),
        '⇀' => parts.extend([line(AXIS), stroke(true, true, AXIS)]),
        '↼' => parts.extend([line(AXIS), stroke(false, true, AXIS)]),
        '⇌' | '⇄' => {
            let (up, down) = (0.1825, 0.4175);
            parts.extend([line(up), line(down), stroke(true, true, up), stroke(false, false, down)]);
            if c == '⇄' { parts.extend([stroke(true, false, up), stroke(false, true, down)]); }
        }
        '⇒' | '⇐' | '⇔' => {
            // (the two lines end where they meet the tip)
            let (left, right) = (c != '⇒', c != '⇐');
            let short = 0.1 * f64::from(u8::from(left) + u8::from(right));
            let x = match (left, right) { (true, true) => "50%", (true, false) => "100%", _ => "0" };
            for at in [AXIS - 0.065, AXIS + 0.065] {
                parts.push(format!("{LINE} {x} {:.4}em/calc(100% - {short:.1}em) 0.045em", at - 0.0225));
            }
            if right { parts.extend(both(true, AXIS)); }
            if left { parts.extend(both(false, AXIS)); }
        }
        _ => return None,
    }
    let parts: Vec<String> = parts.into_iter().map(|p| p + " no-repeat").collect();
    // (a browser prints no backgrounds unless told to)
    Some(format!("background:{};-webkit-print-color-adjust:exact;print-color-adjust:exact", parts.join(",")))
}

fn sign(c: char, attributes: &str, out: &mut String) {
    let _ = write!(out, "<mo{attributes}>{}</mo>", escaped(c.encode_utf8(&mut [0; 4])));
}

fn write(n: &Node, out: &mut String) {
    match n {
        Node::Row(all) => {
            let mut i = 0;
            while i < all.len() {
                // a number is one element
                let starts = matches!(all[i], Node::Sign('0'..='9', ..));
                let digits = if starts { all[i..].iter().take_while(|n| matches!(n, Node::Sign('0'..='9' | '.' | ',', Kind::Ord, Alphabet::Normal | Alphabet::Upright))).count() } else { 0 };
                if digits > 0 {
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
        Node::Text(s, look) => {
            let style = match look { Look::Plain => "", Look::Italic => " style=\"font-style:italic\"", Look::Bold => " style=\"font-weight:bold\"", Look::Code => " style=\"font-family:monospace\"" };
            let _ = write!(out, "<mtext{style}>{}</mtext>", escaped(&s.replace(' ', "\u{a0}")));
        }
        Node::Scripts { base, sub, sup, limits } => {
            let own = has_limits(base);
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
            let shown = match s { _ if *wide => *s, '\u{302}' => '^', '\u{30c}' => 'ˇ', '\u{303}' => '~', '\u{301}' => '´', '\u{300}' => '`', '\u{307}' => '˙', '\u{308}' => '¨', '\u{306}' => '˘', '\u{304}' => '¯', '\u{20d7}' => '→', '\u{20d6}' => '←', '\u{30a}' => '˚', '\u{20db}' | '\u{20dc}' => '…', c => *c };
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
        Node::Table(t) => write_table(t, &[], out),
        Node::As(kind, of) => {
            // (what is one sign is an operator with that sign's room, and not
            // with the browser's as well)
            let em = match kind { Kind::Rel => "0.278em", Kind::Bin => "0.222em", _ => "0" };
            match &**of {
                Node::Sign(c, Kind::Rel | Kind::Bin | Kind::Ord, _) if !c.is_alphanumeric() => {
                    sign(*c, &format!(" lspace=\"{em}\" rspace=\"{em}\" stretchy=\"false\""), out);
                }
                of if em != "0" => {
                    let _ = write!(out, "<mrow><mspace width=\"{em}\"/>");
                    write(of, out);
                    let _ = write!(out, "<mspace width=\"{em}\"/></mrow>");
                }
                of => one(of, out),
            }
        }
        Node::Phantom { of, seen, wide, high } => {
            let _ = write!(out, "<mpadded{}{}>", if *wide { "" } else { " width=\"0\"" }, if *high { "" } else { " height=\"0\" depth=\"0\"" });
            if !seen {
                out.push_str("<mphantom>");
            }
            write(of, out);
            out.push_str(if *seen { "</mpadded>" } else { "</mphantom></mpadded>" });
        }
        Node::Boxed(of) => {
            out.push_str("<mrow style=\"border:1px solid;padding:0.3em\">");
            write(of, out);
            out.push_str("</mrow>");
        }
        Node::Cancel { of, up, down } => {
            let line = |to: &str| format!("linear-gradient(to {to},transparent calc(50% - 0.06em),currentColor calc(50% - 0.04em),currentColor calc(50% + 0.04em),transparent calc(50% + 0.06em))");
            let lines: Vec<String> = [(*up, "bottom right"), (*down, "bottom left")].into_iter().filter(|(on, _)| *on).map(|(_, to)| line(to)).collect();
            let _ = write!(out, "<mrow style=\"background:{}\">", lines.join(","));
            write(of, out);
            out.push_str("</mrow>");
        }
        Node::Arrow { sign: s, above, below } => {
            let tag = if below.is_some() { "munderover" } else { "mover" };
            let _ = write!(out, "<mspace width=\"0.278em\"/><{tag}>");
            let mut words = String::new();
            for n in below.iter().chain([above]) {
                words.push_str("<mrow><mspace width=\"0.5em\"/>");
                write(n, &mut words);
                words.push_str("<mspace width=\"0.6em\"/></mrow>");
            }
            // (the words stand there twice then: not with a drawn arrow in
            // them, or arrows within arrows would double with every step)
            match drawn_arrow(*s).filter(|_| !words.contains("<mphantom><m")) {
                Some(drawn) => {
                    // (as wide as the words, which stand in it unseen; the sign
                    // is there for who copies the formula or has it read out)
                    let _ = write!(out, "<mpadded height=\"0.55em\" depth=\"0.05em\" style=\"{drawn}\"><mpadded width=\"0\" style=\"color:transparent\">");
                    sign(*s, " stretchy=\"false\" lspace=\"0\" rspace=\"0\"", out);
                    let _ = write!(out, "</mpadded><mphantom><{tag}><mspace/>{words}</{tag}></mphantom></mpadded>");
                }
                None => sign(*s, " stretchy=\"true\" lspace=\"0\" rspace=\"0\"", out),
            }
            out.push_str(&words);
            let _ = write!(out, "</{tag}><mspace width=\"0.278em\"/>");
        }
        Node::Color((r, g, b), of) => {
            let _ = write!(out, "<mstyle mathcolor=\"#{:02x}{:02x}{:02x}\">", r >> 8, g >> 8, b >> 8);
            write(of, out);
            out.push_str("</mstyle>");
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

fn write_table(t: &Table, labels: &[Label], out: &mut String) {
    let fenced = t.open.is_some() || t.close.is_some();
    if fenced {
        out.push_str("<mrow>");
    }
    if let Some(c) = t.open {
        sign(c, " fence=\"true\" form=\"prefix\" stretchy=\"true\"", out);
    }
    if t.shape == Shape::Small {
        out.push_str("<mstyle scriptlevel=\"1\">");
    }
    let columns = t.rows.iter().map(Vec::len).max().unwrap_or(0);
    let _ = write!(out, "<mtable{}>", if t.shape.display() { " displaystyle=\"true\"" } else { "" });
    if t.shape == Shape::Stairs {
        out.truncate(out.len() - 1);
        out.push_str(" style=\"width:100%\">");
    }
    let last = t.rows.len().saturating_sub(1);
    let line = |n: u8| if n > 1 { "3px double" } else { "1px solid" };
    for (y, r) in t.rows.iter().enumerate() {
        let label = labels.iter().find(|l| l.row == Some(y));
        match label.filter(|l| !l.name.is_empty()) {
            Some(l) => { let _ = write!(out, "<mtr id=\"{}\">", escaped(&l.name)); }
            None => out.push_str("<mtr>"),
        }
        let words = t.words.contains(&y);
        let gap = t.gaps.iter().find(|(row, _)| *row == y).map(|(_, g)| *g);
        // (a line goes on where a row has fewer cells)
        let cells = if words || t.bars.is_empty() && t.rules.is_empty() { r.len() } else { columns };
        for i in 0..cells {
            let mut style = String::new();
            let side = match t.shape {
                _ if words => Some("left"),
                Shape::Stairs if last > 0 => match y { 0 => Some("left"), _ if y == last => Some("right"), _ => None },
                _ => match t.align.get(i) { Some(Align::Left) => Some("left"), Some(Align::Right) => Some("right"), _ => None },
            };
            if let Some(side) = side {
                // (a formula in a cell is a block to Chrome, which only its own word moves)
                let _ = write!(style, "text-align:{side};text-align:-webkit-{side};");
            }
            if matches!(t.shape, Shape::Lines | Shape::Close) && !t.align.is_empty() && !words {
                style.push_str(if i % 2 == 0 { "padding-right:0;" } else { "padding-left:0;" });
            }
            for (at, n) in &t.bars {
                if *at == i {
                    let _ = write!(style, "border-left:{};", line(*n));
                } else if *at == columns && i + 1 == columns {
                    let _ = write!(style, "border-right:{};", line(*n));
                }
            }
            for (side, row) in [("top", y), ("bottom", y + 1)] {
                let n = t.rules.iter().filter(|(r, a, b)| *r == row && (*a..*b).contains(&i)).count();
                if n > 0 && (side == "top" || y == last) {
                    let _ = write!(style, "border-{side}:{};", line(n.min(2) as u8));
                }
            }
            if let Some(g) = gap {
                let _ = write!(style, "padding-bottom:{:.2}em;", (0.5 + f64::from(g) / 18.0).max(0.0));
            }
            let span = if words { format!(" columnspan=\"{columns}\"") } else { String::new() };
            let _ = write!(out, "<mtd{span}{}>", if style.is_empty() { String::new() } else { format!(" style=\"{}\"", style.trim_end_matches(';')) });
            if let Some(c) = r.get(i) {
                let first = if let Node::Row(all) = c { all.first() } else { None };
                if t.shape.display() && matches!(first, Some(Node::Sign(_, Kind::Bin, _))) && (i % 2 == 1 || t.shape == Shape::Stairs) {
                    // (the plus joins what is in the cell before)
                    out.push_str("<mrow></mrow>");
                }
                write(c, out);
            }
            out.push_str("</mtd>");
        }
        if let Some(l) = label {
            (cells..columns).for_each(|_| out.push_str("<mtd></mtd>"));
            let _ = write!(out, "<mtd style=\"padding-left:2em\"><mtext>{}</mtext></mtd>", escaped(&l.shown()));
        }
        out.push_str("</mtr>");
    }
    out.push_str("</mtable>");
    if t.shape == Shape::Small {
        out.push_str("</mstyle>");
    }
    if let Some(c) = t.close {
        sign(c, " fence=\"true\" form=\"postfix\" stretchy=\"true\"", out);
    }
    if fenced {
        out.push_str("</mrow>");
    }
}

/// what is written below and above it when displayed, not beside it
#[must_use]
pub fn has_limits(base: &Node) -> bool {
    match base {
        Node::Big(_, limits) | Node::Name(_, limits) => *limits,
        Node::As(Kind::Op, _) => true,
        Node::Accent { sign, .. } => is_brace(*sign),
        _ => false,
    }
}

#[must_use]
pub fn is_brace(sign: char) -> bool {
    matches!(sign, '⏞' | '⏟' | '⎴' | '⎵' | '⏜' | '⏝')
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

    fn parse(tex: &str) -> Formula {
        super::parse(tex, &mut Macros::default())
    }

    fn mathml(tex: &str, display: bool) -> String {
        let f = parse(tex);
        super::mathml(&f.node, tex, display, &f.labels)
    }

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
        for deep in ["{", "\\sqrt", "x^{", "\\left(", "\\begin{matrix}", "\\displaystyle ", "'_", "_", "x^a^", "a \\over ", "\\color{red}", "\\text{$", "\\substack{", "\\xrightarrow["] {
            let _ = mathml(&deep.repeat(5000), false);
        }
    }

    #[test]
    fn commands_of_the_document() {
        let mut macros = Macros::default();
        let f = super::parse(r"\newcommand{\R}{\mathbb{R}} \newcommand\norm[2][2]{\lVert#2\rVert_{#1}} \def\sq#1{#1^2} \DeclareMathOperator*{\best}{best}", &mut macros);
        assert!(f.unseen && f.warnings.is_empty(), "{f:?}");
        let mut same = |a: &str, b: &str| {
            let f = super::parse(a, &mut macros);
            assert_eq!((&f.node, &f.warnings[..], f.unseen), (&parse(b).node, &[][..], false), "{a}");
        };
        same(r"x \in \R", r"x \in \mathbb{R}");
        same(r"x^\R_\R", r"x^{\mathbb{R}}_{\mathbb{R}}");
        same(r"\norm{v} + \norm[p]\alpha", r"\lVert v\rVert_{2} + \lVert\alpha\rVert_{p}");
        same(r"\sq xy", "x^2y");
        same(r"\frac\R\R", r"\frac{\mathbb{R}}{\mathbb{R}}");
        same(r"\best_x", r"\operatorname*{best}_x");
        same(r"\newcommand{\a}[1]{#1b}\a\alpha", r"\alpha b");
        same(r"\providecommand{\sin}{x}\sin", r"\sin");
        // one that never ends, and one that grows without end
        for bad in [r"\def\x{\x}\x", r"\def\x{\x\x}\x", r"\def\x#1{\x{#1#1}}\x{abc}", r"\def\x{x^\x}\x", r"\def\x{{\x}}\x", r"\newcommand", r"\newcommand{\x}[1", r"\def", r"\def\x", r"\newcommand{x}{y}", r"\newcommand{\x}[2]{#1#2}\x"] {
            let f = super::parse(bad, &mut Macros::default());
            assert!(!f.warnings.is_empty(), "{bad}");
        }
    }

    #[test]
    fn tables_keep_what_they_say() {
        let table = |tex: &str| match parse(tex) {
            Formula { node: Node::Table(t), warnings, .. } if warnings.is_empty() => *t,
            f => panic!("{tex}: {f:?}"),
        };
        let t = table(r"\begin{array}{|l*{2}{c}||r@{x}} \hline a & b & c & d \\[5pt] \cline{2-3} e \\ \hline \end{array}");
        assert_eq!((t.bars, t.rules, t.gaps), (vec![(0, 1), (3, 2)], vec![(0, 0, usize::MAX), (1, 1, 3), (2, 0, usize::MAX)], vec![(0, 9)]));
        assert_eq!((t.align.len(), t.rows.len()), (4, 2));
        let t = table(r"\begin{pmatrix}[c|c] a & b \end{pmatrix}");
        assert_eq!((t.bars, t.rows[0].len()), (vec![(1, 1)], 2));
        // (no columns, but a cell)
        assert_eq!(table(r"\begin{pmatrix}[x] & b \end{pmatrix}").rows[0].len(), 2);
        assert_eq!(table(r"\begin{alignedat}{2} a &= b \end{alignedat}").rows[0].len(), 2);
        assert_eq!(table(r"\begin{align} a &= b \\ \intertext{and $x$} c &= d \end{align}").words, [1]);
    }

    #[test]
    fn lines_have_numbers() {
        let f = parse(r"\begin{align} a &= b \label{one} \\ c &= d \nonumber \\ e &= f \tag*{A} \label{three} \end{align}");
        assert_eq!(f.warnings, Vec::<String>::new());
        assert_eq!(f.labels.iter().map(|l| (l.row, l.name.as_str(), l.number.as_str(), l.bare)).collect::<Vec<_>>(), [(Some(0), "one", "", false), (Some(2), "three", "A", true)]);
        let f = parse(r"a = b \label{x} \tag{1}");
        assert_eq!(f.labels, [Label { row: None, name: "x".into(), number: "1".into(), bare: false }]);
    }

    #[test]
    fn words_may_have_formulas() {
        assert_eq!(ml(r"\text{if $x$ is}"), "<mtext>if\u{a0}</mtext><mi>x</mi><mtext>\u{a0}is</mtext>");
        assert_eq!(ml(r"\operatorname{arg\,max}"), "<mi>arg\u{a0}max</mi><mo>\u{2061}</mo>");
        assert_eq!(ml(r"\textbf{a\$b}"), "<mtext style=\"font-weight:bold\">a$b</mtext>");
        assert_eq!(warnings(r"\text{a $b}"), 1);
    }

    #[test]
    fn all_commands_are_known_once() {
        let mut all: Vec<&str> = SIGNS.iter().map(|s| s.0).chain(BIG.iter().map(|s| s.0)).chain(NAMES.iter().chain(LIMIT_NAMES).copied()).chain(ACCENTS.iter().map(|s| s.0)).chain(ALPHABETS.iter().chain(SWITCHES).map(|s| s.0)).chain(ARROWS.iter().map(|s| s.0)).collect();
        let n = all.len();
        all.sort_unstable();
        all.windows(2).for_each(|w| assert_ne!(w[0], w[1]));
        assert_eq!(KNOWN.len(), n);
    }

    #[test]
    fn wide_signs_grow() {
        assert_eq!(ml(r"\overline{AB}"), "<mover><mrow><mi>A</mi><mi>B</mi></mrow><mo stretchy=\"true\">‾</mo></mover>");
        // (a browser's own room around a sign does not come on top)
        assert_eq!(ml(r"\ce{C=C}"), "<mi mathvariant=\"normal\">C</mi><mo lspace=\"0\" rspace=\"0\" stretchy=\"false\">=</mo><mi mathvariant=\"normal\">C</mi>");
        assert_eq!(ml(r"\mathbin{+}"), "<mo lspace=\"0.222em\" rspace=\"0.222em\" stretchy=\"false\">+</mo>");
        // two arrows in one are drawn, as long as the words
        // arrows within arrows do not double with every step
        let deep = ml(&format!("{}x{}", r"\xrightleftharpoons{".repeat(25), "}".repeat(25)));
        assert!(deep.len() < 10_000 && deep.contains("linear-gradient"), "{}", deep.len());
        let two = ml(r"\xrightleftharpoons[b]{a}");
        assert!(two.contains("<mphantom><munderover><mspace/>") && two.contains("linear-gradient") && two.matches("⇌").count() == 1, "{two}");
        assert_eq!(two.matches("<mi>a</mi>").count(), 2, "{two}");
        let one = ml(r"\xrightarrow{a}");
        assert!(one.contains("linear-gradient") && one.contains(">→</mo>"), "{one}");
        // hooks are left to the font
        assert!(ml(r"\xhookrightarrow{a}").contains("stretchy=\"true\""));
        assert_eq!(ml(r"\hat x"), "<mover accent=\"true\"><mi>x</mi><mo stretchy=\"false\">^</mo></mover>");
    }

    #[test]
    fn letters_have_forms() {
        assert_eq!([form('x', Alphabet::Normal), form('h', Alphabet::Normal), form('A', Alphabet::Bold), form('α', Alphabet::Normal), form('Γ', Alphabet::Normal), form('7', Alphabet::Bold)], ['𝑥', 'ℎ', '𝐀', '𝛼', 'Γ', '𝟕']);
    }
}
