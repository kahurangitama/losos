# RAM layout (E281, LVGL firmware) and where it goes

> **Historic numbers:** measured while the UI was LVGL (since replaced by the native UI, `docs/NATIVE_UI.md`); mentions of LVGL below describe that build.

Measured on `build/target/lvgl/.../e281` (`arm-none-eabi-nm -S`, `size -A`) and in the sc6531efm emulator (RAM dumped with `DUMPFILE=4100000:200000:file`
after scripted and random key walks; "high-water" = highest non-zero word, so it is a lower bound of use). Emulator numbers say nothing about timing.

## PSRAM map (4 MiB at 0x04000000)

| Range | Size | What |
|---|---|---|
| `0x04000000..0x04100000` | 1 MiB | Vendor `ps` scatter-load area. We never touch it. **Whether anything still needs it after the takeover is unproven.** |
| `0x04100000..0x04300000` | 2 MiB | Our RAM: `.data` + `.bss`, then the 1 MiB app arena, then the stack at the top (`_stack_size` is 64 KiB in the LVGL build: `vendor/ergo/e281/build.rs` overrides the 32 KiB of `memory.x`) |
| `0x04300000..0x04400000` | 1 MiB | Copy of the firmware image that runs from RAM (`cpu::set_ram_exec`). The image is 868 KB, so about 180 KB at the end is unused. **`docs/BLUETOOTH.md` says the BT controller owns `0x04374000..0x043b0000`, which overlaps the image copy.** |

## Before and after (`.bss` of the LVGL build)

| Item | Before | After | Notes |
|---|---|---|---|
| LVGL heap `work_mem_int` | 256 KB | 128 KB | Measured peak 27 KB with the shell UI. Apps also draw through LVGL, so not 64 KB. |
| RGB666 scratch (`lcd::SCRATCH`) | none | 46 KB | 2 x 32 rows, see `docs/LCD_LIMITS.md` section 9 |
| Free (RAM top - arena end - stack) | about 2 KB | about 26 KB | |

## Biggest consumers now

| Size | Symbol | Needed? |
|---|---|---|
| 1 MiB | app arena | `gb` needs 1025 KB (code+data+bss+resources, after the menus and save states), `nes` 887 KB, `music` 553 KB, `gallery` 327 KB. It can shrink by about 100 KB at most. |
| 128 KB | LVGL heap | peak 27 KB (shell UI); apps unknown |
| 150 KB each x2 | `FRAMEBUF`, `lvgl::BUF` | yes: direct rendering into two frames |
| 150 KB | `runner::WALLPAPER` | decoded picture wallpaper; **0% used until a picture is chosen** |
| 108 KB | `launcher::ICON_POOL` | sized for 36 list rows of 32x32 icons, 3 bytes a pixel (RGB565 + alpha; 72 KB before 2026-12-19). Free RAM after it: about 34 KB |
| 60 KB | `audio::BUFS` | audio DMA, leave alone (see `audio-buzz-findings`) |
| 3 x 18.9 KB | `CONTACTS`, `IMPORTED`, `BENCH_CONTACTS` | the last two are used by one-off actions (vCard import, benchmark) |
| 16 KB | `cpu::TTB` | MMU table, must be 16 KB aligned |
| 5.4 KB | `bt::SNAP*` | BT experiment buffers |
| 64 KB | stack | measured peak about 49 KB in the shell UI (return addresses and frames in the dump); apps run on the same stack |

## Options not taken (need a decision or hardware proof)

1. **Vendor area, +1 MiB.** If nothing calls into the vendor image after takeover, `ORIGIN(RAM)` could move down to `0x04000000`. Test on the phone by
   placing a canary buffer there. Wrong guess = crash at boot.
2. **ICON_POOL 108 KB -> about 36 KB** by sizing it for the visible rows only; needs the recycling code checked.
3. **WALLPAPER 150 KB**: decode only when a picture is set, or keep it in the app arena while the shell is idle. Changes what survives an app launch.
4. **BENCH_CONTACTS / IMPORTED**: share one buffer (19 KB); the benchmark's "is it empty" check would need a clear.
5. **Image copy tail**: `.text` includes rodata (fonts, about 400 KB?). If BT is ever started, the image copy must end before `0x04374000`; keeping fonts in flash would be needed.
6. A real measurement on the phone: show `lv_mem_monitor().max_used` and a painted-stack high-water mark on the Hardware page.

2026-12-19: `periph::BOUNCE` (4 KiB, SD DMA into unaligned buffers) was added to `.bss`; free RAM is about 4 KB lower than the table says.
