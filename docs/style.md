# Style sheets

The look of a document is a style sheet: a small, fixed part of CSS. One
`style.css` serves both the PDF and the HTML page.

```css
@import "modern";

:root { --lang: de; --accent: #127CA6; }

@page { size: A5; margin: 2cm 2cm 2.5cm; }

body { font: 11pt/15pt Alegreya; }
h2   { color: var(--accent); }
```

## Where mato looks for styles

You do not have to name a style each time: mato looks for one in several places and uses the first it finds.

1. **The command line.** `mato --style modern doc.md` uses the built-in style `modern`; the name of a file works as well.
   With more than one `--style`, each adds to the ones before it and wins where they differ.
2. **The document's folder.** A file named `style.css` there is used for every document in the folder.
3. **Your own default.** `~/.config/mato/style.css` is used for all documents that have no style of their own.

If there is none in any of these places, mato uses its defaults: an A4 page in Alegreya, 11 pt, with the hyphenation and
quotation marks of the language it is written in. A style sheet only needs to say what should be different from them.

Two more options change this for a single run:

- `--no-style` ignores both `style.css` files, so that the defaults apply.
- `--lang de`, `--lang en` or `--lang fr` sets the language, whatever the style and the document say.

## Built-in styles

mato comes with five finished styles. To use one, give its name on the command line, as in `mato --style book doc.md`.

| Name | What it looks like |
|---|---|
| `classic` | a quiet book page in Alegreya, justified, indented paragraphs |
| `book` | an A5 reading page in Source Serif, generous leading |
| `modern` | IBM Plex Sans, flush left, space between paragraphs, a red accent |
| `letter` | an A4 [letter](syntax.md#letters) in Source Serif, flush left, a blank line between paragraphs |
| `slides` | colorful 16:9 slides in Roboto Condensed, a new one at every `#`, see [below](#slides) |

A built-in style is also a good start for one of your own. There are two ways to do it, here with `modern`:

- **Build on it.** Begin your `style.css` with `@import "modern";` and write below it only what should be different.
- **Copy it.** `mato styles show modern > style.css` saves the whole style as a file, which you can then edit.

Without `> style.css`, `mato styles show modern` just prints the style, so that you can see how it is made.

## Selectors and properties

These are what the PDF knows. Every sheet starts from mato's defaults, and
the last declaration wins.

| Selector | Properties |
|---|---|
| `:root` | `--lang: en`, `de`, `fr`, `es`, `it` or `nl` (hyphenation and quotes; a [`lang` in the document](syntax.md#meta-data-block) goes first); `--name: COLOR` names a color; `--citations: author-year`, `numbers`, `footnotes` or `margin-notes` says how [works are cited](syntax.md#citations-and-bibliography); `--numbering: chapters`, `sections` or `none` [numbers the headings](syntax.md#numbered-chapters-and-sections); `--math-font: "NAME"` is the font for [formulas](syntax.md#formulas); `--image-dpi: 300` leaves [photos](syntax.md#images) no more pixels to the inch than that (36 to 2400, or `none`) |
| `@page` | `size` (`A3` `A4` `A5` `B4` `B5` `letter` `legal` `ledger`, with `landscape`, or two lengths), `margin` and its four sides, `background`; margin boxes, see [below](#page-numbers-headers-and-footers) |
| `body` | `color`, `font`, `font-family`, `font-size`, `line-height`, `text-align`, `hyphens`, `quotes`, `columns`, `column-gap` |
| `p` | `text-indent`, `margin` (the space between paragraphs), `text-align`, `hyphens`, `orphans` and `widows` (the fewest lines of a paragraph at the end of a page and at the top of the next, 2 each; columns ignore them) |
| `h1` `h2` `h3` (also for `####` and below) | `font` and its parts (`font-family`, `font-size`, `font-weight`, `font-style`), `color`, `text-transform: uppercase`, `letter-spacing`, `margin-top`, `margin-bottom`, `border-bottom` (a rule, or `none`), `break-before: page` (a new page for each), `column-span: all` or `none` |
| `code` | `font-family`, `font-size`, `font-weight` |
| `a` | `color` |
| `img` | `width` and `max-height` of diagrams and of images without a size of their own |
| `pre` | `background` and `color` of code blocks |
| `pre .keyword` `.string` `.comment` `.number` `.added` `.removed` | `color` of these parts of code, see [below](#code-in-colors) |
| `pre .marked` | `background` of the lines of code that stand out |
| `li::marker` | `color` of a list's bullets |
| `.title-page` | `display: block` sets the document's `title` and `author` on a page of their own; `font-size`, `width`, `color`, `background` |
| `.section-page` | the same for a page with nothing but a heading, where headings start new pages |
| `.address` | the head of a [letter](syntax.md#letters): `display: block` sets it for documents with a `to`; `top` and `left` of the address field |
| `.note` | margin notes and chapter marks: `font` and its parts, `width`, `margin` (its left value is the gap to the text) |
| `.index` | `columns` of the index |

- `text-align` is `justify` or `left`. Flush left text is broken with care
  for an even right edge.
- `hyphens` is `auto` or `none`.
- `quotes: "„" "“"` sets German quotes in an English text, `quotes: "“" "”"`
  the other way round, `quotes: "«" "»"` French ones.

## Lengths, colors, fonts

**Lengths** are in `pt`, `pc`, `in`, `cm`, `mm`, `px`, `em`, `%` or `lh` (the
line height), and `calc(1em - 1pt)` adds and subtracts. In a font size, `em` and
`%` refer to the size of the text.

**Colors** are `#127CA6`, `#17A`, `rgb(18 124 166)`, one of the basic names
(`black`, `gray`, `red`, `navy` …) or `var(--name)`. A color named in `:root`
can also be used in the document, in chapter marks and margin notes:
`>>(\{accent}m)`. The defaults name `mato_dark_red`, `mato_dark_blue`,
`mato_dark_green` and `mato_dark_yellow`, short `mdr`, `mdb`, `mdg` and `mdy`,
and `mato_dark_brown`.

**Backgrounds** of pages are a color, or bands of colors with hard edges, written
as a CSS gradient in which each color starts where the last one ends:
`linear-gradient(to right, red 10pt, white 10pt)` is a red stripe down the left
side, `linear-gradient(105deg, red 80%, navy 80%)` a slanted edge. mato does not
blend colors.

**Fonts** are the ones `mato fonts install` has made; `mato fonts` lists
them by the names that a style sheet uses.
From a list, `font-family: "Iosevka Curly Slab", "IBM Plex Mono", monospace`,
mato takes the first one that is installed. `serif`, `sans-serif` and
`monospace` stand for Source Serif, IBM Plex Sans and IBM Plex Mono. A
`font-weight` of 600 or more is bold.

`mato fonts install` downloads the fonts of the built-in styles, Alegreya, IBM
Plex Sans and Mono, Source Serif, Roboto Condensed and Grenze Gotisch, and STIX Two Math for formulas, in fixed
versions and checked by SHA-256. What your system already has is used instead;
with `--no-download` it uses only that. Iosevka, Inter and IBM Plex Serif are
taken from the system if they are there, but not downloaded.

## The line grid

mato sets every line on a grid, so that lines on facing pages are level.
Vertical space therefore counts in whole lines: `margin: 1lh 0 0` is a blank line
between paragraphs, and other values are rounded to lines. A large heading
takes as many lines as it needs. The line height itself grows by a hair until
the last line of a full page sits exactly on the bottom margin.

## Page numbers, headers and footers

Without a word about it, the page number stands centered below the text. The
margin boxes of CSS put something else there: `@top-left`, `@top-center`,
`@top-right`, `@bottom-left`, `@bottom-center` and `@bottom-right`, inside
`@page`:

```css
@page {
  @top-left     { content: "On tools"; font-size: 8pt; color: gray; }
  @bottom-right { content: counter(page) " / " counter(pages); }
}
```

`content` is text in quotes, `counter(page)`, `counter(pages)`, or `none`. As
soon as there is a margin box, the default page number is gone, so
`@page { @bottom-center { content: none; } }` leaves the pages without
numbers. A title page has none in any case.

`string(chapter)` is the main heading (`#`) the page is under, `string(section)` the one below it
(`##`), with their numbers if they have any. If one begins on the page, it is the first
that does. With `first-except` such a page has none, as is usual where a chapter starts:

```css
@page {
  @top-left      { content: string(chapter, first-except); }
  @top-right     { content: string(section, first-except); }
  @bottom-center { content: counter(page); }
}
```

## Columns

A style sheet can set the whole text in columns, and say what goes across all of them:

```css
body   { columns: 2; column-gap: 1.5em; }
h1     { column-span: all; }
.index { columns: 2; }
```

- `columns` on `body` is the number of columns, up to six. This line is all you need: the gap between the columns and the
  two lines below it are shown with the values that they have anyway.
- `column-span: all` sets the main headings across all columns; with `none` they stay in their column.
- `.index` is the [index](syntax.md#index), which has columns of its own.

To set only a part of a text in columns, use [`//columns`](syntax.md#columns) in the document.

## Code in colors

Code whose [language is given](syntax.md#code-in-colors) has colors without any style sheet. On a dark ground mato takes lighter
ones by itself. To choose your own, name the part of the code:

```css
pre .keyword { color: #7A3E9D; }
pre .string  { color: #448C27; }
pre .comment { color: #777777; }
pre .number  { color: #0F6A8F; }
pre .marked  { background: #E4F0FA; }
```

- `.added` and `.removed` are the lines of a `diff`.
- `.marked` is the ground behind [lines that stand out](syntax.md#lines-that-stand-out).
- `color: inherit` gives a part the color of the rest of the code.

One line turns all these colors off, for example for a black and white print:

```css
:root { --code-colors: none; }
```

## Slides

`mato --style slides talk.md` makes slides, 16 by 9 centimetres, which any PDF
viewer shows full screen:

````markdown
---
title: Setting pages
author: A. Writer
---

# Why

- plain text in
- a page out

# How

```pikchr
box "Markdown" fit; arrow; box "PDF" fit
```
````

`title` and `author` become the title slide, every `#` starts a new slide with
its title in the same place, a `#` with nothing below it becomes a section slide, and `//pagebreak` starts one without a title. Diagrams
and images are as wide as the slide allows; `![…|200x120](…)` sets a size
instead. What does not fit goes on to the next slide.

The colors have names. A sheet of your own next to the talk changes them all:

```css
@import "slides";
:root { --accent: #00A676; --second: #F9C80E; --ink: #1B1B3A; }
```

Everything else is a line in the style sheet, too, so your own can do the same: the
chapters of a book, for example, start on new pages with
`h1 { break-before: page; }`.

## Colors of alerts

[Alerts](syntax.md#alerts) such as `> [!NOTE]` have one color each, for their title and the bar beside them. A style sheet names others:

```css
:root {
  --alert-note: #0F6A8F;
  --alert-tip: #35701F;
  --alert-important: #7A3E9D;
  --alert-warning: #8F5A00;
  --alert-caution: #A32A2A;
}
```

These are mato's own. Where the text is light on dark, they are lighter.

## The HTML page

`mato html` puts the same sheet into the page, on top of its own basic one.
What is meant for the web alone goes into `@media screen { … }`, where any CSS
is allowed and the PDF does not look; `@media print { … }` is for the
PDF alone. `@font-face` rules are for the web, too.

Outside of `@media screen`, mato says when it does not know something:

```
mato: style.css:4: 'text-decoration' of h2 does nothing in the PDF (for the web alone: @media screen { … })
```

## From preamble.mom

Until version 0.2 the page setup was a file `preamble.mom`. mato still reads one
when there is no `style.css`, and `mato styles convert preamble.mom >
style.css` turns it into a style sheet that gives the same pages.
