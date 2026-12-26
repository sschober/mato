#!/bin/sh
# Builds the documentation pages and installs them on laty, where nginx
# serves /srv/www/landing as / (so the pages appear at /mato/).
set -e
here=$(cd "$(dirname "$0")" && pwd)
dest=${MATO_DOCS_DEST:-/srv/www/landing/mato}
rm -rf "$here/out"
MATO_DOCS_GERMAN=1 "$here/build.sh" "$here/out"
# --delete: everything in there is made by build.sh
sudo rsync -r --delete --chmod=D755,F644 "$here/out/" "$dest/"
echo "deployed to $dest"
