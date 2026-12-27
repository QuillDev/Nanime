#!/usr/bin/env bash
# Local, synthetic video and audio for the serverless sample library.
set -euo pipefail
cd "$(dirname "$0")/assets"
if [[ -s sample.mp4 && sample.mp4 -nt ../sample.sh ]]; then exit 0; fi
out=sample-$$.mp4
trap 'rm -f "$out"' EXIT
ffmpeg -nostdin -loglevel error -filter_threads 2 \
  -f lavfi -i 'gradients=size=640x360:rate=24:c0=0x160f2f:c1=0x964165:c2=0x392056:c3=0xefa566:nb_colors=4:speed=0.01:seed=14' \
  -f lavfi -i 'aevalsrc=0.06*sin(2*PI*(330+110*mod(floor(t/2)\,3))*t)*exp(-4*mod(t\,2)):s=44100' \
  -vf "drawtext=fontfile=geist.ttf:text='nanime':fontsize=42:fontcolor=white:x=(w-tw)/2:y=(h-th)/2-18,drawtext=fontfile=geist.ttf:text='%{pts\\:gmtime\\:0\\:%M\\\\\\:%S}':fontsize=22:fontcolor=white:x=(w-tw)/2:y=(h-th)/2+28" \
  -t 60 -c:v libx264 -threads 2 -preset veryfast -g 48 -crf 25 -pix_fmt yuv420p \
  -c:a aac -b:a 64k -movflags +faststart "$out"
mv "$out" sample.mp4
