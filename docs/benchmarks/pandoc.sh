#!/bin/bash
# Sets the benchmark's texts with mato and with Pandoc, takes the times,
# measures the pages and counts the CommonMark examples. Leaves pandoc.json here,
# from which docs/site/build.sh makes its part of the page "Benchmarks". About two minutes.
#
#   docs/benchmarks/pandoc.sh SPEC.json     (https://spec.commonmark.org/0.31.2/spec.json)
#
# Needs pandoc and typst ($PANDOC, $TYPST), lualatex and pdflatex with the Latin
# Modern fonts, hyperfine, pdftotext, and Alegreya as OpenType files ($FONTS).
# LuaLaTeX must have run once before. Nothing else should keep the computer busy meanwhile.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
spec=$(realpath "$1")
export MATO=$(realpath "${MATO:-$here/../../target/release/mato}")
export PANDOC=${PANDOC:-$(command -v pandoc)} TYPST=${TYPST:-$(command -v typst)} FONTS=${FONTS:-/usr/share/fonts/OTF}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
python3 "$here/convert.py" "$here/time-machine.md" "$work" "$FONTS"
cp "$here/style.css" "$work"
cd "$work"
echo 'Hello *world*.' >line.md
# (Pandoc writes a footnote in the line with a bracket)
for t in line chapters book; do sed -E 's/\^\((.*)\)/^[\1]/' $t.md >$t-p.md; done
# the page of style.css, for LaTeX and for Typst
cat >head.tex <<'T'
\ifdefined\pdfmapfile\pdfmapfile{+lm.map}\fi
\frenchspacing\setlength\parindent{13bp}\setlength\parskip{0pt}\raggedbottom
\AtBeginDocument{\fontsize{11bp}{14bp}\selectfont}
\makeatletter
\renewcommand\section{\@startsection{section}{1}{0pt}{-28bp}{14bp}{\normalfont\fontsize{14bp}{14bp}\selectfont}}
\makeatother
T
cat >latex.yaml <<'T'
variables:
  geometry: [paperwidth=419.5bp, paperheight=595.3bp, left=57bp, textwidth=306bp, top=46bp, bottom=62bp, headheight=0pt, headsep=0pt, footskip=28bp]
  indent: true
  lang: en
include-in-header: head.tex
T
# (by its file: by its name LuaLaTeX looks it up in a list of all fonts, which takes seconds more)
cat >font.yaml <<T
variables:
  mainfont: Alegreya-Regular.otf
  mainfontoptions: [Path=$FONTS/, ItalicFont=Alegreya-Italic.otf, BoldFont=Alegreya-Bold.otf, Numbers=OldStyle]
T
cat >head.typ <<'T'
#show: doc => {
  set page(width: 419.5pt, height: 595.3pt, margin: (top: 57pt, right: 56.5pt, bottom: 62pt, left: 57pt), numbering: "1")
  set text(font: "Alegreya", size: 11pt, number-type: "old-style", lang: "en", top-edge: 11pt, bottom-edge: 0pt)
  set par(justify: true, first-line-indent: 13pt, leading: 3pt, spacing: 3pt)
  show heading: it => { set text(size: 14pt, weight: "regular"); block(above: 28pt, below: 14pt, it.body) }
  doc
}
T
cat >set.sh <<'T'
#!/bin/sh
# set.sh PROGRAM TEXT
case $1 in
mato) "$MATO" "$2.md" -o "$2-mato.pdf" ;;
typst) "$PANDOC" --pdf-engine="$TYPST" -B head.typ "$2-p.md" -o "$2-typst.pdf" ;;
typst-fonts) "$PANDOC" --pdf-engine="$TYPST" --pdf-engine-opt=--ignore-system-fonts --pdf-engine-opt=--font-path="$FONTS" -B head.typ "$2-p.md" -o "$2-typst-fonts.pdf" ;;
pdflatex) "$PANDOC" -d latex.yaml --pdf-engine=pdflatex "$2-p.md" -o "$2-pdflatex.pdf" ;;
latex) "$PANDOC" -d latex.yaml -d font.yaml --pdf-engine=lualatex "$2-p.md" -o "$2-latex.pdf" ;;
html-mato) "$MATO" html "$2.md" -o "$2-m.html" ;;
html-pandoc) "$PANDOC" -s --metadata title=x "$2-p.md" -o "$2-p.html" ;;
epub-mato) "$MATO" epub "$2.md" -o "$2-m.epub" ;;
epub-pandoc) "$PANDOC" --metadata title=x "$2-p.md" -o "$2-p.epub" ;;
esac >/dev/null 2>&1
T
for t in line chapters book; do
    runs=8
    [ $t != book ] || runs=5
    c=()
    for p in mato typst-fonts typst pdflatex html-mato html-pandoc epub-mato epub-pandoc; do c+=(-n $p "sh set.sh $p $t"); done
    hyperfine -N -w 1 -r $runs --export-json "times-$t.json" "${c[@]}" >&2
    hyperfine -N -r 2 --export-json "times-$t-latex.json" -n latex "sh set.sh latex $t" >&2
done
python3 -B - "$here" "$spec" <<'E2'
import collections, json, os, re, statistics, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
here, spec = sys.argv[1:]
sys.path.insert(0, here)
import measure
seconds = {}
for t in ("line", "chapters", "book"):
    seconds[t] = {}
    for f in (f"times-{t}.json", f"times-{t}-latex.json"):
        for r in json.load(open(f))["results"]:
            v = r.get("times") or [m["time_wall_clock"]["value"] for m in r["measurements"]]
            name = r["command"].split()[2] if r["command"].startswith("sh ") else r["command"]
            seconds[t][name] = {"median": round(statistics.median(v), 4), "min": round(min(v), 4), "max": round(max(v), 4)}
pages = {p: measure.measure(f"chapters-{p}.pdf") for p in ("mato", "latex", "typst-fonts")}
sizes = {p: os.path.getsize(f"chapters-{p}.pdf") for p in pages}
# the CommonMark examples, judged as commonmark.py judges mato
judge = {"__file__": here + "/commonmark.py", "__name__": "judge"}
exec(open(here + "/commonmark.py").read().rsplit("main()", 1)[0], judge)
examples, seen = json.load(open(spec)), judge["seen"]


def right(reader):
    args = [os.environ["PANDOC"], "-f", reader, "-t", "html", "--wrap=preserve", "--preserve-tabs", "--syntax-highlighting=none"]
    one = lambda e: seen(subprocess.run(args, input=e["markdown"], capture_output=True, text=True).stdout) == seen(e["html"])
    with ThreadPoolExecutor(4) as pool:
        return sum(pool.map(one, examples))


first = lambda *a: subprocess.run(a, capture_output=True, text=True).stdout.splitlines()[0]
versions = [first(os.environ["MATO"], "--version"), first(os.environ["PANDOC"], "--version"), re.sub(r" \(.*", "", first(os.environ["TYPST"], "--version"))]
versions.append(first("lualatex", "--version").removeprefix("This is "))
json.dump({"versions": versions, "seconds": seconds, "pages": pages, "bytes": sizes, "commonmark": {"of": len(examples), "commonmark": right("commonmark"), "markdown": right("markdown")}},
          open(here + "/pandoc.json", "w"), indent=1, ensure_ascii=False)
E2
echo "results in $here/pandoc.json"
