# USB Lab Console Spec

## Safety & Warnings
- `usb-debug` replaces mass storage; keep dumps and screenshots local.
- **Do not run watchdog test on build 0004 or older** (E-008: wrote ADI `0x82001480/84/88` USB/CAMD supply instead of watchdog). Use cold power cycle; install fixed build via manual BootROM.
- Never retry a write on timeout or readback failure; see [RAM Bootloader](RAM_BOOT.md).
- Single handset, single data cable, no path-changing hubs.

## Bring-Up Order
- Env: `STOCK_FLASH` (`~/gigos/flash.bin`), `UNIFLASH_DIR` (`~/Downloads/uniflash-master`, PyUSB venv), `BT_BLOB_DIR`, Apple Silicon nightly Rust.
- 1. Build offline: `tools/e281 build` -> `build/debug/<id>/` (do not flash stock template as live merge).
- 2. Manual backup (no NOR write): `tools/e281 backup --manual` + CALL -> `debug-backups/<id>/before.bin` (keep outside repo).
- 3. Initial full write (4 MiB, including boot): `tools/e281 cycle --write --manual shot`. Do not unplug during transfer.
- 4. Check `tools/e281 info`; verify USB state in Settings -> USB storage.
- 5. Probe ROM: `tools/e281 probe-rom` (20 s HW watchdog, polls `1782:4d00` for 35 s), then `tools/e281 backup`.
- 6. Full cycle: `tools/e281 cycle --write regs:usb shot key:soft_l wait:400 shot`.
- Pre-write check: live first 1 MiB matches stock except ARM branch at `0x90c14`; firmware payload starts at `0x100000`.

## Recovery
- `tools/e281 verify --manual BUILD_ID` (wait for disconnect prompt, replug with CALL; compares all 4,194,304 bytes against `image.bin`, resets on match).
- After `END 0xa4` timeout: reconnect for readback verification only.

## Optional Hub Power Control
- Dedicated single-port VBUS-cut hub ([uhubctl](https://github.com/mvp/uhubctl)): `tools/e281 backup --hub LOCATION:PORT` (5 s power cut). Never switch during I/O or with another tool owning device.

## Commands & Scenarios (No Flash)
```sh
tools/e281 info
tools/e281 run regs:clock regs:pads reg:0x8c000124 regs:usb
tools/e281 run shot key:soft_l wait:400 shot key:down:150 shot
tools/e281 run reg:0x90000054:1
tools/e281 reboot
