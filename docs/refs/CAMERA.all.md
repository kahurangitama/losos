# Camera (BF30A2 + DCAM)

## Overview & Boundaries

The Ergo E281 has a BF30A2 sensor (240x320 portrait YUV) on I2C0. Its frames reach memory through the SC6531E DCAM. The [driver](../../os/platform/sc6531/src/camera.rs#L872) is Rust only and does not call vendor code. Apps use `camera_open`, `camera_frame`, `camera_film` and `camera_close` in [`SysApi`](../../os/abi/src/sysapi.rs#L129), which need the [`camera` permission](../../os/abi/src/header.rs#L74).

The [JPEG codec](JPEG_HW.all.md) shares the DCAM, so the encoder and the live camera cannot run at the same moment.

## Memory Map & Hardware Invariants

| Address | Use | Driver values |
|---|---|---|
| `0x8200_1438` / `143c` | CAMA LDO (ADI), REG0 bit 0 = off | REG1 `0xa0` (2.8 V), then REG0 `0` |
| `0x8200_1484` / `1488` | CAMD LDO (ADI), REG0 bit 0 = off | REG1 `0x3c`, then REG0 `0` |
| `0x8d20_0038` | Sensor master clock: source `[2:0]`, divider `[10:8]` | Source 2; divider 3, then 1 |
| `0x8b00_0040` bit 12 | Master clock output enable | Set while open |
| `0x8d20_0040` | Auxiliary clock register, exact meaning unknown | `0`, then `3`, before the sensor tables |
| `0x8600_0000` | I2C0; APB gate is bit 3 of `0x8b00_00a8` | Sensor address `0x6e` (`dc`/`dd` on the wire) |
| `0x8b00_1068` / `2068` bit 18 | DCAM soft reset set / clear | Pulsed on open only |
| `0x2050_1080` bit 1 | DCAM AHB clock enable | `2` |
| `0x2050_1040` / `2040` | AHB reset set / clear | `6` |
| `0x2050_0160` `[1:0]` | Camera clock route | `0`, `1`, `2` |
| `0x8c00_015c`, `0170`, `0164` | Pads, function field `[5:4]` | Function 2; restored on close |
| `0x2020_0000` | DCAM | Start = `+0x00` bit 5, Y = `+0x40`, CbCr = `+0x44` |

- **Pins:** GPIO 52 is power-down (active high). GPIO 53 is reset (active low).
- **Pad `0x8c00_0128`:** never switch it to GPIO. Flash then reads `ffffffff` until the next reset.
- **Frame buffer:** [`FRAME`](../../os/platform/sc6531/src/camera.rs#L286) is 32-byte aligned and holds a 76,800-byte Y plane, an equal interleaved CbCr 4:2:2 plane and a 64-byte guard. HTTPS downloads borrow this memory, so none can run while the camera is open.
- **Orientation:** memory line `n` is picture row `n`; there is no rotation. Other aspect ratios keep the full width and [crop the middle lines](../../os/hal/src/camera.rs#L218).
- **Restart:** use [`dcam_restart`](../../os/platform/sc6531/src/camera.rs#L501), which does not pulse `0x8b00_0068` bit 18 because that reset also affects audio. It clears `+0x104` bits 3:0; the reset value 15 skips about 1 s of frames.
- **Exposure:** never change COM8 or INT_STEP while streaming, because the DCAM stops and a restart does not recover it. Limit exposure through sensor register `0xf0` instead.

## Execution Flow

**Open** ([`Preview::open`](../../os/platform/sc6531/src/camera.rs#L873))

1. Enable the I2C0 gate and check the controller revision (`0x0700`).
2. Reset the DCAM, switch on the LDOs and start the master clock.
3. Run [`sensor_pins_on`](../../os/platform/sc6531/src/camera.rs#L160): reset high 20 ms, low 20 ms, high 100 ms, then a 10 ms power-down pulse.
4. Read ID registers `f0 f1 fc fd`. The E281 returns `d3 00 3b 02`.
5. Send [`BF30A2_INIT`](../../os/platform/sc6531/src/bf30a2.rs#L147) and [`BF30A2_MODE`](../../os/platform/sc6531/src/bf30a2.rs#L165).
6. Set the low six bits of `0xf0` to 6. This caps exposure at 60 ms and holds 15 fps; the stock limit of 21 steps drops to 4.8 fps in dim light.
7. Enable the DCAM clocks, check that its registers hold writes, and call [`dcam_start`](../../os/platform/sc6531/src/camera.rs#L462).
8. Wait up to 5 s for the first frame.

**Frame** ([`take`](../../os/platform/sc6531/src/camera.rs#L972))

1. Poll the marker `0x5ac3_a53c` in the last word of both planes, flushing the cache line each time. The DMA overwrites it when the frame ends; no interrupt is used.
2. Convert to RGB565 at once, ahead of the next frame's DMA, and re-arm the markers.
3. After 200 ms without a frame, restart the DCAM and wait another 300 ms. If that fails, return 0; the [next call reopens the camera](../../os/platform/sc6531/src/periph.rs#L43).

**Film** ([`film`](../../os/platform/sc6531/src/camera.rs#L950)): stop the DCAM, wait 1 ms, encode the 240x320 frame, restart the DCAM.

**Close** ([`Drop`](../../os/platform/sc6531/src/camera.rs#L1058)): stop the DCAM and I2C0, assert power-down and reset, switch off the clock and LDOs, and restore pads and clock routes.

## Vendor Firmware Evidence

Listings: [`ps.S`](../../vendor/ergo/e281/re/ps.S), [`user.S`](../../vendor/ergo/e281/re/user.S) and [`init_042ca4e8.S`](../../vendor/ergo/e281/re/init_042ca4e8.S).

| Vendor address | Stock firmware | Effect on our code |
|---|---|---|
| INIT [`0x042d0848`](../../vendor/ergo/e281/re/init_042ca4e8.S#L6427) | Sensor list: BF3A01, GC6153, BF30A2. | `Sensor` in the HAL |
| PS [`0x000a6104`](../../vendor/ergo/e281/re/ps.S#L306393) | BF30A2 descriptor: I2C `dc`/`dd`, ID `fc=3b fd=02`, 240x320. | `identify`, `SRC_W`, `SRC_H` |
| INIT [`0x042d2ba4`](../../vendor/ergo/e281/re/init_042ca4e8.S#L8726), [`0x042d2e04`](../../vendor/ergo/e281/re/init_042ca4e8.S#L8878) | BF3A01 ID is `fc=00 fd=01`; GC6153 ID is `f0=61 f1=53`. | GC6153 matches `identify`; BF3A01 does not (see TODO) |
| PS [`0x000a5f6c`](../../vendor/ergo/e281/re/ps.S#L306291) | 102 register pairs, referenced by the BF30A2 resolution table at INIT `0x042d30f0`. | Identical to `BF30A2_INIT` |
| PS [`0x000a5da8`](../../vendor/ergo/e281/re/ps.S#L306178), [`0x000a5eb4`](../../vendor/ergo/e281/re/ps.S#L306245), [`0x000a5f54`](../../vendor/ergo/e281/re/ps.S#L306285) | Banding, effect and frame-rate tables; the last sets `f0=95`. | `BF30A2_MODE`; the driver then lowers `f0` |
| PS [`0x00085a02`](../../vendor/ergo/e281/re/ps.S#L262833) | BF30A2 power handler. On: supplies, power-down 0, clock, 20 ms, reset 0, 20 ms, reset 1, 100 ms. Off: power-down 1, clock off, supplies off. | `sensor_pins_on`, `sensor_pins_off` |
| PS [`0x000857ac`](../../vendor/ergo/e281/re/ps.S#L262570) | Compares registers `fc`, `fd` with `3b`, `02`; gives up after four mismatches. | ID check in `open` |
| PS [`0x000966b4`](../../vendor/ergo/e281/re/ps.S#L290322), [`0x000966c4`](../../vendor/ergo/e281/re/ps.S#L290326) | GPIO table maps device `0x18` to pin 53 and `0x16` to pin 52. | `CAM_RST`, `CAM_PD` |
| PS [`0x00072422`](../../vendor/ergo/e281/re/ps.S#L231400) | Writes source and divider to `0x8d20_0038`, then sets bit 12 of `0x8b00_0040`. | `mclk_config` |
| PS [`0x0006a694`](../../vendor/ergo/e281/re/ps.S#L216715), [`0x0006a720`](../../vendor/ergo/e281/re/ps.S#L216752) | `orr #2` at `0x2050_1080`; writes 6 to `0x2050_1040`, then `0x2050_2040`. | `dcam_ahb_on` |
| PS [`0x0006a744`](../../vendor/ergo/e281/re/ps.S#L216762), [`0x0006a76c`](../../vendor/ergo/e281/re/ps.S#L216772), [`0x0006a7b8`](../../vendor/ergo/e281/re/ps.S#L216792) | Pad helpers: `bic #48`, `orr #32`, with updates to `0x2050_0160`. | `PADS`, `AHB_CAM_CLK` |
| PS [`0x0006ae90`](../../vendor/ergo/e281/re/ps.S#L217257), [`0x0006bf84`](../../vendor/ergo/e281/re/ps.S#L218387) | Loads the buffer addresses into `+0x40` and `+0x44`; the second site moves to the next buffer. | We reuse one buffer |
| PS [`0x0006af60`](../../vendor/ergo/e281/re/ps.S#L217313) | Start: pulse `+0x04` bit 0, set bit 1, then set `+0x00` bit 5. | End of `dcam_start` |
| PS [`0x0006b198`](../../vendor/ergo/e281/re/ps.S#L217464) | Stop: clear `+0x00` bit 5. | `take`, `film`, `Drop` |

## Build & Tooling

Read the [tools guide](../dist/TOOLS.ai.md) before running these.

- **On the phone:** open the service menu (`#*56767*#`) and run **Camera probe** (ID and bus scan) or **Camera frame** (one captured frame).
- **Register snapshot:** `tools/e281 run snap` saves `build/debug/<id>/snap.json`. Compare it with a stock record using `tools/debug/camrec.py diff STOCK OURS`.
- **Stock record:** `make flash-camhook` builds an experimental image that freezes the stock firmware during live preview and writes a record to flash sector `0x3a7000`. The target only builds; flashing needs explicit approval.
- **Host tests:** `cargo test -p sc-hal camera`, `cargo test -p app-camera`.

## Open Hypotheses / TODO

- Correct the BF3A01 pattern in [`identify`](../../os/hal/src/camera.rs#L57): the code expects `3a 01`, the stock descriptor says `00 01`.
- Rename or remove [`BF30A2_PREVIEW`](../../os/platform/sc6531/src/bf30a2.rs#L4): its first 119 entries are the stock BF3A01 table at PS `0x000a5804`, and only the unused `configure_sensor_chiptest` sends it.
- `[UNVERIFIED_DISASM]` The final 10 ms power-down pulse comes from an emulator trace; its call site has not been found.
- `[UNVERIFIED_DISASM]` The names and purpose of pads `0x8c00_015c`, `0170`, `0164` and the three routes in `0x2050_0160`.
- GC6153 and BF3A01 are recognised at most; `Preview::open` accepts only the BF30A2.
