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

## Where mato looks

1. `--style STYLE` on the command line: a built-in style or a file. It can be
   given several times, each on top of the one before.
2. `style.css` next to the document.
3. `~/.config/mato/style.css`.
4. Otherwise mato's defaults: A4, Alegreya 11 pt, English.

`--no-style` skips 2 and 3. `--lang en|de` overrules the style's language.

## Built-in styles

| Name | |
|---|---|
| `classic` | a quiet book page in Alegreya, justified, indented paragraphs |
| `book` | an A5 reading page in Source Serif, generous leading |
| `diary` | mato's own A5 page, Alegreya with Grenze Gotisch margin notes (German) |
| `modern` | IBM Plex Sans, flush left, space between paragraphs, a red accent |
| `swiss` | a strict grid in Inter, wide left margin, hierarchy by weight alone |
| `technical` | IBM Plex Serif text, Plex Sans headings, Plex Mono code |
| `editorial` | a magazine page, Alegreya flush left, big red title, wide note margin |
| `letter` | an A4 letter in Source Serif, flush left, a blank line between paragraphs |
| `notes` | compact A5 notes in IBM Plex Sans, flush left |

`mato styles show modern` prints one. There are two ways to make it your own:
start your sheet with `@import "modern";` and write only what differs, or
save the whole with `mato styles show modern > style.css` and edit it.

## Selectors and properties

These are what the PDF knows. Every sheet starts from mato's defaults, and
the last declaration wins.

| Selector | Properties |
|---|---|
| `:root` | `--lang: en` or `de` (hyphenation and quotes); `--name: COLOR` names a color |
| `@page` | `size` (`A3` `A4` `A5` `B4` `B5` `letter` `legal` `ledger`, with `landscape`, or two lengths), `margin` and its four sides |
| `body` | `font`, `font-family`, `font-size`, `line-height`, `text-align`, `hyphens`, `quotes` |
| `p` | `text-indent`, `margin` (the space between paragraphs), `text-align`, `hyphens` |
| `h1` `h2` `h3` | `font` and its parts (`font-family`, `font-size`, `font-weight`, `font-style`), `color`, `text-transform: uppercase`, `letter-spacing`, `margin-top`, `margin-bottom`, `border-bottom` (a rule, or `none`) |
| `code` | `font-family`, `font-size`, `font-weight` |
| `a` | `color` |
| `.note` | margin notes, `####` notes and chapter marks: `font` and its parts, `width`, `margin` (its left value is the gap to the text) |

- `text-align` is `justify` or `left`. Flush left text is broken with care
  for an even right edge.
- `hyphens` is `auto` or `none`.
- `quotes: "„" "“"` sets German quotes in an English text, `quotes: "“" "”"`
  the other way round.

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

**Fonts** are the ones `mato fonts install` has made; `mato check` lists them.
From a list, `font-family: "Iosevka Curly Slab", "IBM Plex Mono", monospace`,
mato takes the first one that is installed. `serif`, `sans-serif` and
`monospace` stand for Source Serif, IBM Plex Sans and IBM Plex Mono. A
`font-weight` of 600 or more is bold.

## The line grid

mato sets every line on a grid, so that lines on facing pages are level.
Vertical space therefore counts in whole lines: `margin: 1lh 0 0` is a blank line
between paragraphs, and other values are rounded to lines. A large heading
takes as many lines as it needs. The line height itself grows by a hair until
the last line of a full page sits exactly on the bottom margin.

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
