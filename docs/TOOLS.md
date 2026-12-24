# tools/ — agent guide

Read this before running anything in `tools/`. Run everything from the repo root. Prefer `make` targets (see `Makefile` header) over calling scripts by hand; they set env vars and ordering.

## Safety rules (hardware)

- Each phone test is costly. Before handing over a build: diff against stock, `make plan`, `make check-release`, double-check.
- **Flash full 4 MiB images at offset 0 only.** Partial or unaligned writes corrupt flash. `tools/flash.sh` enforces size.
- **Never repeat a write after an uncertain transfer.** Use `tools/e281 verify --manual BUILD_ID` (read-only).
- **Only `tools/e281 cycle --write` programs flash** (and `hook-write`). Everything else is read-only or RAM-only.
- Never ship `make fw-debug` output (USB debug console). `tools/check_release.sh` fails on debug symbols/magic `EDB1`/`E281RAM1`.
- Stock uses QPI flash mode: exit QPI before flash commands after a stock takeover.
- Dumps, backups, BT blobs, NV identity, `build/`, `debug-backups/` stay local and uncommitted. `tools/bt_params.py` must never print NV identity.
- Do not run the watchdog test (`probe-rom`) on debug builds 0004 or older.

## Environment

| Var | Default | Meaning |
|---|---|---|
| `STOCK_FLASH` | `~/gigos/flash.bin` | user's own stock 4 MiB dump |
| `UNIFLASH_DIR` | `~/Downloads/uniflash-master` | UniFlash checkout with `venv/` (PyUSB) |
| `EMU` | `~/sc6531efm/target/release/sc6531efm` | emulator binary |
| `BT_BLOB_DIR` | `build/bt` | extracted Bluetooth M4 blobs |
| `CARGO` | `cargo` | nightly with `-Z build-std` for device builds |

Device target: `thumbv5te-none-eabi`. Emulator env protocol: `SHOT=file.ppm SDCARD=img QUIET=1 STOP_US=n KEYS="code:start_us:dur_us,..." HOTN=n`. Key codes: l=5 r=9 u=7 d=15 ok=8 sl=6 sr=10 end=30 star=4.

## Tool index

### Lab console — `tools/e281` (wrapper for `tools/debug/e281.py`)
Runs under UniFlash's venv (except `build`, which uses system python3). Full procedure and evidence log: `docs/DEBUG.md`; RAM path: `docs/RAM_BOOT.md`; BootROM: `docs/BOOTROM.md`.

| Command | Effect | Writes flash? |
|---|---|---|
| `build` | offline: build ID, pinmap, manifest, firmware, template → `build/debug/<id>/` | no |
| `info` | debug-console INFO (build ID, uptime) | no |
| `run STEPS...` | scenario on a running debug OS | no |
| `reboot`, `probe-rom` | watchdog reset; `probe-rom` waits 35 s for BootROM `1782:4d00` | no |
| `backup [--manual\|--hub LOC:PORT]` | FDL in RAM, 4 MiB dump → `debug-backups/<id>/before.bin`, normal reset | no |
| `verify [--manual] BUILD_ID` | byte-compare flash with saved `image.bin`, no write | no |
| `ram-resident`, `ram-build`, `ram-cycle STEPS` | signed PSRAM trial (no FDL, no NOR) | no |
| `cycle --write [--manual] [--build-id ID] STEPS` | build, backup, merge, **write**, verify, FDL reset, run steps | **yes** |
| `hook-write --image F` | write stock firmware + capture hook (needs explicit go) | **yes** |

Steps: `shot` (PNG), `key:<name>[:ms]` (`up down left right ok soft_l soft_r call end star pound ext_a ext_b 0-9`), `wait:ms`, `reg:0xADDR[:expected]`, `regs:clock|pads|usb|ui|dcam`. Results → `build/debug/<id>/results.json`. Only addresses whitelisted in `os/platform/sc6531/src/usb/debug.rs` are readable; no arbitrary writes.

Supporting modules: `loader.py` (two-stage UniFlash adapter; pins FDL hashes; never auto-retries), `ram.py` (signed RAM trials), `camrec.py` (`show`/`diff` camera records, see `docs/CAMERA.md`), `camera_snapdiff.py` (snapshot vs stock register traces). Tests: `python3 -B -m unittest discover -s tools/debug` (no USB).

### Flashing without the lab console
- `tools/flash.sh IMAGE` — raw UniFlash write; refuses unless exactly 4194304 bytes; 5 s abort window; phone off, boot key held.
- `make plan` / `plan-bringup` — list changed sectors + range files, flashes nothing.

### mkapp (Rust, `cargo run -q -p mkapp -- ...`)
- `sim --meta apps/X/metadata.json --index I -o out.cvr` — host-sim app
- `elf --meta M app.elf -o out.cvr` — device app (PIE ARMv5TE); format in `docs/CAVIAR.md`
- `store --key KEY.pem --meta apps a.cvr ... -o DIR` — signed app store; `serve DIR [--port 8017]` — serves it on this computer only (`docs/STORE.md`, `make store store-sim store-serve`)
- `image -o sd.img a.cvr ... [--rom f.nes[=NAME.NES]] [--pic src=DIR/NAME]` — FAT32 SD image
- `pinmap --orig flash.bin -o pinmap.rs` — pin-mux table from the user's stock dump (gitignored output)
- `plan --orig stock --new patched -o dir` — sector plan, no flashing
- `flash --orig stock --fw fw.bin [--at 0x100000] [--adi-hook-stub 0xADDR] -o out.bin` — patch firmware into stock image
Tests: `cargo test -p mkapp`.

### sim (host simulator)
`cargo run -q -p sim -- --sdcard DIR [--keys down,ok,snap] [--out DIR]` → `snapN.png` + `final.png`. `make sim`, `make test`.

### Emulator drivers (need `make flash-emu` for `build/flash_e281_emu.bin`)
- `emu_keys.sh SD SECS OUT.png "ok@4 d@6"` — timed keys + screenshot (macOS `sips`).
- `gallery_sd.sh [picdir]` → `build/sd-gal.img` with pictures in CITY/FOOD/TRIP.
- `gb_bench.sh ROM [secs]` — Game Boy speed; read "frames ms" on screenshot `build/gbbench/shot.ppm`.
- `gb_ab.sh ROM BASELINE_ppu.rs [secs]` — A/B ppu.rs; **temporarily overwrites `apps/gb/core/src/ppu.rs`** (restores after; check `git diff` if interrupted).
- `os_bench.sh TAG [hot]` — OS UI benchmark (`autobench`); result `build/osbench/TAG.png`. Emulator clock counts CPU only: compare builds, not absolutes.
- Profiling: `os_bench.sh TAG hot` or `gb_bench.sh` with `HOTN=100000`, then `os_profile.py hot.txt e281.elf [N]` or `gb_profile.py hot.txt gb.elf` (per-function CPU share).

### Build helpers
- `next_build.sh` — bumps `.build_number` (untracked); `make` calls it. Do not run by hand needlessly.
- `check_release.sh ELF BIN` — release hygiene gate (see safety).
- `gen_fonts.py > os/nui/src/fontdata.rs` — icons of LVGL Montserrat → Rust tables.
- `icons.swift` — draws the icons of the design system (apps' 24/48 px tiles, interface icons); run from the root with `swift`.
- `icons_to_bin.py` — launcher tile icons in `os/shell/assets/icons` (24/48 px) → raw files; after `icons.swift`.
- `logo_to_splash.py logo.png [out.bin] [preview.ppm]` — boot splash → `os/gfx/assets/splash.bin` (RLE RGB565).
Python helpers are stdlib-only; run with `python3`.

### Audio
- `audio_sweep.py gen out.wav | analyze rec.wav` — ideal sweep / measure phone recording (timings must match `os/shell/src/sweep.rs`; see `docs/AUDIO.md`).
- `vendor_audio_trace.py FLASH UNPACKED_DIR [0xfunc[:arg]]` — run stock audio routines in Unicorn, log register writes (UniFlash venv python).

### Bluetooth (see `docs/BLUETOOTH.md`)
- `bt_extract.py [user.bin]` — cut M4 blobs A/B out of unpacked stock `user.bin` → `build/bt/` (local only).
- `bt_params.py` — offline reproduction of E281 BT parameter packing (Unicorn env; no hardware, no identity output).

### Modem DSP (see `docs/GSM.md`)
- `dsp_extract.py` — unpack the DSP patch from unpacked stock `ps.bin` → `build/dsp/patch.bin` (local only).

### Research / offline (no phone)
- `bootrom/` — BootROM capture/replay/disassembly/pads/watchdog experiments (`capture.py` and `watch.py` touch hardware: manual USB boot only; UniFlash venv `python -B`). Others offline. Tests: `test_capture.py`, `test_pads.py`. See `docs/BOOTROM.md`.
- `update/` — OS update feasibility: `ram_study.py`, `emulate_ram.py` (Unicorn), `test_slots.py` (state model). See `docs/OS_UPDATE.md`.

## Typical workflows

| Goal | Steps |
|---|---|
| Check a UI change | `make sim` → inspect `build/sim/*.png` |
| Run tests | `make test` (host), `python3 -B -m unittest discover -s tools/debug` |
| Try on emulator | `make emu-shot` or `tools/emu_keys.sh ...` |
| Perf compare | `tools/os_bench.sh before`; change; `tools/os_bench.sh after`; compare PNGs |
| Build phone image | `make fw` → `make check-release` → `make plan` → diff vs stock → hand over |
| Debug-OS trial (needs user go) | `tools/e281 backup --manual` first, then `tools/e281 cycle --write --manual shot` |
| No-write hardware probe | `tools/e281 run shot regs:clock` |
| RAM-only trial | `tools/e281 ram-cycle regs:usb shot` (hold CALL per README) |

Hardware steps need the user's physical action (boot key, cable) and explicit go for any write: stop and ask rather than run them autonomously.
