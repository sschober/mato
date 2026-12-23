#!/bin/bash
# latex.sh ENGINE FILE [CLEAN]: sets FILE.tex as often as it takes, as latexmk
# would: with bibtex and makeindex, until the files LaTeX writes for itself
# stay the same. CLEAN: as if for the first time. Says how often it ran.
set -eu
engine=$1 f=$2
[ -z "${3:-}" ] || rm -f "$f".{aux,toc,lof,lot,out,idx,ind,ilg,bbl,blg,cites,log,pdf}
state() { cat "$f".{aux,toc,lof,lot,out,idx,bbl,ind} 2>/dev/null | md5sum; }
runs=0 before=
while [ "$before" != "$(state)" ] && [ $runs -lt 6 ]; do
    before=$(state)
    "$engine" -interaction=batchmode "$f.tex" >/dev/null
    runs=$((runs + 1))
    # (bibtex only when the citations are new)
    cites=$(grep -E '^\\(citation|bibdata|bibstyle)' "$f.aux" | sort -u | md5sum)
    if [ "$cites" != "$(cat "$f.cites" 2>/dev/null)" ] || [ ! -f "$f.bbl" ]; then
        bibtex -terse "$f" >/dev/null
        echo "$cites" >"$f.cites"
    fi
    makeindex -q "$f"
done
echo "$runs runs"
