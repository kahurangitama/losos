#!/bin/sh
# Game Boy speed in the sc6531efm emulator: builds the gb app with the `bench` feature (no frame pacing, no skipping),
# puts a ROM on a card, starts the first ROM and prints the on-screen counters ("frames ms" at the bottom right).
# Usage: tools/gb_bench.sh <rom file> [seconds of emulated time, default 12; 40 gets into the game of a typical ROM]   (needs the LVGL emulator image: make flash-lvgl-emu)
set -e
cd "$(dirname "$0")/.."
ROM=${1:?usage: gb_bench.sh <rom> [seconds]}
SECS=${2:-12}
CARGO=${CARGO:-cargo}
TARGET=thumbv5te-none-eabi
EMU=${EMU:-$HOME/sc6531efm/target/release/sc6531efm}
mkdir -p build/gbbench
RUSTFLAGS="-C target-cpu=arm926ej-s -C relocation-model=pic -C target-feature=-thumb-mode" $CARGO build -q -p app-gb --features device,bench --bin gb \
  --profile fast --target $TARGET -Z build-std=core -Z build-std-features=compiler-builtins-mem --target-dir build/target/appbench
cp build/target/appbench/$TARGET/fast/gb build/gbbench/gb.elf
$CARGO run -q -p mkapp -- elf --meta apps/gb/metadata.json build/gbbench/gb.elf -o build/gbbench/gb.sexy
EXT=$(echo "${ROM##*.}" | tr a-z A-Z)
$CARGO run -q -p mkapp -- image -o build/gbbench/sd.img build/gbbench/gb.sexy --rom "$ROM=GAME.$EXT"
# Home -> OK opens the menu, whose centre tile is the only app (5th tile), OK starts it, OK starts the first ROM.
# (the app asks for the display.direct permission on launch: the second OK allows it)
K="8:4000000:100000,8:5500000:100000,8:6800000:100000,8:8500000:100000"
# (bench builds press their own buttons by frame number; these are only for non-bench use)
t=11; while [ $t -lt ${PRESS_UNTIL:-0} ] && [ $t -lt $SECS ]; do K="$K,6:${t}000000:150000,8:${t}500000:150000"; t=$((t + 2)); done
SHOT=build/gbbench/shot.ppm SDCARD=build/gbbench/sd.img QUIET=1 STOP_US=$((SECS * 1000000)) \
  KEYS="$K" HOTN=${HOTN:-12} $EMU build/flash_e281_lvgl_emu.bin 100000000000 >/dev/null 2>build/gbbench/hot.txt || true
echo "screenshot: build/gbbench/shot.ppm (bottom right: emulated frames, elapsed ms)"
