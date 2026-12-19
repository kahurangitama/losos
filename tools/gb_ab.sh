#!/bin/sh
# A/B: build the bench gb app twice (current tree, and with ppu.rs replaced by a baseline file), run both in the emulator on the
# same ROM and print "500 frames ms" for each. Usage: gb_ab.sh <rom> <baseline ppu.rs> [seconds]
set -e
cd "$(dirname "$0")/.."
ROM=$1; BASE=$2; SECS=${3:-75}
CUR=apps/gb/core/src/ppu.rs; cp $CUR /tmp/gb_ab_cur.rs
run() { # name
  tools/gb_bench.sh "$ROM" $SECS >/dev/null 2>&1; cp build/gbbench/shot.ppm build/gbbench/shot_$1.ppm; }
cp "$BASE" $CUR; (run base) ; cp /tmp/gb_ab_cur.rs $CUR; run new
echo "shots: build/gbbench/shot_base.ppm shot_new.ppm"
