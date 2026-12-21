# Changelog

Every version is described in detail in the changelog chapter of the book
"Typesetting Without troff", which follows mato's development. This file
lists the changes that matter to users.

## 0.2.71

- One program, `mato`: `mato doc.md` writes `doc.pdf`; everything else is a
  subcommand (`mato fmt`, `mato lint`, `mato html`, `mato check`,
  `mato fonts install`, `mato edit`, ...). The single programs
  (`matogrout`, `matofmt`, ...) stay, unchanged, for scripts.
- Without a `preamble.mom`, `mato` sets an A4 page with English
  hyphenation; `--lang de` gives German. (`matogrout` and the library keep
  their A5 default.)
- The crate is called `matoset`; the library is still `mato`.
- A new README; the old one is now `doc/internals.md`.

## 0.2.70 and before

mato's own typesetter (`matogrout`) replaced groff on the way to a PDF:
Knuth-Plass line breaking, hyphenation, OpenType fonts embedded as CID
fonts, PDF/A-2u output, Pikchr diagrams, margin notes, drop caps and
chapter marks, all without TeX, groff or fontforge.
