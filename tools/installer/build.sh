#!/bin/sh
# Puts the installer together in build/installer: the page, the reader for the phone and the analyser as WebAssembly.
set -eu
cd "$(dirname "$0")/../.."
r=tools/installer/reader; out=${OUT:-build/installer}; images=${IMAGES:-build}
mkdir -p "$out"
t=thumbv5te-none-eabi
cargo build -q --release -p phone-check --target $t -Z build-std=core -Z build-std-features=compiler-builtins-mem
# one object with all of the platform in it: where both have a name, the small one of `usb` counts; what is not called is left out
arm-none-eabi-objcopy --weaken-symbol=_start --weaken-symbol=memcpy --weaken-symbol=memset --weaken-symbol=memmove --weaken-symbol=memcmp \
    "${CARGO_TARGET_DIR:-build/target}/$t/release/libphone_check.a" "$out/check.a"
arm-none-eabi-gcc -Os -march=armv5te -mthumb -ffreestanding -fno-delete-null-pointer-checks -fno-strict-aliasing -funsigned-char \
    -ffunction-sections -fdata-sections -nostdlib -Wall -DCHIP=1 -I"$r/usb" -Wl,--gc-sections -T"$r/reader.ld" \
    "$r/usb/start.s" "$r/usb/usbio.c" "$r/usb/common.c" "$r/reader.c" \
    "$out/check.a" -Wl,-z,noexecstack -lgcc -o "$out/reader.elf"
arm-none-eabi-objcopy -O binary -j .text "$out/reader.elf" "$out/reader.bin"
# the writer, a program of its own: the reader above stays without any code for that
cargo build -q --release -p phone-write --target $t -Z build-std=core -Z build-std-features=compiler-builtins-mem
arm-none-eabi-gcc -nostdlib -march=armv5te -mthumb -Wl,--gc-sections -Wl,-z,noexecstack -Ttools/installer/write/write.ld \
    -Wl,-u,phone_write "${CARGO_TARGET_DIR:-build/target}/$t/release/libphone_write.a" -lgcc -o "$out/writer.elf"
arm-none-eabi-size "$out/writer.elf" | tail -1
arm-none-eabi-objcopy -O binary "$out/writer.elf" "$out/writer.bin"; mv "$out/writer.elf" "$out/../writer.elf"
[ "$(wc -c < "$out/writer.bin")" -eq 16384 ] || { echo "the writer has another size" >&2; exit 1; }
CARGO_PROFILE_RELEASE_STRIP=symbols cargo build -q --release -p phone-profile --lib --target wasm32-unknown-unknown
cp "${CARGO_TARGET_DIR:-build/target}/wasm32-unknown-unknown/release/phone_profile.wasm" "$out/profile.wasm"
cp tools/installer/web/* "$out/"
# our system, one image for each size of the main screen: what `make fw fw-compact` left. Those hold parts of the vendor's (see
# docs/dist/INSTALLER.ai.md), so they stay here; public.sh makes others for the website
rm -f "$out"/losos*.bin
for s in 240x320 128x160 120x160 160x128; do
    image="$images/e281-$s.bin"
    [ "$s" != 240x320 ] || [ -f "$image" ] || image="$images/e281.bin"
    if [ -f "$image" ]; then cp "$image" "$out/losos-$s.bin"; fi
done
# the promise of the page
if arm-none-eabi-nm -C "$out/reader.elf" | grep -iE '::nor::|erase|program'; then echo "the reader has code for the flash" >&2; exit 1; fi
arm-none-eabi-size "$out/reader.elf" | tail -1
cp "$out/reader.elf" "$out/../reader.elf"; rm -f "$out/reader.elf" "$out/check.a"
ls -l "$out" | awk 'NR > 1 {print $5, $9}'
