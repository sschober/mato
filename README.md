<p align="center"><img src="assets/logo.svg" alt="mato" width="120"></p>

# mato

**mato typesets Markdown into beautiful PDFs, by itself.** It breaks
paragraphs as a whole (as TeX does), hyphenates, kerns, sets old-style
figures, footnotes, notes in the margin and large initials, and writes
the PDF. There is no TeX and no browser engine underneath: a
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
[Inter](https://github.com/rsms/inter),
[Roboto Condensed](https://github.com/googlefonts/roboto-3-classic) and
[Grenze Gotisch](https://fonts.google.com/specimen/Grenze+Gotisch), all under
the SIL Open Font License), pinned to fixed versions and checked by SHA-256,
and makes mato's font files from them. Fonts already installed on your system
are used instead; `--no-download` uses only those. It needs `curl` and
`unzip` (Inter and Roboto come as archives), which Linux and macOS have.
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

mato comes with nine page styles, and one for slides. `mato styles` lists them; pick one with
`mato --style modern doc.md`:

![The nine styles: classic, book, diary, modern, swiss, technical, editorial, letter, notes](assets/styles.png)

`mato styles samples DIR` sets a sample page in each style.

`mato --style slides talk.md` makes slides: a title slide from the document's
`title` and `author`, then a new one at every `#`. Three colors in your own
style sheet change them all.

![Slides set by mato](assets/slides.png)

## Page setup

The page, fonts, sizes, headings and colours are a style sheet, a small part
of CSS. Put a `style.css` next to your document (or into `~/.config/mato/`):

```css
@import "modern";                      /* start from a built-in style */

:root { --lang: de; --accent: #127CA6; }

@page { size: A5; margin: 2cm; }

body { font: 11pt/15pt Alegreya; }
h2   { color: var(--accent); }
```

The same sheet dresses the HTML page. [docs/style.md](docs/style.md) lists
everything it can set; whatever mato does not know, it says so with the
line. Without a style sheet, mato sets an A4 page in Alegreya 11 pt with English
hyphenation; `--lang de` switches to German hyphenation and quotes.

## The commands

| Command | |
|---|---|
| `mato doc.md` | the PDF (`-o out.pdf`, `-w` to watch, `--lang en\|de`) |
| `mato html doc.md` | HTML on stdout |
| `mato fmt doc.md` | the document in a canonical form |
| `mato lint doc.md` | reports unclosed markup and other mistakes |
| `mato edit doc.md` | an editor beside a live preview (WezTerm, Alacritty) |
| `mato styles` | lists the page styles; `show NAME` prints one |
| `mato check` | checks fonts and hyphenation patterns |
| `mato fonts install` | installs them |

`mato help` says more.

mato is also a Rust library: `mato::topdf::Job` sets a document in your
own process, so a server keeps the fonts in memory between documents.

## How it works

mato parses the Markdown into a tree, sets the pages (line breaking in the
manner of Knuth and Plass, hyphenation with TeX's patterns, kerning and
ligatures from the fonts) and writes them as a PDF/A file, all in one
process. [doc/internals.md](doc/internals.md) describes the parts, the fonts
and the tests.

## Contributing

Issues and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).
The [CHANGELOG](CHANGELOG.md) lists what changed.

## Licence

mato is MIT, see [LICENSE](LICENSE). The hyphenation patterns that come with it
have permissive licences of their own, see
[data/hyphen/README.md](data/hyphen/README.md). The fonts mato downloads are
under the SIL Open Font License, which comes with them.
