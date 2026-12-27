# mato-new(1)

## NAME

mato-new - writes a short document to begin with

## SYNOPSIS

`mato new` _FILE.md_ [`--style` _NAME_] [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`]

## DESCRIPTION

**mato new** writes a document with everything in its place: a letter with both addresses, slides with a section,
a book with chapters and contents, or a plain text with a list, a table and a footnote. What it says is to be
replaced.

The style is noted at the beginning of the document (`style: letter`), so `mato` _FILE.md_ is all it takes to set it.
A file that is there already is left alone. _FILE_ without an ending gets `.md`.

## OPTIONS

- `-s`, `--style` _NAME_\
  the page style, one of those **mato styles** lists. Without it the document has none of its own.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  the language of the document. Without it, it is the system's, or English.

- `-h`, `--help`\
  prints a summary.

## EXAMPLES

```sh
mato new talk.md --style slides
mato -w talk.md
```

## SEE ALSO

[**mato**(1)](mato.md), [**mato-edit**(1)](mato-edit.md), [**mato-styles**(1)](mato-styles.md)
