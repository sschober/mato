# Benchmarks

The same texts set by mato, by groff and by LaTeX. There are two kinds of document: a novel, which is
nothing but paragraphs, and a thesis, with pictures, tables and references all over.

mato's own author made this comparison. The scripts and the text are in
[docs/benchmarks](https://github.com/sschober/mato/tree/main/docs/benchmarks), so you can check it.

## A novel

*The Time Machine* by H. G. Wells, from 1895: first its opening four chapters, then the whole book.
All three programs get an A5 page with lines 108 mm wide, Alegreya in 11 points on 14, English
hyphenation, and one space after a sentence.

[[chapters]]

[[book]]

Each bar is the median of ten runs for the chapters and of three for the book, from the source to the
finished PDF, after one run that does not count.

mato's lead is largest on short texts. Much of LuaLaTeX's time goes by before the first
page: it loads its format, its packages and the fonts. pdfLaTeX starts much faster, and takes
little longer than mato for each further page. It cannot read these OpenType fonts, though, so it sets
the text in its own Computer Modern and is here for its time only. LaTeX runs once here,
since nothing in the text refers to another page.

## A thesis

The whole book again, on A4, with what a thesis has: numbered chapters and sections, a table of contents, lists of figures and tables, 36 curves and 12 photographs,
20 tables, numbered captions, references to them and to pages, 60 footnotes, 120 citations of 40 works, a
bibliography and an index. The pictures and references are made up and spread over the text at random.

[[thesis]]

LaTeX learns the page numbers only by setting the text. So it runs once, BibTeX and makeindex do their
part, and it runs again until nothing changes any more. The bars show all of that together. mato is
called once. It too has to set the text again when a page number changes, but it does so in memory and
has read the fonts and pictures already. After a small change LaTeX often gets by with a single run.
More than a quarter of pdfLaTeX's time here goes into the chapter's name in capitals at the top of the pages;
without it, it takes about four seconds.

[[thesis pages]]

The contents, a page with a picture, and the index. Click one for the whole PDF; its photographs have fewer
pixels here than in the test, so that it is quick to load. LaTeX sets them with its class *report*, mato
in its own way, so the pages do not match line by line. Both move figures and tables to where
there is room. In mato's no line of a paragraph stands alone at the end or the top of a page; LaTeX
avoids that, but allows it. pdfLaTeX uses Computer Modern, LuaLaTeX Alegreya
like mato. groff is missing: its *ms* macros do not number captions and references by themselves, and a
version made by hand would compare something else.

The times are the median of five runs, and of two for LuaLaTeX.

## How the pages look

[[pages]]

Page 2 of the novel by each. Click one for the PDF with all four chapters.

At first sight they are alike. The differences show from close by.

### From close by

The paragraph “Filby became pensive” from these pages, set by each. Spaces that are clearly wider or narrower than the
font's own are in color; the thin red line is the edge of the text. Below it, larger: a word that begins with
Th, and the ends of two lines.

[[closeups]]

This paragraph is a typical one: by the badness score explained below it gets about what the whole text gets.

groff fills one line after the other and never goes back. If the next word does not fit, the line is
stretched, however wide the gaps get. mato and LaTeX break a paragraph as a whole: they take a slightly worse line
early on if that saves a bad one later. Both can also stretch letters by a hair, too little to notice,
and so need less change in the spaces; LaTeX does that with the package microtype, and letting hyphens and commas hang out as well.
groff knows only the ligatures that begin with f.

## In numbers

Measured from the PDFs, the same way for all: how wide the spaces in each justified line are, compared
with the space the typeface itself has.

[[quality]]

mato and LuaLaTeX with microtype are level: their lines are equally even. LuaLaTeX has slightly fewer wide
lines, mato slightly fewer hyphens and fewer paragraphs that end in a scrap of a word. This comparison
helped mato get there. Up to version 0.17 it had more wide lines and twice as many hyphens; since then
it lets spaces shrink as far as TeX does, and stretches the letters before the spaces. LuaLaTeX without microtype, as it comes, leaves some lines sticking out of the
margin and asks its author to look after them. groff's lines are the loosest.

The badness score is made up for this page and puts the rows above it into one number. Each justified
line gets the badness TeX itself would give it: 0 when its spaces are the font's own, 100 when they have grown by
half or shrunk by a third, eight times as much at twice that. A hyphen at the end of a line adds 50, LaTeX's
own penalty for it. Three hyphens below each other, a paragraph that ends in a scrap of a word and a line that sticks out add 100
each. The sum is divided by the number of lines. mato and LuaLaTeX with microtype are as good as level; their spaces
come out the same, and mato is ahead only by its fewer scraps of words, which LaTeX does not count as a fault.
groff's score is high because wide gaps weigh so much. With other weights for the hyphens and the faults, from none to several times these,
the order stays the same.

## What this does not show

- LaTeX and groff can do far more than mato: LaTeX has mathematics and thousands of packages, groff has
  formulas, drawings and manual pages. If you need those, a fraction of a second is no reason to
  go without.
- The lines are measured in one text in one language, at a comfortable width. Narrow columns or
  German words would give other numbers. mato was tuned with this text among others, LaTeX was not.
- An expert gets more out of groff and LaTeX than these plain settings do.
- groff reads Alegreya from a description that mato's older versions made for it, with all kerning pairs.
  A shorter one would load faster.

## Do it yourself

```sh
docs/benchmarks/run.sh
```

It says at its top what it needs. The numbers above come from these versions and this computer:

[[versions]]
