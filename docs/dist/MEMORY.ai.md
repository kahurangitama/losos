---
source_path: docs/need_improve/RAM.md, docs/need_improve/FIRMWARE_SIZE.md, docs/need_improve/OS_PERF.md
source_rev: 08e3275
status: active
canon_ref: docs/guides/CANON.all.md
---

# Memory: PSRAM map, firmware image, caches

## Scope & Layer

- `OS_HW_BRIDGE`, `soc:sc6531e`, board E281: linker layout, execution from RAM, caches. UI cost: `NATIVE_UI.ai.md`.
- `[UPDATED_FROM_CODE]`: the sources measured the LVGL build. Sizes are from a release build of `057f4f9` (store on) with stand-in Bluetooth and DSP files of the real length, so that their code is linked. Real extracts may differ by a few bytes.

## Contracts

**PSRAM**, 4 MiB

| Range | Use |
|---|---|
| `0x04000000..0x04100000` | Vendor scatter-load area, never touched |
| `0x04100000..0x04300000` | `.bss`, `.data`, app arena 1 MiB, stack 64 KiB at the top |
| `0x04300000..0x04400000` | The running copy of the firmware's first megabyte |

**Image**: file offset 0 = NOR `0x100000`; runs at the same virtual addresses, mapped to PSRAM.

| Region | NOR address | Size | Used | Content |
|---|---|---|---|---|
| `CODE` | `0x100000` | 475,136 | 467,236 | Filled first |
| `WINDOW` | `0x174000` | 245,760 | 206,536 | Bluetooth controller only |
| `ROM` | `0x1b0000` | 258,048 | 248,144 | What did not fit `CODE`, load image of `.data`. **9,904 bytes free: the limit for new fast code** |
| `BEHIND` | RAM `0x043ef000` | 69,632 | 65,612 | Bluetooth file buffer |
| `COLD` | `0x200000` | 1 MiB | 518,796 | Runs in place from NOR: screens of the shell, tests, HTTPS, store, app list, bundled apps, 48 px built-in icons |

- Whole file: 1,451,996 bytes. The tools accept `0x100000..0x300000`.
- RAM: `.bss` 976,016, `.data` 6,812, arena 1,048,576. **192 bytes spare** above the 64 KiB stack.
- Without `build/bt` and `build/dsp/patch.bin` the linker drops Bluetooth and most modem code (canon `build.local_blobs`). Such a build shows 232,864 bytes free in `ROM` and 60,352 in RAM: do not plan with those numbers.

**Largest static buffers**, bytes

| Size | Symbol | Note |
|---|---|---|
| 153,600 | `FRAMEBUF` | the only full frame of the UI |
| 153,664 | `camera::FRAME` | shared with HTTPS (canon `https.memory`) |
| 153,600 | `runner::WALLPAPER` | picture or computed frame |
| 82,944 | `launcher::ICON_POOL` | 12 icons of 48 px, 3 bytes a pixel |
| 61,440 | `audio::BUFS` | DMA |
| 46,080 | `lcd::SCRATCH` | RGB666 rows |
| 32,768 | `task::STACK` | background job |
| 30,932 / 29,560 / 7,680 | `nui` tree / glyph cache / band | |
| 24,588 | `MESSAGES` | |
| 19,200 | `bt::pairing::SESSION` | |
| 2 x 18,948 | `CONTACTS`, `IMPORTED` | the second only during import |
| 16,384 | `cpu::TTB` | 16 KiB aligned, placed first |

**Caches** (ARM926EJ-S, 8 KiB I + 8 KiB D, 4-way, 32-byte lines): flash megabytes 0-3 write-through, PSRAM write-back, everything else uncached. `NOR_ALIAS` `0x00600000` shows the first firmware megabyte of NOR uncached while the copy is mapped.

## Entrypoints & Refs

- regions, `.cold` list -> `vendor/ergo/e281/memory.x`; trial image -> `trial.x`; division of the megabyte -> `layout.x`; `.bss`, arena, stack assert -> `os/platform/sc6531/link.x`
- copy and remap -> `os/platform/sc6531/src/cpu.rs` (`enable_caches`, `set_ram_exec`), called by `vendor/ergo/e281/src/main.rs` (`ram_exec`)
- `memcpy`, `memset`, `memcmp`, division in ARM assembly -> `os/platform/sc6531/src/mem.rs`; check with feature `selftest`
- CPU line of the UI benchmark -> `os/shell/src/cpuinfo.rs`

## Hard Constraints

- Nothing in `.cold` may run while NOR is being written: the flash is not memory-mapped then.
- Nothing of the firmware may live in `WINDOW` once Bluetooth runs.
- A copy that does not read back equal leaves the firmware in flash ("copy failed"); benchmark numbers are then not comparable.
- Every assembly symbol called from Thumb needs `.type %function`, or the call lands in ARM code in Thumb state.
- DMA: clean before the device reads; clean and invalidate before and after it writes, 32-byte aligned.
- RAM trial images must fit 1 MiB as a whole, have no `COLD` and an 896 KiB arena.

## Open Hypotheses

- `soc:sc6531e` The vendor megabyte may be free after takeover (+1 MiB). Check: a canary buffer there through a day of use.
- Stack peak is not measured for the current UI (about 49 KiB with LVGL). Check: paint the stack, read the high-water mark.
- `IMPORTED` could share a buffer; `WALLPAPER` could live in the idle arena. Saves 19 KB and 150 KB. Check: import, and wallpaper after an app exits.
