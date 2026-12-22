#!/bin/bash
# Sets the showcase snippets and the tutorial as PDF and HTML and builds
# the documentation pages from them.
#
#   docs/site/build.sh [OUTDIR]      default: docs/site/out
#
# Uses target/release/mato if it exists, else the one in PATH, so the pages
# show what the checked-out code does. Needs pdftoppm and ImageMagick.
set -euo pipefail
docs=$(cd "$(dirname "$0")/.." && pwd)
repo=$(dirname "$docs")
out=${1:-$docs/site/out}
export mato=${MATO:-$repo/target/release/mato}
[ -x "$mato" ] || mato=$(command -v mato)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

# NAME.md in the current directory: NAME.html, NAME.pdf, what mato lint says
# (NAME.lint) and the first page as a PNG, 2x for sharp screens: the bottom
# margin with the page number cut off, then trimmed to what is set
render() {
    local b=$1 h
    timeout 60 "$mato" html --lang en "$b.md" -o "$b.html" 2>/dev/null
    timeout 60 "$mato" "$b.md" -o "$b.pdf" 2>/dev/null
    "$mato" lint "$b.md" >"$b.lint" 2>&1 || true
    pdftoppm -r 192 -f 1 -l 1 -singlefile -png "$b.pdf" "$b.page"
    h=$(magick identify -format %h "$b.page.png")
    magick "$b.page.png" -gravity south -chop "0x$((h * 8 / 100))" -trim +repage \
        -bordercolor white -border 32 "$b.png"
    rm "$b.page.png"
}
export -f render

cp -r "$docs/showcase" "$docs/tutorial" "$work"
for d in showcase tutorial; do
    (cd "$work/$d" && printf '%s\n' [0-9t]*.md | sed 's/\.md$//' | xargs -P 4 -I{} bash -ec 'render "$1"' _ {})
done

python3 "$docs/site/build.py" "$work" "$out" "$("$mato" --version)"
echo "built $out"
