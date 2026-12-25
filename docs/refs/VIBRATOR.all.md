# Vibration motor

## Overview & Boundaries

The Ergo E281 driver controls the motor through the SC6531E analog die's `VIBR_OUT` LDO. The [SC6531E platform implementation](../../os/platform/sc6531/src/periph.rs) implements `Platform::set_vibrator`, `vibrator_on`, and `vibrate` through the Rust [driver](../../os/platform/sc6531/src/vibra.rs). `vibrator_on` reports the driver's software state.

## Memory Map & Hardware Invariants

`VIBR_CTRL` is at ADI address `0x8200_1544` (ANA base `0x8200_1400` + `0x144`). Register and electrical specifications are in the SC6531E/SC6531M datasheet ([PDF p. 846](../library/SC6531E.pdf#page=846), [p. 889](../library/SC6531E.pdf#page=889), [pp. 942–943](../library/SC6531E.pdf#page=942), printed pp. 866, 909, 962–963).

| Bits | Field | Contract |
|---|---|---|
| 9 | `SLP_LDOVIBR_PD_EN` | Sleep power-down enable. The driver always writes 1. |
| 8 | `LDO_VIBR_PD` | 1 powers down the LDO. |
| 7:0 | `LDO_VIBR_V` | Voltage is 1,200 mV + 10 mV × code. The driver clamps requests to 1,800–3,300 mV before encoding. |
| 31:10 | Reserved | Read-only, reset to zero. The driver writes zeros to these bits. |

The LDO resets off at `0x3b4`, with the voltage programmed to 3.0 V. At that voltage, the driver writes `0x2b4` to start and `0x3b4` to stop. It writes the complete value through [`adi_write`](../../os/platform/sc6531/src/hw.rs). The datasheet lists 100 mA output current and a typical 80 µs turn-on time.

## Execution Flow

- The [driver](../../os/platform/sc6531/src/vibra.rs) owns motor state in the single-core, non-ISR context. `set_voltage` updates the programmed voltage immediately if the motor is on, or saves it for the next start.
- A timed pulse requests 1–2,000 ms and records a deadline on the wrapping millisecond counter. The [event loop](../../os/kernel/src/lib.rs) calls [`Platform::idle`](../../os/platform/sc6531/src/periph.rs), which limits its wait against that deadline and services the motor after the wait. Pulse completion depends on idle servicing. Explicit off clears the deadline.

## Vendor Firmware Evidence

Addresses are the values printed in the [init](../../vendor/ergo/e281/re/init_042ca4e8.S) and [PS](../../vendor/ergo/e281/re/ps.S) listings.

| Vendor address / symbol | Stock firmware evidence | SC6531E driver |
|---|---|---|
| init `0x042ce4d8` and PS `L_00031a34`, `L_00031a7e` | Power-table row `0x28` stores the register at `+0x04` and mask `0x100` at `+0x08`. The Thumb handlers load those fields and clear the mask with `bics` at `0x00031a6a` or set it with `orrs` at `0x00031ab4`. The ADI writer stores the result at `0x0000a568`. | `VIBR_CTRL` and bit 8 in [`ctrl_value`](../../os/hal/src/vibra.rs). |
| PS `0x0009ab74`; `L_00031968` | Configuration row `0x2c` stores the register at `+0x04`, mask `0x200` at `+0x08`, and zero at `+0x0c`. The Thumb loop uses 24-byte rows and clears the mask for this row via `bics` at `0x0003199a`. | The same bit 9 mask appears in [`ctrl_value`](../../os/hal/src/vibra.rs), where the driver sets it on every write. |
| init `0x042ce700` and PS `L_000468a8`, `L_000318e8` | Voltage-table row `0x28` stores the register at `+0x0c`, 3,000 mV at `+0x10`, a 10 mV step at `+0x18`, and base code `0xb4` at `+0x2c`. The Thumb setter looks up the ID in 52-byte rows and replaces the register's low byte with the computed code at `0x00031954`–`0x00031960`. | The 3,000 mV default and low-byte encoding in [`ctrl_value`](../../os/hal/src/vibra.rs). |

## Verification

- Host tests for register encoding and deadline wraparound run with `cargo test --locked -p sc-hal vibra::tests`.
- On-device smoke test from the [service menu](../../os/shell/src/tests.rs) (`#*56767*#`) → **Vibrator** requests one [300 ms pulse](../../os/shell/src/testrun.rs).

## Open Hypotheses / TODO

- Measure how reducing the LDO voltage from 3.0 V affects vibration strength on the E281.
