# RAM Bootloader Spec

## Setup (macOS)
- [ ] Prerequisites: nightly Rust (`rust-src`), ARM binutils, OpenSSL (Ed25519), Python + PyUSB in `$UNIFLASH_DIR/venv`.
- [ ] Env vars: `E281_OPENSSL`, `E281_RAM_KEY`. Ref: [DEBUG.md](DEBUG.md).
- [ ] Private key: `~/.config/e281/ram-v1.pem` (`0600`), outside Git. Generated on first `ram-resident` if absent; backup before install. Key rotation requires matching resident reinstall.
- [ ] Do not publish key, dumps, or screenshots.
- [ ] Manual backup (no debug console): `tools/e281 backup --manual` + CALL; store outside repo.
- [ ] Resident install (overwrites 4 MiB; skip if active): `tools/e281 ram-resident` -> `tools/e281 cycle --write --manual --build-id <id> regs:usb shot`. Keep power connected.

## Daily Workflow
- [ ] Run from repo root.
- [ ] Build only: `tools/e281 ram-build`.
- [ ] Trial cycle (keep USB, release CALL): `tools/e281 ram-cycle regs:usb shot`. Signs image, verifies key via EDB1 op 7, requests watchdog, expects ID + role 2 (`trial`). Artifacts/PNG: `build/debug/<id>/`.
- [ ] Return to resident (role 1): `tools/e281 reboot` (no CALL), wait for window, verify `tools/e281 info`.
- [ ] Commands:

```sh
tools/e281 info
tools/e281 run key:ok wait:500 shot
tools/e281 ram-cycle regs:usb shot key:ok wait:500 shot
```

## Security & Constraints
- [ ] Signature check runs only in ram-resident; normal firmware: make check-release. Signed code has OS privileges.
- [ ] PSRAM load does not write NOR; flash settings save disabled; SD writes allowed.
- [ ] Bluetooth included if local controller images exist in build/bt.

## Recovery
- [ ] After END 0xa4: wait for verify prompt, replug USB with CALL after 5 s, or run tools/e281 verify --manual <id>. Do not retry write on timeout.
- [ ] Key mismatch: verify original PEM path.
- [ ] Interrupted ram-cycle: wait for boot, check tools/e281 info; power-cycle without CALL on hang.
- [ ] macOS: allow device connection. USB Debug Configured alone does not confirm target image boot.

## Protocol
- [ ] Timing: pre-MMU wait 5 s, pause limit 3 s, transfer 90 s.
- [ ] Transport: USB OUT 0x02, IN 0x83, 64-byte little-endian frames.
- [ ] Framing: after RAM1 + u32 offset, 56 bytes payload. ACK echoes first 8 bytes + status at byte 8.
- [ ] Header (0xfffffff0): E281RAM1, length u32, base 0x04300000 u32, ID (40 bytes).
- [ ] Payload: sequential from 0. Footer frames 0xfffffff1 and 0xfffffff2: 2x32-byte Ed25519 signature over SHA-256(header + exact image bytes); zero-padding excluded.
- [ ] Trial region: 1 MiB. Errors return control to resident.
- [ ] Status codes: 0 ok, 1 timeout, 2 format, 3 size/base, 4 order, 5 signature, 6 entry, 7 watchdog.

## Verification (E281, 2026-12-20)
- [ ] Resident 20261220-202243-d14268d6: post-END 0xa4 timeout required CALL replug for read; 4,194,304 bytes matched.
- [ ] ram-cycle (no CALL/replug): 20261220-203007-98d5917f (521,308 bytes, 16.2 s to ACK); regs:usb and shot OK.
- [ ] reboot without transfer: info returned resident ID.
- [ ] Truncated transfer & bad signature verified in ARM emulation.
