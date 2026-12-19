# Bring-up on a real Ergo E281

**Nothing in this repository has been run on a phone.** The drivers follow register sequences from the
fpdoom project (Unlicense; hardware-proven on SC6531E) and the vendor image, and they run correctly in the
`sc6531efm` emulator, which only proves they are self-consistent. Treat the first flash as an experiment.

## What gets written

`make flash` / `make flash-bringup` take **your own stock dump** and change two places:

1. `0x90c14` (inside the vendor `ps`, sector `0x90000`): the final `b 0x564` (the C runtime / RTOS start) becomes
   `b <our entry>`. The vendor `ps` has by then done its whole hardware init (`blx 0xed0`: 208 MHz clock and the
   PSRAM controller; plus the stages after it), so our code runs with working PSRAM and the I-cache on.
   **Lesson from the first flash:** the earlier hook replaced `blx 0xed0` itself, i.e. it skipped the clock and
   PSRAM init, so our firmware ran with unconfigured PSRAM and the phone looked dead. The emulator could not show
   this because it treats PSRAM as always ready.
2. `0x100000..`: our firmware, over the vendor user code (DRPS container). The phone loses its stock software
   until you write the stock contents back.

`make plan` (or `plan-bringup`) lists the exact 4 KB-aligned ranges and writes `new_*.bin` / `orig_*.bin` files
(`build/plan/`). It flashes nothing. Note this differs from the earlier flow in `~/gigos/Docs/12-flashing-guide.md`, which only
rewrote `0xb0000..0x3a4000` and left `ps` alone: this one also rewrites the `0x90000` sector of `ps`.

## Before flashing

- A full, verified dump (`~/gigos/flash_kit/backup_phone.bin`) and a working boot-key + USB path (the ROM loader
  lives in the chip, so a bad flash is recoverable as long as FDL1/FDL2 still load).
- Battery charged or USB powered; no hubs; do not interrupt a write.
- `make pinmap` (done automatically by `make fw`) extracts the pin-mux table from your dump into
  `vendor/ergo/e281/src/pinmap.rs`. It is gitignored: vendor data is not committed.
- The generated images (`build/`) are built from your dump; do not publish them.

## Stages (use `bringup` first)

`make flash-bringup` builds `build/flash_bringup.bin`. Backlight blinks are the only output until the panel works:

| Observation | Meaning |
|---|---|
| nothing, phone looks dead | hook or flash problem: restore stock via boot key + USB |
| 1 blink | our code runs (hook works, ADI bus works) |
| 2 blinks | pin-mux applied |
| a series of blinks per hex digit (`0` = one long blink) | panel id; expect `009307` (long, long, 9, 3, long, 7). `858552` (ST7789) is also accepted |
| other id | firmware halts on purpose, **no init is sent to an unknown controller**. Report the id. |
| 3 blinks, then screen | LCDC DMA is up; colour bars appear three times, 6 s each: **A** panel as the vendor `ps` left it (no init), **B** our default GC9307 init, **C** alternative GC9307 init |

Tell me which of A/B/C looks right (bars red, green, blue, white; no noise or wrong colours). Then a diagnostics page shows panel and chip ids (`65620001` or
`65620000` expected), SD read result (`55aa` boot signature), `/apps` count, and live keypad `raw/status` plus the
power-key bit. Press every key and compare `status` with `KEYMAP` in `vendor/ergo/e281/src/main.rs`
(`status` byte: low nibble = column, high nibble = row, matrix index = column*5 + row).

Only when all of that is right: `make flash` (the OS) with `build/sd.img` contents on a FAT32 card (`/apps/*.sexy`).

## Unverified assumptions

- **Panel** is a GalaxyCore GC9307 (id `0x009307`, per you). The stock firmware never sends an init sequence on its
  own path (checked by running it in the emulator: it reads the id and sets MADCTL `0x48` plus the window), so the
  init comes from fpdoom (hardware-proven on other GC9307 phones, but module gamma/voltage may differ from the E281's).
  Default is fpdoom's `chip1` variant, with `alt` available; `bringup` shows both and the no-init case.
  MADCTL `0x48` and the bus timings (30/150/150/40/50/50 ns) also come from fpdoom/the stock write.
- **Backlight** is assumed to be the analog-die white LED driver (`ANA_WHTLED_CTRL`). If the E281 wires it to a
  GPIO instead, the screen may show an image but stay dark.
- **Panel reset**: only pulsed when the backlight is off at entry. After the vendor `ps` the panel is normally
  already initialised and lit, and we re-initialise without a hard reset.
- **Keypad (confirmed on the phone)**: the real status byte carries flag bits (bit 7, bit 3) that must be masked:
  column = `s & 7`, row = `(s >> 4) & 7`, matrix idx = column*5 + row, as in the vendor `keymap.bin`. Idx 30/31 are the
  two side keys (`EXT_A`/`EXT_B`; which is camera and which is FM is unconfirmed).
- **Power key = END** (analog-die EIC bit 1, 1 = pressed; edge detected after reading the state at start-up, since
  the key is held during boot). The emulator build (`make emu*`, feature `emu-end`) also aliases idx 30 to END, because the emulator cannot toggle the power key.
- **Chip id** is computed but only displayed; the pin-mux LDO tweak assumes SC6531EFM (`0x6562000x`).
- **SD**: 1-bit bus, 24 MHz, PIO reads, no high-speed. 350 ms power-up wait, ACMD41 patience up to 5 s. If the SD
  read fails but the card is fine, check `SD_STATE` bit 11 vs the standard buffer-ready flag first.
- **Watchdog**: not touched. fpdoom runs without feeding or disabling it after the same hand-over, so it is
  presumably off; if the phone resets every few seconds, that is the first suspect.
- **Speed**: code executes from flash with caches off, rendering is software. Expect it to be sluggish.
- **Memory**: firmware uses RAM at `0x04100000..0x04400000` (PSRAM above the vendor's own image); the vendor
  scatter-load area below is left alone.
- **Idle** is a busy-wait (battery drain).

## If it does not work

Restore stock: boot key + USB, write the `orig_*.bin` ranges from `make plan` (or the full backup) with your
flashing setup, read back and compare. Tell me the blink count / on-screen values from `bringup`.

## Audio lab (experimental)

`make flash-audiolab` builds `build/flash_audiolab.bin` (stock dump + `audiolab`). It shows live
registers of Aud_dig / Aud_ana / Aud_if / VBC / global and lets you toggle single bits (OK) inside the
audio windows only; `*` starts a quiet 500 Hz VBC tone, `#` stops it, CALL sets `arm_vb_acc`.
Not run on hardware yet. Report the register values before/after each toggle and anything you hear.

`audiolab` key `0`: stock audio power-on, then DMA-fed playback of five notes, as a hardware ring buffer or re-armed blocks (RIGHT switches, LEFT = loudness). Ends on a screen with
register values and VBC sample counters; photograph it, OK returns. If it hangs, the last yellow step name is what hung.

`audiolab` key `6`: register dump of our own state (same layout as the `audiohook` snapshot; UP/DOWN scroll,
other key exits). See `docs/AUDIO.md` for the experimental capture hook (`make flash-audiohook`).
