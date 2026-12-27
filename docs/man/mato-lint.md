# mato-lint(1)

## NAME

mato-lint - finds mistakes in the markup of a document

## SYNOPSIS

`mato lint` [_FILE_]...

## DESCRIPTION

mato never refuses a document: where the markup is wrong, it guesses and goes on. **mato lint** says where it
had to. Without a file, or with `-`, it reads standard input.

It finds

- marks that are opened and never closed: `_`, `*`, `"`, `{`, `^(`, `>(`, `[`, a backquote and `\{`,
- pictures without a proper description or target,
- `---` lines that do not enclose a meta data block,
- `//` commands mato does not know, and misspelt keys in the meta data,
- pictures that are not there,
- large initials that are not at the start of a paragraph,
- links to a heading that is not there,
- citations of works that are not in the bibliography,
- colors outside of a chapter mark.

Each mistake is a line in the form that editors and **grep**(1) `-n` use:

```
report.md:12:5: warning: ...
```

The numbers are the line and the column. Files that the document includes with `//include` are checked with it, and named.

## OPTIONS

- `-h`, `--help`\
  prints a summary.

## EXIT STATUS

- `0`\
  There is nothing to report.

- `1`\
  There are mistakes.

- `2`\
  A file could not be read.

## SEE ALSO

[**mato**(1)](mato.md), [**mato-fmt**(1)](mato-fmt.md)
