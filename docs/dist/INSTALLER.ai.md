---
status: active
canon_ref: docs/guides/CANON.all.md
---

# Phone profile and web installer

## Scope & Layer

- `BUILD_OPS`, `soc:sc6531e`: what a phone is made of, read from its own firmware (`tools/profile`), and a page that copies a phone over WebUSB and shows it (`tools/installer`). The page **only reads**. Nothing installs yet; our system can be started from RAM.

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
- **Copy**: 4 KiB blocks with a sum each; then the phone sums the flash once more, 256 KiB at a time. A difference = no copy is given.

## Entrypoints & Refs

- `make installer` -> http://localhost:8765; `make installer-test`; with `STOCK_FLASH`, `SIGMA_FLASH` real dumps too
- `tools/installer/test/reader_emu.py <dump> [read|start|sound|image]`: the real `reader.bin` on Unicorn, without a name all parts side by side (90 s)
- `tools/profile/tests/e281.rs`: with `STOCK_FLASH`, the found GC9307 commands equal `os/drivers/lcd/gc9307`

## Hard Constraints

- WebUSB: Chrome and Edge, https or localhost. Windows needs the WinUSB driver for `1782:4d00`.
- One stage on purpose: the permission for a device without a serial number ends when it disconnects.
- Dumps hold IMEI and contacts: they never leave the computer. A profile holds neither.
- `usb/` is public domain code of `spreadtrum_flash`, unchanged. The vendor's FDLs are not used and must not be shipped.

- `build/installer/losos.bin` is `build/e281.bin`: it carries the Bluetooth and DSP parts extracted from the vendor's dump. Local only; a public page needs an image without them.

## Open Hypotheses

- **Start from RAM on the Sigma, real phone, 2026-12-29** (reported by the user): both panels show the trial picture, then our system starts. Sound was off in that run.
- **Sound on the Sigma, real phone, 2026-12-29**: "works" (reported by the user; which amplifier, which level, and whether in the trial, in the system or both was not said, no report file). From its firmware: codec defaults equal to the E281's, the loudspeaker routine identical (`0x63ef8`, E281 `0x784e8`), and no line of its GPIO table (`0x80f8c`) switched by sound code: no outside amplifier is known.
- Sigma GPIO table, by who switches it: 2 = power-down of the second camera, 3 = from camera code (number 9) and as number 84, probably a flash or torch, 21 = with a driver that looks like the FM receiver's (E281 the same), 52 and 53 = camera as on the E281. Inferred.

- Emulator, 2026-12-28: with `--own` and the vendor's 2.7 MB erased the OS starts, same picture as before, no sampled instruction below `0x100000`. Not on a phone yet.
- **Sigma X-style 281, real phone, 2026-12-28**: the page copied it; `boot.rs` started from internal RAM; PSRAM id 6, 4 MiB without an error; 20 named keys and 2 extra ones at the places of the profile (0x1f, 0x2b, 0x2c never pressed). Main panel `0x9307` (GC9307), **picture seen**; second `0x9106` (GC9106) answers, its light is GPIO 24 (main: GPIO 1; the vendor lights only one, by the lid at GPIO 0), picture not seen yet. Volume keys `0x24` up, `0x25` down.
- **E281, real phone, the same day**: the whole trial passed, picture included; the right one of its five panels was chosen.
- The copy differs from the UniFlash dump in 5 sectors (`0x3dd000..0x3df000`, `0x3e7000`, `0x3ff000`): probably what the vendor's software writes when it runs in between. Check: two copies without a start in between.
- Seen on one phone: `1782:4d00` with `bcdDevice` 0x0001 for some seconds does not answer the handshake, 0x0202 does.
- Which panel is really built in must be asked from the panel (its id); the firmware lists those of other phones too: E281 five of 240x320, Sigma X-style 281 three of 240x320 (main), two of 128x160 (second).
- Camera names in the firmware are a hint: the E281 names GC6153 and has a BF30A2.
- Two phones are too few. Missing for installing: where calibration and settings lie, PSRAM kinds, a table-driven panel driver, 128x160 screens.
