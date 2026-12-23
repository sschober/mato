# mato-styles(1)

## NAME

mato-styles - lists the built-in page styles, or prints one

## SYNOPSIS

`mato styles` [`list`]\
`mato styles show` _NAME_\
`mato styles samples` [_DIR_]\
`mato styles convert` _FILE_

## DESCRIPTION

A page style is a style sheet that mato brings along. `mato --style` _NAME_ sets a document in it.

- `list`\
  prints each style with what it is like. `mato styles` alone does the same.

- `show` _NAME_\
  prints the style sheet, to be saved as `style.css` and changed.

- `samples` [_DIR_]\
  sets a sample page in each style, as _DIR_`/`_NAME_`.pdf`. Without _DIR_ they go to `mato-styles`.

- `convert` _FILE_\
  prints an old `preamble.mom` as a style sheet.

## OPTIONS

- `-h`, `--help`\
  prints a summary.

## EXAMPLES

A style sheet does not have to repeat the style it starts from:

```css
@import "book";

@page { size: A5; }
h2    { color: #D3321D; }
```

## SEE ALSO

[**mato**(1)](mato.md), [**mato-fonts**(1)](mato-fonts.md)
