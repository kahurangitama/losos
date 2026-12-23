# Firmware bundle optimizations

> **Historic numbers:** measured while the UI was LVGL (since replaced by the native UI, `docs/NATIVE_UI.md`); mentions of LVGL below describe that build.

Status: **notes only, nothing below is applied.** Measured 2026-12-19 on the LVGL firmware (release), from the
linker map (`-C link-arg=-Map=...`, input sections of `.text`), not from estimates.

## What the image contains

`.text` = 877 648 B. The firmware runs from a RAM copy at `0x04300000` (1 MiB window), so image size is RAM, not only flash.
Headroom in that window is about 170 KB.

| Part | KB | Share | Notes |
|---|---|---|---|
| LVGL fonts | 196 | 22% | Montserrat 12/14/16/18/28/48, bitmaps 165 KB + descriptors/tables |
| LVGL code and rodata | 170 | 19% | draw 55 KB, object core 31 KB, rest small |
| Bluetooth experiment blobs | 221 | 25% | `blob_a.bin` 14 292 B + `blob_b.bin` 206 536 B from `build/bt` (`bt.rs`, `tools/bt_extract.py`) |
| Built-in wallpaper | 154 | 17% | a 240x320 RGB565 picture; **gone since 2026-12-23**, see option 3 |
| Rust code (shell, kernel, FAT, platform) | 118 | 13% | one LTO unit |
| Other | ~18 | 2% | image decoders, compiler builtins |

Classic (non-LVGL) build for comparison: `.text` 40 KB, `.bss` 299 KB. LVGL build: `.text` 878 KB, `.bss` 881 KB (without the 1 MiB arena).
The difference is mostly **not** LVGL: the BT blobs and wallpaper are only linked in the LVGL build because only it references them.

RAM (`.bss`, see `docs/RAM.md`): LVGL itself about 280 KB (heap 128 KB, second frame buffer 150 KB); the shell adds wallpaper decode
150 KB, icon pool 108 KB, contacts/import 57 KB; the 46 KB RGB666 scratch belongs to the LCD driver.

LVGL is already trimmed (`os/lvgl/c/lv_conf.h`): all widgets off except label/image, themes, grid, float, observer and non-RGB565 pixel
formats off, unused functions dropped by `--gc-sections`.

## Font sizes (bitmap bytes)

12 pt 6 671, 14 pt 8 832, 16 pt 11 090, 18 pt 14 213, 28 pt 32 484, **48 pt 91 912**. Uses in code: S12 x60, S14 x34, S16 x9, S18 x6,
S28 x9, S48 x5.

## Options

| # | Change | Saves | Risk / cost |
|---|---|---|---|
| 1 | Build without the BT blobs: `BT_BLOB_DIR=<empty dir>` (the BT code stays, blobs are empty) | 221 KB | none for the OS; the BT experiment cannot run from that build |
| 2 | Cut the 48 pt font to the characters shown (digits and a few symbols) with `lv_font_conv` | about 80 KB | needs the list of characters S48 draws; check every `Font::S48` use |
| 3 | **Done 2026-12-23:** no embedded wallpaper, the built-in ones are computed: gradients drawn straight into the frame and the styles below (`os/shell/src/wallpaper.rs`) | 153 744 B (image 989 680 -> 835 936 B) | the default look is now Aurora; pictures still need the decode buffer (150 KB RAM) |
| 4 | LVGL flags: flex layout, box shadow, image transform, line draw, ARGB8888 image blend (4-7 KB each) | 20-40 KB total | only if the shell uses none of them; check first |
| 5 | Other RAM items from `docs/RAM.md` (icon pool 108 KB -> about 36 KB, wallpaper buffer on demand) | RAM, not image | see that file |

Items 1-3 together: image from 878 KB to roughly 420 KB.

## How to measure again

```sh
cargo rustc -p dev-e281 --bin e281 --release --target thumbv5te-none-eabi \
  -Z build-std=core -Z build-std-features=compiler-builtins-mem --target-dir build/target/lvgl-map -- -C link-arg=-Map=/tmp/e281.map
```
Sum the input sections under `.text` in the map by archive member (LVGL objects are `N_M.o` inside `libsc_lvgl`; Rust is one `cgu` object
because of LTO). Per-font bitmap sizes: `arm-none-eabi-nm -n -S` and take the `glyph_bitmap` size just before each `lv_font_montserrat_*`
(the order is shifted by one: it precedes the next font's struct).

## Procedural wallpapers (2026-12-23)

`os/wallpaper/` is the `losos-wallpaper` engine (MIT) with a second renderer, `frame565`, that paints a whole frame fast enough to
move: cells of 8x8 and 4x4 pixels are interpolated where the colours are smooth, the inner loops are ARM assembly (`src/kernel.rs`;
other targets run the same steps in Rust, and the frames are equal bit for bit). `tests/frames.rs` compares it with the exact `scanline565`.

| | Image | Difference |
|---|---|---|
| without the engine | 835 936 B | |
| engine and settings, `opt-level = "z"` | 862 712 B | +26 776 B |
| engine and settings, `opt-level = 3` (**used**) | 866 960 B | +31 024 B |

`.bss` is unchanged: the 19.8 KB of working memory are in the idle app arena, the frame is the wallpaper buffer that was there before.

Milliseconds for one 240x320 frame, measured on the E281 (seed 42, mean of ten phases):

| Style | exact renderer | `frame565` | `frame565`, `opt-level = "z"` |
|---|---|---|---|
| Aurora | 403 | 14.9 | 15.4 |
| Ocean | 865 | 28.1 | 29.3 |
| Plasma | 395 | 17.9 | 20.3 |
| Orbs | 907 | 42.9 | 51.1 |
| Crystal | 499 | 29.4 | 46.0 |

A moving wallpaper gets 16-19 frames a second in the preview on the phone (limit 20, `FRAME_MS` in `os/shell/src/wallpaper.rs`),
display transfer included. It stands still 60 s after the last key and while the screen is dark. Power use is not measured.

## Built-in tile icons (2026-12-23)

The icons of Phone, Contacts, Messages and Settings are embedded in the image as raw RGB565+alpha, sizes 24 and 48
(`os/shell/assets/icons/*.bin`, 34 KB, made by `tools/icons_to_bin.py`).

## Boot splash (2026-12-19, padding 2026-12-20)

`os/gfx/assets/splash.bin` (14.8 KB, 134x98 RGB565, run-length coded) is the LOSOS logo, made by
`tools/logo_to_splash.py <logo.png>`: the background colour (dark navy in `losos-logo-final-v2.png`) is subtracted so it becomes pure black, the margins are cropped and the logo is scaled so that 22% of the 240 px width stays
black on each side (`PAD` in the script), then dithered. It is drawn by `sc_gfx::splash::show` from
`vendor/ergo/e281/src/main.rs` before the backlight comes on, and stays up for at least 1.5 s (`SPLASH_MS`). The image is
981 KB of the 1 MiB window (about 66 KB left).

The boot splash also shows the version, `<workspace version>[-<tag>].<build number>`, for example `0.1.0.0042` or `0.1.0-beta.0042`: the
version is `[workspace.package] version` in `Cargo.toml`, the number is the counter in `.build_number` (repo root, not tracked) that
`tools/next_build.sh` bumps on every `make fw`/`flash`, and the tag is `make ... TAG=beta`. Emulator images
(`flash-emu`) carry the tag `emu` and do not bump the number. `vendor/ergo/e281/build.rs` composes the string.
