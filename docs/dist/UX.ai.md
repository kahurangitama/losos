---
source_path: docs/UX.md
source_rev: 2bfb851 # plus the uncommitted working-tree text; code checked at 56e24a4
status: active
canon_ref: docs/_guides/CANON.ai.md
---

# Input UX: keys, Home, launcher (`os/shell`)

## Scope & Layer

- `OS_CORE`, `soc:all`: shortcuts, Home, notices, launcher in `os/shell`; key delivery in `os/kernel`.
- `OS_HW_BRIDGE`, `soc:sc6531e`: keypad matrix driver in `os/platform/sc6531`; key map per phone in `vendor/<brand>/<model>/src`.

## Contracts

`[UPDATED_FROM_CODE]`: the source calls these a plan; the ones listed here are implemented.

| Input | Where | Result |
|---|---|---|
| `*` + Up / Down | any shell screen, Lock and text fields too | volume 0..=8, toast |
| `*` + OK | same | screenshot to `/SHOTnnnn.BMP` on the card |
| hold Up | Home | control panel |
| hold Call | Home | recent apps (5, relaunch only) |
| hold OK, or Soft Left | Menu | options: Move, Info |
| Left; Right / OK / Soft Left; Soft Right | Home | Widgets; Menu; Contacts |
| Up / Down, then OK / End | Home | select a notice, then open / clear it |
| Up with no notice selected | Home | favourites: Left / Right choose, Call dials, Down / End close |
| Soft Left / Call | Home, missed calls selected | mark them seen / call back |
| digit, `*`, `#`, Call | Home | dialler |
| `1..9 * 0 #` | Menu, grid | opens the tile in that position |
| Soft Left, then `*` | Lock | unlock |
| Left / Right | Messages list, Drafts | previous / next folder: Conversations, Inbox, Sent, Drafts, Outbox |
| Soft Left | Templates, opened from the folders | new, edit, delete, standard ones |
| `EXT_A` | shell, not Lock | radio app |

- **Timing**: long press 600 ms; repeat after 400 ms, then every 110 ms. Up/Down repeat on all shell screens, Left/Right only in Menu.
- **Deferred keys**: `*` everywhere in the shell, Up and Call on Home, and OK in Menu act on release, because a hold or chord may follow. A key that is not part of a chord, pressed before `*` is released, types the `*` first and then acts itself (`after_star`).
- **Kernel events**: End press = `EV_QUIT`; its release = `EV_KEY_UP`. An incoming call also sends `EV_QUIT` to an app. The key that wakes a dark screen is swallowed.
- **Apps** get raw key events; no shell shortcut works in them.
- **Notices**: 6 kept, 3 visible, one per kind: `LowBattery` (<= 15 %, cleared above 20 % or on charge), `ClockUnset`, `Alarm` (it has gone off), `NextAlarm` (it is set; below the others), `Messages`, `Calls`.
- **Control panel**: six tiles (Data, Bluetooth, Torch, Silence, Alarm, Flight), then Brightness, Volume and Power off (OK twice). Profile is in Settings > Sound, Power bank in Connections.
- **Launcher order**: `/apps/MENU.IDX` on the card. Without it, the first 48 tiles are ordered by 16-bit hashes of the display name kept in settings.
- **Text size**: Display > Font size, 11 to 18 (pixels per em, shown as points). Lists, messages and the editor take any size and their rows grow (`row_h`, `row2_h`, `Font::Row*`); everything with a fixed place, apps too, is one step larger above 13.
- **Long texts in rows** end in dots; in the selected row they move to their end, six rounds at most (`Obj::slide_texts`).
- **Battery** (Settings): charge, chart of 8 hours since power on, time left from the drain measured since the cable changed. Saving mode, by hand or at 20 %: light 3 of 8 at most, screen off after 15 s, no animations or moving wallpaper. Radio and Bluetooth are not touched.
- **Settings**: Appearance > Menu layout (Grid 3x4, List); Display > Auto-lock (Off, 30 s, 1 min default, 5 min; not during a call).
- **Keypad** `soc:sc6531e`: base `0x87000000`, 4 slots, status byte = col + (row << 4), key index = `col * 5 + row`. End is not in the matrix: it is the power key, read through the analog die.

## Entrypoints & Refs

- event loop, chords, long press, repeat -> `os/shell/src/runner.rs` (`REPEAT_DELAY_MS`, `LONG_PRESS_MS`, `screenshot`)
- keys per screen -> `os/shell/src/lib.rs` (`key_inner`)
- notices, widgets, control panel, recents -> `os/shell/src/home.rs`
- grid, list, order fallback -> `os/shell/src/launcher.rs` (`tile_hash`, `rank`)
- card index -> `os/appmgr/src/lib.rs` (`INDEX`, `swap`, `preload`)
- key delivery -> `os/kernel/src/lib.rs` (`next_event`); key numbers -> `os/abi/src/sysapi.rs`
- keypad driver -> `os/platform/sc6531/src/periph.rs` (`KPD`); E281 map -> `vendor/ergo/e281/src/main.rs` (`KEYMAP`)

## Hard Constraints

- Do not make `*` chords global: apps use `*` and `#` as their own keys.
- Handle End as `EV_QUIT`; never wait for `EV_KEY_DOWN` with `key::END`.
- Do not give a long press to a key whose press must act at once: its short action moves to release.
- Renaming an app loses its place in the saved fallback order.
- `soc:sc6531e`: ignore press events whose status byte has bit 3 set, as stock does.
- Side keys exist on the E281 (`EXT_A` FM, `EXT_B` Camera), but other phones may lack them: never make one the only way to a function.

## Open Hypotheses

- `[UNVERIFIED_DISASM]` `soc:sc6531e`: the time unit of `KPD_DEBOUNCE` = 16 is unknown. Check: measure press-to-event time on the phone.
- Not implemented, `soc:all`: hold End clears all notices; hold `#` locks (confirmed by the owner: it does not lock); control panel from Lock or apps; suspended apps; uninstall in options; music and calendar widgets; SD-card notice; flashlight and Bluetooth rows. Check: `key_inner`, `home.rs`.
