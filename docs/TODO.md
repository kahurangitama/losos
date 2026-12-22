# TODO / open items

Status legend: [ ] open, [~] partly done, [x] done.

## Real hardware (Ergo E281)
- [~] **Idle power**: light sleep (`wfi`, timer and keypad wake) works on the phone and is on at boot
      (docs/PLATFORM_COVERAGE.md). Deep sleep is open.
- [x] **Side keys** (Ergo E281): `EXT_A` = FM, `EXT_B` = Camera (confirmed by the owner). Not wired to anything yet.
- [ ] **No RTC in the System API**: Calendar starts on a hard-coded date. Add a `time()` call backed by the analog-die RTC.
- [ ] **Watchdog**: not touched (stock firmware starts it ~1.9 s into boot). Confirm the phone never resets on its own in long runs.
- [ ] **Backlight**: assumed analog-die white LED driver; works on the E281 (screen visible). Brightness steps/auto-off not implemented.
- [ ] **GC9307 init**: borrowed from fpdoom; the panel works, but check colour/gamma against stock if anything looks off.
- [ ] **Speed headroom**: MMU + D-cache for RAM (needs page tables, cache clean before LCDC DMA); partial-rect LCDC flush;
      code currently runs XIP from flash with I-cache only.
- [ ] **Flash tooling**: `uniflash.py flash` of the whole 4 MiB failed twice with USB I/O errors; use `mkapp plan` + `-s <offset>`
      range writes (see docs/BRINGUP.md). Document a verified procedure.

## OS / platform
- [ ] **System volume**: the OS owns the volume, not each app. Today Music (`audio_volume` with its own table), GB, NES and Radio
      (`radio_volume`) each keep and set their own level.
      - One level and one mute kept by the OS, for every source: PCM (`audio_*`), FM (`radio_*`), Bluetooth headset. Separate levels
        per output (headphones, loudspeaker, Bluetooth) are to be decided.
      - Calls to read and change it, behind a new permission (`perm::TABLE`, e.g. `audio.volume`), so that only apps that declare
        it can control the volume; others only play. Radio and Music ask the OS instead of keeping a level.
      - The drivers map the level to their hardware (PCM: software gain; FM: VBC gains) and keep their hard caps: no app can go
        above them. Quietest level and fade-in at start stay.
      - The OS picks the output before any sound hardware is switched on: Bluetooth headset, else wired headphones, else the
        loudspeaker (only if allowed). An output that is not chosen is never powered, not even during codec start-up: the vendor's
        calibration defaults switch the loudspeaker amplifier on for up to a second (`stock_init`; the radio already avoids it).
        Needs the polarity of the jack detector (`power::jack_raw`) confirmed on the phone.
      - Decide: a common volume overlay drawn by the OS, whether the level survives a restart, how old apps that call
        `audio_volume` behave (relative to the system level).
- [ ] FAT: long file names (read), write support (saves, settings).
- [~] System API: audio API + sim and SC6531E backends done (docs/AUDIO.md). Missing: File write, RTC, power/battery, SMS/telephony (started: docs/GSM.md; the modem is not initialised yet).
- [ ] Apps: pause/exit confirmation, per-app settings, key repeat.
- [ ] Watchdog/timeout for apps that ignore `EV_QUIT`.

## NES emulator app (v1 done, emulator-verified; not yet tried on the phone)
Done: own no-heap core (`apps/nes/core`: 6502 + scanline PPU, mappers 0/1/2/3/4/7/11/66, PAL/NTSC pacing from the header), app `apps/nes`
(ROM list from `/roms/*.NES`, loader with progress, frame skip, FPS readout, key map in `apps/nes/src/lib.rs`).
- [x] Speed pass 1 (emulator-measured): renderer writes RGB565 directly via lookup tables, 6502 registers live in locals, burst `ldm/stm` blit; 4.7M -> ~1.9M ARM instructions per frame. D-cache + MMU enabled in `e281` (feature `no-dcache` turns it off); bringup prints before/after RAM timings.
- Speed work (2026-12-19): PPU round 1 done (see memory gb-emulator; `tools/gb_bench.sh`, `tools/gb_ab.sh`, `tools/gb_profile.py`, core example `golden`); gameplay scenes are CPU-bound and need a structural SM83 rewrite for the next big step.
- [ ] **Measure speed on the phone** (the on-screen fps readout under the picture). If < 50 fps: enable MMU + D-cache (phase 2, see Speed headroom), then profile the CPU loop / bg renderer.
- [x] Audio: APU core (apps/nes/core/src/apu.rs) + `Platform::audio_*` + System API; NES app plays through it. Plays on the phone (docs/AUDIO.md).
- [ ] **Measure APU cost on the phone** (estimated +3-4% frame time at 22.05 kHz).
- [ ] Save RAM persistence (needs FAT write); battery-backed games lose saves on exit.
- [ ] Long file names in the list (FAT LFN read) - ROMs must currently have 8.3 names.
- [ ] Accuracy: sprite-0 hit/NMI timing is line-granular; mid-line scroll tricks, 8-sprite overflow bug, emphasis bits, DMC DMA stalls not modelled.
- [ ] More mappers (MMC2/MMC5/VRC, 9, 10, 19, 23/25, 69...). ROM size cap 640 KB (arena is 1 MiB).
- [ ] Save states, pause menu, scaling/cropping options.

## Game Boy / Game Boy Color emulator app (v1 done, host- and emulator-verified; not yet tried on the phone)
2026-12-20: redesigned on the widget toolkit with save states, favorites/recents, palettes, HUD styles, turbo (see `docs/GAMEBOY.md`).
- [ ] **Re-measure GTA on the phone** (build after 0.1.0.0005: bank cache + SD DMA fix; expect e < 40 ms, bank loads near 0).
- [ ] **Try on the phone:** pause menu, Save State to a real card (74 KB, ~0.5 s), Load State, "Continue", settings file, palettes.
- [ ] Per-game settings, key remapping, real icons for the home tiles (they are letters), battery/RAM in the HUD (needs System API calls).
Done: `apps/gb/core` (CPU, PPU, APU, MBC1/2/3/5, ROM bank cache fed from the SD card), `apps/gb` (ROM list with long names, 1.5x / 1x view, frame skip, FPS readout,
battery saves in `/saves`). Host: Blargg cpu_instrs + instr_timing pass, dmg-acid2 and cgb-acid2 are pixel-correct, unit tests for MBC1 paging beyond the cache, audio pitch, saves.
Emulator (`sc6531efm`, unthrottled `bench` build): ~53 emulated frames/s on cpu_instrs (a flat-out CPU stress ROM; 59.7 is full speed), ~78 on dmg-acid2.
- [ ] **Measure speed on the phone** (fps readout under the picture: `e` = emulation ms per frame, `b` = blit ms). If a busy game is below 55 fps: run the SM83 core on local registers (pc/sp/a/f in locals, like the NES core), render the 1.5x image straight from the PPU.
- [ ] **Check saves on the phone** (the emulator's SD card is read-only, so `write_file` was never exercised): play a game with battery RAM, leave, start again.
- [ ] **Listen to the sound** on the phone (host test only checks pitch of a pulse wave).
- [ ] DMG colour palettes (the CGB boot ROM colours known titles by header hash), pause menu / save states, key remapping, LCD ghosting filter.
- [ ] Mid-instruction timing (Blargg mem_timing), OAM/STAT edge cases, MBC1 multicarts, HuC1/HuC3, MBC7, camera.

## File browser + USB mass storage
Done: `apps/files` (read-only: folders first, sizes, hex viewer; `dir_list` System API call appended to the ABI) and `os/usb-msc`
(controller-independent device logic: descriptors, control requests, Bulk-Only Transport, SCSI READ/WRITE/INQUIRY/CAPACITY/SENSE; host-tested).
Still missing for "PC manages the SD card over USB" - none of this can be verified in the emulator (no USB model, SDHCI model is read-only):
- [ ] **SD block write** in `soc-sc6531e` (CMD24/CMD25 PIO) + `BlockDevice::write_block`. Risk: a bug corrupts the card - test with a spare/backed-up card first.
- [ ] **USB device driver** (`soc-sc6531e`): enable USB block/PHY/LDO and clocks, bus reset/enumeration with the endpoint-0 registers (datasheet 6.1; `~/gigos/doc_sc6531e/SC6531E.txt` line ~23693; fpdoom `usbio.c` shows the FIFO/endpoint sequences used after the ROM bootloader already enumerated), bulk IN/OUT via FIFO (EP3 IN / EP2 OUT as in fpdoom), VBUS detect interrupt (INTC line 37 USBD).
- [ ] USB mode in the OS: when VBUS is present offer "USB storage" (apps closed, card handed to the host, FAT cache invalidated on exit).
- [ ] A `usbtest` bring-up binary first: print USB register/interrupt state on screen when the cable is plugged, to learn what the controller does before writing the full driver.
- [ ] File browser write operations (delete/rename/mkdir) need FAT write support.

## Battery (further improvements)
Done: ADC reading on the E281 (docs in `os/platform/sc6531/src/power.rs`); conversion uses the chip's own factory calibration from efuse block 5 (per chip, read at runtime), with the NV placeholder values as fallback only.
- [x] Confirmed on the phone: raw 2949, efuse points 3252/2784, 3813 mV, 53% (stock showed 50%).
- [ ] **Per-device battery profile**: the voltage-to-percent tables (discharging/charging) and the cell type (4.2 V Li-ion) are the E281 stock's, hardcoded in `power.rs`. Move them into a small config next to the board definition (`board.rs`) so a new phone adds one table. Needed for other chemistries (e.g. 4.35 V cells).
- [ ] **Learn the curve on the device** (after the profile): record the highest voltage at the end of a charge and the voltage at low-battery shutdown, and stretch the curve between them, so aged or unusual cells stay accurate. Only accurate after one full cycle; keep the profile as the starting point.
- [ ] Other SoCs: a different chip needs its own driver behind `Platform::battery` (efuse layout, ADC channel and registers are SC6531E-specific); the shell and UI need no change.
- [ ] Smooth the reading like stock does (it averages 32 conversions and only lets the percentage fall while discharging, rise while charging) so the status bar does not jump.
- [ ] USB-A power bank mode ("Mobile power") of the E281: switch it from our OS, by the same takeover method (stock register trace) as the ADC.

## Apps and launcher (status 2026-12-18)
Done: UI animations (screen slide, selection fade, toast); Calculator, Calendar on the widget toolkit; new Clock (stopwatch with laps, countdown timer) and Books (.txt reader, `/books` on the SD card, ASCII only) apps.
- [ ] Music: redesign on the widget toolkit (`apps/music/src/app.rs`, 687 lines, still draws pixels).
- [ ] Clock: alarm (needs the OS to wake the phone at a time and play a sound: RTC alarm registers + a System API call + the audio buzzing fix, see `docs/HARDWARE_RESEARCH.md`), world time (needs a wall-clock call in the app API), timer sound.
- [ ] Calendar: open on today's date (no wall-clock call in the app API; `START` is a fixed date), events.
- [ ] Books: remember the page (needs SD write), UTF-8/Cyrillic (font has no glyphs), bookmarks, font size.
- [ ] Video player: Motion-JPEG AVI plays without sound (apps/video, docs/JPEG_HW.md). MP4 needs the MPEG4/H.263 decoder block (datasheet 1.2.3.4) or a software decoder, plus audio sync and the audio buzzing fix. Research first.
- [ ] Browser: needs data (GPRS) from the cellular work, or Wi-Fi which this phone lacks; nothing to build before that. A local HTML/Markdown viewer for files on the SD card could come first.
- [ ] Launcher: layout setting, reordering, app info on hold OK, see `docs/UX.md`.
- [ ] Navigation: Home Left/Right screens, notifications, global chords, control panel, app switcher: `docs/UX.md` (proposal).
- [ ] Hardware items (SD write, USB storage, power bank, audio buzzing, FM, Bluetooth, camera, cellular, IrDA): `docs/HARDWARE_RESEARCH.md`.


## Status 2026-12-18 (second part)
- Done: SD writing (FAT32 + CMD24, emulator-verified only), screenshots (`*`+OK on Home), Files delete (`#`), Music on widgets, launcher Move/Info, large-icon layout, Books reads .html.
- Open: FSInfo free count is not updated after writes (fsck warns, harmless); long file names cannot be created (8.3 only); Books does not remember the page yet; FAT16 cards are read-only.
- Open: Video player, real browser, alarm (needs an RTC alarm and working audio), USB mass storage, power bank, FM, Bluetooth, camera, cellular, IrDA (see docs/HARDWARE_RESEARCH.md).
- Open: shortcuts inside apps (system layer in the kernel event loop), real app switcher (apps only start and end).

## App icons
- Done: `.sexy` ships 24/32/48/64/128 RGB565+alpha icons (free shape, transparent background; opaque until 2026-12-19) (ids 0xFFF0..0xFFF4), mkapp `"icons": "<dir>"`, launcher draws them unscaled, Camera removed from the built-in tiles.
- The repo apps' icons are placeholders made from the old 32x32 art (books, calculator and clock share one picture); counter and keys are a letter. Draw real ones.
- A Camera app (side key EXT_B) for phones that have a camera.
- A 128x160 layout: only the layout-to-size table (24/32 for the grids, 64 for the large icon) changes.
