#!/bin/sh
# Write a full 4 MiB flash image to the phone (offset 0) with uniflash. Usage: tools/flash.sh IMAGE
# Refuses anything that is not exactly 4 MiB: partial or unaligned writes corrupt the flash.
set -eu
IMG="${1:?usage: tools/flash.sh IMAGE}"
UF="${UNIFLASH_DIR:-$HOME/Downloads/uniflash-master}"
[ -f "$IMG" ] || { echo "no such image: $IMG" >&2; exit 1; }
SIZE=$(wc -c < "$IMG" | tr -d ' ')
[ "$SIZE" = 4194304 ] || { echo "refusing: $IMG is $SIZE bytes, need exactly 4194304 (full image)" >&2; exit 1; }
[ -x "$UF/venv/bin/python" ] || { echo "uniflash not found in $UF (set UNIFLASH_DIR)" >&2; exit 1; }
echo "Image : $IMG"; shasum -a 256 "$IMG"
echo "Tool  : $UF"
echo "Phone must be off, boot key held, USB plugged in. Writing in 5 s (Ctrl-C cancels)..."
sleep 5
ABS="$(cd "$(dirname "$IMG")" && pwd)/$(basename "$IMG")"
cd "$UF" && exec venv/bin/python uniflash.py flash "$ABS"
