# Native UI (`sc-nui`)

`os/nui` is the OS's only UI toolkit (LVGL was removed; the last LVGL version is on branch `lvgl-ui`, commit `fcf3ff6`). Its widget API
(`Ui`, `Obj`, `Font`, `Align`, `sym`, `app`) is the one the shell and the apps' `UiApi` were written against; the renderer is
written for this chip. The comparison numbers below were measured against that last LVGL build.

## How it works

* **Tree**: a static pool of 256 nodes (about 50 bytes each), children in linked lists. Setters invalidate the old and the new
  rectangle; at most 6 dirty rectangles are kept (they merge).
* **Drawing**: painter's algorithm per dirty rectangle, children clipped to the parent. An opaque child that covers the visible
  part hides its parent and earlier siblings (so the screen background is not painted under full-screen content).
  It draws **straight into the display frame buffer** (`Display::direct`/`direct_end`); there is no second frame, no 40-line
  draw buffer and no heap. Displays without `direct` get a 16-row band buffer (host preview).
* **Primitives** (`gfx.rs`): ARM `stm` fill (16 pixels per instruction), constant-alpha blend with a "same input as last pixel" memo,
  anti-aliased rounded rectangles and borders from cached quarter-circle masks, vertical gradients per row, 4 bpp glyphs, RGB565 images by row copy, RGB565A8 icons.
* **Fonts**: PT Sans Caption outlines (`os/nui/fonts/ui.svf`), drawn at 12/14/16/18/28/48 px when first needed and kept in a
  22.5 KB cache (`svf.rs`). Only the icons are bitmaps, made by `tools/gen_fonts.py`. No kerning.
* **Animation**: ease-out cubic bezier (0, 0, .58, 1) like LVGL, one animation per (object, property), started at the first
  frame after creation; scroll animations take `clamp(distance / 160 px/s, 200, 400)` ms.
  Further curves: `Spring` (past the end and back), `Hop` (jump and fall), `Shake` (dying swing), each with an optional delay;
  place and size can be animated too (`Obj::morph`). At most 96 at once, further ones jump to their end. `refresh_now` ends all running ones.
* **Motion of the shell** (`os/shell/src/motion.rs`; no app code takes part): `way()` says from which side a screen flies in, row by row;
  the mark of the focus is one box under the rows (`Shell::mark`, `menu_box` on the tiles) that glides; the tile of an app grows into a full screen
  before the launch and shrinks back after it. A screen drawn again after a change does not fly in. `Shell::animate = false` turns all of it off (benchmark).

## Numbers (emulator, same `autobench` build, `tools/os_bench.sh`)

| | LVGL | native | change |
|---|---|---|---|
| Code in flash (`.text`) | 986,800 B | 733,472 B | −253 KB |
| RAM, static (without the 1 MiB app arena) | 932,008 B | 665,712 B | −266 KB (−29 %) |
| of which UI: draw buffer + heap + objects | 153,600 + 131,072 + … | 40 KB tree + 7.7 KB band | |
| Busy instructions for the whole benchmark | 940,874 | 351,393 | −63 % |
| Menu: move | 11 ms | 7 ms | |
| Open menu | 31 ms | 19 ms | |
| Open contacts | 65 ms | 10 ms | |
| List: scroll | 12 ms | 5 ms | |
| Scroll: per frame | 12 ms | 5 ms | |
| Home redraw | 10 ms | 6 ms | |

The emulator counts CPU work only (10 ns per instruction, no caches, no panel time). On the phone memory and the panel matter,
so measure there with the built-in benchmark before believing the table. The RAM saving is certain
(static sizes); the time saving on the phone is not measured yet.

Host preview: 22 screens render; static screens (home, lock, menu) are bit-identical to LVGL's, text screens differ only in
anti-aliasing of single pixels (LVGL's blend rounding), animated screens differ by animation phase. 12 unit tests in `sc-nui`.

## Compromises (and why)

1. **Single frame buffer, drawing waits for the previous transfer.** LVGL ran two frames so the next one could be drawn while the
   last was still on the way to the panel. Saves 150 KB; the panel takes 19 ms for a full frame and partial updates are the norm,
   so the wait is short. If the phone shows it in "Scroll: per frame", add a second buffer back.
2. **Glyph set**: ASCII, °, • and the 20 `sym` icons; symbols are dropped from the 28 and 48 px fonts (nobody uses them there).
   Other code points draw nothing (LVGL drew a box).
3. **Corner radius capped at 32 px**, anti-aliasing from an integer circle model, not LVGL's exact coverage: edges can differ by a
   level of alpha; invisible on a 240×320 panel.
4. **Alpha has 32 levels** (5-bit weights, the same trick as LVGL's RGB565 blend). 
5. **256 widgets and 8 KB of text** at once (the shell peaks at ~70). When the pool is full new widgets are silently dropped
   instead of crashing; text that does not fit the arena is not updated.
6. **No LVGL features nobody used**: layouts, styles, themes, input devices, SVG/PNG decoders, rotation, shadows.

## Open items

* Phone test: speed and look of every screen, scroll smoothness, the animations.
* `blend_row` (translucent fills) is now ARM assembly (`sc_nui_blend16`, two pixels per word): −11 % busy instructions, screens identical in the emulator.
* A second frame buffer if compromise 1 hurts.
