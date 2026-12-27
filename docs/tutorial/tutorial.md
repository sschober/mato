---
title: A mato tutorial
---

# A mato tutorial
>>(\{mato_dark_blue}M)

%Markdown goes in, a typeset PDF or a web page comes out. You
write plain text with a few marks in it, and mato sets it with real
typography: justified lines broken as whole paragraphs, hyphenation,
old-style figures, footnotes, notes in the margin and large initials.
Lists, tables, quotations and links are
written as on GitHub; the few differences are in the syntax
reference. This tutorial goes from a first document to a complete diary entry. This
page itself is a mato document, `docs/tutorial/tutorial.md`.

## The mato command

Everything is one program, `mato`. Install it from mato's repository
and fetch its fonts and hyphenation patterns:

```sh
cargo install --git https://github.com/sschober/mato matoset
mato fonts install
mato check
```

The second line downloads the free fonts your system does not have and
puts them, together with the hyphenation patterns, into mato's data
directory, `~/.local/share/mato`. The third says whether everything is
there.

Besides setting documents, `mato` has a few commands:

- `mato html` writes an HTML page, `mato epub` an e-book.
- `mato new` writes a short document to begin with: `mato new talk --style slides`.
- `mato lint` checks a document without setting it.
- `mato fmt` writes it back in a normalized form.
- `mato serve` shows the pages in a browser while you write.
- `mato lsp` shows warnings and suggestions in your own editor.
- `mato edit` opens an editor next to a live PDF preview.
- `mato styles` lists the page styles, `mato fonts` the fonts.
- `mato man` writes a man page.

`mato help` lists them all. After `mato man install`, `man mato` explains them,
and `man mato-html` and the like each one.

## A first document

Write a file `hello.md`:

```markdown
# Hello

This is my first document. It has two paragraphs, and this
line break is only where I pressed return.

Here the second paragraph begins.
```

and set it:

```sh
mato hello.md
mato html hello.md > hello.html
```

The first line makes `hello.pdf`, the second an HTML page. Both read the same text and know the same markup, with a
few exceptions that the showcase lists. `mato -w hello.md` sets the file
again whenever you save it or its style sheet.

A blank line separates paragraphs. A single line break inside a
paragraph does nothing, so you can wrap the source wherever you like.

## Marking up text

Most marks look like ordinary Markdown:

```markdown
_italic_, **bold**, `code`, "quotes", 1990--1999, and a dash---like this.
```

gives _italic_, **bold**, `code`, "quotes", 1990--1999, and a dash---like
this. Straight quotes become typographic ones, two hyphens an en dash
and three an em dash.

Two marks are mato's own. A footnote follows its word directly, with a
caret and the note in parentheses:

```markdown
Knuth^(Donald E. Knuth, who wrote TeX.) broke paragraphs as a whole.
```

Knuth^(Donald E. Knuth, who wrote TeX.) broke paragraphs as a whole.
The note goes to the bottom of the page, and it may contain other
markup and even parentheses of its own.

>(Like this one.) A note in the margin is written with `>(...)`. It
appears in the right margin next to the line where it was written.
`<(...)` puts one into the left margin, beside the first line of its
paragraph; it may stand on a line of its own above it.

## Headings and links

Headings divide a text, and links lead from one place in it to another. A heading starts with `#` signs, one for each level:

```markdown
# Level one
## Level two
### Level three
```

There are six levels, as in Markdown; four to six look like three.

A link can point to a heading by its text, in lower case and with
hyphens: `[see below](#where-to-go)` leads to `## Where to go`. A
heading can also carry a name of its own, `## Where to go/where/`, for
`[see below](#where)`. Links to the web work as in
Markdown, `[Pikchr](https://pikchr.org/)`.

In a longer text, `[page #](#name)` becomes the number of the page that
heading is on, and the line `//toc` a table of contents: all the headings
below it, with their pages. A web page has no page numbers; there the link
names the heading.

Figures and tables are referred to by number. Give a picture a name at the end
of its caption, `![A page/page/](page.svg)`, and `[figure #](#page)` becomes
“figure 1”. A table takes its caption from the paragraph below it that starts
with a colon, such as `: Prices/prices/`.

## Citing

Put the works you cite into a file `references.bib` next to your text;
Zotero and library catalogues export it. Then `[@knuth1981, p. 1119]`
becomes (Knuth and Plass 1981, p. 1119), `@knuth1981` the same within a
sentence, and the line `//bibliography` the list of all works cited.
With `:root { --citations: numbers; }` in the style sheet they are
numbered, and with `footnotes` they stand at the foot of the page.

## Typographic touches

A percent sign before the first letter of a paragraph makes a large
initial, two lines deep, and two percent signs make it three lines
deep. This tutorial begins with one:

```markdown
%Markdown goes in, a typeset PDF ...
```

A chapter mark is a line of its own, `>>(M)`, which puts a large letter
into the right margin and a huge pale copy of it lower on the page. It
may carry a color from the style sheet, as at the top of this page:
`>>(\{mato_dark_blue}M)`.

Braces set small capitals: `{Small Caps}` keeps the capitals and turns
the lowercase letters into small capitals. A word in capitals only, as
abbreviations are written, becomes small capitals throughout: `{USB}`.

Digits in running text use the font's old-style figures, which sit in
the line like lowercase letters: 1984 or 3.14159. Headings and code
are left as they are and show the font's default figures.

## Styles

mato comes with page styles: `mato styles` lists them, and

```sh
mato --style modern hello.md
```

sets the document in one of them, here flush left in a sans serif with
space between the paragraphs. The others are `classic`, `book`, `letter`
and, for talks, `slides`.

The look of a document can also live next to it, in a style sheet called
`style.css`. It is written in CSS, of which mato knows a small part:

```css
@import "classic";

:root { --lang: en; --accent: #127CA6; }

@page { size: A5; margin: 2cm; }

body { font: 11pt/14pt Alegreya; }
h2   { color: var(--accent); }
p    { text-indent: 1.5em; }
```

It starts from the style `classic` and sets the language for the
hyphenation, a named color, the paper with its margins, the font with its
size and line height, the color of the second headings and the
paragraph indent. The same sheet dresses the page `mato html` writes.

mato also looks in `~/.config/mato/style.css`, and `--style FILE` names
another one. The style sheet reference in `docs/style.md` lists
everything it can set.

There is a style for slides, too: `mato --style slides talk.md` starts a
new one at every heading of level one.

## A diary entry

Everything together, in a page of a diary:

```markdown
# 29. November 2026
>>(\{mato_dark_green}s)

## Sunday

<(Morning)
%Slept long, then a walk along the river^(The one behind the
old mill, not the canal.). >(Cold, 2 °C) The fog stayed until
noon.

<(Evening)
Read about {pdf} fonts and _why_ small caps need their own
glyphs.
```

The date is the heading, the chapter mark shows the weekday's initial,
and the times of day go into the left margin.

## When something goes wrong

mato never stops at a markup mistake. A mark without its partner before
the end of the paragraph stays plain text, and mato says so on
stderr, with file, line and column:

```
entry.md:7:41: warning: footnote '^(' without closing ')', taken as text
```

`mato lint` prints the same warnings without setting anything, and also
finds links to anchors that do not exist and colors outside chapter
marks. It exits with 1 if it found something, which makes it useful in
scripts and editors.

Three mistakes are common:

- Two underscores in one paragraph, as in `snake_case and more_words`,
  make the text between them italic. Put such words in `code`.
- A footnote with an unbalanced parenthesis inside ends too early or
  never.
- `>(m)` instead of `>>(m)` makes a margin note instead of a chapter
  mark.

## Where to go next

The showcase has one page for every feature, the syntax reference lists
each mark with its exact rules, and the style sheet reference does the
same for the page.
