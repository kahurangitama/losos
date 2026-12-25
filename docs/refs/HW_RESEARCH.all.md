# SC6531E peripherals on the Ergo E281

## Overview & Boundaries

This page holds the cross-driver hardware contracts of the E281 and the stock-firmware evidence behind them. The drivers are Rust `no_std` code in [`os/platform/sc6531/src`](../../os/platform/sc6531/src), reached through the [`Platform`](../../os/hal/src/lib.rs) trait. Register-level detail stays in each driver; analog-die registers (`0x8200_xxxx`) need the ADI helpers in [`hw.rs`](../../os/platform/sc6531/src/hw.rs): a read is a command plus a data poll, not a plain load.

## Memory Map & Hardware Invariants

| Block | Base | Driver |
|---|---|---|
| SDIO host | `0x2070_0000` | [`periph.rs`](../../os/platform/sc6531/src/periph.rs) |
| USB device controller | `0x9000_0000`, LDO `0x8200_147c` | [`usb.rs`](../../os/platform/sc6531/src/usb.rs) |
| GPIO, 5 banks of 16 pins | `0x8a00_0000` + bank × `0x80` | [`board.rs`](../../os/platform/sc6531/src/board.rs) |
| Audio: VBC, AUD, analog codec | `0x8200_3000`, `0x8a00_2000`, `0x8200_1380` | [`audio.rs`](../../os/platform/sc6531/src/audio.rs) |
| FM receiver, RF serial port | `0x8800_2000`, `0x8d00_0000` | [`fm.rs`](../../os/platform/sc6531/src/fm.rs), [`audio/fm.rs`](../../os/platform/sc6531/src/audio/fm.rs) |
| Camera: DCAM, I2C0 | `0x2020_0000`, `0x8600_0000` | [`camera.rs`](../../os/platform/sc6531/src/camera.rs), [`bf30a2.rs`](../../os/platform/sc6531/src/bf30a2.rs) |
| Bluetooth M4: shared memory, IRAM, code window | `0x3010_0000`, `0x4000_2800`, `0x0437_4000` | [`bt.rs`](../../os/platform/sc6531/src/bt.rs) |
| GSM DSP shared memory, SIM | `0x3000_0000`, `0x8900_0000` | [`dsp.rs`](../../os/platform/sc6531/src/dsp.rs), [`sim.rs`](../../os/platform/sc6531/src/sim.rs) |

### SD card

- DMA stops at every 512 KiB address boundary (`DMA_WINDOW`), so one transfer must not cross it.
- `write_multi_dma` ends each CMD25 with CMD12, then `wait_programmed` polls CMD13. The card is not ready before that.
- After identification the driver tries 4-bit + DMA + high speed (48 MHz), then without high speed, then 1-bit DMA. Each mode must read block 0 back equal; if none does, the card stays in 1-bit PIO. The mode that passed is reused after a re-identification.
- DMA goes straight to a 32-byte aligned buffer inside one window, otherwise through a 4 KiB bounce buffer.
- Looking for an absent card takes about a second, so [`removable.rs`](../../os/fat/src/removable.rs) retries at most every 20 s, when the menu is opened. Without a card, file calls return `NotFound`.

### USB

- Endpoint 0 is control, endpoint 2 is bulk OUT, endpoint 3 is bulk IN. FIFO words are big-endian, and the OUT FIFO is read in pairs of words.
- The host sees a disconnect only when the USB LDO goes off (`LDO_USB_REG0` bit 0 = 1). Clearing `USB_EN` or resetting the PHY is not enough.
- Mass storage and the `usb-debug` console share the one controller. Only one may own it at a time (`MSC_OWNS_USB`).

### Speaker amplifier

- Offsets are from the codec base. Amplifier A is bits `0x580` at `+0x00` plus bit 1 at `+0x20`; amplifier B is bit 0 at `+0x20`.
- The driver fixes B (`T_PA = 2`). Stock picks by ADC channel 6, but that reading was 2650 on one boot and 4095 on another, on either side of the threshold (`0xbff`).
- `probe_dma_full` found no "full" DMA channel on the phone. There is no link-list ring, so each push restarts the audio DMA. `write` collects 64 ms (`T_COAL = 2`) to keep restarts rare.

### FM receiver

- `+0x20` is `BAND_SPACE` and `+0x24` is `RFCTRL` in the datasheet. The driver's `RFCTRL` constant points at `+0x20`: the name is wrong, the address is right. Stock changes the same register for IQ calibration.
- Receiver sound joins the VBC behind the DAC gain, so `VBC+0x44` does not change it. Volume is the side tone gain (`VBC+0x78`/`+0x7c`): `0x18` is 0 dB, and a higher code is quieter by 0.75 dB per step.
- Codec `+0x20` bits 7 and 2 (`HEADPHONES`) also reach the loudspeaker, even with both amplifiers off.
- The ARM9 has no known way to receive RDS. See [RDS](#rds).

### Power bank

- `POWER_BANK_PIN` is `None`: the GPIO that enables the USB-A boost converter is unknown, and nothing is driven.
- [`powerbank.rs`](../../os/shell/src/powerbank.rs) allows a start from 3,700 mV and 25 %, and stops at 3,300 mV or 8 %. A connected charger blocks or stops it.

## Execution Flow

**USB start, debug console** ([`Console::initialize`](../../os/platform/sc6531/src/usb/debug.rs)): AHB clock bit 4 → `0x8b00_0220` bit 5 → LDO on → PHY reset released (`0x8c00_0000` bit 0) → `USB_CTRL` bit 1 (`SELF_PWR`) → `USB_CTRL` bit 0 (`USB_EN`).

**USB start, mass storage** (`power_on` in [`usb.rs`](../../os/platform/sc6531/src/usb.rs)): LDO on → `USB_EN`. It does not set the clock or the PHY reset itself.

**FM open** ([`fm.rs`](../../os/platform/sc6531/src/fm.rs)): clocks and RF front end → RC, DC and IQ calibration (first open only) → 47-entry register table → AGC table → calibrated IQ value. [`audio/fm.rs`](../../os/platform/sc6531/src/audio/fm.rs) measures the gain direction before anything is audible; an unclear result means silence.

**Bluetooth start** ([`bt.rs`](../../os/platform/sc6531/src/bt.rs)): copy blob A to shared IRAM → copy blob B to RAM → open the code window (`0x8b00_02a0`/`a8`/`b0`) → pulse the M4 reset (bit 26) → talk through the 1 KB shared memory.

## Vendor Firmware Evidence

Addresses are the values printed in the [PS](../../vendor/ergo/e281/re/ps.S) and [init](../../vendor/ergo/e281/re/init_042ca4e8.S) listings.

| Vendor address / symbol | What stock does | Effect on our code |
|---|---|---|
| PS `0x000486f6`, `L_0001139c` | Averages five conversions of ADC channel 6. Repeats up to five times until the smallest value is at least 10 × the spread, then compares with `0x00000bff` (literal at `0x00048b98`); `bls` selects state 3, otherwise state 4. | `speaker_select_reading`, `PA_THRESHOLD` in [`power.rs`](../../os/platform/sc6531/src/power.rs) |
| PS `0x0004845c` → `L_00048338`, `0x00048f1e` | State 3 (amplifier A): masks `0x80`, `0x100`, `0x400` at `0x82001380`, then mask 2 at `+0x20`. | Amplifier A bits in [`audio.rs`](../../os/platform/sc6531/src/audio.rs) |
| PS `L_00048f2e` | State 4 (amplifier B): mask 1 at `+0x20`. | Amplifier B bit, the default |
| PS `0x0003389e`–`0x000338d8` | Writes 16 to `0x20501080`, sets bit 5 at `0x8b000220`, calls the power helper `L_0000ab2c`, then ORs 2 and 1 into `0x90000000` in two separate writes. | `Console::initialize` in [`usb/debug.rs`](../../os/platform/sc6531/src/usb/debug.rs) |
| init `0x042ce478` | Power-table row `0x0e`: register `0x8200147c`, mask 1. | `LDO_USB_REG0` bit 0 = power down |
| PS `0x000229cc`, `0x00020e98` | Writes 47 address/value pairs with `str r3, [r4, #0]`. The pairs start at init `0x042cbea4`. | `TABLE` in [`fm.rs`](../../os/platform/sc6531/src/fm.rs); all 47 entries match |
| PS `0x000227b6`–`0x000227c8` | IQ calibration saves `0x88002000 + 0x20`, keeps the low 24 bits and ORs `0x64000000`. | `iq_calibrate` in `fm.rs`, on the constant named `RFCTRL` |
| PS `L_00020eba` | Loads the automatic gain table after the register table. | AGC set-up in `fm.rs` |
| PS `0x0003c23a`, `0x0003bd00` | Bluetooth start. Literals `0x40002800` (`0x0003bf84`) and `0x8b000280` (`0x0003bf8c`) give the blob A target and the control block. | `IRAM_DST`, `GLB_CTRL` in [`bt.rs`](../../os/platform/sc6531/src/bt.rs) |

## Measurements

Taken on one E281. Raw captures are not in the repository.

### SD card speed

Service menu > SD card speed, one card; writes go through FAT32. Data was equal in every mode.

| Mode | Read, KB/s | Write, KB/s |
|---|---|---|
| 1-bit PIO | 374 | 61–164 (all modes without DMA) |
| 4-bit PIO | 429 | |
| 1-bit DMA | 1347 | |
| 4-bit DMA | 4266 | 542 |
| 4-bit DMA, high speed | 6736 | 571 |

### Speaker buzz

- With digital silence the speaker gives a click train at about 54.8 Hz, only while the amplifier is on.
- Write size, collect time, keypad scan divider, backlight and UI loop do not change it.
- The development phone's speaker is probably damaged (see [AUDIO.md](AUDIO.all.md#build--tooling)), so this may not be a driver fault.

### RDS

- The datasheet names `FM_RDS_REG0..11` and `FM_RDS_BUF` without addresses. No register in `0x8800_2000..0x8800_2fff` behaved like them.
- The datasheet's other FM bases (`0x400b_0000`, `0x400b_1000`, `0x400b_2000`) read 0 from the ARM9. None of the three appears as a literal in the stock listings.
- The M4 rejects HCI vendor command `0xfc8c`, the RDS route of the SC2342, as unknown.
- Software decoding has no usable tap: VBC data is 32 kHz audio without the 57 kHz subcarrier, `FREQ_OFF_STS` (`+0xbc`) is low-pass filtered at about 25 kHz, and `CALI_STS` (`+0xe0`) showed no 19 kHz pilot on a weak station.

## Build & Tooling

| Command | Result |
|---|---|
| `make fw` | Firmware, `build/e281.bin` |
| `make fw-debug` | The same with the `usb-debug` console; never ship it |
| `make check-release` | Fails if the release build contains debug-console code |
| [`tools/bt_extract.py`](../../tools/bt_extract.py), [`tools/dsp_extract.py`](../../tools/dsp_extract.py) | Cut the M4 blobs and the DSP patch out of your own stock dump; never commit the output |

## Open Hypotheses / TODO

- USB mass storage: `power_on` and `close` in `usb.rs` switch the LDO with plain `clr`/`set`, while `detach` and the console use ADI helpers. Check on the phone that the LDO really switches in a release build.
- Power bank pin: switch the mode on in stock, take over with the hook and compare `board::Snapshot` GPIO banks.
- Card detection: SDHCI present state (`+0x24`, bits 16–18) may show an inserted card. Read it on the phone with and without one; a card removed while mounted is noticed only as `Io` errors.
- Buzz source: the GC9307 refresh computes to 58.4 Hz (`E8h` = `0x12, 0x00`), near the measured 54.8 Hz. Repeat on an undamaged speaker, changing `E8h`.
- RDS through `CALI_STS` was not tried on a strong station.
