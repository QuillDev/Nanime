#!/usr/bin/env bash
# Linux x86-64 release matching blood/workspace.blood.
set -euo pipefail
archive=$RUNNER_TEMP/blood.tar.gz
tool=$HOME/.blood/toolchains/v0.0.27
curl -fsSL --retry 3 https://github.com/anomalyco/blood/releases/download/v0.0.27/blood-0.0.27-linux-x86_64.tar.gz -o "$archive"
echo "cf8ed8424b7a6bf28425c3464ba9f4d4c005bd0a3c424a14df612ece0e28878a  $archive" | sha256sum -c -
mkdir -p "$tool"
tar -xzf "$archive" -C "$tool"
echo "BLOOD=$tool/blood" >> "$GITHUB_ENV"
echo "$tool" >> "$GITHUB_PATH"
