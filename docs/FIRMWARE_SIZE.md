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
| Built-in wallpaper | 154 | 17% | `wallpaper::MOUNTAINS`, 240x320 RGB565 (`os/shell/build.rs`) |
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
| 3 | Do not embed the wallpaper: generate it (gradient) or keep it compressed and decode on demand | 154 KB | changes the default look; the decode buffer (150 KB RAM) is separate, see `docs/RAM.md` |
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

## Built-in tile icons (2026-12-19)

The icons of Phone, Contacts, Messages and Settings are embedded in the image as raw RGB565+alpha, sizes 32/48/64 only
(`os/shell/assets/icons/*.bin`, 96 KB, made by `tools/icons_to_bin.py <icon pack dir>`). The 128 px tile of the "Large icon"
layout is made at run time from the 64 px one (smooth 2x upscale into the icon pool). All four sizes would be 280 KB,
which does not fit: the image is 969 KB of the 1 MiB window. Options to get true 128 px icons: drop the 48 pt font or the
embedded wallpaper (above), or store the icons run-length coded.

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
