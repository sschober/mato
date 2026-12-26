# Typography

How the same text looks when mato, LaTeX, [Typst](https://typst.app) and groff set it. It is the opening of *The Time Machine* by H. G. Wells,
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
  stretched, however wide the gaps get. mato, LaTeX and Typst break a paragraph as a whole: they take a slightly worse line
  early on if that saves a bad one later.
- **Stretching letters.** mato, and LaTeX with the package microtype, make letters wider or narrower by a hair, too little to
  notice. The spaces then have to change less. Typst, as it comes, changes only the spaces.
- **A straight edge.** A hyphen or a comma at the end of a line is so light that the edge seems to have a dent there. mato,
  microtype and Typst let it hang out a little.
- **Joined letters.** T and h are one letter in Alegreya. mato, LuaLaTeX and Typst use it; groff knows only the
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

Typst breaks few words, but every sixth of its lines has wide spaces, less than half as many as groff's. These are its settings as they come;
[Pandoc](https://pandoc.org) gets the same pages from it.

## The badness score

It is made up for this page and puts the rows above it in the table into one number. Each justified
line gets the badness TeX itself would give it: 0 when its spaces are the font's own, 100 when they have grown by
half or shrunk by a third, eight times as much at twice that. A hyphen at the end of a line adds 50, LaTeX's
own penalty for it. Three hyphens below each other, a paragraph that ends in a scrap of a word, a line that sticks out and a word alone in a line that it does not fill add 100
each. The sum is divided by the number of lines. mato and LuaLaTeX with microtype are as good as level; their spaces
come out the same, and mato is ahead only by its fewer scraps of words, which LaTeX does not count as a fault.
groff's score is high because wide gaps weigh so much. With other weights for the hyphens and the faults, from none to several times these,
the order stays the same.

## Hard cases

A wide line forgives much, because a dozen spaces share what is left over. With three or four words in a line there is
no good way out, and each program gives up something else. Each case is set by mato, by LuaLaTeX with microtype,
by Typst and by groff. The colors are those from above. LaTeX can be told with `\sloppy` to rather stretch a line than let it stick out;
what comes of that is in the text.

### A narrow column

The four chapters again, in lines 46 mm wide. The paragraph is the one from above.

[[narrow]]

LaTeX as it comes keeps its spaces even and pays with lines that stick out; it leaves them to the author.
With `\sloppy` 28 % of its lines have
spaces over 200 %. The others fill every line. mato has the smallest gaps of these, and breaks the most words for it.

### A very narrow column

The same in 28 mm, less than a column in a newspaper.

[[narrowest]]

Here nobody wins. In half of mato's lines and in more of the others', LaTeX with `\sloppy` among them, the spaces are over twice as wide as they should be, and
mato has the most hyphens below each other. Text this narrow is better not justified; in mato that is
`text-align: left` in the style sheet.

### Long German words

An invented paragraph full of words that German is known for, in lines 46 mm wide.

[[german]]

It is all about hyphens. mato breaks a word in most lines and has the fewest gaps of those that keep to the margin. Typst breaks
as many, but its lines are full of gaps all the same. So are those of LaTeX with `\sloppy`, in two of three lines.

### Addresses

Web addresses in the text, in lines 67 mm wide. LaTeX is given them in `\url`, the others as they are.

[[addresses]]

mato, LaTeX and Typst break an address after a slash or a dot, without a hyphen, which would seem to be part of it. groff, told nothing
about them, puts one in. Between two addresses there is little to stretch, and so mato has wide gaps here as well. Typst does better: its
widest are half as wide. LaTeX with `\sloppy` is a little more even than mato, too.

The score has no fair price for a line that sticks out, so it is left out where many do. In German and with addresses it
stands for a single paragraph and says less than for the chapters.

These cases also showed two faults in mato that are now gone: it took all lines with very wide gaps as equally bad, and it did not
break a line after a dash typed as `—`.

## What this does not show

- Apart from the hard cases this is one text in one language, at a comfortable width. mato was tuned with this text among others, LaTeX was not.
- An expert gets more out of LaTeX, Typst and groff than these plain settings do.
- It is only about paragraphs. For [formulas](syntax.html#formulas) mato follows the rules of the TeXbook, and knows what LaTeX itself and amsmath have, but not what other packages add.
