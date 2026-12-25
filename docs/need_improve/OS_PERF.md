# OS performance: measurements and what was changed

> **Historic numbers:** measured while the UI was LVGL (since replaced by the native UI, `docs/NATIVE_UI.md`); mentions of LVGL below describe that build.

How to measure: `tools/os_bench.sh <tag> [hot]` builds the LVGL image with the `autobench` feature (the shell runs the same
"UI benchmark" as service menu (dial `#*56767*#`) > UI benchmark, three seconds after boot), runs it in the `sc6531efm` emulator and leaves the
result screen in `build/osbench/<tag>.png`. With `hot`, `tools/os_profile.py build/osbench/<tag>.hot build/osbench/<tag>.elf`
prints the CPU share per function. `SELFTEST=1` also checks the assembly routines below against reference loops at start
(use it to verify, not to time).

**Limits of the numbers.** The emulator charges 10 ns per instruction, whatever the instruction (an `ldm` of 8 words counts as
one), and has no caches, no memory wait states and no panel transfer time. The figures show how much *CPU work* was removed;
the gain on the phone is expected in the same direction but is not known until the Tests > UI benchmark is run there
(the single column of ms; before this change the screen had Before / +Panel / Now, and the "Now" column is what the table below shows).

## Result (emulator, UI benchmark, former column "Now", ms)

| | before | after |
|---|---|---|
| Menu: move | 15 | 11 |
| Open menu | 45 | 31 |
| Open contacts | 68 | 65 |
| List: scroll | 13 | 12 |
| Scroll: per frame | 13 | 12 |
| Home redraw | 13 | 10 |
| **CPU instructions in the run, excluding waiting for time or the panel** | 716,996 | 583,657 (-18.6 %) |

Code size: 986,624 -> 986,268 bytes (text). Pictures: the 17 screens rendered by `make ui-preview` are bit-identical before and after.

## Changes

1. `os/platform/sc6531/src/mem.rs`: `memcpy`, `memset`, `memcmp` and the EABI entry points (`__aeabi_memcpy*`, `__aeabi_memset*`,
   `__aeabi_memclr*`) in ARM assembly with `ldm`/`stm` bursts (the portable ones in `compiler_builtins` move one word per
   iteration, and `memcmp` one byte). `__aeabi_*div*` with `clz` (Thumb-1 has none, the portable code normalises in a loop).
   Each symbol needs `.type %function`, otherwise the linker leaves a Thumb `bl` and the call lands in ARM code in Thumb state.
2. LVGL (`os/lvgl/vendor/...`, marked "SC6531E patch"): `lv_memcpy`/`lv_memset` call the routines above; the RGB565 blend inlines
   `lv_color_16_16_mix`, hoists the constant weight in the opacity-only fill and reuses the result for equal background pixels,
   handles four mask bytes at a time, and skips zero mask bytes in the opacity+mask loop. Same arithmetic: identical pixels.

## Tried and dropped

- LVGL at `-O3`: -4.6 % instructions but +28 KB of code. With an 8 KB instruction cache more code is likely a loss on the phone.

## Left (from the profile)

- LVGL style lookups (`get_prop_core` and friends) are about 14 % of the CPU time of the benchmark; fixing that means touching the
  toolkit's design (caching per object), not a local change.
- `hw::millis` / `delay_ms` / `LcdcDisplay::wait_done` busy-wait: about 14 % of the samples are waiting loops, which also cost power.

## What the lines under the benchmark mean

| Line | Source | Meaning |
|---|---|---|
| `CPU 208 MHz, bus 104 MHz` | clock select register `0x8b00004c` (`clk 3`) | bits 1:0 choose the ARM clock source (26 / 104 / 208 / 208 MHz); the AHB bus runs at half of it, or 104 MHz when bit 2 is set. The table is the one the LCD driver already uses. |
| `MMU on, write buffer on` | CP15 control register c1 (`cp15 5107d`) | bit 0 MMU (address translation and per-region cache rules), bit 3 write buffer (stores are queued instead of stalling the CPU) |
| `I-cache 8 KB on, D-cache 8 KB on` | c1 bits 12 and 2, sizes from the cache type register | the instruction and data caches. Off would make everything several times slower |
| `4-way, 32-byte lines` | CP15 cache type (`cache 1d112112`) | 4 lines compete for each cache slot; one miss fetches 32 bytes (8 instructions) from PSRAM |
| `code in RAM` | `ram_exec` | the firmware runs from a RAM copy instead of in place from flash (PSRAM is faster than the serial flash). `copy failed` = the copy did not verify, the firmware still runs from flash |
| `clk 3  cp15 5107d  cache 1d112112` | raw values | for comparing photos and for decoding with the ARM926EJ-S manual |

What to take from them: if the speed of a build looks wrong, first check that the CPU clock is 208 MHz and that both caches
and "code in RAM" are on; if any of them is off, the benchmark numbers are not comparable with the earlier ones.
