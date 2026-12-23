# Driving the E281 UI from an agent

How to press keys on the phone over USB (`tools/e281 run ...`), where things are in the menus, and the timing
the user asked for. Read this before scripting any menu walk. Every point below was learned the hard way.

## Timing rules (from the user)

- The UI is responsive. **Wait 50 ms between key presses** (`wait:50`), not 150-300 ms.
- The OS boots in **1-2 seconds** after `ram-cycle`. Do not wait tens of seconds for boot; take a screenshot instead.
- Do not use long fixed waits. Wait for the thing you need, then look at a screenshot.
- Each `key:` step already costs about 240 ms by itself: the tool holds the key 120 ms (default, `key:ok:ms` to change,
  20-5000) and then sleeps hold + 120 ms. A `wait:50` after it is on top of that.
- Things that really take time:
  - Turning Bluetooth on: **6-7 s** (`wait:6000`..`7000`). Keys pressed while it says "Turning on..." are ignored.
  - Bluetooth search ("Search for devices"): **about 10-11 s**.
  - `E281_BT_TRIAL=1 tools/e281 ram-cycle shot` (build, sign, flash to RAM): about 60-120 s. Run it in the foreground
    but alone; do not chain other work behind it.
- The user may message you while you work and any message can interrupt a long tool call. Prefer many short calls
  (under about 20 s) with a one-line status between them.

## The tool

```
tools/e281 run key:ok wait:50 key:down wait:50 shot
```

- Key names: `up down left right ok soft_l soft_r call end star pound ext_a ext_b` and `0`..`9`.
  `soft_l` / `soft_r` are the left / right softkeys (their labels are at the bottom corners of the screen).
- Other steps: `wait:<ms>` (0-600000), `shot` (PNG), `regs:usb`, `rtc:<n>`, `btpair` (Bluetooth trace, see below).
- Screenshots go to `build/debug/<run id>/<step index>.png`, where the index is the position of the `shot` step in the
  list (`020.png` = the 21st step). The command prints the run directory last. The newest PNG is `ls <dir> | tail -2`
  (the last entry is `results.json`).
- Reading an image costs tokens: take one `shot` at the end of a walk, not after every key, and read only that one.
- `tools/e281 info` prints build id and uptime. "invalid or stale response" or a timeout means the phone is rebooting
  or hung; wait a few seconds and retry. A hung phone needs a power cycle without CALL (see docs/RAM_BOOT.md).

## Getting to a known state

After a reboot the phone sits on Home. A toast such as "Clock not set - press OK to set it" can swallow the first
key, so start every walk with `key:end` (back to Home / dismiss), then go on.

The keypad locks after **1 minute** of no key presses (default; Settings > Display). The lock screen says
"Keypad locked - Press Unlock, then *". To unlock: `key:soft_l wait:500 key:star wait:800`. A long script that pauses
for more than a minute will find the phone locked and every key will do the wrong thing. Take a screenshot before
assuming where you are.

## Menu map

Home: left softkey **Menu**, right softkey **Contacts**.

1. From Home press `soft_l`: the app grid opens. The selection starts on the middle tile ("3D Demo"). The **Settings
   gear is the tile directly to the left**: `key:left` then `key:ok`.
2. Settings is a list of groups, first row selected; each opens a short page (`os/shell/src/menus.rs`): Profiles,
   Display, Appearance, Sound, **Connections** (Bluetooth, USB storage), Date & time (Set the clock, Alarm),
   Language & input, System (Import contacts, Tests, Reset settings), About phone.
3. `soft_r` (Back) or `end` goes back one level (`end` on Home does nothing harmful).

Walk to the Bluetooth page, as one command:

```
tools/e281 run key:end wait:50 key:soft_l wait:100 key:left wait:50 key:ok wait:100 \
  key:down wait:50 key:down wait:50 key:down wait:50 key:down wait:50 key:ok wait:100 key:ok wait:100 shot
```

## Settings > Bluetooth page

Rows depend on state, **so the row you reach with N presses of `down` changes. Never script a blind
"down x3, ok" without knowing the state.** A wrong guess has already deleted the stored pairing and switched Bluetooth
off several times.

| State | Rows (top to bottom) |
|---|---|
| Bluetooth off | `Bluetooth` (power) only |
| On, no stored pairing | `Bluetooth`, `Visible`, `Search for devices`, then devices found by the last search (up to 5-7) |
| On, device paired (restored from `/BTBOND.BIN` or just paired) | `Bluetooth`, `Visible`, `<device name> Paired`, `Send picture`, `Unpair` |

Selection starts on row 0 (`Bluetooth`) every time the page is opened. What OK does:

- `Bluetooth` row: toggles power. OK on it while on **turns Bluetooth off**.
- `Visible`: toggles discoverability for 60 s.
- `Search for devices`: inquiry (about 10 s), then devices appear. OK on a device starts **pairing**, which needs the
  user to confirm a 6-digit code on both phone and Mac. Never start pairing yourself unless the user is ready.
- `<device> Paired`: does nothing.
- `Send picture`: opens a list of pictures from the SD card (first one selected, softkeys Send / Back). `ok` sends the
  selected picture to the paired device. `soft_r` goes back.
- `Unpair`: **deletes the stored pairing and switches Bluetooth off**. Do not press OK here by accident.

Turn Bluetooth on and send the first picture, in the paired state (rows: 0 Bluetooth, 1 Visible, 2 device,
3 Send picture):

```
tools/e281 run key:ok wait:7000 shot                   # look: is it "On" with the device Paired?
tools/e281 run key:down wait:50 key:down wait:50 key:down wait:50 key:ok wait:100 shot   # picture list open?
tools/e281 run key:ok wait:100                           # send the selected picture
```

The result is shown as text under the rows: "Last send: done" or "Last send failed, code N" (codes in
`os/bluetooth/src/opp_client.rs`), and as a short toast ("Sent", "Could not send" ...) that disappears in a few
seconds, so rely on the text line or the trace, not on catching the toast.

## Other screens you will meet

- **"Receive file?" popup** (name and size, softkeys **Accept** / **Decline**): appears over any screen, any app
  included, when the paired Mac pushes a file; what runs stands still until the window is gone. `ok` or `soft_l` accepts, `soft_r` or `end` declines. If nobody answers it declines itself after
  30 s, and the sender then gets "forbidden". It appears a few seconds after the sender starts, so do not press `ok`
  early: an `ok` pressed before the popup exists lands on whatever screen is there (on the Bluetooth page it would hit
  the selected row). Keys in the first 0.5 s are ignored. The same window then shows the progress (`soft_r` / `end` =
  Cancel) and the result, "File received" or the error, until `ok`, a softkey, `end` or 30 s. It waits for the end of
  a recording, a film or a phone call.
- **Pairing code card** ("Pairing request" with six digits): `ok` / `soft_l` = Pair, `soft_r` / `end` = Cancel.
- "File received" in that window: shown only after the file was written to the SD card and read back byte for byte.

## Checking Bluetooth without images

`tools/e281 run btpair` prints `events` (first 32 HCI events of the session) and `opp` (file-transfer trace, decoding
in the source: `otrace` in `os/platform/sc6531/src/bt/pairing.rs`). Cheaper than screenshots for protocol questions.
Add `shot` as the last step when you also want the screen.

## Checklist before pressing anything that changes state

1. Do I know which screen and which row is selected? If not, `shot` and read it.
2. Am I about to press `ok` on `Bluetooth` (off), `Unpair` or a device row? Only if that is the intention.
3. Has more than a minute passed since the last key? The phone may be locked.
4. Is Bluetooth still starting ("Turning on...")? Keys are ignored until it finishes.
5. After flashing, Bluetooth is off again: it must be turned on once per boot (the stored pairing is restored at that
   moment, no code needed).
