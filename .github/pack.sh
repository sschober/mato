#!/bin/sh
# Builds mato for one target and packs it: DIR/mato-TARGET.tar.gz
#
#   .github/pack.sh x86_64-unknown-linux-musl DIR
set -eu
target=$1 dir=$(cd "$2" && pwd)
cd "$(dirname "$0")/.."
# (mac.sh uses this for older versions, too: up to 0.22.0 there is no profile for it)
profile=release
if grep -q '^\[profile.dist\]' Cargo.toml; then profile=dist; fi
# without the paths of this computer in the program, where Rust can do that. (Not in
# Cargo.toml: before 1.101 Cargo does not read the file at all then.)
minor=$(cargo --version | cut -d. -f2)
trim=
if [ "$minor" -ge 101 ]; then trim="profile.$profile.trim-paths='object'"; fi
cargo build ${trim:+--config "$trim"} --profile "$profile" --locked --bin mato --target "$target"
name=mato-$target
mkdir "$dir/$name"
cp "${CARGO_TARGET_DIR:-target}/$target/$profile/mato" LICENSE README.md CHANGELOG.md "$dir/$name"
python3 .github/third-party.py "$target" >"$dir/$name/THIRD-PARTY-LICENSES.txt"
# nobody's name in the archive, nor what a Mac knows of the files besides
if tar --version | grep -q bsdtar; then
    set -- --no-xattrs --no-mac-metadata --uid 0 --gid 0 --uname root --gname root
else
    set -- --owner=root:0 --group=root:0
fi
tar -C "$dir" "$@" -czf "$dir/$name.tar.gz" "$name"
