#!/bin/sh
# Bump the build number (the NNNN of "0.1.0[-tag].NNNN" on the boot splash). The counter is `.build_number` in the repo root
# (not tracked by git); the firmware's build.rs reads it. Called by the Makefile before every real firmware build.
cd "$(dirname "$0")/.."
n=$(cat .build_number 2>/dev/null || echo 0)
n=$((n + 1))
echo "$n" > .build_number
printf 'build number %04d\n' "$n"
