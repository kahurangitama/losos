  
# Agent Guide: Using tools
  
- Read before running anything in `tools/`.  
- Run from repo root.  
- Prefer `make` targets (`Makefile` header): env vars and ordering.  
  
## Hardware safety  
  
- Before handover: diff vs stock, `make plan`, `make check-release`, double-check.  
- Flash only full 4 MiB (4194304 bytes) images at offset 0.  
- Never retry uncertain writes; use `tools/e281 verify --manual BUILD_ID`.  
- Lab console flash writers: `cycle --write`, `flash --write`, `hook-write`; others read-only/RAM-only.  
- Never ship `make fw-debug` output; release gate rejects debug symbols/magic `EDB1`/`E281RAM1`.  
- Exit QPI before flash commands after stock takeover.  
- Keep dumps, backups, BT blobs, NV identity, `build/`, `debug-backups/` local and uncommitted.  
- `bt_params.py` must never print NV identity.  
- No `probe-rom` on debug builds ≤0004.  
- Hardware requires user physical action; writes require explicit approval.  
  
## Environment  
  
| Var            | Default                                |
| -------------- | -------------------------------------- |
| `STOCK_FLASH`  | `~/gigos/flash.bin`                    |
| `UNIFLASH_DIR` | `~/Downloads/uniflash-master`          |
| `EMU`          | `~/sc6531efm/target/release/sc6531efm` |
| `BT_BLOB_DIR`  | `build/bt`                             |
| `CARGO`        | `cargo`                                |

- Stock: user's 4 MiB dump.  
- UniFlash: `venv/` (PyUSB).
- Device: `thumbv5te-none-eabi`, nightly `-Z build-std`.
- Emulator: `SHOT=file.ppm SDCARD=img QUIET=1 STOP_US=n KEYS="code:start_us:dur_us,..." HOTN=n`.  
- Key codes: `l=5 r=9 u=7 d=15 ok=8 sl=6 sr=10 end=30 star=4`.  
  
## Lab console — `tools/e281`  
  
- Wrapper: `tools/debug/e281.py`.  
- UniFlash venv; `build` uses system Python.  
- References: `docs/{DEBUG,RAM_BOOT,BOOTROM}.md`.  
  
| Command | Effect |  
|---|---|  
| `build` | Offline build ID, pinmap, manifest, firmware, template → `build/debug/<id>/` |  
| `info` | Build ID, uptime |  
| `run STEPS...` | Running debug OS scenario |  
| `reboot` | Watchdog reset |  
| `probe-rom` | Watchdog reset; wait 35 s for `1782:4d00` |  
| `backup [--manual\|--hub LOC:PORT]` | RAM FDL; 4 MiB → `debug-backups/<id>/before.bin`; reset |  
| `verify [--manual] BUILD_ID` | Byte-compare flash vs saved `image.bin` |  
| `ram-resident`, `ram-build`, `ram-cycle STEPS` | Signed PSRAM trial; no FDL/NOR |  
| `cycle --write [--manual] [--build-id ID] STEPS` | Build, backup, merge, write, verify, FDL reset, steps |  
| `flash --write` | Last `make flash` release; manual BootROM, backup, merge, write, verify |  
| `hook-write --image F` | Stock firmware + capture hook; explicit approval |  
  
### Steps  
  
- `shot` (PNG), `wait:ms`.  
- `key:<name>[:ms]`: `up down left right ok soft_l soft_r call end star pound ext_a ext_b 0-9`.  
- `reg:0xADDR[:expected]`.  
- `regs:clock|pads|usb|ui|dcam`.  
- Results: `build/debug/<id>/results.json`.  
- Read whitelist: `os/platform/sc6531/src/usb/debug.rs`; no arbitrary writes.  
  
### Modules  
  
- `loader.py`: two-stage UniFlash, pinned FDL hashes, no auto-retry.  
- `ram.py`: signed RAM trials.  
- `camrec.py`: camera `show`/`diff` (`docs/CAMERA.md`).  
- `camera_snapdiff.py`: snapshot vs stock register traces.  
- Tests (no USB): `python3 -B -m unittest discover -s tools/debug`.  
  
## Flashing  
  
- `tools/flash.sh IMAGE`: raw UniFlash write; no backup; overwrites settings/messages; exact 4194304 bytes; 5 s abort; phone off, boot key held.  
- Release: prefer `tools/e281 flash --write`.  
- `make plan` / `plan-bringup`: changed sectors + range files; no write.  
  
## mkapp  
  
Prefix: `cargo run -q -p mkapp --`  
  
```sh  
sim --meta apps/X/metadata.json --index I -o out.cvr  
elf --meta M app.elf -o out.cvr  
store --key KEY.pem --meta apps a.cvr ... -o DIR  
serve DIR [--port 8017]  
image -o sd.img a.cvr ... [--rom f.nes[=NAME.NES]] [--pic src=DIR/NAME]  
pinmap --orig flash.bin -o pinmap.rs  
plan --orig stock --new patched -o dir  
flash --orig stock --fw fw.bin [--at 0x100000] [--adi-hook-stub 0xADDR] -o out.bin  
```  
  
- `sim`: host app.  
- `elf`: PIE ARMv5TE (`docs/CAVIAR.md`).  
- `store`/`serve`: signed store, local serving (`docs/STORE.md`; `make store store-sim store-serve`).  
- `image`: FAT32.  
- `pinmap`: stock pin-mux; gitignored.  
- `plan`: sector plan; no flashing.  
- `flash`: patch firmware into stock image.  
- Tests: `cargo test -p mkapp`.  
  
## Host simulator  
  
```sh  
cargo run -q -p sim -- --sdcard DIR [--keys down,ok,snap] [--out DIR]  
```  
  
- Output: `snapN.png`, `final.png`.  
- Targets: `make sim`, `make test`.  
  
## Emulator  
  
Prerequisite: `make flash-emu` → `build/flash_e281_emu.bin`.  
  
| Script | Effect/output |  
|---|---|  
| `emu_keys.sh SD SECS OUT.png "ok@4 d@6"` | Timed keys + screenshot; macOS `sips` |  
| `gallery_sd.sh [picdir]` | `build/sd-gal.img`; CITY/FOOD/TRIP |  
| `gb_bench.sh ROM [secs]` | GB speed; "frames ms" in `build/gbbench/shot.ppm` |  
| `gb_ab.sh ROM BASELINE_ppu.rs [secs]` | A/B PPU |  
| `os_bench.sh TAG [hot]` | `autobench` → `build/osbench/TAG.png` |  
  
- `gb_ab.sh` temporarily overwrites `apps/gb/core/src/ppu.rs`; restores afterward; check `git diff` if interrupted.  
- Emulator clock counts CPU only; compare builds, not absolutes.  
- Profiling: `os_bench.sh TAG hot` or `gb_bench.sh` with `HOTN=100000`; per-function CPU share:  
  
```sh  
os_profile.py hot.txt e281.elf [N]  
gb_profile.py hot.txt gb.elf  
```  
  
## Build helpers  
  
- `next_build.sh`: increments untracked `.build_number`; invoked by make.  
- `check_release.sh ELF BIN`: release gate.  
- `gen_fonts.py > os/nui/src/fontdata.rs`: LVGL Montserrat icons → Rust tables.  
- `swift tools/icons.swift`: design-system icons, 24/48 px tiles.  
- `icons_to_bin.py`: `os/shell/assets/icons` → raw 24/48 px; after `icons.swift`.  
- `logo_to_splash.py logo.png [out.bin] [preview.ppm]`: RLE RGB565 → `os/gfx/assets/splash.bin`.  
- Python build helpers: stdlib-only, `python3`.  
  
## Audio  
  
- `audio_sweep.py gen out.wav | analyze rec.wav`: generate/measure sweep; timings match `os/shell/src/sweep.rs` (`docs/AUDIO.md`).  
- `vendor_audio_trace.py FLASH UNPACKED_DIR [0xfunc[:arg]]`: stock audio register traces; Unicorn, UniFlash venv.  
  
## Bluetooth  
  
Reference: `docs/BLUETOOTH.md`.  
  
- `bt_extract.py [user.bin]`: stock M4 blobs A/B → `build/bt/`; local only.  
- `bt_params.py`: offline E281 parameter packing; Unicorn; no hardware/NV identity output.  
  
## Modem DSP  
  
- `dsp_extract.py`: unpacked stock `ps.bin` → `build/dsp/patch.bin`; local only (`docs/GSM.md`).  
  
## Research  
  
- `bootrom/`: capture/replay/disassembly/pads/watchdog.  
- Hardware: `capture.py`, `watch.py`; manual USB boot only.  
- Others offline; UniFlash venv `python -B`.  
- Tests: `test_capture.py`, `test_pads.py`.  
- Reference: `docs/BOOTROM.md`.  
- `update/`: `ram_study.py`, `emulate_ram.py` (Unicorn), `test_slots.py` (state model); offline (`docs/OS_UPDATE.md`).  
  
## Workflows  
  
| Goal                             | Steps                                                                                   |     |
| -------------------------------- | --------------------------------------------------------------------------------------- | --- |
| UI                               | `make sim` → `build/sim/*.png`                                                          |     |
| Tests                            | `make test`; Python debug tests                                                         |     |
| Emulator                         | `make emu-shot` or `tools/emu_keys.sh ...`                                              |     |
| Performance                      | `tools/os_bench.sh before` → change → `tools/os_bench.sh after` → compare PNGs          |     |
| Release (Caviar, no USB console) | `make check-release flash` → `make plan` → diff vs stock → handover                     |     |
| Release flash                    | User approval → `tools/e281 flash --write` → hold CALL + connect USB                    |     |
| Debug flash                      | User approval → `tools/e281 backup --manual` → `tools/e281 cycle --write --manual shot` |     |
| Read-only probe                  | `tools/e281 run shot regs:clock`                                                        |     |
| RAM-only trial                   | `tools/e281 ram-cycle regs:usb shot`; hold CALL per README                              |     |