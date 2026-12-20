#!/bin/bash
# Run the LVGL emulator image with a SD image and a list of timed key presses, take a screenshot at the end.
# Usage: tools/emu_keys.sh <sd.img> <seconds> <out.png> "<key>@<second> <key>@<second> ..."   keys: l r u d ok sl sr end
cd "$(dirname "$0")/.."
SD=$1; SECS=$2; OUT=$3; SEQ=$4
code() { case $1 in l) echo 5;; r) echo 9;; u) echo 7;; d) echo 15;; ok) echo 8;; sl) echo 6;; sr) echo 10;; end) echo 30;; star) echo 4;; esac; }
keys=""
for item in $SEQ; do
  k=${item%@*}; t=${item#*@}
  us=$(python3 -c "print(int($t*1000000))")
  keys="$keys${keys:+,}$(code $k):$us:150000"
done
SHOT=${OUT%.png}.ppm SDCARD=$SD QUIET=1 STOP_US=$((SECS*1000000)) KEYS="$keys" ${EMU:-$HOME/sc6531efm/target/release/sc6531efm} build/flash_e281_lvgl_emu.bin 100000000000 >/dev/null 2>&1 || true
sips -s format png ${OUT%.png}.ppm --out $OUT >/dev/null
