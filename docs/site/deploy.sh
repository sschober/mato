#!/bin/sh
# Builds the documentation pages and installs them on laty, where nginx
# serves /srv/www/landing as / (so the pages appear at /mato/).
set -e
here=$(cd "$(dirname "$0")" && pwd)
dest=${MATO_DOCS_DEST:-/srv/www/landing/mato}
rm -rf "$here/out"
"$here/build.sh" "$here/out"
sudo install -d -m 755 "$dest"
(cd "$here/out" && find . -type f) | while read -r f; do
    sudo install -D -m 644 "$here/out/$f" "$dest/$f"
done
echo "deployed to $dest"
