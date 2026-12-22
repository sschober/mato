#!/bin/sh
# Puts the programs for one system into a tag's release, which it makes if
# the other system has not done so yet:
#
#   .github/publish.sh v0.16.0 linux DIR
set -eu
tag=$1 system=$2 dir=$3
notes=$(mktemp)
"$(dirname "$0")/release-notes.sh" "${tag#v}" >"$notes"
cd "$dir"
sha256sum -- *.tar.gz >"SHA256SUMS-$system"
cat "SHA256SUMS-$system"
there() { gh release view "$tag" >/dev/null 2>&1; }
# (both systems may be here at the same time)
there || gh release create "$tag" --verify-tag --title "mato ${tag#v}" --notes-file "$notes" || there
gh release upload "$tag" --clobber ./*.tar.gz "SHA256SUMS-$system"
