# Vibration motor

Driver: `os/platform/sc6531/src/vibra.rs` (register logic and its tests in `os/hal/src/vibra.rs`). HAL: `Platform::set_vibrator`,
`vibrator_on`, `vibrate(ms)`. Test: Settings > Tests > **Vibrator** (one 300 ms pulse).

## Evidence

| ID | Claim | State | Source |
|---|---|---|---|
| E-001 | The motor is fed by the analog die's VIBR LDO (`VIBR_OUT`): 1.8..3.3 V, 100 mA, off after reset, 80 us turn-on | Observed (documentation) | datasheet kb p846 |
| E-002 | `VIBR_CTRL` is at offset 0x144 of the analog block based at 0x8200_1400, so **0x8200_1544**; bit 8 `LDO_VIBR_PD` (1 = off), bit 9 `SLP_LDOVIBR_PD_EN`, bits 7:0 `LDO_VIBR_V` = 1.2 V + 10 mV x n; reset 0x3b4 (off, 3.0 V) | Observed (documentation) | datasheet kb p889, p942-943 |
| E-003 | The stock firmware's LDO power table contains register 0x8200_1544 twice: id 0x28 with mask 0x100 (bit 8) and id 0x2c with mask 0x200 (bit 9) | Observed | `~/gigos/ergo_e281/src/init_042ca4e8.S` @042ce4d8, `ps.S` @0009ab74 |
| E-004 | The LDO register offsets agree with other known registers of that block (CHGR_STATUS 0x15c = 0x8200_155c, MODULE_EN0 0x08 = 0x8200_1408, both already used by the drivers) | Corroborated | repo code vs. datasheet |
| E-005 | The E281 has a vibration motor wired to this LDO | **Unknown** (the stock firmware has a vibrator service, strings `SetVibrator_Timer`, `VIBRATE SRV`, but a phone test has not been done) | |

## Driver

* `set(on)` writes `0x2b4` (on, 3.0 V) / `0x3b4` (off). Sleep power-down stays enabled so light sleep cannot leave it running.
* `pulse(ms)` turns it on and records a deadline (at most 2 s per pulse); `Platform::idle` ends it (it also shortens its sleep to
  wake at the deadline), so a pulse needs the normal event loop to be running.
* `set_voltage(mv)` 1800..3300 mV changes the strength (E-002 encoding); not exposed in the UI yet.
* The register is written whole, not read-modified: the reserved bits read 0 and the reset value is known.

## Pending (needs the phone)

1. Settings > Tests > Vibrator: the motor should buzz once for about 0.3 s. If nothing happens the board may route the motor
   elsewhere (E-005): then look at the stock board table for a vibrator GPIO.
2. Strength at 3.0 V vs lower voltages (`set_voltage`), once (1) works.
3. Validated so far: host unit tests (register values, wrap-safe deadline) and the firmware builds. No hardware, no emulator model.
