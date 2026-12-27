# mato-serve(1)

## NAME

mato-serve - shows a document in a browser while you write it

## SYNOPSIS

`mato serve` _FILE.md_ [`--lan`] [`--open`] [`-p` _PORT_] [`--style` _STYLE_]... [`--no-style`] [`--lang` `en`|`de`|`fr`|`es`|`it`|`nl`]

## DESCRIPTION

**mato serve** shows the pages of the PDF in a browser, at the address it prints. After every save of the
document, its style sheet or its sources they are set again, and the browser stays where it was. When
something changed on a page out of sight, a button leads there. Warnings are in the bar at the top, and
`PDF` there opens the document as a PDF. No file is written. `Ctrl-C` ends it.

Only this computer can see the pages. With `--lan` others in the same network can as well, such as a phone or a
tablet, if they know the address: a part of it is secret, and it is another one each time. The connection is not encrypted.
A firewall on this computer has to let the port through.

Pictures that are PDFs themselves are shown if `pdftocairo` (of poppler) is there, else as an empty box with their name.

## OPTIONS

- `--lan`\
  lets others in the network in.

- `--open`\
  opens the browser.

- `-p`, `--port` _PORT_\
  the port to listen at. Without it: the first free one from 8017 on.

- `-s`, `--style` _STYLE_\
  a built-in page style or a style sheet, as for [**mato**(1)](mato.md).

- `--no-style`\
  mato's defaults, whatever `style.css` there is.

- `-l`, `--lang` `en`|`de`|`fr`|`es`|`it`|`nl`\
  the language, for quotation marks and hyphenation.

## EXIT STATUS

`1` when there is no port to listen at, `2` when the command line is wrong.

## EXAMPLES

```sh
mato serve --open report.md
mato serve --lan --style slides talk.md
```

## SEE ALSO

[**mato**(1)](mato.md), whose option `-w` writes the PDF again after every save, [**mato-edit**(1)](mato-edit.md)
