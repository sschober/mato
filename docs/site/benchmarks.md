# Benchmarks

The same texts set by mato, by groff and by LaTeX. There are two kinds of document: a novel, which is
nothing but paragraphs, and a thesis, with pictures, tables and references all over.

mato's own author made this comparison. The scripts and the text are in
[docs/benchmarks](https://github.com/sschober/mato/tree/main/docs/benchmarks), so you can check it. This page is about time;
[Typography](typography.html) compares what the pages look like.

## A novel

*The Time Machine* by H. G. Wells, from 1895: first its opening four chapters, then the whole book.
All three programs get an A5 page with lines 108 mm wide, Alegreya in 11 points on 14, English
hyphenation, and one space after a sentence.

[[chapters]]

[[book]]

Each bar is the median of ten runs for the chapters and of three for the book, from the source to the
finished PDF, after one run that does not count.

mato's lead is largest on short texts. Much of LuaLaTeX's time goes by before the first
page: it loads its format, its packages and the fonts. pdfLaTeX starts much faster, but takes
twice as long as mato for each further page. It cannot read these OpenType fonts, though, so it sets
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

## Pandoc

[Pandoc](https://pandoc.org) starts from Markdown, too. It does not set pages itself: for a PDF it hands the
text to another program, here LaTeX or [Typst](https://typst.app). The novel once more, on the same page, from the Markdown to the finished file:

[[pandoc line]]

[[pandoc chapters]]

[[pandoc book]]

Typst looks through all fonts of the system first, and this computer has 2,600 of them; the shorter bar is Typst with nothing but
the folder it needs. Pandoc loads more packages than the LaTeX files above and runs LaTeX more than once, so it takes longer than LaTeX alone. The bars are
the median of eight runs, of five for the book, and of two for LuaLaTeX.

Web pages and e-books Pandoc writes itself:

[[pandoc web]]

The pages of the four chapters, measured as on the page [Typography](typography.html):

[[pandoc quality]]

What else sets them apart:

- Pandoc reads and writes dozens of formats, Word among them. mato reads Markdown, and writes PDF, web pages, e-books and man pages.
- Pandoc keeps closer to the CommonMark standard: with its reader for it, it gets [[pandoc commonmark]] examples right, mato
  [[mato commonmark]]. Pandoc's own Markdown, which it reads unless told otherwise, goes its own way as well, with [[pandoc markdown]].
- With LaTeX behind it, Pandoc has all of LaTeX's mathematics and packages.
- mato has margin notes, diagrams, an index and references to figures built in. Pandoc needs filters or raw LaTeX for them.
- An alert, `> [!NOTE]`, is a box in mato's PDF. In Pandoc's it is plain text, unless a template sees to it.

## What this does not show

- How good the pages are: that is on the page [Typography](typography.html).
- LaTeX and groff can do far more than mato: LaTeX has thousands of packages, for chemistry, units and commutative diagrams among others, and groff has
  drawings and formats for every kind of paper. Of LaTeX's mathematics, mato sets [what LaTeX itself and amsmath have](syntax.html#formulas). If you need those, a fraction of a second is no reason to
  go without.
- An expert gets more out of groff and LaTeX than these plain settings do.
- groff reads Alegreya from a description that mato's older versions made for it, with all kerning pairs.
  A shorter one would load faster.

## Do it yourself

```sh
docs/benchmarks/run.sh
docs/benchmarks/pandoc.sh spec.json
```

They say at their top what they need. The numbers above come from these versions and this computer:

[[versions]]

For the novel and the thesis, the times of groff and LaTeX were taken two days before mato's. Measured again together with mato,
LaTeX took the same time to within three percent, and groff over a quarter longer, for a reason not found. The earlier times, which are better for groff, are the ones shown.
