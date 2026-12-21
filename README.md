<p align="center"><img src="assets/logo.svg" alt="mato" width="120"></p>

# mato

**mato typesets Markdown into beautiful PDFs, by itself.** It breaks
paragraphs as a whole (as TeX does), hyphenates, kerns, sets old-style
figures, footnotes, notes in the margin and large initials, and writes
the PDF. There is no TeX, no groff and no browser engine underneath: a
page takes milliseconds, and the result looks like a book page, not like
a printed web page.

<p align="center"><img src="assets/sample-page.png" alt="a page set by mato" width="420"></p>

## Quick start

```sh
cargo install --git https://github.com/sschober/mato matoset   # installs the `mato` command
mato fonts install      # fonts and hyphenation patterns into ~/.local/share/mato
mato check              # is everything there?

mato hello.md           # writes hello.pdf
mato -w hello.md        # ... and again whenever hello.md is saved
```

`mato fonts install` downloads the free fonts mato's styles use
([Alegreya](https://github.com/huertatipografica/Alegreya),
[IBM Plex](https://github.com/IBM/plex) Sans, Serif and Mono,
[Source Serif](https://github.com/adobe-fonts/source-serif),
[Inter](https://github.com/rsms/inter) and
[Grenze Gotisch](https://fonts.google.com/specimen/Grenze+Gotisch), all under
the SIL Open Font License), pinned to fixed versions and checked by SHA-256,
and makes mato's font files from them. Fonts already installed on your system
are used instead; `--no-download` uses only those. It needs `curl` and
`unzip` (Inter comes as an archive), which Linux and macOS have.
[Iosevka](https://github.com/be5invis/Iosevka) is used for code when it
is installed on the system, but not downloaded: its packages are over
100 MB.

## What you write

```markdown
# A heading

A paragraph with _italics_, *bold*, `code`, {Small Caps} and a
footnote^(Notes go to the bottom of the page.) or a note in the
margin >(like this).

%A percent sign before a paragraph makes a large initial.

- lists
- [links](https://example.com), images, code blocks
- and diagrams in Pikchr
```

The whole markup is in [docs/syntax.md](docs/syntax.md); a
[tutorial](docs/tutorial/tutorial.md) and a
[showcase](docs/showcase/) with one page per feature are mato documents
themselves.

## Styles

mato comes with nine page styles. `mato styles` lists them; pick one with
`mato --style modern doc.md`:

![The nine styles: classic, book, diary, modern, swiss, technical, editorial, letter, notes](assets/styles.png)

`mato styles samples DIR` sets this sample page in each style. To change a
style, start your `preamble.mom` with `.STYLE modern` and add the lines
you want different (see below), or print it with
`mato styles show modern > preamble.mom` and edit it.

## Page setup

Without any setup, mato sets an A4 page in Alegreya 11 pt, code in IBM
Plex Mono, with English hyphenation; `--lang de` switches to German hyphenation and quotes.

The page, fonts, sizes, headings and colours come from a `preamble.mom`
next to your document (or `~/.config/mato/preamble.mom`), written with
the macros of groff's mom package:

```
.PAPER A5
.L_MARGIN 1i
.FAMILY Alegreya
.PT_SIZE 11
.hla den
```

The macros mato understands are listed in
[doc/internals.md](doc/internals.md#styling).

## The commands

| Command | |
|---|---|
| `mato doc.md` | the PDF (`-o out.pdf`, `-w` to watch, `--lang en\|de`) |
| `mato html doc.md` | HTML on stdout |
| `mato fmt doc.md` | the document in a canonical form |
| `mato lint doc.md` | reports unclosed markup and other mistakes |
| `mato edit doc.md` | an editor beside a live preview (WezTerm, Alacritty) |
| `mato check` | checks fonts and hyphenation patterns |
| `mato fonts install` | installs them |

`mato help` lists the rest. Each command also exists as a program of its
own (`matogrout`, `matohtml`, `matofmt`, `matolint`, ...), for scripts.

mato is also a Rust library: `mato::topdf::Job` sets a document in your
own process, so a server keeps the fonts in memory between documents.

## How it works

mato parses the Markdown, sets the pages itself (line breaking in the
manner of Knuth and Plass, hyphenation with TeX's patterns, kerning and
ligatures from the fonts) and writes groff's intermediate output, which
its own PDF writer turns into a PDF/A file, all in one process.
[doc/internals.md](doc/internals.md) describes the parts, the fonts and
the test bench, which compares every line with what troff sets.

## Contributing

Issues and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).
The [CHANGELOG](CHANGELOG.md) lists what changed.

## Licence

mato's code is MIT, see [LICENSE](LICENSE). Two data tables from GNU
groff that mato reads at run time are GPL-3.0-or-later; the other tables
and the hyphenation patterns have permissive licences, see
[data/afm/README.md](data/afm/README.md) and
[data/hyphen/README.md](data/hyphen/README.md). The fonts mato downloads
are under the SIL Open Font License, which comes with them.
