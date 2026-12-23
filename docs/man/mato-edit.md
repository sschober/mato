# mato-edit(1)

## NAME

mato-edit - edits a document beside a live preview

## SYNOPSIS

`mato edit` _FILE.md_

## DESCRIPTION

**mato edit** opens the document in an editor with its PDF beside it. The PDF is set again after
every save. When the editor is closed, the preview goes, too. A document that is not there is made.

It works in two terminals: WezTerm, where `termpdf.py` shows the PDF in a pane of the same window,
and Alacritty.

## OPTIONS

- `-h`, `--help`\
  prints a summary.

## ENVIRONMENT

- `EDITOR`\
  the editor.

## SEE ALSO

[**mato**(1)](mato.md), whose option `-w` does the same without a terminal's help.
