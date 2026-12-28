# mato syntax reference

mato reads Markdown, with some marks of its own: footnotes, margin notes, drop caps,
chapter marks, small caps and `//` commands. This page lists every
construct, what it becomes in the PDF (`mato doc.md`) and, where that
differs, in the HTML page (`mato html doc.md`). How it all looks is the
matter of the [style sheet](style.md).

`mato lint FILE…` checks a file without setting it.

## Compared with Markdown

Nearly everything in GitHub's Markdown works. These marks mean something else in
mato, or nothing:

| Markdown | in mato |
|---|---|
| code by indentation | not known: put it between lines of three backticks or `~~~` |
| HTML | text, but for `<br>` and `<!-- comments -->` |
| pictures | PNG, JPEG, WebP, GIF, SVG and PDF in the PDF, no web addresses |

mato has besides: footnotes and margin notes where they are written, drop caps,
small caps, chapter marks, heading anchors, citations, Pikchr diagrams and `//` commands.

### CommonMark

[CommonMark](https://spec.commonmark.org/0.31.2/) is the exact description of Markdown, with 652 examples. mato reads
476 of them as described, 73 %. Full marks are not the aim: two in five of the others are examples of
HTML and of code by indentation, which mato leaves out on purpose.

| Examples of | read as described |
|---|---|
| paragraphs, text and line breaks | 28 of 31 |
| emphasis | 129 of 132 |
| code in a line and in blocks | 48 of 51 |
| headings with `#` | 17 of 18 |
| headings underlined, and rules | 36 of 46 |
| lists | 50 of 74 |
| quotations | 16 of 25 |
| links, addresses and their definitions | 113 of 136 |
| backslashes and names of characters such as `&copy;` | 19 of 30 |
| images | 3 of 22 |
| HTML, code by indentation, tabs | 17 of 87 |

The examples test the corners of each rule rather than what is common. What is not read as described, outside of HTML and indented code, is mostly this:

- An address with spaces in it is taken as one: `[text](my file.pdf)` is a link.
- An image is a figure in mato, and its description the caption below it, where the examples have the bare image. With a figure
  taken as the image it holds, 22 more examples would count, 498 in all, and every one about images.
- A quotation goes on only in lines that start with `>`, and an underlined heading is one line.
- `\-`, `\~` and `\%` mean something in mato.

Compared is the web page that `mato html` makes, with its quotation marks and dashes counted as plain ones; the
[script](https://github.com/sschober/mato/blob/main/docs/benchmarks/commonmark.py) shows how.

## Blocks

A document is made of blocks: paragraphs, headings, lists, pictures and so on. A blank line usually separates one from the next.

### Paragraphs and line breaks

A blank line starts a new paragraph. A single line break inside a
paragraph is only where the source was wrapped, and the text keeps flowing.
A blank line directly before a heading starts no extra paragraph.

### Headings

A heading starts with one to six `#` signs and a space. The more signs, the lower its level:

```markdown
# Level one
## Level two
### Level three
#### Level four
```

| Source | Result |
|---|---|
| `#` | heading 1, in the default style with a rule under it |
| `##` | heading 2 |
| `###` | heading 3 |
| `####`, `#####`, `######` | headings 4 to 6: they look like heading 3 in the PDF, and are nested deeper in its bookmarks |

A line underlined with `===` or `---` (three or more) is a heading 1 or 2, too.

A heading that directly follows another heading gets no extra space
between them.

**Anchors.** Every heading is a target for internal links. Its anchor is its text
as on GitHub: in lower case, a hyphen for each space, without punctuation.
`[there](#where-to-go)` leads to `## Where to go`. When several headings have the
same text, the second is `#notes-1`, the third `#notes-2`.

`# Title/name/` gives the heading the anchor `name` instead, which stays when
the text changes. The name has no spaces. Only a trailing `/name/` counts
as an anchor, so `### CI / CD` is a plain heading with a slash in it.

**Bookmarks.** In the PDF every heading
is a bookmark, nested by level, and the PDF opens with the
bookmarks shown.

### Lists

Lists have bullets or numbers, can hold further lists, and can have boxes to tick:

```markdown
- first item
  continued on an indented line
  - nested item (two more spaces)
- second item
```

```markdown
1. first step
2. second step
   - with a detail
3. third step

- [x] done
- [ ] to do
```

An item starts with `- `, `* ` or `+ `, or with a number and `.` or `)`. A list
counts on from its first number. An item indented by two or more spaces, or by a tab, is in
the one above it. The lines below an item go on with its paragraph, indented or
not, until a blank line or another block. Blank lines between items set them
apart; it is still one list.

After a blank line, everything indented to the item's text belongs to the item:
paragraphs, quotations, code between backticks, lists.

```markdown
1. Pack

   Boots, a map, and something to eat.

2. Climb
```

A line within a paragraph that happens to start with a number (`2008. Then`)
stays text: a numbered list starts after a blank line, or with `1.` and `2.`
below each other.

### Quotations

A quotation is set apart from the text around it. Each of its lines starts with `>`:

```markdown
> Quoted text, indented on both sides.
>
> - it may hold lists, headings and
> > further quotations
```

#### Alerts

A quotation whose first line is `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]` stands out from the text,
as on GitHub:

```markdown
> [!WARNING]
> Do not open the oven in the first twenty minutes.
```

It gets a title and a bar in a color of its own. In a German document the titles are Hinweis, Tipp, Wichtig, Warnung and
Vorsicht, in a French one Note, Astuce, Important, Avertissement and Attention. The name may be in capitals or not, and the text may begin behind it, `> [!WARNING] Do not open …`; GitHub shows an
alert only if the name stands alone on its line. With another name, or without text, it stays a quotation. If the `>` is
missing, mato says so. The [style sheet](style.md#colors-of-alerts) can change the colors.

### Tables

A table is written with bars between its columns and a line of hyphens under its head:

```markdown
| Name   | Amount | Note  |
|:-------|-------:|:-----:|
| Apples |     12 | fresh |
```

The line under the head says how each column is aligned: left, right or centered.
The bars at the ends of the lines may be left out; `\|` is a bar in a cell. A
table is as wide as its text. When that is wider than the page, the text in the
wide columns is broken. A table that goes on on the next page repeats its head.

#### Cells over several columns or rows

A cell can take the room of its neighbours. Two bars with nothing between them join a cell with the one before it, and `^^` joins it with the one above:

```markdown
| Train | Leaves | Arrives |
|:------|-------:|--------:|
| ICE 5 |   8:02 |   11:40 |
| ^^    |  10:02 |   13:40 |
| IC 7  | not on Sundays  ||
```

The ICE stands before two rows, and the note about the IC goes over two columns. An empty cell has a space between its bars.
The head cannot be joined with the rows below it. A long text in a cell over several rows is broken into all of them.

### Rules and comments

`***`, `---` or `___` on a line of its own is a short rule. `<!-- … -->` is a comment,
which only the source has.

### Code blocks

Program code and other text that must stay exactly as typed goes between two lines of three backticks:

````markdown
```rust
fn main() {}
```
````

The block ends at a line of three backticks, or of as many as it began with, so that a block between
four can show one between three. The language after the opening
backticks is optional. With it, the code is [in colors](#code-in-colors). Lines of `~~~` do the same. The language `pikchr` (or `pic`) draws the block as a
diagram with [Pikchr](https://pikchr.org/), a language in the spirit of pic:
centered like an image, at Pikchr's scale and at most as wide as the line,
labels in the text font (`mono` ones in the code font), inline SVG in HTML. A block Pikchr cannot draw stays
code, with a warning that points into it. The text inside other blocks is
kept as it is, backticks included, in the code font, indented by the
paragraph indent.

A line too long for the page goes on in the next one, indented a little more
and marked with a small grey arrow, which is not copied along with the code. The
line is broken at a space if there is one, else after a sign such as `/` or `,`.
On a web page the block scrolls instead.

#### Code in colors

When a block names its language, mato sets its keywords, strings, comments and numbers in colors, in the PDF as on the web page.
It knows these languages, each also by its usual short name such as `rs`, `py` or `ts`:

Rust, Python, JavaScript, TypeScript, Java, C, C++, Go, shell scripts, SQL, JSON, YAML, TOML, HTML, XML, CSS, BibTeX, `diff` and
Markdown with mato's own marks.

The code of any other language stays in one color, and so does a block without a language. mato goes by words and signs and does not
understand the code, so types and the names of functions have no color. The [style sheet](style.md#code-in-colors) can
change the colors or turn them off.

#### Lines that stand out

To point at some lines of a block, give their numbers in braces after the language. They get a colored ground:

````markdown
```rust {2,4-5}
let mut n = 0;
for word in text.split(' ') {
    // a word such as "Rome", but not "I"
    if word.starts_with(char::is_uppercase) && word != "I" {
        n += 1;
    }
}
```
````

It then looks like this:

```rust {2,4-5}
let mut n = 0;
for word in text.split(' ') {
    // a word such as "Rome", but not "I"
    if word.starts_with(char::is_uppercase) && word != "I" {
        n += 1;
    }
}
```

Here these are line 2 and lines 4 to 5, counted from the first line of the code. It works without a language too: ```` ``` {2} ````. The
code itself stays as it is, so it can be copied without any marks in it.

#### Numbered lines

To speak of a line by its number, write `numbers` in the braces, and every line has its number before it. `numbers=40` counts from 40, for
a part of a longer file:

````markdown
```python {3,numbers=40}
def mean(values):
    """the average"""
    return sum(values) / len(values)
```
````

It then looks like this:

```python {3,numbers=40}
def mean(values):
    """the average"""
    return sum(values) / len(values)
```

Lines that stand out are still counted from the first line of the block. On a web page the numbers are not copied with the code, and in the
PDF screen readers leave them out. A long line that is broken has one number.

### Meta data block

What is to be known about a document, such as its title and its author, can stand in a block at its very beginning:

```markdown
---
title: Why mato?
author: Sven Schober
lang: en
---
```

The block is a `---` line, then `key: value` lines, then a closing
`---` line. `title` and `author` become the PDF's document properties, and
`title` the title of the HTML page. Some styles set them on a title page. In an e-book
(`mato epub`), `cover: picture.jpg` names the picture for its cover. Other keys are left alone, but one that looks like a slip (`titel`) is reported.

`lang` is the language: `en`, `de`, `fr`, `es` (Spanish), `it` (Italian) or `nl` (Dutch); `de-AT` is German, too. It decides on hyphenation, quotation marks and the words mato adds,
and goes before the `--lang` of the style sheet, but not before `--lang` on the command line.
Where none of them says it, mato goes by the words of the text: one with *der*, *und* and *nicht* is German. A text of
a few words only is taken as English, and so is one in a language mato does not know.

`style` is the document's [page style](style.md): `style: letter`, or a style sheet next to it, `style: mine.css`. It takes the place
of the `style.css` mato would find, but not of a `--style` on the command line.

A French text (`lang: fr`) also gets French spaces, in the PDF, on web pages and in e-books, whether they are typed or not:
a narrow one before `;`, `!` and `?`, a wide one before `:` and inside « », and none of them ends a line. `"Oui!"` becomes
« Oui ! », and a quotation within another “oui”. “M. Dupont”, “3 mai” and “10 000” stay on one line. Code, formulas, addresses and
times such as 10:30 are left alone.

### Letters

A document in the style `letter` with a `to` in its meta data gets the head of a letter:

```markdown
---
title: Your offer of 3 March
style: letter
from: Jane Doe, 1 Example Street, 12345 Exampletown
to: Example Ltd, Purchasing, 2 Sample Road, 54321 Samplebury
phone: 0123 456789
email: jane@example.org
info: Customer 4711
date: 27 December 2026
---

Dear Sir or Madam,
```

The address stands where the window of an envelope is (DIN 5008, form B, on A4), with the sender in small type above it.
On the right are the sender again, `phone`, `email`, `info` and `date`, and below them the `title` as the subject. Marks at the left edge show where to fold the
sheet and where to punch it. All but `to` can be left out. Commas divide the lines; when a line has a comma in it, write `;` between
them: `to: Miller, Smith & Co; 2 Sample Road; 54321 Samplebury`.

`mato new letter.md --style letter` writes such a document. For other envelopes the [style sheet](style.md#selectors-and-properties) moves the address:
`.address { top: 27mm; }` is form A.

### Images

An image is written like a link with a `!` in front. The text in the brackets becomes its caption:

```markdown
![Caption](picture.jpg)
![Caption|200x120](drawing.svg)
![Caption|50%](picture.jpg)
![Caption](picture.jpg "Title")
![Caption][harbour]
[![Caption](picture.jpg)](https://example.org)

[harbour]: pictures/harbour.jpg
```

A picture in the brackets of a link, as in the last line, leads where the link does when it is clicked.

The optional `|WIDTHxHEIGHT` gives the size in points; with one of the two, `|200x` or `|x120`, the picture keeps its
proportions. A width can also stand alone, `|50%` of the line, or have a unit: `|8cm`, `|80mm`, `|3in`, `|300px`. Without a size a drawing is as large as in a browser, and a photo has its size at 144 dpi, both at most as wide
as the line, unless the [style sheet](style.md) says otherwise. The image is centered, with the caption below it in small grey
italics. When it does not fit on the page, it goes to the top of the next one
and the text after it fills the page. mato embeds PNG, JPEG and WebP (upright,
as the camera noted it), GIF (the first picture), SVG and PDF (the first page); other formats leave the space empty, with a warning. HTML
uses an `<img>`, which shows whatever the browser can, and follows sizes in percent or with a unit.

Pictures on the same line of the source stand side by side, each with its caption:

```markdown
![The harbour](harbour.jpg) ![The tower](tower.jpg)
```

They are as high as each other and together as wide as the line. Many of them are divided into several rows. Sizes
of their own are kept, as long as there is room. Written on lines of their own, pictures stand below each other.

Where a picture goes can be said as well, with a word behind the `|`, alone or together with a size:

```markdown
![The harbour|right 40%](harbour.jpg)
![The tower|page](tower.jpg)
```

- `left` and `right`: at the edge, and the text goes on beside it, over several paragraphs and lists if need be. A heading,
  a table or anything else that is not text begins below it. Without a size it is at most 40% of the line wide.
- `here`: where it is written. If it does not fit there, the text after it moves to the next page with it, instead of filling the page.
- `top` and `bottom`: at the top or the bottom of this page if there is room, else of the next.
- `page`: on a page of its own, after the one it is written on.

`top`, `bottom` and `page` do nothing in [columns](#commands), and `left` and `right` nothing when the picture leaves no room for text;
mato says so, with the line. Web pages and e-books have no pages: there only `left` and `right` count.
Tables and diagrams can say [where they go](#numbered-figures-and-tables), too.

A photo goes into the PDF with all its pixels, and once, however often it is shown. `mato --image-dpi 300 doc.md`
leaves it only as many as 300 to the inch need, which makes the PDF much smaller: 300 is enough for print, 150 for
the screen. A [style sheet](style.md) can say the same. The picture's own file is left alone.

The caption is also what a screen reader says instead of the picture. A picture without one is passed over, see
[Accessibility](https://sschober.github.io/mato/accessibility.html).

The path may be defined elsewhere under a name, as a link's address may. A title shows on web pages, when the pointer is on
the image.

### Chapter marks

A chapter mark is a large ornamental letter in the margin that shows where something new begins:

```markdown
>>(\{mato_dark_green}s)
```

It is written on a line of its own. The letter stands in the right
margin, with a huge pale copy of it as a watermark lower on the page. The
optional `\{color}` at its start colors the letter. The
color names come from the style sheet's `:root`. A diary may use chapter
marks as the weekday's initial.

### Commands

Some things are not text but instructions for setting it, such as starting a new page. Each is a line that starts with `//`:

```markdown
//pagebreak
//space 2
//keep 5
```

These are all the commands:

| Command | What it does |
|---|---|
| `//pagebreak` | starts a new page |
| `//space N` | N lines of extra space (default 1); a negative N moves the text up |
| `//keep N` | starts a new page unless N more lines fit on this one |
| `//columns N` | sets what follows in N columns (default 2), see [Columns](#columns) |
| `//toc` | a table of contents, see [Contents and page numbers](#contents-and-page-numbers) |
| `//figures`, `//tables` | lists of the numbered figures and tables |
| `//index` | the index of marked terms, see [Index](#index) |
| `//bibliography` | the list of works cited, see [Citations and bibliography](#citations-and-bibliography) |
| `//include FILE` | puts another file in, see [Several files](#several-files) |

Any other command is left out, with a warning. HTML leaves the first three out, and
`mato fmt` keeps them. The names of versions before 0.3 (`.NEWPAGE`,
`.SP`, `.ne` …) still work.

### Several files

A long text can be kept in several files, one for each chapter for example. The main one says where the others go:

```markdown
---
title: On type
bibliography: books.bib
---

//toc

//include chapters/lines.md
//include chapters/pages.md

//bibliography
```

mato then sets `mato book.md` as if all of it stood in one file: headings, figures and notes are numbered
through, and links lead from one chapter to another. So do `mato html`, `mato epub` and `mato lint`, which names the
file a mistake is in. With `-w` the document is set again when any of the files is saved.

- The path is meant from the file the line is in, and so are those of pictures and links in the included file. It
  looks the same whether it is set alone or as a part.
- A file is a paragraph or more of its own, with or without blank lines around the command. In a list, a quotation or a
  line there can be none.
- An included file can include others. One that would include itself, or that is not there, is left out with a warning.
- A block of meta data at its beginning is left out: the title, the language and the bibliography are those of the main
  file, and so is the style sheet.
- The names of [notes](#inline-markup) and links that are defined elsewhere, `[^1]: …` and `[name]: …`, hold only in their own file, so
  each chapter can have a `[^1]`. Commands made with `\newcommand` hold in the files that follow, too.
- `mato fmt` leaves the line as it is and formats one file at a time.

mato reads whatever text file is named there. If you set texts of people you do not know, run it where it can only see
theirs.

### Columns

A part of a text, or all of it, can be set in several columns side by side, as in a newspaper:

```markdown
//columns 2

Text in two columns …

//columns 1
```

`//columns N` sets the text after it in up to six columns, until the next such line
or the end. They end level, and the text after `//columns 1` goes on below them.

- A `#` heading stands across all columns, the text after it is in columns again.
  Smaller headings stand in their column.
- Tables, pictures and code are made as wide as a column. Put one that needs the whole
  width behind a `//columns 1`.
- A footnote stands below its own column, those of the text above further up and those of
  the text below further down. Notes in the margin go to the outer margin, those of the
  left column to the left, whichever sign they are written with.
- `//pagebreak` ends the page, not the column.

Below some thirty letters a line, justified text gets gaps, and mato says so. Smaller type or
`text-align: left` helps. A whole text in columns is a matter of the
[style sheet](style.md#columns). On a web page they are columns as well, and a single one on
a phone.

### Contents and page numbers

mato can make the table of contents and put in page numbers, so that you never have to count or update them:

```markdown
## Contents

//toc

## Type

More on line breaking on [page #](#paragraphs).
```

`//toc` is replaced by a table of the headings that follow it, with their page
numbers; what comes before, such as the title and the heading “Contents”
itself, is not in it. It lists three levels of headings, `//toc 2` only two.
Lower levels are indented, and every entry is a link. A document has one such table.

`//figures` lists the [figures](#numbered-figures-and-tables) that have a number, `//tables` the tables, both with their
captions and pages. They can stand anywhere, for example below the contents:

```markdown
# Figures

//figures
```

A `#` that stands by itself in the text of an internal link becomes the number
of the page its heading is on:

| Source | Result | on a web page |
|---|---|---|
| `see [page #](#paragraphs)` | see page 12 | see “Paragraphs” |
| `[Paragraphs (p. #)](#paragraphs)` | Paragraphs (p. 12) | Paragraphs |
| `S. [#](#paragraphs)` | S. 12 | S. “Paragraphs” |

A web page has no page numbers, so the heading's text takes the place of the
number and of the word before it (page, p., Seite, S.), or both go when the link
names the heading already. The word therefore belongs inside the link. `#3` and
`C#` are left alone, and `\#` is always the sign.

The numbers are those at the foot of the page: they count from the first page
of the PDF, with a title page if there is one.

### Numbered chapters and sections

With `--numbering` in the [style sheet](style.md) the headings get numbers:

```css
:root { --numbering: chapters; }
h1    { break-before: page; }
```

| | `#` | `##` | `###` | figures and tables |
|---|---|---|---|---|
| `chapters` | “Chapter 1” on a line above | 1.1 | 1.1.1 | Figure 1.1, again from 1 in each chapter |
| `sections` | 1 | 1.1 | 1.1.1 | Figure 1 |

`--lang: de` says “Kapitel 1”, `--lang: fr` “Chapitre 1”. The numbers also stand in the table of contents,
where the chapters are bold, and in the PDF's bookmarks. If a document has no
`#`, its `##` count as the highest level.

```markdown
# Preface {-}

See [chapter #](#fonts) and [section #](#kerning).
```

A `{-}` behind a heading leaves it without a number, and with it the headings
below it. A heading right above `//toc`, `//figures`, `//tables`, `//index` or `//bibliography` never has
one. In a link to a heading, `#` is the heading's number; after the word for a page
(page, p., Seite, S.) it stays the page. A heading without a number has only its page.

### Numbered figures and tables

Pictures and tables can have numbers, and the text can refer to them by name. mato counts, and puts the right number in each place:

```markdown
[Figure #](#page) shows a page, [table #](#prices) what it costs.

![A page/page/](page.svg)

| Paper | Price |
|:--|--:|
| laid | 4.10 |

: Price of a sheet/prices/
```

A picture with a `/name/` at the end of its caption, written as for a heading,
is numbered: “Figure 1: A page”. One without a name keeps its caption and gets
no number. A size comes after the name: `![A page/page/|200x120](page.svg)`.

A table gets its caption from the paragraph right below it when that starts with
a colon and a space. The caption is set above the table, and with a name it has a
number: “Table 1: Price of a sheet”. The same paragraph below a `pikchr` diagram
is the diagram's caption; diagrams and pictures are counted together, tables by
themselves. In a German text the words are “Abbildung” and “Tabelle”, in a French one “Figure” and “Tableau”, in a Spanish one “Figura” and “Tabla”.

A table or a diagram can go where a [picture](#images) can, except beside the text, with the word at the end of its
caption, `: Price of a sheet/prices/|top`: `here`, `top`, `bottom` or `page`. Without a caption it is `: |top`.
A table with footnotes, or one longer than a page, stays where it is written, with a warning.

A `#` in a link to such a name is its number, on paper and on the web page:

| Source | Result |
|---|---|
| `see [figure #](#page)` | see figure 1 |
| `[Tab. #](#prices)` | Tab. 1 |
| `on [page #](#prices)` | on page 3 (on a web page: on Table 1) |

After the word for a page (page, p., Seite, S.) it is the number of the page.
`mato lint` reports links to a name that does not exist, and names given twice.

### Formulas

A formula stands between dollar signs and is written as in LaTeX. mato sets it itself, with an OpenType font for mathematics:

```markdown
Einstein's $E = mc^2$ is short. The solutions of a quadratic equation are longer:

$$x_{1,2} = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$$/solutions/

[Equation (#)](#solutions) has two of them unless $b^2 = 4ac$.
```

One dollar sign on each side sets the formula in the line, where it can also be
broken after `=` or `+`. Two set it on a line of its own, in the middle and with
larger signs. An amount of money is no formula: after the first `$` comes no space, before the
last one neither, and no digit after it. Where that is not enough, write `\$`.

A `/name/` right after the closing `$$` gives the formula a number at the right edge, and a `#` in a
link to it becomes that number, as for [figures and tables](#numbered-figures-and-tables).

mato knows the mathematics of LaTeX itself and of its package amsmath, and nearly all signs of amssymb:

| Source | What it is |
|---|---|
| `x_i^2`, `f'(x)` | index, exponent, prime |
| `\frac{a}{b}`, `\dfrac`, `\tfrac`, `\cfrac`, `\binom{n}{k}`, `{n \choose k}` | fractions, binomial coefficients |
| `\sqrt{x}`, `\sqrt[3]{x}` | roots |
| `\sum`, `\prod`, `\int`, `\oint`, `\bigcup`, `\limits`, `\substack{…}` | large signs with their limits |
| `\alpha`, `\Omega`, `\varepsilon` | Greek letters |
| `\le`, `\ne`, `\in`, `\subset`, `\to`, `\infty`, `\partial` | signs; `\not` strikes one through |
| `\sin`, `\log`, `\lim`, `\operatorname{rank}` | functions, upright |
| `\left( … \right)`, `\big(`, `\langle` | brackets that grow |
| `\begin{pmatrix} … \end{pmatrix}` | matrices: `matrix`, `bmatrix`, `vmatrix`, `smallmatrix` … |
| `\begin{array}{l\|r}`, `\hline`, `\cline{2-3}` | tables with lines; `[5pt]` right after the end of a row adds space below it |
| `\begin{cases}`, `rcases`, `dcases` | cases |
| `\begin{align}`, `aligned`, `alignedat`, `gather`, `multline` | several lines, aligned at `&` or not; `\intertext{and}` puts words between them |
| `\hat x`, `\vec v`, `\overline{AB}`, `\underbrace{…}_{…}` | accents, lines and braces |
| `\xrightarrow[below]{above}`, `\overset{a}{=}` | arrows as long as their words, something above a sign |
| `\ce{H2SO4}`, `\qty{9.81}{m/s^2}` | [chemistry and quantities](#chemistry-and-quantities) |
| `\boxed{…}`, `\cancel{…}`, `\color{red}`, `\textcolor{#0F6A8F}{…}` | a frame, struck out, colors |
| `\mathbb{R}`, `\mathcal{L}`, `\mathbf{v}`, `\mathrm{d}` | other alphabets |
| `\text{if $x > 0$}`, `\textbf{…}` | words in the font of the text, and formulas in them |
| `\,`, `\quad`, `\hspace{2em}`, `\phantom{…}`, `\displaystyle` | spaces and sizes |

In matrices, cases and the like, `&` separates the cells and two backslashes end a row:

```markdown
$$\begin{pmatrix} a & b \\ c & d \end{pmatrix}$$
```

Commands of your own hold from where they stand to the end of the document. A formula that only defines
some leaves nothing on the page:

```markdown
$$\newcommand{\R}{\mathbb{R}}
\newcommand{\norm}[2][2]{\lVert #2 \rVert_{#1}}
\DeclareMathOperator{\rank}{rank}$$

For $x \in \R$ the norm is $\norm{x}$, or $\norm[1]{x}$.
```

`\def` and `\renewcommand` do the same.

In `align` and its like, `\label{name}` gives a line a number that links can name, and `\tag{A}` a number of your choice.
Lines without either have none:

```markdown
$$\begin{align}
(a + b)^2 &= (a + b)(a + b) \\
          &= a^2 + 2ab + b^2 \label{square}
\end{align}$$

By [(#)](#square), …
```

A formula that is wider than the text goes on in the next line of the PDF, before a relation or a plus. Where there is no such
place it becomes smaller, and mato says so if it is much. `multline`, `split` and `aligned` break it where you want.

Other packages are not among them, such as the one for commutative diagrams (`tikzcd`). A command that mato does
not know is set as it is written, and mato names it. In a Markdown table, write `\mid` or `\vert` for a `|`.

The font is STIX Two Math, which `mato fonts install` puts there with the others. A style sheet can name another
one that is installed on the computer, such as Libertinus Math or Latin Modern Math, with `--math-font`. Without any font for mathematics
the formula stays as it was typed, and mato says so.

On web pages and in e-books formulas are MathML, which browsers set themselves. In the PDF the LaTeX
is their description for screen readers, and it is what you get when you copy a formula.

### Chemistry and quantities

Within a formula, `\ce{…}` sets chemistry as LaTeX's package mhchem and GitHub do. Numbers go where they belong by themselves:

```markdown
$$\ce{2 H2 + O2 -> 2 H2O}$$

$$\ce{N2 + 3 H2 <=>[{iron}][{450 °C, 300 bar}] 2 NH3}$$

Sulfate is $\ce{SO4^2-}$, and carbon-14 is $\ce{^{14}_{6}C}$.
```

| Source | What it is |
|---|---|
| `\ce{H2SO4}`, `\ce{[Fe(CN)6]^4-}`, `\ce{Na+}` | numbers and charges |
| `\ce{2 H2O}`, `\ce{1/2 O2}`, `\ce{n CO2}` | amounts, before a space |
| `->`, `<-`, `<->`, `<=>`; `->[above][below]` | arrows as long as what stands on them: chemistry, or words in `{…}` |
| `\ce{CH3-CH=CH2}`, `\ce{C#N-}` | bonds |
| `\ce{CuSO4 * 5 H2O}`, `\ce{NaCl(aq)}` | water of crystallization, states |
| `\ce{BaSO4 v}`, `\ce{H2 ^}` | falls out, rises as a gas |
| `\ce{^{227}_{90}Th}`, `\ce{C_nH_{2n+2}}` | isotopes, numbers with letters |

A quantity is a number with its unit, upright and with the narrow space between them. mato reads both ways to write one:
`\pu{9.81 m/s2}` as in mhchem, and `\qty{9.81}{m/s^2}` or `\qty{9.81}{\metre\per\second\squared}` as in siunitx, with
`\unit{…}`, `\num{1.5e3}`, `\ang{45}` and the older `\SI` and `\si`. The options of siunitx are left out.

In running text nothing is needed: in the PDF, “5 kg”, “230 V”, “75 %” or “189 €” stay in one line, with a narrow space before the unit. “14 Uhr” and
“20 Meter”, being words, keep an ordinary one.

### Index

An index lists terms with the pages they are on. You mark the terms in the text, and mato makes the list:

```markdown
No #(line) stands out for its wide #(spaces = word space). Where it must, a
word is divided: #(hyphenation = line > hyphenation) follows the language.
Small capitals#(= capitals > small) keep it calm.

## Index

//index
```

`//index` is replaced by the list of the marked terms in the order of a
dictionary, each with the pages it is on:

| Source | in the text | in the index |
|---|---|---|
| `#(line)` | line | line, 3 |
| `#(spaces = word space)` | spaces | word space, 3 |
| `#(hyphenation = line > hyphenation)` | hyphenation | hyphenation, 3, indented below “line” |
| `capitals#(= capitals > small)` | capitals | small, 3, indented below “capitals” |

The `=` and the `>` have a space on both sides, or the bracket before them. A
term can have emphasis. A mark that shows a word does not start within another:
`C#(x)` is text.

A page is listed once, and three or more in a row as 5–7. Every number is a link.
A blank line separates the letters. Case is no difference, so a term at the
start of a sentence is the same as elsewhere, and the index shows it in lower
case if it is so anywhere. The index has two columns, or as many as the
[style sheet](style.md#columns) says. It has no heading of its own, and there is one in a document;
without it, the marks are only their text, and `mato lint` says so.

A web page has no page numbers: the index names the sections the term is in.

### Citations and bibliography

mato can cite books and articles from a file that describes them, and list the ones you cited at the end:

```markdown
---
bibliography: books.bib
---

A paragraph is broken as a whole [@knuth1981, p. 1119], as
@bringhurst2012 recommends [see also @tschichold, ch. 2; @ruder].

# Works cited

//bibliography
```

The works are in a `.bib` file, as Zotero, JabRef and library catalogues export
them. The meta data names it, or several with commas between them, relative to the
document. Without that, mato takes `references.bib` or `quellen.bib` next to the
document. An entry looks like this, and the word after the brace is its key:

```
@book{ruder,
  author    = {Ruder, Emil},
  title     = {Typographie},
  publisher = {Niggli},
  address   = {Teufen},
  year      = 1967
}
```

| Source | Result | with numbers |
|---|---|---|
| `[@knuth1981]` | (Knuth and Plass 1981) | [1] |
| `[@knuth1981, 1119-1121]` | (Knuth and Plass 1981, pp. 1119–1121) | [1, pp. 1119–1121] |
| `[see @knuth1981; @ruder]` | (see Knuth and Plass 1981; Ruder 1967) | [see 1; 2] |
| `[-@knuth1981]` | (1981) | [1] |
| `@knuth1981` | Knuth and Plass (1981) | Knuth and Plass [1] |
| `@knuth1981 [ch. 2]` | Knuth and Plass (1981, ch. 2) | Knuth and Plass [1, ch. 2] |

Mere figures after the comma are pages; anything else is set as it is. From three
authors on, the first stands for all: “Knuth et al.”. Works of the same people
and year become 1984a and 1984b.

`//bibliography` is replaced by the list of the works cited, to which every
citation links. It has no heading of its own. `//bibliography all` lists
everything in the file. The list goes by the alphabet, or by the order in the text
when the [style sheet](style.md) says `--citations: numbers`. With `--lang de` it
speaks German (“S.”, “Hrsg.”, “u. a.”), with `--lang fr` French (“et”, “éd.”, “consulté le”), and likewise Spanish, Italian and Dutch.

#### Sources in notes

With `--citations: footnotes` in the style sheet the works stand at the foot of the
page, with `--citations: margin-notes` in the right margin, which should then be
some 4 cm wide. The text is written as before:

| Source | In the text | In the note |
|---|---|---|
| `as a whole [@knuth1981, 1119].` | as a whole.¹ | Knuth and Plass 1981, p. 1119. |
| `@ruder recommends` | Ruder¹ recommends | Ruder 1967. |

The number goes behind the punctuation; a margin note has none. If the document has
a `//bibliography`, the notes are short and link to it. If it has none, the first note
on a work names it in full, as the list would, and later ones are short. Where a note
cannot be, in headings, captions and other notes, and for margin notes in tables, the
work stands in the text by author and year.

A document without a `.bib` file has no citations: `@name` is text there. So is a
key that is not in the file, with a warning; `\@name` is always text.

There is one format for the list, close to what books use. The styles of journals
(APA, Chicago …) are not known, nor are `crossref` and formulas in titles.

## Inline markup

These are the marks within a line of text: what you write, what becomes of it, and what to look out for.

| Source | Result | Notes |
|---|---|---|
| `_italic_` or `*italic*` | *italic* | within a word only the star counts: `un*frei*willig`, but `snake_case` |
| `**bold**` or `__bold__` | **bold** | `***both***` or `_**both**_` is bold italic |
| `~~struck~~` | struck through | |
| `{Small Caps}` | small caps | capitals stay capitals, lowercase letters become small capitals; a word of two or more capitals and no lowercase letter (`{USB}`, `{USB-C}`) becomes small capitals throughout. Needs a font with `.sc` glyphs |
| `` `code` `` | code font | contents are not parsed; two backslashes become one; between double backticks it may hold a backtick |
| `"quoted"`, `'quoted'` | typographic quotes | those of the language; a quotation within another gets the other kind: `"a "b" c"` is “a ‘b’ c”. The `'` in `don't` and `'tis` stays an apostrophe |
| `$x^2$`, `$$x^2$$` | formula | as in LaTeX, see [Formulas](#formulas) |
| `--` / `---` | en dash – / em dash — | |
| `word^(footnote text)` | footnote | write it right after the word, without a space |
| `word[^1]` and `[^1]: text` | footnote | the text on a line of its own anywhere; the name is not printed, notes are numbered in order |
| `<(margin note)` | note in the left margin | beside the first line of its paragraph; may stand on a line of its own above it. `\<(` is the text |
| `>(margin note)` | note in the right margin | a space after the closing `)` is dropped; a `\{color}` at its start colors it |
| `%Initial` | drop cap, two lines deep | only at the start of a line; `%%I` makes it three lines deep |
| `[text](https://…)` | link | the URL may contain balanced parentheses; a clickable PDF link in the link color |
| `[text][name]`, `[name]` | link | with a line `[name]: https://…` anywhere |
| `<https://…>`, `https://…`, `<me@example.com>` | link | long addresses are broken after `/` and `.` |
| two spaces or `\` at the end of a line, `<br>` | line break | |
| `\*` | the mark itself | for every mark; not before `(`, `%`, `~` and `-`: `\%` is where a word may be hyphenated, `\~` a space that does not break, `\-` a minus |
| `&copy;`, `&#8364;` | ©, € | all the names that HTML has |
| `[text](#name)` | internal link | to the heading with this anchor, see [Headings](#headings) |
| `[page #](#name)` | page 12 | the page of that heading, see [Contents and page numbers](#contents-and-page-numbers) |

Footnotes, margin notes and chapter marks may contain other inline markup,
and they may contain balanced parentheses: `^(see (p. 3) there)`.

**Old-style figures.** Digits in running text use the font's old-style
figures automatically. Headings and code are left as they are and show
the font's default figures.

### Characters the font does not have

An emoji, an arrow or a Greek word that the style's font lacks comes from another
font installed on the computer: `🍅`, `⇒`, `λόγος`, `日本`. mato first looks in the
same typeface, then for one that goes with the text, and always takes the same one.
Emoji are in color where the computer has a color font for them (Noto Color Emoji,
Apple Color Emoji); flags, skin tones and families are one picture. Chinese and
Japanese text breaks between characters.

A character no font has is left out, and mato says so. So are Arabic, Hebrew,
Thai and the scripts of India, whose letters join, stack or run from right to left,
which mato cannot do. A web page leaves all this to the browser.

## Errors

The parser never stops at a markup error. An opener without its closer
before the end of the paragraph is kept as plain text: `_`, `*`, `"`, `{`,
`^(`, `>(`, `[`, `![`, `` ` `` and `\{`. mato then prints a
warning on stderr, and `mato lint` reports the same problem:

```
entry.md:12:7: warning: unclosed italic '_', taken as text
```

`mato lint` also checks the finished document:

- links to an `#anchor` that no heading has
- a `\{color}` outside a chapter mark or margin note (it only works at their start)
- a `[^name]` without its text
- `//` commands mato does not know, with the one that is probably meant
- pictures that are not there
- citations of works that are not in the `.bib` file, and entries in it that cannot be read
- a `%` drop cap that is not followed by a letter

It exits with 1 if it found anything, and 2 if a file could not be read.

To write a markup character as text, put a backslash before it, or put it in
`code`. An underscore within a word (`snake_case`) is text anyway.
