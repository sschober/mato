#!/bin/sh
# Installs the fonts and hyphenation patterns mato needs into its data
# directory (${MATO_DATA_DIR:-${XDG_DATA_HOME:-~/.local/share}/mato}).
# This is now `matofont install` (src/fontinstall.rs); the script only
# finds matofont and passes mato's data/ along, for those used to it.
#
#   --reinstall   make fonts again that are installed already
#   --from-groff  first copy fonts an older version installed into groff's
#                 site-font
set -e
repo=$(cd "$(dirname "$0")" && pwd)
bin="$repo/target/release/matofont"
[ -x "$bin" ] || bin=$(command -v matofont) || {
  echo "matofont not found: build mato first (cargo build --release or cargo install --path .)" 1>&2
  exit 1
}
exec "$bin" install --data "$repo/data" "$@"
