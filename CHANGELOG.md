# Changelog

Every version is described in detail in the changelog chapter of the book
"Typesetting Without troff", which follows mato's development. This file
lists the changes that matter to users.

## 0.32.2

- A note in the right margin at the end of a line or a paragraph changes nothing around it. Until now it left an empty line there,
  and the next paragraph lost its indent (#4).
- On web pages: every labelled arrow (`\xrightarrow{…}`, `\ce{A ->[…] B}`, `\xRightarrow`, `\xmapsto` …) is as long as its words, whatever font the
  browser has for formulas. The arrow is copied along with the formula.
- Arrows on arrows, many levels deep, no longer use up all memory.

## 0.32.1

- On web pages: bonds as in `\ce{CH2=CH2}` stand close to their atoms, `+` has no more room than in the PDF, and `<=>` and `<-->` are as long
  as the words above and below them.
- In a code block, a line of nothing but spaces keeps them.

## 0.32.0

- Chemistry: `$\ce{2 H2 + O2 -> 2 H2O}$` as in mhchem and on GitHub, with charges, isotopes, bonds and arrows with words on them.
- Quantities: `\pu{9.81 m/s2}`, `\qty{9.81}{\metre\per\second\squared}`, `\num`, `\unit` and `\ang` in formulas. In running text “5 kg”, “230 V” and the like
  have a narrow space, and many more units stay with their number.
  [Chemistry and quantities](https://sschober.github.io/mato/syntax.html#chemistry-and-quantities)
- A document that does not name its language gets the one its words are in: no more English hyphenation in a German text without `lang: de`.
- A picture can be a link: `[![Caption](picture.jpg)](https://example.org)`.
- Big documents are set a fifth faster: a book of 937 pages in 1.7 seconds instead of 2.1.
- Closer to GitHub: lists below other blocks, items that begin on the next line, lines with nothing but spaces; a code block closed by
  more backticks than it was opened with, or a single backtick, no longer swallows what follows.

## 0.31.2

- The tests of `mato serve` no longer need mato's fonts; the program is that of 0.31.1.

## 0.31.1

- A quotation within another gets the marks it should have: `"a "b" c"` is “a ‘b’ c”, in German „a ‚b‘ c“, in French « a “b” c ».
- `'a'` in single marks opens with the right one, ‘a’ or ‚a‘; the `'` of `don't`, `'tis` and `the dogs' bowl` stays an apostrophe.

## 0.31.0

- `mato lsp`, a language server: Neovim, Helix, Emacs, Kate and other editors show mato's warnings as you type, complete links, citations, pictures,
  commands and meta data, and go to what they name. [How to set it up](https://sschober.github.io/mato/commands.html#mato-lsp).

## 0.30.0

- `mato serve doc.md` shows the pages in a browser and sets them again after every save, at the place where they were; `--lan` shows them on a phone or tablet, too.
  Nothing has to be installed for it. See [mato-serve](https://sschober.github.io/mato/commands.html#mato-serve).

## 0.29.0

- [Letters](https://sschober.github.io/mato/syntax.html#letters): `to: ...` in a document in the style `letter` puts the address into the window of the envelope (DIN 5008), with the sender,
  date and subject in their places and marks for folding. `mato new letter.md --style letter` writes one with today's date.
- Spanish, Italian and Dutch: `lang: es`, `it` or `nl` hyphenates, sets the quotation marks and adds words such as Tabla, Capitolo or Hoofdstuk.

## 0.28.0

- `mato new letter.md --style letter` writes a short document to begin with: a letter, slides, a book or a plain text, in English, German or French.
- A document can name [its style](https://sschober.github.io/mato/syntax.html#meta-data-block): `style: letter` at its beginning.
- `mato completions fish` (or `bash`, `zsh`) prints what the shell needs to complete commands, options and styles.
- Slips are recognized: `'//tocc' is no command (is '//toc' meant?)`, also in options, commands, style sheets and the document's `title:`, `author:`, ...
- Unknown `//` commands and missing pictures are reported once, with their line, also by `mato lint`.
- After a wrong command line, one line says what is wrong, not the whole help.
- For programs that use mato as a library: `topdf::Output::problems` has what `mato lint` reports, which went to standard error before.

## 0.27.0

- [French](https://sschober.github.io/mato/syntax.html#meta-data-block): `lang: fr` in the document, `--lang fr` or `--lang: fr` in a style sheet sets a text with French
  hyphenation, « » and the spaces before `;`, `!`, `?` and `:`, in the PDF, on web pages and in e-books. The words mato adds are French, too:
  Chapitre, Tableau, Avertissement, consulté le.
- `quotes: "«" "»"` in a style sheet sets French quotation marks.
- `--lang` takes a language with its country, too: `--lang de-AT`.

## 0.26.1

- A picture with a size of its own is no longer higher than the page or slide: it ran off it, and is made smaller now.
- The caption of a `|left` or `|right` picture that is wider than its column stays in the column, and a `|top` picture before a deck's first
  heading no longer lies on the text.

## 0.26.0

- Tables and diagrams can say [where they go](https://sschober.github.io/mato/syntax.html#numbered-figures-and-tables), as pictures do: `|top`, `|bottom`, `|page` or `|here` at the
  end of the caption, `: Prices/prices/|top`.
- A place that has no effect is reported with its line, also by `mato lint`: `|top` in columns, or `|left 80%`, which leaves no room for text.
- On web pages and in e-books a heading, a table or code begins below a picture with text beside it, as in the PDF.
- Text in columns no longer runs over a picture at the bottom of the page when one of the columns has a footnote.

## 0.25.1

- Long footnotes on slides no longer run over the text, the pictures or each other: their lines are as far apart as their size needs,
  what finds no room goes on over as many slides as it takes, and a new slide with a heading begins without the rest of the last one's.
  The same goes for footnotes longer than a page.

## 0.25.0

- [Where a picture goes](https://sschober.github.io/mato/syntax.html#images) can be said: `![Harbour|right 40%](harbour.jpg)` and `|left` let the text go on beside it, also on
  web pages and in e-books; `|here` keeps it where it is written, `|top` and `|bottom` put it at the top or the bottom of the page,
  `|page` on a page of its own. Without such a word everything stays as it was.

## 0.24.0

- [Pictures on the same line](https://sschober.github.io/mato/syntax.html#images) of the source stand side by side, as high as each other and each with its caption, in the PDF, on
  web pages and in e-books. They stood below each other. Pictures on lines of their own still do.
- `mato --image-dpi 300 doc.md`, or `--image-dpi: 300` in a style sheet, leaves photos only the pixels they need: a PDF with large
  photos becomes a fraction of its size.
- A picture shown several times is in the PDF once.
- The size of a picture may be `|50%` of the line, or have a unit: `|8cm`, `|80mm`, `|3in`, `|300px`.
- WebP and GIF pictures in the PDF.
- For programs that use mato as a library: `Job` has an `image_dpi`.

## 0.23.0

- A long text can be kept in [several files](https://sschober.github.io/mato/syntax.html#several-files): `//include chapter.md` puts one in. Numbers, links and the table of contents
  go through all of them, pictures are looked for from the file they are in, `mato lint` names the file a mistake is in, and `-w` watches
  them all.
- A row of very many `*` or `_` no longer takes seconds: 100,000 of them 0.2 instead of 5.7.
- For programs that use mato as a library: `Diagnostic` has a `file`, `lint::check_tree` and `check_citations` take `Texts`, and `Parser::parse_file`
  reads a text with the files it includes.

## 0.22.4

- `[there](#name)` to a formula with `\label{name}` was reported as a link to an unknown anchor where the text had no figure or table
  with a name. The link itself worked.
- Again a little faster: the text is no longer read a second time for the names of its figures, and the memory is left to the
  system at the end. For programs that use mato as a library, that is `Job::last`.

## 0.22.3

- Faster again, most of all with a table of contents, an index or references to pages. mato sets such a text twice, until its page
  numbers are right, and now keeps the line breaks of the paragraphs that stay the same. Words that come again are not
  put together from their letters again. The PDFs are the same to the byte, but for the version in them.

## 0.22.2

- A third faster with long documents, and with a quarter less memory: the search for the line breaks leaves out lines that cannot
  fit, a word's hyphenation points are looked up once, and from 16 pages on the pages are compressed on up to four cores. The PDFs
  are the same to the byte.

## 0.22.1

- The programs to download are a fifth smaller, and quicker with long documents: they are optimized as a whole. To build one like
  that yourself: `cargo build --profile dist`, which takes some minutes.
- They no longer contain the paths of the computer they were built on.

## 0.22.0

- Formulas can do much more of what LaTeX and amsmath can. See [formulas](https://sschober.github.io/mato/syntax.html#formulas).
  - Commands of your own: `\newcommand`, `\def` and `\DeclareMathOperator` hold from where they stand to the end of the document.
  - `\boxed`, `\cancel`, `\color`, `\phantom`, `\substack`, `\xrightarrow`, `\choose`, `\tbinom`, `\genfrac`, `\mathrel`, `\hspace`, and
    some 200 more signs, nearly all of amssymb.
  - `multline`, `alignedat`, `rcases`, `dcases`, `smallmatrix`, `\intertext`, and lines in tables (`{l|r}`, `\hline`, `\cline`).
  - Lines of `align` have numbers of their own with `\label{name}`, or what `\tag{…}` says.
- A formula that is wider than the text goes on in the next line, before a relation or a plus, where it became very small.
- Some things in formulas were wrong without a warning: `\\[20pt]` added no space, the lines of `{l|r}` were missing, `[c|c]` after
  `\begin{pmatrix}` was printed, `\text{if $x$}` had the dollar signs in it, `\textbf` was not bold. On web pages columns that
  are set to the right were on the left in Chrome.
- Formulas are read once instead of twice, so documents full of them are done a little sooner. Nothing changes for others.

## 0.21.2

- SVG and PDF pictures without a size are as large as they say themselves, at most as wide as the line. They were squeezed into
  100x100 points. `![…|200x](…)` and `|x120` give one side and keep the proportions.
- The [benchmarks](https://sschober.github.io/mato/benchmarks.html) compare mato with Pandoc, too.

## 0.21.1

- The text of an alert may begin behind its name, `> [!NOTE] Like this.` GitHub still wants it on the next line.
- mato reports an alert without the `>` before it or before its text, which came out as plain text in silence.

## 0.21.0

- Alerts as on GitHub: a quotation that begins with `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]` gets a title
  and a bar in a color of its own, in the PDF, on web pages and in e-books. In German documents the titles are German.
  `--alert-note: #0F6A8F` and the like in the style sheet change the colors. See [alerts](docs/syntax.md#alerts).
- `lang: de` in the block at the start of a document sets its language. Before, only the style sheet and `--lang` did, and mato
  passed over it in silence. It says so now when it does not know the language.
- Code, formulas and tables in a quotation are set in as far as its text.

## 0.20.1

The first version to download since 0.17.0; what 0.18.0 to 0.20.0 brought is in the [changelog](https://github.com/sschober/mato/blob/main/CHANGELOG.md).

- PDFs are accessible: they say what is a heading, a paragraph, a list, a table with its heads, a picture with its
  description, a note or a link, in the order of reading, and in which language the text is. Screen readers use that, and so do
  programs that take the text out of a PDF. The words have their spaces between them, also the indentation of code. The PDFs are
  PDF/A-2a now, checked with veraPDF. Nothing looks different. See [accessibility](https://sschober.github.io/mato/accessibility.html).
- `mato epub book.md` writes the document as an e-book (EPUB 3): a chapter for each `#` heading, a table of contents, links between
  the chapters, notes that readers show in a window, pictures and diagrams, and a `cover` from the block at the start.
- Formulas: `$E = mc^2$` in the line and `$$…$$` on a line of its own, written as in LaTeX, with fractions, roots, sums, matrices,
  brackets that grow and other alphabets. The PDF sets them by the rules of the TeXbook in STIX Two Math, which
  `mato fonts install` now gets as well (run it once more after the update), or the font that `--math-font` in the style sheet names; web pages and e-books have them as MathML. `$$…$$/name/` numbers a formula, and
  `[equation (#)](#name)` refers to it. See [formulas](https://sschober.github.io/mato/syntax.html#formulas).
- Lines of code can have numbers: ```` ```rust {numbers} ````, or from 40 on with `{numbers=40}`. They are not copied with the code.
- Cells of a table can go over several columns (`| both ||`) or rows (`^^` under a cell). An empty cell now needs a space
  between its bars.
- BibTeX is one of the languages whose code has colors.
- The documentation has a page with all [commands](https://sschober.github.io/mato/commands.html) and their options, the text of the man pages.
- A document without a `title` has its first heading as the title in the PDF's properties.
- Markdown is one of the languages whose code has colors, with mato's own marks: ```` ```markdown ````.

## 0.20.0

- Code in colors, in the PDF and on web pages: when a code block names its language, keywords, strings, comments and numbers have
  colors of their own. Rust, Python, JavaScript, TypeScript, Java, C, C++, Go, shell, SQL, JSON, YAML, TOML, HTML, XML, CSS and diffs.
  Style sheets set them with `pre .keyword { color: … }` and the like, or turn them off with `--code-colors: none`.
- Lines of code can stand out: ```` ```rust {2,5-7} ```` puts a colored ground behind them.
- `mato fonts` lists the font families, by the names a style sheet uses, with their faces, and
  says which others mato knows. `mato fonts list` and `mato styles list` do the same as without `list`.
- `mato man doc.md` writes a document as a man page. `mato man install` installs a page about mato and one
  about each of its commands; their sources are in [docs/man](docs/man).
- More of Markdown is read as [CommonMark](docs/syntax.md#commonmark) has it: code between four or more backticks, which
  may hold lines of three; headings that end in `#`; `\.` and the like on web pages; backslashes and `<>` in a link's address.
  A `[` whose `]` is in code no longer takes the rest of the document with it.
- Links as in CommonMark: a title shows on web pages when the pointer is on the link, a link's text may hold brackets
  or an image, a definition may take several lines, and addresses are written with `%20` and the like where they need it.
- An image's path may be defined elsewhere, `![caption][name]`, as a link's address may; its title shows on web pages.
- A `*` in a link or in `<https://…>` no longer pairs with one outside it; `>` and `---` may stand up to three spaces further in.
- Lists may be indented with tabs, and a tab may follow an item's mark; a tab goes to the next column divisible by four.
- A list below a line of text may be indented by up to three spaces. Before, a list four spaces inside an item was text when
  a paragraph followed in that item.
- On web pages the text after a heading, a rule, a list or code is a paragraph of its own.
- All names of characters that HTML has, such as `&hearts;`, and headings underlined with a single `=` or `-`.
- Narrow columns: a line's gaps weigh the more the wider they are, however wide; before, all very wide ones were the same to mato.
- A line may end after a dash typed as `—`, as after `---`, and the words beside it are hyphenated.
- An image in a link, `[![a](b.png)](address)`, shows in the PDF.
- `C:\Users` keeps its backslash in the PDF.
- `mato check` only checks: of the fonts beyond the default ones it names those that are broken.

## 0.19.0

- A table with a number that does not fit on its page moves to the top of the next one, and the
  text goes on in its place, as with pictures. Pictures and tables keep their order, and no
  gap stays where they were.
- No line of a paragraph stands alone at the end of a page or the top of the next.
  `p { orphans: 1; widows: 1; }` turns that off. Pages can end in other places than before.
- `//figures` and `//tables` are lists of the numbered figures and tables with their pages. See
  [the syntax reference](docs/syntax.md#contents-and-page-numbers).
- `string(chapter)` and `string(section)` in a margin box put the current heading at
  the top or the foot of the page. See [the style reference](docs/style.md#page-numbers-headers-and-footers).
- What stands at the top of the page is a line further from the text.
- A footnote stands on the page of its mark, also when its paragraph began on the page before.
- The large pale letter of a chapter mark is below pictures, no longer above them.

## 0.18.0

- Chapters and sections can have numbers: `--numbering: chapters` in the style sheet sets
  “Chapter 1” above a heading, 1.1 before those below it, and counts figures as 1.1; with
  `sections` it is 1, 1.1. The table of contents has them too, and `[section #](#name)`
  refers to them. See [the syntax reference](docs/syntax.md#numbered-chapters-and-sections).
- Justified text is more even: a line may be set a little tighter, and its letters give
  up to two percent before its spaces do. A novel has a quarter as many wide
  lines and half as many hyphens. Paragraphs can break in other places than before.
- Footnotes on a page with columns stand in their order: those of the text above the
  columns come first.
- A long footnote in columns that begin low on a page no longer runs over the text,
  nor does a line of text over the caption of a picture that fills a page.
- The PDF of a long text is half as big: the letters of a line are placed relative to each
  other, not one by one.
- A chapter mark (`>>(1)`) above a heading that begins a new page stands on that page, no
  longer on the one before.

## 0.17.0

- Columns: `//columns 2` sets what follows in two columns, `//columns 1` goes back to
  one, and `body { columns: 2; }` in the style sheet does it for the whole text. See
  [the syntax reference](docs/syntax.md#columns).
- An index has two columns (`.index { columns: 1; }` for one), and a term stays
  with the first one below it.

## 0.16.0

- An index: `#(term)` marks a term, `#(text = term > below it)` one under
  another name or below another term, and `//index` lists them with their pages,
  on a web page with their sections. See
  [the syntax reference](docs/syntax.md#index).
- `mato -w` and `mato html -w` also follow the style sheet and the sheets it
  imports.
- Web pages load nothing from elsewhere any more. The script that breaks the
  lines of whole paragraphs comes from a public server; `mato html --justif`
  asks for it.
- The programs for Linux are published without waiting for those for the Mac.

## 0.15.2

- The downloads contain the licences of the libraries in the program.

## 0.15.1

- `mato -w` sets the document again when its `.bib` file changes, too, and no longer
  misses programs that save by putting a new file in the place of the old one.
- Margin notes on web pages keep the place a style sheet gives them in windows less
  than 1100 pixels wide.

## 0.15.0

- **Sources in notes:** `--citations: footnotes` in a style sheet puts the works
  cited at the foot of the page, `margin-notes` beside the text. Without a
  `//bibliography` the first note on a work names it in full. See
  [docs/syntax.md](docs/syntax.md#sources-in-notes).
- Code has as much space below it as above.
- Code, a picture, a diagram or a quotation right below a heading has one blank line
  above it, not two.
- Margin notes are to be seen on web pages; they were cut off at the text's edge.
- For programs that link mato: `citations`, one of `config::Citations`, takes the
  place of `numbered_citations` in `Config` and `css::Setup`, and
  `lint::check_citations` asks whether the works stand in notes.

## 0.14.0

- **Missing characters** come from another font of the system instead of being left
  out: emoji (in color), arrows, Greek, Cyrillic, Chinese and Japanese. See
  [docs/syntax.md](docs/syntax.md#characters-the-font-does-not-have).
- **Long lines of code** go on in the next line instead of off the page.
- German web pages have German quotation marks, „so“, as the PDF does.
- A line with thousands of citations or bare addresses no longer takes seconds.
- Tables have as much space below them as above, and stand closer to a heading
  right above them.
- mato builds on Linux on ARM, too.
- Warnings say when a picture's file is not there, and name all characters a font
  does not have in one line.
- For programs that link mato: `PGlyph` has the new field `text`, `Config`
  `german_quotes`, `Font` `pictures`.

## 0.13.0

- **Numbered figures and tables:** `![A page/page/](page.svg)` is “Figure 1: A page”,
  and `[figure #](#page)` refers to it by its number. A paragraph `: Prices/prices/`
  below a table is its caption, “Table 1: Prices”; below a diagram, the diagram's.
  See [docs/syntax.md](docs/syntax.md#numbered-figures-and-tables).
- Long captions go on in a second line, and a line end in the source of a caption
  is a space (the words on both sides ran together).
- For programs that link mato: `Tree` has the new variant `Figure`.

## 0.12.0

- **Table of contents:** `//toc` lists the headings that follow it with their page
  numbers, each a link; `//toc 2` only two levels of them.
- **Page numbers in links:** `[page #](#name)` becomes “page 12”. On a web page
  the link names the heading instead.
- For programs that link mato: `Tree` has the new variants `PageNumber` and `Toc`.

## 0.11.0

- **Fewer styles:** `classic`, `book`, `modern`, `letter` and `slides`. `notes`,
  `swiss`, `technical` and `editorial` are gone, being too much like the others;
  mato names the nearest one to whoever asks for them. `@import "diary"` still
  works, but is no longer listed.
- `mato fonts install` no longer downloads Inter and IBM Plex Serif, which no
  style uses now. Installed ones stay, and those of the system are still found.
- The tutorial on the documentation site has the head and foot of the other
  pages.

## 0.10.0

- **Citations and a bibliography:** `[@knuth1981, p. 3]` or `@knuth1981` cites a
  work from a `.bib` file (`bibliography: books.bib` in the meta data, or
  `references.bib` next to the document), `//bibliography` lists the works
  cited. By author and year, or numbered with `--citations: numbers` in the style
  sheet; in English and German; in the PDF and on the web page. See
  [docs/syntax.md](docs/syntax.md#citations-and-bibliography).
- `\@` is the sign on web pages, too.
- For programs that use the library: `create_html_chain` takes the `Config`.

## 0.9.0

- Every heading has an anchor, made of its text as on GitHub: `[there](#where-to-go)`
  finds `## Where to go`, in the PDF and on the web page. `## Where to go/where/`
  still gives it a name of your own instead.
- A link may name its anchor as a browser writes it (`#%C3%BCber-uns`).

## 0.8.0

- Lists as on GitHub: an item may hold several paragraphs, quotations, code and
  lists, all indented under its text; blank lines between items leave one list;
  the last lines of an item's paragraph need no indent; an item may be empty.
- A number other than 1 at the start of a line within an item (`2008. Then`) is
  text.
- Code in a list item stands under the item's text.

## 0.7.0

- **`*text*` is italic**, as everywhere in Markdown; it was bold. Bold is
  `**text**`.
- `*` and `_` follow the rules of CommonMark: `**bold with *italics* in it**`
  nests, `5 * 3` is no mark, and within a word only the star counts
  (`un*frei*willig`; `snake_case` is text).
- Web pages: an address with `&` in it was escaped twice, so the link was wrong.
- A picture may have a title: `![caption](path "title")`.

- A new README, logo and documentation site, and the
  [showcase](docs/showcase.md) with a picture of every feature.

## 0.6.1

- Web pages: a note in the left margin keeps its code, italics and links, and
  a note on either side may hold figures and small caps.

## 0.6.0

- `####`, `#####` and `######` are headings, as in Markdown. **`####` was a note
  in the left margin:** write `<(…)` for that.
- `#tag` without a space and seven or more `#` are text.

## 0.5.0

- `<(…)` is a note in the left margin, the counterpart of `>(…)`: beside the
  first line of the paragraph it is in, also from a line of its own above it.
  `####` still does the same.
- Web pages: the text after a quotation is a paragraph of its own.

## 0.4.1

- `mato fmt` took a line of text that starts with a number (`2008. Then`) for a
  list item and filled the paragraph in two parts.

## 0.4.0

- Nearly all of GitHub's Markdown: numbered lists and task lists, `+` lists, lists
  of one kind in another, quotations, tables, rules, underlined headings, `~~~`
  blocks, `~~struck~~`, `__bold__`, `***both***`, line breaks (two spaces, `\`,
  `<br>`), `\*` escapes, `&copy;` entities, bare and `<…>` addresses, links and
  footnotes defined elsewhere (`[text][name]`, `[^1]`), comments, marks in headings.
  docs/syntax.md lists the few differences.

- PNG and JPEG pictures in the PDF, photos turned upright.

- `mato fmt` keeps tables, quotations and the like as they were written.

- Changed: a `---` line that starts no meta data is a rule (or makes the line
  above it a heading), no longer an em dash. `#` starts a heading only at the
  start of a line. An underscore within a word is text.

## 0.3.2

- The style `slides` has color: a slanted title slide, section slides for
  headings with nothing below them, an accent stripe, dark code blocks, all in
  Roboto Condensed. Three named colors change it as a whole.

- New in style sheets: `background` for pages (colors and hard-edged
  `linear-gradient`s), `color` for `body`, `pre` and `li::marker`, `background`
  for `pre`, `.section-page`.

- `mato fonts install` also installs Roboto Condensed (from an archive of 29 MB);
  run it once after updating.

## 0.3.1

- **Slides:** `mato --style slides talk.md`, 16:9, with a title slide and a new
  slide at every `#`.

- New in style sheets, for slides and for everything else: `break-before: page`
  for headings, headers, footers and page numbers in the margin boxes of
  `@page` (`@bottom-right { content: counter(page); }`), `.title-page`,
  and `img { width; max-height }` for diagrams and images without a size.

- Fixed: `mato html --style NAME` took only the language from the style.
  `mato fmt` no longer writes `|100x100` into images without a size.

## 0.3.0

mato stands on its own now: nothing of groff is left in it, neither its file
formats nor its macros nor any GPL-licensed data. The pages come out as before.

- **Style sheets.** The page setup is CSS: `style.css` instead of
  `preamble.mom`, for the PDF and the HTML page alike, with
  `@import "modern"` for the built-in styles and a warning with the line
  number for what mato does not know. See [docs/style.md](docs/style.md).
  `preamble.mom` is still read; `mato styles convert preamble.mom >
  style.css` makes a style sheet of it.

- **One program.** `mato` with its commands replaces `matogrout`, `matohtml`,
  `matofmt`, `matolint`, `matoedit`, `matofont` and `matochk`. `matogro` (groff
  source) and `matogropdf` are gone. `cargo install --force` removes the old
  programs.

- **Commands in the text** have names: `//pagebreak`, `//space N`, `//keep N`.
  The old ones (`.NEWPAGE`, `.SP`, `.ne` ...) still work.

- **Fonts** are kept in mato's own format in `~/.local/share/mato/fonts`: run
  `mato fonts install` once after updating. The old `devpdf` directory next to
  it is no longer used.

- Gone: the document types `CHAPTER` and `SLIDES`, which only the groff output
  knew.

- Fixed: a word longer than ten lines spoiled its whole paragraph; images
  nested in captions took exponential time in HTML; `\%` and other escapes
  showed up in HTML; an unreadable SVG ended the run, now it gives a warning;
  backslashes disappeared from `code` within the text;
  `mato fmt` dropped a `doctype` line.

- In the swiss style, figures are Inter's plain ones: the font has no
  old-style figures.

## 0.2.72


- `mato fonts install` also downloads Inter (a release archive, taken
  apart with `unzip`); the swiss style uses it. Fonts with another number
  of units to the em than 1000 (Inter: 2048) were set twice as wide;
  their metrics are scaled now. A list right below a heading no longer
  has a blank line before it.

- Nine page styles built in: classic, book, diary, modern, swiss,
  technical, editorial, letter, notes. `mato --style NAME doc.md`;
  `mato styles` lists them, `mato styles show NAME` prints one,
  `mato styles samples DIR` sets a sample page in each. A
  `preamble.mom` can start from one with `.STYLE NAME`.

- New in the preamble, for modern page styles: flush left text
  (`.QUAD LEFT`, broken by Knuth-Plass with a cost for a good rag and
  dearer hyphens), space between paragraphs (`.PARA_SPACE`), and for
  headings `FAMILY`, `COLOR`, `SPACE_BEFORE`, `SPACE_AFTER` and
  `RULE`/`NO_RULE`; a heading too large for the baseline grid takes as
  many grid lines as it needs. Margin notes are never wider than their
  margin.

- Ligatures that come from a font's own OpenType features under a
  Unicode sequence name (ff, ft, Th as `u0066_0066`, ...) were left out
  of the PDF: "Stoffwechsel" came out as "Sto wechsel". The PDF writer
  now finds them. The binary cache format is bumped, so old caches are
  rebuilt.

- `mato::afm` (font descriptions from font metrics) is written anew from
  groff's documentation and checked against the old version's output
  (2,640 fonts and option sets, byte for byte the same descriptions), so
  that all of mato's code is MIT. Only some warnings about glyphs sharing
  a Unicode name differ.

- `mato fonts install` downloads the free fonts it does not find on the
  system (Alegreya, IBM Plex Sans/Serif/Mono, Source Serif 4, Grenze
  Gotisch; pinned versions, SHA-256 checked, licence file alongside) into
  the data directory's `sources/`. `--no-download` turns it off.
- `mato`'s default layout sets code in IBM Plex Mono (Iosevka is not
  downloaded); `mato check` checks that layout's fonts.
- Fixed: a ligature the font keeps above code 255 (IBM Plex's `fi`) came
  out as the glyph StandardEncoding has at that name's code (`®`).
- The compiled-in placeholder PDF of `mato edit` no longer embeds a
  subset of Minion Pro.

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
