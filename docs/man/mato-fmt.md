# mato-fmt(1)

## NAME

mato-fmt - writes a document in canonical form

## SYNOPSIS

`mato fmt` [`--width` _N_] [_FILE.md_]

## DESCRIPTION

**mato fmt** writes the document to standard output with one way of writing each mark and with
its paragraphs filled to even lines. What the document says and how it is set stay the same. Code,
tables and comments keep their lines. Without a file it reads standard input.

The file itself is not changed, and files that it includes with `//include` are left alone.

## OPTIONS

- `--width` _N_\
  fills the paragraphs to _N_ columns. Without it, 42.

- `-h`, `--help`\
  prints a summary.

## EXAMPLES

```sh
mato fmt --width 80 report.md > new.md && mv new.md report.md
```

## SEE ALSO

[**mato**(1)](mato.md), [**mato-lint**(1)](mato-lint.md)
