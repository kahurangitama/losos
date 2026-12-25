# Bluetooth (SC6531E, Ergo E281)

## Overview & Boundaries

Bluetooth runs on a separate Cortex-M4 with its own mask ROM and two stock code images. [`bt.rs`](../../os/platform/sc6531/src/bt.rs) powers it up, loads the images and exchanges HCI packets with it through shared memory; no stock ARM code runs. Everything above HCI is ours: protocols in [`sc-bluetooth`](../../os/bluetooth/src), and the bond, files and headset in the kernel [`Session`](../../os/kernel/src/bluetooth.rs), the only owner of the controller.

```mermaid
flowchart LR
  App["Apps: bt_send*"] --> Session["sc-kernel Session"]
  Session --> Pairing["bt/pairing.rs, bt/sound.rs"]
  Pairing --> Proto["sc-bluetooth"]
  Pairing --> Mailbox["bt/mailbox.rs"]
  Mailbox <-->|"HCI H4, 0x30100000"| M4["Cortex-M4: ROM + blobs A, B"]
```

## Memory Map, ABI & Hardware Invariants

### Memory

| ARM address | M4 address | Contents |
|---|---|---|
| `0x40002800`, `0x37d4` bytes | same | Blob A: vectors, startup, sleep |
| `0x04374000`, window `0x3c000` | `0x10000000` | Blob B (`0x326c8` bytes); its first 272 bytes are the parameter block |
| `0x30100000` | same | Shared RAM with the mailbox |
| none | `0x1f000000` | Mask ROM, not dumped |

- **Window:** [`layout.x`](../../vendor/ergo/e281/layout.x) links blob B exactly at `0x04374000` and keeps firmware code out of `0x04374000..0x043b0000`.
- **Clean copy:** the running controller writes the first ten 4 KiB pages of blob B (observed), so every start needs a fresh copy. A flash build copies it from NOR. A `ram-trial` build has no NOR copy: it keeps pages 0, 1, 8, 9, zeroes the other pages below 10 and checksums the rest.
- **Cache:** flush and invalidate the D-cache over the window before the controller starts.

### Control registers

| Register | Bits | Use |
|---|---|---|
| `0x8b0000a8` / `10a8` / `20a8` | 0, 5, 15, 29 | APB gate status / set / clear. 15 = window, 0 = controller, 0 and 5 off at stop, 29 on during the start |
| `0x8b001068` / `2068` | 26 | M4 reset set / clear |
| `0x8b000274`, `0x8b00022c` | 25; 18, 16 | Power domain; set = off |
| `0x8b000278` | 14:10 | Domain state: 0 = on, 7 = off |
| `0x8b0002a0` / `a8` / `b0` | | Window enable / offset `0x00374000` / size `0x3c000` |
| `0x8b000280` | 19, 4, 3, 2 (`0x0008001c`) | Cleared to run, set at stop |
| `0x8b0002e4`, `0x8b000324` | 22; 2, 3 | Cleared by the controller while it sleeps. Set them before power-up (E-BT-38) |

### Mailbox (E-BT-18)

| Item | Value |
|---|---|
| TX / RX buffer | `0x30100400` / `0x301005f4`, at most 500 bytes |
| TX / RX length | `0x301003fc` / `0x301003f8` |
| Signals, `0x8b000160` | 13 = TX published, 15 = "TX taken" acknowledged, 14 = RX acknowledged, 12 = RX buffer released |
| Events, INTC0 raw `0x80000004` | Channel 29 = packet from the controller, 30 = our packet taken. Polled, no ISR |

- **RX race:** the length appears before the payload. Wait 1 ms and read it again.
- **RX length is a latch:** clear it before setting bit 12.
- **Start command (E-BT-30):** before the first command, write 11 zero bytes and `ff ff` at `0x30100335`, then send `01 a1 fc 03 00 00 01`. The answer is `04 0e 06 01 a1 fc 00 00 01`. HCI Reset follows.

### Parameter block, 272 bytes ([`params.rs`](../../os/platform/sc6531/src/bt/params.rs))

| Offset | Source |
|---|---|
| 0..244 | NV item `0x1ba` (268 bytes); bytes 76..82 are the BD address, filled from NV item `0x191` |
| 244..246 | First-start flag. Inquiry found no devices until this was 1 (observed, E-BT-31) |
| 248..252 | Radio trim, eFuse block 3 bits 14..17 |
| 252 | 0 |
| 256..270 | NV `0x1ba` bytes 252..266 |

All flash copies of an NV item must match, otherwise the start fails with `e5`. Never print or export the BD address, NV data or link keys.

### Limits

| Limit | Value |
|---|---|
| Controller (observed) | HCI/LMP version 6, ACL 1021 bytes, 5 credits; BR/EDR, SSP, extended inquiry |
| ACL packets we send | At most 480 bytes, 8 credits |
| Bond | One, in `/BTBOND.BIN` |
| SBC | Stereo, 16 blocks, 8 subbands, loudness, 44.1 kHz preferred over 48, bitpool up to 53, 5 frames per packet |
| Headset level | Hard cap at −30 dB (`PEAK`), 1 s fade-in, 150 ms lead in [`sound.rs`](../../os/platform/sc6531/src/bt/sound.rs) |

- **Main loop:** a stall longer than the 150 ms lead is heard as a gap. Apps that play to a headset must not redraw the whole page on every update (E-BT-39).
- **Loudspeaker:** it never takes over from a paired headset.

## Execution Flow

### Start (`bt::start`, one stage per call)

1. Turn on APB bit 29, set the sleep bits and power the domain up. If it does not settle, switch it off and on once.
2. Copy blob A to IRAM and check it.
3. Check the blob B link address, test the window and restore blob B (stages 3–6).
4. Write and check the parameter block, then flush the cache (stage 7).
5. Enable the window, clear `0x0008001c` and turn on APB bit 0 (stages 8, 9).
6. Pulse the M4 reset and wait 300 ms twice (stages 10, 11).
7. Write the millisecond clock to `0x3010032c`, then run `mailbox::probe` (stage 12): check the ring descriptor, send the start command and HCI Reset, read version, features and buffer sizes.

Any failure runs `stop_pairing`: reset the M4, set `0x0008001c`, turn off APB bits 0 and 5, power the domain down. Otherwise the controller keeps the shared IRAM and later starts fail.

| Error | Meaning |
|---|---|
| `e0` | No images in the build, or blob B linked at the wrong address |
| `e1` | Power domain did not settle; the value is the state |
| `e2` | Copy check failed; in a RAM build, the number of the changed page |
| `e3` / `e4` | Ring descriptor missing / shared RAM mirrored |
| `e5` | NV or chip id check failed |
| `ec` | No valid answer to the start command |
| `e6` / `e7` / `e8` | No address or extended inquiry / event mask / inquiry mode |
| `e9` / `ea` / `eb` | Send failed / controller error / timeout |

### Connections ([`pairing.rs`](../../os/platform/sc6531/src/bt/pairing.rs))

- **Visibility:** the phone is discoverable only during pairing (60 s limit). With a bond it answers only page scans and calls a bonded headset every 30 s.
- **Link policy:** allow role switch only. Sniff, hold and park stay off.
- **Switching off:** call `hang_up` first. Otherwise the peer refuses to reconnect until its own timeout expires.
- **File transfer (OPP):** decline RFCOMM credit flow. In that mode macOS grants 0 credits and drops our replies.
- **Received files:** saved as `/BTnnnn.EXT` and read back to verify. An offer without an answer is declined after 30 s.
- **Shared buffer:** the 64 KB `INBOX` receives files and is also the send ring.

## Vendor Firmware Evidences

`user` addresses are virtual (`0x08000000` + offset), `ps` addresses are file offsets, and M4 addresses belong to the images inside `user.bin`. Listings are in [`re/`](../../vendor/ergo/e281/re).

| Vendor address / symbol | What stock firmware does | Effect on our code (file / symbol) |
|---|---|---|
| user `0x08376cac`, `0x08376cb4` | Return blob B (`0x08251cec`, `0x326c8`) and blob A (`0x0824e518`, `0x37d4`) | `tools/bt_extract.py` |
| ps `0x3c23a` | Bluetooth on: power, APB bit 29, loader, wait for ready, mailbox | Stage order in `bt::start` |
| ps `0x31b72` | Domain on: M4 reset set, clear bits 25, 18, 16, wait for state 0. Off: set them, wait for 7 | `power_up`, `power_down` |
| ps `0x3bd00` | Copies both blobs, sets APB bit 15 and the window, builds 272 parameter bytes, clears `0x0008001c`, APB bit 0, pulses reset | Stages 2–10 |
| ps `0x51c4`, slot `0x450` | Optional patch item 5 is absent (`0xffffffff`), so nothing goes to `0x4000a000` | No patch stage |
| ps `0x3c12e..0x3c144` | Copies halfword `0x042ce05c` (initially 1) to parameter byte 244 and clears it | `FIRST_START` |
| M4 `0x1000b22c`, `0x1000e29e` | Reads parameter halfword 244; if nonzero, writes a few extra controller registers | Same |
| ps `0x3c14c` → `0xaf6c` | On chip `0x000a0002`, takes the trim from eFuse bits 14..17. Selector 14 = block 3 is `[UNVERIFIED_DISASM]` | `bt_trim` in `power.rs` |
| ps `0x3c1fa` | Waits for the ready byte `0x30100320`, writes the millisecond clock to `0x3010032c` | Stage 12; we use fixed waits, not the ready byte |
| M4 `0x1000b3e4` | Builds the ring descriptor at `0x301003d4`: `+8` = `0x043a6000`, `+12` = `0x1400` | Checked in `mailbox::probe` (`e3`) |
| M4 `0x1000dff4` | Writes 0 to `0x8200146c` and sets `0x8b0002c8` bit 11 | We do not touch either |
| ps `0x042cc428` (table) | Mailbox addresses, channels 30 and 29, maximum 500 | Constants in `mailbox.rs` |
| ps `0x2a570`, `0x2a6fc`, `0x2a71e`, `0x2a42c` | Publish TX (bit 13), TX taken (15), RX acknowledge (14), RX copy and release (12) | `mailbox.rs` signal order |
| user `0x083768f0`, ps `0x3c2e2` | Copies 13 bytes from `0x08376ba4` to `0x30100335`, sends the start command, then HCI Reset | `mailbox::probe` |
| M4 `0x40005e4c` (blob A) | Sleep: clears `0x8b0002e4` bit 22 and `0x8b000324` bits 2, 3, runs `wfi`, sets them again on wake | Stage 1 sets them: power cut during sleep leaves them cleared, then `ec` |
| ps `0x3c27e` | Bluetooth off: also clears `0x8b0002c8` bit 11 and `0x8b000324` bits 0, 2, 3, and sets ADI `0x8200146c` bit 0 | `stop_pairing` omits these. The full stock order with its goodbye command broke later starts (observed) |

## Build & Tooling

| Command or file | Use |
|---|---|
| `tools/bt_extract.py [user.bin]` | Checks the two accessors and cuts out the blobs. It writes to `out/bt`; the build reads `build/bt` |
| [`build.rs`](../../os/platform/sc6531/build.rs), `BT_BLOB_DIR` | Embeds `blob_a.bin` and `blob_b.bin`, by default from `build/bt`. Without them the build passes and the start returns `e0` |
| `tools/bt_params.py` | Replays the stock parameter packing in Unicorn |
| `tools/e281 ram-build`, `ram-cycle` | RAM build and trial without writing flash |
| `tools/e281 run btlast` | Reads the last result from the phone |
| `tools/bt/opp_send.swift` | Sends a file from a Mac over OPP |
| `cargo test --offline -p sc-bluetooth` | Protocol tests |
| `cargo test --offline -p sc-kernel --test bluetooth` | Session tests |

The blobs are vendor binaries. Never commit them.

## Open Hypotheses / TODO

- Bluetooth start from a flash build has no recorded phone run (E-BT-36).
- The power domain sometimes stops at state `0x12`. Off and on again helps; the cause is unknown.
- The meaning of vendor command `0xfca1` and of the 13-byte block (`0xfcdb` in stock) is unknown.
- M4 `0x1000cf56` writes `0x5a5a` to `0x301003f0` and loops forever, which looks like a crash marker. We do not read it.
- Stock sets parameter byte 252 to 1 when `[0x042ca56c]` = `0xd09`, and clears bit 3 of NV byte 66 when `0x042d2670` is nonzero. Neither value has been read on a phone started by stock firmware.
- Not confirmed on a phone: headset buttons in Music (`EV_MEDIA`), a file offered while an app, recording or call is active (simulator only), search and file transfer since the controller's memory was reduced.
- FM to a headset ran dry once for about 0.14 s; the cause is unknown (E-BT-39).
