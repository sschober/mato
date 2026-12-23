# mato-fonts(1)

## NAME

mato-fonts - lists the fonts mato can use, and installs them

## SYNOPSIS

`mato fonts` [`list`]\
`mato fonts install` [`--reinstall`] [`--no-download`] [`--data` _DIR_]

## DESCRIPTION

**mato fonts**, or **mato fonts list**, prints the font families that are installed, by the names that
`font-family` in a style sheet uses, with their faces. Those that mato knows but does not find come after them, and
then the font for formulas.

**mato fonts install** fills mato's data directory with fonts and hyphenation patterns. It takes the
fonts that are installed on the system. The free fonts of the built-in styles, and STIX Two Math for formulas, that are not there it
downloads, in fixed versions and checked by SHA-256; this needs **curl**(1), and `unzip` for one of them. Others,
such as Inter and Iosevka, are taken from the system only.

## OPTIONS

- `--no-download`\
  uses only font files that are on this computer.

- `--reinstall`\
  makes the fonts again that are installed already.

- `--data` _DIR_\
  a copy of the directory `data` of mato's source, with the hyphenation patterns.

- `-h`, `--help`\
  prints a summary.

## FILES

- `~/.local/share/mato`\
  the data directory, with `fonts` and `hyphen` in it. `MATO_DATA_DIR` names another one.

## EXAMPLES

```sh
mato fonts install
mato fonts
```

## SEE ALSO

[**mato**(1)](mato.md), [**mato-check**(1)](mato-check.md), [**mato-styles**(1)](mato-styles.md)
