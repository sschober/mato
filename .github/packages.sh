#!/bin/sh
# The files with which package managers install mato, for a version that is
# released on GitHub; they are written into DIR, nothing is published:
#
#   .github/packages.sh 0.31.0 DIR
#
#   DIR/aur/PKGBUILD, .SRCINFO   for Arch Linux: the repository `mato-bin` of the AUR
#   DIR/homebrew/Formula/mato.rb for Homebrew: a repository `homebrew-mato`, a "tap"
#
# (crates.io: `cargo publish`; the crate is `matoset`)
set -eu
version=${1:?which version?} dir=${2:?where to?}
url=https://github.com/sschober/mato
mkdir -p "$dir/aur" "$dir/homebrew/Formula"
tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT
curl -fsSL "$url/releases/download/v$version/SHA256SUMS-linux" -o "$tmp/sums" || { echo "there is no release $version with programs for Linux" >&2; exit 1; }
curl -fsSL "$url/archive/refs/tags/v$version.tar.gz" -o "$tmp/source.tar.gz"
of() { awk -v f="mato-$1-unknown-linux-musl.tar.gz" '$2 == f || $2 == "*" f { print $1 }' "$tmp/sums" | grep -E '^[0-9a-f]{64}$'; }
intel=$(of x86_64) arm=$(of aarch64) source=$(sha256sum "$tmp/source.tar.gz" | cut -d' ' -f1)

cat >"$dir/aur/PKGBUILD" <<EOF
# Maintainer: sschober
pkgname=mato-bin
pkgver=$version
pkgrel=1
pkgdesc='Typesets Markdown into PDF, with its own line breaking and hyphenation (no TeX, no browser)'
arch=('x86_64' 'aarch64')
url='$url'
license=('MIT')
optdepends=('curl: mato fonts install' 'unzip: mato fonts install' 'poppler: pictures that are PDFs, in mato serve')
provides=('mato')
conflicts=('mato')
options=('!strip')
source_x86_64=("\$pkgname-\$pkgver-x86_64.tar.gz::\$url/releases/download/v\$pkgver/mato-x86_64-unknown-linux-musl.tar.gz")
source_aarch64=("\$pkgname-\$pkgver-aarch64.tar.gz::\$url/releases/download/v\$pkgver/mato-aarch64-unknown-linux-musl.tar.gz")
sha256sums_x86_64=('$intel')
sha256sums_aarch64=('$arm')

package() {
  cd "mato-\$CARCH-unknown-linux-musl"
  install -Dm755 mato "\$pkgdir/usr/bin/mato"
  install -Dm644 -t "\$pkgdir/usr/share/licenses/\$pkgname" LICENSE THIRD-PARTY-LICENSES.txt
  install -Dm644 -t "\$pkgdir/usr/share/doc/mato" README.md CHANGELOG.md
  ./mato man install "\$pkgdir/usr/share/man" >/dev/null
  local shell
  for shell in fish bash zsh; do ./mato completions \$shell >"completions.\$shell"; done
  install -Dm644 completions.fish "\$pkgdir/usr/share/fish/vendor_completions.d/mato.fish"
  install -Dm644 completions.bash "\$pkgdir/usr/share/bash-completion/completions/mato"
  install -Dm644 completions.zsh "\$pkgdir/usr/share/zsh/site-functions/_mato"
}
EOF
if command -v makepkg >/dev/null; then
    (cd "$dir/aur" && makepkg --printsrcinfo >.SRCINFO)
else
    echo "no makepkg here: .SRCINFO is missing, 'makepkg --printsrcinfo > .SRCINFO' on Arch Linux" >&2
fi

cat >"$dir/homebrew/Formula/mato.rb" <<EOF
class Mato < Formula
  desc "Typesets Markdown into PDF, with its own line breaking and hyphenation"
  homepage "$url"
  url "$url/archive/refs/tags/v$version.tar.gz"
  sha256 "$source"
  license "MIT"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    system bin/"mato", "man", "install", man
    generate_completions_from_executable(bin/"mato", "completions")
  end

  def caveats
    <<~TEXT
      The fonts of mato's styles are not part of it:
        mato fonts install
    TEXT
  end

  test do
    (testpath/"a.md").write "# Hello\n\nSome text.\n"
    system bin/"mato", "html", "a.md", "-o", "a.html"
    assert_match "Some text.", (testpath/"a.html").read
  end
end
EOF
echo "$dir/aur and $dir/homebrew are for $version"
