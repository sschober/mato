# mato(1)

## NAME

mato - typesets Markdown into PDF

## SYNOPSIS

`mato` _FILE.md_ [`-o` _OUT.pdf_] [`-w`] [`--style` _STYLE_]... [`--no-style`] [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`] [`--image-dpi` _N_]\
`mato` _COMMAND_ [_ARGUMENT_]...

## DESCRIPTION

**mato** sets a Markdown document like a book: it breaks each paragraph into
lines as a whole, hyphenates, kerns, and writes the PDF itself. The PDF gets the
document's name and stands next to it.

The document says what things are, a style sheet says what they look like. It is
written in CSS. mato takes the first it finds of `style.css` next to the document and
`~/.config/mato/style.css`; without one it sets an A4 page with its own fonts.

Before the first document, **mato fonts install** has to fetch the fonts and
the hyphenation patterns.

## COMMANDS

- `mato new` _FILE.md_\
  writes a short document to begin with. See [**mato-new**(1)](mato-new.md).

- `mato html` _FILE.md_\
  writes the document as a web page. See [**mato-html**(1)](mato-html.md).

- `mato epub` _FILE.md_\
  writes the document as an e-book. See [**mato-epub**(1)](mato-epub.md).

- `mato lint` [_FILE_]...\
  reports unclosed markup and other mistakes. See [**mato-lint**(1)](mato-lint.md).

- `mato fmt` _FILE.md_\
  writes the document in canonical form. See [**mato-fmt**(1)](mato-fmt.md).

- `mato serve` _FILE.md_\
  shows the pages in a browser, again after every save. See [**mato-serve**(1)](mato-serve.md).

- `mato lsp`\
  a language server: warnings and suggestions in an editor. See [**mato-lsp**(1)](mato-lsp.md).

- `mato edit` _FILE.md_\
  opens an editor beside a live preview. See [**mato-edit**(1)](mato-edit.md).

- `mato styles`\
  lists the built-in page styles, prints one or sets samples. See [**mato-styles**(1)](mato-styles.md).

- `mato fonts`\
  lists the fonts and installs them. See [**mato-fonts**(1)](mato-fonts.md).

- `mato check`\
  says whether everything mato needs is installed. See [**mato-check**(1)](mato-check.md).

- `mato man` _FILE.md_\
  writes a man page; `mato man install` installs mato's own. See [**mato-man**(1)](mato-man.md).

- `mato completions` _SHELL_\
  prints what fish, bash or zsh needs to complete all this. See [**mato-completions**(1)](mato-completions.md).

- `mato help`, `mato version`\
  print a summary of all this, and the version.

## OPTIONS

- `-o` _OUT.pdf_\
  the name of the PDF.

- `-w`, `--watch`\
  sets the document again whenever it, a file it includes, its style sheet or its bibliography is saved,
  until it is interrupted.

- `-s`, `--style` _STYLE_\
  a built-in page style, such as `modern`, or a style sheet. It takes the place of `style.css` and of a `style` the document names.
  Given again, the later one changes the one before.

- `--no-style`\
  mato's defaults, whatever `style.css` there is.

- `--image-dpi` _N_\
  leave photos only as many pixels as _N_ to the inch need, 36 to 2400: 300 is enough for print, 150 for the screen.
  Without it, or with `none`, they have all of theirs, unless the style sheet says otherwise.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  the language, for hyphenation and quotation marks. Without it `lang` in the document, else the style
  sheet's counts, else mato goes by the words of the text.

- `-h`, `--help`\
  prints a summary. After a command it prints that command's.

- `-v`, `--version`\
  prints the version.

## EXIT STATUS

- `0`\
  The PDF is written. Warnings about it, such as a missing picture, go to standard error.

- `1`\
  It could not be set or written.

- `2`\
  The command line is wrong, or there is no such document.

## ENVIRONMENT

- `MATO_DATA_DIR`\
  directories with fonts and hyphenation patterns, separated by colons, to look in before the others.

- `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`\
  take the place of `~/.local/share`, `~/.config` and `~/.cache` below.

- `MATO_NO_FONT_CACHE`\
  With `1`, mato keeps no cache of what it has read from the fonts.

- `MATO_WORDS`\
  a list of words by which mato finds the joints of long compounds, instead of `~/.local/share/mato/words.txt`.

## FILES

- `style.css`\
  the style sheet, next to the document.

- `~/.config/mato/style.css`\
  the one for documents that have none.

- `~/.local/share/mato`\
  the fonts and hyphenation patterns. `/usr/local/share/mato` and `/usr/share/mato` are searched after it.

- `~/.cache/mato`\
  can be deleted at any time.

## EXAMPLES

Set a document, and again after each change:

```sh
mato -w report.md
```

Set it in German, in another style and under another name:

```sh
mato --style modern --lang de -o bericht.pdf report.md
```

Start a style sheet of one's own:

```sh
mato styles show modern > style.css
```

## SEE ALSO

[**mato-check**(1)](mato-check.md), [**mato-completions**(1)](mato-completions.md), [**mato-edit**(1)](mato-edit.md), [**mato-lsp**(1)](mato-lsp.md), [**mato-serve**(1)](mato-serve.md), [**mato-fmt**(1)](mato-fmt.md),
[**mato-epub**(1)](mato-epub.md), [**mato-fonts**(1)](mato-fonts.md), [**mato-html**(1)](mato-html.md), [**mato-lint**(1)](mato-lint.md),
[**mato-man**(1)](mato-man.md), [**mato-new**(1)](mato-new.md), [**mato-styles**(1)](mato-styles.md)

The markup and what a style sheet can say are described at
<https://sschober.github.io/mato/>.
