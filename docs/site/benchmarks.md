# Benchmarks

The same text, on the same page, in the same typeface, set by mato, by groff and by LaTeX. It is
*The Time Machine* by H. G. Wells, from 1895: first its opening four chapters, then the whole book.
All three get an A5 page with lines 108 mm wide, Alegreya in 11 points on 14, English
hyphenation, and one space after a sentence.

mato's own author made this comparison. The scripts and the text are in
[docs/benchmarks](https://github.com/sschober/mato/tree/main/docs/benchmarks), so you can check it.

## How long it takes

[[chapters]]

[[book]]

Each bar is the median of ten runs for the chapters and of three for the book, from the source to the
finished PDF, after one run that does not count.

mato's lead is largest on short texts. Much of LuaLaTeX's time goes by before the first
page: it loads its format, its packages and the fonts. pdfLaTeX starts much faster, and takes
about as long as mato for each further page. It cannot read these OpenType fonts, though, so it sets
the text in its own Computer Modern and is here for its time only. LaTeX ran once each time; a text with
references or a table of contents needs two or three runs.

## How the pages look

[[pages]]

Page 2 of each. Click one for the PDF with all four chapters.

groff fills one line after the other and never goes back, so a long word at the end of a line leaves wide
gaps in it. mato and LaTeX break a paragraph as a whole. Both also let hyphens and
commas hang a little into the margin and stretch letters by a hair where that helps; LaTeX does it with
the package microtype. groff does not join T and h, since it knows only the ligatures that begin with f.

## In numbers

Measured from the PDFs, the same way for all: how wide the spaces in each justified line are, compared
with the space the typeface itself has.

[[quality]]

LuaLaTeX with microtype sets the most even lines here, and hyphenates least. mato comes close: it has a few more wide
lines and more hyphens, but fewer paragraphs that end in a scrap of a word, and no
line with very tight spaces. LuaLaTeX without microtype, as it comes, leaves some lines sticking out of the
margin and asks its author to look after them. groff's lines are the loosest.

## What this does not show

- LaTeX and groff can do far more than mato: LaTeX has mathematics and thousands of packages, groff has
  formulas, drawings and manual pages. If you need those, a fraction of a second is no reason to
  go without.
- This is one text in one language, in lines of a comfortable width. Narrow columns or
  German words would give other numbers.
- An expert gets more out of groff and LaTeX than these plain settings do.
- groff reads Alegreya from a description that mato's older versions made for it, with all kerning pairs.
  A shorter one would load faster.

## Do it yourself

```sh
docs/benchmarks/run.sh
```

It says at its top what it needs. The numbers above come from these versions and this computer:

[[versions]]
