# Vibration Motor Spec

- **Driver**: `os/platform/sc6531/src/vibra.rs`; tests: `os/hal/src/vibra.rs`.
- **HAL**: `Platform::set_vibrator`, `vibrator_on`, `vibrate(ms)`.
- **Test**: `#*56767*#` > Vibrator (300 ms pulse).

## Evidence

- E-001: Analog die `VIBR_OUT` LDO (1.8-3.3 V, 100 mA, reset off, 80 us turn-on) — datasheet kb p846.
- E-002: `VIBR_CTRL` = `0x8200_1544` (base `0x8200_1400` + `0x144`); bit 8 `LDO_VIBR_PD` (1=off), bit 9 `SLP_LDOVIBR_PD_EN`, bits 7:0 `LDO_VIBR_V` = 1.2 V + 10 mV x n; reset `0x3b4` (off, 3.0 V) — datasheet kb p889, p942-943.
- E-003: Stock LDO table lists `0x8200_1544` twice: id `0x28` mask `0x100`, id `0x2c` mask `0x200` — `/vendor/ergo/e281/re/init_042ca4e8.S` @042ce4d8, `ps.S` @0009ab74.
- E-004: Offsets match `CHGR_STATUS` (`0x8200_155c`), `MODULE_EN0` (`0x8200_1408`).
- E-005: E281 wired to LDO — hardware test 2026-12-22.

## Driver

- `set(on)`: writes `0x2b4` (on, 3.0 V) / `0x3b4` (off); keeps sleep power-down enabled.
- `pulse(ms)`: max 2 s; terminated/woken by `Platform::idle` (requires event loop).
- `set_voltage(mv)`: 1800-3300 mV (E-002 encoding); unexposed in UI.
- Full-register writes (no RMW); reserved bits = 0; reset value known.
