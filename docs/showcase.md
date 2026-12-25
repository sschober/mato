# Showcase

What you write, and what mato sets. The sources are in [showcase/](showcase); this page is
made from them by `docs/site/build.sh --pictures`.

## Paragraphs

A blank line starts a paragraph. Single line breaks are only where the source was wrapped.

```text
A paragraph is text between blank lines. A single line break
inside a paragraph only marks where the source was wrapped,
and the text keeps flowing.

The blank line above starts a second paragraph. Its first line
is indented, as the style sheet asks for.
```

<img src="../assets/showcase/01-paragraphs.png" alt="Paragraphs, set by mato" width="399">

## Headings

Six levels; in the PDF four to six look like three. A slash inside a heading is text, a trailing `/name/` is an anchor.

```text
# A heading of level one

## Level two

### Level three

#### Level four

Levels four to six look like level three, but are nested deeper
in the bookmarks of the PDF.

## Continuous Integration / Continuous Deployment

A slash inside a heading is just a slash.
```

<img src="../assets/showcase/02-headings.png" alt="Headings, set by mato" width="397">

## Emphasis, code, quotes, dashes

Italic, bold, both, code, typographic quotes, en and em dashes.

```text
Text can be _italic_, *italic as well*, **bold**, or
***bold italic***. Names of programs go in `code`, set in the code font.
Inside code nothing is parsed: `_not italic_`.

"Straight quotes" become typographic quotes. Two hyphens make
an en dash, as in pages 12--19, and three make an em dash---like
this.
```

<img src="../assets/showcase/03-emphasis.png" alt="Emphasis, code, quotes, dashes, set by mato" width="399">

## Small caps

Braces set small capitals: capitals stay, lowercase letters become small capitals.

```text
Braces set small capitals. Capitals stay capitals and lowercase
letters become small capitals, so {Small Caps} has a full S and
C. A word in capitals only becomes small capitals throughout:
{USB}, {NASA} and {HTML} sit calmer in the line than USB, NASA
and HTML.
```

<img src="../assets/showcase/04-small-caps.png" alt="Small caps, set by mato" width="398">

## Old-style figures

Digits in running text become old-style figures. Headings and code are left as they are and show the font's default figures (in Alegreya old-style as well).

```text
## Figures in 2026

Digits in running text use the font's old-style figures, so
that 1984, 2026 and 3.14159 sit in the line like lowercase
letters. Headings and `code 1234` are left as they are and show the
font's default figures, which in Alegreya are old-style too.
```

<img src="../assets/showcase/05-figures.png" alt="Old-style figures, set by mato" width="399">

## Footnotes

Written right after the word, numbered and set at the foot of the page. Notes may contain markup and balanced parentheses.

```text
A footnote is written right after the word it belongs
to^(Without a space before the caret.), and the note may
contain markup and parentheses of its own^(See _The Elements
of Typographic Style_ (4th edition), p. 68.).
```

<img src="../assets/showcase/06-footnotes.png" alt="Footnotes, set by mato" width="397">

## Margin notes

A short note in the right margin, next to the line where it was written, or in the left one, beside the first line of its paragraph.

```text
>(A note in the margin) A margin note sits next to the line
where it was written. It holds a short aside that should not
interrupt the text.

<(On the left)
A note in the left margin stands beside the
first line of its paragraph.
```

<img src="../assets/showcase/07-margin-notes.png" alt="Margin notes, set by mato" width="522">

## Drop caps

A percent sign before the first letter makes a two-line initial, two make it three lines deep.

```text
%Once upon a time a paragraph started with a large initial.
The percent sign before the first letter makes the initial two
lines deep, and the rest of the paragraph flows around it, line
after line, as in old books.

%%Two percent signs make it three lines deep. That needs a
paragraph that is long enough, so this one goes on for a while
and says nothing much, just to fill the third line and a little
more.
```

<img src="../assets/showcase/08-drop-caps.png" alt="Drop caps, set by mato" width="399">

## Chapter marks

A large letter in the right margin and a pale copy of it lower on the page, optionally colored.

```text
>>(\{mato_dark_green}S)

A chapter mark is a line of its own. It puts a large letter in
the right margin and a pale copy of it lower on the page. The
color is optional and comes from the style sheet. In a diary the
mark can be the initial of the weekday, here _Sunday_.
```

<img src="../assets/showcase/09-chapter-marks.png" alt="Chapter marks, set by mato" width="448">

## Links

External links, addresses with parentheses, internal links to anchors. Clickable in the PDF, too.

```text
## Where to read more/more/

Links work as in Markdown: the [Pikchr homepage](https://pikchr.org/)
or an article with parentheses in its address, such as
[Small caps](https://en.wikipedia.org/wiki/Small_caps_(typography)).

An internal link points to a heading with an anchor: back to
[the heading above](#more).
```

<img src="../assets/showcase/10-links.png" alt="Links, set by mato" width="397">

## Lists

Items with `-` or `*`, nested by indentation.

```text
A list:

- apples
- pears, which take
  a second line
  - a nested item
- plums
* items may also start with a star
```

<img src="../assets/showcase/11-lists.png" alt="Lists, set by mato" width="249">

## Code blocks

Fenced blocks keep their text as it is.

````text
A code block keeps its text as it is. With its language it has colors, and
lines can stand out:

```rust {3}
// what is in a block is not Markdown
fn main() {
    println!("_no markup_ in here");
}
```
````

<img src="../assets/showcase/12-code-blocks.png" alt="Code blocks, set by mato" width="399">

## Images

An image with a caption and a size in points, centered; it moves to the next page when it does not fit.

```text
An image with a caption and a size in points:

![A simple drawing|200x120](drawing.svg)
```

<img src="../assets/showcase/13-images.png" alt="Images, set by mato" width="347">

## Commands

A line starting with `//` is a command to the typesetter: a new page, space, lines to keep together. HTML leaves it out.

```text
A line that starts with two slashes is a command to the typesetter.

//space 2

There are two lines of extra space above this paragraph in the
PDF. `//pagebreak` starts a new page, and `//keep 5` starts one
unless five more lines fit. HTML leaves these lines out.
```

<img src="../assets/showcase/14-commands.png" alt="Commands, set by mato" width="400">

## Meta data

A block of `key: value` lines at the top. The HTML page takes the title, the PDF title and author.

```text
---
title: A document with meta data
author: A. Writer
---

The block at the top sets the title. In HTML it becomes the
page title, in the PDF title and author go into the document
properties.
```

<img src="../assets/showcase/15-meta-data.png" alt="Meta data, set by mato" width="396">

## Mistakes

A mark without its partner stays text, and mato says where. The parser goes on with the rest.

```text
An underscore without a partner, as in snake_case, stays an
underscore. So does an unclosed footnote^(like this one, and
the parser goes on with the next paragraph.

Here everything is normal again: _italic_ works.
```

<img src="../assets/showcase/16-errors.png" alt="Mistakes, set by mato" width="398">

`mato lint` says:

```text
16-errors.md:2:42: warning: footnote '^(' without closing ')', taken as text
```

## Diagrams

A `pikchr` code block is drawn as a diagram.

````text
A code block of type `pikchr` is drawn as a diagram:

```pikchr
box "Markdown" fit
arrow
ellipse "parser" fit
arrow
box "PDF" "HTML" fit
```

Pikchr is a language for line drawings in the spirit of pic. Shapes
are placed one after another, and labels use the text font.
````

<img src="../assets/showcase/17-diagrams.png" alt="Diagrams, set by mato" width="399">

## Tables, quotations, numbers

Tables with columns aligned left, right or centered, quotations, numbered lists and lists to tick off, as on GitHub.

```text
# Tables and quotations

A table is as wide as its text:

| Peak | Height | First climbed |
|:-----|-------:|:-------------:|
| Watzmann | 2713 m | 1800 |
| Zugspitze | 2962 m | 1820 |
| Hochkalter | 2607 m | 1830 |

> The mountains are calling and I must go.
>
> _John Muir_

1. Pack
2. Climb
   - rest at the hut
3. Come back

- [x] boots
- [ ] map
```

<img src="../assets/showcase/18-tables.png" alt="Tables, quotations, numbers, set by mato" width="397">

## Citations and bibliography

`[@key]` or `@key` cites a work from a `.bib` file, and `//bibliography` lists the works cited. By author and year, by number, or in notes.

```text
mato breaks a paragraph as a whole [@knuth1981, 1119-1121], not line
by line. @bringhurst2012 [ch. 2] says what a good line looks like, and
diagrams are drawn by a program of their own [see @pikchr].

## Works cited

//bibliography
```

<img src="../assets/showcase/19-citations.png" alt="Citations and bibliography, set by mato" width="399">

## Sources in notes

With `--citations: footnotes` in the style sheet the works cited stand at the foot of the page, with `margin-notes` beside the text. The first note on a work names it in full.

```text
mato breaks a paragraph as a whole [@knuth1981, 1119-1121], not line
by line. @bringhurst2012 [ch. 2] says what a good line looks like, and
diagrams are drawn by a program of their own [see @pikchr]. More on
lines is in the same places [@knuth1981, 1130; @bringhurst2012].
```

<img src="../assets/showcase/19-source-notes.png" alt="Sources in notes, set by mato" width="398">

## Contents and page numbers

`//toc` lists the headings below it with their pages, and a `#` in a link to a heading becomes its page number. A web page names the heading instead.

```text
# A Small Manual

How a line is broken is told on [page #](#line-breaking), the
rest in [Notes in the margin (p. #)](#notes-in-the-margin).

//toc

//pagebreak

## Type

### Ligatures

### Old-style figures

//pagebreak

## Paragraphs

### Line breaking

### Hyphenation

//pagebreak

## Notes in the margin
```

<img src="../assets/showcase/20-contents.png" alt="Contents and page numbers, set by mato" width="397">

## Numbered figures and tables

A `/name/` at the end of a caption gives a figure or table its number, and a `#` in a link to it becomes that number. The caption of a table or diagram is a paragraph below it that starts with a colon.

````text
The shapes are in [figure #](#shapes), the way to the page in
[figure #](#way), and [table #](#paper) has the sizes of paper.

![Three shapes/shapes/|160x90](drawing.svg)

```pikchr
box "Text" fit; arrow; box "mato" fit; arrow; box "PDF" fit
```

: From the text to the page/way/

| Paper | Width | Height |
|:--|--:|--:|
| A4 | 210 mm | 297 mm |
| A5 | 148 mm | 210 mm |

: Sizes of paper/paper/
````

<img src="../assets/showcase/21-numbered.png" alt="Numbered figures and tables, set by mato" width="397">

## Index

`#(term)` marks a term, and `//index` lists them all with their pages. What stands before a `=` is shown in the text, what follows it goes into the index, with `&gt;` for a term below another. A web page names the sections.

```text
# Setting a Page

A paragraph is broken as a whole, so that no #(line) stands out
for its wide #(spaces = word space). Where that needs it, a word is
divided: #(hyphenation = line > hyphenation) follows the language.

//pagebreak

## Letters

#(Ligatures = ligature) join letters that would collide. Small
capitals#(= capitals > small) and old-style
figures#(= figure > old-style) keep a #(line) calm.

## Index

//index
```

<img src="../assets/showcase/22-index.png" alt="Index, set by mato" width="397">

## Columns

`//columns 2` sets what follows in two columns, which end level, and `//columns 1` goes back to one. For a whole text the style sheet says `body { columns: 2; }`.

```text
# Two at a Time

Short lines are quick to read, and a page of small type is easier on
the eye when it has more than one column.

//columns 2

The text fills the left column first and goes on in the right one.
Where it ends, both are equally long.^(A footnote stands below its own
column.) A new page begins when they are full.

## Below

A smaller heading stands in its column. Lists, tables and pictures are
made as wide as that, too:

- a list
- in a column

//columns 1

From here on, the lines are as long as before.
```

<img src="../assets/showcase/23-columns.png" alt="Columns, set by mato" width="399">

## Formulas

What stands between dollar signs is a formula, written as in LaTeX: one sign on each side in the line, two on a line of its own. A name behind it gives it a number to refer to.

```text
Einstein's $E = mc^2$ fits into the line, and so does a sum such
as $\sum_{k=1}^n k = \frac{n(n+1)}{2}$. The solutions of a
quadratic equation stand by themselves:

$$x_{1,2} = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$$/solutions/

[Equation (#)](#solutions) has one solution if $b^2 = 4ac$. The
bell curve and a matrix:

$$\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}, \qquad
A = \begin{pmatrix} \cos\varphi & -\sin\varphi \\
\sin\varphi & \cos\varphi \end{pmatrix}$$
```

<img src="../assets/showcase/24-formulas.png" alt="Formulas, set by mato" width="397">

## Alerts

A quotation that begins with `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]` stands out, as on GitHub. The style sheet can change the colors.

```text
# Bread without kneading

Stir flour, water, salt and a little yeast, and leave the dough
alone until the next day.

> [!TIP]
> Wet hands do not stick to it.

> [!WARNING]
> The pot goes into the oven empty and comes out at 250 degrees.
> Two dry cloths are better than one.

> [!NOTE]
> - Flour: 400 g
> - Water: 320 g
```

<img src="../assets/showcase/25-alerts.png" alt="Alerts, set by mato" width="397">
