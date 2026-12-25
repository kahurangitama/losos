# Caviar v1: the LOSOS' app format

Status: DRAFT, supersedes the SCAP `.app` format (`os/abi/src/header.rs`) once implemented.
Extension `.cvr`, directory `/apps/*.cvr`. Little-endian, fixed-width fields. Target ARM926EJ-S (ARMv5TE, Thumb-1 + ARM, soft float).
Non-goals for v1: dynamic linking, multitasking, sandboxing (apps are trusted native code).

## 1. Package layout

    [0, 32)               Header
    [32, 32+M)            Metadata            (M = metadata_size, first u16 of the metadata)
    [P, P+12+8*H)         Packing section     (P = 32+M)
    [E, E+stored)         Executable: code then data, linked PIE at address 0; packed
    [R, R+4*N)            Relocation table: N u32 offsets into the executable; loader adds the load base
    [S, end)              Resources           (present iff flags bit 0; end = total, or total-64 with bit 3)
    [total-64, total)     Signature           (present iff flags bit 3)

All sections are implied by sizes; there are no section offsets. `total_size` MUST equal the file size.

### Signature

Ed25519 (`verify_strict`) over the SHA-256 of `"caviar app 1\0"` followed by every byte of the file before the signature, so it is
made last, over the finished package. Only the store checks it (`os/store`); an app copied to the card starts with or without one.

### Packing section

    u32 stored            bytes of the executable in the file
    u32 crc               CRC-32 (the zip one) of the body
    u32 H                 number of holes (0..=32)
    H * { u32 at; u32 len }

A hole is a run of zeros that the file leaves out: "`len` zero bytes at `at` of the executable". Holes are multiples of 4, not
empty, ascending, do not overlap and lie inside code+data. The body is the executable without its holes. Flag bit 1 is set exactly
when H > 0. The body is always stored as LZMA in the chip's variant (`docs/LZMA_HW.md`), and flag bit 2 is always set: the system
refuses files without it, so apps made before packing must be made anew. Simulator packages have no executable and no packing section. `code_size` and `data_size` always describe the unpacked executable. Relocations and resources
are never packed, so icons are read straight from the file.

## 2. Header (32 bytes) - implemented in `os/abi/src/header.rs`

| Off | Size | Field |
|-----|------|-------|
| 0  | 4 | magic `CAVR` |
| 4  | 1 | format version = 1. Version 1 == System API v1 (no separate API version field; an API break bumps this) |
| 5  | 1 | flags: bit0 resources present; bit1 holes; bit2 LZMA, always set; bit3 signed; bit7 simulator-native (host simulator only, then never bits 1-2); others MUST be 0. An OS older than bits 1-3 refuses such a file |
| 6  | 2 | header_size = 32 |
| 8  | 4 | total_size (== file size) |
| 12 | 4 | entry_offset: relative to start of executable, inside code; bit 0 set = Thumb |
| 16 | 4 | code_size (multiple of 4) |
| 20 | 4 | data_size (initialized data, multiple of 4) |
| 24 | 4 | bss_size |
| 28 | 4 | reloc_count |

Loader validation, before any RAM is touched: magic, version, header_size, flags, `total_size == file size`
(probed with two 1-byte reads), code/data multiples of 4, entry inside code, checked arithmetic for all section
offsets, sections fit `total_size`, resources flag agrees with the layout (no hidden trailing bytes), metadata valid,
`code+data+bss <= arena`. Each relocation offset is checked while applying (4-aligned, inside the image).

## 3. Metadata

    u16 metadata_size     (includes these 7 bytes; <= 512)
    u8  id_len            (1..=47)
    u8  name_len          (1..=47)
    u8  vendor_len        (0..=47)
    u8  scheme_count      (0..=8)
    u8  flags             (bit0: a u32 permission mask follows the scheme list; bit1: versions; others MUST be 0)
    id, name, vendor      UTF-8, not NUL-terminated
    scheme_count * { u8 len (1..=16); lowercase ASCII bytes }   // intent schemes this app handles
    [u32 permissions]     (iff flags bit0; little endian; bits the OS does not know make the package invalid)
    [u32 version; u32 min_os]   (iff flags bit1; major << 24 | minor << 16 | patch; 0 = not stated)

### Permissions

An app asks for serious abilities in its metadata; it gets them only if the user agrees. The shell shows a question before
the first launch (and whenever the app asks for more than was agreed); *Allow* is remembered in `/saves/PERMS.DAT`
(keyed by a hash of the app id), *Deny* is not (it is asked again next time). The app is started either way: a call that
needs a permission it does not hold fails (for example returns null), so an app must keep a fallback.

| bit | name | what it allows |
|---|---|---|
| 0 | `display.direct` | `display_direct`: write pixels straight into the next frame (saves a copy; no clipping by the OS beyond the screen bounds) |
| 1 | `camera` | `camera_open`, `camera_frame`: use the camera |
| 2 | `bluetooth` | `bt_send`: send files to the paired device |

In `metadata.json`: `"permissions": ["display.direct"]`.

- id charset `[a-z0-9._-]`. Scheme charset `[a-z0-9+.-]`. Name/vendor: no control characters.
- Duplicate id across files: the newest version wins (the first file in directory order if equal), the rest are rejected.
- Intent priority: if several apps claim a scheme, the lexicographically smallest app id wins.

## 4. Executable and memory

Executable = code then data, copied to the start of the app arena, then relocated in place. BSS follows data
(zeroed by the loader), then heap, then stack (sizes are OS policy). Apps are linked `-pie` at address 0; only
`R_ARM_RELATIVE` relocations are accepted (decision: relocations kept, no fixed load address).
A packed executable is read to the end of the arena, unpacked to its start (by the chip; in software if the chip fails or the
CRC does not match), checked against the CRC, then its pieces move to their places and the holes are zeroed. A CRC mismatch in the
end is an error, the app does not start. Packed bytes and body must fit the arena together; the packer checks this.
After copying the loader MUST clean the D-cache and invalidate the I-cache over the image before jumping.
Toolchain: `-march=armv5te`, soft-float, Thumb optional per function (Thumb-1 only), AAPCS, no libc (compiler builtins linked statically).

## 5. Entry, lifecycle, System API

    int app_main(const SysApi *api, const char *launch_uri);   // uri = NUL-terminated, "" when launched from the menu

Model: the app owns its main loop and blocks in `api->poll_event(ev, timeout_ms)` (already the SCAP ABI).
Exit = return from `app_main`; the return value is the exit code. The OS sends `EV_QUIT` (End key / low memory / a
pending intent); the app should return promptly. Cooperative only: a hung app cannot be killed until a watchdog exists (todo).

Why this model (vs. OS callbacks): no second entry point or header field, the app keeps state in plain locals, the OS can
idle the CPU inside `poll_event`, and the existing apps already work this way. Cost: a misbehaving app can starve the OS.

`SysApi` keeps the current shape: `{ abi_version, size, ctx, fns... }`, `ctx` first argument of every call, append-only,
callers check `size` before using later entries. Additions needed for this spec: `intent_open`, `resource_read`
(`id, offset, buf, len`), `resource_size(id)`. `intent_open(uri)` returns an error code, or does not return control to
the caller's logic on success (the OS queues the target, sends EV_QUIT to the caller, and launches the target after
the caller returns). An app opening an intent that resolves to itself gets `ERR_SELF`. Pointers are never shared between apps.

## 6. Resources (optional)

Directory header `{u16 count; u16 entry_size = 12}`, then entries `{u16 id; u8 type; u8 flags = 0; u32 offset; u32 size}`,
offsets relative to the start of the resource section, ids unique and sorted ascending (binary search). Types: 1 bitmap,
2 audio, 3 font, 4 binary, 5 text. Each entry must lie within the section; the directory is validated on first access.
Reserved ids `0xFFF0..=0xFFFF` are icons, type 1 (bitmap). An app that ships icons ships both sizes, each one
square, row-major: `side * side` RGB565 pixels (little-endian), then `side * side` alpha bytes (LVGL's `RGB565A8`):

| id | side | bytes |
|----|------|-------|
| `0xFFF0` | 24 | 1728 |
| `0xFFF1` | 48 | 6912 |

The icon has its own shape: the artwork is drawn on a transparent background with soft (anti-aliased) edges and may
carry a shadow, and the shell blends it over the wallpaper. Alpha 0 means "not drawn"; the shell does **not** clip or
mask the icon (no rounded corners are added), so an app that wants a tile ships one in the picture. There is no colour
key (`0xF81F` is an ordinary colour). The colour under a pixel with alpha 0 is ignored (`mkapp` stores 0). The shell never scales an icon: each layout asks for the side it draws (3x4 grid 48, list 24).
The launcher reads the icons it needs from the package on demand, without loading code. A package with only one of
the two is treated as having none. An app without icons shows a letter on a coloured tile. Launcher entries
that are part of the OS (Phone, Contacts, Messages, Settings) are drawn by the shell; everything that depends on
hardware, such as a camera, is an app and ships its own icons.
A package with no resources at all has flag bit 0 clear and no resource section.

## 7. Intents

URI = `scheme ":" action ["?" key=value {"&" key=value}]`. Scheme and action are case-insensitive and normalised to
lowercase; keys and values are case-sensitive and percent-decoded after splitting. Max URI length 256 bytes.
Malformed URI (bad `%XX`, empty scheme, over length, control chars) => `ERR_BAD_URI`; no handler => `ERR_NO_HANDLER`.
The target reads the URI via the `launch_uri` argument.

## 8. Discovery and loading

Discovery: for each `/apps/*.cvr` read header + metadata (+ icon if flagged), validate, register {file, id, name, icon,
schemes}; never load code. Loading follows section 2's validation, allocates, copies, zeroes BSS, syncs caches, calls `app_main`.
The list is kept in `/apps/MENU.IDX` in the order of the menu, 160 bytes an app; memory holds the page on show and its neighbours (36 tiles).
It is a cache: made again when the files in `/apps` changed, and then only new and changed packages are read. Room to make it: about 3,200 apps.
Without a writable card the menu has at most 36 tiles.

Some apps are in the firmware itself (`BUNDLED` in the `Makefile`; now Files): the same package, read from flash, so they work without a card.
Of several packages with one id the newest is used, and of equal ones the one in the firmware.
States: NOT_LOADED -> LOADING -> RUNNING -> EXITING -> NOT_LOADED.

## 9. caviar-pack (host tool, replaces `tools/mkapp`)

Input: PIE ELF + the app's `apps/<app>/metadata.json`.
Rejects relocations other than `R_ARM_RELATIVE`, unaligned sizes or entry outside code. Prints: code/data/bss/resource/total sizes,
required RAM, arch, format version, load address, and what packing left in the file. Packing is automatic:
holes from 256 zero bytes (the 32 longest), the rest as LZMA. Re-parses its own output with the loader's validator.

### metadata.json

    {
      "id": "com.sc6531e.calculator",   // required
      "name": "Calculator",             // required
      "vendor": "sc6531e",              // optional
      "schemes": ["calc"],              // optional, intent schemes handled
      "icons": "icons",                 // optional, directory with 24.png and 48.png: exact sizes, RGBA
      "resources": [ { "id": 1, "type": "binary", "file": "data.bin" } ]   // optional; types bitmap|audio|font|binary|text
    }

Unknown keys are errors (typo protection). Relative paths are relative to the JSON file. Usage:
`mkapp elf --meta apps/calculator/metadata.json calculator.elf -o calculator.cvr`.

## 9a. File names on the card

The device FAT reader sees 8.3 names only. `.cvr` already is a three-letter extension, so `name.cvr` is `NAME.CVR`;
`mkapp image` truncates a longer base name to 8 characters.

## 10. Status and open items

Implemented: header/metadata/resource-directory parsing and validation (+ unit tests), loader, appmgr scanning
(`/apps/*.cvr`, duplicate ids, icon resource), `metadata.json` per app, the two icon sizes (RGB565 + alpha), `mkapp` packaging with self-check and size report, `launch_uri` passed
as the second entry argument (empty for menu launches), simulator end-to-end tests.

Not yet implemented:
1. `intent_open`, intent resolution via metadata schemes, resource System API calls, `launch_uri` helper in `sc-sdk`.
2. Renaming `mkapp` to `caviar-pack`.
3. Packed apps start in the emulator, with its model of the LZMA block and with the software fallback; not run on the phone yet.
4. CRC-32 covers the executable only, not relocations and resources.
