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

**PSRAM**, 4 MiB, packed: everything that stays lies side by side, the rest is one arena sized by the linker. `python3 tools/ramgaps.py <elf>` prints the real figures and fails above 1 KiB of gaps; `make fw` runs it.

| Range | Use |
|---|---|
| `0x04000000..0x04020000` | Main stack, 128 KiB. Below it the MMU maps nothing: an overflow is a data abort at `0x03ff....` |
| `0x04020000..` | `.bss` (1,034,956), `.data` (6,832), `.low`: hot code that did not fit `.high` (about 314 KB) |
| `..0x04374000` | App arena, about 2,130,000 bytes |
| `0x04374000..0x043b0000` | Bluetooth controller; address fixed by its image |
| `0x043b0000..0x04400000` | `.high`: hot code and constants |

**Image**: file offset 0 = NOR `0x100000`, 1.44 MB, ends below `0x300000`.

| Section | Runs at | Content |
|---|---|---|
| `.boot` | in place, `0x100000` | `_start`, `sc_enter_mapped`, `sc_launch`, `boot.rs` |
| `.cold` (`cold.x`) | in place | shell screens, tests, HTTPS, store, bundled apps, DSP patch, Bluetooth blob A |
| `.bt_image` | copied to the window at Bluetooth start | blob B |
| `.high`, `.low` | copied at boot; VA = PA - `0x03f00000` / PA - `0x03b00000` | hot code |

- Tried from RAM, the same image has its NOR part at the end of the arena, which is then about 1.4 MiB (`RAM_BOOT.ai.md`). Only the bring-up binary (`memory.x` + `layout.x`) keeps the older layout.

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

**Caches** (ARM926EJ-S, 8 KiB I + 8 KiB D, 4-way, 32-byte lines): flash megabytes 0-3 write-through, PSRAM and its views at `0x00400000..0x00800000` write-back, everything else uncached. The cache is indexed by virtual address: read hot code only where it is linked.

**Flash reads**, `nor/speed.rs`: at start the driver takes the first mode that the chip reports and that reads the same data as the ROM's.

| Mode | E281, measured on the phone |
|---|---|
| QPI, fast clock | 24.4 MiB/s; not while the watchdog runs |
| Quad (`0xEB`, command on one line), fast clock | 23.3 MiB/s |
| QPI / Quad, slow clock | 7.2 / 6.7 MiB/s |
| One line (`0x03`), what the ROM leaves | 2.0 MiB/s |

DTR: not in chips with id `ef4016`. Page "Flash speed" of the tests and `tools/e281 run flash` measure all modes.

## Entrypoints & Refs

- layout -> `vendor/ergo/e281/map.x`, `.cold` list -> `cold.x`; bring-up -> `memory.x`, `layout.x`, `os/platform/sc6531/link.x`
- copy, MMU table -> `os/platform/sc6531/src/cpu.rs` (`sc_enter_mapped`); hooks -> `enable_caches`, `set_ram_exec`
- `memcpy`, `memset`, `memcmp`, division in ARM assembly -> `os/platform/sc6531/src/mem.rs`; check with feature `selftest`
- CPU line of the UI benchmark -> `os/shell/src/cpuinfo.rs`

## Hard Constraints

- Nothing in `.cold` may run while NOR is being written: the flash is not memory-mapped then.
- `.boot` may call and read nothing outside itself (`ramgaps.py` checks): the rest is not copied yet.
- A copy that does not read back equal is made again, without end: a dark screen then means bad PSRAM.
- Every assembly symbol called from Thumb needs `.type %function`, or the call lands in ARM code in Thumb state.
- DMA: clean before the device reads; clean and invalidate before and after it writes, 32-byte aligned.
- The image and the RAM below the arena must fit under the Bluetooth window together, or it cannot be tried from RAM (`map.x` asserts).

## Open Hypotheses

- `soc:sc6531e` The first PSRAM megabyte is used now; that neither DSP nor DMA of the vendor's set-up writes there is proven only in the emulator. Check: a day of use on the phone.
- Stack: 64,224 bytes at most in the emulator (new message), about 84,000 by the call graph (`pairing::begin`). Not measured on the phone.
- `IMPORTED` could share a buffer; `WALLPAPER` could live in the idle arena. Saves 19 KB and 150 KB. Check: import, and wallpaper after an app exits.
