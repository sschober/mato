# mato-check(1)

## NAME

mato-check - says whether everything mato needs is installed

## SYNOPSIS

`mato check`

## DESCRIPTION

**mato check** looks for mato's data directories, the fonts of its default layout and the hyphenation
patterns, and says what is missing. Of the other fonts it names those that are there but cannot be read.
[**mato-fonts**(1)](mato-fonts.md) lists them all and installs what is missing.

## OPTIONS

- `-h`, `--help`\
  prints a summary.

## EXIT STATUS

`0` when mato can set a document without a style sheet, `1` when something is missing for that, `2` when
the command line is wrong.

## SEE ALSO

[**mato**(1)](mato.md), [**mato-fonts**(1)](mato-fonts.md)
