# mato internals

How mato is built: the way through the code, fonts and the data directory, the
tests. For a first start see [the README](../README.md).

## The name[^1]

[^1]:
    Actually, the acronym is somewhat of a historical mess. Originally, this tool
    started out as `matote`, which read "markdown to TeX". Then, I further evolutionized[^2]
    it into a framework, which could emit groff source code as well, so "framework" fit
    well in that case. Both back-ends are gone, mato sets its pages itself now, thus
    "framework" no longer fits, but I am tired of renaming the thing in the meantime.

[^2]: Ah, is that even a word? I think, you get what I mean.

mato is the MArkdown TransfOrmer framework.

<img src="../assets/logo.svg" alt="mato" width="200">

## From Markdown to PDF

```mermaid
graph LR
md[Markdown] -- parser --> tree[Tree]
css[style.css] -- css --> page[PageStyle]
tree --> ts(typeset)
page --> ts
ts --> doc[Document] -- pdf --> PDF
tree -- render/html --> HTML
tree -- render/markdown --> fmt["Markdown (mato fmt)"]
```

Everything happens in one process. The library's entry is `mato::topdf::Job`,
which sets a document or makes its HTML page; `mato doc.md` is a thin
layer over it. A server that calls it keeps fonts and patterns in memory between
documents. A short document takes a few milliseconds.

| Module | |
|---|---|
| `parser`, `syntax` | the Markdown dialect into a `Tree`; mistakes become diagnostics |
| `lint` | what `mato lint` reports beyond them |
| `process` | passes over the tree: tidying it, finding images, drawing diagrams |
| `css`, `styles` | style sheets into a `PageStyle`; the built-in styles in `styles/` |
| `typeset` | the pages: `mod` lays them out, `para` breaks paragraphs, `hyph` hyphenates, `preamble` reads the old `preamble.mom` |
| `font`, `otf`, `fontinstall`, `data` | fonts as mato keeps them, reading OpenType, `mato fonts install`, the data directory |
| `pdf` | writes a typeset `Document` as PDF/A-2u |
| `render` | HTML and Markdown |
| `escapes` | special characters inside literals (`\[u2192]`) |
| `diagram` | Pikchr code blocks and SVG images |
| `watch` | `-w`: waits for changes with inotify or kqueue, without polling |

The programs behind `mato`'s commands are in [src/bin/mato/](../src/bin/mato/).

### Parser

[`src/parser.rs`](../src/parser.rs) is a recursive descent parser, which
constructs an abstract syntax tree. This document

```markdown
# A heading

Some text in a paragraph.
```

becomes

```mermaid
graph TD
Document --> Cat
Cat --> Heading & Cat1["Cat"]
Heading --> Literal1["Literal"] --> S1["'A heading'"]
Cat1 --> LineBreak & Literal
Literal --> S2["'Some text in a paragraph.'"]
```

The vocabulary of nodes is in [`src/syntax.rs`](../src/syntax.rs), and
`cargo run --example tree FILE.md` prints the tree of a file. The parser never
stops at a markup error: an unclosed `_`, `*`, `"`, `{`, `^(`, `>(`, `[` or
`` ` `` is kept as plain text, and gives a diagnostic. The markup itself is
described in [docs/syntax.md](../docs/syntax.md).

### Typesetter

[`src/typeset/`](../src/typeset/) turns the tree into a `Document`: pages of
marks (lines of positioned glyphs, rules, images, bookmarks) in thousandths of a
point. All lines sit on a grid. Paragraphs are broken as a whole, in the manner
of Knuth and Plass: the breaks with the least total badness win, where loose
lines, hyphens, two hyphens in a row and short last lines cost. Flush left
text has costs of its own, for a good right edge.

Hyphenation uses TeX's patterns. A word list `words.txt` in the data
directory (or the file `$MATO_WORDS` names) helps to hyphenate a compound where
its parts meet ("Ski-fahren" rather than "Skifah-ren"): words of three letters
or more, lower case, one per line. `contrib/mato-words.py` makes one from your
own texts; without it only the document's own words are known.

`MATO_DEBUG_TYPO=1` colors every line in the PDF by how much it is stretched
and prints a summary.

### PDF writer

[`src/pdf/`](../src/pdf/) writes the document as PDF/A-2u. A font is embedded
with only the glyphs used, as a CID font, hints and all. Links, bookmarks and
the document's title and author go into the file, and images are the first pages
of other PDFs or SVGs that mato has converted itself.

## Fonts and the data directory

mato keeps fonts and hyphenation patterns in its own data directory:
`$MATO_DATA_DIR`, else `$XDG_DATA_HOME/mato` (`~/.local/share/mato`), then
`/usr/local/share/mato` and `/usr/share/mato`. It holds

- `fonts/`: for each face `X.font` (metrics, characters, ligatures, kerning, in a
  binary form that is read in one go) and `X.otf` (the font to embed)
- `hyphen/`: `hyphen.en`, `hyphen.den`, `hyphen.fr` ... ([`src/lang.rs`](../src/lang.rs) says what else a language needs)

`mato fonts install` fills it, without root and without other programs than
`curl` and `unzip` for downloads. The fonts it makes are a table in
[`src/fontinstall.rs`](../src/fontinstall.rs), the patterns come from
[data/hyphen/](../data/hyphen/). From an OpenType or TrueType file mato takes the
kerning (`GPOS`), the old-style figures the font's `onum` and `pnum` choose,
small caps, and the ligatures and contextual forms of the font's own features
(Alegreya's narrower f before t, f and l, its Th), found by shaping with
rustybuzz. Large fonts are cut down: Iosevka keeps the 2,770 glyphs code can use
of 48,797, Alegreya leaves out Greek and Cyrillic. That makes every document
faster to set.

The hyphenation patterns are cached in a binary form in `$XDG_CACHE_HOME/mato`
(`~/.cache/mato`), which may be deleted at any time; `MATO_NO_FONT_CACHE=1` does
without. `mato check` says whether everything is there.

## Watching and the editor

`mato -w doc.md` sets the file again whenever it is saved, and replaces the PDF
in one step, so a viewer never sees half a file. `mato edit doc.md` opens the
editor with a preview beside it, in WezTerm (with `termpdf.py`) or Alacritty:

![WYSIWYG editing](WYSIWYG-editing.png)

`mato serve doc.md` needs neither: `src/preview.rs` draws the pages as SVG from the same `typeset::Document` that
`src/pdf` writes, and `src/bin/mato/serve.rs` gives them to a browser, which asks for the pages near its window only.

## Tests

`cargo test` runs

- the unit tests, next to the code;
- `tests/docs.rs`: the HTML of the [showcase](../docs/showcase/) and the
  [tutorial](../docs/tutorial/tutorial.md) against `docs/expected/`;
- `tests/bench.rs`, the bench: every document in `tests/bench/*/` is set and
  compared, line by line and word by word, with its `NAME.lines`. Text must
  match, positions may differ by a hundredth of a point. After an intended change
  `UPDATE_GOLDEN=1 cargo test --release --test bench` writes them anew;
- `tests/typography.rs`: the share of loose, hyphenated and short-ended lines
  stays below fixed limits.

Private documents (a diary) can live outside the repository: every directory
below `$MATO_BENCH_PRIVATE` (default `~/src/writing/bench`) is included when it
exists. `tests/fuzz.sh SECONDS` feeds mato with damaged documents and collects
what makes it panic.

`docs/site/build.sh` sets the showcase and the tutorial and builds web pages that
show source, HTML and PDF side by side.

With `MATO_DOCS_GERMAN=1`, as `docs/site/deploy.sh` has it, the pages are in German, too, under `de/`, with a
switch between the languages. GitHub Pages has only the English ones. The German texts are in `docs/de/`, file by file as in `docs/`, and the
short ones in `docs/de/site/strings.json`, by their English wording. Both languages have the same headings in
the same order, and so the same anchors. After a change to the English text the build names the German
sections that are behind; when they are translated, `docs/site/build.py --translated` notes that.

# Author

Sven Schober <sv3sch@gmail.com>
