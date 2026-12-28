---
source_path: apps/browser/src
source_rev: feature/browser
status: active
canon_ref: docs/guides/CANON.all.md
---

# Browser 3 (needs OS 0.9.5)

## Scope & Layer

- App, `soc:all`. The net: `sc_https` and `net_*` (`SYSTEM_API.ai.md`). Pictures: `sc_image`.

## Contracts

- **Layout**: HTML -> pieces of text (`Run`) and `Shape`s at pixel places, 225 px wide. Headings, bold (drawn twice), lists, quotes, `pre`, cells in a row, areas with a ground, forms, pictures. No JavaScript, no floats, no columns, no outside style sheets, no cookies.
- **CSS**: `<style>` and `style=`, only for one element by itself (`tag`, `.class`, `#id`, `tag.class`): colour, ground, `display:none`, weight, alignment, size. `@media` counts unless it asks for a wide screen or print. Text too close to its ground in brightness becomes black or white.
- **Pictures**: JPEG (baseline), PNG, BMP, at most 128 KB each, only near what is on the screen; 4 in memory. WebP, SVG, AVIF, GIF: their words instead; `x.jpg.webp` is asked for as `x.jpg`. Can be turned off (Options); saved. On an `https` page they are fetched only over `https`.
- **Icon** of a site: `<link rel=icon>`, else `/favicon.ico` (ICO with bitmap or PNG inside).
- **`http://`**: red open lock, and a question before the first page of each server in a run; the first choice there is to try `https`. Links and typed names without a scheme go to `https`.
- **Forms**: `get` only; a form with one text field is sent as soon as it is filled in.
- **Favourites**: at most 24, tiles on the home screen, `/BROWSER.DAT` (`BRW1`, 2300 bytes each).
- **Limits**: source 256 KB, 7000 pieces of text, 1200 shapes, 1500 links, 200 pictures; beyond: "Only a part of the page".
- **Memory**: at most 1.38 MB with its code, so that it also runs in a system tried from RAM, where apps have 1.4 MB (an app that is too large closes at once, without a word); all of it cleared memory (`BROWSER` must stay zero-initialised, or it lands in the package).

| Key | Page | Home |
|---|---|---|
| Up, Down | next link in sight, else scroll 72 px | rows of tiles |
| Left, Right | a screen up, down | tiles |
| OK | open, write, send; on an error page: try again | open |
| `*` / `#` | add to favourites / address | - |
| 1-9 | - | that tile |

## Entrypoints & Refs

- fetching, history, forms, keys -> `lib.rs`; drawing, questions -> `view.rs`; `layout.rs` (`Maker`, `make_room`), `css.rs`, `html.rs`, `icon.rs`, `sites.rs`, `url.rs`, `encoding.rs`
- real sites in the simulator: `SIM_WEB=1` (`tools/sim/src/lib.rs`, `SimPage`)

## Hard Constraints

- A page is laid out again only if a picture has to go beside something: a big page takes a second or more on the phone. `make_room` moves what is below instead.
- At most 190 objects of a page on the screen: the system has 272.

## Open Hypotheses

- Not tried on the phone: speed, `http://` over the mobile network, how much data a page with pictures takes.
