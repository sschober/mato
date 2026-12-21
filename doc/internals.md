# mato internals

The old README: how mato is built, its programs one by one, fonts and the
data directory, the bench. For a first start see [the README](../README.md).

## MaToPDF - MArkdown TransfOrmer framework[^1]

[^1]:
    Actually, the acronym is somewhat of a historical mess. Originally, this tool
    started out as `matote`, which read "markdown to TeX". Then, I further evolutionized[^2]
    it into a framework, which could emit groff source code as well, so "framework" fit
    well in that case. Then, I dropped the TeX emitting part, thus "framework" no longer
    fits, but I am tired of renaming the thing in the meantime.

[^2]: Ah, is that even a word? I think, you get what I mean.

![mato logo](../assets/logo.svg)

With mato, you can transform markdown formatted text into PDFs,
HTML, and even more. The way to a PDF:

```mermaid
graph LR
md -- matogrout --> grout -- mato::gropdf --> PDF
```

`matogrout` typesets the document itself (line breaking, hyphenation,
pages) and writes groff's intermediate output, which its PDF writer
(`src/gropdf/`, a port of [gropdf_zig](https://github.com/sschober/gropdf-zig)
that writes the same bytes) turns into the PDF, in the same process. No
troff and no groff installation is involved; a diary entry takes about
20 milliseconds. The same work is a library function, `mato::topdf::Job`,
which the diary service calls in its own process: fonts, patterns and
the PDF writer's tables then stay in memory between entries. `matogropdf` is that writer as
a filter, for groff's own output: `groff -Z … | matogropdf > out.pdf`.

`matogro` still writes groff source with the mom macros. It is no longer
a way to a PDF (`matopdf` is gone since 0.2.27) but a tool for
comparison: groff and troff-kp set its output to make the reference lines
`matogrout` is measured against (see "Tests and the bench").

### Styling

The styling of the rendered PDF output (think of padding, fonts,
etc.) is configurable, depending on the back-end chosen.

The `groff` back-end (`matogro`) has a default preamble
(see [here](../src/render/groff/default-preamble.mom)): the diary's, which
is also what `matogrout` assumes without one, so that both set such a
document alike. A `preamble.mom` file next to your markdown file (or
`~/.config/mato/preamble.mom`) replaces it.

`matogrout` (the grout back-end, no troff) reads the same
`preamble.mom` (next to the input, else `~/.config/mato/preamble.mom`;
`--preamble FILE` / `--no-preamble` override) and understands the mom
macros that shape its layout:

| Macro | Effect |
|-------|--------|
| `.PAPER A4` / `.PAGEWIDTH` / `.PAGELENGTH` | paper size (all mom paper names) |
| `.PAGE w l left right top bottom`, `.L_MARGIN`, `.R_MARGIN`, `.T_MARGIN`, `.B_MARGIN`, `.LINE_LENGTH` | margins |
| `.FAMILY`, `.PT_SIZE`, `.AUTOLEAD`, `.LS` | text font family (`<fam>R/I/B/BI`), size, leading (stretched to fill the page like mom's TYPESET) |
| `.CODE_FAMILY` / `.CODE_FONT`, `.CODE_SIZE` | code font, size in percent |
| `.MN_INIT FONTSTYLE f SIZE ±n L_WIDTH w GUTTER g` | margin notes and chapter marks |
| `.HEADING_STYLE n [CAPS\|NO_CAPS] FONT R\|I\|B\|BI SIZE ±n FAMILY f COLOR c SPACE_BEFORE n SPACE_AFTER n [RULE\|NO_RULE]` | headings: spaces in grid lines, color a name or `#rrggbb`; a large heading takes as many grid lines as it needs |
| `.QUAD LEFT` / `.QUAD JUSTIFY` | flush left (ragged right) or justified text |
| `.PARA_SPACE [n]` | blank grid lines between paragraphs (default 1), usually with `.PARA_INDENT 0` |
| `.PARA_INDENT`, `.NEWCOLOR name RGB #rrggbb`, `.hla`, `.hpf` | indent, colors, hyphenation |
| `.PDF_LINK_COLOR r g b` (0..1), a color name or `#rrggbb` | color of link text (default mom's 0.0 0.3 0.9) |

Other macros are reported and ignored. Without any preamble the diary
setup is used (A5, Alegreya 11pt). Fonts and hyphenation patterns come
from mato's data directory (see "Fonts and hyphenation patterns" below).

## Build and run

To set a document with mato's own typesetter, use:

```
cargo run --bin matogrout samples/simple/minimal.md -o samples/simple/minimal.pdf
```

Without `-o`, `matogrout` prints the grout instead.

## Installation

Just use

```
cargo install --path .
```

to install all programs (`matogrout`, `matogropdf`, `matogro`, `matohtml`,
`matofont`, `matofmt`, `matolint`, `matoedit` and `matochk`) to your
rust binary directory. `matofont install` (or `mato-install-fonts.sh`)
installs the fonts and hyphenation patterns.

### Checking your installation

Run `matochk` to verify that `matogrout` has what it needs:

```
matochk
```

It checks for:
- mato's data directory (see below)
- the fonts of grout's default layout (Alegreya, Iosevka Curly Slab
  regular, Grenze Gothisch), each with its Type1 file, and `hyphen.den`
- and lists the other fonts and patterns that are there

If something is missing, run `matofont install`.

### Fonts and hyphenation patterns

`matogrout` and its PDF writer take their fonts and hyphenation patterns
from mato's own data directory, not from groff:
`$MATO_DATA_DIR`, else `$XDG_DATA_HOME/mato` (`~/.local/share/mato`),
then `/usr/local/share/mato` and `/usr/share/mato`. It holds `devpdf/`
(groff font descriptions, the OpenType fonts the PDF writer embeds with
their `.gid` maps, Type1 `.pfa` files, `download`) and `hyphen/`
(`hyphen.den`, `hyphen.en`, ...). For a comparison with groff, pass it
to groff with `-F` and `-M`, and to `matogropdf` with `-F` (as
`docs/site/build.sh` and `tests/bench/freeze.sh` do).

A word list next to them, `words.txt` (or the file `$MATO_WORDS` names),
helps the line breaking hyphenate a compound where its parts meet
("Ski-fahren" rather than "Skifah-ren"): words of three letters or more,
lower case, one per line. `contrib/mato-words.py` makes one from your
own texts; without it only the document's own words are known.

What grout and the PDF writer read from a font description, the glyph
list of its OpenType font (`X.gid`) and the hyphenation patterns is kept
in a binary cache, `$XDG_CACHE_HOME/mato` (`~/.cache/mato`), one file
per data file and use; it is made again when the file's size or time
changes, and may be deleted at any time. It makes a diary entry about
22 ms instead of 45.
`MATO_NO_FONT_CACHE=1` reads the descriptions themselves.

`contrib/mato-hbcmp.py` checks a font description against the font
itself: it sets the words of your texts with grout and with HarfBuzz
(`hb-shape`, package `harfbuzz-utils`) and lists, most frequent first,
where the glyphs (ligatures, contextual forms, figures) or the kerning
differ.

`matofont install` fills it without root, groff, fontforge or fontconfig
(`mato-install-fonts.sh` calls it; the fonts it makes are a table in
`src/fontinstall.rs`): the hyphenation patterns come from [data/hyphen/](../data/hyphen/), and
`matofont` reads each font's metrics from the OpenType or TrueType file
itself and writes the font description, line for line what fontforge's
AFM file and groff's `afmtodit` made of it (its tables are in
[data/afm/](../data/afm/)), with three exceptions since 0.2.66, all to set
what the font's designer meant (and what HarfBuzz sets): kerning pairs a
class subtable gives through class 0, which fontforge leaves out ("A"
before lower case, the hyphen before capitals); the old style figures the
font's `onum` and `pnum` choose (proportional ones in Alegreya, not the
tabular `.tosf`); and the font's own ligatures and contextual forms
(Alegreya's narrower f before t, f and l, its Th), found by shaping with
rustybuzz and written as `matoligature`/`matobefore` lines troff ignores
and grout applies. Next to each description it puts the font the
PDF writer embeds: a CFF font whole, a TrueType font cut down to the
glyphs the description keeps (`X.otf`), with a map of glyph names to
glyph numbers and the values of the PDF font descriptor (`X.gid`). The
PDF writer cuts it down to the glyphs a document uses and embeds it as a
CID font (Type 0, Identity-H, hints and all); `MATO_PDF_TYPE1=1` makes it
take the Type1 files instead, for a comparison. With `--pfa` `matofont`
writes those Type1 outlines (CFF curves as they are, TrueType's quadratic ones made
cubic, no hints, repeated contours as subroutines; see `src/type1.rs`), so
no fontforge is needed, and `--faces` finds a face in a collection, so
no other tool either. `--unicode` keeps only some Unicode ranges: it
installs Iosevka with the 2,770 glyphs code can use instead of 48,797
(0.9 MB instead of 17), which makes a document with code 100 ms faster,
and Alegreya without Greek and Cyrillic but with every variant of what it
keeps (`--variants`: small caps, old style figures), 36,000 kerning pairs
a face instead of 228,000, which makes every document three times faster;
`--from-groff` instead copies
fonts an older version installed into groff's site-font.

## Binaries

| Binary | Description |
|--------|-------------|
| `matogro` | Renders markdown to groff/mom source (stdout), for comparisons with groff |
| `matogrout` | Typesets markdown itself (no troff) to grout, or with `-o x.pdf` to PDF, `-w` to watch |
| `matogropdf` | groff's intermediate output to PDF (`groff -Z … \| matogropdf`), arguments as gropdf_zig's |
| `matofmt` | Formats/normalises a markdown file |
| `matoedit` | Opens the editor next to a live PDF preview (`matogrout -w`, WezTerm/Alacritty) |
| `matochk` | Checks that the fonts and the hyphenation patterns are installed |
| `matofont` | Makes a groff font description from an OpenType/TrueType font (or an AFM file), as fontforge and groff's afmtodit would, and with `--pfa` the Type1 font the PDF writer embeds; `matofont install` installs all fonts and the hyphenation patterns |
| `matolint` | Reports unclosed or broken markup as `file:line:col: warning: …` (exit 1 if any) |

The parser never stops at a markup error: an unclosed `_`, `*`, `"`, `{`,
`^(`, `>(`, `[` or `` ` `` is kept as plain text, and every renderer prints a
`file:line:col: warning:` line for it on stderr. `matolint` reports the same
problems (plus links to unknown `#anchors`) without rendering anything. The
markup itself is described in [docs/syntax.md](../docs/syntax.md).

A tutorial ([docs/tutorial/tutorial.md](../docs/tutorial/tutorial.md)) and a
showcase with one short example per feature ([docs/showcase/](../docs/showcase/))
are mato documents themselves. `docs/site/build.sh` sets them with every
renderer and builds HTML pages that show source and output side by side;
`tests/docs.rs` keeps their groff and HTML output as reference.

## Image support

Images can be embedded in markdown using the standard syntax. `matogrout`
embeds PDF images; the groff back-end also takes JPEG (via `.PDF_IMAGE`).
SVG images are converted to PDF before embedding, for both, by mato
itself (with svg2pdf; no `rsvg-convert` needed).

```markdown
![Alt text|widthxheight](image.pdf)
```

See [`samples/images/`](../samples/images/) for a working example.

## Watch mode

There is also a super-duper-watch mode, which can be activated via
the `-w` flag of `matogrout` (together with `-o`). If
activated, the source file will be watched and if written to will be
reprocessed; `matogrout` replaces the PDF in one step, so a viewer never
sees half a file. The cool thing about the chosen solution is, that
this does not require polling, but the code is being signalled by the OS
of changes to files.

On Linux, this uses `inotify`. On macOS and FreeBSD, it uses kernel queues
(kqueue). If you are interested, take a look at [`src/watch.rs`](../src/watch.rs).

### WYSIWYG Experience

The watch mode can be used to create a kind of WYSIWYG experience when writing.

![WYSIWYG editing](WYSIWYG-editing.png)

With `matogrout` the PDF is updated about 0.2 seconds after saving,
so this is not instantaneous, but
good enough, for me at least.

In the image above, I used [kitty](https://sw.kovidgoyal.net/kitty/)
and `termpdf.py` to display the PDF side by side with the markdown
source file.

There is a binary, `matoedit`, which creates a setup like the above
in a supported terminal (`wezterm` and `alacritty` at the moment)
automatically: the editor, `termpdf.py` showing the PDF, and
`matogrout -w` below the editor.

## Developing

The implementation is done in rust, primarily for me to learn
the language. So, if you find any non-idiomatic stuff, feel
free to create a pull request.

Another facet of my motivation was the book ["Crafting
Interpreters"](https://craftinginterpreters.com) by Robert Nystrom.

To start reading the code, you might jump into one of the
binary sources: [src/bin/matogrout.rs](../src/bin/matogrout.rs) for mato's
own typesetter (the typesetting itself is in
[src/render/grout/](../src/render/grout/)), or
[src/bin/matogro.rs](../src/bin/matogro.rs) for the groff source used for
comparison:

```mermaid
graph LR
md["markdown sources"] -- matogro --> groff["groff sources"] -- groff, troff-kp --> ref["reference lines"]
```

### Tests and the bench

`cargo test` runs the unit tests, the reference outputs of the showcase
(`tests/docs.rs`) and the bench (`tests/bench.rs`): every document in
`tests/bench/*/` is set by `matogrout` and compared, line by line and word
by word, with troff-kp's output for it, frozen once in `NAME.ref.lines` by
`tests/bench/freeze.sh`. Text must match, positions may differ by a
hundredth of a point; each directory's `allow` lists the known, intended
differences with their reasons. No groff is needed to run it. Private
documents (a diary) can live outside the repository: every directory below
`$MATO_BENCH_PRIVATE` (default `~/src/writing/bench`) is included when it
exists. `MATO_BENCH_SUGGEST=1 cargo test --test bench` prints differing
lines in the form of `allow` entries.

### Parser

The parser is located in [`src/parser.rs`](../src/parser.rs).

It is a recursive descent parser, which constructs an abstract
syntax tree of the form:

```mermaid
graph TD
T1 --> T2 & T3
T3 --> T4 & T5
```

More concretely, this means for the following markdown document:

```markdown
# A heading

Some text in a paragraph.
```

the parser constructs the following syntax tree:

```mermaid
graph TD
Document --> DocumentType::DEFAULT & Cat
Cat --> Heading & Cat1["Cat"]
Heading --> Literal1["Literal"] --> S1["'A heading'"]
Cat1 --> LineBreak & Literal
Literal --> S2["'Some text in a paragraph.'"]
```

The vocabulary of syntax nodes can be seen in [`src/syntax.rs`](../src/syntax.rs).

The syntax tree can be dumped when setting the loglevel trace
with the `-t` command line option. Its textual representation is as follows:

```
Document(DEFAULT, Cat(Cat(Heading(Literal("A heading"), 0), LineBreak), Literal("Some text in a paragraph.")))
```

This is then rendered to the following groff/mom source:

```
... preamble omitted
.START
.SPACE -.7v
.FT B
.EW 2
.HEADING 1 "A heading"
.EW 0
.FT R
.DRH

Some text in a paragraph.
```

# Author

Sven Schober <sv3sch@gmail.com>
