#!/bin/bash
# Sets the same text with mato, groff and LaTeX, takes the times and measures
# the pages. Leaves results.json, the PDFs of the chapters and pictures of
# them here, from which docs/site/build.sh makes the page "Benchmarks":
#
#   docs/benchmarks/run.sh            all of it, about two minutes
#   docs/benchmarks/run.sh --pages    without taking the times again
#
# Needs groff, lualatex and pdflatex (fontspec, microtype, geometry), hyperfine,
# pdftoppm and ImageMagick, and Alegreya twice: as OpenType files for mato and
# LaTeX ($FONTS), and made ready for groff (a font directory with devpdf/,
# $GROFF_FONTS). LaTeX must have run once before. Nothing else should keep the computer busy meanwhile.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mato=${MATO:-$here/../../target/release/mato}
groff=${GROFF:-$(command -v groff)}
fonts=${FONTS:-/usr/share/fonts/OTF}
groff_fonts=${GROFF_FONTS:-$HOME/.local/share/mato}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
python3 "$here/convert.py" "$here/time-machine.md" "$work" "$fonts"
cp "$here/style.css" "$work"
cd "$work"
ln -s "$(realpath "$mato")" mato
cat >set.sh <<'E'
#!/bin/sh
# set.sh PROGRAM TEXT
case $1 in
mato) ./mato "$2.md" -o "$2-mato.pdf" ;;
groff) "$GROFF" -k -men -ms -Tpdf -dpaper=a5 -P-pa5 -F "$GROFF_FONTS" "$2.ms" >"$2-groff.pdf" ;;
latex) lualatex -interaction=batchmode -jobname="$2-latex" "$2.tex" ;;
latex-plain) lualatex -interaction=batchmode -jobname="$2-latex-plain" "$2-plain.tex" ;;
pdflatex) pdflatex -interaction=batchmode -jobname="$2-pdflatex" "$2-pdf.tex" ;;
esac >/dev/null 2>"$2-$1.err"
E
export GROFF=$groff GROFF_FONTS=$groff_fonts
programs="mato groff latex latex-plain pdflatex"
if [ "${1:-}" != --pages ]; then
    for text in chapters book; do
        runs=10
        [ $text = chapters ] || runs=3
        c=()
        for p in $programs; do c+=(-n "$p" "sh set.sh $p $text"); done
        hyperfine -w 1 -r $runs --export-json "times-$text.json" "${c[@]}" >&2
    done
else
    for p in $programs; do sh set.sh "$p" chapters; done
fi
pdfs=()
for p in mato groff latex latex-plain; do pdfs+=("chapters-$p.pdf"); done
python3 "$here/measure.py" "${pdfs[@]}" >measured.json
{
    "$mato" --version
    "$groff" --version | sed -n '1s/GNU groff version/groff/p'
    lualatex --version | sed -n '1s/^This is //p'
    sed -n 's/^model name.*: //p' /proc/cpuinfo | head -1
} >versions
python3 - "$here/results.json" <<'E'
import json, os, statistics, sys
old = json.load(open(sys.argv[1])) if os.path.exists(sys.argv[1]) else {}
times = old.get("seconds", {})
for text in ("chapters", "book"):
    if os.path.exists(f := f"times-{text}.json"):
        times[text] = {}
        for r in json.load(open(f))["results"]:
            # hyperfine 1 has "times", 2 "measurements"
            t = r.get("times") or [m["time_wall_clock"]["value"] for m in r["measurements"]]
            times[text][r["command"].split()[2] if r["command"].startswith("sh ") else r["command"]] = {
                "median": round(statistics.median(t), 4), "min": round(min(t), 4), "max": round(max(t), 4)}
pages = {f[9:-4]: m for f, m in json.load(open("measured.json")).items()}
sizes = {p: os.path.getsize(f"chapters-{p}.pdf") for p in pages}
words = {t: len(open(f"{t}.md").read().split()) for t in ("chapters", "book")}
v = open("versions").read().splitlines()
versions = old["versions"] if "seconds" in old and not os.path.exists("times-book.json") else dict(zip(("mato", "groff", "latex", "computer"), v))
json.dump({"versions": versions, "words": words, "seconds": times, "bytes": sizes, "pages": pages}, open(sys.argv[1], "w"), indent=1, ensure_ascii=False)
E
# one page whole, one paragraph from close by
for p in mato groff latex; do
    cp "chapters-$p.pdf" "$here/$p.pdf"
    pdftoppm -r 220 -f 2 -l 2 -singlefile -png "chapters-$p.pdf" "$p"
    magick "$p.png" -quality 82 "$here/$p.webp"
done
echo "results in $here"
