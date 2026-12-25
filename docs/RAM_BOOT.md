# RAM Bootloader Spec

- [ ] Lab build for trusted USB host; OS-privilege execution.
- **Refs**: [Debug Guidelines](DEBUG.md), [Bluetooth](BLUETOOTH.md).

## Setup (macOS)

- [ ] Deps: nightly Rust + `rust-src`, ARM binutils, OpenSSL (Ed25519), Python + PyUSB in `$UNIFLASH_DIR/venv`.
- [ ] Env overrides: `E281_OPENSSL`, `E281_RAM_KEY`.
- [ ] Key: `~/.config/e281/ram-v1.pem` (0600, outside Git); auto-generated on first resident build if absent; back up before install; key rotation requires matching resident reinstall; never publish keys, dumps, or screenshots.
- [ ] Signature check runs only in `ram-resident`; release check: `make check-release`.
- [ ] PSRAM load does not write NOR; flash settings save disabled; SD writes allowed; BT included if images exist in `build/bt`.

## Install & Recovery

- [ ] Backup first: `tools/e281 backup --manual` (connect with `CALL` on prompt; store verified copy outside repo).
- [ ] Build resident once: `tools/e281 ram-resident`.
- [ ] Flash full 4 MiB (skip if resident active): `tools/e281 cycle --write --build-id <id>` or `tools/e281 cycle --write --manual --build-id <id> regs:usb shot` (do not disconnect power during write).
- [ ] Post `END 0xa4`: wait for verify prompt, unplug USB 5 s, reconnect with `CALL`; if exited, run `tools/e281 verify --manual <id>` (do not retry write on timeout).
- [ ] Key mismatch: verify original PEM path.
- [ ] Interrupted RAM cycle: wait for OS boot, check `tools/e281 info`; power-cycle without `CALL` if hung; approve macOS USB prompt; `USB Debug Configured` alone does not prove target image boot.

## Commands

```sh
tools/e281 info
tools/e281 run key:ok wait:500 shot
tools/e281 ram-cycle regs:usb shot key:ok wait:500 shot

```

* [ ] Build only: `tools/e281 ram-build`.
* [ ] Return to resident (role 1): `tools/e281 reboot` (no `CALL`), wait for receive window, check `tools/e281 info`.
* [ ] Artifacts/PNGs: `build/debug/<id>/`.

## Flashing

* Keep USB connected, release `CALL`, run `tools/e281 ram-cycle regs:usb shot`.
* Host builds/signs, verifies key via EDB1 op 7, requests watchdog, waits on same USB port; requires ID match and role 2 (`trial`).

## Protocol

* [ ] Pre-MMU wait: 5 s; idle timeout: 3 s; transfer timeout: 90 s.
* [ ] USB: OUT `0x02`, IN `0x83`, 64-byte LE frames.
* [ ] Frame layout: after `RAM1` + `u32` offset, 56 bytes; ACK echoes first 8 bytes + status at byte 8.
* [ ] Header (`0xfffffff0`): `E281RAM1`, `u32` length, base `0x04300000` `u32`, 40-byte ID.
* [ ] Payload: sequential from 0; trial slot: 1 MiB; error returns control to resident.
* [ ] Trailers (`0xfffffff1`, `0xfffffff2`): 2x 32-byte Ed25519 signature over SHA-256 of header + exact image bytes (zero-padding excluded).
* [ ] Status codes: `0` ok, `1` timeout, `2` format, `3` size/base, `4` order, `5` signature, `6` entry, `7` watchdog.
