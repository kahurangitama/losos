---
source_path: docs/need_improve/NATIVE_UI.md, docs/need_improve/OS_PERF.md, docs/need_improve/FIRMWARE_SIZE.md
source_rev: 08e3275
status: active
canon_ref: docs/guides/CANON.all.md
---

# Native UI toolkit (`sc-nui`), motion, wallpapers

## Scope & Layer

- `OS_CORE`: retained widget tree and renderer in `os/nui`, shell motion in `os/shell/src/motion.rs`, computed wallpapers in the extension `ext/wallpapers`.
- Inner loops have ARM versions and Rust versions for the host. Keys and screens: `UX.ai.md`. App calls (`UiApi`): `SYSTEM_API.ai.md`.

## Contracts

| Item | Limit | When exceeded |
|---|---|---|
| Widgets | 272 `[UPDATED_FROM_CODE]` | new ones are silently dropped |
| Text arena | 8 KiB | the label keeps its old text |
| Animations | 96, one per object and property | jump to the end value |
| Dirty rectangles | 6 | merged |
| Corner radius | 32 px | capped |
| Alpha | 32 levels | |
| Outline glyph | 64 px a side; cache 16 KiB of bitmaps, 250 glyphs, 15 sizes | |

- **One design in a firmware**, chosen when it is built, so the others cost no flash and no RAM (`make fw`, `make fw-compact`). A small image takes about 165 KB less RAM.

| Feature | Pixels | Units (`WIDE` x `HIGH`) | |
|---|---|---|---|
| | 240x320 | the same | |
| `compact` | 128x160 | 171x213 | 3/4 px a unit |
| `s120x160` | 120x160 | 171x229 | 7/10 px a unit: the design of 128x160 without changes |
| `s160x128` | 160x128 | 213x171 | lying: `FLAT`, `fit(big, small, flat)` |

  - Places and sizes are **units** of the 240x320 design (`os/nui/src/screen.rs`). Edges are rounded, not sizes; what is round stays round. Pictures keep their pixels: `units(24)`. Letters are 3/4 of their size, 9 px at least (digits in the status bar 8).
  - Never write 240 or 320 in the shell: `WIDE - 16`, `BAR - 4`. `os/shell/src/layout.rs` has the common places and `pick(big, small)`; pages that are drawn in another way are in `compact.rs`.
  - Pictures of all screens: `DESIGN_OUT=dir cargo test -p sc-shell [--features compact|s120x160|s160x128] --lib design::design -- --ignored`, raw RGB565. A change for the small design must leave those of the large one equal bit for bit.
  - Apps are drawn for 240x320: on a smaller display only those start that name it in `screens` (`LoadError::Screen`).
- **Drawing**: painter's algorithm per dirty rectangle, straight into the display frame buffer (`Display::direct`, `direct_end`). Displays without it get a 16-row band buffer. An opaque child that covers the visible part hides what is under it.
- **Borders**: `border(rgb, 1)` and `inset(1)` move the children by 1 px; `dashed()` draws a 1-px border in 3-px dashes.
- **One frame buffer**: drawing waits for the previous transfer (19 ms for a full frame).
- **Fonts**: PT Sans Caption outlines (`fonts/ui.svf`) at 8 to 48 px with kerning (`kern.rs`), rendered on first use; `text_width`, `text_block` and `wrap_lines` measure at the chosen text size, like labels; only the `sym` icons are bitmaps. **Interface icons** are outlines too (`icons.rs`, made by `tools/icons.swift` from `os/nui/icons/*.svg`; lines become filled shapes there), drawn by `svf::icon` at any size up to 48 px and kept in the same cache; those in list rows grow with the text (`draw::beside`). App tiles stay pictures of 24 and 48 px. A code point without a glyph draws nothing. No kerning.
- **Animation**: ease-out by default; `Spring`, `Hop`, `Shake`; starts at the first frame after creation. `refresh_now` ends all running ones.
- **Shell motion**: `Shell::animate = false` turns all of it off; the benchmark does. A screen redrawn after a change does not fly in. When the page of the menu turns, only the tiles do (`Shell::enter`).
- **Wallpapers**: 3 gradients in the shell (Sunset, Midnight, Twilight); 5 computed (Aurora, Ocean, Plasma, Orbs, Crystal) come with the extension. Without it a saved choice is kept and the default shown. A moving one gets a frame every 50 ms at most and stands still 60 s after the last key or with a dark screen.

**`frame565` on the phone** (source, 2026-12-23), ms per 240x320 frame: Aurora 14.9, Ocean 28.1, Plasma 17.9, Orbs 42.9, Crystal 29.4; 16-19 frames/s with display transfer. Exact renderer: 395-907 ms.

## Entrypoints & Refs

- API -> `os/nui/src/lib.rs` (`Ui`, `Obj`, `Font`); tree, animations, limits -> `tree.rs`; fills, blending, corners -> `gfx.rs` (`sc_nui_fill16`, `sc_nui_blend16`); outlines -> `svf.rs`; generated icons -> `fontdata.rs`
- pool usage -> `peak_nodes()`
- benchmark -> `os/shell/src/runner.rs` (`benchmark`), feature `autobench`
- wallpaper choice, timing -> `os/shell/src/wallpaper.rs`; engine -> `ext/wallpapers/engine/src/{fast,kernel}.rs`, loaded by `os/kernel/src/ext.rs`
- boot splash -> `os/gfx/src/splash.rs`, shown at least 1.5 s (`SPLASH_MS`); version string -> `vendor/ergo/e281/build.rs`

## Hard Constraints

- Single threaded: the tree is one global and must not be re-entered.
- `UiApi::image` pixels must outlive the object.
- `fontdata.rs`, `icons.bin`, `splash.bin` are generated; change the source and run the tool in `OPERATIONS.all.md`, Native UI.
- `ext/wallpapers/engine`: ARM and Rust paths must give equal frames bit for bit (`tests/frames.rs`).
- Emulator timings count instructions only (10 ns each, no caches, no panel). Compare two builds, never quote them as phone speed.

## Open Hypotheses

- Benchmark results on the phone are not recorded for the native UI; the emulator showed 63 % fewer busy instructions than LVGL. Check: service menu > UI benchmark.
- A second frame buffer (+150 KB) may smooth scrolling. Check only if "Scroll: per frame" is visibly slow.
- Motion speed, and RGB666 on the glass, still need the owner's eye.
