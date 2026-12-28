---
source_path: docs/need_improve/STORE.md
source_rev: 2bfb851
status: active
canon_ref: docs/canon.ai.md
---

# Caviar store

## Scope & Layer

- `OS_CORE`: list, resumable install, signature check, shell pages. Independent of the SoC.
- `OS_HW_BRIDGE`: `Platform::http_*`; on `soc:sc6531e` HTTPS over GPRS, in the simulator plain HTTP.

## Contracts

`soc:all` unless marked.

- **List** (`en.txt`, `uk.txt`; other languages use `en.txt`): `CAVIAR 2 <CRC-32 of icons.bin, hex>`, rows, `end\n`. Tab-separated: `id version min_os size permissions(hex) kind category languages displays shots author name about`; extra columns are skipped, a row of an unknown kind too. One bad row, a duplicate id or a missing `end` rejects the whole list. Languages like `en,uk`, displays like `240x320,128x160`, both may be empty.
- **Version 1** (`CAVIAR 1`, no columns between permissions and name) stays in the root of the repository for OS before 0.9.3; version 2 is in the folder `2/`.
- **Limits**: 46 entries, list 12 KiB, 4 pictures each, id and name 1..=47 bytes, id `[a-z0-9._-]` (it goes into the URL).
- **`icons.bin`**: 24x24 icons in list order, one LZMA stream; the CRC covers the packed bytes.
- **Pictures**: `media/<id>-<version>.bin` = 48x48 icon and thumbnails of 120x160, `media/<id>-<version>-<n>.bin` = picture n, 240x320 RGB565; each one LZMA stream, unsigned (only shown). Fetched when the page or the picture is open, kept in `/.losos/cache/store/<CRC>.MED` and `.S<n>` until the list loses the version. Unpacked in the idle arena.
- Apps and extensions go to `/.losos/apps`; the kind in the package must be that of the list.
- **Display**: an entry that names displays, but not this one, cannot be installed.
- **Package**: `apps/<id>-<version>.cvr`. The last 64 bytes are Ed25519 (`verify_strict`) over SHA-256(`"caviar app 1\0"` + all bytes before the signature). Either key in `os/store/keys` is valid.
- **Trust**: the list is unsigned; HTTPS protects it in transit. Package id, version, permissions and size must match the list, then the signature is checked.
- **HTTP**: `http_poll` never blocks; `End` and `Failed` end the download. A resume needs `206` with the matching `Content-Range`. No redirects, no chunked bodies; `Content-Length` is required.
- **HTTPS** `soc:sc6531e`: TLS 1.3 only, 15 built-in roots, host name <= 64 bytes, port 443. One download at a time; its ~30 KB live in the camera frame buffer.

## Entrypoints & Refs

- List parser -> `os/store/src/list.rs` (`List::parse`, `Entry::fits`)
- Pictures -> `os/store/src/media.rs`; `mkapp store` makes them from `"shots"` in `metadata.json`
- Install state machine -> `os/store/src/job.rs` (`Job::step`, `Job::replace`, `clean`)
- Pages (tabs by category, app, pictures), status of the list and pump -> `os/shell/src/caviar.rs` (`Tab`, `Status`, `serve`), called from `os/shell/src/runner.rs`
- HAL seam -> `os/hal/src/lib.rs` (`http_get`, `http_poll`, `http_stop`, `tell_time`)
- `soc:sc6531e` transport -> `os/platform/sc6531/src/net.rs` (`Load`), `os/https`
- Device URL and keys -> `vendor/ergo/e281/src/main.rs` (`store:`)
- Repository builder and local server -> `tools/mkapp/src/store.rs`
- Tests -> `os/store/tests/install.rs`, `tools/sim/tests/store.rs`

## Hard Constraints

- Cargo feature `store` is not a default. `make fw` enables it; `make fw-emu` and `make fw-debug` do not, so those images have no Caviar.
- Work runs only while a Caviar page is open. Back, End or a call stops it.
- Only packages resume (`/.losos/cache/parts/<CRC>.PRT`, CRC of id + version + size). The list and icons restart from byte 0.
- A damaged package is deleted; after a network failure the `.PRT` stays. Unlisted `.PRT` files are removed after a good list load.
- `replace` removes the target before the rename: after power loss the old version, the new one or the whole `.PRT` remains. Keep that order.
- Never open the camera and keep a download: they share memory; `camera_open` stops it. `soc:sc6531e`
- Without a known wall-clock time HTTPS fails with `Date`. `soc:sc6531e`
- `min_os` above the system or an unknown permission bit blocks installation.
- Only card packages can be deleted; app data stays. For one id the newest version wins, on a tie the firmware copy.
- Changed app contents need a new version; `mkapp store` only warns.
- Private keys stay outside the repository (`CAVIAR_KEY`, default `~/.config/caviar/main.pem`). `mkapp store` refuses a key the firmware does not know.
- Packages copied to the card by hand are not signature-checked.

## Open Hypotheses

- Resume after a break over GPRS on the phone: break an install midway, reopen, compare the installed file. `soc:sc6531e`
- A freshly installed app gets its tile on the phone (`os/fat` rename fix): install, then open the menu. `soc:sc6531e`
- Time to connect: `tools/e281 run net` prints when the last four connections got where, and our own work. Emulator with a model of the instruction cache: RSA chains 0.3 s, each P-384 signature 0.3 s more (13 s with the unrolled arithmetic of the original crate, see `os/https/p384`). Not measured on the phone. `soc:sc6531e`
- A connection reuses the stay in the packet network for 45 min (`KEPT` in `dsp/packet.rs`). Check that the network still knows it: `net` says "kept stay", and `way open` follows within seconds. `soc:sc6531e`
