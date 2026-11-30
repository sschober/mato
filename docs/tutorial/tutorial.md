---
title: A mato tutorial
---

# A mato tutorial
>>(\{mato_dark_blue}m)

%mato turns a small Markdown dialect into typeset PDF and into HTML. You
write plain text with a few marks in it, and mato sets it with real
typography: justified lines broken as whole paragraphs, hyphenation,
old-style figures, footnotes, notes in the margin and large initials.
This tutorial goes from a first document to a complete diary entry. This
page itself is a mato document, `docs/tutorial/tutorial.md`.

## The programs

mato is a family of small programs that share one parser:

- `matogrout` sets a document itself and writes a PDF through
  `gropdf_zig`. No troff is involved.
- `matopdf` writes groff source with the mom macros and lets groff set
  it. `matogro` prints that source instead.
- `matohtml` writes an HTML page.
- `matolint` checks a document without setting it.
- `matofmt` writes the document back in a normalized form, and
  `matoedit` opens an editor next to a live PDF preview.

Install them all from mato's repository with

```
cargo install --path .
```

`matopdf` needs groff, and `matogrout` needs `gropdf_zig` in the `PATH`.
Both take the fonts (as groff font descriptions) and the hyphenation
patterns from mato's data directory, `~/.local/share/mato`, which
`mato-install-fonts.sh` fills. `matochk` checks what is there.

## A first document

Write a file `hello.md`:

```
# Hello

This is my first document. It has two paragraphs, and this
line break is only where I pressed return.

Here the second paragraph begins.
```

and set it:

```
matogrout hello.md -o hello.pdf
matopdf hello.md
matohtml hello.md
```

The first two lines both make `hello.pdf`, one with mato's own
typesetter and one through groff. The third writes `hello.html`. All
programs read the same text and know the same markup, with a few
exceptions that the showcase lists.

A blank line separates paragraphs. A single line break inside a
paragraph does nothing, so you can wrap the source wherever you like.

## Marking up text

Most marks look like ordinary Markdown:

```
_italic_, *bold*, `code`, "quotes", 1990--1999, and a dash---like this.
```

gives _italic_, *bold*, `code`, "quotes", 1990--1999, and a dash---like
this. Straight quotes become typographic ones, two hyphens an en dash
and three an em dash.

Two marks are mato's own. A footnote follows its word directly, with a
caret and the note in parentheses:

```
Knuth^(Donald E. Knuth, who wrote TeX.) broke paragraphs as a whole.
```

Knuth^(Donald E. Knuth, who wrote TeX.) broke paragraphs as a whole.
The note goes to the bottom of the page, and it may contain other
markup and even parentheses of its own.

>(Like this one.) A note in the margin is written with `>(...)`. It
appears in the right margin next to the line where it was written.

## Headings and links

```
# Level one
## Level two
### Level three
#### A note in the left margin
```

Levels one to three are headings. Level four is special: it puts a short
note into the left margin, next to the following paragraph. The diary
uses it for the time of day.

A heading can carry an anchor, `## Where to go/where/`, and a link can
point to it: `[see below](#where)`. Links to the web work as in
Markdown, `[groff](https://www.gnu.org/software/groff/)`.

## Typographic touches

A percent sign before the first letter of a paragraph makes a large
initial, two lines deep, and two percent signs make it three lines
deep. This tutorial begins with one:

```
%mato turns a small Markdown dialect into typeset PDF ...
```

A chapter mark is a line of its own, `>>(m)`, which puts a large letter
into the right margin and a huge pale copy of it lower on the page. It
may carry a color from the preamble, as at the top of this page:
`>>(\{mato_dark_blue}m)`.

Braces set small capitals: `{Small Caps}` keeps the capitals and turns
the lowercase letters into small capitals. A word in capitals only, as
abbreviations are written, becomes small capitals throughout: `{USB}`.

Digits in running text use the font's old-style figures, which sit in
the line like lowercase letters: 1984 or 3.14159. Headings and code
are left as they are and show the font's default figures.

## The preamble

The look of a document lives in a preamble next to it. `preamble.mom`
is written in groff's mom macros and read by `matopdf` and, for the
part it understands, by `matogrout`:

```
.PAPER A5
.FAMILY Alegreya
.PT_SIZE 11
.AUTOLEAD 2
.HEADING_STYLE 2 CAPS FONT B SIZE -4 NEEDS 4
.PARA_INDENT 1.5m
.NEWCOLOR mato_dark_blue RGB #127CA6
.hla en
```

It sets the paper, the font and its size, the leading, the style of the
headings, the paragraph indent and named colors. `.hla` chooses the
hyphenation language. `matogrout` also looks in
`~/.config/mato/preamble.mom`, and `--preamble FILE` names another one.
`matohtml` reads `preamble.css` next to the document in the same way.

## A diary entry

Everything together, as the diary uses it:

```
# 29. November 2026
>>(\{mato_dark_green}s)

## Sunday

#### Morning

%Slept long, then a walk along the river^(The one behind the
old mill, not the canal.). >(Cold, 2 °C) The fog stayed until
noon.

#### Evening

Read about {pdf} fonts and _why_ small caps need their own
glyphs.
```

The date is the heading, the chapter mark shows the weekday's initial,
and the times of day go into the left margin.

## When something goes wrong

mato never stops at a markup mistake. A mark without its partner before
the end of the paragraph stays plain text, and every program says so
on stderr, with file, line and column:

```
entry.md:7:41: warning: footnote '^(' without closing ')', taken as text
```

`matolint` prints the same warnings without setting anything, and also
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

The showcase sets every feature with all three renderers side by side,
and the syntax reference lists each mark with its exact rules.
