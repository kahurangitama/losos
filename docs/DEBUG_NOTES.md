# E281 Hardware Evidence & Notes

## Protocol v1 (EDB1)
- VID/PID: `1209:0001`, interface `ff/65/01`.
- Request (16 B LE OUT): `EDB1`, opcode, `0`, `u16` seq, `u32` arg, `u32` duration.
- Reply (64 B IN): echoes first 8 B, status at byte 5.
- Opcodes 1-5: `info`, `key`, `read32`, `screenshot` (+153,600 B IN), `watchdog reset`.
- Opcode 6: writes low 8 bits of `HWRST_RTC` (`0x8200157c`, RTC domain) guarded by `arg>>8 == 'RTC'`.

## Evidence & References
- **E-001** (`usbio.c`): MMIO `0x90000000`, EP0/EP2 OUT/EP3 IN.
- **E-002** (`uniflash.py`): partition `0x80000003`, flash write base `0x10000000` in FDL space.
- **E-004** (host): `cargo test --offline` (227 passed), `unittest` (7 passed). Build `20261220-173116-5ef30bb6` SHA-256 `c8c72f10213442624d08f41f3b78329276957f7c0210cb78868bbe2436240194`.
- **E-005** (backup, 2026-12-20): 4,194,304 B SHA-256 `f350c8f8d110f2b96d60a7ed44c13d56e0a010c049a46f0d2342378511ad1974`.
- **E-006** (`20261220-173750-a0ed327f`): `END 0xa4` zero payload; target SHA-256 `014b4acb8d58d09d6c0ba92d845e2c67c01dc7f710fff5d09e5a134baa2abbbb`.
- **E-007** (2026-12-20): 4,194,304 B matched in 12.5 s; `1782:4d00` (`ff/00/00`, `02/83`); INFO uptime 68,370 ms; `USB_CTRL/STS/CFG_VALUE` = `0x3/0x18101/0x1`; SHA-256 `f8810732dfbb4790445aafeb07e36f8bda7d7d6a507e845ad2d3d872b817f217`.
- **E-008** (build 0004): wrote ADI `0x82001480/84/88` USB/CAMD supply instead of watchdog.
- **Build 0005**: ADI base `0x82001040`, counter check before debug reset, rejects old magic; FDL2 SHA-256 `a9cf26abc322bde43674c7849657f0eef912ef936a55678495980acd25d078e8`.
- **Stock flash** SHA-256: `e6950e4838447f0956fc3747367ccc6e8540f892d1628c7f8cf1cc67831a96e0`.

## Hardware Results & BootROM Findings
- `20261220-183025-1cc7e171`: configured, `USB_CTRL=3`, `USB_STS=0x18101`, `CFG_VALUE=1`. Watchdog reset SoC (uptime `1293223` -> `40272` ms), no `1782:4d00` in 35 s without bootkey.
- `HWRST_RTC` (`0x8200157c`): status byte survives watchdog reset as sticky OR (`0xa5` -> `0xff`); SET byte clears. BootROM does not use `HWRST_RTC` for download mode.
- Related docs: [BOOTROM.md](BOOTROM.md), [RAM_BOOT.md](RAM_BOOT.md).
