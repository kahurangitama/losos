# Caviar App Store Spec

- Shell page: install, update, delete apps from static repository vs `/apps`.
- State: GPRS HTTPS test build (`store`, 2026-12-24); simulator HTTP `localhost`; off by default in release.

## Repository

- [ ] Build: `make store` (device) / `make store-sim` (simulator).
  - [ ] `en.txt`, `uk.txt` (fallback `en.txt`).
  - [ ] `icons.bin` (24x24, list order, LZMA).
  - [ ] `apps/<id>-<version>.cvr` (signed).
- [ ] Index format: `CAVIAR 1 <icons.bin CRC-32 hex>`, tab-separated `id`, `version`, `min_os`, `size`, `permissions` (hex), `name`, `about`, terminator `end`. Limits: max 46 apps, 12 KB.
- [ ] Metadata source: `apps/*/metadata.json`; bump version for updates (build warns).
- [ ] Index unsigned (spoofing cannot bypass package signature).
- [ ] Publish: `https://kahurangitama.github.io/caviar/` (`kahurangitama/caviar`, `main`); `make apps store`, copy `build/store`, commit, push. Unread by firmware.

## Keys

- [ ] Ed25519 signature over full `.cvr` (`docs/CAVIAR.md`).
- [ ] Firmware pubkeys: `os/store/keys/main.pub`, `spare.pub`.
- [ ] Private keys: `~/.config/caviar` (`CAVIAR_KEY=`); spare offline. Manual card copies unsigned.

## Device Behavior

- [ ] List loads on open; install on key press; no background work; Back/End/call pauses and resumes.
- [ ] Download to `/apps/<CRC>.PRT`; precheck free space; verify signature, id, version, size before replace.
- [ ] Offline cache: `/STORE` (list + icons).
- [ ] Reject `min_os` higher than current OS.
- [ ] Delete removes package only (data retained); firmware apps undeletable (newer store version overrides on card).

## Code

- [ ] `os/store`, `os/shell/src/caviar.rs` (`serve`), `os/hal` (`http_get`, `http_poll`, `http_stop`), `tools/mkapp/src/store.rs`.

## Verification

- [ ] `make store-sim && make store-serve` (`127.0.0.1:8017`).
- [ ] `cd tools/sim && cargo run -- --sdcard DIR --keys "wait500,softl,wait500,5,wait1500,snap" --out OUT` (tile index varies).
- [ ] `cargo test -p sc-store`; `cargo test --test store` (`tools/sim`).
