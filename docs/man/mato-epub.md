# mato-epub(1)

## NAME

mato-epub - writes a Markdown document as an e-book

## SYNOPSIS

`mato epub` _FILE.md_ [`-o` _OUT.epub_] [`--style` _FILE.css_]... [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`]

## DESCRIPTION

**mato epub** writes the document as an EPUB 3 file next to it, for e-readers and the book programs of phones and computers.

Every heading of the first level (`#`) begins a chapter on a new page, and the headings make the
table of contents. Notes stand at the end of their chapter; many readers show them in a small window. Pictures go into the
book when they are PNG, JPEG, GIF, WebP or SVG files.

Typeface, size and margins are the reader's to choose, so the page style of the PDF is not used.

## META DATA

The block at the start of the document can say what the book is called:

- `title`\
  its title, also on a title page. Without it, the first heading is the title.

- `author`\
  who wrote it.

- `cover`\
  a picture for the cover, a PNG or JPEG file.

## OPTIONS

- `-o` _OUT.epub_\
  writes into this file.

- `-s`, `--style` _FILE.css_\
  a style sheet for the book, in addition to mato's own. It can be given more than once.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  the language, for quotation marks, hyphenation and reading aloud.

## EXIT STATUS

`0` when the book is written, also when a picture or link had to be left out (a warning says which), `1` when it could not be, `2` when the command line is wrong.

## EXAMPLES

```sh
mato epub book.md
mato epub --lang de -o roman.epub roman.md
```

## SEE ALSO

[**mato**(1)](mato.md), [**mato-html**(1)](mato-html.md)
