# Camera

Status: **app, HAL/ABI, JPEG encoder and a read-only hardware probe exist; the sensor picture path does not.** Nothing of
the camera has run on the phone yet.

## Evidence (what is known about the E281 camera)

| Claim | State | Source |
|---|---|---|
| Stock firmware names three sensors: `bf3a01`, `GC6153`, `bf30a2`, plus the strings "parallel sensor" / "spi sensor" | Observed | `ps.bin` 0xa6ad1 / 0xa6ad8 / 0xa6adf (stock flash image from `~/gigos`) |
| A BF30A2 register table (u16 address/value pairs) | Observed | `ps.bin` ~0xa5e00–0xa6130 |
| Stock uses the MOCOR sensor framework (`Sensor_WriteReg`, "IMG SENSOR SYNC MUTEX", DCAM_CFG, tasks DCAMERA/ISP_SERVICE) | Observed | `user.bin` (loads at 0x08000000) ~0x358082, 0x358118, 0x1b3d00 |
| DCAM block at 0x2020_0000, IRQ 38 | Observed (datasheet memory map) | datasheet kb (confidential) |
| Camera I2C is I2C0 at 0x8600_0000 (CONTROL +0, COMMAND +4, DIVIDOR0 +8) | Observed (datasheet 6.5) | datasheet kb |
| Camera LDOs: CAMA 0x8200_1438/143c, CAMD 0x8200_1484/1488 (bit0 = power down) | Observed (datasheet) | datasheet kb |
| Camera pads: CCIRMCK 0x8c00_0124, CCIRRST 0x…128, CCIRPD 0x…12c/130, SCL0 0x…134, SDA0 0x…138 | Observed (datasheet) | datasheet kb |
| **Which sensor the E281 carries** | **BF30A2** at I2C 0x6e (8-bit 0xdc): ID regs f0 f1 fc fd read d3 00 3b 02, stable over runs; fc=3b fd=02 is the check in the stock table | Observed on the phone (build 0.2.1-cam.0028) |
| DCAM register map (how a frame reaches memory), sensor master clock source | **Unknown** (undocumented in the datasheet) | needs stock RE or a probe |
| The APB gate bit of I2C0 | **Unknown** | the probe searches for it |
| ID values of GC6153 and BF3A01 | Unknown (guesses in the HAL) | – |

The sensors are all SPI/parallel VGA-class parts (about 0.3 MP). The "3 MP" in the design mock-up is not reachable with this
hardware; the app's sizes are 640x480 and 320x240.

## What the stock firmware does (traced in the emulator, flash.bin boot, t = 9.35 s)

Method: the stock image runs in `~/sc6531efm`; `MMIO=lo-hi:budget` with `QUIET=1` logs the accesses of a range, `I2CLOG=1` the
I2C commands. The camera is identified at boot, not only when the camera app opens.

| Step | Observation | State |
|---|---|---|
| Pads | CCIRMCK `0x8c00_0124` stays 0x2008 (function 0 = chip-driven clock), SCL0 `…0134` = 0x2002, SDA0 `…0138` = 0x2014 (function **1**), CCIRPD0 `…0130` = 0x2074; no internal pull-ups. No GPIO bank-3 access at all: PD and RST are not driven by GPIO | Observed |
| I2C0 init (done again before every transfer) | `+0x10`=1, `+0x18`=0, CTRL=0x0001 → 0x1001 → 0x1801, `+8`=0x004a0032, `+0xc`=0, CTRL=0x1819, CMD=1 | Observed |
| Supplies | CAMA `…143c`=0xa0, `…1438`=0; CAMD `…1488`=0x3c, `…1484`=0; about 100 ms apart they are switched off and on again (one try per sensor) | Observed |
| Master clock | `0x8d20_0038`: clear [2:0], set 2, clear [10:8], set 1<<8; then `0x8b00_0040` bit 12 = 1 (cleared on power-down) | Observed (code at ps.bin 0x72422) |
| Identify | I2C 8-bit address 0xdc/0xdd (BF30A2), register 0xfc then 0xfd: START, 0xdc, reg, STOP, START, 0xdd, read+NACK+STOP | Observed |
| BF30A2 sensor table | ps.bin 0xa5e00–0xa6140: init pairs, ID check 0xfc=0x3b? 0xfd=0x02? (fields not fully decoded), slave write address 0xdc | Inferred |
| DCAM (0x2020_0000) | not touched during identify | Observed |

Consequences for the first probe: it left SDA0 on function 0 (stock: 1), switched the MCLK pad to GPIO and bit-banged the clock
(far too slow for the sensor), used the default I2C dividers and no reset, and never programmed the CAMD voltage. That
explains SCL stuck low and no answers. The probe now repeats the stock sequence (pads untouched, clock from the clock tree).

## Phone result of the stock-sequence probe (build 0.2.1-cam.0025, battery 28%)

Observed on the phone: supplies on, clock on, I2C0 module answers only after APB enable bit 3 is set (`0x8b00_10a8`, bit 3 = I2C0
clock gate), SCL and SDA both idle high, one address acknowledged with garbage ID bytes (0xdd/0xff; the table cut the address
off). Reading data needs the stock command cycle: wait idle (COMMAND bit 7 = 0), write the command, wait INT (CONTROL bit 0), wait idle, read COMMAND, then COMMAND |= 1; each of START / addr / reg / STOP / START / addr / READ+NACK / STOP is its own command. With that, the probe reads address 0x6e and f0 f1 fc fd = d3 00 3b 02, identical on repeated runs: **BF30A2** (check values from the stock table).

## Software layers

* `os/image/src/encode.rs`: baseline JPEG encoder (4:2:0, Annex K tables, integer DCT) for `w`,`h` multiples of 16. Round-trip
  tested through `sc_image` (PSNR) and independently decoded with macOS `sips`.
* `os/hal/src/camera.rs`: `CameraInfo`, `Sensor`, `CameraProbe`, ID matching. `Platform` gained `camera_probe`, `camera_open`,
  `camera_frame`, `camera_close` (defaults: no camera).
* ABI: permission `camera` (bit 1), appended `SysApi::camera_open/camera_frame/camera_close`, `CameraInfo`. Kernel shims check
  the permission and the arguments. SDK: `Sys::has_camera/camera_open/camera_frame/camera_close`.
* `os/platform/sc6531/src/camera.rs`: the probe. Powers CAMA/CAMD with the stock voltages, leaves the pads as the boot pinmap set them,
  finds the I2C0 gate, follows the stock sequence above (clock tree, not bit-banged), scans 0x08..0x77 and reads the ID registers of
  responders, then powers everything down. It never writes to a sensor. `camera_open` still returns `None`.
* `apps/camera`: the app (below). Source is the sensor if `camera_open` works, else a generated landscape marked TEST IMAGE.

## The app (design mock-up screens)

Landing (Photo / Video / Scan / Settings) → viewfinder (240x180 live view, pills for flash, size, HDR, timer; thumbnail of the
last shot, shutter, EV buttons) → Options (Quick controls grid: Flash, Timer, Exposure, Zoom, HDR, Grid), Mode (list), zoom
dial, exposure slider, flash list, timer list, review (View / Delete work; Edit / Share / heart are not implemented), settings
(size, quality, grid, timestamp; aspect ratio and save location are fixed).

Keys in the viewfinder: OK or the camera side key = shutter, Up/Down = zoom, Left/Right = exposure, `*` = grid, `#` = timer,
Call = settings, soft left = Options, soft right = Mode. Pictures go to `/DCIM/IMG_nnnn.JPG` (the Gallery finds them); settings
are kept in `/CAMERA.CFG`. Zoom and exposure are digital (nearest-neighbour crop, gain). HDR, video, panorama, night, time-lapse,
white balance and ISO are shown but not available. The flash setting is stored and shown, but the torch is not fired yet.

RAM: about 866 KB of the 1 MiB app arena (preview 86 KB, photo 600 KB, JPEG 112 KB).

## Validation

* Host: `cargo test -p app-camera -p sc-image -p sc-hal` (JPEG encoder, config, zoom in place, exposure, scene).
* Emulator (`sc6531efm`, test image): landing, viewfinder, quick controls, exposure, zoom/EV overlays, capture (encode 640x480 ≈ 27 KB),
  review and full view. The emulator card is read-only, so saving only works if the write is skipped (checked with a
  throw-away build); "SAVE FAILED" is the correct answer there.
* **Phone: nothing.** Not run: probe, saving to the real card, Gallery opening the saved JPEG, speed of the live view.

## Next steps

1. Flash a build and run Settings → Tests → "Camera probe". Send the table (sensor power, pins, I2C0 clock gate bit, bus lines,
   devices with their address and ID bytes). That tells which sensor is fitted and the real I2C address/ID.
2. With the model known: write its init table (BF30A2's is in `ps.bin`), find the sensor master clock and the DCAM registers in
   the stock `user.bin` (DCAM_CFG code near 0x81b3d00), then implement `camera_open`/`camera_frame` in the platform crate.
3. Fire the torch for flash On/Fill/Auto (GPIO 1, see `docs/TORCH.md`) through a small SysApi call.
