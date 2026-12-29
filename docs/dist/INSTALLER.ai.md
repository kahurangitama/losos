---
status: active
canon_ref: docs/guides/CANON.all.md
---

# Phone profile and web installer

## Scope & Layer

- `BUILD_OPS`, `soc:sc6531e`: what a phone is made of, read from its own firmware (`tools/profile`), and a page that copies a phone over WebUSB and shows it (`tools/installer`). The page reads, tries, and starts our system from RAM. Installing and restoring are written and tested against a played phone and an emulated chip, **never on a real phone**; the buttons for both show only with `?install` in the address.

## Contracts

- `mkapp profile --orig dump.bin -o profile.json`; the same code as WebAssembly is `profile.wasm`. No model is known to it. What is not found is listed in `missing`, never guessed.

| Part | How it is found |
|---|---|
| Size | a dump that repeats itself is halved |
| Start of the vendor's software | word at `0x24`, behind the header `0x36353632` |
| Pins | longest run of `(pin register, value)` from `0x8c000004` to two words of ones |
| Lines at the start | two words of ones, then 12-byte entries: GPIO, level (halfwords), 0 = output, kind; `0xffff` ends it. Without them the Sigma has no light |
| Light of two panels | table of 16-byte entries: number, kind, polarity and GPIO, function. Number 3 = light; the entry with the same function = that of the second panel |
| Keys | 40 halfwords with each digit, `*`, `#`, Call once, a zero behind; place 0 is the key that the boot ROM asks for |
| Panels | structure: width, height, 1, 0, 2, times, functions. `init` and `sleep` are run (`thumb.rs`); sleep tells which function sends commands and which waits. Two panels on one bus: the function that asks for the id sets two GPIOs (`lines`), the other panel has them the other way round |

- **Program for the phone** (`reader/reader.c` + `check/`, 13 KB; stack top fixed at `0x40009000` by `usb/start.s`, 6 KB kept for it by `reader/reader.ld`): loaded to `0x40004000` by the boot ROM. Reads `0..0x16000` and `0x10000000..0x11000000`, sums, tells the chip id. From request 16 on (table in `check/src/lib.rs`): our own start (`boot.rs`) with a test of all 4 MiB of PSRAM, pins, panel, test picture, light, keys, sound. No write or erase code for the flash: `build.sh` fails if there is any.
- **Trial** (page): only a panel that answers with a known id gets commands (`recognise` in `phone.js`). The result is `phone-check.json`.
- **Sound** (requests 25, 26): the tone of `audio/bench.rs` on the loudspeaker, three beeps, amplitude 60 first, doubled only when asked for, refused above 1000. Amplifier B of the chip first, then A. When heard: the phone's own microphone measures it too (`microphone` in the report), and the passport gets `Part::Sound`, `Part::AmplifierA` if it was A, `Part::Jack` if the headset detector did not claim a headset. Without `Jack` the sound always goes to the loudspeaker.
- **Passport** (`sc_hal::phone`, 4 KiB in the image, its address at `0x30` of the image): pins, start lines, vendor key codes, main panel with commands. Made by `Profile::passport`; put in by `mkapp passport --orig dump --fw fw.bin -o out.bin` or `ready` in `phone.js`. An image without one is for the E281 and behaves as before. With one: camera, modem, Bluetooth, sound, torch and power bank are off until a `Part` bit says that they were tried on that board (GPIO 1 is the torch of the E281 and the light of the Sigma). `soc::phone()`, `soc::allowed(Part)`.
- **Start from RAM** (`check/src/launch.rs`, requests 32..34): the image goes to the end of the arena, the MMU shows it at `0x00100000`, `cpu::trial()` is true and nothing is written to the flash. The page offers it after a trial with a picture on the main panel.
- **Flash without the vendor's code**: `mkapp flash --own`. Sector 0 becomes ours: a jump to `sc_boot_entry`, and `0x36353632` at `0x20` for the boot ROM. Works on the dump of any phone, but the firmware in it is still that of the E281. `make flash` and `tools/debug/loader.py` keep the old way.
- **The phone's own part** (`own` in the profile, `tools/profile/src/own.rs`): from the first byte of its records to the end of the flash. Two signs must agree: the vendor's table near `0x3d8` (files from, flash end, records from, records to) and a chain of `id, length, data` there with records 1, 2 (radio) and 5 (IMEI). E281: `0x3a8000` (the maker's first set; in use `0x3b0000`), Sigma: `0x3c0000`. Never written.
- **Writer** (`tools/installer/write`, `nor/whole.rs`, requests 48..51): a program of its own, 16 KB at `0x04370000`, sent to the PSRAM after the trial. It looks for the records at the line itself, refuses an id it does not know and a locked status register (bit 7), sectors behind the line, and a first sector without the boot ROM's word. The vendor protects the lower 2 MiB (status `0x38`): before a write the volatile copy of the bits is cleared (`50h`, `01h`), so the lasting ones are back after the power was off. Writes only what differs, reads back. The end of the trial asks it for chip id, status and battery (`flash` in the report): that writes nothing.
- **Installing** (`installed` in `phone.js`): the flash must still equal the copy; one empty sector is written and emptied as a rehearsal, if there is one; the image from `0x100000`, sector 0 last; then the sum of the whole flash. Equal to `mkapp flash --own`. Our settings take `0x390000..0x3a0000`, so the line must lie behind that.
- **Restoring** (`restored`): from the backup file, only if the records in it equal those of the phone; sector `0x100000` last but one, 0 last, so a half-done one is recognised (`ours`). A flash with our system in it is never saved as a backup.
- **Broken off**: the boot ROM looks at the key before it looks at the flash, so the way in stays open whatever is written.
- **Copy**: 4 KiB blocks with a sum each; then the phone sums the flash once more, 256 KiB at a time. A difference = no copy is given.

## Entrypoints & Refs

- `make installer` -> http://localhost:8765; `make installer-test`; with `STOCK_FLASH`, `SIGMA_FLASH` real dumps too
- `tools/installer/test/reader_emu.py <dump> [read|start|sound|image|write]`: the real `reader.bin` on Unicorn, without a name all parts side by side (90 s)
- `tools/profile/tests/e281.rs`: with `STOCK_FLASH`, the found GC9307 commands equal `os/drivers/lcd/gc9307`

## Hard Constraints

- WebUSB: Chrome and Edge, https or localhost. Windows needs the WinUSB driver for `1782:4d00`.
- One stage on purpose: the permission for a device without a serial number ends when it disconnects.
- Dumps hold IMEI and contacts: they never leave the computer. A profile holds neither.
- `usb/` is public domain code of `spreadtrum_flash`, unchanged. The vendor's FDLs are not used and must not be shipped.

- `build/installer/losos-*.bin` are the local images: they carry the Bluetooth and DSP parts extracted from the vendor's dump. Never publish them.
- **Website**: `tools/installer/public.sh` makes `build/public` (site + `install/`) from the repository alone, without those parts and without a pin table; `.github/workflows/pages.yml` runs it and publishes. So calls and Bluetooth are missing in a system started from the website, on the E281 too.
- **Firmware for us** (`web/share.js`, `receiver/worker.js`: a Cloudflare Worker with an R2 bucket): only when the owner presses the button. The page cuts the flash at the line (`own`), or the last quarter if the line is not known, sends the maker's records (calibration) without the files behind them, and wipes the IMEIs (records 5, 377, 390, 484: 15 digits, half bytes swapped after a first `a`) and the Bluetooth address (401) wherever they stand. The IMEI is shown to the owner first, to compare; another one can be typed and is looked for too. The backup in the Downloads stays whole; a flash with our system is never sent, its contacts lie before the line. The receiver takes firmware shorter than the chip, with a sum that R2 checks, 100 a day and 1000 in all; it gives nothing back and keeps no address. It runs as `losos-firmware` in the owner's Cloudflare account (free plan); `npx wrangler deploy` in `receiver/`. `RECEIVER` empty = not offered. What is collected is the vendors' software: never publish it.
- The page has a Content-Security-Policy that lets it talk to its own files and the receiver only.

## Open Hypotheses

- **Start from RAM on the Sigma, real phone, 2026-12-29** (reported by the user): both panels show the trial picture, then our system starts. Sound was off in that run.
- **Sound on the Sigma, real phone, 2026-12-29**: "works" (reported by the user; amplifier B, at the lowest of the five levels, by a later report; the system itself not said). From its firmware: codec defaults equal to the E281's, the loudspeaker routine identical (`0x63ef8`, E281 `0x784e8`), and no line of its GPIO table (`0x80f8c`) switched by sound code: no outside amplifier is known.
- Sigma GPIO table, by who switches it: 2 = power-down of the second camera, 3 = from camera code (number 9) and as number 84, probably a flash or torch, 21 = with a driver that looks like the FM receiver's (E281 the same), 52 and 53 = camera as on the E281. Inferred.

- Emulator, 2026-12-28: with `--own` and the vendor's 2.7 MB erased the OS starts, same picture as before, no sampled instruction below `0x100000`. Not on a phone yet.
- **Sigma X-style 281, real phone, 2026-12-28**: the page copied it; `boot.rs` started from internal RAM; PSRAM id 6, 4 MiB without an error; 20 named keys and 2 extra ones at the places of the profile (0x1f, 0x2b, 0x2c never pressed). Main panel `0x9307` (GC9307), **picture seen**; second `0x9106` (GC9106) answers, its light is GPIO 24 (main: GPIO 1; the vendor lights only one, by the lid at GPIO 0), picture not seen yet. Volume keys `0x24` up, `0x25` down.
- **E281, real phone, the same day**: the whole trial passed, picture included; the right one of its five panels was chosen.
- The copy differs from the UniFlash dump in 5 sectors (`0x3dd000..0x3df000`, `0x3e7000`, `0x3ff000`): the vendor's software writes there when it runs. Settled: copies without a start in between are equal, and all differences lie behind `0x3c8000`.
- Seen on one phone: `1782:4d00` with `bcdDevice` 0x0001 for some seconds does not answer the handshake, 0x0202 does.
- Which panel is really built in must be asked from the panel (its id); the firmware lists those of other phones too: E281 five of 240x320, Sigma X-style 281 three of 240x320 (main), two of 128x160 (second).
- Sigma flash chip, asked by the trial on 2026-12-29: `ef4016` (Winbond, 4 MiB, as in the E281), status `0x38`.
- Camera names in the firmware are a hint: the E281 names GC6153 and has a BF30A2.
- Two phones are too few. Missing: PSRAM kinds, a table-driven panel driver.
- Small main displays (128x160, 120x160, 160x128): the page fetches `losos-<width>x<height>.bin` for the recognised main panel. They run in the emulator with a made-up passport; no such phone was tried, and the second panel of the Sigma is not used by the system.
