# Navigation and Input UX Spec

## Keypad

- D-pad (`KEY_D_UP`, `KEY_D_DOWN`, `KEY_D_LEFT`, `KEY_D_RIGHT`, `KEY_D_OK`), soft keys (`KEY_S_LEFT`, `KEY_S_RIGHT`), `KEY_CALL`, `KEY_END`, 0-9 (`KEY_0`..`KEY_9`), `KEY_STAR`, `KEY_POUND`. No touch screen, no side keys.
- Inputs: short press, long press (~600 ms), one modifier chord.
- OS emits key down/up; shell handles global events; apps receive remaining plain key events.

## Timing

| Action | Timing | Purpose |
|---|---|---|
| Debounce | 20-30 ms | Filter contact bounce |
| Short Press | < 500 ms | Trigger on release if below long-press threshold |
| Long Press | 500-600 ms | Trigger on threshold |
| Auto-Repeat Delay | 400-500 ms | Initial D-pad scroll hold |
| Auto-Repeat Rate | 80-120 ms | Repeat tick interval |

## Screens

- [ ] Row order: `Widgets` (Left) <- `Home` (center) -> `Apps` (Right); directional slide animation.
- [ ] **Home**: default, `End` target; wallpaper, clock, notification strip.
  - [ ] `Up`/`Down`: navigate notifications (newest first); no-op if empty.
  - [ ] `OK`: open selected notification.
  - [ ] `End`: clear selected; hold `End`: clear all.
- [ ] **Widgets**: card stack (clock/date, battery, music now playing, calendar next event); `Up`/`Down` select, `OK` opens owner app.
- [ ] **Apps**: grid/list; `KEY_S_LEFT` on Home also opens.

## Global Actions

| Action | Input | Notes |
|---|---|---|
| Control panel (volume, brightness, silent, power bank, flashlight, Bluetooth) | Hold `Up` (0.6 s) on Home/Lock; `*` + `Up` in apps | Top slide |
| Volume up/down (outside apps) | `*` + `Up` / `*` + `Down` | Shows volume bubble; Music keeps plain D-pad |
| Screenshot | `*` + `OK` | SD card BMP/PNG (pending SD write) |
| App switcher | Hold `Call` (0.6 s) | Cards for running app + Home; `Left`/`Right` select, `OK` switch, `End` close |
| Lock | Hold `#` | Stock behavior |
| Context menu | Hold `OK` | App info, move, uninstall |

- [ ] `*` modifier resolved at key-up; solo release types `*`.

## Launcher

- Order in `/apps/MENU.IDX` and `sc_hal::records` slot (app ID list; unknown IDs appended).
- Layout (`Settings > Display > Menu layout`): 3x4 grid (default) or list.
- Reorder (grid): hold `OK` > `Move`, arrows move, `OK` drops, `End` cancels.
- App info: add `version` and `author` (append-only) to `.cvr` `metadata.json` (`docs/CAVIAR.md`).

## Implementation Order

1. [ ] Layout setting and app order (shell + settings).
2. [ ] Home Left/Right screens and notification strip (seed with system notices: low battery, SD inserted).
3. [ ] Key down/up timing and `*` chord in shell (reuse runner held-key auto-repeat base).
4. [ ] Control panel and app switcher (define suspended-app memory budget first).
