---
source_path: docs/need_improve/BRINGUP.md
source_rev: 08e3275
status: active
canon_ref: docs/guides/CANON.all.md
---

# First flash and bring-up of an E281

## Scope & Layer

- `OS_HW_BRIDGE`, `soc:sc6531e`, board E281: how our firmware takes over from the vendor `ps`, and the staged test image.
- Loader and lab console: `DEBUG.ai.md`. ROM entry: `../refs/BOOTROM.all.md`. Layout: `MEMORY.ai.md`.

## Contracts

- **Changed in the stock dump**: the first word of the reset handler `0x90b34`, a branch to `sc_boot_entry` (`os/platform/sc6531/src/boot.rs`), the branch at `0x90c14` (canon `boot.nor_hook`) and our image from `0x100000`. `bringup` leaves `0x90b34` alone. The stock software is gone until its image is written back.
- `mkapp flash` refuses a dump that is not 4 MiB or whose word at `0x90c14` is not `b 0x564`. It takes the start address from the image itself ("BOOT" at offset `0x24`); 0 (`bringup`, hooks) means that the vendor `ps` sets 208 MHz, PSRAM and pins first.
- **Panel gate**: id `0x009307` (GC9307) or `0x858552` (ST7789). Any other id gets no init sequence.

**`bringup` image**: backlight codes

| Seen | Meaning |
|---|---|
| nothing | hook or flash problem: restore stock |
| 1 blink | our code and the ADI bus work |
| 2 blinks | pin-mux applied |
| series per hex digit, `0` = one long blink | panel id; halts after an unknown id |
| 3 blinks | LCDC up; colour bars three times, 6 s each: A as `ps` left it, B default init, C alternative init |

Then a diagnostics page: panel id, chip id (`6562000x`), SD signature `55aa`, `/apps` count, RAM timing with caches off and on, clock select, live keypad `raw` / `status` / `pwrkey`.

**OS image**: one blink repeated = unsupported panel id. White on dark red = crash screen; the red key restarts in 20 s.

## Entrypoints & Refs

- patch -> `tools/mkapp/src/flash.rs` (`HOOK`, `patch`)
- staged image -> `vendor/ergo/e281/src/bin/bringup.rs`; panel choice -> `vendor/ergo/e281/src/panel.rs`
- OS start -> `vendor/ergo/e281/src/main.rs` (`__main`); key map -> `KEYMAP`
- pin table -> `vendor/ergo/e281/src/pinmap.rs`, generated from your dump, gitignored

## Hard Constraints

- Before the first write: a verified 4 MiB dump of **this** phone, a proven CALL + USB path, a charged battery, no hub.
- Write only full 4 MiB images at offset 0. `mkapp plan` range files are for comparing, not for writing: unaligned range writes corrupted flash. `[UPDATED_FROM_CODE]` replaces the range-write advice of the source; `tools/flash.sh` enforces the size.
- Every write needs the owner's explicit approval. Never repeat a write in an unknown state (canon `flash.write_confirm`).
- The hook must stay after the vendor's clock and PSRAM set-up. The emulator treats PSRAM as always ready and cannot catch a wrong hook.
- `build/` images contain vendor data: never publish or commit.

## Open Hypotheses

- GC9307 gamma and voltages are the stock ones since 2026-12-27, not yet compared on the glass. Check: Settings > Screen picture, set Factory against Softer; see `../refs/LCD.all.md`.
- `KEYMAP` follows the vendor `keymap.bin`; another board revision may differ. Check: press every key on the diagnostics page.
