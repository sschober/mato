# Accessibility

Not everybody reads a PDF with their eyes. This page shows what mato puts into its PDFs and web pages for
people who have them read aloud, enlarge them or read them in braille, how that is checked, and what is up to you.

## What is in the PDF

To a program, the pages of a plain PDF are letters at certain places, and nothing more. What is a heading, where a column
ends and which number belongs to which table, it has to guess. mato writes that down beside the pages, in what is
called a tagged PDF. You do not have to turn it on. This text:

```markdown
# Tomatoes

They came from Mexico^(As did the word.) by ship.

- San Marzano
- Beefsteak

![A ripe tomato](tomato.svg)
```

has this structure in its PDF:

```
Document
  H1          Tomatoes
  P           They came from Mexico1 by ship.
  Note        1 As did the word.
  L
    LI
      Lbl     •
      LBody   San Marzano
    LI
      Lbl     •
      LBody   Beefsteak
  Figure      in words: "A ripe tomato"
    Caption   A ripe tomato
```

A screen reader can jump from heading to heading with it, say how many items a list has, and read a table cell by
cell with the name of its column. These parts have a mark of their own:

| In the document | In the PDF |
|---|---|
| headings | `H1` to `H6`, by their level |
| paragraphs, quotations | `P`, `BlockQuote` |
| lists, also in lists | `L`, with the mark and the text of each item apart; a task's box is read as ticked or not |
| tables | `Table`, with the cells of the first row as the heads of their columns, and the caption |
| pictures and diagrams | `Figure`, with the caption as the picture in words; for a diagram also what is written in it |
| footnotes and margin notes | `Note`, after the paragraph they belong to |
| code | `Code`, line by line, with its indentation |
| links | `Link`, with the address or the text of the link |
| contents, index | `TOC`, `Index` |

- **The order of reading** is that of your text, also where the page has columns, or where a picture has moved to the next page.
- **The words** are whole: the spaces between them are in the text, not just gaps on the page.
- **The language** is in the PDF, so that it is read with the right voice.
- **What is only there for the eye**, such as lines, page numbers, the head of a table repeated on the next page or a large
  chapter letter in the margin, is marked as that and is not read.

## What is in the web page and the e-book

`mato html` writes the elements that HTML has for these things: `<h1>`, `<ul>`, `<table>` with `<th>`, `<figure>` with the
caption as the picture's `alt` text, and the language of the page. Its colors follow the reader's choice of light or dark.

An e-book from `mato epub` has the same elements, and a table of contents of its headings. It says in its data
whether it can be read without seeing its pictures. Notes are marked as notes, so that a reader can show them where they are
called for.

## How it is checked

[veraPDF](https://verapdf.org) is a free program that checks PDFs against the ISO standards. mato's PDFs say that they are
PDF/A-2a, the standard for archives in the level for accessible documents, and veraPDF confirms that for the
tutorial, the reference and all examples of the [showcase](showcase.html).

PDF/UA is a standard for accessibility alone. mato's PDFs do not say that they meet it, for part of it no program
can check, such as whether a picture's description describes it. The rules that a program can check are kept if
the document has a title or a heading, and its headings leave out no level.

## What is up to you

Some of it only the author can do:

- **Describe your pictures.** The text in the brackets of `![…](picture.jpg)` is what is read instead of the picture. A
  picture without one is taken for an ornament and passed over.
- **Leave out no heading level.** Begin with `#`, and put a `###` only below a `##`.
- **Say the language.** English is the default; German has `lang: de` in the meta data, `--lang: de` in the style sheet or `--lang de` when
  you call mato.
- **Give the document a title** in its [meta data](syntax.html#meta-data-block). Without one, the first heading is its title.
- **Mind the contrast.** Your style sheet can set any color. Pale gray on white is hard to read for many.

## What is missing

Three things do not work yet:

- Italics and bold are not marked: a screen reader does not say that a word stands out.
- Words of another language within the text are read with the voice of the document's language.
- mato has not been tried with every screen reader. If something is read wrong, please
  [report it](https://github.com/sschober/mato/issues).
