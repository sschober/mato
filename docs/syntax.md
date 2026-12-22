# mato syntax reference

mato reads a small Markdown dialect. Most of it looks like ordinary
Markdown, and some of it is mato's own: footnotes, margin notes, drop caps,
chapter marks, small caps and `//` commands. This page lists every
construct, what it becomes in the PDF (`mato doc.md`) and, where that
differs, in the HTML page (`mato html doc.md`). How it all looks is the
matter of the [style sheet](style.md).

`mato lint FILE…` checks a file without setting it.

## Compared with Markdown

mato knows less than CommonMark or GitHub's Markdown, and a few marks mean
something else.

| Markdown | in mato |
|---|---|
| `#` to `###`, paragraphs, `-` and `*` lists (nested), fenced code blocks, `` `code` ``, `[text](url)`, `![caption](file)`, `_italic_`, `**bold**` | the same |
| `*text*` | **bold**, not italic |
| `####` | a note in the left margin, not a heading |
| `---` | an em dash, not a rule; at the top, meta data |
| `1.` numbered lists, `+` lists, `- [ ]` tasks | not known: text |
| `>` quotations | not known: text |
| tables | not known: text |
| `***both***`, `__bold__` | not known: `_*both*_`, `*bold*` |
| `\*` escapes, `&copy;` entities, HTML | not known: text |
| `<https://…>`, bare addresses, `[text][1]` | not known: text, no link |
| two spaces or `\` at the end of a line | not known: no line break |
| `~~struck~~`, `[^1]` footnotes | not known: text; footnotes are `^(…)` |
| PNG and JPEG images | in the HTML page only; the PDF takes PDF and SVG |

What is not known is set as it stands, without a warning.

mato has instead: footnotes and margin notes where they are written, drop caps,
small caps, chapter marks, heading anchors, Pikchr diagrams and `//` commands.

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

| Source | Result |
|---|---|
| `#` | heading 1, in the default style with a rule under it |
| `##` | heading 2 |
| `###` | heading 3 |
| `####` | a note in the left margin, next to the following paragraph |

A heading that directly follows another heading gets no extra space
between them.

**Anchors.** `# Title/name/` gives the heading the anchor `name`, a target
for internal links. The name has no spaces. Only a trailing `/name/` counts
as an anchor, so `### CI / CD` is a plain heading with a slash in it.

**Bookmarks.** In the PDF every heading of levels one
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
labels in the text font (`mono` ones in the code font), inline SVG in HTML. A block Pikchr cannot draw stays
code, with a warning that points into it. The text inside other blocks is
kept as it is, backticks included, in the code font, indented by the
paragraph indent. Lines are not broken.

### Meta data block

```
---
title: Why mato?
author: Sven Schober
---
```

A meta data block is a `---` line, then `key: value` lines, then a closing
`---` line. `title` and `author` become the PDF's document properties, and
`title` the title of the HTML page. Some styles set them on a title page. Other keys are left alone.

A `---` line that is not followed by such a block is an em dash, and
`mato lint` warns about it.

### Images

```
![Caption](picture.jpg)
![Caption|200x120](drawing.svg)
```

The optional `|WIDTHxHEIGHT` gives the size in points (the default is
100x100, unless the [style sheet](style.md) says otherwise). The image is centered, with the caption below it in small grey
italics. When it does not fit on the page, it goes to the top of the next one
and the text after it fills the page. mato embeds PDF (the first page) and
SVG; other formats leave the space empty, with a warning. HTML
uses an `<img>`, which shows whatever the browser can.

### Chapter marks

```
>>(\{mato_dark_green}s)
```

A chapter mark is a line of its own. It puts a large letter in the right
margin and a huge pale copy of it as a watermark lower on the page. The
optional `\{color}` at its start colors the letter. The
color names come from the style sheet's `:root`. The diary uses chapter
marks as the weekday's initial.

### Commands

```
//pagebreak
//space 2
//keep 5
```

A line that starts with `//` is a command to the typesetter:

| Command | |
|---|---|
| `//pagebreak` | starts a new page |
| `//space N` | N lines of extra space (default 1); a negative N moves the text up |
| `//keep N` | starts a new page unless N more lines fit on this one |

Any other command is left out, with a warning. HTML leaves all of them out, and
`mato fmt` keeps them. The names of versions before 0.3 (`.NEWPAGE`,
`.SP`, `.ne` …) still work.

## Inline markup

| Source | Result | Notes |
|---|---|---|
| `_italic_` | *italic* | |
| `*bold*` or `**bold**` | **bold** | `_*both*_` or `*_both_*` is bold italic |
| `{Small Caps}` | small caps | capitals stay capitals, lowercase letters become small capitals; a word of two or more capitals and no lowercase letter (`{USB}`, `{USB-C}`) becomes small capitals throughout. Needs a font with `.sc` glyphs |
| `` `code` `` | code font | contents are not parsed; two backslashes become one |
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

## Errors

The parser never stops at a markup error. An opener without its closer
before the end of the paragraph is kept as plain text: `_`, `*`, `"`, `{`,
`^(`, `>(`, `[`, `![`, `` ` `` and `\{`. mato then prints a
warning on stderr, and `mato lint` reports the same problem:

```
entry.md:12:7: warning: unclosed italic '_', taken as text
```

`mato lint` also checks the finished document:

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
