# mato-man(1)

## NAME

mato-man - makes a man page from Markdown

## SYNOPSIS

`mato man` _FILE.md_ [`-o` _OUT_]\
`mato man install` [_DIR_]

## DESCRIPTION

**mato man** _FILE.md_ writes a document as a man page, in the language that **man**(1) reads, to standard output.

**mato man install** installs the pages about mato itself, such as this one, in the directory `man1` under
_DIR_. Without _DIR_ that is `~/.local/share/man`.

## WRITING A PAGE

The document is ordinary Markdown. A few things have a meaning here:

- `# name(1)`\
  The first heading is the page's name and section.

- `## NAME`\
  Headings of the second level are the sections, those of the third their parts. In NAME stands the name, a dash and one
  sentence, for **whatis**(1).

- a list item whose first line ends in `\`\
  The first line is an option, the rest of the item is indented below it. Other items have a bullet.

- `code`, `_italic_`\
  Code is bold, for what is typed as it stands. Italics are for what the reader puts in its place.

- meta data\
  `date`, `source` and `manual` go into the page's head and foot.

A picture has no place on a man page; its caption stays. Of links the text stays, and the address if it is one on the web.

## OPTIONS

- `-o` _OUT_\
  writes into this file.

- `-h`, `--help`\
  prints a summary.

## EXIT STATUS

`0` when the page is written, `1` when it could not be, `2` when the command line is wrong.

## EXAMPLES

```
# greet(1)

## NAME

greet - says hello

## SYNOPSIS

`greet` [`-l`] _NAME_

## OPTIONS

- `-l`, `--loud`\
  says it loudly.
```

```sh
mato man greet.md -o greet.1
man ./greet.1
```

## SEE ALSO

[**mato**(1)](mato.md), **man**(1)
