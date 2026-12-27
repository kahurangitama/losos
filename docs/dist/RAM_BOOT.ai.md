---
source_path: docs/need_improve/RAM_BOOT.md
source_rev: 9def40a
status: active
canon_ref: docs/canon.ai.md
---

# RAM boot (lab)

## Scope & Layer

- `OS_HW_BRIDGE`: a resident OS in NOR receives a signed trial OS over USB into PSRAM and jumps to it. Lab only, never in a release.
- Everything below is `soc:sc6531e`, board E281.

## Contracts

**Images**

| | resident (role 1) | trial (role 2) |
|---|---|---|
| Cargo feature | `ram-resident` | `ram-trial` |
| Linker script | `map.x` | `trial.x` |
| Entry | `0x00100000` (NOR) | `0x04300000` (PSRAM) |
| Max size | 2 MiB (`0x100000..0x300000`) | 1 MiB (`0x04300000..0x04400000`) |
| App arena | 2 MiB | 896 KiB |
| `save_record` | writes NOR | `Err(Unsupported)` |

**Transport**: OUT `0x02`, IN `0x83`, 64-byte little-endian frames: `"RAM1"`, `u32` op, 56-byte body. Each ACK is 64 bytes: the first 8 bytes echoed, status at byte 8.

| Order | op | Body |
|---|---|---|
| 1 | `0xfffffff0` | `"E281RAM1"`, `u32` length, `u32` base `0x04300000`, 40-byte ID (zero-padded) |
| 2 | byte offset from 0, step 56 | image; the last frame is zero-padded |
| 3 | `0xfffffff1` | signature bytes 0..32, then zeros |
| 4 | `0xfffffff2` | signature bytes 32..64, then zeros |

- **Signature**: Ed25519 (`verify_strict`) over the 32-byte SHA-256(56-byte header + exact image). Frame padding is not hashed.
- **Image**: length 32..=1 MiB, a multiple of 4; first word `0xea000006` (`b reset` in `_start`).
- **Timeouts**: 5 s for the first valid frame, then 3 s between frames, 90 s in all from the start of the window.
- **Status**: `0` ok, `1` timeout, `2` format, `3` size or base, `4` order, `5` signature, `6` entry word, `7` watchdog did not start.
- **EDB1 op 7** reply: `"RAM1"` at 8, role at 12, public key at 16..48.

## Entrypoints & Refs

- Receiver state machine, tests -> `os/ramboot/src/lib.rs` (`Receiver::accept`, `expired`)
- Window and jump -> `os/platform/sc6531/src/usb/ram.rs` (`ram_boot`)
- Call site, trial watchdog check -> `vendor/ergo/e281/src/main.rs` (`__main`)
- Console op 7 -> `os/platform/sc6531/src/usb/debug.rs`
- Watchdog -> `os/platform/sc6531/src/watchdog.rs` (`arm_debug_reset`)
- Layout -> `vendor/ergo/e281/{memory,trial,layout}.x`
- NOR hook -> `tools/mkapp/src/flash.rs` (`HOOK`)
- Host -> `tools/debug/ram.py`, CLI `tools/debug/e281.py`, NOR write `tools/debug/loader.py`; wrapper `tools/e281`
- Release check -> `tools/check_release.sh`

## Hard Constraints

- `ram_boot` runs once, before any DMA and any other use of the arena: it receives there. `sc_launch` (in NOR) switches MMU and D-cache off and copies the image to `0x04300000`, over the running firmware.
- One bad frame closes the window. The resident then boots normally; retry needs a new reset.
- The jump needs, in order: signature, entry word, running watchdog (20 s), ACK sent, USB disconnected, `sync_code`. The trial re-arms the watchdog first and never runs without it.
- The two features are mutually exclusive (`build.rs` asserts).
- The key is pinned in the resident. A new key needs a new resident in NOR. `ram.py` never replaces an existing key and requires mode 0600.
- Signed code has full OS privileges. The trial has no NOR save path, but can write the SD card.
- `cycle --write` programs all 4 MiB; ask the user first. Never repeat a write after a timeout: `tools/e281 verify --manual <id>`.
- `END 0xa4` is not a verification. Only a full readback is.
- `ram-cycle` success = matching ID, role 2 and key on the same USB port. "USB debug configured" alone proves nothing.
- RAM builds have no Caviar unless `E281_FEATURES=store`.

## Open Hypotheses

- None from the source. Not re-run on a phone in this audit: `ram-cycle`, `reboot` back to the resident, power-off recovery.
