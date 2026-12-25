# Navigation and input UX

## Keypad

The typical phone has: 
- D-pad (Up/Down/Left/Right/OK)
- Two soft keys (Left/Right)
- Call, End
- Numeric pad 0–9, `*` and `#`
- no touch screen 
- no side keys.

| | | |
|---|---|---|
| `KEY_S_LEFT` | `KEY_D_UP` | `KEY_S_RIGHT` |
| `KEY_D_LEFT` | `KEY_D_OK` | `KEY_D_RIGHT` |
| `KEY_CALL` | `KEY_D_DOWN` | `KEY_END` |
| `KEY_1` | `KEY_2` | `KEY_3` |
| `KEY_4` | `KEY_5` | `KEY_6` |
| `KEY_7` | `KEY_8` | `KEY_9` |
| `KEY_STAR` | `KEY_0` | `KEY_POUND` |





Everything below is built on what a keypad can do well: **short press, long press (hold
about 600 ms), and one modifier held while another key is pressed**. 

- The OS reports key down and key up events;
- All events fits in the shell's key handling;
- The apps keep getting plain key events for everything the shell does not take.

## Timing Breakdown

| Action | Timing | Purpose & UX Reasoning |
|---|---|---|
| Debounce | 20–30 ms | Filters out mechanical contact bounce on physical keypads. |
| Short Press | < 500 ms | Triggered on key release if long-press threshold wasn't reached. |
| Long Press | 500–600 ms | Triggered immediately when held past this threshold. |
| Auto-Repeat Delay | 400–500 ms | Initial hold time before a D-pad direction starts scrolling continuously. |
| Auto-Repeat Rate | 80–120 ms | Interval between repeated ticks while held. |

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
| Volume up/down, anywhere outside apps | **`*` + Up / `*` + Down** (shows the volume bubble); in Music, plain Left/Right/Up/Down keep their meaning | one chord, one place to remember |
| Screenshot | **`*` + OK** (saved to the SD card as BMP/PNG once SD write exists) | camera-like "press the middle" |
| Switch app / app switcher | **hold Call** (0.6 s) opens the **switcher**: a row of cards for the running app and Home; Left/Right chooses, OK goes there, End closes the app | Call and End mirror "open" and "close"; no accidental trigger |
| Lock | **hold #** (stock does it) | keeps stock's habit |
| Context menu on an icon or list item | **hold OK** | as requested: app info (name, version, author from the package), move, uninstall |

`*` as the modifier is typed by text fields as before: it is only a modifier while another key is pressed during the
hold; released alone it is the normal `*` key. The shell decides this at key-up, so text input is unaffected.

## Launcher

Any number of apps: the page on show and its neighbours are in memory, the order is in `/apps/MENU.IDX`. The list layout ends at 1170 rows, the grid does not.
- **Layout setting** (Settings > Display > Menu layout): 3x4 grid (default) or list.
- **Reordering**: in the grid hold OK > "Move", then the arrows move the icon, OK drops it, End cancels. The order is a list of app ids stored in
  the records store (`sc_hal::records`, a new slot), unknown ids are appended at the end so a new app
  shows up on its own.
- **App info**: the .cvr package already carries id, name and vendor (`metadata.json`); version and author need
  adding to the package format (append-only, `docs/CAVIAR.md`).

## Order of implementation (risk low to high)
1. Layout setting and app order (shell only, saved with the other settings).
2. Home Left/Right screens and the notification strip (needs a notification source: missed calls and SMS come only with
   the cellular work, so the strip starts with system notices such as low battery and "SD card inserted").
3. Key down/up timing and the `*` chord in the shell (the held-key code for auto-repeat in the runner is the base).
4. Control panel and app switcher: the switcher needs more than one app resident; today an app is started and ended,
   so first decide how much memory a suspended app may keep. That is the one change with real design cost.
