<p align="center"><img src="assets/logo.svg" alt="mato" width="300"></p>

**mato turns Markdown into PDFs that look like pages of a book.** It is one
program, needs neither TeX nor a browser, and sets a page in a few
milliseconds.

![A Markdown text, and beside it the page mato makes of it](assets/hero.png)

The first word gets its large initial from the `%`, the footnote is written
where it belongs, and so is the note in the margin. The rest is ordinary
Markdown.

## Install

You need [Rust](https://rustup.rs), `curl` and `unzip`.

```sh
cargo install --git https://github.com/sschober/mato matoset
mato fonts install
mato hello.md
```

The first line installs the command `mato`, the second fetches the free fonts
its styles use, and the third writes `hello.pdf`. With `mato -w hello.md` the
PDF follows every time you save.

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

| Command | |
|---|---|
| `mato doc.md` | writes the PDF; `-o` names it, `--lang de` sets it in German |
| `mato html doc.md` | writes a web page |
| `mato lint doc.md` | finds unclosed markup and other mistakes |
| `mato fmt doc.md` | puts the source in order |
| `mato edit doc.md` | opens an editor beside a live preview |
| `mato styles` | lists the styles |
| `mato check` | says whether the fonts are there |

`mato help` has the details. mato is also a Rust library: `mato::topdf::Job`
sets documents in your own program.

How it works inside is in [doc/internals.md](doc/internals.md), what changed in
the [changelog](CHANGELOG.md). Issues and pull requests are welcome;
[CONTRIBUTING.md](CONTRIBUTING.md) says how to run the tests.

## Licence

[MIT](LICENSE). The [hyphenation patterns](data/hyphen/README.md) have permissive
licences of their own, and the fonts are under the SIL Open Font License.
