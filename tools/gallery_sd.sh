#!/bin/bash
# Test SD image for the Gallery in the emulator: the apps plus the JPEGs in $1 (default /tmp/pics) spread over a few folders.
# Usage: tools/gallery_sd.sh [pictures-dir] -> build/sd-gal.img
set -e
cd "$(dirname "$0")/.."
D=${1:-/tmp/pics}
args=()
i=0
for f in "$D"/*.jpg "$D"/*.png "$D"/*.bmp; do
  [ -f "$f" ] || continue
  i=$((i+1))
  case $((i % 3)) in 0) dir=TRIP;; 1) dir=FOOD;; *) dir=CITY;; esac
  args+=(--pic "$f=$dir/P$(printf %02d $i).${f##*.}")
done
${CARGO:-cargo} run -q -p mkapp -- image -o build/sd-gal.img build/apps/gallery.sexy "${args[@]}"
echo "build/sd-gal.img: $i pictures"
