#!/bin/sh
# OS speed in the sc6531efm emulator: builds the image with the `autobench` feature (the shell runs its own UI benchmark a few
# seconds after boot), runs it and leaves the result screen in build/osbench/<tag>.png. The timings are the emulator's clock, which
# counts CPU work only: they show what the CPU spends, not what the real display transfer or SD card adds. Compare two builds only.
# SELFTEST=1 also checks the assembly memory routines at start (adds work: do not use for timing).
# Usage: tools/os_bench.sh <tag> [hot]   ("hot": also keep the PC histogram for tools/gb_profile.py)
set -e
cd "$(dirname "$0")/.."
TAG=${1:?usage: os_bench.sh <tag> [hot]}
CARGO=${CARGO:-cargo}
TARGET=thumbv5te-none-eabi
EMU=${EMU:-$HOME/sc6531efm/target/release/sc6531efm}
TD=build/target/osbench${FEATURES:+-$FEATURES}   # FEATURES=vector-font: extra cargo features
HOT=12; [ -n "$2" ] && HOT=100000
mkdir -p build/osbench
OS_TAG=emu $CARGO build -q -p dev-e281 --bin e281 --features emu-end,autobench${SELFTEST:+,selftest}${FEATURES:+,$FEATURES} --release --target $TARGET -Z build-std=core -Z build-std-features=compiler-builtins-mem --target-dir $TD
arm-none-eabi-objcopy -O binary $TD/$TARGET/release/e281 build/osbench/$TAG.fw
cp $TD/$TARGET/release/e281 build/osbench/$TAG.elf
$CARGO run -q -p mkapp -- flash --orig ${STOCK_FLASH:-$HOME/gigos/flash.bin} --fw build/osbench/$TAG.fw --at 0x100000 -o build/osbench/$TAG.bin
SHOT=build/osbench/$TAG.ppm QUIET=1 STOP_US=${STOP_US:-60000000} HOTN=$HOT $EMU build/osbench/$TAG.bin 100000000000 >/dev/null 2>build/osbench/$TAG.hot || true
sips -s format png build/osbench/$TAG.ppm --out build/osbench/$TAG.png >/dev/null
echo "result: build/osbench/$TAG.png"
