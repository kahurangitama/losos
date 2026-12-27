---
source_path: docs/need_improve/AGENT_TOOLS.md, docs/need_improve/AGENT_UI_NAVIGATION.md
source_rev: 08e3275
status: active
canon_ref: docs/guides/CANON.all.md
---

# Tools: safety, environment, driving the phone and the emulator

## Scope & Layer

- `BUILD_OPS`: everything in `tools/` and the `Makefile`. Run from the repository root; prefer `make` targets, they set the order and the environment.
- Command list: `../guides/OPERATIONS.all.md`. Console protocol and register groups: `DEBUG.ai.md`. RAM trials: `RAM_BOOT.ai.md`.

## Contracts

| Variable | Default |
|---|---|
| `STOCK_FLASH` | `~/gigos/flash.bin`, your own 4 MiB dump |
| `UNIFLASH_DIR` | `~/Downloads/uniflash-master`, with `venv/` (PyUSB) |
| `EMU` | `emu/sc6531/target/release/sc6531efm` |
| `BT_BLOB_DIR` | `build/bt`; missing files drop Bluetooth from the image without an error; `build/dsp/patch.bin` likewise for the modem (canon `build.local_blobs`) |
| `CAVIAR_KEY` | `~/.config/caviar/main.pem` |

**What touches the phone**

| Effect | Commands |
|---|---|
| Write NOR | `tools/flash.sh`, `tools/e281 cycle --write`, `flash --write`, `hook-write --write` |
| Read NOR, resets | `tools/e281 backup`, `verify` |
| Reset only | `reboot`, `probe-rom` (not on debug builds 0004 and older) |
| RAM only | `ram-cycle` |
| Read, keys, screenshots | `info`, `run` |

**`tools/e281 run` steps**: `key:<name>[:ms]` (20..5000, default 120), `wait:<ms>`, `shot`, `reg:`, `regs:`, `rtc:<n>`, `btlast`. Results in `build/debug/<run id>/<step index>.png` and `results.json`; the directory is printed last.

**Emulator**: `SHOT=out.ppm SDCARD=sd.img QUIET=1 STOP_US=n KEYS="code:start_us:dur_us,..." HOTN=n`. Codes: left 5, right 9, up 7, down 15, OK 8, soft left 6, soft right 10, `*` 4, End 30 (`emu-end` images only).

**Driving the shell**

| Fact | Value |
|---|---|
| Reset to a known screen | `key:end`; after a reboot: Home |
| Unlock (auto-lock after 1 min by default) | `key:soft_l wait:100 key:star` |
| Between keys | `wait:50` |
| Home | `soft_l` Menu, `soft_r` Contacts |
| Service menu | dial `#*56767*#`; debug and emulator builds only (feature `dev` of `sc-shell`) |
| Bluetooth on / search | 6-7 s, keys ignored / 10-11 s |
| `ram-cycle shot` | 60-120 s |

Settings, top to bottom `[UPDATED_FROM_CODE]`: Profiles; Display; Appearance; Sound; Connections (Bluetooth, USB storage, Mobile network); Date & time; Language & input; System (Import contacts, Reset settings); About phone. Tests are no longer in System. The order of the app grid depends on the card and the user: check it with `shot`.

## Entrypoints & Refs

- console -> `tools/debug/e281.py`; loader, pinned hashes -> `loader.py`; signed RAM images -> `ram.py`; camera records -> `camrec.py`, `camera_snapdiff.py`
- packages, images, patching -> `tools/mkapp/src/main.rs` (`USAGE`)
- host simulator -> package `dev-sim`, `tools/sim`; keys -> `parse_script`
- local vendor extracts -> `tools/bt_extract.py`, `bt_params.py`, `dsp_extract.py`, `vendor_audio_trace.py`
- settings order -> `os/shell/src/menus.rs` (`GROUPS`)

## Hard Constraints

- Writing NOR needs the owner's approval each time. Before handing over an image: compare with stock, `make plan`, `make check-release`.
- `tools/flash.sh` makes no backup and overwrites settings and messages; prefer `tools/e281 flash --write`.
- Never retry an uncertain write: `tools/e281 verify --manual <id>`.
- Never ship `make fw-debug` output. A release has no console, service menu, tests or benchmarks: `make fw` fails if `tools/check_release.sh` finds any. New developer code goes behind `dev` (shell) or `usb-debug` (platform), and its name into that script.
- After a takeover from running stock firmware the flash is in QPI mode: leave it before sending flash commands.
- Dumps, backups, Bluetooth and DSP blobs, NV identity stay local. `bt_params.py` must never print NV identity.
- `gb_ab.sh` replaces `apps/gb/core/src/ppu.rs` while it runs; after an interruption check `git diff`.
- `make fw`, `flash`, `check-release` and `tools/e281 build` raise the build number.
- Take one screenshot per walk and verify the selected row before a key that changes state.
