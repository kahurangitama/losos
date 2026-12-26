# SC6531E BootROM (E281)

## 1. Overview & Boundaries

The ARM9 mask ROM (88 KiB IROM) selects UART download, USB download or SPI NOR boot before any of our code runs.
Our side of the boundary is the watchdog reset that re-enters it (`os/platform/sc6531/src/watchdog.rs`), the RAM loaders it accepts (`tools/debug/loader.py`) and the stock reset path that it starts from NOR.
FDL1/FDL2 and the Bluetooth Cortex-M4 ROM are out of scope.

- **Entry without touching the cable:** watchdog reset with CALL held. This was seen on the phone.
- **No software-only entry is known.** The mode selector reads the physical key and strap, not a flag left by the OS.
- ROM offsets below are from a private E281 dump (chip ID `0x65620001`) with ROM mapped at 0. Names describe roles; there are no symbols.

## 2. Memory Map, ABI & Hardware Invariants

| Address | Meaning |
|---|---|
| `0x00000000–0x00015fff` | IROM when remap = 1; NOR when remap = 0 |
| `0x10000000` | The other one of the two |
| `0x205000e0` | bit 0 = remap; bit 1 = strap input, 0 forces USB; bit 2 = PTEST path |
| `0x40000000` | ROM progress/status flags (`0x20d8`) |
| `0x40000004–0x40000023` | Two IRAM stubs copied from ROM `0x2c10` |
| `0x40001d24` | Initial ROM stack pointer (SVC, IRQ and FIQ masked) |
| `0x40002000` | Retained boot record, 44 bytes (below) |
| `0x40004000` | FDL1 load address |
| `0x81003004` | 1 ms counter used for ROM timeouts |
| `0x84000000`, `0x83000000` | UART1, UART0: RX `+4`, status `+0xc` |
| `0x87000000` | Keypad: CTRL `+0`, RAW `+8`, CLR `+0x10`, POLARITY `+0x18`, DEBOUNCE `+0x1c`, CLKDIV `+0x28`, STATUS `+0x2c` |
| `0x8b000228` | Selected channel, written by ROM (USB = `0x5a00`) |

**Retained boot record.** The ROM checks it and then executes it:

| Offset | Field | Stock value |
|---|---|---|
| `+0x00` | magic | `0xff525354` |
| `+0x04` | u16 entry offset | `0x1c` |
| `+0x06` | u16 payload size | `0x10` |
| `+0x08` | SHA-1 of the payload, bytes swapped within each word | 20 bytes |
| `+0x1c` | ARM payload | store `r0` to `0x205000e0`, jump to 0 |

**Invariants**

- `0x8b000228` is a result, not a request, and may be stale after a NOR boot. Do not use it to detect the mode.
- The key test is `(RAW & 1) && (STATUS & 0x77) == 0`: slot 0, column 0, row 0. On the E281 that is CALL (`vendor/ergo/e281/src/main.rs`). A synthetic OS key event cannot satisfy it.
- Pin settings do not survive into download mode: ROM values replace those set by `hw::apply_pinmap`. Snapshots after watchdog and cold entry are identical.
- Do not call ROM offsets from the OS. They rely on ROM mapping, stack, IRAM and peripheral state.
- Do not corrupt the NOR header to force download. That branch has never been tested on the phone.

## 3. Execution Flow (Critical Path)

1. **Reset** `0x0000` → `0x0020`: set up the stack, copy the stubs, clear IRAM up to `0x40001dab`, enter Thumb at `0x1e32`.
2. **PTEST** `0x20c8`: if `0x205000e0` bit 2 is set, call the pointer at `0x20500164`.
3. **Peripheral init** `0x22e8`: UART, keypad (`0x1fdc`), NOR (`0x2294`).
4. **Secure boot** `0x2112`: enabled when efuse block 2 bits 0 and 1 are both set.
   - Disabled: go to the download selector.
   - Enabled: skip download, compare the NOR SHA-1 with the efuse hash (`0x2160`), and hang at `0x1c36` on a mismatch. An E281 that reaches the downloader is not on this path.
5. **UART** `0x1cd2`: three `0x7e` bytes on one channel within about 80 ms. UART1 is checked before UART0, and both before USB. The datasheet (§10.2) describes USB first.
6. **USB decision** `0x2080`, first match wins:

   | Condition | Result |
   |---|---|
   | `0x205000e0` bit 1 clear | USB |
   | CALL pressed after a 20 ms wait | USB |
   | Record magic at `0x40002000` | no USB |
   | NOR word `0x10000020` = `0x36353632` | no USB |
   | anything else | USB |

7. **USB download** `0x16ec`: wait up to 16 s for sync `0x7e`, answer with version `SPRD3`, then handle packets at `0x1658`. On timeout the ROM continues to step 8.
8. **Boot** `0x1c16`: with a valid record, jump to its entry in ARM state. Otherwise the stub at `0x40000014` clears `0x205000e0` and calls address 0, now NOR.

**Our watchdog entry:** `watchdog::arm_debug_reset` → hold CALL through the reset (about 20 s) → ROM → FDL1 → FDL2. The host tool refuses loader traffic unless USB re-enumerates on the same port.

## 4. Vendor Firmware Evidences (Disasm References)

Files are in `vendor/ergo/e281/re`.

| Адреса / Символ вендора | Що робить у стоковій прошивці | Вплив на наш код (файл/символ) |
|---|---|---|
| `0x00000020` | Header word `0x36353632` | ROM boots NOR only because of it; images must keep it |
| `0x00000024` → `0x90b34` | Reset vector and reset handler | The first word of the handler is our branch to `sc_boot_entry` (`RESET` in `tools/mkapp/src/flash.rs`) |
| `0x90b6c` | Sets SP to `0x40002000` | The early stack ends just below the record |
| `0x90c14` | `b 0x564`, the C runtime and scatter-load | `HOOK` in `tools/mkapp/src/flash.rs` replaces it, so stock scatter-load does not run |
| `0xa6bd0` | Scatter entry: `0xb0d94` → `0x40002000`, `0x2c` bytes | Installs the boot record; skipped when our OS boots |
| `init_40002000.S` | The record itself; its SHA-1 matches the payload | Format in section 2 |
| `0xbea6` → `0x91ef8` → `0x400000a8` | Writes 1 to `0x205000e0`, jumps to the address in `r0` | Confirms bit 0 = remap; not used by us |
| `0x9693c–0x96a48` | Pin table: `0x8c00013c`/`148` = `0x2014`, `0x8c0001b4` = `0x2045`, `0x8c0001b8`/`1bc` = `0x2044` | Same values as `hw::apply_pinmap`, unlike the ROM's |

## 5. Build & Tooling

| Command | Purpose | Phone |
|---|---|---|
| `tools/e281 backup [--manual]` | Enter ROM, load FDLs, read NOR, return to the OS | yes |
| `tools/e281 probe-rom` | Watchdog reset, report whether ROM appears | yes |
| `tools/e281 run regs:bootpads` | Read boot pads from the running OS | yes |
| `sh tools/bootrom/build.sh [read\|pads]` | Build the RAM readers; needs `FDL_SRC` | no |
| `tools/bootrom/capture.py [--disconnected]` | Dump IROM twice and compare | yes |
| `tools/bootrom/pads.py --compare` | Compare pads after watchdog and cold entry | yes |
| `tools/bootrom/watch.py --watchdog` | Test watchdog + CALL entry | yes |
| `tools/bootrom/disassemble.py <irom.bin>` | ARM and Thumb listings; needs `capture.json` beside the dump | no |
| `tools/bootrom/replay.py <irom.bin>` | Replay the selector in Unicorn | no |
| `python3 -B -m unittest discover -s tools/bootrom` | Host tests | no |

- Hardware scripts need the UniFlash Python environment; `replay.py` needs `unicorn`.
- `watch.py` consumes the ROM handshake, so do not run it before a loader in the same session.
- After `capture.py` or `pads.py`, power cycle without CALL to return to the OS.
- Dumps and listings are private: keep them in the ignored `build/bootrom`.
- Reference dump SHA-256: `6b0b520002dd9bda5d9c10b2efa582c0bee3ef9dc4ca7006be611dc481f1b3e8`.

## Open Hypotheses / TODO

- `0x205000e0` bit 1 is the `usb_dload_en` strap (U1TXD), and it may not be reachable on the E281 board.
- `0x205000e0` bit 2 is the PTEST strap.
- An erased or damaged NOR header leads to USB download without a key.
- A flash chip left in QPI has the same effect: after a watchdog reset the ROM cannot read the header and stays in USB download, the screen is dark (seen on the phone). Only the loss of power ends QPI. `nor::speed::before_reset` therefore goes to quad reads while the watchdog runs.
- IRAM at `0x40002000` survives a watchdog reset, so a record written by the OS would be executed by the ROM.
- Remap = 1 followed by a jump to 0 re-enters the ROM from software.
- `HWRST_RTC` (`0x8200157c`) keeps old bits set across writes; the traced selector does not read it.
- The stock string `AUTODLOADER` (`0xa64c4`) belongs to a software download request.
