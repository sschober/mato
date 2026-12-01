# mato syntax reference

mato reads a small markdown dialect. Most of it looks like ordinary
markdown, and some of it is mato's own (footnotes, margin notes, drop caps,
chapter marks, small caps, `//` groff lines). This page lists every
construct the parser knows, what it turns into, and which renderer supports
it.

Renderers:

- **groff**: `matogro`, through mom and troff; for comparison only.
- **grout**: `matogrout`, mato's own typesetter, no troff.
- **HTML**: `matohtml`.

Run `matolint FILE…` to check a file without rendering it.

## Blocks

### Paragraphs and line breaks

A blank line starts a new paragraph. A single line break inside a
paragraph is only where the source was wrapped, and the text keeps flowing.
A blank line directly before a heading starts no extra paragraph.

### Headings

```
# Level one
## Level two
### Level three
#### Level four
```

| Source | default document | `doctype: CHAPTER` | `doctype: SLIDES` |
|---|---|---|---|
| `#` | heading 1, with a rule under it | chapter title, new chapter | new slide with its title |
| `##` | heading 2 | heading | heading |
| `###` | heading 3 | heading | heading |
| `####` | a note in the left margin, next to the following paragraph | heading | heading |

The look (font, size, caps, letter spacing) comes from the preamble's
`.HEADING_STYLE` (see the README). A heading that directly follows another
heading gets no extra space between them.

**Anchors.** `# Title/name/` gives the heading the anchor `name`, a target
for internal links. The name has no spaces. Only a trailing `/name/` counts
as an anchor, so `### CI / CD` is a plain heading with a slash in it.

**Bookmarks.** In the PDF (groff and grout) every heading of levels one
to three is a bookmark, nested by level, and the PDF opens with the
bookmarks shown.

### Lists

```
- first item
  continued on an indented line
  - nested item (two more spaces)
- second item
* items may also start with *
```

An item starts with `- ` or `* ` at the start of a line. Each nesting level
adds two spaces of indentation. A line indented to the item's text level
continues the item. Text right after a list, without a blank line, goes
on without a first-line indent.

### Code blocks

````
```rust
fn main() {}
```
````

The block ends at a line of three backticks. The type after the opening
fence is optional. The type `pikchr` (or `pic`) draws the block as a
diagram with [Pikchr](https://pikchr.org/), a language in the spirit of pic:
centered like an image, at Pikchr's scale and at most as wide as the line,
labels in the text font, inline SVG in HTML. A block Pikchr cannot draw stays
code, with a warning that points into it. The text inside other blocks is
kept as it is, backticks included, in the code font, indented by the
paragraph indent. Lines are not broken.

### Meta data block

```
---
title: Why mato?
author: Sven Schober
doctype: CHAPTER
cover: TITLE AUTHOR
auto relocate toc: AFTER_COVER
---
```

A meta data block is a `---` line, then `key: value` lines, then a closing
`---` line. `doctype` selects the document type (`DEFAULT`, `CHAPTER`,
`SLIDES`, `LETTER`). Every other key becomes a mom macro: it is uppercased,
spaces become `_`, so `auto relocate toc: AFTER_COVER` turns into
`.AUTO_RELOCATE_TOC AFTER_COVER` (groff only). Slides can have one block per
slide.

A `---` line that is not followed by such a block is an em dash, and
`matolint` warns about it.

### Images

```
![Caption](picture.jpg)
![Caption|200x120](drawing.svg)
```

The optional `|WIDTHxHEIGHT` gives the size in points (the default is
100x100). The image is centered, with the caption below it in small grey
italics, and goes to the top of the next page when it does not fit (mom's
float); the text after it fills the page. PDF is embedded directly, SVG is
converted to PDF first (`rsvg-convert`); other formats leave the space
empty with a warning. HTML uses an `<img>`.

### Chapter marks

```
>>(\{mato_dark_green}s)
```

A chapter mark is a line of its own. It puts a large letter in the right
margin and a huge pale copy of it as a watermark lower on the page (groff,
grout and HTML). The optional `\{color}` at its start colors the letter. The
color names come from the preamble's `.NEWCOLOR`. The diary uses chapter
marks as the weekday's initial.

### groff lines

```
//.hcode ä ä
```

A line starting with `//` passes the rest of the line to groff unchanged.
Use it for requests the markup has no syntax for. grout sets the requests
that move text: `.SP`/`.sp`/`.ALD` (space in lines; other lengths are
rounded to whole lines, since grout keeps the line grid), `.ne` and
`.NEWPAGE`/`.bp`; it ignores `.hcode` and warns about anything else. HTML
leaves these lines out, and `matofmt` keeps them.

## Inline markup

| Source | Result | Notes |
|---|---|---|
| `_italic_` | *italic* | |
| `*bold*` or `**bold**` | **bold** | `_*both*_` or `*_both_*` is bold italic |
| `{Small Caps}` | small caps | capitals stay capitals, lowercase letters become small capitals; a word of two or more capitals and no lowercase letter (`{USB}`, `{USB-C}`) becomes small capitals throughout. Needs a font with `.sc` glyphs |
| `` `code` `` | code font | contents are not parsed |
| `"quoted"` | typographic quotes | |
| `--` / `---` | en dash – / em dash — | |
| `word^(footnote text)` | footnote | write it right after the word, without a space |
| `>(margin note)` | note in the right margin | a space after the closing `)` is dropped; a `\{color}` at its start colors it |
| `%Initial` | drop cap, two lines deep | only at the start of a line; `%%I` makes it three lines deep |
| `[text](https://…)` | link | the URL may contain balanced parentheses; a clickable PDF link in the link color |
| `[text](#name)` | internal link | to a heading with the anchor `/name/` |

Footnotes, margin notes and chapter marks may contain other inline markup,
and they may contain balanced parentheses: `^(see (p. 3) there)`.

**Old-style figures.** Digits in running text use the font's old-style
figures automatically. Headings and code are left as they are and show
the font's default figures.

**Escaping for groff.** A `.` or `'` at the start of a line is escaped
automatically, so it can never start a troff request.

## Errors

The parser never stops at a markup error. An opener without its closer
before the end of the paragraph is kept as plain text: `_`, `*`, `"`, `{`,
`^(`, `>(`, `[`, `![`, `` ` `` and `\{`. Every renderer then prints a
warning on stderr, and `matolint` reports the same problem:

```
entry.md:12:7: warning: unclosed italic '_', taken as text
```

`matolint` also checks the finished document:

- links to an `#anchor` that no heading defines
- a `\{color}` outside a chapter mark or margin note (it only works at their start)
- a `---` line that is not a meta data block
- a `%` drop cap that is not followed by a letter

It exits with 1 if it found anything, and 2 if a file could not be read.

There is no backslash escape. To write a markup character as text, put it
in `code`, or rely on the rule above: an `_` or `*` without a partner in the
same paragraph stays text, but you get a warning. Watch out for two
underscores in one paragraph, as in `snake_case and more_words`: the text
between them becomes italic.

## Support by renderer

| Construct | groff | grout | HTML |
|---|---|---|---|
| headings, paragraphs, italic, bold, code, quotes, dashes | yes | yes | yes |
| small caps | stand-in¹ | yes | yes (CSS) |
| footnotes, margin notes, `####` notes | yes | yes | yes |
| drop caps, chapter marks | yes | yes | yes |
| links | PDF links | PDF links | yes |
| lists, code blocks | yes | yes | yes |
| images | yes | yes (PDF, SVG) | yes |
| `//` groff lines | yes | `.SP`, `.ne`, `.NEWPAGE` | left out |
| meta data / doctype | yes | `title`, `author` as PDF document info; doctype ignored | `title` becomes the page title |

¹ troff can only use small caps glyphs that have a groff name in the font
file. Alegreya's (`a.sc` …) have none, so the groff output defines a
stand-in for each letter the document uses: capitals stay, lowercase
letters become capitals two points smaller. grout addresses the real
glyphs by their PostScript name (needs gropdf_zig 62f465b or later).
