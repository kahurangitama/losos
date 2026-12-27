#!/bin/sh
# Usage: check_release.sh ELF BIN: fail if the release firmware contains anything that only developers need: the USB console, the loader
# for signed images, the service menu with its tests, benchmarks, probes, records for debugging.
set -eu
elf=$1; bin=$2; bad=0
symbols='usb::debug|sc_ramboot|arm_debug_reset|debug_console|EDB1'
symbols="$symbols|sc_shell::(testrun|tests|online|cpuinfo|sweep)::|::(benchmark|display_test|color_test|audio_session)\\b"
symbols="$symbols|::(dsp_probe|sim_probe|camera_probe|camera_probe_stage|probe_flash|flash_speed|bt_probe)\\b|speed::(measure|registers)|voice::measure|audio::bench::|service::swings"
symbols="$symbols|camera::(SNAP|DUMP|SENSOR_DUMP)\\b|MSC_LOG|self_test|adcfind|adi_hook|collect_regs"
if arm-none-eabi-nm -C "$elf" | grep -E "$symbols"; then
    echo "release ELF contains developer code" >&2; bad=1
fi
# texts of the console, the service menu and the tests
texts='EDB1|E281RAM1|56767|benchmark|Idle hold|Flash speed|Colour gradients|Channel request|Modem DSP|E281: test message|Watchdog reset'
if grep -aEoq "$texts" "$bin"; then
    grep -aEo "$texts" "$bin" | sort -u >&2
    echo "release image contains texts of developer tools" >&2; bad=1
fi
[ "$bad" = 0 ] && echo "release clean: no developer code in $bin"
exit "$bad"
