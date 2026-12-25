# Caviar Spec (LosOS App Format)

- **Status**: DRAFT.
- **Extension**: `.cvr`, path: `/apps/*.cvr`, LE, fixed-width.
- **Target**: ARM926EJ-S (ARMv5TE, Thumb-1 + ARM, soft-float).
- **Non-goals**: dynamic linking, multitasking, sandboxing.

## 1. Package Layout
- `[0, 32)` Header
- `[32, 32+M)` Metadata (`M = metadata_size`, first `u16`)
- `[P, P+12+8*H)` Packing section (`P = 32+M`)
- `[E, E+stored)` Executable (code then data, PIE at `0`, packed)
- `[R, R+4*N)` Relocation table (`N` `u32` offsets; loader adds load base)
- `[S, end)` Resources (if `flags` bit 0; `end = total` or `total-64` if bit 3)
- `[total-64, total)` Signature (if `flags` bit 3)
- Implied sizes; no section offsets; `total_size == file size`.
- Signature: Ed25519 (`verify_strict`) over SHA-256(`"caviar app 1\0"` + preceding bytes). Checked only by `os/store`.
- Packing section: `u32 stored`, `u32 crc` (zip CRC-32 of body), `u32 H` (`0..=32`), `H * {u32 at, u32 len}`.
  - Holes: multiples of 4, non-empty, ascending, non-overlapping, inside code+data; `flags` bit 1 iff `H > 0`.
  - Body: executable minus holes, chip LZMA (`docs/LZMA_HW.md`); `flags` bit 2 always set (refused if clear).
  - Simulator packages omit executable/packing section. Relocations/resources are never packed.

## 2. Header (32 B, `os/abi/src/header.rs`)
| Offset | Size | Field |
|---|---|---|
| 0 | 4 | `CAVR` |
| 4 | 1 | version `1` (== System API v1) |
| 5 | 1 | flags: b0 resources, b1 holes, b2 LZMA (always set), b3 signed, b7 sim-native (no b1-b2); others 0 |
| 6 | 2 | `header_size = 32` |
| 8 | 4 | `total_size` |
| 12 | 4 | `entry_offset` (in code; b0 = Thumb) |
| 16 | 4 | `code_size` (4-aligned) |
| 20 | 4 | `data_size` (4-aligned) |
| 24 | 4 | `bss_size` |
| 28 | 4 | `reloc_count` |

- Pre-RAM validation: magic, version, header_size, flags, `total_size == file size` (two 1-byte reads), alignment, entry, offsets, resource flag, metadata, `code+data+bss <= arena`. Relocs checked on apply (4-aligned, in-image).

## 3. Metadata
- `u16 metadata_size` (includes 7-byte prefix, `<= 512`)
- `u8 id_len` (`1..=47`), `name_len` (`1..=47`), `vendor_len` (`0..=47`), `scheme_count` (`0..=8`), `flags` (b0 perms, b1 versions; others 0)
- UTF-8 `id`, `name`, `vendor` (no NUL); `scheme_count * {u8 len 1..=16, lowercase ASCII}`
- Optional `[u32 permissions]` (unknown bits invalid); optional `[u32 version, u32 min_os]` (`major<<24 | minor<<16 | patch`, `0` = unset).
- Permissions (prompt before first launch / expansion; *Allow* cached in `/saves/PERMS.DAT` by id hash; *Deny* re-asked; calls fail/null without grant):
  - b0 `display.direct`: `display_direct`
  - b1 `camera`: `camera_open`, `camera_frame`
  - b2 `bluetooth`: `bt_send`
- Charsets: id `[a-z0-9._-]`, scheme `[a-z0-9+.-]`, no control chars in name/vendor.
- Dedup: newest version wins (first in dir order on tie). Intent tie-break: lexicographically smallest id.

## 4. Executable & Memory
- Copy code+data to arena start, relocate in place (`R_ARM_RELATIVE` only, `-pie` at `0`), zero BSS, heap, stack.
- Packed load: read to arena end, unpack to start (chip LZMA or SW fallback), verify CRC, place pieces, zero holes. Packed + body must fit arena.
- Sync D-cache (clean) and I-cache (invalidate) before jump.
- Flags: `-march=armv5te`, soft-float, Thumb-1 optional, AAPCS, no libc.

## 5. Entry, Lifecycle & System API
- `int app_main(const SysApi *api, const char *launch_uri)` (`""` from menu).
- Loop blocks in `api->poll_event(ev, timeout_ms)`; exit on return; cooperative `EV_QUIT` (no kill/watchdog yet).
- `SysApi`: `{abi_version, size, ctx, fns...}`, append-only, check `size`. New: `intent_open`, `resource_read(id, offset, buf, len)`, `resource_size(id)`.
- `intent_open(uri)` queues target, sends `EV_QUIT`, launches after return; self-target -> `ERR_SELF`. No shared pointers.

## 6. Resources (Optional)
- Dir `{u16 count, u16 entry_size=12}` + `{u16 id, u8 type, u8 flags=0, u32 offset, u32 size}` (unique IDs, ascending, section-relative).
- Types: `1` bitmap, `2` audio, `3` font, `4` binary, `5` text.
- Icons: `0xFFF0` (24x24, 1728 B), `0xFFF1` (48x48, 6912 B), type `1`, LVGL `RGB565A8` (LE RGB565 + alpha; alpha 0 => colour 0, no clip/scale/colorkey). Both required or none.

## 7. Intents
- `scheme ":" action ["?" key=value {"&" key=value}]`, max 256 B.
- Scheme/action lowercased; keys/values percent-decoded after split. Errors: `ERR_BAD_URI`, `ERR_NO_HANDLER`.

## 8. Discovery, Loading & Filenames
- Scan `/apps/*.cvr` (header + metadata + icon); cache in `/apps/MENU.IDX` (160 B/app; 36 tiles in RAM).
- Precedence: newest version; tie -> firmware `BUNDLED` over card.
- States: `NOT_LOADED -> LOADING -> RUNNING -> EXITING -> NOT_LOADED`.
- FAT 8.3: `name.cvr` -> `NAME.CVR`; `mkapp image` truncates base name to 8 chars.

## 9. `caviar-pack` (Replaces `tools/mkapp`)
- Input: PIE ELF + `apps/<app>/metadata.json`; rejects non-`R_ARM_RELATIVE`, unaligned sizes, entry outside code; self-validates output.
- Auto-packing: up to 32 holes (`>= 256` zero bytes), rest LZMA.
- Usage: `mkapp elf --meta apps/calculator/metadata.json calculator.elf -o calculator.cvr`.
- `metadata.json` (strict keys, relative paths): `id` (req), `name` (req), `vendor`, `schemes`, `icons` (`24.png`, `48.png` RGBA), `resources`.

## 10. Status & Open Items
- Done: header/metadata/resource parsing & validation, loader, appmgr scan/dedup/icons, `mkapp` + self-check, `launch_uri`, sim E2E tests.
- Pending: (1) `intent_open`, scheme routing, resource APIs, `sc-sdk` `launch_uri`; (2) `mkapp` -> `caviar-pack` rename; (3) on-device LZMA/packed execution (emu + SW fallback only); (4) CRC-32 excludes relocations and resources.
