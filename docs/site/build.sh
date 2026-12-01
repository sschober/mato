#!/bin/bash
# Renders the showcase snippets and the tutorial with every mato renderer
# and builds the documentation pages from them.
#
#   docs/site/build.sh [OUTDIR]      default: docs/site/out
#
# Uses the mato programs in target/release if they exist, else the ones in
# PATH, so the pages always show what the checked-out code does.
set -euo pipefail
docs=$(cd "$(dirname "$0")/.." && pwd)
repo=$(dirname "$docs")
out=${1:-$docs/site/out}
bin=$repo/target/release
[ -x "$bin/matogrout" ] || bin=$(dirname "$(command -v matogrout)")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"
ulimit -v 2000000

# mato's data directory (fonts, hyphenation), for the groff comparison
data=${MATO_DATA_DIR:-}; data=${data%%:*}
data=${data:-${XDG_DATA_HOME:-$HOME/.local/share}/mato}

# NAME.md set by groff and mom for comparison: matogro writes the mom
# source, groff -Z sets it with mato's fonts and patterns, matogropdf
# makes the PDF (as gropdf_zig did, byte for byte): what matopdf did
# until 0.2.27, since
# printf drops the empty last line matogro's println adds. Skipped
# without groff.
groff_pdf() {
    local b=$1
    command -v groff >/dev/null || return 0
    timeout 60 bash -c 'printf "%s\\n" "$("$1/matogro" -l en "$2.md")" \
        | groff -Z -Tpdf -F "$3" -M "$3/hyphen" -mom -men -K UTF-8 \
        | "$1/matogropdf" -F "$3" > "$2.groff.pdf"' _ "$bin" "$b" "$data" 2>"$b.groff.warn" || true
    [ -s "$b.groff.pdf" ] || rm -f "$b.groff.pdf"
}

# render NAME.md in the current directory: NAME.html, NAME.grout.pdf,
# NAME.groff.pdf, what matogrout and groff print on stderr
# (NAME.grout.warn, NAME.groff.warn) and NAME.lint (matolint)
render() {
    local b=$1
    timeout 60 "$bin/matohtml" -l en "$b.md" 2>/dev/null >/dev/null || true
    timeout 60 "$bin/matogrout" "$b.md" -o "$b.grout.pdf" 2>"$b.grout.warn" || true
    groff_pdf "$b"
    "$bin/matolint" "$b.md" >"$b.lint" 2>&1 || true
}

# the first page of a PDF as a PNG, 2x for sharp screens: the bottom
# margin with the page number cut off, then trimmed to what is set
png() {
    pdftoppm -r 192 -f 1 -l 1 -singlefile -png "$1.pdf" "$work/page" 2>/dev/null
    local h
    h=$(magick identify -format %h "$work/page.png")
    magick "$work/page.png" -gravity south -chop "0x$((h * 8 / 100))" -trim +repage \
        -bordercolor white -border 32 "$1.png"
}

cp -r "$docs/showcase" "$work/showcase"
cd "$work/showcase"
for f in [0-9]*.md; do
    b=${f%.md}
    render "$b"
    for k in grout groff; do [ -f "$b.$k.pdf" ] && png "$b.$k"; done
done

cp -r "$docs/tutorial" "$work/tutorial"
cd "$work/tutorial"
render tutorial

python3 "$docs/site/build.py" "$work" "$out" "$("$bin/matohtml" -v 2>&1 | head -1)"
echo "built $out"
