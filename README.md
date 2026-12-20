# SC6531E feature-phone OS (Rust)

Small, `no_std`, no-heap, device-specific firmware for Spreadtrum SC6531E (ARM926EJ-S) phones.
The OS ships no user applications: apps are separate `.sexy` files on a FAT32 SD card (`/apps`).

## E281 hardware development

The signed RAM boot cycle has been tested on an Ergo E281. Read
[bring-up](docs/BRINGUP.md) and [USB setup](docs/DEBUG.md) before flashing.
With the lab resident installed and the matching private key on your Mac,
leave USB attached, release CALL and run `tools/e281 ram-cycle regs:usb shot`.
This runs a temporary OS from PSRAM. Reboot to return to the resident OS.

See [RAM Bootloader v1](docs/RAM_BOOT.md) for installation, signing,
automated tests and recovery. [BootROM findings](docs/BOOTROM.md) and
[update design](docs/OS_UPDATE.md) cover the hardware and design decisions.

## Run it

Needs: nightly Rust + `rust-src`, `arm-none-eabi-binutils`, the emulator built
(`~/sc6531efm`, `cargo build --release`), and **your own Ergo E281 flash dump** (`STOCK_FLASH`,
default `~/gigos/flash.bin`; not distributed).

```sh
make emu          # window: boot, menu from the SD image, launch apps with the keyboard
make emu-test     # headless: boots and checks the LCD through menu -> app -> End -> relocated app
make test         # host tests (ABI, FAT reader vs image builder, kernel+appmgr+UI+app in the simulator)
make sim          # host-only simulator, PNG frames in build/sim
make emu-bringup  # staged bring-up firmware in the emulator -> build/bringup.png
make plan         # which flash sectors change vs your stock dump (flashes nothing)
```

What `make emu` builds: `build/e281.bin` (the OS, ~16 KB of code), `build/apps/*.sexy`, `build/sd.img`
(FAT32 with `/apps`), and `build/flash_e281.bin` = your stock dump with our firmware at flash
0x100000 and the vendor's final `b 0x564` at 0x90c14 (C runtime/RTOS start) redirected to it. The
vendor `ps` still does its hardware init first (clock, PSRAM controller, ADI); then our OS takes over. **This overwrites the
vendor user code in the image** (the original is untouched on disk). Do not flash it to a
phone without a verified backup/recovery path.

Keys in the emulator window (matrix indices verified against the vendor firmware): arrows =
navigate, Enter = OK, Z/X = soft keys, digits. End = emulator key `V` (matrix idx 30, an emulator-only alias:
on the phone End is the power key, read through the analog-die EIC).

## Layout

```
apps/        .sexy apps (each: lib = logic + device-only bin); apps/nes/core, apps/gb/core = the emulator cores
os/          the OS, generic over the HAL traits
  abi sdk    app<->OS contract and the app-side wrapper
  hal        traits only: Display, Keypad, Storage, BlockDevice, LcdBus, Platform
  kernel appmgr ui shell gfx lvgl image fat usb-msc
  platform/sc6531   SC6531E SoC: boot, CP15, ADI/pin-mux/power, LCD, keypad, SDIO, audio, sleep, watchdog
  drivers/lcd/      gc9307, st7789: panel id, timings, init sequences over LcdBus
vendor/      one firmware per phone: <maker>/<model> (Cargo.toml deps = drivers linked, memory.x, main.rs = wiring + keymap)
  ergo/e281        Ergo E281 (bins: e281, bringup, audiolab); src/pinmap.rs is generated from your dump
  ergo/e281-hook   vendor-firmware audio hook experiment
tools/       mkapp (elf->.sexy, FAT32 image, flash patcher, pinmap, plan), sim (host simulator), python helpers
docs/        notes and research
build/       everything generated (git-ignored): target/ (cargo), images, apps, sdcard, emulator shots
```

Memory model: no allocator. One fixed app arena (size in the device's `memory.x`), one foreground
app, one RGB565 framebuffer (150 KB, in RAM) presented by the LCDC on `Display::flush()`. Apps are `-pie` ELF → flat image + `R_ARM_RELATIVE` table, relocated into the
arena at load, then the CP15 I/D caches are synced.

## Known limits / not done

- **Real hardware untested**; see `docs/BRINGUP.md` for the staged procedure and the list of unverified
  assumptions (panel id, backlight wiring, power-key polarity, ...). Idle is a busy-wait on the 1 ms
  counter (no IRQs wired), so it burns power. Code runs from flash (XIP) with caches off: slow but simple.
- If the SD card is missing/not FAT32 the E281 firmware shows an error and retries every 2 s.
- FAT: 8.3 names only, read-only, FAT32 only, 512-byte sectors, first partition.
- No MMU/preemption: an app that ignores `EV_QUIT` hangs the phone (needs a watchdog).
- `SysApi` is minimal (log, screen, rect, text, events, millis, file read/dir listing, blit, mono PCM audio). No telephony, SMS,
  camera, power management, file write; those are future append-only API + HAL/driver work. The audio API
  (`docs/AUDIO.md`) works in the simulator and on the E281 speaker.
- The Calendar has no RTC (starts on a fixed date).

## Writing apps

The System API for app authors (events, drawing, widgets, files, audio, limits): `docs/APP_API.md`. Package format: `docs/SEXY.md`.

## NES app

`apps/music` plays MP3, AAC and WAV from the SD card, with tags, album art and M3U playlists (`docs/MUSIC.md`).

`apps/nes` runs iNES ROMs from `/roms` on the SD card (8.3 file names, e.g. `GAME.NES`; mappers 0, 1, 2, 3, 4, 7, 11, 66; ROM up to 640 KB; APU sound through the System audio API).
The emulator itself is `apps/nes/core` (`sc-nes`, `no_std`, no heap, own implementation). It is built in ARM state at `opt-level=3` (`make apps`, profile `fast`).
Controls: arrows or 2/4/6/8 = d-pad, OK / 5 / 3 = A, 0 / 1 = B, Soft-L / 9 = Start, Soft-R / 7 = Select, `*` or End = back to the list.
Put test ROMs in an image with `make sdimg ROMS="/path/a.nes=GAME1.NES /path/b.nes=GAME2.NES"`. ROMs are never committed.
Host check: `cargo run -p sc-nes --release --example dump -- game.nes build/frame 300 300 08:100:5` writes PPM frames (buttons as `mask_hex:start_frame:frames`).

## Game Boy app

`apps/gb` runs Game Boy and Game Boy Color ROMs (`.gb`, `.gbc`) from `/roms` on the SD card (long file names work; the list is shared with the NES app's folder, each app shows only its own extensions).
The emulator is `apps/gb/core` (`sc-gb`, `no_std`, no heap, own implementation, built in ARM state at `opt-level=3` like the NES core): SM83 CPU, scanline PPU for DMG and CGB
(BG, window, 8x8/8x16 sprites, CGB palettes, VRAM/WRAM banks, HDMA, double speed), 4-channel APU (mono, 22.05 kHz through the System audio API), MBC1/2/3/5.
ROM banks are paged from the card into a 24-bank (384 KB) cache, so ROMs larger than RAM work (the first visit to a bank costs one SD read).
Battery RAM (and the MBC3 clock) is saved to `/saves/<NAME><HASH>.SAV` two seconds after the last change and when leaving; it is loaded again on start.
Controls: arrows or 2/4/6/8 = d-pad, OK / 5 / 3 = A, 0 / 1 = B, Soft-L / 9 = Start, Soft-R / 7 = Select, `#` = 1.5x (240x216, smoothed) or 1x, `*` or End = back to the list.
Checked on the host with Blargg's `cpu_instrs` and `instr_timing` (all pass) and `dmg-acid2` / `cgb-acid2` (pixel-correct); the test ROMs are not in the repository:
`GB_TEST_ROMS=/dir cargo test -p sc-gb --release` runs them from `$GB_TEST_ROMS` (default `/tmp/gbtest_dl`) and skips what is missing.
`cargo run -p sc-gb --release --example shot -- game.gb 300 out.ppm` runs a ROM headless and saves the last frame.
Not done: DMG games are shown with a fixed green palette (no CGB boot colourisation), no link cable, no MBC6/7, HuC1/3, MMM01 or camera, MBC1 multicarts,
mid-instruction memory timing (Blargg `mem_timing` fails), no save states or pause menu, sound is point-sampled (high notes alias slightly).

## File browser and USB storage (in progress)

`apps/files` browses the card (folders first, sizes, hex viewer; Up/Down, OK open, Left/Soft-R parent, End exit).
`os/usb-msc` implements the USB mass-storage protocol (control requests, Bulk-Only Transport, SCSI subset) against a `BlockStore` trait and is host-tested
(`cargo test -p sc-usb-msc`). The SC6531E USB controller driver and SD block writes are not written yet; see `todo.md`.

## Hardware debugging

See [E281 USB lab console](docs/DEBUG.md) for the optional debug build, host scenarios, backup and verified flash cycle.
