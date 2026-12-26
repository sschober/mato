#!/bin/bash
# Sets the same text with mato, groff and LaTeX (and Typst, for its pages only: its times are in pandoc.sh), takes the times and measures
# the pages. Leaves results.json, the PDFs of the chapters and pictures of
# them here, from which docs/site/build.sh makes the pages "Benchmarks" and "Typography":
#
#   docs/benchmarks/run.sh                 all of it, about three minutes
#   docs/benchmarks/run.sh chapters book   the times of these texts only
#   docs/benchmarks/run.sh thesis
#   docs/benchmarks/run.sh --pages         no times
#
# chapters and book are plain text; thesis has pictures, tables, references, a
# bibliography, contents and an index (thesis.py). LaTeX sets that one as often as it takes (latex.sh).
#
# Needs groff, typst ($TYPST), lualatex and pdflatex (fontspec, microtype, geometry), hyperfine,
# bibtex, makeindex, pdftoppm and ImageMagick, and Alegreya twice: as OpenType files for mato and
# LaTeX ($FONTS), and made ready for groff (a font directory with devpdf/,
# $GROFF_FONTS). LaTeX must have run once before. Nothing else should keep the computer busy meanwhile.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mato=${MATO:-$here/../../target/release/mato}
groff=${GROFF:-$(command -v groff)}
export TYPST=${TYPST:-$(command -v typst)}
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
typst) "$TYPST" compile --ignore-system-fonts --font-path "$FONTS" "$2.typ" "$2-typst.pdf" ;;
latex) lualatex -interaction=batchmode -jobname="$2-latex" "$2.tex" ;;
latex-plain) lualatex -interaction=batchmode -jobname="$2-latex-plain" "$2-plain.tex" ;;
pdflatex) pdflatex -interaction=batchmode -jobname="$2-pdflatex" "$2-pdf.tex" ;;
thesis-mato) ./mato --style thesis.css thesis.md -o thesis-mato.pdf ;;
thesis-pdflatex) ./latex.sh pdflatex thesis-pdf clean >runs-pdflatex ;;
thesis-latex) ./latex.sh lualatex thesis clean >runs-latex ;;
esac >/dev/null 2>"$2-$1.err"
E
export GROFF=$groff GROFF_FONTS=$groff_fonts FONTS=$fonts
programs="mato groff latex latex-plain pdflatex"
[ $# -gt 0 ] || set -- chapters book thesis
if [[ " $* " = *" thesis "* ]]; then
    python3 "$here/thesis.py" "$here/time-machine.md" "$work" "$fonts"
    cp "$here/latex.sh" "$work"
    hyperfine -w 1 -r 5 --export-json times-t1.json -n mato "sh set.sh thesis-mato" >&2
    hyperfine -r 5 --export-json times-t2.json -n pdflatex "sh set.sh thesis-pdflatex" >&2
    hyperfine -r 2 --export-json times-t3.json -n latex "sh set.sh thesis-latex" >&2
    for p in mato pdf; do
        # the contents, the first chapter, the index
        last=$(pdfinfo "thesis-$p.pdf" | sed -n 's/^Pages: *//p')
        first=$(for n in $(seq "$last"); do pdftotext -f "$n" -l "$n" "thesis-$p.pdf" - | grep -qx 'Chapter 1' && echo "$n" && break; done)
        for n in 1 "$first" "$last"; do pdftoppm -r 110 -f "$n" -l "$n" -singlefile -png "thesis-$p.pdf" "t-$p-$n"; done
        magick "t-$p-1.png" "t-$p-$first.png" "t-$p-$last.png" -bordercolor '#cfdacf' -border 1 +append -quality 80 "$here/thesis-$p.webp"
    done
    mv "$here/thesis-pdf.webp" "$here/thesis-latex.webp"
    # the same again to look at, with smaller photographs (7 MB each otherwise)
    mkdir small
    python3 "$here/thesis.py" "$here/time-machine.md" small "$fonts" small
    (cd small && ../mato --style thesis.css thesis.md -o thesis-mato.pdf && ../latex.sh pdflatex thesis-pdf clean) >&2
    cp small/thesis-mato.pdf "$here/thesis-mato.pdf"
    cp small/thesis-pdf.pdf "$here/thesis-latex.pdf"
fi
if [ "$1" != --pages ]; then
    for text in chapters book; do
        [[ " $* " = *" $text "* ]] || continue
        runs=10
        [ $text = chapters ] || runs=3
        c=()
        for p in $programs; do c+=(-n "$p" "sh set.sh $p $text"); done
        hyperfine -w 1 -r $runs --export-json "times-$text.json" "${c[@]}" >&2
    done
else
    :
fi
[ -f chapters-latex.pdf ] || for p in $programs; do sh set.sh "$p" chapters; done
sh set.sh typst chapters
pdfs=()
for p in mato groff latex latex-plain typst; do pdfs+=("chapters-$p.pdf"); done
python3 "$here/measure.py" "${pdfs[@]}" >measured.json
{
    "$mato" --version
    "$groff" --version | sed -n '1s/GNU groff version/groff/p'
    lualatex --version | sed -n '1s/^This is //p'
    sed -n 's/^model name.*: //p' /proc/cpuinfo | head -1
    "$TYPST" --version | sed 's/ (.*//'
} >versions
python3 - "$here/results.json" <<'E'
import json, os, statistics, subprocess, sys
old = json.load(open(sys.argv[1])) if os.path.exists(sys.argv[1]) else {}
times = old.get("seconds", {})
for text, f in [("chapters", "times-chapters.json"), ("book", "times-book.json"), *(("thesis", f"times-t{k}.json") for k in (1, 2, 3))]:
    if os.path.exists(f):
        if not f.endswith(("t2.json", "t3.json")):
            times[text] = {}
        for r in json.load(open(f))["results"]:
            # hyperfine 1 has "times", 2 "measurements"
            t = r.get("times") or [m["time_wall_clock"]["value"] for m in r["measurements"]]
            times[text][(r["command"].split()[2] if r["command"].startswith("sh ") else r["command"]).removeprefix("thesis-")] = {
                "median": round(statistics.median(t), 4), "min": round(min(t), 4), "max": round(max(t), 4)}
pages = {f[9:-4]: m for f, m in json.load(open("measured.json")).items()}
sizes = {p: os.path.getsize(f"chapters-{p}.pdf") for p in pages}
words = {t: len(open(f"{t}.md").read().split()) for t in ("chapters", "book")}
v = open("versions").read().splitlines()
versions = dict(zip(("mato", "groff", "latex", "computer", "typst"), v))
thesis = old.get("thesis", {})
if os.path.exists("thesis-mato.pdf"):
    pages_of = lambda f: int(subprocess.run(["pdfinfo", f], capture_output=True, text=True).stdout.split("Pages:")[1].split()[0])
    thesis = {p: {"pages": pages_of(f), "bytes": os.path.getsize(f)} for p, f in (("mato", "thesis-mato.pdf"), ("pdflatex", "thesis-pdf.pdf"), ("latex", "thesis.pdf"))}
    for p in ("pdflatex", "latex"):
        thesis[p]["runs"] = int(open(f"runs-{p}").read().split()[0])
json.dump({"versions": versions, "words": words, "seconds": times, "bytes": sizes, "pages": pages, "thesis": thesis}, open(sys.argv[1], "w"), indent=1, ensure_ascii=False)
E
# one paragraph from close by
for p in mato latex typst groff; do python3 -B "$here/closeup.py" "chapters-$p.pdf" "$here/closeup-$p.svg"; done
# paragraphs that are hard to set
MATO=$mato FONTS=$fonts python3 -B "$here/hard.py"
# one page whole
for p in mato groff latex typst; do
    cp "chapters-$p.pdf" "$here/$p.pdf"
    pdftoppm -r 220 -f 2 -l 2 -singlefile -png "chapters-$p.pdf" "$p"
    magick "$p.png" -quality 82 "$here/$p.webp"
done
echo "results in $here"
