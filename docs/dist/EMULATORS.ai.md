---
source_path: docs/need_improve/TODO.md, docs/need_improve/human-check-needed.md
source_rev: 08e3275
status: active
canon_ref: docs/guides/CANON.all.md
---

# Game Boy and NES apps (`apps/gb`, `apps/nes`)

## Scope & Layer

- `OS_CORE`, `soc:all`: each app is a `no_std` core without heap (`sc-gb`, `sc-nes`) plus an app that lists ROMs, draws and plays sound through the System API.

## Contracts

| | Game Boy / Color | NES |
|---|---|---|
| ROMs | `/roms/*.gb`, `*.gbc`; 64 listed, long names | `/roms/*.NES`; 64 listed, names up to 16 bytes |
| ROM in RAM | 38 banks of 16 KiB, paged from the card | whole, at most 640 KiB |
| Mappers | none, MBC1, 2, 3 (clock), 5 | 0, 1, 2, 3, 4, 7, 11, 66 |
| Saves | `/saves/<NAME>.SAV`, which the OS keeps in `/.losos/data/gb` (`CARD.ai.md`); states `.ST0` (automatic, on leaving) to `.ST4`; `GB.CFG` | none |
| Picture | 1.5x or 1x (`#`), sent in strips | 240x240 |
| Sound | 22,050 Hz mono | 22,050 Hz mono |
| Leave | End or the pause menu (`*`) | `*` or End = list |

Pad: arrows or 2/4/6/8; A = OK, 5, 3; B = 0, 1; Start = Soft Left, 9; Select = Soft Right, 7.

## Entrypoints & Refs

- GB -> `apps/gb/core/src/{cpu,ppu,apu,cart,state}.rs`, `apps/gb/src/{lib,menus,cfg}.rs`; reference frames -> `apps/gb/core/examples/golden.rs`
- NES -> `apps/nes/core/src/{cpu,ppu,apu,cart}.rs`, `apps/nes/src/lib.rs`
- `apps/gb` fills its own full `SysApi` table: canon `sysapi.table`

## Hard Constraints

- Both apps fill most of the arena; more static data in either means fewer ROM banks or a smaller ROM limit. Trial images have 896 KiB only.
- NES battery saves are lost on exit: `battery` is parsed from the header, but nothing is written.
- Accuracy limits by design: GB timing is per instruction (`mem_timing` fails), no HuC1/3, MBC7, camera, MBC1 multicarts. NES sprite-0 and NMI are per line; no mid-line scroll tricks, overflow bug, emphasis or DMC stalls.

## Open Hypotheses

- Speed on the phone is not recorded for current builds. Check: the line under the picture (GB `e` = emulation ms, `b` = blit ms); GB needs 16.7 ms in total for full speed.
- GB saves, states, palettes and both apps' sound are not confirmed on the phone. Check: `docs/need_improve/human-check-needed.md`.
- If busy GB scenes stay below 55 frames/s: keep SM83 registers in locals, as the NES core does, and draw the 1.5x picture in the PPU.
