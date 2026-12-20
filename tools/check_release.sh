#!/bin/sh
# Usage: check_release.sh ELF BIN — fail if the release firmware contains the USB debug console.
set -eu
elf=$1; bin=$2; bad=0
if arm-none-eabi-nm -C "$elf" | grep -Ei 'usb::debug|sc_ramboot|ed25519_dalek|curve25519_dalek|sha2::|arm_debug_reset|debug_console|EDB1'; then
    echo "release ELF contains debug-console symbols" >&2; bad=1
fi
if grep -aEq 'EDB1|E281RAM1' "$bin"; then echo "release image contains lab protocol magic" >&2; bad=1; fi
[ "$bad" = 0 ] && echo "release clean: no debug console in $bin"
exit "$bad"
