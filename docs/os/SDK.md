# System API Spec (`sc-sdk`)

- **Target**: native ARM `.cvr` apps in `/apps`, Rust `#![no_std]` against `sc-sdk` (`os/sdk`), no direct HW/kernel/driver access.
- **Refs**: [Caviar App Format](CAVIAR.md), [Audio API](AUDIO.md), [UX Guidelines](UX.md).

## 1. Quick Start

```rust
#![no_std]
use sc_sdk::*;

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, rgb(0, 0, 0));
    sys.text(8, 8, "Hello", rgb(255, 255, 255), rgb(0, 0, 0));
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_QUIT { break; }
    }
    0
}
```

* [ ] Layout: `Cargo.toml` (`sc-sdk` only, `[features] device = []`, `[[bin]]` requiring `device`), `build.rs` (`-pie --no-dynamic-linker -N -z norelro -e app_main`), `metadata.json` (`id`: `[a-z0-9._-]`, 1..47 chars, unique; `name`: 1..47 chars; `vendor`; `icons`; no unknown keys), `icons/` (optional `24.png`, `48.png` RGBA), `src/lib.rs` (rlib), `src/bin/<name>.rs` (`#![no_std] #![no_main] extern crate ...`).
* [ ] Build/run: add to workspace `Cargo.toml` + `Makefile` `APPS`/`FAST_APPS`; `make apps`, `make sdimg`, `make emu`; card `/apps/*.cvr` (8.3 `.SEX` alias accepted). Fast loop: `make sim`, `make test`.

## 2. Program Model

* [ ] Single foreground app, cooperative; `poll_event` idles CPU and drives display; no threads, callbacks, watchdog, or allocator.
* [ ] Memory: 1 MiB arena (image+data+bss); 32 KiB shared OS stack (64 KiB in one build); PIE `-pie` @0.
* [ ] Panics spin forever; avoid `unwrap`, log via `sys.log`.
* [ ] Entry: `extern "C" fn app_main(api: *const SysApi, launch_uri: *const u8) -> i32` (1-arg form valid).
* [ ] Exit stops audio and frees `Ui` objects; files persist. Check `Sys::from_raw(api)` first.

## 3. Events & Keys

* [ ] `poll_event(timeout_ms: u32) -> Option<Event>` (`0` non-blocking, `u32::MAX` block, timeout `None` = only timer).
* [ ] `EV_KEY_DOWN`, `EV_KEY_UP`, `EV_QUIT` (End; save and exit promptly), `EV_MEDIA` (`MEDIA_PLAY`..`MEDIA_PREV` 32..36, no release), `EV_NONE`/`EV_TIMER` (unused).
* [ ] No OS key repeat; wake key swallowed when backlight off.
* [ ] Keys (`sc_sdk::key`): `UP`..`RIGHT` 1..4, `OK` 5, `SOFT_L`/`SOFT_R` 6..7, `CALL` 8, `END` 9 (`EV_QUIT`), `STAR`/`POUND` 10..11, `EXT_A`/`EXT_B` 12..13 (E281: FM/Camera), `DIGIT0 + n` 16..25.

## 4. Drawing

* [ ] 240x320 RGB565, top-left origin, OS-buffered.
* [ ] API: `rgb(r,g,b)->u16`, `fill_rect`, `text` (11 px system font, UTF-8, 8 px cell step, 12 px height; ASCII-only in `Sys::text`), `blit`, `screen()->ScreenInfo`, `fmt_u32`.
* [ ] Direct display: permission `display.direct`; `sys.display_direct(0, y, 240, rows, |p, stride| ...)` with `blit` fallback.

## 5. Widget Toolkit (`Ui`, Experimental)

* [ ] `sys.ui() -> Option<Ui>` (LVGL-backed); `0xRRGGBB`, UTF-8; invalid after ancestor `clear()` or exit.
* [ ] `Ui`: `screen()->Obj`, `page(title,left,right)->Obj`, `wall_seconds()`, `wall_time()`.
* [ ] `Obj`: `clear`, `rect`, `fill`/`fill_opa`, `gradient`, `border`, `label` (`S12`..`S48`, `LEFT`/`CENTER`/`RIGHT`), `set_text`, `ellipsis`, `scrollable`/`scroll_to`, `status_bar`, `image` (pixels must outlive object; max 64 LVGL), `resize`/`set_pos`.

## 6. Files

* [ ] FAT32 SD root (`/`), UTF-8 paths, no `..`, internal volume read-only, card removable.
* [ ] Read: `read_file(path, offset, buf) -> Option<usize>` (chunk >=4 KiB).
* [ ] List: `dir_each` (preferred), `dir_list_long` (256B buf), `dir_list`, `dir_entry`; unsorted, no `.`/`..`, no NUL.
* [ ] Write: `make_dir`, `write_file` (replace, 8.3 ASCII for new files), `remove_file`, `append_file`, `patch_file`, `rename_file` (long name; short alias remains), `card_space`. Create first new file before `mic_open` (~0.6 s mount cost).
* [ ] Bluetooth (`bluetooth` perm): `bt_send`, `bt_send_status`, `bt_send_cancel` (active only in `poll_event`; handle `OFF`/`NOT_PAIRED`).
* [ ] Text input: `input_open`, `input_key` (`UNUSED`, `NO_WORD`), `input_name`, `input_select`, `input_state`.

## 7. Audio, Mic, Camera

* [ ] Audio: mono i16 PCM, non-blocking push. `audio_open` (8000..48000 Hz), `system_volume` (0..=8, 0=read), `audio_volume` (0..255), `audio_write`, `audio_space`, `audio_close`.
* [ ] Mic (`microphone` perm): `mic_open(rate, gain)` (8/12/16/24/32/48 kHz; closes speaker), `mic_read` (poll >=4 Hz, >=512 buf), `mic_close`.
* [ ] Film (`camera` perm): `camera_film(view, quality, out)` (JPEG, aligned 256, 16 KiB..1 MiB, last 8 KiB scratch).

## 8. Time

* [ ] `millis() -> u32` (wraps ~49.7 d; use `wrapping_sub`).
* [ ] `ui.wall_time()` / `wall_seconds()` (local since 2000-01-01, minute resolution, `second == 0`, no TZ/DST/set/alarm).

## 9. Compatibility

* [ ] `SysApi` append-only; check `size` for raw calls past first 7 fields.
* [ ] Guards: `has_extended_api()`, `has_audio()`, `ui()`; wrappers degrade silently.

## 10. Limits & Gotchas

* [ ] 240x320 RGB565; 1 MiB arena; 32 KiB shared stack; 32 apps; 1..47 B id/name; UART0/stdout log (`sys.log`).
* [ ] Static large buffers; `checked_`/`saturating_` math; integer math over `f32`/`f64`; yield `poll_event(0)` for `EV_QUIT`; `FAST_APPS` for ARM/`fast`.

## 11. Unimplemented

* [ ] Telephony/SMS/contacts/network; vibration/output routing/BT profiles; timers/alarms/notifications/background/multi-app; `intent_open`/`resource_read`/`launch_uri`; internal app storage; clock/battery/backlight setters; heap/threads/whole-file huge I/O.

## 12. Raw ABI (`os/abi/src/sysapi.rs`)

* [ ] `typedef int (*AppEntry)(const SysApi *api, const char *launch_uri);`
* [ ] `#[repr(C)] SysApi`: `u16 abi_version; u16 size; void *ctx;` + fn ptrs; pass `ctx` first; verify `abi_version`.
* [ ] UTF-8 `(ptr, len)` (except NUL `launch_uri`); `>= 0` ok, `< 0` err; borrowed args except `UiApi::image`; single-thread pre-return.
* [ ] ARMv5TE, AAPCS, soft-float, Thumb-1, PIE (`R_ARM_RELATIVE` only), no libc.
