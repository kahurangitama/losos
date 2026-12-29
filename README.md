<div align="center">

<a href="https://kahurangitama.github.io/losos/"><img src="site/img/banner.png" width="100%" alt="LOSOS. New life for phones with real buttons. A small, fast operating system, written in Rust and ARM assembly"></a>

<img src="https://img.shields.io/badge/status-experimental-ff4433?style=flat-square&labelColor=091820" alt="status: experimental">
<img src="https://img.shields.io/badge/phone-Ergo%20E281-00b8dd?style=flat-square&labelColor=091820" alt="phone: Ergo%20E281">
<img src="https://img.shields.io/badge/chip-SC6531E%20%C2%B7%20ARM9-00b8dd?style=flat-square&labelColor=091820" alt="chip: SC6531E%20%C2%B7%20ARM9">
<img src="https://img.shields.io/badge/Rust-no__std-00b8dd?style=flat-square&labelColor=091820" alt="Rust: no__std">
<img src="https://img.shields.io/badge/size-about%201%20MB-00b8dd?style=flat-square&labelColor=091820" alt="size: about%201%20MB">

**[Website](https://kahurangitama.github.io/losos/)** &nbsp;·&nbsp; **[What works](#what-works)** &nbsp;·&nbsp; **[Run it](#run-it)** &nbsp;·&nbsp; **[Apps](#apps)** &nbsp;·&nbsp; **[Docs](#documentation)** &nbsp;·&nbsp; **[Issues](https://github.com/kahurangitama/losos/issues)**

**[Check your phone in the browser](https://kahurangitama.github.io/losos/install/)**

</div>

## Why LOSOS

<table>
<tr>
<td width="33%" valign="top"><h3>🪶 Tiny</h3>The whole OS is about 1 MB, fonts and icons included, on a chip with 4 MB of RAM and 4 MB of flash.</td>
<td width="33%" valign="top"><h3>⌨️ Made for buttons</h3>Its own interface for keys and a small screen, T9 typing, language packs. No touch leftovers.</td>
<td width="33%" valign="top"><h3>📦 One file, one app</h3>Copy a <code>.cvr</code> file to the memory card and run it.</td>
</tr>
<tr>
<td valign="top"><h3>🔩 Down to the metal</h3>Its own drivers for the camera, FM radio and hardware JPEG, its own GSM stack, and music in Bluetooth headphones.</td>
<td valign="top"><h3>🔕 Quiet</h3>No ads, no trackers, no feeds.</td>
<td valign="top"><h3>♻️ Less e-waste</h3>A new life for a phone you already own.</td>
</tr>
</table>

## Take a look

<div align="center">
<table>
<tr>
<td align="center"><img src="site/img/en/home.png" width="180" alt="Home"><br><sub>Home</sub></td>
<td align="center"><img src="site/img/en/menu.png" width="180" alt="Menu"><br><sub>Menu</sub></td>
<td align="center"><img src="site/img/en/contacts.png" width="180" alt="Contacts"><br><sub>Contacts</sub></td>
</tr>
<tr>
<td align="center"><img src="site/img/en/control.png" width="180" alt="Control panel"><br><sub>Control panel</sub></td>
<td align="center"><img src="site/img/en/settings.png" width="180" alt="Settings"><br><sub>Settings</sub></td>
<td align="center"><img src="site/img/en/conv.png" width="180" alt="Messages"><br><sub>Messages</sub></td>
</tr>
</table>

<sub>Rendered by the OS code on a computer, not photos of the phone. The contacts are made up.</sub>
</div>

> [!WARNING]
> LOSOS is installed on one model so far, the **Ergo E281**; on a Sigma X-style 281 Clik it has started from memory. It is not ready to be your only phone: calls are experimental, and you must not rely on it for emergency calls.
> Flashing can make a phone unusable. Have a verified backup of the original firmware and a tested way to restore it.

## What works

✅ works &nbsp; 🧪 works, experimental &nbsp; 🚧 in progress &nbsp; ⬜ not done

| | Part | Notes |
|:-:|---|---|
| ✅ | **Display, keypad, vibration, torch, battery level** | [battery and power](docs/dist/POWER.ai.md), [vibrator](docs/refs/VIBRATOR.all.md), [torch](docs/refs/TORCH.all.md) |
| ✅ | **Light sleep, clock, power off** | deep sleep is not started; switching on by an alarm is untested |
| ✅ | **SD card** | reads and writes, 4-bit high-speed DMA, about 6.7 MB/s read |
| ✅ | **Speaker, microphone, FM radio** | [audio](docs/refs/AUDIO.all.md) |
| ✅ | **Hardware JPEG decoder, LCD layers** | [JPEG](docs/refs/JPEG_HW.all.md), [layers](docs/refs/LCD.all.md); no hardware encoder yet |
| ✅ | **Bluetooth** | music in wireless headphones (A2DP), pairing, file transfer both ways; ([Bluetooth](docs/refs/BLUETOOTH.all.md)) |
| ✅ | **USB storage** | the SD card as a disk on a computer; slow, about 0.1 MB/s |
| 🧪 | **Camera** | preview and JPEG photos, no video recording ([camera](docs/refs/CAMERA.all.md)) |
| 🧪 | **GSM registration, SMS in and out** | SIM slot 1; slot 2 is untested ([GSM](docs/refs/GSM.all.md)) |
| 🧪 | **Phone calls** | incoming calls with voice both ways; outgoing calls are not ready: the first one tried froze the phone ([GSM](docs/refs/GSM.all.md)) |
| 🚧 | **GPRS** | attaches to the network; a data connection opened in 2 of 4 tries, not reliable yet; the chip has no EDGE |

English is built in, other languages are packs on the card, Ukrainian included ([languages](docs/dist/LANGUAGES.ai.md)).

## Apps

| App | What it does |
|---|---|
| `books` | reads `.txt` files from `/books` (ASCII) |
| `mail` | reads and sends mail (IMAP, SMTP) over the mobile internet; tried against a test server only |
| `browser` | reads web pages as text over the mobile internet (`https`), finds words with DuckDuckGo; HTML files in `/www` on the card |
| `calculator`, `calendar`, `clock` | calculator; month view; stopwatch and countdown timer |
| `camera`, `gallery` | photos to `/DCIM`; picture viewer |
| `files` | file browser with hex viewer, read-only |
| `music` | MP3, AAC and WAV, tags, album art, M3U playlists |
| `radio`, `recorder` | FM radio; voice recorder |
| `video` | Motion-JPEG AVI films with PCM sound |
| `nes`, `gb` | emulators, see below |
| `racer`, `demo3d` | 3D game and 3D benchmark |
| `ember` | Emberdeep, a 3D dungeon crawler |
| `kingdoms` | Tiny Kingdoms, a turn-based strategy game, in English and Ukrainian |
| `keys` | small example and key test |

Install them from **[Caviar](https://kahurangitama.github.io/caviar/)**, the app store, on the phone or through the memory card.

<details>
<summary><b>NES app</b>: ROMs, controls, tests</summary>

`apps/nes` runs iNES ROMs from `/roms` on the SD card (8.3 file names, e.g. `GAME.NES`; mappers 0, 1, 2, 3, 4, 7, 11, 66; ROM up to 640 KB; APU sound through the System audio API).
The emulator itself is `apps/nes/core` (`sc-nes`, `no_std`, no heap, own implementation). It is built in ARM state at `opt-level=3` (`make apps`, profile `fast`).
Controls: arrows or 2/4/6/8 = d-pad, OK / 5 / 3 = A, 0 / 1 = B, Soft-L / 9 = Start, Soft-R / 7 = Select, `*` or End = back to the list.
Put test ROMs in an image with `make sdimg ROMS="/path/a.nes=GAME1.NES /path/b.nes=GAME2.NES"`. ROMs are never committed.
Host check: `cargo run -p sc-nes --release --example dump -- game.nes build/frame 300 300 08:100:5` writes PPM frames (buttons as `mask_hex:start_frame:frames`).

</details>

<details>
<summary><b>Game Boy app</b>: ROMs, controls, tests</summary>

`apps/gb` runs Game Boy and Game Boy Color ROMs (`.gb`, `.gbc`) from `/roms` on the SD card (long file names work; the list is shared with the NES app's folder, each app shows only its own extensions).
The emulator is `apps/gb/core` (`sc-gb`, `no_std`, no heap, own implementation, built in ARM state at `opt-level=3` like the NES core): SM83 CPU, scanline PPU for DMG and CGB
(BG, window, 8x8/8x16 sprites, CGB palettes, VRAM/WRAM banks, HDMA, double speed), 4-channel APU (mono, 22.05 kHz through the System audio API), MBC1/2/3/5.
ROM banks are paged from the card into a 24-bank (384 KB) cache, so ROMs larger than RAM work (the first visit to a bank costs one SD read).
Battery RAM (and the MBC3 clock) is saved to `/.losos/data/gb/<NAME><HASH>.SAV` two seconds after the last change and when leaving; it is loaded again on start.
Controls: arrows or 2/4/6/8 = d-pad, OK / 5 / 3 = A, 0 / 1 = B, Soft-L / 9 = Start, Soft-R / 7 = Select, `#` = 1.5x (240x216, smoothed) or 1x, `*` or End = back to the list.
Checked on the host with Blargg's `cpu_instrs` and `instr_timing` (all pass) and `dmg-acid2` / `cgb-acid2` (pixel-correct); the test ROMs are not in the repository:
`GB_TEST_ROMS=/dir cargo test -p sc-gb --release` runs them from `$GB_TEST_ROMS` (default `/tmp/gbtest_dl`) and skips what is missing.
`cargo run -p sc-gb --release --example shot -- game.gb 300 out.ppm` runs a ROM headless and saves the last frame.
Not done: DMG games are shown with a fixed green palette (no CGB boot colourisation), no link cable, no MBC6/7, HuC1/3, MMM01 or camera, MBC1 multicarts,
mid-instruction memory timing (Blargg `mem_timing` fails), no save states or pause menu, sound is point-sampled (high notes alias slightly).

</details>

**Write your own:** the [System API](docs/dist/SYSTEM_API.ai.md) covers events, drawing, widgets, files and audio; the [`.cvr` format](docs/dist/CAVIAR.ai.md) describes the package.

---

# For developers

| | |
|---|---|
| **Chip** | Spreadtrum/Unisoc SC6531E: ARM926EJ-S (ARMv5TE) and a 16-bit modem DSP |
| **Memory** | 4 MB PSRAM, 4 MB NOR flash |
| **Screen** | 240x320 RGB565, one 150 KB framebuffer |
| **Code** | Rust `no_std`, no heap; ARM assembly for the hot memory routines, boot and interrupts |
| **Apps** | position-independent ELF packed as `.cvr`, one at a time in a 2 MiB arena |
| **Protocols** | GSM and Bluetooth code without hardware access, tested on the host |
| **Tests without a phone** | host tests, simulator, emulator |

## Run it

Needs: nightly Rust + `rust-src`, `arm-none-eabi-binutils`, the emulator built
(`cd emu/sc6531 && cargo build --release`), and **your own Ergo E281 flash dump** (`STOCK_FLASH`,
default `~/gigos/flash.bin`; not distributed).

```sh
make emu          # window: boot, menu from the SD image, launch apps with the keyboard
make emu-test     # headless: boots and checks the LCD through menu -> app -> End -> relocated app
make test         # host tests (ABI, FAT reader vs image builder, kernel+appmgr+UI+app in the simulator)
make sim          # host-only simulator, PNG frames in build/sim
make emu-bringup  # staged bring-up firmware in the emulator -> build/bringup.png
make plan         # which flash sectors change vs your stock dump (flashes nothing)
```

<details>
<summary><b>What <code>make emu</code> builds, and the emulator keys</b></summary>

What `make emu` builds: `build/e281.bin` (the OS, about 1 MB with fonts and icons), `build/apps/*.cvr`, `build/sd.img`
(FAT32 with `/apps`, which the OS moves into its own folder at the first start), and `build/flash_e281.bin` = your stock dump with our firmware at flash
0x100000 and the vendor's reset handler at 0x90b34 redirected to it. Our own start (`os/platform/sc6531/src/boot.rs`) sets up the
clocks and the PSRAM controller; none of the vendor's start runs. **This overwrites the
vendor user code in the image** (the original is untouched on disk). Do not flash it to a
phone without a verified backup/recovery path.

Keys in the emulator window (matrix indices verified against the vendor firmware): arrows =
navigate, Enter = OK, Z/X = soft keys, digits. End = emulator key `V` (matrix idx 30, an emulator-only alias:
on the phone End is the power key, read through the analog-die EIC).

</details>

## Layout

```
apps/        .cvr apps (each: lib = logic + device-only bin); apps/nes/core, apps/gb/core = the emulator cores
os/          the OS, generic over the HAL traits
  abi sdk    app<->OS contract and the app-side wrapper
  hal        traits only: Display, Keypad, Storage, BlockDevice, LcdBus, Platform
  kernel appmgr shell nui gfx image fat engine3d     the system, its interface, pictures, files, 3D
  gsm bluetooth usb-msc                             protocol code without hardware access, host-tested
  ramboot                                           signed RAM boot images
  platform/sc6531   SC6531E SoC: boot, interrupts, power, LCD, keypad, SD, audio, camera, JPEG, Bluetooth, SIM, modem DSP, USB
  drivers/lcd/      gc9307, st7789: panel id, timings, init sequences over LcdBus
vendor/      one firmware per phone: <maker>/<model> (Cargo.toml deps = drivers linked, memory.x, main.rs = wiring + keymap)
  ergo/e281        Ergo E281 (bins: e281, bringup); src/pinmap.rs is generated from your dump
  ergo/e281-hook   capture hook in the stock firmware (camera, battery ADC)
tools/       mkapp (elf->.cvr, FAT32 image, flash patcher, pinmap, plan), sim (host simulator), python helpers
lang/        interface languages and text entry tables
docs/        notes and research
site/        the website (GitHub Pages)
build/       everything generated (git-ignored): target/ (cargo), images, apps, sdcard, emulator shots
```

<details>
<summary><b>Memory model</b></summary>

No allocator. One fixed app arena (about 2 MiB on the E281: what `map.x` leaves over), one foreground
app, one RGB565 framebuffer (150 KB, in RAM) presented by the LCDC on `Display::flush()`. Apps are `-pie` ELF → flat image + `R_ARM_RELATIVE` table, relocated into the
arena at load, then the CP15 I/D caches are synced.

</details>

## E281 hardware development

The signed RAM boot cycle has been tested on an Ergo E281. Read
[bring-up](docs/dist/BRINGUP.ai.md) and [USB setup](docs/dist/DEBUG.ai.md) before flashing.
With the lab resident installed and the matching private key on your Mac,
leave USB attached, release CALL and run `tools/e281 ram-cycle regs:usb shot`.
This runs a temporary OS from PSRAM. Reboot to return to the resident OS.

See [RAM Bootloader v1](docs/dist/RAM_BOOT.ai.md) for installation, signing,
automated tests and recovery. [BootROM findings](docs/refs/BOOTROM.all.md) and
[update design](docs/dist/OS_UPDATE.ai.md) cover the hardware and design decisions.

<details>
<summary><b>USB storage</b></summary>

Settings > USB storage hands the SD card to a computer. `os/usb-msc` is the protocol (Bulk-Only Transport, SCSI subset), host-tested with
`cargo test -p sc-usb-msc`; `os/platform/sc6531/src/usb.rs` is the controller driver. Files were copied to the card from a Mac this way, at about 0.1-0.15 MB/s.

</details>

## Known limits / not done

- FAT32 only, 512-byte sectors, first partition. Long names are read; new files get 8.3 names.
- One app at a time, cooperative: an app that ignores `EV_QUIT` hangs the phone unless the watchdog is on (a switch in the service menu, `#*56767*#`, of debug builds).
- The System API has no calls, SMS or network access, no notifications and no background apps (`docs/APP_API.md`, section 11).
- GSM: networks that need A5/4 or 3G/4G are out of reach of the chip; weak cells often fail to register.
- What nobody has checked by hand on the phone yet: [human-check-needed.md](docs/need_improve/human-check-needed.md). Open items: [docs/TODO.md](docs/need_improve/TODO.md).

## Documentation

| Topic | Read |
|---|---|
| Start here | [Tools](docs/dist/TOOLS.ai.md) · [Bring-up](docs/dist/BRINGUP.ai.md) · [USB lab console](docs/dist/DEBUG.ai.md) · [Decisions](docs/need_improve/DECISIONS.md) |
| Apps and interface | [System API](docs/dist/SYSTEM_API.ai.md) · [Package format](docs/dist/CAVIAR.ai.md) · [Native UI](docs/dist/NATIVE_UI.ai.md) · [UX](docs/dist/UX.ai.md) |
| Boot and updates | [RAM bootloader](docs/dist/RAM_BOOT.ai.md) · [BootROM](docs/refs/BOOTROM.all.md) · [Update design](docs/dist/OS_UPDATE.ai.md) |
| Hardware | [Research](docs/refs/HW_RESEARCH.all.md) · [Audio](docs/refs/AUDIO.all.md) · [Camera](docs/refs/CAMERA.all.md) · [GSM](docs/refs/GSM.all.md) · [Bluetooth](docs/refs/BLUETOOTH.all.md) |
| Speed and size | [RAM and firmware size](docs/dist/MEMORY.ai.md) · [UI speed](docs/dist/NATIVE_UI.ai.md) · [Power](docs/dist/POWER.ai.md) |

## Contributing

Useful help: Rust or ARM assembly for the kernel and drivers, new `.cvr` apps, ports to other SC6531E phones (`vendor/<maker>/<model>`),
and tests on a real Ergo E281. Start with an [issue](https://github.com/kahurangitama/losos/issues). Never attach firmware dumps to it: they hold
the vendor's code and your phone's IMEI. To help with a new model, use the [check](https://kahurangitama.github.io/losos/install/): it wipes the IMEI and cuts off your data first.
