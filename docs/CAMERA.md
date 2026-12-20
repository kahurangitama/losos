# Camera

**Experimental BF30A2 preview and JPEG capture on feature/camera.** The earlier handset probe identified the sensor.
Live DMA, color order and saving on a real E281 remain unverified. The emulator exercises the labeled test image.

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
| DCAM frame completion and pixel layout, master clock frequency | **Unknown** (undocumented in the datasheet) | needs stock RE or a probe |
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
  responders, then powers everything down. The identification probe is read-only. Preview and Camera frame write the sensor table.
  App preview enables only the observed I2C gate, checks the ID, writes the 137 entries in bf30a2.rs and requests a first
  frame before reporting success. The gate sweep and GPIO experiments belong to the diagnostic path only.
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
* Phone evidence so far covers identification only. PCB revision and stock build ID are unknown.

## Preview investigation on feature/camera

- [x] Inventory local E281 extracts with the firmware-re binary inspector. Acquisition details unavailable.
  PS is `~/gigos/ergo_e281/out/ps.bin`, 683324 bytes, SHA-256 `4b9af0b58b84bb8b0321b67a6a39c0c212ca8d48536991a815a8de099d41d3dd`.
  USER in the same directory is 3854308 bytes, SHA-256 `cd798d16c6f78551df1214a0c6d44741833de3d9afb58e5515a42003313dea10`.
- [x] E-001 observed with `arm-none-eabi-objdump -D -b binary -marm --start-address=0x6a690 --stop-address=0x6bfb0 ps.bin`.
  PS file offsets 0x6a694..0x6a6a0 in ARM mode load the literal at 0x6adc8 (0x20501000), OR 2 into the 32-bit
  word at MMIO 0x20501080 and store it back. Forced Thumb decoding did not give that register sequence.
- [x] E-002 observed at PS ARM offsets 0x6ae90..0x6aea4 and 0x6bf84..0x6bfa0. Two adjacent 32-bit descriptor words
  go to offsets +0x40/+0x44 unchanged. This supports the existing trace interpretation of DCAM MMIO 0x20200040/44
  as byte addresses. It does not establish plane heights, chroma order or IRQ semantics.
- [x] E-003 inferred from the existing preview trace and buffer layout. Try 320x240 Y plus full-height interleaved CbCr
  (4:2:2), limited-range BT.601. Each request marks the last word of each row, flushes cache and polls both plane
  tails, with 800 ms for open and 250 ms thereafter. Stop before conversion, reject untouched row ends or changes
  to the 64-byte guard. This heuristic can miss tearing or incomplete row interiors. The guard detects some overruns
  after the fact and cannot contain DMA. A half-height UV plane would time out. No frame IRQ is assumed.
- [x] Host `cargo test --offline` passed 226 tests. The focused camera, image, kernel and HAL run passed 37.
  ARM926EJ-S thumbv5te-none-eabi release ELF text grew from 745576 (existing local ELF) to 747232 bytes.
  Data 724 and BSS 1865840 bytes unchanged. Reused the 153664-byte aligned diagnostic allocation.
  No stack high-water or cycle measurements. Fast ARM app package uses 866116 bytes of arena.
  ELF SHA-256 `ff2fcae5aa0a152f2142c97111a5c84efaaed3cace499ebd15534e005030e781`.
  Package SHA-256 `72137d50903afd09fc0d1ef4f3a3cf37648c94ecacca777e3e03028b3759521a`.
- [x] Emulator with only camera.sexy on the card and emu-end firmware, keys 8,6,8,8,8 at 60..68 s in 2 s steps
  (150 ms presses). Observed TEST IMAGE. Open failure uses this fallback. Loss after open closes the sensor
  and inhibits capture until returning to the landing page. App exit also releases the session in the kernel.
- [ ] E-004 unknown on hardware. Before any device deployment verify board revision, backup, image layout, recovery
  and authorization. Compare Settings → Tests → Camera frame with the lens covered and uncovered. Record status,
  changed registers, Y mean and the displayed grayscale image. If Y changes but preview falls back, measure the last
  modified UV row before changing format assumptions. With live preview check a red/blue target, repeat open/close,
  then save and reopen a 320x240 JPEG in Gallery. Flash LED integration remains separate.

### E-005 observed on handset, Camera frame

IMG_6330.HEIC SHA-256 `137a3be567f3a1114b08a00992073f6b3c5f4af151e81dfe0dbd9c8ed18b15af`.
Build and lens conditions unknown. Sensor writes yes, gate 254 (no gate search needed),
DCAM +00/+04 low bytes 24/02 hex, +20/+64 masked values 0/4 hex, Y nonzero count 0,
GPIO changes 0 0 0 0. Overlapping labels obscure mismatch count and alive mask.
This run gave no usable luma. A cleared final status cannot rule out earlier events.
The GPIO samples alone cannot establish a missing clock. Check the new IRQ seen and
first status fields over the 800 ms interval, plus the first register mismatch.
If status stays zero, compare the stock input mux and sensor clock sequence before
tuning color conversion. If status changes, correlate with buffer and DMA configuration.
