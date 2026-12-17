# Navigation and input design (proposal, not implemented yet)

The phone has a d-pad (Up/Down/Left/Right/OK), two soft keys, Call, End, 0-9, `*` and `#`, and no touch screen and no
side keys that we know of. Everything below is built on what a keypad can do well: **short press, long press (hold
about 600 ms), and one modifier held while another key is pressed**. The OS reports key down and key up events already, so
all of it fits in the shell's key handling; apps keep getting plain key events for everything the shell does not take.

## Screens
```
        Widgets   <-  Home  ->   Apps
        (Left)       (centre)    (Right)
```
- **Home** is the default and the place End returns to. Wallpaper, clock, the notification strip.
- **Left** from Home slides to the **Widget screen** (stack of cards: clock/date, battery, music now playing, calendar
  next event; Up/Down moves between cards, OK opens the owner app). Only a place for widgets today.
- **Right** from Home slides to the **App list** (the grid that Menu shows today). Soft Left on Home keeps opening it too, so the old muscle
  memory still works. The screens sit in a row, so Left/Right always moves one step along it, with the slide animation
  in the direction of travel (already implemented for screen changes).
- **Up/Down on Home** moves through the notification strip (newest first), **OK** opens the selected one, **End**
  clears it (End has nothing else to do on Home), **End held** clears all. With no notifications Up/Down do nothing,
  so the keys are not wasted: on a phone without touch a missed call or message is the most common reason to wake it.

## Global actions
Phones with only a keypad cannot use long-press on arbitrary keys (apps use auto-repeat on Up/Down for scrolling, and
digits are for typing), so a **modifier** is cleaner than overloading keys:

| Action | Input | Why |
|---|---|---|
| Control panel (slides from the top: volume, brightness, silent, power bank, flashlight, Bluetooth when it exists) | **hold Up** for 0.6 s on Home or Lock, **`*` + Up** inside apps | On Home Up is free after a short press; inside apps Up repeats, so the chord is used |
| Volume up/down, anywhere | **`*` + Up / `*` + Down** (shows the volume bubble); in Music, plain Left/Right/Up/Down keep their meaning | one chord, one place to remember |
| Screenshot | **`*` + OK** (saved to the SD card as BMP/PNG once SD write exists) | camera-like "press the middle" |
| Switch app / app switcher | **hold Call** (0.6 s) opens the **switcher**: a row of cards for the running app and Home; Left/Right chooses, OK goes there, End closes the app | Call and End mirror "open" and "close"; no accidental trigger |
| Lock | **hold #** (stock does it) | keeps stock's habit |
| Context menu on an icon or list item | **hold OK** | as requested: app info (name, version, author from the package), move, uninstall |

`*` as the modifier is typed by text fields as before: it is only a modifier while another key is pressed during the
hold; released alone it is the normal `*` key. The shell decides this at key-up, so text input is unaffected.

## Launcher
- **Layout setting** (Settings > Display > Menu layout): 3x3 grid (default), 4x4 grid, list, one big icon with the name
  below (best on the 240x320 screen for people who want large targets). The grid renderer takes the column count from the
  setting; the list reuses the Settings row widget; the big icon is a single tile.
- **Reordering**: in the grid hold OK > "Move", then the arrows move the icon, OK drops it, End cancels. The order is a list of app ids stored in
  the records store (`sc_hal::records`, a new slot), unknown ids are appended at the end so a new app
  shows up on its own.
- **App info**: the .sexy package already carries id, name and vendor (`metadata.json`); version and author need
  adding to the package format (append-only, `docs/SEXY.md`).

## Order of implementation (risk low to high)
1. Layout setting and app order (shell only, saved with the other settings).
2. Home Left/Right screens and the notification strip (needs a notification source: missed calls and SMS come only with
   the cellular work, so the strip starts with system notices such as low battery and "SD card inserted").
3. Key down/up timing and the `*` chord in the shell (the held-key code for auto-repeat in the runner is the base).
4. Control panel and app switcher: the switcher needs more than one app resident; today an app is started and ended,
   so first decide how much memory a suspended app may keep. That is the one change with real design cost.
