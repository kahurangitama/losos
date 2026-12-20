#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
src=${FDL_SRC:-"$HOME/spreadtrum_flash-main/custom_fdl"}
out=build/bootrom
case "${1:-read}" in
    read|pads) target=${1:-read} ;;
    *) echo "usage: sh tools/bootrom/build.sh [read|pads]" >&2; exit 2 ;;
esac
mkdir -p "$out"
arm-none-eabi-gcc -Os -march=armv5te -mthumb -ffreestanding -fno-delete-null-pointer-checks \
    -fno-strict-aliasing -ffunction-sections -fdata-sections -nostdlib -DCHIP=1 \
    -I"$src" -Wl,--gc-sections -T"$src/sc6531e_fdl1.ld" "$src/start.s" \
    "$src/usbio.c" "$src/common.c" "tools/bootrom/$target.c" -o "$out/$target.elf"
arm-none-eabi-objcopy -O binary "$out/$target.elf" "$out/$target.bin"
arm-none-eabi-size "$out/$target.elf"
shasum -a 256 "$out/$target.bin"
