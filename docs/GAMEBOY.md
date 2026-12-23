# Game Boy / Game Boy Color app

`apps/gb` (the app: menus, settings, pause menu) on `apps/gb/core` (`sc-gb`: the emulator, no heap, no OS dependencies).
Needs a `.cvr` card with games in `/roms/*.gb` / `*.gbc`. Menus use the OS widget toolkit; without it (classic firmware) the
app falls back to a plain list and `*` leaves the game.

## Screens

| Screen | What it does |
|---|---|
| Home | Six tiles: Continue (last game, from its automatic state), Library, Recents, Favorites, Settings, About |
| Library / Recents / Favorites | Game list (name, GB or GBC, size, gold dot = favorite). OK plays, **Options** = Play, Continue where I left, add/remove favorite, Game info |
| Game info | System, mapper, ROM and RAM size, battery, number of save states |
| Pause menu (`*` in a game) | Resume, Save State, Load State, Settings, Reset Game, Exit to Library |
| Save / Load state | Slot 1..4 (plus Auto when loading), time stamp and a small picture of the selected slot |
| Settings | Scaling (1.5x smooth / 1x), Palette (7 monochrome palettes), HUD, Frameskip, Sound, Volume (of the phone), Turbo A, Turbo B |

Keys in a game: arrows or 2/4/6/8 = d-pad, OK/5/3 = A, 0/1 = B, Soft-left/9 = Start, Soft-right/7 = Select, `#` = scaling, `*` = pause menu.
Turbo A/B releases the button every other pair of frames while it is held (about 15 presses a second).

HUD styles: **Minimal** (top line: FPS, emulation and blit milliseconds), **Bar** (FPS, speed %, CPU %, ms, skipped frames under the picture),
**Debug** (also system, ROM/RAM size and frame number). *Speed* is emulated frames per second against 59.73. *CPU* is time inside
`run_frame` + blit per second. There is no battery or RAM figure: apps have no System API call for them.

## Files on the card

| File | Content |
|---|---|
| `/saves/<NAME5><HASH3>.SAV` | Battery RAM (and the RTC of MBC3 games), written 2 s after the last change and on leaving |
| `/saves/<NAME5><HASH3>.ST1..ST4` | Save states chosen from the pause menu |
| `/saves/<NAME5><HASH3>.ST0` | Automatic state, written when you leave a game; "Continue" loads it |
| `/saves/GB.CFG` | Settings, up to 16 favorites, 8 recents (1.2 KB, damaged or missing = defaults) |

## Save states (`apps/gb/core/src/state.rs`)

A state is the whole machine: CPU, RAM, video RAM, palettes, timers, sound channels, mapper registers, cartridge RAM, and the
list of ROM banks that were in the cache. About 74 KB with a thumbnail (more with a 32 KB or 128 KB cartridge RAM). Writing takes
about half a second at the card's 150 KB/s write speed.

* **No extra RAM:** the ROM bank cache (384 KB) is borrowed as the staging buffer (`Gb::save_state`, `Gb::scratch`, `Gb::load_state`).
  Afterwards the cache refills by itself; after a load the banks the saved game had cached are read back at once, so the game does not
  stutter while it fetches them one by one.
* **One walk, two directions:** `Gb::visit` lists every field once and is used for writing, reading and measuring, so the two sides cannot drift.
* **Checked before anything changes:** magic, layout tag, FNV-1a checksum over the payload, cartridge id (another game's state is refused)
  and the exact payload length. A refused state leaves the running game untouched.
* **Portable:** all fields have fixed widths (bank numbers are stored as u32), so a state made on the host plays on the phone and back
  (`apps/gb/core/examples/mkstate.rs` makes one for the emulator).
* The picture itself is not in a state (the next frame redraws it); the monochrome palette is a setting, not part of a state.

Tests: `apps/gb/core/tests/state.rs` (round trip on a synthetic cartridge and on a real game with `GB_ROM=<file>`, damaged/foreign/short
files, ROM still readable afterwards) and `apps/gb/src/lib.rs` tests (slots against a fake System API with an in-memory card).

## ROM bank cache and the phone's first speed numbers (2026-12-20)

Photos from the phone (state `0.1.0.0005`): Pokemon Crystal ran at full speed (emulation 14 ms + blit 7 ms per frame, 45 of 60
frames drawn, CPU 97%), **GTA at 2 fps (466 ms per frame)**. GTA is a 4 MB cartridge that switches banks about 174 times per frame and
touches 31 different banks within 100 frames, while the cache held 24 banks, so it read ~7 banks (16 KB each) from the card per frame.
Two causes, both fixed:

1. **The SD driver dropped to PIO for these reads.** DMA needs a 32-byte aligned buffer inside one 512 KB window, or at most 8 blocks
   through the bounce buffer; a 16 KB read into an unaligned cache slot was neither, so it ran single-block PIO at 1.17 ms per sector
   (~40 ms per bank). `read_blocks` now splits such reads into bounce-buffer DMA chunks of 8 blocks (`periph.rs`).
2. **The cache was too small and replaced the wrong bank.** 38 slots now (608 KB; the memory came from the battery-save
   buffer, which was sized for a 128 KB cartridge RAM (only clock carts need one now, all others save straight from the RAM), and from the 1.5x picture buffer, which is now a 12 KB strip: the picture is scaled and sent in 9 strips of 24 rows), and hits
   refresh a slot (true LRU; before it was first-in first-out). Host count on GTA gameplay frames 1700-1800: 636 loads -> 1.

Emulator benchmark (300 GTA frames): 16.9 s -> 6.9 s. The phone has not been measured yet. The Debug HUD now shows "bank loads" per second.

Pokemon-style games are limited by the CPU (14 + 7 ms against a 16.7 ms frame): the 7 ms is scaling to 1.5x (about 3 ms), copying into the display
buffer and waiting for the previous 13 ms LCD transfer. Setting Scaling to "1x pixels" (or `#`) skips the scaler and sends less than half the data.

## Verified, and what is not

* Host: core tests (67 binaries with the rest of the project), state round trips including a real game with audio running, golden
  picture hashes unchanged.
* sc6531efm emulator (LVGL image): all screens render; a host-made state loaded from the pause menu resumes the game; settings
  change the running game (HUD, palette).
* **Not verified on the phone:** everything. The emulator's card is read-only, so *writing* a state to a real card was only
  tested against the fake card (`write_file` itself is the same call the battery saves use, which are proven on the phone).
* Speed: see the memory note `gb-emulator` and `docs/TODO.md`; no phone readout exists yet (the HUD shows the numbers needed).
