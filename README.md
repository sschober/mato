<p align="center"><img src="assets/logo.svg" alt="mato" width="300"></p>

**mato turns Markdown into PDFs that look like pages of a book.** It is one
program, needs neither TeX nor a browser, and sets a page in a few
milliseconds.

![A Markdown text, and beside it the page mato makes of it](assets/hero.png)

The first word gets its large initial from the `%`, the footnote is written
where it belongs, and so is the note in the margin. The rest is ordinary
Markdown.

## Install

Take the program for your computer from the [latest
release](https://github.com/sschober/mato/releases/latest):

| Computer | File |
|---|---|
| Mac with an Apple chip | `mato-aarch64-apple-darwin.tar.gz` |
| Mac with an Intel chip | `mato-x86_64-apple-darwin.tar.gz` |
| Linux, x86-64 | `mato-x86_64-unknown-linux-musl.tar.gz` |
| Linux, ARM64 | `mato-aarch64-unknown-linux-musl.tar.gz` |

In a terminal, on Linux (for ARM64 with that file's name):

```sh
curl -LO https://github.com/sschober/mato/releases/latest/download/mato-x86_64-unknown-linux-musl.tar.gz
tar -xzf mato-x86_64-unknown-linux-musl.tar.gz
sudo mkdir -p /usr/local/bin
sudo mv mato-x86_64-unknown-linux-musl/mato /usr/local/bin/
```

On a Mac with an Apple chip:

```sh
curl -LO https://github.com/sschober/mato/releases/latest/download/mato-aarch64-apple-darwin.tar.gz
tar -xzf mato-aarch64-apple-darwin.tar.gz
sudo mkdir -p /usr/local/bin
sudo mv mato-aarch64-apple-darwin/mato /usr/local/bin/
```

The programs for the Mac can follow a new version days later. While the latest
release has none, or whenever you like, build mato yourself with [Rust](https://rustup.rs):

```sh
cargo install --git https://github.com/sschober/mato matoset
```

Then

```sh
mato fonts install
mato hello.md
```

The first line fetches the free fonts mato's styles use (with `curl` and
`unzip`), the second writes `hello.pdf`. With `mato -w hello.md` the PDF follows
every time you save the text or its style sheet.

## Write

Headings, lists, tables, quotations, links, pictures and code are written as on
GitHub. For the page there is more:

| You write | You get |
|---|---|
| `word^(Like this.)` | a footnote |
| `>(like this)` or `<(like this)` | a note in the right or left margin |
| `%A paragraph` | a large initial |
| `{Small Caps}` | small capitals |
| a code block in the language `pikchr` | a diagram |
| `[page #](#name)` | the number of the page a heading is on |
| `//toc` | a table of contents |
| `![A page/page/](page.svg)` | a numbered figure, “Figure 1: A page” |
| `: Prices/prices/` below a table | its caption, “Table 1: Prices” |
| `[figure #](#page)` | the number of a figure or table |
| `[@knuth1981, p. 3]` | a citation, from a `.bib` file |
| `//bibliography` | the list of works cited |
| `$E = mc^2$`, `$$…$$` | a formula, in the line or on one of its own |
| `#(line)`, `#(spaces = word space)` | a term for the index |
| `//index` | the index, with page numbers |
| `> [!NOTE]` | a note, tip or warning that stands out, as on GitHub |
| `//columns 2` | what follows in two columns, until `//columns 1` |

- All of this is on the [documentation pages](https://sschober.github.io/mato/), too, with
  [typography](https://sschober.github.io/mato/typography.html) and
  [speed](https://sschober.github.io/mato/benchmarks.html) compared with LaTeX, Typst, groff and Pandoc,
  and what screen readers find in the PDFs ([accessibility](https://sschober.github.io/mato/accessibility.html)).
- The [tutorial](docs/tutorial/tutorial.md) leads from a first document to a full
  page; here it is [as mato sets it](docs/tutorial/tutorial.pdf).
- The [showcase](docs/showcase.md) has a picture of every feature.
- The [markup reference](docs/syntax.md) has the exact rules.

## Choose a style

`mato --style modern doc.md` sets the text in one of four styles:

![The styles classic, book, modern and letter](assets/styles.png)

`mato --style slides talk.md` makes slides of it, a new one at every heading:

![Six slides set by mato](assets/slides.png)

For a page of your own, put a `style.css` next to the text. It starts from a
style and says what is different:

```css
@import "book";

@page { size: A5; margin: 2cm; }
body  { font: 11pt/15pt Alegreya; }
h2    { color: #D3321D; }
```

The [style sheet reference](docs/style.md) lists everything it can set. The same
sheet dresses the web page that `mato html doc.md` writes.

## Everything else

mato does more than write PDFs. Each task has a command of its own:

| Command | What it does |
|---|---|
| `mato doc.md` | writes the PDF; `-o` names it, `--lang de` sets it in German (also `fr`, `es`, `it`, `nl`) |
| `mato html doc.md` | writes a web page |
| `mato epub doc.md` | writes an e-book |
| `mato lint doc.md` | finds unclosed markup and other mistakes |
| `mato fmt doc.md` | puts the source in order |
| `mato serve doc.md` | shows the pages in a browser, and again after every save; `--lan` for a phone or tablet |
| `mato lsp` | warnings, suggestions and links in your editor: Neovim, Helix, Emacs, Kate and others, [set up like this](docs/man/mato-lsp.md) |
| `mato edit doc.md` | opens an editor beside a live preview |
| `mato styles` | lists the styles |
| `mato fonts` | lists the fonts |
| `mato man doc.md` | writes a man page; `mato man install` installs mato's own |
| `mato check` | says whether everything is installed and in order |

`mato help` has the details, and after `mato man install` so has `man mato`. mato is also a Rust library: `mato::topdf::Job`
sets documents in your own program.

How it works inside is in [doc/internals.md](doc/internals.md), what changed in
the [changelog](CHANGELOG.md). Issues and pull requests are welcome;
[CONTRIBUTING.md](CONTRIBUTING.md) says how to run the tests.

## A hobby

mato is my private hobby project. I write it in my spare time, and this GitHub
account is a private one, too.

## Licence

[MIT](LICENSE). The [hyphenation patterns](data/hyphen/README.md) have permissive
licences of their own, and the fonts are under the SIL Open Font License. The
licences of the libraries in the program come with each download, in
`THIRD-PARTY-LICENSES.txt`.
