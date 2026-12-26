#!/usr/bin/env python3
"""The benchmark's text for the programs:

    convert.py time-machine.md OUTDIR FONTDIR

FONTDIR has Alegreya-Regular.otf and the others.

writes chapters.* (the first four chapters) and book.* (all of it), each as
.md, .ms (groff), .tex (LaTeX) and .typ (Typst). The text knows headings, paragraphs,
*italics* and one footnote.
"""
import re
import sys
from pathlib import Path

GROFF = r"""\# groff -k -men -ms -Tpdf -dpaper=a5 -P-pa5, set to the page of style.css
.nr LL 306p
.nr PO 57p
.nr HM 43p
.nr FM 68p
.nr PS 11
.nr VS 14
.nr PI 13p
.nr PD 0
.nr HY 6
.nr CHAPTERS 0
.fam Alegreya
.ds CH
.ds CF \\n[PN]
.\" one space after a sentence, as the others
.ss 12 0
.de CHAPTER
.LP
.ie \\n[CHAPTERS] .if \\n[nl]>70p .sp 2
.el \{\
.sp 2v
.nr CHAPTERS 1
.\}
.ne 5
.ps 14
.nh
\\$*
.br
.ps
.sp 1
..
"""

LATEX = r"""%DEFAULT%\documentclass[11pt]{article}
\usepackage[paperwidth=419.5bp,paperheight=595.3bp,left=57bp,textwidth=306bp,top=46bp,bottom=62bp,headheight=0pt,headsep=0pt,footskip=28bp]{geometry}
%FONT%
\usepackage[english]{babel}
%MICROTYPE%
\frenchspacing
\setlength\parindent{13bp}
\setlength\parskip{0pt}
\raggedbottom
\newcommand\chap[1]{\par\addvspace{28bp}{\noindent\fontsize{14bp}{14bp}\selectfont #1\par}\nobreak\vspace{14bp}\@afterindentfalse\@afterheading}
\begin{document}
\fontsize{11bp}{14bp}\selectfont
\vspace*{14bp}
"""


# the page of style.css (Typst counts a line from the baseline here, so that lines are 14 points apart)
TYPST = """#set page(width: 419.5pt, height: 595.3pt, margin: (top: 57pt, right: %RIGHT%pt, bottom: 62pt, left: 57pt), numbering: "1")
#set text(font: "Alegreya", size: 11pt, number-type: "old-style", lang: "%LANG%", top-edge: 11pt, bottom-edge: 0pt)
#set par(justify: true, first-line-indent: 13pt, leading: 3pt, spacing: 3pt)
#show heading: it => { set text(size: 14pt, weight: "regular"); block(above: 28pt, below: 14pt, it.body) }
"""


def typst(blocks, width=306, lang="en"):
    out = [TYPST.replace("%RIGHT%", f"{419.5 - 57 - width:g}").replace("%LANG%", lang)]
    for b in blocks:
        if b.startswith("# "):
            out.append(f"= {b[2:]}")
            continue
        # (an address is a link as it stands)
        b = re.sub(r"https://\S+|[\\#$@<_`]", lambda m: m[0] if len(m[0]) > 1 else "\\" + m[0], b)
        b = re.sub(r"\*(.+?)\*", r"#emph[\1]", b)
        out.append(re.sub(r"\^\((.*)\)", r"#footnote[\1]", b))
    return "\n\n".join(out) + "\n"


def groff(blocks):
    out = [GROFF]
    first = False
    for b in blocks:
        if b.startswith("# "):
            out.append(f".CHAPTER {b[2:]}\n")
            first = True
            continue
        b = b.replace("\\", "\\e")
        b = re.sub(r"\*(.+?)\*", r"\\fI\1\\fP", b)
        b = re.sub(r"\^\((.*)\)", "\\\\**\n.FS\n\\1\n.FE\n", b)
        # (a line must not begin with a dot)
        out.append((".LP" if first else ".PP") + "\n" + re.sub(r"^([.'])", r"\\&\1", b) + "\n")
        first = False
    return "".join(out)


def latex(blocks, font, microtype, default=""):
    out = [LATEX.replace("%DEFAULT%", default).replace("%FONT%", font).replace("%MICROTYPE%", microtype).replace(r"\newcommand\chap", r"\makeatletter\newcommand\chap").replace("\\begin{document}", "\\makeatother\n\\begin{document}")]
    for b in blocks:
        if b.startswith("# "):
            out.append(f"\\chap{{{b[2:]}}}\n")
            continue
        b = re.sub(r"([&%$#_{}])", r"\\\1", b)
        b = re.sub(r"\*(.+?)\*", r"\\emph{\1}", b)
        b = re.sub(r"\^\((.*)\)", r"\\footnote{\1}", b)
        out.append(b + "\n")
    return "\n".join(out) + "\\end{document}\n"


# LuaLaTeX loads its standard font, Latin Modern, before it hears of another,
# and stops if that is not installed
DEFAULT = r"""\DeclareFontFamily{TU}{lmr}{}
\DeclareFontShape{TU}{lmr}{m}{n}{<-> "[%FONTS%/Alegreya-Regular.otf]:+tlig;"}{}
\DeclareFontShape{TU}{lmr}{bx}{n}{<-> "[%FONTS%/Alegreya-Bold.otf]:+tlig;"}{}
"""

ALEGREYA = r"""\usepackage{fontspec}
\setmainfont{Alegreya-Regular.otf}[Path=%FONTS%/,ItalicFont=Alegreya-Italic.otf,BoldFont=Alegreya-Bold.otf,Numbers=OldStyle]"""

if __name__ == "__main__":
    text, out = Path(sys.argv[1]).read_text(), Path(sys.argv[2])
    ALEGREYA, DEFAULT = (s.replace("%FONTS%", sys.argv[3]) for s in (ALEGREYA, DEFAULT))
    book = text.strip().split("\n\n")
    fifth = [i for i, b in enumerate(book) if b.startswith("# ")][4]
    for name, blocks in [("chapters", book[:fifth]), ("book", book)]:
        (out / f"{name}.md").write_text("\n\n".join(blocks) + "\n")
        (out / f"{name}.ms").write_text(groff(blocks))
        (out / f"{name}.typ").write_text(typst(blocks))
        (out / f"{name}.tex").write_text(latex(blocks, ALEGREYA, r"\usepackage{microtype}", DEFAULT))
        (out / f"{name}-plain.tex").write_text(latex(blocks, ALEGREYA, "", DEFAULT))
        # (pdfLaTeX cannot read these fonts: with its own, for the time only)
        (out / f"{name}-pdf.tex").write_text(latex(blocks, "", r"\usepackage{microtype}"))
