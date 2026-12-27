# mato-html(1)

## NAME

mato-html - writes a Markdown document as a web page

## SYNOPSIS

`mato html` _FILE.md_ [`-o` _OUT.html_] [`-w`] [`--style` _STYLE_]... [`--no-style`] [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`] [`--justif`]

## DESCRIPTION

**mato html** writes the document as one page of HTML to standard output. The
page has its style in itself: the same style sheet that dresses the PDF also dresses
the page. Pictures stay where they are, named as in the document.

What only paper has, such as page numbers, is left out; `mato html` puts notes and
columns where a browser can show them.

## OPTIONS

- `-o` _OUT.html_\
  writes into this file.

- `-w`, `--watch`\
  writes it again whenever the document, its style sheet or its sources are saved. Needs `-o`.

- `-s`, `--style` _STYLE_\
  a built-in page style or a style sheet, as for [**mato**(1)](mato.md).

- `--no-style`\
  mato's defaults, whatever `style.css` there is.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  the language, for quotation marks and hyphenation.

- `--justif`\
  lets the page load a script from cdn.jsdelivr.net that breaks the lines of
  whole paragraphs, as the PDF has them. Without it the page loads nothing from other servers.

## EXIT STATUS

`0` when the page is written, `1` when it could not be, `2` when the command line is wrong.

## EXAMPLES

```sh
mato html report.md > report.html
mato html -w -o report.html report.md
```

## SEE ALSO

[**mato**(1)](mato.md), [**mato-styles**(1)](mato-styles.md)
