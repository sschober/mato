# Hyphenation patterns

`mato fonts install` copies these into mato's data directory, where
`mato` reads them. They are
TeX's patterns, each with its own license in its header (none of them is under the GPL).
The German and English ones are in the form GNU groff 1.24.2 distributes them, the others are
`hyph-fr.tex` and so on of [tex-hyphen](https://github.com/hyphenation/tex-hyphen), all unchanged. Those are
also in the program itself, for a data directory that is older than they are:

| File | Language | License |
|------|----------|---------|
| `hyphen.den` | German, new orthography | MIT |
| `hyphen.det` | German, traditional orthography | MIT |
| `hyphen.en` | English (US) | copying and distribution permitted, notice preserved |
| `hyphen.es` | Spanish | MIT |
| `hyphen.fr` | French | MIT |
| `hyphen.it` | Italian | MIT (or LPPL) |
| `hyphen.nl` | Dutch | MIT |
| `hyphenex.en` | English exceptions | TeX Users Group, free to use, modify and distribute |
