---
source_path: docs/need_improve/OS_UPDATE.md
source_rev: 08e3275
status: needs_reconcile # the A/B layout no longer fits the image
canon_ref: docs/guides/CANON.all.md
---

# Permanent OS update on the phone (proposal, not implemented)

## Scope & Layer

- `OS_HW_BRIDGE`, `soc:sc6531e`: replacing the firmware in NOR without the BootROM loader. No code writes outside the OS records today.
- The development half of the source (signed trial image in PSRAM) is implemented: `RAM_BOOT.ai.md`.

## Contracts

NOR today, 4 MiB:

| Range | Owner |
|---|---|
| `0x000000..0x100000` | Vendor boot, not run any more except the vector at 0; our branches at `0x90b34` and `0x90c14` |
| `0x100000..0x300000` | Our image, about 1,452,000 bytes on 2026-12-25 |
| `0x300000..0x390000` | Stock resources, readers not audited |
| `0x390000..0x3a0000` | OS records (settings, contacts, messages), the only range the OS writes |
| `0x3a8000..` | Calibration, stock user disk: never write |

- `[DRIFT_VS_CANON]` The proposed layout (selector 64 KiB, slot A `0x110000` and slot B `0x210000` of 960 KiB each, journal at `0x200000`) **cannot hold the current image**: 1,452,000 > 983,040. Two full slots do not fit below `0x390000` either.
- Rules that still hold for any design: write only the inactive copy; verify the content and the signature before switching; journal = generation, state, ids, hashes, checksum, completion marker written last; record `attempted` before the first start; confirm only after a self-check; never retry an unconfirmed image endlessly.

## Entrypoints & Refs

- state model, power loss at every step -> `tools/update/test_slots.py`
- entry of a RAM-linked image in Unicorn -> `tools/update/ram_study.py`, `emulate_ram.py`
- bounded NOR writer -> `os/platform/sc6531/src/nor.rs` (`REGION`)

## Hard Constraints

- Do not widen `nor.rs::REGION` for experiments.
- NOR is not readable as memory during erase or program: the routine, its constants and its stack must be in RAM, and `.cold` code must not run.
- After a jump into another OS image the only way back is a reset.

## Open Hypotheses

- A design that fits: one slot plus a recovery image, a packed image, or the image on the SD card with a small NOR selector. Check: packed size of `build/e281.bin` against the free ranges.
- Which boot-time readers use `0x300000..0x390000`. Check: trace NOR reads of the vendor `ps` before the hook.
- Atomicity of a marker write on the real NOR and its wear are unproven; the model assumes incomplete records are invalid.
