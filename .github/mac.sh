#!/bin/bash
# The programs for the Mac, made on a Mac of one's own, for when GitHub has none
# free (.github/workflows/mac.yml):
#
#   .github/mac.sh v0.17.0 [OUTDIR]        default: ./mato-VERSION-mac
#
# Tests and builds the tag, both for Apple chips and for Intel, looks for
# traces of this computer in them and tries them. With MATO_SITE=HOST:DIR, a
# checkout on another machine, that one's documentation pages are renewed, too
# (docs/site/deploy.sh). Needs both targets:
#
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
set -euo pipefail
tag=${1:?which tag?}
case $tag in v[0-9]*) ;; *) echo "'$tag' is no tag like v0.17.0" >&2; exit 1 ;; esac
[ "$(uname)" = Darwin ] || { echo "this needs a Mac" >&2; exit 1; }
repo=$(cd "$(dirname "$0")/.." && pwd)
out=${2:-$PWD/mato-${tag#v}-mac}
[ ! -e "$out" ] || { echo "$out is there already" >&2; exit 1; }
targets="aarch64-apple-darwin x86_64-apple-darwin"
for t in $targets; do
    rustup target list --installed | grep -qx "$t" || { echo "missing: rustup target add $t" >&2; exit 1; }
done

# not in the home directory: the program contains the path it was built in
work=$(mktemp -d /Users/Shared/mato-build.XXXXXX)
trap 'rm -rf "${work:?}"' EXIT
git clone -q --depth 1 --branch "$tag" "$(git -C "$repo" remote get-url "${MATO_REMOTE:-origin}")" "$work/mato" 2>/dev/null ||
    { echo "no tag $tag to be had" >&2; exit 1; }
cd "$work/mato"
[ "v$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)" = "$tag" ] || { echo "Cargo.toml has another version than $tag" >&2; exit 1; }
# (this script and pack.sh may be newer than the tag)
cp "$repo/.github/pack.sh" .github/

export MACOSX_DEPLOYMENT_TARGET=11.0 CARGO_PROFILE_RELEASE_STRIP=symbols CARGO_TARGET_DIR=$work/target
export RUSTFLAGS="--remap-path-prefix=$HOME=/build" CFLAGS="-ffile-prefix-map=$HOME=/build"
mkdir "$work/out"
echo "tests ..."
cargo test -q --release --locked --lib --test docs >"$work/log" 2>&1 || { tail -40 "$work/log" >&2; exit 1; }
for t in $targets; do
    echo "$t ..."
    .github/pack.sh "$t" "$work/out" >"$work/log" 2>&1 || { tail -40 "$work/log" >&2; exit 1; }
    mkdir "$work/try"
    tar -xzf "$work/out/mato-$t.tar.gz" -C "$work/try" --strip-components 1
    for trace in "$HOME" "$(id -un)"; do
        if gzip -dc "$work/out/mato-$t.tar.gz" | LC_ALL=C grep -aqF -- "$trace"; then
            echo "$t: '$trace' is in the package" >&2
            exit 1
        fi
    done
    # (the one for Intel needs Rosetta here)
    if "$work/try/mato" --version >/dev/null 2>&1; then
        [ "$("$work/try/mato" --version)" = "mato ${tag#v}" ] || { echo "$t: wrong version" >&2; exit 1; }
        "$work/try/mato" lint docs/tutorial/tutorial.md
    elif [ "$t" = "$(uname -m | sed 's/^arm64$/aarch64/')-apple-darwin" ]; then
        echo "$t: does not run" >&2
        exit 1
    else
        echo "$t: cannot be tried on this Mac"
    fi
    rm -rf "${work:?}/try"
done
mkdir -p "$out"
cp "$work"/out/*.tar.gz "$out/"
(cd "$out" && shasum -a 256 -- *.tar.gz | tee SHA256SUMS-mac)
echo "in $out; to be added at https://github.com/sschober/mato/releases/edit/$tag"

if [ -n "${MATO_SITE:-}" ]; then
    echo "documentation pages on ${MATO_SITE%%:*} ..."
    ssh "${MATO_SITE%%:*}" sh -s -- "${MATO_SITE#*:}" "$tag" <<'EOF'
set -e
cd "$1"
[ "$(git rev-parse HEAD)" = "$(git rev-parse "$2^{commit}")" ] || { echo "$1 is not at $2" >&2; exit 1; }
cargo build -q --release
docs/site/deploy.sh | tail -1
EOF
fi
