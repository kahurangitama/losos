# TODO / open items

Status legend: [ ] open, [~] partly done, [x] done.

## Real hardware (Ergo E281)
- [ ] **Idle power**: `Platform::idle` is a busy-wait on the 1 ms counter. Wire INTC + timer IRQ (or at least `wfi` with a
      wake-up source) so the CPU sleeps between key polls.
- [ ] **Side keys**: matrix idx 30/31 report as `EXT_A`/`EXT_B`; confirm which is camera and which is FM (use the Keys app).
- [ ] **No RTC in the System API**: Calendar starts on a hard-coded date. Add a `time()` call backed by the analog-die RTC.
- [ ] **Watchdog**: not touched (stock firmware starts it ~1.9 s into boot). Confirm the phone never resets on its own in long runs.
- [ ] **Backlight**: assumed analog-die white LED driver; works on the E281 (screen visible). Brightness steps/auto-off not implemented.
- [ ] **GC9307 init**: borrowed from fpdoom; the panel works, but check colour/gamma against stock if anything looks off.
- [ ] **Speed headroom**: MMU + D-cache for RAM (needs page tables, cache clean before LCDC DMA); partial-rect LCDC flush;
      code currently runs XIP from flash with I-cache only.
- [ ] **Flash tooling**: `uniflash.py flash` of the whole 4 MiB failed twice with USB I/O errors; use `mkapp plan` + `-s <offset>`
      range writes (see docs/BRINGUP.md). Document a verified procedure.

## OS / platform
- [ ] FAT: long file names (read), write support (saves, settings).
- [ ] System API: audio, file write, RTC, power/battery, SMS/telephony (modem is not initialised at all).
- [ ] Apps: pause/exit confirmation, per-app settings, key repeat.
- [ ] Watchdog/timeout for apps that ignore `EV_QUIT`.

## NES emulator app (v1 done, emulator-verified; not yet tried on the phone)
Done: own no-heap core (`crates/nes`: 6502 + scanline PPU, mappers 0/1/2/3/4/7/11/66, PAL/NTSC pacing from the header), app `apps/nes`
(ROM list from `/roms/*.NES`, loader with progress, frame skip, FPS readout, key map in `apps/nes/src/lib.rs`).
- [ ] **Measure speed on the phone** (the on-screen fps readout under the picture). If < 50 fps: enable MMU + D-cache (phase 2, see Speed headroom), then profile the CPU loop / bg renderer.
- [ ] Audio: no APU at all; needs an audio HAL (SC6531E DAC/I2S path unexplored) + APU core.
- [ ] Save RAM persistence (needs FAT write); battery-backed games lose saves on exit.
- [ ] Long file names in the list (FAT LFN read) - ROMs must currently have 8.3 names.
- [ ] Accuracy: sprite-0 hit/NMI timing is line-granular; mid-line scroll tricks, 8-sprite overflow bug, emphasis bits, DMC DMA stalls not modelled.
- [ ] More mappers (MMC2/MMC5/VRC, 9, 10, 19, 23/25, 69...). ROM size cap 640 KB (arena is 1 MiB).
- [ ] Save states, pause menu, scaling/cropping options.
