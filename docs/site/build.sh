#!/bin/bash
# Sets the showcase snippets, the tutorial and the start page's examples and
# builds the documentation pages from them. The result stands on its own: it
# can be served from any directory. With MATO_DOCS_GERMAN=1 the pages are there in
# German, too, under de/ (as on laty, not on GitHub Pages).
#
#   docs/site/build.sh [OUTDIR]      default: docs/site/out
#   docs/site/build.sh --pictures    what the repository itself shows on
#                                    GitHub: assets/*.png, docs/showcase.md,
#                                    docs/tutorial/tutorial.pdf (needs
#                                    chromium, too). Run it before a release.
#
# Uses target/release/mato if it exists, else the one in PATH, so the pages
# show what the checked-out code does. Needs pdftoppm and ImageMagick.
set -euo pipefail
docs=$(cd "$(dirname "$0")/.." && pwd)
repo=$(dirname "$docs")
out=${1:-$docs/site/out}
[ "$out" != --pictures ] || out=$repo/assets
export mato=${MATO:-$repo/target/release/mato}
[ -x "$mato" ] || mato=$(command -v mato)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

# NAME.md in the current directory: NAME.html, NAME.pdf, what mato lint says
# (NAME.lint) and the first page as a PNG, 2x for sharp screens: the bottom
# margin with the page number cut off, then trimmed to what is set
render() {
    local b=$1 h n=1 style=()
    # (lint goes by style.css, so it says nothing on a page with its own)
    if [ -f "$b.css" ]; then style=(--style "$b.css"); else "$mato" lint "$b.md" >"$b.lint" 2>&1 || true; fi
    timeout 60 "$mato" html --lang "$lang" "${style[@]}" "$b.md" -o "$b.html" 2>/dev/null
    timeout 60 "$mato" "${style[@]}" "$b.md" -o "$b.pdf" 2>/dev/null
    # (an index is at the end)
    case $b in *-index) n=$(pdfinfo "$b.pdf" | sed -n 's/^Pages: *//p') ;; esac
    pdftoppm -r 192 -f "$n" -l "$n" -singlefile -png "$b.pdf" "$b.page"
    h=$(magick identify -format %h "$b.page.png")
    magick "$b.page.png" -gravity south -chop "0x$((h * 8 / 100))" -trim +repage \
        -bordercolor white -border 32 "$b.png"
    rm "$b.page.png"
}
export -f render
export lang=en

cp -r "$docs/showcase" "$docs/tutorial" "$work"
for d in showcase tutorial; do
    (cd "$work/$d" && printf '%s\n' [0-9t]*.md | sed 's/\.md$//' | xargs -P 4 -I{} bash -ec 'render "$1"' _ {})
done

if [ -n "${MATO_DOCS_GERMAN:-}" ]; then
    mkdir -p "$work/de"
    cp -r "$docs/tutorial" "$work/de"
    cp "$docs/de/tutorial/tutorial.md" "$work/de/tutorial"
    (cd "$work/de/tutorial" && lang=de render tutorial)
fi

# the start page: one text in every style, and three close-ups
cp -r "$docs/site/hero" "$work"
hero() {
    # the same small sheet for all, or an A4 page would be shown too small
    printf '@import "%s";\n:root { --lang: %s; }\n@page { size: 150mm 192mm; margin: 14mm 36mm 14mm 16mm; }\n' "$1" "$lang" >"$1.css"
    timeout 60 "$mato" --style "$1.css" tomato.md -o "$1.pdf" 2>/dev/null
    pdftoppm -r 300 -scale-to-x 1300 -scale-to-y -1 -f 1 -l 1 -singlefile -png "$1.pdf" "$1"
    magick "$1.png" -quality 88 "$1.webp"
}
detail() {
    local css=details.css
    [ ! -f "$1.css" ] || css=$1.css
    timeout 60 "$mato" --style "$css" "$1.md" -o "$1.pdf" 2>/dev/null
    pdftoppm -r 400 -f 1 -l 1 -singlefile -png "$1.pdf" "$1"
    magick "$1.png" -quality 88 "$1.webp"
    rm "$1.pdf"
}
export -f hero detail
(cd "$work/hero"
 { for s in classic book modern letter; do echo "hero $s"; done
   for d in figures paragraph margin; do echo "detail $d"; done; } | sort | xargs -P 4 -I{} bash -ec '{}')
if [ -n "${MATO_DOCS_GERMAN:-}" ]; then
    cp -r "$docs/de/site/hero" "$work/de"
    (cd "$work/de/hero" && export lang=de && printf 'hero %s\n' classic book modern letter | xargs -P 4 -I{} bash -ec '{}')
fi

if [ "${1:-}" = --pictures ]; then
    python3 "$docs/site/build.py" "$work" "$out"
    cp "$work/tutorial/tutorial.pdf" "$docs/tutorial/tutorial.pdf"
    # the text and the set page, side by side
    cp "$docs/site/site.css" "$repo"/assets/logo*.svg "$work"
    cp -r "$docs/fonts" "$work"
    { cat <<'END'
<!DOCTYPE html><meta charset="utf-8"><link rel="stylesheet" href="site.css">
<style>body { width: 1240px; background: var(--leaf); } .hero { padding: 2.4rem 2.4rem 2.4rem; gap: 2.4rem; margin: 0; align-items: center; }
.hero .source { font-size: .92rem; margin: 0; } .set { padding: 0; }</style>
<body><section class="hero"><pre class="source"><code>
END
      sed 's/&/\&amp;/g; s/</\&lt;/g' "$work/hero/tomato.md"
      echo '</code></pre><div class="set"><img src="hero/book.webp" style="display:block"></div></section>'
    } >"$work/readme.html"
    chromium --headless --disable-gpu --hide-scrollbars --user-data-dir="$work/profile" --window-size=1240,796 \
        --force-device-scale-factor=1.5 --virtual-time-budget=4000 --screenshot="$work/readme.png" "file://$work/readme.html" 2>/dev/null
    magick "$work/readme.png" -strip +dither -colors 96 "PNG8:$out/hero.png"
    # the sample page in every style
    "$mato" styles samples "$work/styles" >/dev/null 2>&1
    (cd "$work/styles"
     for f in *.pdf; do pdftoppm -r 150 -scale-to-x 520 -scale-to-y -1 -f 1 -l 1 -singlefile -png "$f" "${f%.pdf}"; done
     magick montage -font Alegreya-Regular -pointsize 34 -fill '#17231c' -background '#edf3ec' -geometry 520x+22+22 -tile 4x \
        $(for s in classic book modern letter; do echo "-label $s $s.png"; done) -strip +dither -colors 48 "PNG8:$out/styles.png")
    echo "pictures in $out"
    exit
fi
python3 "$docs/site/build.py" "$work" "$out" "$("$mato" --version)"
echo "built $out"
