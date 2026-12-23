# Typography

How the same text looks when mato, groff and LaTeX set it. It is the opening of *The Time Machine* by H. G. Wells,
on an A5 page with lines 108 mm wide, in Alegreya, 11 points on 14, with English hyphenation. How long each
takes is on the page [Benchmarks](benchmarks.html).

mato's own author made this comparison. The scripts and the text are in
[docs/benchmarks](https://github.com/sschober/mato/tree/main/docs/benchmarks), so you can check it.

## From close by

One paragraph, set by each. Spaces that are clearly wider or narrower than the
font's own are in color; the thin red line is the edge of the text. Below it, larger: a word that begins with
Th, and the ends of two lines.

[[closeups]]

The paragraph is a typical one: by the [badness score](#the-badness-score) it gets about what the whole text gets.

## Where the differences come from

- **Breaking lines.** groff fills one line after the other and never goes back. If the next word does not fit, the line is
  stretched, however wide the gaps get. mato and LaTeX break a paragraph as a whole: they take a slightly worse line
  early on if that saves a bad one later.
- **Stretching letters.** mato, and LaTeX with the package microtype, make letters wider or narrower by a hair, too little to
  notice. The spaces then have to change less.
- **A straight edge.** A hyphen or a comma at the end of a line is so light that the edge seems to have a dent there. mato and
  microtype let it hang out a little.
- **Joined letters.** T and h are one letter in Alegreya. mato and LuaLaTeX use it; groff knows only the
  ligatures that begin with f.

## The whole page

[[pages]]

Page 2 by each. Click one for the PDF with all four chapters. At first sight they are alike.

## In numbers

Measured from the PDFs, the same way for all: how wide the spaces in each justified line are, compared
with the space the typeface itself has.

[[quality]]

mato and LuaLaTeX with microtype are level: their lines are equally even. LuaLaTeX has slightly fewer wide
lines, mato slightly fewer hyphens and fewer paragraphs that end in a scrap of a word. This comparison
helped mato get there. Up to version 0.17 it had more wide lines and twice as many hyphens; since then
it lets spaces shrink as far as TeX does, and stretches the letters before the spaces. LuaLaTeX without microtype, as it comes, leaves some lines sticking out of the
margin and asks its author to look after them. groff's lines are the loosest.

## The badness score

It is made up for this page and puts the rows above it in the table into one number. Each justified
line gets the badness TeX itself would give it: 0 when its spaces are the font's own, 100 when they have grown by
half or shrunk by a third, eight times as much at twice that. A hyphen at the end of a line adds 50, LaTeX's
own penalty for it. Three hyphens below each other, a paragraph that ends in a scrap of a word and a line that sticks out add 100
each. The sum is divided by the number of lines. mato and LuaLaTeX with microtype are as good as level; their spaces
come out the same, and mato is ahead only by its fewer scraps of words, which LaTeX does not count as a fault.
groff's score is high because wide gaps weigh so much. With other weights for the hyphens and the faults, from none to several times these,
the order stays the same.

## What this does not show

- This is one text in one language, at a comfortable width. Narrow columns or
  German words would give other numbers. mato was tuned with this text among others, LaTeX was not.
- An expert gets more out of groff and LaTeX than these plain settings do.
- It is only about paragraphs. LaTeX also sets mathematics, which mato cannot.
