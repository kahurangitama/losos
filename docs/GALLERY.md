# Gallery

Redesigned after the mock-up (violet theme, header band with the status bar, cards, thumbnails). Needs the OS UI toolkit
(`status_bar()` in `UiApi`, appended to the table: the app also runs on older tables only up to `set_pos`, but then has no status bar).

## Screens

| Screen | Keys |
|---|---|
| Hub: Photos / Albums / Favorites / Recent with counts | Up/Down, OK or Select, Back exits |
| Photos, Favorites, Recent, an album: thumbnail grid (3 columns) or list | arrows move, OK opens, **Options** (left soft key), Back |
| Albums: 2-column cards with a cover picture | arrows, OK opens |
| Viewer: counter, heart, picture, name and size, arrows | Left/Right previous/next, **Up** toggles favourite, **Zoom** (left soft key: fit, full screen, fill), OK = options, Back |
| Options menu (browse / viewer / selection) | Select, Slideshow, Add/Remove favourites, Hide/Show info, Delete (asks first), Settings |
| Select items: check boxes, Select all, Done opens the action list | OK toggles |
| Settings: view mode, sort (name, size, newest), slideshow interval (3/5/10 s), image info, clear history | OK/Left/Right change |

Favourites, recents and settings are saved in `/GALLERY.DAT` (hash of the path, so renaming a picture forgets its heart).

## How it works

* Thumbnails: `sc_image::decode_to` into 72x54 slots (27 slots, slot = position mod 27, so a window of 24 neighbours never collides).
  The JPEG decoder halves the picture while it stays big enough, so a thumbnail costs a fraction of a full decode. They are
  decoded one at a time between key events, nearest to the selection first; the grid shows a placeholder until its picture is there.
* Only a window of 24 cells exists as widgets; it moves with the selection (the same trick as the old list).
* Memory (static, zero-filled): 512 pictures (44-byte names, 40 albums), thumbnails 210 KB, covers 100 KB, one 150 KB frame for the
  viewer. The .sexy is 142 KB.

## Not done (from the mock-up)

Search, Share (Bluetooth / message / wallpaper / contact photo), the editing tools (Crop, Rotate, Resize, Adjust, Filter, Markup),
video playback, "Today / Yesterday / This week" grouping of Recent (the card has no dates, so Recent is "last viewed"), real
pinch/zoom with panning, and the day-grouped counters. Each needs OS support or a larger piece of work: wallpaper and contact
photo need a new OS call; the editors need an RGB565 working copy and a save path (a BMP writer would do).

## Testing

`tools/gallery_sd.sh [dir]` builds `build/sd-gal.img` with the app and your JPEGs spread over three folders;
`tools/emu_keys.sh build/sd-gal.img <seconds> out.png "ok@4 ok@5.5 ..."` replays keys in the emulator (the card is read-only there:
favourites work in memory, saving and deleting fail). Not tested on the phone.
