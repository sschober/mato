#!/usr/bin/env python3
"""A document like a thesis, for mato and for LaTeX:

    thesis.py time-machine.md OUTDIR FONTDIR [small]

small: with photographs of fewer pixels, for PDFs to put on a web page.

The book's text, and with it chapters and sections, a table of contents,
figures (curves as vectors, photographs as JPEG), tables, numbered captions,
lists of both, references to them and to pages, footnotes, citations with a
bibliography, an index, and the chapter at the top of the page. All of these are filler, spread over the text by a
random generator with a fixed seed: every run writes the same files.
thesis.md is for mato, thesis-pdf.tex for pdfLaTeX, thesis.tex for LuaLaTeX.
"""
import math
import random
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from convert import ALEGREYA, DEFAULT

CURVES, PHOTOS, TABLES, NOTES, WORKS, CITES, PAGEREFS = 36, 12, 20, 60, 40, 120, 30
TERMS = """time machine traveller space dimension laboratory lamp fire darkness moon sun stars sphinx
bronze palace river garden flowers fruit weapon matches forest hill valley ruins museum gallery stairs
well shaft Weena Morlocks Eloi Psychologist Editor humanity civilisation intelligence danger silence""".split()

STYLE = """/* the thesis' page: thesis.py tells LaTeX the same */
:root { --lang: en; --numbering: chapters; }
@page { size: A4; margin: 85pt 72pt 85pt 80pt; @top-left { content: string(chapter, first-except); } @bottom-center { content: counter(page); } }
body { font: 11pt/13.6pt Alegreya; }
p { text-indent: 17pt; }
h1 { font-size: 20pt; font-weight: bold; text-transform: none; border-bottom: none; break-before: page; margin-bottom: 1lh; }
h2 { font-size: 14pt; font-weight: bold; text-transform: none; letter-spacing: 0; margin-top: 1lh; margin-bottom: 1lh; }
"""

LATEX = r"""%DEFAULT%\documentclass[11pt,a4paper]{report}
\usepackage[left=80bp,right=72bp,top=85bp,bottom=85bp]{geometry}
%FONT%
\usepackage[english]{babel}
\usepackage{microtype,graphicx,booktabs,makeidx}
\usepackage[authoryear,round]{natbib}
\usepackage[hidelinks]{hyperref}
\frenchspacing
\pagestyle{headings}
\makeindex
\title{The Time Machine}\author{H. G. Wells}
\begin{document}
\tableofcontents
\listoffigures
\listoftables
"""


def curve(out, i, rnd):
    """the same drawing as SVG and as PDF, 340 x 190 points"""
    w, h = 340, 190
    lines = []
    for _ in range(4):
        a, f, p, d = rnd.uniform(20, 70), rnd.uniform(1, 6), rnd.uniform(0, 6), rnd.uniform(0, 3)
        lines.append([(20 + 300 * t / 400, 95 + a * math.exp(-d * t / 400) * math.sin(p + f * 2 * math.pi * t / 400)) for t in range(401)])
    colors = [(0.77, 0.17, 0.09), (0.12, 0.23, 0.17), (0.07, 0.49, 0.65), (0.6, 0.6, 0.6)]
    svg = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">', f'<path d="M20 10V{h - 10}M20 95H{w - 20}" fill="none" stroke="#000" stroke-width="0.6"/>']
    pdf = [f"0.6 w 0 G 20 10 m 20 {h - 10} l S 20 95 m {w - 20} 95 l S 1 w"]
    for c, l in zip(colors, lines):
        svg.append('<path d="M' + "L".join(f"{x:.2f} {h - y:.2f}" for x, y in l) + f'" fill="none" stroke="rgb({",".join(str(round(255 * v)) for v in c)})" stroke-width="1"/>')
        pdf.append(" ".join(map(str, c)) + " RG " + " ".join(f"{x:.2f} {y:.2f} {'l' if k else 'm'}" for k, (x, y) in enumerate(l)) + " S")
    (out / f"curve{i}.svg").write_text("\n".join(svg) + "</svg>\n")
    body = "\n".join(pdf).encode()
    objects = [b"<</Type/Catalog/Pages 2 0 R>>", b"<</Type/Pages/Kids[3 0 R]/Count 1>>",
               f"<</Type/Page/Parent 2 0 R/MediaBox[0 0 {w} {h}]/Resources<<>>/Contents 4 0 R>>".encode(),
               b"<</Length %d>>stream\n%s\nendstream" % (len(body), body)]
    data, at = b"%PDF-1.4\n", []
    for n, o in enumerate(objects, 1):
        at.append(len(data))
        data += b"%d 0 obj%s endobj\n" % (n, o)
    xref = len(data)
    data += b"xref\n0 5\n0000000000 65535 f \n" + b"".join(b"%010d 00000 n \n" % x for x in at) + b"trailer<</Size 5/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n" % xref
    (out / f"curve{i}.pdf").write_bytes(data)


def works(rnd):
    names = "Abbot Barlow Carver Dunne Ellis Foster Granger Harlow Ingram Jarvis Keller Lorimer Marsh Norton Oakes Perrin Quill Rowe Sutton Thorne".split()
    out = []
    for i in range(WORKS):
        author = f"{rnd.choice('ABCDEFGHJKLM')}. {names[i % 20]}" + (f" and {rnd.choice('NOPRSTW')}. {names[(i * 7 + 3) % 20]}" if i % 3 == 0 else "")
        title = f"On {TERMS[i % len(TERMS)]} and {TERMS[(i * 5 + 2) % len(TERMS)]}"
        year = 1840 + i
        if i % 2:
            out.append(f"@book{{work{i},\n  author = {{{author}}},\n  title = {{{title}}},\n  publisher = {{Filler Press}},\n  address = {{London}},\n  year = {year}\n}}\n")
        else:
            out.append(f"@article{{work{i},\n  author = {{{author}}},\n  title = {{{title}}},\n  journal = {{Journal of Filler}},\n  volume = {i + 1},\n  pages = {{{10 * i + 1}--{10 * i + 9}}},\n  year = {year}\n}}\n")
    return "\n".join(out)


# ---- pieces of the text, once for mato (m) and once for LaTeX (t) ----

def plain(s, tex):
    if not tex:
        return s
    s = re.sub(r"([&%$#_{}])", r"\\\1", s)
    s = re.sub(r"\*(.+?)\*", r"\\emph{\1}", s)
    return re.sub(r"\^\((.*)\)", r"\\footnote{\1}", s)


def build(book, rnd):
    """the document as a list of (kind, ...) tuples"""
    doc, since = [], 0
    for b in book:
        if b.startswith("# "):
            doc.append(["chapter", re.sub(r"^[IVX]+\. ", "", b[2:])])
            since = 0
            continue
        since += len(b.split())
        # a section about every page and a half, named after its first words
        if since > 650 and len(b.split()) > 40:
            name = re.sub(r"[^\w ’-]", "", " ".join(re.sub(r"[*^(]", "", b).split()[:5]))
            doc.append(["section", name])
            since = 0
        doc.append(["para", b, []])
    paras = [d for d in doc if d[0] == "para" and len(d[1].split()) > 50 and "^(" not in d[1]]
    def spread(n):
        return [paras[int((k + rnd.random()) * len(paras) / n)] for k in range(n)]
    floats = [("curve", i) for i in range(CURVES)] + [("photo", i) for i in range(PHOTOS)] + [("table", i) for i in range(TABLES)]
    rnd.shuffle(floats)
    for d, (kind, i) in zip(spread(len(floats)), floats):
        d[2].append((kind, i))
    for k, d in enumerate(spread(NOTES)):
        d[2].append(("note", k))
    for k, d in enumerate(spread(CITES)):
        d[2].append(("cite", k * 7 % WORKS, k % 3 == 0 and 10 + k))
    for d in spread(PAGEREFS):
        d[2].append(("page", *rnd.choice(floats)))
    return doc


def write(doc, tex, rows):
    out, chapters, sections = [], 0, 0
    for d in doc:
        if d[0] in ("chapter", "section"):
            out.append((f"\\{d[0]}{{{plain(d[1], 1)}}}" if tex else ("# " if d[0] == "chapter" else "## ") + d[1]))
            continue
        text, after = plain(d[1], tex), []
        seen = set()
        def term(m):
            w = m[0]
            if w in seen or len(seen) > 2:
                return w
            seen.add(w)
            return f"{w}\\index{{{w}}}" if tex else f"#({w})"
        if "^(" not in d[1] and "footnote" not in text:
            text = re.sub(r"(?<![\w’\\*-])(" + "|".join(TERMS) + r")(?![\w’-])", term, text)
        for kind, *x in d[2]:
            if kind == "note":
                s = f"A remark on this place, number {x[0] + 1}, long enough for a second line at the foot of the page, as remarks are."
                text += f"\\footnote{{{s}}}" if tex else f"^({s})"
            elif kind == "cite":
                key, page = x
                if tex:
                    text += f" \\citep[{page}]{{work{key}}}" if page else f" \\citep{{work{key}}}"
                else:
                    text += f" [@work{key}, {page}]" if page else f" [@work{key}]"
            elif kind == "page":
                text += f" (See page~\\pageref{{{x[0]}{x[1]}}}.)" if tex else f" (See [page #](#{x[0]}{x[1]}).)"
            else:
                i = x[0]
                what = "table" if kind == "table" else "figure"
                text += f" This is shown in {what}~\\ref{{{kind}{i}}}." if tex else f" This is shown in [{what} #](#{kind}{i})."
                caption = {"curve": f"Four oscillations, number {i + 1}", "photo": f"A view, number {i + 1}", "table": f"Values of series {i + 1}"}[kind]
                after.append((kind, i, caption))
        out.append(text)
        for kind, i, caption in after:
            if kind == "table":
                head, *body = rows[i]
                if tex:
                    t = " \\\\\n".join(" & ".join(r) for r in body)
                    out.append(f"\\begin{{table}}[htbp]\\centering\n\\caption{{{caption}}}\\label{{table{i}}}\n\\begin{{tabular}}{{lrrrr}}\\toprule\n{' & '.join(head)} \\\\\\midrule\n{t} \\\\\\bottomrule\n\\end{{tabular}}\\end{{table}}")
                else:
                    out.append("\n".join("| " + " | ".join(r) + " |" for r in [head, [":--", "--:", "--:", "--:", "--:"], *body]))
                    out.append(f": {caption}/table{i}/")
            elif tex:
                out.append(f"\\begin{{figure}}[htbp]\\centering\n\\includegraphics[width={340 if kind == 'curve' else 300}bp]{{{kind}{i}}}\n\\caption{{{caption}}}\\label{{{kind}{i}}}\n\\end{{figure}}")
            else:
                size, ext = ("340x190", "svg") if kind == "curve" else ("300x200", "jpg")
                out.append(f"![{caption}/{kind}{i}/|{size}]({kind}{i}.{ext})")
    return out


if __name__ == "__main__":
    book, out = Path(sys.argv[1]).read_text().strip().split("\n\n"), Path(sys.argv[2])
    rnd = random.Random(1895)
    for i in range(CURVES):
        curve(out, i, rnd)
    def photo(i):
        # (a photograph's size, 1800 x 1200 points)
        subprocess.run(["magick", "-seed", str(i + 1), "-size", "1800x1200", "plasma:fractal", "-attenuate", "0.3", "+noise", "gaussian", *(["-resize", "600x400", "-quality", "75"] if len(sys.argv) > 4 else ["-quality", "88"]), str(out / f"photo{i}.jpg")], check=True)
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(photo, range(PHOTOS)))
    (out / "works.bib").write_text(works(rnd))
    rows = [[["Series", "1850", "1870", "1890", "Mean"]] + [[t.capitalize()] + [f"{rnd.uniform(1, 999):.1f}" for _ in range(4)] for t in rnd.sample(TERMS, 7)] for _ in range(TABLES)]
    doc = build(book, rnd)
    (out / "thesis.css").write_text(STYLE)
    (out / "thesis.md").write_text("---\ntitle: The Time Machine\nauthor: H. G. Wells\nbibliography: works.bib\n---\n\n# Contents\n\n//toc\n\n# List of figures\n\n//figures\n\n# List of tables\n\n//tables\n\n" + "\n\n".join(write(doc, False, rows)) + "\n\n# Works cited\n\n//bibliography\n\n# Index\n\n//index\n")
    end = "\n\n\\bibliographystyle{plainnat}\\bibliography{works}\n\\printindex\n\\end{document}\n"
    body = "\n\n".join(write(doc, True, rows))
    for name, font, default in [("thesis-pdf", "", ""), ("thesis", ALEGREYA, DEFAULT)]:
        head = LATEX.replace("%DEFAULT%", default).replace("%FONT%", font).replace("%FONTS%", sys.argv[3])
        (out / f"{name}.tex").write_text(head + body + end)
