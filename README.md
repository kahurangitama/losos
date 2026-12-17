# SC6531E feature-phone OS (Rust)

Small, `no_std`, no-heap, device-specific firmware for Spreadtrum SC6531E (ARM926EJ-S) phones.
The OS ships no user applications: apps are separate `.sexy` files on a FAT32 SD card (`/apps`).

**Status: v0.2 boots and runs apps in the `sc6531efm` emulator** (see "Run it"). The drivers now use the real-silicon
sequences (pin-mux, LCM+LCDC, ADI backlight, keypad/EIC, SDIO0) taken from the hardware-proven fpdoom project,
but **nothing has been run on a phone yet**. Read `docs/BRINGUP.md` before flashing anything.

## Run it

Needs: nightly Rust + `rust-src`, `arm-none-eabi-binutils`, the emulator built
(`~/sc6531efm`, `cargo build --release`), and **your own Ergo E281 flash dump** (`STOCK_FLASH`,
default `~/gigos/flash.bin`; not distributed).

```sh
make emu          # window: boot, menu from the SD image, launch apps with the keyboard
make emu-test     # headless: boots and checks the LCD through menu -> app -> End -> relocated app
make test         # host tests (ABI, FAT reader vs image builder, kernel+appmgr+UI+app in the simulator)
make sim          # host-only simulator, PNG frames in out/sim
make emu-bringup  # staged bring-up firmware in the emulator -> out/bringup.png
make plan         # which flash sectors change vs your stock dump (flashes nothing)
```

What `make emu` builds: `out/e281.bin` (the OS, ~16 KB of code), `out/apps/*.sexy`, `out/sd.img`
(FAT32 with `/apps`), and `out/flash_e281.bin` = your stock dump with our firmware at flash
0x100000 and the vendor's final `b 0x564` at 0x90c14 (C runtime/RTOS start) redirected to it. The
vendor `ps` still does its hardware init first (clock, PSRAM controller, ADI); then our OS takes over. **This overwrites the
vendor user code in the image** (the original is untouched on disk). Do not flash it to a
phone without a verified backup/recovery path.

Keys in the emulator window (matrix indices verified against the vendor firmware): arrows =
navigate, Enter = OK, Z/X = soft keys, digits. End = emulator key `V` (matrix idx 30, an emulator-only alias:
on the phone End is the power key, read through the analog-die EIC).

## Layout

| Path | Role |
|---|---|
| `crates/abi` | Stable OS↔app ABI: SEXY header, `SysApi` table, events, key codes |
| `crates/sdk` | Safe app-side wrapper over `SysApi` (apps depend on this only) |
| `crates/hal` | Traits only: `Display`, `Keypad`, `Storage`, `BlockDevice`, `LcdBus`, `Platform` |
| `crates/kernel` | `System`, event pump, app arena + loader/relocator, `SysApi` shims |
| `crates/appmgr` | Scans `/apps`, validates headers, registry (≤32), launch |
| `crates/ui` | Home screen / app grid |
| `crates/gfx` | Framebuffer-less drawing (rects, 8x8 text, 1bpp icons) |
| `crates/fat` | Read-only FAT32 (8.3 names) over `BlockDevice` |
| `crates/drv-lcd-gc9307`, `drv-lcd-st7789` | Panel id, timings and init sequences over `LcdBus` (pixels travel by SoC DMA) |
| `crates/soc-sc6531e` | Boot, linker script, CP15 cache ops, ADI/pin-mux/power gates (`hw`), LCM + LCDC framebuffer display + backlight (`lcd`), keypad, SDIO0, timer (`periph`) |
| `devices/<name>` | One firmware per phone: `Cargo.toml` deps = drivers linked, `memory.x` = memory map, `main.rs` = wiring + keymap |
| `devices/e281` | Ergo E281 (GC9307 panel; ST7789 also accepted, which is what the emulator reports): `e281` (the OS) and `bringup` (staged hardware test) binaries; `src/pinmap.rs` is generated from your dump |
| `devices/sim` | Host simulator device |
| `apps/*` | Example apps (`calculator`, `calendar`, `counter`, `keys`, `files`, `nes`); each is a lib (logic) + device-only bin |
| `tools/mkapp` | `elf`→`.sexy`, FAT32 `image`, `flash` patcher, `pinmap` extractor, `plan` (flash diff), `sim` apps |

Device specificity: a firmware links only the crates in its `Cargo.toml`; kernel/UI are generic
over the HAL traits. A new phone = new `devices/<name>` (+ a `drv-*` crate for new hardware).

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

## NES app

`apps/music` plays MP3, AAC and WAV from the SD card, with tags, album art and M3U playlists (`docs/MUSIC.md`).

`apps/nes` runs iNES ROMs from `/roms` on the SD card (8.3 file names, e.g. `GAME.NES`; mappers 0, 1, 2, 3, 4, 7, 11, 66; ROM up to 640 KB; APU sound through the System audio API).
The emulator itself is `crates/nes` (`sc-nes`, `no_std`, no heap, own implementation). It is built in ARM state at `opt-level=3` (`make apps`, profile `fast`).
Controls: arrows or 2/4/6/8 = d-pad, OK / 5 / 3 = A, 0 / 1 = B, Soft-L / 9 = Start, Soft-R / 7 = Select, `*` or End = back to the list.
Put test ROMs in an image with `make sdimg ROMS="/path/a.nes=GAME1.NES /path/b.nes=GAME2.NES"`. ROMs are never committed.
Host check: `cargo run -p sc-nes --release --example dump -- game.nes out/frame 300 300 08:100:5` writes PPM frames (buttons as `mask_hex:start_frame:frames`).

## File browser and USB storage (in progress)

`apps/files` browses the card (folders first, sizes, hex viewer; Up/Down, OK open, Left/Soft-R parent, End exit).
`crates/usb-msc` implements the USB mass-storage protocol (control requests, Bulk-Only Transport, SCSI subset) against a `BlockStore` trait and is host-tested
(`cargo test -p sc-usb-msc`). The SC6531E USB controller driver and SD block writes are not written yet; see `todo.md`.
