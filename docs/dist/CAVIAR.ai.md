---
source_path: docs/CAVIAR.md
source_rev: 2bfb851 (plus uncommitted working-tree text)
status: active
canon_ref: docs/canon.ai.md
---

# Caviar v1: the `.cvr` app format

## Scope & Layer

- `OS_CORE`: format, loader, app index, permissions. Independent of the SoC.
- `OS_HW_BRIDGE`: `Platform::{lzma_unpack, sync_code, call_app}`; `soc:sc6531e` has an LZMA block and ARM926 caches.
- Not in v1: dynamic linking, multitasking, sandboxing. Apps are trusted native code.

## Contracts

`soc:all` unless marked. Little-endian; sections follow each other, there are no section offsets.

```
[0,32) Header | Metadata (M) | Packing (12+8*H) | Executable (stored) | Relocations (4*N) | Resources? | Signature (64)?
```

**Two types** (OS 0.9.3): an app is started from the menu; an **extension** adds to the system. Both lie in `/.losos/apps` (`CARD.ai.md`); the kind in the package tells them apart. Kinds: 0 app, 1 `language` (resource 1 = `.lng`), 2 `input` (resource 1 = `.inp`, read in place), 3 `wallpaper` (code), 4 `synth` (code and resource 1, OS 0.9.6, `SYNTH.ai.md`). New kinds are appended; an OS refuses one it does not know.

- **Data packages** (flag 4): no executable, packing or relocations, all sizes 0, resources required.
- **Code of a wallpaper extension**: linked like an app with the entry `ext_main(*mut call) -> i32`; image + BSS <= 32 KiB, in memory of its own (`MEMORY` in `os/kernel/src/ext.rs`), so it stays while apps run. Called with `WallpaperCall` (`NAME`, `PAINT`). One engine: the first found.
- Of two extensions with one id the newer counts. The folders `/lang` and `/input` of older systems are not read any more.

**Header** (32 bytes)

| Off | Type | Field |
|---|---|---|
| 0 | 4 bytes | `CAVR` |
| 4 | u8 | format version = 1, also the System API version |
| 5 | u8 | flags: 0 resources, 1 holes (iff H > 0), 2 LZMA (always set on device), 3 signed, 4 only data (0.9.3), 7 simulator-native (then never 1-2); others 0 |
| 6 | u16 | header_size = 32 |
| 8 | u32 | total_size == file size |
| 12 | u32 | entry_offset inside code; bit 0 = Thumb |
| 16, 20 | u32 | code_size (not 0), data_size; unpacked, multiples of 4 |
| 24, 28 | u32 | bss_size, reloc_count |

- **Metadata** (<= 512 bytes): `u16 size, u8 id_len 1..=47, name_len 1..=47, vendor_len 0..=47, scheme_count 0..=8, flags`, strings, `{u8 len 1..=16, bytes}` per scheme, `[n * lang[4], u8 n]` (flag 2), `[u32 permissions]` (flag 0), `[u32 version, u32 min_os]` (flag 1; `major<<24 | minor<<16 | patch`, 0 = not stated). id `[a-z0-9._-]`, scheme `[a-z0-9+.-]`.
- **Languages** `[UPDATED_FROM_CODE]` (OS 0.9.2): 1..=16 codes as in a language pack, 2..=4 of `a-z`, zero padded, none twice, main one first; no field = the package does not tell. `Meta::language_for`: the language of the phone if listed or none are, else the first; the app gets it from `SysApi::language`. An OS before 0.9.2 refuses a package with the field, so `mkapp` demands `min_os` 0.9.2 for `"languages"`.
- **Kind, category, displays** (flag 3, OS 0.9.3): `[n * {u16 width, u16 height}, u8 kind, u8 category, u8 n]` before the languages, n <= 8. Category: 0 other, 1 games, 2 media, 3 office, 4 tools, 5 internet. An OS before 0.9.3 refuses the package, so `mkapp` demands `min_os` 0.9.3.
- **Packing**: `u32 stored, u32 crc, u32 H (0..=32), H * {u32 at, u32 len}`. The body is code+data without the holes, always LZMA; CRC-32 (zip) covers the unpacked body only. Holes are zero runs: multiples of 4, not empty, ascending, no overlap. Simulator packages have neither section.
- **Relocations**: u32 offsets, `R_ARM_RELATIVE` only; the loader adds the load base. Linked `-pie` at 0.
- **Resources**: `{u16 count, u16 entry_size = 12}`, then `{u16 id, u8 type, u8 flags = 0, u32 offset, u32 size}` sorted by id. Types 1 bitmap, 2 audio, 3 font, 4 binary, 5 text. Never packed.
- **Icons**: ids `0xFFF0` (24 px, 1728 bytes) and `0xFFF1` (48 px, 6912 bytes): RGB565, then alpha. Both or none. The shell neither scales nor masks them.
- **Signature**: Ed25519 over SHA-256(`"caviar app 1\0"` + all bytes before it). Only the store checks it. `[CANON_MATCH]`
- **Permissions** `[UPDATED_FROM_CODE]`: 0 `display.direct`, 1 `camera`, 2 `bluetooth`, 3 `microphone`, 4 `internet` (OS 0.9.2). An unknown bit makes the package invalid. Effective = requested & granted; a call without its permission fails, the app still starts.
- **Entry**: `int app_main(const SysApi *api, const char *launch_uri)`; URI is `""` from the menu, cut at 256 bytes. Exit = return.
- **`SysApi`**: `abi_version, size, ctx, fns...`; append-only, `ctx` is the first argument. Check `size` before a later entry.
- **Arena** `[UPDATED_FROM_CODE]`: code, data, BSS from its start. The free tail may hold the second frame buffer. No separate heap or stack: the app runs on the caller's stack. `soc:sc6531e`: arena 2 MiB, about 1.4 MiB in a build tried from RAM; stack 128 KiB.
- **Index** `/.losos/cache/MENU.IDX`: 32-byte head (`MIX1`) + 160 bytes per app, menu order, then the extensions; 36 tiles in memory. Rebuilt when `/.losos/apps` or the firmware changes. Without it every package is opened to find the extensions.
- **Install without the store**: Files opens a `.cvr` and calls `package_install`: the package is moved to the others under a name made of its CRC, older ones of the same id go, the same or a newer version is refused. No signature is asked for.
- **Remove**: from the options of a tile or in Caviar, one page (`os/shell/src/uninstall.rs`): every version of the id goes, and its permission. The data (`/.losos/data/<app>`) goes only if the box is marked, after a second question. No app is inside the firmware any more (`BUNDLED` in the Makefile and `build.rs` can name some).
- **Duplicate ids** `[UPDATED_FROM_CODE]`: newest version, then the firmware copy, then the smallest file name.

## Entrypoints & Refs

- Format, CRC, resources, permission names -> `os/abi/src/header.rs` (`Header::parse`, `Header::layout`, `Layout::spread`, `Meta::parse`, `find_resource`, `perm`)
- Extensions -> `os/kernel/src/ext.rs` (`Extensions::scan`, `load_engine`, `call_engine`), `os/abi/src/ext.rs`; sources in `ext/`, `make exts`
- Loader -> `os/kernel/src/loader.rs` (`run_app`, `load`, `relocate`)
- System API -> `os/abi/src/sysapi.rs`; wrapper -> `os/sdk/src/lib.rs`
- Scan and index -> `os/appmgr/src/lib.rs`
- Permission question; answers for 32 apps are kept with the settings (`Grants`) -> `os/shell/src/runner.rs` (`permission_check`)
- Software LZMA -> `os/lzma/src/lib.rs` (`unpack`)
- `soc:sc6531e` LZMA and caches -> `os/platform/sc6531/src/lzma.rs`, `os/platform/sc6531/src/cpu.rs` (`sync_code`)
- Packer -> `tools/mkapp/src/lib.rs`, `tools/mkapp/src/elf.rs`
- Tests -> `os/appmgr/tests/index.rs`, `os/lzma/tests/round.rs`, `tools/mkapp/tests/metadata.rs`, `tools/sim/tests/e2e.rs`

## Hard Constraints

- Validate header, metadata, layout and `code+data+bss <= arena` before writing to the arena.
- Packed bytes (at the arena end) and the body (at its start) must fit together, both on 32-byte boundaries. The packer checks this, and image + BSS, against 2 MiB, not against the smaller trial arena. OS before 0.9.0 has 1 MiB and answers `TooBig`: a larger app needs `"min_os": "0.9.0"`.
- A hardware error, wrong length or wrong CRC falls back to software; a second failure is `LoadError::Damaged`.
- Clean the D-cache and invalidate the I-cache over the image before the jump. `soc:sc6531e`
- LZMA block: source, destination and output room on 32-byte boundaries, first byte `0x5a`; clean the source and flush the destination first; reset the block after a failure. `soc:sc6531e`
- Relocation offsets: 4-aligned, inside code+data; checked while applied.
- CRC does not cover relocations or resources. The loader checks neither the signature nor `min_os`; the store does.
- `Deny` is not remembered. If `PERMS.DAT` is full (32 apps) or unwritable, `Allow` holds for one launch.
- After an app returns the OS cancels its Bluetooth send and closes camera, microphone, radio and audio.
- A hung app cannot be stopped.
- `mkapp`: unknown JSON keys, ids `0xFFF0..=0xFFFF` in `resources` and other relocation types are errors.

## Open Hypotheses

- Packed apps start on the phone: service menu > LZMA unpacker shows no `WRONG` or `BEYOND`, then every `.cvr` opens. `soc:sc6531e`
- Intents are a plan: `schemes` are parsed, but `intent_open`, `resource_read`, `resource_size` and the error codes do not exist. Done when they are in `sysapi.rs` with a simulator test. `soc:all`
