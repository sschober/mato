#!/usr/bin/env python3
"""Paragraphs that are hard to set, by mato, LaTeX, Typst and groff:

    hard.py

Writes hard-CASE-PROGRAM.svg and hard.json here, from which docs/site/build.sh
makes the section "Hard cases" of the page "Typography". Takes the paths that
run.sh takes from the environment: MATO, GROFF, TYPST, FONTS, GROFF_FONTS.
"""
import json
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import closeup
import convert
import measure

HERE = Path(__file__).resolve().parent
MATO = os.environ.get("MATO", str(HERE / "../../target/release/mato"))
GROFF = os.environ.get("GROFF", "groff")
TYPST = os.environ.get("TYPST", "typst")
FONTS = os.environ.get("FONTS", "/usr/share/fonts/OTF")
GROFF_FONTS = os.environ.get("GROFF_FONTS", str(Path.home() / ".local/share/mato"))
PAGE = 419.5

GERMAN = """Die Haftpflichtversicherungsgesellschaft verlangt für das Mehrfamilienhaus eine Unbedenklichkeitsbescheinigung \
der Bezirksschornsteinfegermeisterin. Ohne Grundstücksverkehrsgenehmigung und Wohnungseigentumsverwaltung bleibt die \
Zwischenfinanzierungsvereinbarung unwirksam, und auch die Straßenreinigungsgebührenordnung hilft dann nicht weiter. Der \
Geschwindigkeitsbegrenzungsschilderhersteller hat Lieferschwierigkeiten."""
ADDRESSES = """The manual of groff is at https://www.gnu.org/software/groff/manual/groff.html and the rules of Markdown are \
at https://spec.commonmark.org/0.31.2/#emphasis-and-strong-emphasis for all to read. This page is made by \
https://github.com/sschober/mato/blob/main/docs/benchmarks/hard.py from a few lines of text, and it tells how lines are \
measured in https://github.com/sschober/mato/blob/main/docs/benchmarks/measure.py as well."""
GERMAN_PATTERNS = Path(os.environ.get("GERMAN_PATTERNS", str(Path.home() / ".local/share/mato/hyphen/hyphen.den")))
GERMAN_TEX = r"""\newlanguage\german \language=\german \lefthyphenmin=2 \righthyphenmin=2
\directlua{local l = lang.new(tex.language) lang.patterns(l, io.open("german.pat"):read("*a"))
  for _, c in utf8.codes("abcdefghijklmnopqrstuvwxyzäöüß") do
    lang.sethjcode(l, c, c) if c \string~= 223 then lang.sethjcode(l, c - 32, c) end
  end}
"""
# width in points, language, text (none: the four chapters) and how the paragraph shown begins
CASES = {
    "narrow": (130, "en", None, closeup.START),
    "narrowest": (80, "en", None, closeup.START),
    "german": (130, "de", GERMAN, None),
    "addresses": (190, "en", ADDRESSES, None),
}
PROGRAMS = ("mato", "latex", "latex-sloppy", "typst", "groff")
# (measured only, for the text)
NOT_SHOWN = ("latex-sloppy",)


def write(work, case, width, lang, blocks):
    (work / f"{case}.md").write_text("\n\n".join(blocks) + "\n")
    css = (HERE / "style.css").read_text().replace("--lang: en", f"--lang: {lang}").replace("56.5pt 62pt", f"{PAGE - measure.LEFT - width:.1f}pt 62pt")
    (work / f"{case}.css").write_text(css)
    # (one paragraph alone gets a page that holds all of it)
    typ = convert.typst(blocks, width, lang)
    if len(blocks) == 1:
        typ = typ.replace("595.3pt", "1200pt").replace("first-line-indent: 13pt, ", "")
    (work / f"{case}.typ").write_text(typ)
    ms = convert.groff(blocks).replace(".nr LL 306p", f".nr LL {width}p")
    # (a paragraph alone is not indented, as mato has it)
    (work / f"{case}.ms").write_text(ms.replace("\n.PP\n", "\n.LP\n") if len(blocks) == 1 else ms)
    # an address is given to LaTeX as one
    found = []
    held = [("NOINDENT" if len(blocks) == 1 else "") + re.sub(r"https://\S+", lambda m: found.append(m[0]) or f"ADDRESS{len(found) - 1}X", b) for b in blocks]
    font, default = (s.replace("%FONTS%", FONTS) for s in (convert.ALEGREYA, convert.DEFAULT))
    tex = convert.latex(held, font, "\\usepackage{microtype}\n\\usepackage{url}\\urlstyle{same}", default)
    tex = tex.replace("textwidth=306bp", f"textwidth={width}bp")
    if lang == "de":
        # (with groff's patterns, which are TeX's: not every TeX has German installed)
        patterns = re.sub(r"%.*", "", GERMAN_PATTERNS.read_bytes().decode("latin-1"))
        (work / "german.pat").write_text(re.search(r"\\patterns\{(.*?)\}", patterns, re.S)[1])
        tex = tex.replace("\\usepackage[english]{babel}\n", "").replace("\\begin{document}", GERMAN_TEX + "\\begin{document}")
    tex = re.sub(r"ADDRESS(\d+)X", lambda m: f"\\url{{{found[int(m[1])]}}}", tex)
    tex = tex.replace("NOINDENT", "\\noindent ")
    (work / f"{case}-latex.tex").write_text(tex)
    (work / f"{case}-latex-sloppy.tex").write_text(tex.replace("\\begin{document}", "\\sloppy\n\\begin{document}"))


def set_it(work, case, lang, program):
    pdf = work / f"{case}-{program}.pdf"
    if program == "mato":
        subprocess.run([MATO, f"{case}.md", "--style", f"{case}.css", "-o", pdf.name], cwd=work, capture_output=True, check=True)
    elif program == "groff":
        with open(pdf, "wb") as f:
            subprocess.run([GROFF, "-k", f"-m{lang}", "-ms", "-Tpdf", "-dpaper=a5", "-P-pa5", "-F", GROFF_FONTS, f"{case}.ms"], cwd=work, stdout=f, stderr=subprocess.DEVNULL, check=True)
    elif program == "typst":
        subprocess.run([TYPST, "compile", "--ignore-system-fonts", "--font-path", FONTS, f"{case}.typ", pdf.name], cwd=work, capture_output=True, check=True)
    else:
        # (it ends with an error where a line sticks out of the margin, too)
        subprocess.run(["lualatex", "-interaction=batchmode", f"{case}-{program}.tex"], cwd=work, capture_output=True)
    return pdf


def main():
    chapters = (HERE / "time-machine.md").read_text().strip().split("\n\n")
    chapters = chapters[:[i for i, b in enumerate(chapters) if b.startswith("# ")][4]]
    results = {}
    with tempfile.TemporaryDirectory() as d, ThreadPoolExecutor(4) as pool:
        work = Path(d)
        for case, (width, lang, text, start) in CASES.items():
            write(work, case, width, lang, [text] if text else chapters)
            if not text:
                write(work, f"{case}-shown", width, lang, [next(b for b in chapters if b.startswith(" ".join(start)))])
        pdfs = {(c, p): pool.submit(set_it, work, c, CASES[c][1], p) for c in CASES for p in PROGRAMS}
        shown = {(c, p): pool.submit(set_it, work, f"{c}-shown", CASES[c][1], p) for c, p in pdfs if not CASES[c][2] and p not in NOT_SHOWN}
        for (case, program), pdf in pdfs.items():
            width, _, text, start = CASES[case]
            measure.WIDTH = width
            m = measure.measure(str(pdf.result()))
            results.setdefault(case, {"width": width, "programs": {}})["programs"][program] = m
            start = start or tuple(text.split()[:3])
            if program not in NOT_SHOWN:
                (HERE / f"hard-{case}-{program}.svg").write_text(closeup.column(str(shown.get((case, program), pdf).result()), start, width, 100 if case == "addresses" else 60))
            if len(sys.argv) > 1:
                (Path(sys.argv[1]) / pdf.result().name).write_bytes(pdf.result().read_bytes())
    (HERE / "hard.json").write_text(json.dumps(results, indent=1, ensure_ascii=False) + "\n")
    for case, r in results.items():
        for p, m in r["programs"].items():
            print(f'{case:10} {p:13} lines {m["lines"]:4} mean {m["mean"]} >200% {m["over200"]:5} widest {m["widest"][-1][0]:5} hyphens {m["hyphens"]:5} runs {m["hyphen_runs"]:3} out {m["sticking_out"]:3} alone {m["alone"]} score {m["badness"]}')


if __name__ == "__main__":
    main()
