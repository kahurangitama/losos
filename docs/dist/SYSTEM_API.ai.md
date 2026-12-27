---
source_path: docs/SYSTEM_API.md
source_rev: adff85a (plus uncommitted working-tree text)
status: active
canon_ref: docs/canon.ai.md
---

# System API: what an app may call

## Scope & Layer

- `OS_CORE`: ABI tables, SDK wrapper, kernel shims, app life cycle. Independent of the SoC.
- `OS_HW_BRIDGE`: sound, microphone, camera, radio, Bluetooth and JPEG calls go to `Platform`; `soc:sc6531e` implements them.
- Package format, loading and permission storage: `docs/dist/CAVIAR.ai.md`. This file covers the calls only.

## Contracts

`soc:all` unless marked.

- **Entry**: `extern "C" fn app_main(api: *const SysApi, launch_uri: *const u8) -> i32`; the one-argument form also works. Return = exit.
- **`SysApi`**: `repr(C) {u16 abi_version, u16 size, *mut ctx, fns...}`, 55 functions. `ABI_VERSION = 1`, exact match. `ctx` is the first argument. The first seven functions need no check; every later one needs `size` to cover it.
- **`UiApi`**: separate append-only table, starts with `u32 size`, no `ctx`. Null if the firmware has no toolkit.
- **Results**: mostly `>= 0` success, `< 0` failure. Exceptions: `camera_open`, `radio_*`, `input_select` return 1 or 0 (0 = failed).
- **Strings**: pointer + length, UTF-8, no NUL (except `launch_uri`). Pointers live for the call only, except `UiApi::image` pixels, which must outlive the object.
- **Memory** `[UPDATED_FROM_CODE]`: image + BSS in the arena, no heap, runs on the OS stack. `soc:sc6531e`: arena 2 MiB, stack 128 KiB; tried from RAM about 1.4 MiB. `mkapp` refuses image + BSS above 2 MiB.

**Events** `{u16 kind, u16 key, u32 arg}` from `poll_event(timeout_ms)`: 0 = poll, `u32::MAX` = forever.

| Kind | Meaning |
|---|---|
| 1, 2 `EV_KEY_DOWN/UP` | No key repeat. The key that lights a dark screen is swallowed |
| 4 `EV_QUIT` `[UPDATED_FROM_CODE]` | End pressed **or an incoming phone call**: save and return at once |
| 5 `EV_MEDIA` | Bluetooth headphone button, keys 32..36, no release |
| 0, 3 | Never sent; ignore unknown kinds |

Keys: 1-4 up/down/left/right, 5 OK, 6/7 soft left/right, 8 Call, 9 End, 10 `*`, 11 `#`, 12/13 `EXT_A/B` (E281: FM/Camera), 16-25 digits.

**Calls**

| Group | Permission | Contract |
|---|---|---|
| `fill_rect`, `draw_text`, `blit` | - | RGB565, clipped, sent on `poll_event`. Text is UTF-8 `[UPDATED_FROM_CODE]`, 8 px cells, 12 rows |
| `display_direct`, `_end` | `display.direct` | Pointer into the next frame + stride in pixels; null = use `blit` |
| `ui` | - | Native `sc_nui` widgets `[UPDATED_FROM_CODE]`, 272 nodes shared with the OS; when full, new objects silently do not appear |
| `file_read`, `dir_each`, `dir_list*`, `dir_entry` | - | Absolute path, no `..` component. `dir_each` is one pass; the others search from the start |
| `file_write`, `file_remove`, `dir_make` | - | SD card only. New names are 8.3 ASCII; the parent folder must exist |
| `file_append`, `file_patch` | - | Existing file only `[UPDATED_FROM_CODE]`; `patch` does not grow it |
| `file_rename` | - | Same folder, long name; fails if taken. A new name that is not plain 8.3 keeps the old short name |
| `audio_*` | - | Mono s16, 9 rates 8000..48000, never blocks. Volume 0..255 is relative to `system_volume` (0..8, shared, remembered) |
| `mic_*` | `microphone` | 8/12/16/24/32/48 kHz; buffer >= 512 samples. Closes playback, and playback closes it |
| `camera_open/frame/close` | `camera` | `w`, `h` even, at most the sensor size; `frame` 0 = none yet |
| `camera_film` | `camera` | JPEG of the whole 240x320 picture; `out` 256-aligned, 16 KiB..1 MiB, last 8 KiB are work space |
| `radio_*` | - | 87500..108000 kHz, volume 0..10, starts silent |
| `picture_load`, `film_frame` | - | Hardware JPEG, 64 KiB work; `picture_load` up to 1024x1024. `< 0` = decode it yourself |
| `bt_send*` | `bluetooth` | `size` must equal the file size. Moves only inside `poll_event`; cancelled on exit |
| `net_get/poll/stop/step` | `internet` | One text page over `https://` (TLS 1.3 only) or, since OS 0.9.5, `http://`, where nothing is encrypted or proved and the app must say so; moves on only in `net_poll`; codes `net::*`. `MOVED`: the bytes were the new address. `net_step`: what it waits for, `STEP_*`. The OS never switches the mobile network on; closed by the camera and at exit |
| `language` | - | Code of the language to speak, 4 bytes in a u32, first letter lowest; one of the package's `languages` if it lists any. OS 0.9.2 |
| `file_move` | - | File or folder to another path, which names it too; the data is not copied, nothing is replaced. OS 0.9.4 |
| `package_install` | - | Moves a `.cvr` to the installed ones (`CAVIAR.ai.md`); the kind, or `install::*`. OS 0.9.4 |
| `net_picture` | `internet` | Like `net_get` for JPEG, PNG, BMP and icons (not SVG); then `net_poll`. OS 0.9.5 |
| `UiApi::text_size` | - | Width and line height of a text at the size the user chose, `h << 16 \| w`. OS 0.9.5 |
| `mixer_level` | - | The level of all programs, 0..=16, 2 dB a step; `system_volume` is the same in the eight steps of older systems. OS 0.9.6 |
| `secure_open/send/recv` | `internet` | A TLS 1.3 connection both ways to a server that has proved its name, for protocols that take turns (mail). One connection or download at a time, `net_stop` drops it. `recv` only when the server is to speak: until then nothing more goes out. OS 0.9.7 |
| `secret_seal/open` | - | AES-256-GCM for a secret on the card; the key is in the settings of the phone and never leaves it, the id of the app is part of the proof. Lost with a reset of the settings and in a trial from RAM. OS 0.9.7 |
| `synth_*` | - | Music and effects from MIDI files, made by the synthesizer extension: `SYNTH.ai.md`. OS 0.9.6 |
| all paths | - | `/saves/*` and the old settings files lead into `/.losos/data`; `/.losos` itself is refused, and names with a leading dot are not listed (`CARD.ai.md`) |
| `input_*` | - | Layouts and T9; `input_select` changes the layout of the whole phone |

`bt_send` codes: `DONE` 101, `NO_SERVICE` -2, `REFUSED` -5, `DENIED` -101, `UNSUPPORTED` -102, `OFF` -103, `NOT_PAIRED` -104, `BUSY` -105, `BAD_FILE` -106, `IDLE` -107.

## Entrypoints & Refs

- `SysApi`, `UiApi`, event, key and result codes -> `os/abi/src/sysapi.rs`; `ABI_VERSION` -> `os/abi/src/lib.rs`
- `Sys`, wrappers and `size` checks -> `os/sdk/src/lib.rs`; `Ui`, `Obj` -> `os/sdk/src/ui.rs`
- `make_api`, shims, permission checks, `safe_path` -> `os/kernel/src/shims.rs`
- `next_event` -> `os/kernel/src/lib.rs`; launch and cleanup -> `os/kernel/src/loader.rs`
- Widgets behind `UiApi` -> `os/shell/src/appui.rs`, `os/nui/src/tree.rs`
- File writes -> `os/fat/src/write.rs` (`append_at`, `patch_at`, `rename_at`)
- `soc:sc6531e` devices -> `os/platform/sc6531/src/periph.rs`
- Second full `SysApi` table (test stub) -> `apps/gb/src/lib.rs` (`api`)
- Smallest app -> `apps/keys`; host device -> `tools/sim/src/lib.rs`

## Hard Constraints

- Append to the end of `SysApi`/`UiApi` only. Never reorder, remove or change a signature within ABI version 1.
- A new call needs: the ABI field, the shim in `make_api`, an SDK wrapper with a `size` check, and the stub table in `apps/gb`.
- Call `poll_event` regularly, also in long work (`poll_event(0)`). Drawing, Bluetooth, End and incoming calls are served only there; a hung app cannot be stopped.
- Create a file with `write_file` before `append_file`. The simulator creates it silently, the phone returns an error.
- Large buffers go into statics: the stack is shared with OS code under the calls.
- On target a panic never returns to the OS. `Obj::image` panics if the slice is too short.
- Camera and HTTP share a buffer: `camera_open` stops a download. `soc:sc6531e` `[CANON_MATCH]`
- `audio_open` plays through connected Bluetooth headphones, otherwise the speaker path; the app cannot choose. `soc:sc6531e`
- Permissions are consent, not a sandbox: an app runs in the CPU mode of the OS and can reach all memory and registers. Radio and files have none.

## Open Hypotheses

- `[DRIFT]` `file_append`: the ABI comment says "created if missing", `os/fat` returns `NotFound`. Closed when code, comment and simulator agree. `soc:all`
- Hung app: only `poll_event` is known to feed the watchdog, so a reset is possible. Check: an app with an endless loop on the phone. `soc:sc6531e`
- Not in the table: `intent_open`, `resource_read`, network, phone calls, SMS, vibration, alarms, battery level. `launch_uri` is `""` from the menu.
