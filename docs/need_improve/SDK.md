# Writing apps for the OS: the System API

For app authors. An app is a native ARM program, packaged as a `.cvr` file, that the OS loads from the SD card (`/apps`).
Apps are written in Rust against the `sc-sdk` crate (`os/sdk`). They never touch hardware, the kernel or a driver:
everything goes through the **System API**, a table of C functions the OS hands to the app's entry point.

Related documents: [CAVIAR.md](CAVIAR.md) (package format), [AUDIO.md](AUDIO.md) (sound in depth), [UX.md](UX.md) (look and feel).

- [1. Quick start](#1-quick-start)
- [2. Program model](#2-program-model)
- [3. Events and keys](#3-events-and-keys)
- [4. Drawing](#4-drawing)
- [5. Widget toolkit (`Ui`)](#5-widget-toolkit-ui)
- [6. Files](#6-files)
- [7. Audio](#7-audio)
- [8. Time](#8-time)
- [9. Compatibility rules](#9-compatibility-rules)
- [10. Limits and gotchas](#10-limits-and-gotchas)
- [11. Not available yet](#11-not-available-yet)
- [12. Calling the raw ABI](#12-calling-the-raw-abi)

## 1. Quick start

The smallest app (`apps/keys` is the real one):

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
        if ev.kind == EV_QUIT {
            break;
        }
    }
    0
}
```

### Files of an app

```
apps/hello/
  Cargo.toml        depends on sc-sdk only; [features] device = []; a [[bin]] "hello" needing that feature
  build.rs          link args: -pie --no-dynamic-linker -N -z norelro -e app_main   (copy from apps/keys)
  metadata.json     { "id": "com.example.hello", "name": "Hello", "vendor": "me", "icons": "icons" }
  icons/            optional: 24.png and 48.png, exact sizes, RGBA with the shape of the icon (transparent outside it; the launcher never scales or clips)
  src/lib.rs        app_main and the app logic (an rlib, so the simulator and host tests can use it)
  src/bin/hello.rs  #![no_std] #![no_main] extern crate app_hello;   (the device entry, nothing else)
```

`id` is `[a-z0-9._-]`, 1 to 47 characters, and must be unique on the card. `name` is 1 to 47 characters.
Unknown keys in `metadata.json` are errors.

### Build and run

1. Add `apps/hello` to the workspace `members` in `Cargo.toml`.
2. Add `hello` to `APPS` in the `Makefile` (`FAST_APPS` for ARM-mode, optimised builds such as emulators and decoders).
3. `make apps` builds `build/apps/hello.cvr`. `make sdimg` makes an SD image containing it. `make emu` runs the OS with that card.
4. On a phone: copy `hello.cvr` to `/apps` on the card. The file name becomes an 8.3 alias (`HELLO.SEX`); both extensions are accepted.
   Nothing needs flashing for an app change.

`make sim` and `make test` run apps natively on the host with the simulator device (`tools/sim`), which is the quickest loop for logic and layout.

## 2. Program model

- **One foreground app, cooperative.** The OS calls `app_main` and the app owns the loop. The app blocks in `poll_event`;
  while it waits the OS idles the CPU and drives the display. Return from `app_main` to exit; the return value is the exit code.
- **No threads, no callbacks.** Everything is polled. A hung app cannot be killed (there is no watchdog for apps yet).
- **No allocator.** The OS provides no heap to the app. Use stack and statics (`static mut` or fixed arrays). Decide your buffers at compile time.
- **Memory:** the app image (code + data + bss) is loaded into a 1 MiB arena and must fit in it. The app runs on the OS stack (32 KiB; one firmware build uses 64 KiB), which is shared with the OS code that runs under your calls.
- **Position independent.** Apps are linked `-pie` at address 0 and relocated at load. Use the linker flags from `apps/keys/build.rs`.
- **Panics spin forever** (`sc-sdk` installs the handler on target). Avoid `unwrap` on anything that can fail at run time, and log first (`sys.log`).
- **Entry point.** `extern "C" fn app_main(api: *const SysApi, launch_uri: *const u8) -> i32`. The second argument is the NUL-terminated
  launch URI (`""` when started from the menu). An entry that only declares `api` keeps working.
- **Exit.** The OS stops audio when your app returns. Widgets from the toolkit are deleted too. Files you wrote stay.
- **Start-up check.** Always begin with `Sys::from_raw(api)`: it returns `None` if the ABI version does not match.

## 3. Events and keys

```rust
pub fn poll_event(&self, timeout_ms: u32) -> Option<Event>   // Event { kind, key, arg }
```

`timeout_ms`: `0` polls and returns at once, `u32::MAX` blocks until an event, anything else waits at most that long and then returns `None`.
**`None` after a timeout is the only timer you get**: there is no timer event. Run animation with a short timeout and `millis()`:

```rust
let mut next = sys.millis();
loop {
    let wait = next.wrapping_sub(sys.millis()).min(1000);
    if let Some(ev) = sys.poll_event(wait) { /* handle */ }
    if sys.millis().wrapping_sub(next) < 0x8000_0000 { tick(); draw(); next = next.wrapping_add(33); }
}
```

| `ev.kind` | Meaning |
|---|---|
| `EV_KEY_DOWN` | `ev.key` was pressed |
| `EV_KEY_UP` | `ev.key` was released |
| `EV_QUIT` | The OS wants you to return from `app_main` **promptly**. Sent when End is pressed. Treat it as the user leaving: save and return. |
| `EV_MEDIA` | A button of Bluetooth headphones was pressed: `ev.key` is `MEDIA_PLAY`, `MEDIA_PAUSE`, `MEDIA_STOP`, `MEDIA_NEXT` or `MEDIA_PREV` (32 to 36). There is no release |
| `EV_NONE`, `EV_TIMER` | Not generated today. Ignore unknown kinds. |

The OS does not generate key repeat: a held key gives one `EV_KEY_DOWN` and later one `EV_KEY_UP`. Implement repeat yourself with `millis()` if you need it.
If the backlight was off, the key that woke the screen is swallowed and not delivered.

Key codes (`sc_sdk::key`):

| Constant | Value | Phone key |
|---|---|---|
| `UP` `DOWN` `LEFT` `RIGHT` | 1 to 4 | D-pad |
| `OK` | 5 | Centre of the D-pad |
| `SOFT_L` `SOFT_R` | 6, 7 | Left and right soft keys |
| `CALL` | 8 | Green key |
| `END` | 9 | Red key (arrives as `EV_QUIT`, not as a key event) |
| `STAR` `POUND` | 10, 11 | `*` `#` |
| `EXT_A` `EXT_B` | 12, 13 | Side keys. On the Ergo E281 `EXT_A` is the FM key and `EXT_B` the Camera key |
| `DIGIT0 + n` | 16 to 25 | Digits `0` to `9` |

## 4. Drawing

The screen is **240 x 320**, RGB565, origin top-left. (`sys.screen()` gives `ScreenInfo { width, height, font_w, font_h }`; use it instead of hard-coding.)
The OS keeps a framebuffer and presents it when your app blocks in `poll_event`, so there is no flush call and no flicker from partial redraws:
draw everything, then wait for the next event.

| Call | Notes |
|---|---|
| `rgb(r, g, b) -> u16` | `const fn`, 8-bit components to RGB565 |
| `fill_rect(x, y, w, h, c)` | Solid rectangle, clipped |
| `text(x, y, &str, fg, bg)` | The system font at 11 px, UTF-8, one line, opaque background. Place texts by cells of 8 px a character (letters are narrower, the background covers the cells); 12 rows high |
| `blit(x, y, w, h, &[u16])` | Copy an RGB565 image (row-major), clipped. No-op if the slice is shorter than `w * h` |
| `screen() -> ScreenInfo` | Width, height, font size |
| `fmt_u32(n, &mut [u8; 10]) -> &str` | Number to text without an allocator |

The low-level calls are enough for games and simple tools (`apps/nes` blits whole frames). For anything that should look like the rest of the
system, use the widget toolkit.

### Direct display (needs the `display.direct` permission)

```rust
// metadata.json: "permissions": ["display.direct"]
let ok = unsafe {
    sys.display_direct(0, y, 240, rows, |p, stride| {
        // p: pixel (0, y) of the next frame, RGB565; stride: pixels between rows. Write only inside the rectangle.
    })
};
if !ok { /* not allowed, or no such call: draw into your own buffer and sys.blit() it */ }
```

The user is asked once (see [CAVIAR.md](CAVIAR.md)); a denied app still runs, so keep the `blit` fallback. Saves one copy of the
picture per frame (about 2-3 ms for a full-width 216-row picture).

## 5. Widget toolkit (`Ui`)

`sys.ui()` returns `Some(Ui)` on firmware that includes the LVGL-based toolkit and `None` otherwise (fall back to the calls in section 4).
The toolkit is **experimental**. Colours are `0xRRGGBB`, text is UTF-8 (the fonts cover more than ASCII), coordinates are pixels relative to the parent.

```rust
let Some(ui) = sys.ui() else { return fallback(&sys) };
let page = ui.page("Notes", "Back", "Options");      // standard page: status bar, title, soft-key labels
let list = page.rect(0, 30, 240, 260).scrollable();
let row  = list.rect(0, 0, 240, 40).fill(0x203040, 8);
let name = row.label(8, 10, 224, font::S16, 0xFFFFFF, align::LEFT, "First note");
name.set_text("Renamed");
```

Nothing appears until `ui.screen()` or `ui.page(..)` has been called. Objects are drawn while you wait in `poll_event`.

| `Ui` | |
|---|---|
| `screen() -> Obj` | The app's full-screen root object |
| `page(title, left, right) -> Obj` | Clears the screen, draws the standard page, returns the root |
| `wall_seconds() -> Option<i64>`, `wall_time() -> Option<WallTime>` | See [8. Time](#8-time) |

| `Obj` | |
|---|---|
| `clear()` | Delete all children |
| `rect(x, y, w, h) -> Obj` | New transparent rectangle inside this object |
| `fill(rgb, radius)`, `fill_opa(rgb, opa, radius)` | Background colour, corner radius, opacity 0 to 255 |
| `gradient(rgb)` | Vertical gradient from the fill colour to `rgb` |
| `border(rgb, width)` | Outline |
| `label(x, y, w, font, rgb, align, text) -> Obj` | Text. `font::S12 S14 S16 S18 S28 S48`, `align::LEFT CENTER RIGHT` |
| `set_text(text)` | Change a label |
| `ellipsis(h)` | Limit a label to height `h`, ending long text with "..." |
| `scrollable()`, `scroll_to(y, animated)` | Vertical scrolling container |
| `status_bar()` (on an `Obj`) | Draw the OS status bar (clock, battery) for apps that build their own page |
| `image(x, y, w, h, &[u16]) -> Obj` | Show RGB565 pixels. **They must stay valid as long as the object exists; several images may exist (up to 64 with the LVGL shell, as many as there are widgets with the native UI)** |
| `resize(w, h)`, `set_pos(x, y)` | Move or size an object (a progress bar's filled part, say) |

An `Obj` is valid until an ancestor is cleared or the app returns. Do not keep one across a `clear()` of its parent.
Labels copy their text, so a `&str` on your stack is fine.

## 6. Files

Paths are UTF-8 and absolute (`/music/song.mp3`). `..` as a path component is rejected; names that merely contain dots are fine.
The root is the SD card (FAT32, first partition, 512-byte sectors).

### Reading

```rust
pub fn read_file(&self, path: &str, offset: u32, buf: &mut [u8]) -> Option<usize>
```

Reads up to `buf.len()` bytes at `offset`; returns the count (`0` at end of file), `None` on error (no card, no such file, bad path).
There is no open/close and no file handle: each call names the file. Read in chunks (4 KiB and up is efficient) rather than byte by byte.
Long file names work in paths.

### Listing

| Call | Result |
|---|---|
| `dir_each(dir, \|name, size, is_dir\| ..)` | **Preferred.** One pass over the folder, long names, files and sub-folders. Much faster than indexing on large folders |
| `dir_list_long(dir, index, &mut name)` | `Option<(name_len, size, is_dir)>` for entry `index`; give it a 256-byte buffer |
| `dir_list(dir, index, &mut name)` | Same with 8.3 names |
| `dir_entry(dir, index, &mut name)` | Regular files only, 8.3 names, `(name_len, size)` |

Names are raw UTF-8 bytes, not NUL-terminated, and not sorted: sort them yourself (into a fixed array; there is no heap).
`None` at the end of the folder or if it does not exist. The `.`/`..` entries are not reported.

### Writing

```rust
sys.make_dir("/saves");
sys.write_file("/saves/game1.sav", &bytes);   // create or replace, whole file at once
sys.remove_file("/saves/old.sav");            // a file or an empty folder
```

Each returns `bool`. They fail without a writable SD card, with no space, or on a bad name. Writing rules:

- `write_file` replaces the whole file; see below for adding to one.
- **8.3 names for new files** (`GAME1.SAV`: up to 8 + 3 characters, ASCII). An existing file with a long name is replaced by that name.
- The parent folder must exist (`make_dir` creates one level).
- Only the SD card is writable. The phone's internal volume is read-only to apps.
- A card can be removed at any moment. Treat every call as fallible and never assume a write landed without checking the result.

A file can also grow in place, which is how a long recording is made:

```rust
sys.append_file("/RECS/REC00001.MP3", &bytes);        // the file must exist
sys.patch_file("/RECS/REC00001.MP3", 0, &head);       // overwrite a part, the size stays
sys.rename_file("/RECS/REC00001.MP3", "Запис 001.mp3"); // the same folder; fails if the name is taken
sys.card_space();                                      // Some((total KiB, free KiB if known))
```

New files and folders are created with a short (8.3) name; give the long one with `rename_file`. The file keeps answering to the
short name too, so check that it is free before you use it again. The first new file after the card is mounted takes about 0.6 s:
create it before `mic_open`.

### Sending over Bluetooth (needs the `bluetooth` permission)

`sys.bt_send(path, size)` starts sending a file to the paired device, `bt_send_status()` tells the percent, `bt_send::DONE` or a
negative code, `bt_send_cancel()` stops it (and closes the link). The file moves only while the app waits in `poll_event`; leaving
the app cancels it. The app cannot turn Bluetooth on or pair: show the user what `Err(bt_send::OFF)` and `NOT_PAIRED` mean.
Example: `apps/files`.

### Text entry

A text field keeps its own UTF-8 buffer; the OS turns keys into text, with the layouts on the card and T9. Call `input_open(names)`
when the field opens and again before the app uses or changes the text (it finishes the current word), then give every pressed key to
`input_key(key, &mut buf, &mut len)`. `UNUSED` means the key is the app's (also right soft key on an empty field), `NO_WORD` that the
dictionary has no such word. `input_name(i, ..)` lists the layouts, `input_select(i)` changes it for the whole phone, `input_state()`
gives the layout, the case and the length of the unfinished word for drawing.

Keys: digits type, `*` next word or punctuation, `#` case, left next layout, right accepts, right soft key deletes.

## 7. Audio

Mono, signed 16-bit PCM, one stream at a time, push model, nothing blocks. Full reference and driver notes: [AUDIO.md](AUDIO.md).

```rust
let audio = sys.audio_open(22_050);   // false: no hardware or unsupported rate; run silently
sys.system_volume(1);                 // the phone's volume one step up: Some(0..=8), one for all apps and remembered; 0 only reads it
sys.audio_volume(200);                // relative to it: 0 mute .. 255 (the start value). For fades, not for volume keys
let accepted = sys.audio_write(&pcm); // never blocks: the rest of the samples is yours to retry or drop
let free = sys.audio_space();         // samples that fit right now
sys.audio_close();                    // also done for you when the app returns
```

Rates: 8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000 Hz. Re-opening drops queued samples.
Feed the queue steadily: an empty queue plays silence, so a late write is audible as a gap. Pace by `audio_space()`, not by sleeping.
Speaker output works on the Ergo E281.

### Microphone (needs the `microphone` permission)

```rust
sys.mic_open(16_000, 128);              // 8, 12, 16, 24, 32 or 48 kHz; gain 0..=255; closes the speaker
let got = sys.mic_read(&mut pcm);       // Some(n): pcm[..n] is new, often 0; the buffer holds at least 512
sys.mic_close();                        // also done when the app ends
```

Read at least every quarter of a second. `None` means that it is not recording (another app call closed it).

### Films (needs the `camera` permission)

`sys.camera_film(view, quality, &mut out) -> Option<usize>` takes one picture as `camera_frame` does and also compresses the sensor's
own 240x320 picture in hardware: `out[..n]` is a JPEG file. `Some(0)`: no picture this time; `None`: no camera, or `out` does not fit
the rules: it starts at a multiple of 256 and has 16 KiB to 1 MiB, the last 8 KiB of which are only used while working. `view: None`
saves the time of the conversion for the screen. How to write a film from it: `apps/camera/src/film.rs`.

## 8. Time

- `sys.millis() -> u32`: milliseconds since boot. Wraps after about 49.7 days: compare with `wrapping_sub`.
- `ui.wall_time() -> Option<WallTime>`: calendar time (`year month day hour minute second`) from the system clock, or `None` if the toolkit is absent or the
  user has not set the clock. `ui.wall_seconds()` gives the raw count (seconds since 2000-01-01 00:00, local time, no time zone or DST). The clock is kept in whole minutes, so `second` is always 0 and the value only changes once a minute: use `millis()` for anything shorter. `WallTime::from_seconds` converts.
  There is no way for an app to set the clock or schedule an alarm.

## 9. Compatibility rules

`SysApi` is **append-only**. New functions go at the end of the table and `abi_version` does not change; the table's `size` field says how much of it
this OS has. The SDK wrappers check it for you:

| `Sys` method | Tells you |
|---|---|
| `has_extended_api()` | `blit`, `dir_entry`, `dir_list` exist |
| `has_audio()` | Audio calls exist (there may still be no audio hardware: check `audio_open`) |
| `ui()` | The widget toolkit exists |

The wrappers degrade quietly: `blit` does nothing, listing returns `None`, `audio_*` return `false`/`0`, `write_file` returns `false`,
`dir_list_long` falls back to 8.3 names. An app built against a newer SDK therefore still runs on an older OS; it just loses the feature.
Check `Ui` and `write_file` results if the feature is essential to your app and say so to the user instead of failing silently.

If you use the raw table (section 12), do the `size` check yourself before every call to a field that is not one of the first seven.

## 10. Limits and gotchas

| Item | Limit |
|---|---|
| Screen | 240 x 320, RGB565 |
| App memory | 1 MiB arena for image + data + bss; stack 32 KiB, shared with the OS |
| Installed apps | 32 (extra files are ignored) |
| App id, name | 1 to 47 bytes each |
| File names | long names to read, 8.3 for new files |
| Folder entries | no limit, but sort in a fixed buffer you size |
| Log | `sys.log` writes to the debug console: UART0 on the phone (needs a serial adapter on the board), stdout in the simulator. Nothing shows on screen |

Things that bite:

- **Stack depth.** 32 KiB sounds like plenty until a recursive function or a big local array (`[u8; 8192]` twice) overruns it. Put large buffers in statics.
- **Arithmetic overflow.** Release builds wrap silently; use `checked_`/`saturating_` where input comes from files.
- **Soft float.** The CPU has no FPU; `f32`/`f64` work but are slow. Use integers for per-pixel and per-sample code.
- **Cooperative means you must yield.** Long computations should check `poll_event(0)` for `EV_QUIT` regularly, or End will feel dead.
- **Thumb vs ARM.** Normal apps are built Thumb (small). CPU-heavy ones (`nes`, `gb`, `music`, `gallery`, `video`) are in `FAST_APPS`, built as ARM code with the `fast` profile.
- **Text is ASCII with `Sys::text`.** Other characters show as blanks. Use the toolkit for UTF-8.

## 11. Not available yet

These do not exist in the System API today; do not plan an app around them without asking:

- Phone calls, SMS, contacts, mobile data, any network access.
- Vibration, a choice between speaker and headphones, Bluetooth other than sending files.
- Timer or alarm events, notifications, running in the background, more than one app at once.
- Launching another app (`intent_open`) and resources inside the `.cvr` (`resource_read`). The `launch_uri` argument exists but the OS passes `""` for now (intents are specified in [CAVIAR.md](CAVIAR.md) section 7 but not implemented).
- Internal storage for app data other than the SD card.
- Setting the clock, battery level or backlight of the system.
- Dynamic memory, threads, files bigger than what you can stream in chunks.

## 12. Calling the raw ABI

Only needed from a language other than Rust. The contract is `os/abi/src/sysapi.rs`:

```c
typedef int (*AppEntry)(const SysApi *api, const char *launch_uri);
```

- `SysApi` is a `#[repr(C)]` struct: `u16 abi_version; u16 size; void *ctx;` followed by function pointers. **Pass `ctx` as the first argument of every call.**
- `abi_version` must equal the version you were built against (`ABI_VERSION`); otherwise return at once.
- Strings are `(pointer, length)` UTF-8, never NUL-terminated (except `launch_uri`).
- Return values: `>= 0` success (often a count), `< 0` failure.
- Pointers you pass are used only for the duration of the call, except `UiApi::image` (the pixels must outlive the object).
- All calls come from the app's single thread, and none may be made after `app_main` returns.
- The packaging is described in [CAVIAR.md](CAVIAR.md): ARMv5TE, AAPCS, soft float, Thumb-1 allowed, PIE with only `R_ARM_RELATIVE` relocations, no libc.
