# Power bank (USB type A output)

## Overview & Boundaries

The Ergo E281 can charge other devices from its battery through a USB type A socket. Stock calls it "Mobile power". One GPIO enables the converter; nothing about it is read back.
The [kernel](../../os/kernel/src/powerbank.rs) owns the switch and the battery rules, the [platform](../../os/platform/sc6531/src/periph.rs) drives the pin, the shell only asks (Control panel > Power bank).

## Memory Map & Hardware Invariants

GPIO 18 = bank 1, bit 2, mask `0x4`, **active high**. Ball G19, reset state input with pull-down. The pad is already a GPIO in the stock pin table that `hw::apply_pinmap` copies.

| Address | Register | Driver operation |
|---|---|---|
| `0x8a00_0084` | `DMSK` | Set bit 2 |
| `0x8a00_0088` | `DIR` | Set bit 2, output |
| `0x8a00_0080` | `DATA` | Bit 2: 1 = on, 0 = off |

- The pin is driven low at every boot, on the crash screen and before power off.
- Start needs a measured battery of at least 3,700 mV and 25 %, and no charger. It stops at 3,300 mV, at 8 %, with a charger, or without a reading. It never comes back by itself.
- The cut-off runs in `System::next_event` every 2 s, so it also covers running apps. **An app that never asks for events is not covered.**

## Execution Flow

1. Control panel, Right on "Power bank" → `System::set_power_bank(true)` → measure, check, pin high.
2. `next_event` → `guard_power_bank` → measure; if a rule fails, pin low and the reason is kept.
3. The shell shows the reason in a toast, at the latest when the app has ended.

## Vendor Firmware Evidence

Dump SHA-256 `e6950e48…831a96e0`. Addresses are those of [`user.S`](../../vendor/ergo/e281/re/user.S) and [`ps.S`](../../vendor/ergo/e281/re/ps.S).

| Vendor address / symbol | Stock firmware evidence | Our code |
|---|---|---|
| PS `0x00096754` | Board table entry `5a 0 (1, 0x12) 0`: ID `0x5a`, type GPIO, active high, pin 18. Same format as the torch (`0x59`) | `POWER_BANK_GPIO` |
| PS `0x0000514a` | Sets device `0x5a` to the level in `r0` | `power_bank_set` |
| USER `0x081c4ba8` | Checks for 0 or 1, calls it through the veneer at `0x08243df0` | |
| USER `0x083232ee` | Toggle for "hold 0": state byte `0x042cce8f` (0 = on). Level 1 with text `0x4000077d`, level 0 with `0x4000077e` | |
| USER `0x080b8882` | Settings page: first item (ON) = level 1, second (OFF) = level 0 | |
| Resource text | `0x4000077a` "Mobile power", `0x4000077d` "Mobile power Turn On", `0x4000077e` "Mobile power Turn Off". ID = index in the table + 1 | |
| Resource text `0x4000077f..0x40000781` | "During charging, the function is not available" and two more. No code reference found | Our rules refuse while charging |

**Observed by running stock code** (not on the phone):
- Emulator, stock boot: `DMSK`, `DIR` set and `DATA` cleared for bit 2 of bank 1, 68 ms after reset, next to the torch pin.
- Unicorn, `0x083232ee` called three times: `DATA` = 4 with "Turn On", 0 with "Turn Off", 4 with "Turn On". The torch toggle, run the same way as a control, drives GPIO 1, which is proven on the phone.

## Verification

- `cargo test -p sc-kernel`: start rules, cut-off while waiting and while polling, reasons, refusal without touching the pin.
- Emulator, our firmware: on, off, refusal at 3.68 V, and a battery drop while Files runs: `DATA` bit 2 cleared at the next check.
- **Phone**, RAM trial `20261226-003232-9cd7c579`: with the cable in, it refuses with "Unplug the charger first" (screenshot). Without it, the output works and stays on (owner's report, 2026-12-26).

## Open Hypotheses / TODO

- The voltage at the socket is not recorded. Check: a USB meter without a load, then with a small one.
- The cut-off when a charger is plugged in while it is on is not reported from a phone.
- Limits under load are guesses. Check: battery voltage and percentage before and during a 500 mA load.
- Current limit, short-circuit protection and heat of the converter are unknown; the firmware cannot see them.
- Which of the pads `0x8c00_008c`, `0090`, `0098` belongs to G19 is not proven; all three are GPIO in the stock table.
