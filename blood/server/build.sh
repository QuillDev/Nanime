#!/usr/bin/env bash
# Builds the server into build/nanime-server. Needs Clang and OpenSSL's development files.
set -euo pipefail
cd "$(dirname "$0")/.."
BLOOD="${BLOOD:-$HOME/.blood/toolchains/v0.0.27/blood}"
"$BLOOD" pkg fetch
bash sqlite/fetch.sh
bash quickjs/fetch.sh
mkdir -p ../build
# A build that fails must not leave an older server behind to be run by mistake.
rm -f ../build/nanime-server
"$BLOOD" build nanime.server.main -o ../build/nanime-server
