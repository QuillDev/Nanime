#!/usr/bin/env bash
# Linux x86-64 release matching blood/workspace.blood.
set -euo pipefail
archive=$RUNNER_TEMP/blood.tar.gz
tool=$HOME/.blood/toolchains/v0.0.24
curl -fsSL --retry 3 https://github.com/anomalyco/blood/releases/download/v0.0.24/blood-0.0.24-linux-x86_64.tar.gz -o "$archive"
echo "e17a873659d8efbc8b772a50fdfda5d4caa34918f03d69b7bbc519028aceda94  $archive" | sha256sum -c -
mkdir -p "$tool"
tar -xzf "$archive" -C "$tool"
echo "BLOOD=$tool/blood" >> "$GITHUB_ENV"
echo "$tool" >> "$GITHUB_PATH"
