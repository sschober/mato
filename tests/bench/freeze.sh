#!/bin/bash
# Freezes troff-kp's output for the bench fixtures (see tests/bench.rs):
# every NAME.md in each given directory is set by matogro and groff with
# mom and troff-kp, and its output lines go to NAME.ref.lines.
#
#   tests/bench/freeze.sh DIR... [-- NAME...]   default: all NAME.md in DIR
#
# The directory holds the preamble.mom of its documents and, optionally,
# a file `lang` (default den) with the hyphenation language. Needs groff,
# troff-kp (as troff), mato's fonts (matofont install) and the mato programs in target/release. Run it only to add
# fixtures or after an intended change of the groff output: the frozen
# lines are the reference grout is measured against.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
bin=$repo/target/release
(cd "$repo" && cargo build --release --quiet --bin matogro --example groutlines)
# mato's data directory: troff reads the font descriptions grout reads
data=${MATO_DATA_DIR:-}; data=${data%%:*}
data=${data:-${XDG_DATA_HOME:-$HOME/.local/share}/mato}
export GROFF_FONT_PATH=/usr/share/groff/current/font:/usr/local/share/groff/site-font
export GROFF_TMAC_PATH=/usr/local/share/groff/site-tmac:/usr/share/groff/current/tmac
dirs=(); names=()
while [ $# -gt 0 ]; do
    if [ "$1" = "--" ]; then shift; names=("$@"); break; fi
    dirs+=("$1"); shift
done
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for d in "${dirs[@]}"; do
    lang=den
    [ -f "$d/lang" ] && lang=$(tr -d ' \n' < "$d/lang")
    for md in "$d"/*.md; do
        b=$(basename "$md" .md)
        if [ ${#names[@]} -gt 0 ] && [[ ! " ${names[*]} " == *" $b "* ]]; then continue; fi
        (cd "$d" && "$bin/matogro" -l "$lang" "$b.md" 2>/dev/null > "$work/$b.mom")
        # troff itself: groff here does not pass -F on (the groff above
        # sets the same output with groff's site-font)
        (cd "$d" && preconv -e UTF-8 < "$work/$b.mom" | troff -F "$data" -Tpdf -mom -m"$lang" 2>/dev/null > "$work/$b.grout")
        "$bin/examples/groutlines" "$work/$b.grout" > "$d/$b.ref.lines"
        echo "froze $d/$b"
    done
done
