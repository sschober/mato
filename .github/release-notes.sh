#!/bin/sh
# The part of CHANGELOG.md about one version, its links made absolute:
#
#   .github/release-notes.sh 0.14.0
set -eu
cd "$(dirname "$0")/.."
notes=$(awk -v h="## $1" '$0 == h { on = 1; next } /^## / { on = 0 } on' CHANGELOG.md |
    sed "s|](docs/|](https://github.com/sschober/mato/blob/v$1/docs/|g")
[ -n "$notes" ] || { echo "CHANGELOG.md says nothing about $1" >&2; exit 1; }
printf '%s\n' "$notes"
