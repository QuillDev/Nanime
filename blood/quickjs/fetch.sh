#!/bin/bash
# Gets the QuickJS source and builds the library this package links.
set -euo pipefail
cd "$(dirname "$0")"
want=755a7a2f1c432402e31d7b7e903be09ce30d73a3be6ed4c9f219e1c0621946c7
flags="-O2 -march=x86-64-v3 -D_GNU_SOURCE -fstack-protector-strong -w"
# The library is built again when the source, the flags or our own files change.
built="$want $flags $(cat plugin.c prelude.js | sha256sum)"
[ -f libnako_quickjs.a ] && [ "$(cat libnako_quickjs.built 2>/dev/null)" = "$built" ] && exit 0
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
curl -fsSL --max-time 120 -o "$tmp/a.zip" https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/quickjs-amalgam.zip
echo "$want  $tmp/a.zip" | sha256sum -c --quiet
unzip -q -j "$tmp/a.zip" '*quickjs-amalgam.c' '*quickjs.h' -d "$tmp"
${CC:-clang} $flags -c "$tmp/quickjs-amalgam.c" -o "$tmp/quickjs.o"
${CC:-clang} $flags -I "$tmp" -c plugin.c -o "$tmp/plugin.o"
ar rcs "$tmp/lib.a" "$tmp/quickjs.o" "$tmp/plugin.o"
mv "$tmp/lib.a" libnako_quickjs.a
echo "$built" >libnako_quickjs.built
