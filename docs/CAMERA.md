# Camera

**Experimental BF30A2 preview and JPEG capture on feature/camera.** On the tested E281, the preview is coherent after
rotating the captured 240x320 frame into landscape. Other board or sensor revisions remain unverified. The emulator
exercises the labeled test image.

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
| Pads | CCIRMCK `0x8c00_0124` stays 0x2008 (function 0 = chip-driven clock), SCL0 `…0134` = 0x2002, SDA0 `…0138` = 0x2014 (function **1**), CCIRPD0 `…0130` = 0x2074; no internal pull-ups. No GPIO bank-3 access during the identify window. **Corrected by E-012:** PD and RST are GPIO_52/53 (bank 3), driven at boot and before the preview | Observed |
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
are kept in `/CAMERA.CFG`. Zoom and exposure are digital (nearest-neighbour crop, gain). HDR, panorama, night, time-lapse,
white balance and ISO are shown but not available. The flash setting is stored and shown, but the torch is not fired yet.

Video (landing or Mode): OK or the camera side key starts and ends a film, `/DCIM/VID_nnnn.AVI` in the kind of file chosen in
Settings → Video format. So far AVI: Motion-JPEG 240x320, 15 places for pictures a second of which about 7.5 are filled, 16 kHz mono sound (`apps/camera/src/film.rs`). The sound
is the clock: late pictures leave the one before standing. Whole 32 KB blocks are appended while filming, the index and the final head
come at the end; a film that was cut off plays without them. Zoom and exposure do not act on films. A new format is one more entry in
`FORMATS`, with its own writer.

Sound level (2026-12-24): at the amplifier's step 4 speech reached only about 140 of 32767 and was not heard. The app now takes step 6 and
raises the sound itself (`apps/camera/src/level.rs`: up to 14 times, 4 times when there is only noise, down at once for claps). The user
hears the sound of a new film; its level was not measured.

On the phone (2026-12-23, RAM build `20261223-234733-8301d542`): a film of 34 s has 251 pictures and 33.9 s of sound, no broken picture, no
stop. Two faults had ended every film after about 4 s:
- The encoder was given a width of 320 for the 240x320 frame and refused it (`BAD_INPUT`), so no picture was ever encoded.
- After the DCAM's reset the low four bits of +0x104 are 15. With them cleared the first frame arrives at once; without it none came
  within 500 ms, while opening the camera, which waits up to 5 s, worked. Inferred: the number of frames to pass over (1 s at 15 fps).

The restart also no longer pulses `0x8b000068` bit 18. In the audio path that is the VBC reset (docs/AUDIO.md), so the pulse seen
in the stock's camera trace probably belongs to its key click. Opening the camera still pulses it. Every other sensor frame is lost: the
next one has begun before the DCAM runs again (inferred from 134 ms between pictures at a frame time of 67 ms).

MP4/3GP would need an encoder in software. The datasheet lists MPEG-4 and H.263 under decoding only. The stock encoder (`mpeg4_enc`,
one frame: `user.bin` 0x0807baf8, P frames 0x0807e08c) goes through the macroblocks on the CPU with helpers in internal RAM, and no
codec register (0x202xxxxx) was found in the functions it reaches, eight calls deep. Limit: calls through pointers and the code at
0x1000xxxx itself are not covered by that search, so this is inferred, not proven.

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
- [x] Emulator with only camera.cvr on the card and emu-end firmware, keys 8,6,8,8,8 at 60..68 s in 2 s steps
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

### E-006 · DMA diagnostics on feature/camera

- [x] Host tests for sc-hal, app-camera and sc-shell passed (46). Signed ARM
  trial 20261220-203640-95e6c69d SHA-256
  `7818308a6e8b7dd5e7e4837988bc994f53b7f271fefa8adca08a64db784460d0`.
- [ ] Handset pending. Two info requests returned USB I/O error before upload.
  Reconnect without CALL, check tools/e281 info, run tools/e281 ram-cycle
  and open Settings → Tests → Camera frame.
  Write / guard reports sensor write success and whether the trailing 64
  bytes survived. Rows Y/UV counts changed 4-byte tails per 320-byte row.
  Zero tails changed with no IRQ suggests checking input and clock first.
  240/120 warrants checking chroma subsampling. 240/240 with zero mean
  warrants checking black levels and exposure. Counts cannot prove row
  integrity. A failed guard requires stopping tests and reviewing DMA bounds.
  Untouched markers are cleared before luma statistics and display.

### E-007 · E281 USB hardware trials after reconnect

- [x] RAM 20261220-203747-f071c8b1, SHA-256
  `3305e2ff5f3c96cbdaf574289529707c8802ddd52f4b5531e05f1de679c61977`.
  Camera frame before and after Camera probe: 0/0 changed Y/UV row tails,
  guard intact, IRQ seen 0, nonzero Y 0. Probe 0x6e IDs d3 00 3b 02.
  Sensor writes acknowledged, 62 readback differences, first page 1
  register e0 sent ba got 00. Differences do not prove failed writes.
  Screenshots under build/debug/20261220-{203908-f6854f8e,203925-690f2dae,203942-696591f1}.
- [x] Control 20261220-204002-aa33ef59, SHA-256
  `7d4d168faac383ed93c2c29f8ba8f24f7d391b85a6fb2a846ee62e295a0f2564`.
  Removing interleaved register reads still gave 0/0 rows, intact guard,
  zero IRQ in 1154591 polls (20261220-204059-981d898b/003.png).
  Restored readback in source. No NOR flash programming in either trial.
- [ ] Compare stock clock routing and input pin mux with live registers
  before changing DMA layout. No confirmed sensor stream yet.

### E-008 · E281 timing and pad snapshots

- [x] Observed in local stock emulator logs /tmp/cam (32-bit MMIO writes).
  clk3.txt SHA-256 dccb983eb79408b8957e6da9d301a0e1f52b50a1ee30841dbd0863861865a62a,
  pad4.txt 4b71953abb423c75d0b6c8adb386fc16510f8955f31479eec15ce8c98a176652,
  ahb2.txt c8f31cc52ca09ec33ecd88551c7e7bf176d6b5e6d405690e9b7b9644c8709810,
  tl2.txt 22438a5415fe40e538887dc87e0f70834cbf837021b388e34b151cb2b303f779.
  Traces are separate runs. Times support relative ordering, not precise delays.
  MCLK_CFG 0x8d200038 ends at 0x102 at 20.203500 s. Last sensor data
  at 20.717758 s precedes 0x20501080 enable and AHB reset at 20.817340 s.
- [x] RAM 20261220-204327-04b0aef4 SHA-256
  d05547b50b6987402ba88eb1816bba99013a016dd2d234660278871134532085.
  Late AHB setup, no APB bit search. Screenshot 20261220-204417-bc6bb3c1/003.png.
  After start, MCLK_CFG/AUX/AHB route/enable mask 102/3/2/1000 hex.
  Pads 0x8c00015c,170,164 all 2024 hex as traced. MCK at 0x8c000124
  read 00202008 during and after capture, stock writes 2008. Upper bits
  also present on neighboring pads after capture. Meaning unknown.
  62 mismatches, no IRQ or modified row tails. Register values cannot
  establish an electrical clock signal.
- [x] RAM 20261220-204504-c128114d SHA-256
  4999dfb05fc8822d01968c0437a079f05c530c334e09ae44ed1f712521e7d8ca.
  Align 0x8d200040 writes 0 then 3 (20.246755 s) with the 30 ms
  pause before pair 120. In tl2, PC 00086560 entries 1 and 2 are ID
  addresses, entries 241/242 are FE 01 at 20.246859 s. Screenshot
  20261220-204617-1bcea8a6/003.png shows identical results to E-008.
- [ ] Next compare page selection readback and ID before the divider
  switch (stock FC/FD at 20.203212/374 s). Check raw input status
  against masked +0x20 before concluding there is no input activity.

### E-009 · Page switching and raw DCAM status (research, not yet run on the handset)

- [x] Observed in the datasheet kb (chapter 5.8): DCAM is interrupt channel 38. Channels 32..63 sit in interrupt
  controller 1 at `0x8000_1000` (masked status +0, raw status +4, same layout `sleep.rs` already uses for controller 0),
  so DCAM = bit 6. The raw line does not depend on DCAM's own mask at +0x28. The DCAM block's own raw register is not in
  the datasheet. A raw status offset inside DCAM is still unknown (no strref of `0x20200020` in ps.bin).
- [x] Observed in the stock table: `0xfe` selects page 0/1 and the stock ID reads (0xfc/0xfd) happen before the
  switch to page 1. E-007 saw 62 readback differences, first page 1 register e0 (sent ba, read 00), which can mean page 1
  is write-only or that the page did not switch. Nothing yet separates these.
- [x] Added to Tests > Camera frame (rows Page 0, Page 1, INTC raw/msk; Clocks, Pads and Toggled rows removed, they
  were fixed by E-008): after the table, read 0xfe, 0xfc, 0xfd, 0xe0 with page 0 selected and again with page 1
  (`ee` = read failed), then restore the page the table left (`L`xx). Over the 800 ms wait OR the raw and the masked
  INTC1 status. Interpretation: page 0 and 1 giving different 0xfc/0xfd means the switch works; page 1 e0 = ba means page 1
  readback works and the 00 of E-007 was a page problem. INTC raw 1 with +0x20 zero means DCAM raises the line while its own
  masked flag stays zero (look for the flag elsewhere); both 0 supports "no frame events at all".
- [x] Observed on the handset, RAM builds 20261220-205518-84a93593 and 20261220-205723-94e68332 (ram-cycle, no boot key,
  Tests > Camera frame, battery 67%, shots in build/debug/20261220-205641-14f03217/013.png and
  20261220-205723-94e68332/017.png). Page 0: 0xfe 00, 0xfc 3b, 0xfd 02, 0xe0 00, page left by the table 0. After writing
  0xfe = 1: 0xfe still reads 00 and 0xfc/0xfd/0xe0 are identical. A full read of registers 0x00..0xff on both pages
  differs in **0** registers. INTC1 raw and masked bit 6 stayed 0 for the whole 800 ms; DCAM +0x20 stayed 0 (IRQ seen 0).
  Y count 0, rows 0/0, guard intact, mismatches 62 (first: e0 sent ba got 00).
- [x] Reading: either `0xfe` writes do not switch pages on this sensor/bus, or page 1 registers are not readable and
  reads alias page 0. The 62 page-1 readbacks failing while page-0 ones match fits both. So far there is no evidence that
  the page-1 half of the table (AE/AWB/output setup, if the layout follows other BYD/GC parts) ever reached the sensor.
  The line from DCAM never rose, not even in the unmasked controller: not a masking problem.
- [ ] Next: write a distinctive value to a page-0 register, switch with 0xfe, read the same register; try 0xfe values
  other than 1 (2, 0x80); compare the stock I2C stream around the first 0xfe = 1 for a different command framing.

### E-010 · Paging, sensor pad activity and sensor liveness (handset, RAM builds via ram-cycle)

Builds 20261220-210013-85af53d5 … 20261220-210917-773601cf, Tests > Camera frame, battery 66–67%.
Screens: build/debug/20261220-210013-85af53d5/017.png, …-210747-db0a17f5/017.png, …-210917-773601cf/017.png.

- [x] Observed, I2C framing: the stock stream in /tmp/cam/tl2.txt writes START (0x20), addr (0xdc04), reg, value,
  STOP (0x10) as separate commands with an acknowledge after each, the same framing and bits as `cmd()`.
- [x] Observed, paging: register 0x30 wrote 5a / read 5a, selected 0xfe = 1 and read 5a, wrote a5 and read **25**, selected
  0xfe = 0 and read **25**. A write "on page 1" lands in the page-0 register: `0xfe` does not switch the register bank
  that I2C reads and writes (at least for 0x30). 0xfe = 2 and 0x80 also give 0 differing registers. Bit 7 of 0x30 is not
  stored. Since the stock sends the identical stream, our sensor state matches the stock's; paging is not why there is
  no frame. The 62 "page 1" readback mismatches are registers that do not keep the written value on this bus.
- [x] Observed in the datasheet: GPIODATA reads only bits whose GPIODMSK (+0x04) is set, and inputs need GPIOINEN
  (+0x28, reset 0). The earlier "Toggled 0 0 0 0" results (E-005, E-008) set neither and prove nothing. Pin list:
  IIS0DI = GPIO_16, IIS0CLK = GPIO_18 (bank 1 bits 0/2), CCIRMCK = GPIO_49; CCIRD0 has SDI0, CCIRD1 SDI1_0, CCIRVS SSN /
  SDI1_1 as other functions.
- [x] Observed: with IIS0DI, MTDI and IIS0CLK switched to GPIO and DMSK + INEN opened for input pins only (restored after),
  no input bit of banks 0..3 toggled in 100 ms. Levels 0 0 100 29 hex (reads work, some inputs are high); GPIO_16 and
  GPIO_18 sit at 0.
- [x] Observed: two full reads of sensor registers 0x00..0xff, 300 ms apart after the table, differ in **0** registers.
- [x] Reading: no sign that the sensor pipeline runs. No toggling output lines, no changing registers, no DCAM line in
  the raw interrupt controller. Inferred candidates, in order: no master clock reaching the sensor (CCIRMCK reads
  0x202008, drive-strength field [20:18] = 0 as in the stock's 0x2008, bit 21 undocumented), the sensor held in standby by
  a pin we do not drive, or a stream-on step that the trace did not capture. I2C answering does not prove MCLK.
- [ ] Next: get a running reference. Either read the sensor registers and the CCIRMCK / clock / pad registers while the
  stock firmware shows a live preview (needs the stock image on the handset), or trace the stock preview in the emulator
  past the DCAM start for any later sensor write or clock change. Switching CCIRMCK to GPIO cannot test the clock,
  because GPIO mode disconnects it.

### E-011 · Stock preview traced past the DCAM start (emulator)

Method: `~/gigos/flash.bin` in `~/sc6531efm`, key matrix index 6 pressed at 12, 14, …, 22 s (the key script of the
earlier traces, recovered from the session log), `QUIET=1 MMIO=<range>:<budget> MMIO_FROM=… STOP_US=…`. The earlier
trace tl2.txt stopped at 20.9 s, 80 ms after the DCAM start. Logs: /tmp/cam2 (local, not kept).

- [x] Observed, 20.7–30 s: no I2C transfer after the last table write at 20.717782 s, so no later stream-on command.
  `0x8d20_0000..0100` (MCLK) unchanged after 20.7 s. DCAM: the 20.817 s set-up matches `dcam_start` write for write;
  the stock then copies the DCAM register block (pc 0x8f05c, memcpy) and restarts the same sequence at 23.917 s and
  27.017 s (a ~3.1 s timeout, as the emulator delivers no frames). The stock never writes DCAM +0x28 (reads 0).
- [x] Observed, 19.9–20.83 s: pads 0x15c/0x170/0x164 to function 2, AHB 0x20501080 = 2, 0x20501040 = 6,
  0x20500160 0 → 1 → … → 2, CAMA/CAMD power-on (0x82001438/0x82001484 = 0), 0x8b000040 bit 12, DCAM soft reset
  (0x8b001068/0x8b002068 bit 18). All present in our sequence.
- [x] Ruled out: the 0x8b0001c4 bit 5/6 pulses at 20.0356 s (functions at ps.bin 0x8cdfc..0x8ce8a) and the ADI
  0x82001408/0x8200140c writes (MODULE_EN0 / ARM_CLK_EN0, also at 10.38, 15.64, 17.0 s) are the key-click audio path
  (DAC clocks and VBC per docs/AUDIO_LOG.md), triggered by the scripted key presses.
- [x] Reading: within I2C0, DCAM, MCLK, AHB route, camera pads and camera LDOs, our sequence matches the stock's. The
  emulator cannot show why the real sensor stays idle. Still open: state set before 19.9 s or at boot that we do not
  reproduce (outside the traced ranges), and hardware state our OS sets differently (pads or clocks used by other
  drivers).
- [ ] Next: whole-register snapshot diff on the handset between our OS just before Camera frame and the stock's boot
  state (the pinmap covers pads only); or a running reference from the stock firmware on the handset.

### E-012 · Register snapshot at the DCAM start vs the stock state (handset + emulator)

Method: Camera frame now saves 864 words at the DCAM start (global 0x8b00_0000+0x400, pads 0x8c00_0000+0x200, AHB
0x2050_0000+0x200, clocks 0x8d20_0000+0x100, GPIO 0x8a00_0000+0x280, ADI 0x8200_1400+0x200); console opcode 8 returns
it from RAM, `tools/e281 run snap` writes build/debug/<id>/snap.json. Stock side: emulator write traces of the same
ranges from power-on to 20.81737 s (key script of E-011), reduced to last-written values with set/clear shadows
(`tools/debug/camera_snapdiff.py`). Only registers the stock wrote are comparable; for read-modify-write registers the
emulator's reset value leaks into the "stock" value, so single bits there are not evidence.

- [x] Observed, first diff (build 20261220-212034-883ebfc3): 204 comparable registers, 87 differ. Most belong to
  sleep, PLL, audio, Bluetooth and LDO sleep control.
- [x] Observed in the emulator: GPIO_52 = CAM_PD (ball A6) and GPIO_53 (ball B6, the sensor reset) are bank-3 outputs
  from 0.068 s with PD = 1, RST = 0. Before the preview: RST 1 (20.0428 s), 0 (+20 ms), 1 (+20 ms), PD 1 (+100 ms),
  PD 0 (+10 ms, 20.1931 s), then the sensor table at 20.2035 s. Ours left both as inputs. The CCIRRST pad 0x8c00_0128
  reads 0x102003 (function 1) on the handset, so GPIO_53 would not reach the pin.
- [x] Changed: `sensor_pins_on()` (pad 0x128 to GPIO, then the stock sequence, replacing the plain 160 ms wait) in
  Camera frame and app preview; `sensor_pins_off()` (PD 1, RST 0) on every power-down. Confirmed in the snapshot of
  20261220-212536-a43d14b3: pad 0x128 = 0x102033, bank 3 DATA 0x20 / DMSK 0x30 / DIR 0x30.
- [x] Corrected 2026-12-24: the switch of pad 0x128 to GPIO is gone. Observed on the phone, step by step (builds
  20261224-005358-4a7c0d3b and 20261224-005610-ad890c31): the flash reads normally before that one write and as ffffffff
  right after it, everywhere, until the next reset; Bluetooth then failed with e5. The stock pinmap (ps.bin 0x968c4) sets
  0x124, 0x12c and 0x130 and leaves 0x128 out. Without the write the flash stays readable and the camera still delivers
  frames (20261224-005836-1d62009b). Build 20261224-010049-a7cdad55: normal picture and a film (user), Bluetooth on 10 of 10
  after a photo and 10 of 10 after a film. Not checked in a build that runs from flash. Why this pad reaches the flash is not known.
- [x] Observed: with the pins as the stock drives them, still no DCAM interrupt, no Y data, no sensor register change,
  no pad toggles (build/debug/20261220-212536-a43d14b3/017.png).
- [x] Ruled out (no change, 20261220-212311-8c67210a): releasing soft reset bit 16, APB enable bit 2 and AHB enables
  0x9c005, which the stock boot sets at 0.006 s / ~2.0 s and our boot does not.
- [x] Observed, blind test: with GPIODMSK/INEN open on bank 3 bits 1 (CCIRMCK) and 6 (SCL0) and the pads left in
  their functions, neither toggled while the table went out over I2C (20261220-212754-41aafefd). SCL must toggle, so
  the GPIO input does not see a pad in function mode. MCLK cannot be checked this way; the diagnostic was removed.
- [ ] Open: whether MCLK reaches the sensor, and the remaining unexplained diffs (0x8d200054/58/60/88, AHB priorities
  0x205000b4/c4). The direct way remains a register read on the stock firmware during a live preview.

### E-014 · Live data reaches RAM, but the rendered frame is striped (handset, RAM trials)

- [x] Observed on build `20261220-224302-bc638460` (RAM trial, firmware SHA-256
  `5485204e78b7ec27fe4ddab3042f12c824c3a6722955009f63b234c4afe11988`): Camera frame waited 5 s after DCAM start.
  The table showed intact guard, `Y count/avg 76800/48`, sensor register changes 8, DCAM status bit 0, and INTC1 raw
  bit 6. A second run showed `Y count/avg 76800/131`. Screens: `build/debug/20261220-224531-f2f02439/002.png`
  and `build/debug/20261220-224555-3a9cd0f1/002.png`.
- [x] Observed in the Camera app: a temporary grayscale conversion of the current Y bytes retained the same horizontal
  bands (`build/debug/20261220-224936-19575824/002.png`, RAM trial `20261220-224818-d92dfeb4`). Therefore the
  RGB chroma matrix/order alone does not explain the visible corruption. Packed YUYV/UYVY trials did not produce a
  verified image and were reverted.
- [x] Changed: `Preview::frame()` now reports a frame-acquisition timeout as `0` (`Some(false)` to apps), rather than
  `-1` (`None`, interpreted as permanent camera loss). The diagnostic wait is 5 s to match initial preview startup.
- [x] RAM build `20261220-230401-4c72f48d` kept the viewfinder active after 7 s instead of showing `CAMERA LOST`, but
  the image remained striped (`build/debug/20261220-230509-f985824b/010.png`). This fixes timeout handling, not the
  pixel-layout problem.
- [x] Raw sample captured from both DMA buffers on RAM build `20261220-232300-2c362322`:
  `build/debug/20261220-232440-f4c5bca0/snap.json` (20,064 words). Interpreting every second byte of the first buffer
  as a 120x320 image and rotating it clockwise produced a coherent room image
  (`rotated-cw.png`; snapshot SHA-256
  `d983ea570746fbf040ab6caa0ecfcf0238b88d99d0f03c42948a434ed31451c0`); the opposite rotation was upside down.
  This identifies the source as a portrait 240x320 frame, not four independent image strips. The second buffer has
  lower-variance chroma-like data.
- [x] Fixed `sc-hal::camera::preview_rgb565` to map `(x,y)` to `(319-x)*240+y`, rotating the captured 240x320 planes
  clockwise into the app's 320x240 view. The transform is allocation-free and preserves the existing Y/CbCr
  conversion and scaling. Host tests passed (14).
- [x] Final RAM build `20261220-233311-ffac9a21` (firmware SHA-256
  `b521f5641a763fd556b079fbe70b9e953a432c131f70dd30878aecf9a6542e7d`) showed a coherent live preview after two
  seconds (`build/debug/20261220-233423-9a12e8be/007.png`, SHA-256
  `3274cbc79db1af3582a20016f500e56cba89055135671513d464bb8cebcd7acf`). No NOR flash was programmed.
- [ ] Confirm only on this E281 hardware/build; other board or sensor revisions may use a different orientation.
