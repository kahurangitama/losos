# LCD: controller, bus and panel (SC6531E, Ergo E281)

### 1. Overview & Boundaries

The LCDC reads layers from RAM by DMA, blends and converts them, and sends the result through the LCM (i80 bus) to the panel, or writes it back to memory.
All register access is in `os/platform/sc6531/src/lcd.rs`; the panel sequences are in `os/drivers/lcd/gc9307`, layer types in `os/hal/src/layer.rs`, panel choice by id in `vendor/ergo/e281/src/panel.rs`.
No vendor code is called: the stock firmware is only evidence.

| Part | Limit |
|---|---|
| LCDC | 2 layers by the datasheet (image, OSD), one colour key; no scaling in the datasheet or in the stock setters |
| LCM | i80 (DBI type B) only; RGB565 on 8/16 bits, RGB666 on 9/18, RGB888 on 8/16/24 |
| Panel GC9307, 240 x 320 | 262K colours: COLMOD `0x05` (16 bpp) or `0x06` (18 bpp), no 24 bpp. RGB888 output gains nothing |
| Board | 8-bit bus: 2 bytes per RGB565 pixel, 3 per RGB666 pixel |
| Software | Framebuffers and app drawing are RGB565, also in the RGB666 mode |

### 2. Memory Map, ABI & Hardware Invariants

**LCDC, base `0x20D00000`.** "Used" = written by our driver; "stock" = known only from the disassembly.

| Register | Meaning | Status |
|---|---|---|
| +0x00 bit 0 / bit 3 | enable / start | used |
| +0x00 bits 1, 2 | sync control, we set 1 and 0 like stock; see Open Hypotheses | used |
| +0x00 bit 4 | dithering | used |
| +0x00 bits 7:5 | output interface: 0 = LCM, 7 = interface type 5 | 0 used |
| +0x00 bits 17:16 | widening of 565: 0 repeats the top bits, 1 zeroes, 2 repeats the lowest bit | 0 used |
| +0x04, +0x08, +0x0c | screen size, output window start and size | used |
| +0x10 | background colour | used |
| +0xe0 bit 0 | write-back on | used |
| +0xe0 bits 2:1, 4:3 | write-back format (0 RGB888, 1 RGB666, 2 RGB565), byte order (2 for RGB565) | RGB565 used |
| +0xe0 bits 7:5 | bits 7:6 = 1, bit 5 = 0: memory; bits 7:6 = 2, bit 5 = 1: panel through the LCM | used |
| +0xe4, +0xe8, +0xec, +0xf0 | output address >> 2, y:x, height:width, row length. For the panel, +0xe4 is the LCM data address >> 2 | used |
| +0x100, +0x104, +0x108, +0x10c | YUV conversion on, contrast `0x40`, saturation `0x40`, brightness 0 (signed, 9 bits) | used |
| +0x110, +0x114, +0x118, +0x11c | interrupt enable, clear, masked status, raw status; bit 0 = frame done | used |

**Layers:** image at +0x20, the one over it at +0x50. Stock also has setters for +0x80 and +0xb0.

| Offset in layer | Meaning | Status |
|---|---|---|
| +0 bit 0 / bit 1 | layer on / colour key on (not for the image) | used |
| +0 bits 3:2 | 1 = one alpha for the layer | 1 used |
| +0 bits 7:4 | 0 YUV 4:2:2, 1 YUV 4:2:0, 2 grey, 3 RGB888, 4 RGB666, 5 RGB565, 6 RGB555. RGB888 and RGB666 take 4 bytes per pixel | 0, 1, 5 used |
| +0 bits 9:8 | byte order: 2 for RGB565, 1 for luma | used |
| +0 bits 12:10 | quarter turns clockwise; the size register keeps the size in memory | 0 to 3 used |
| +0 bits 14:13 | chroma byte order: 1 = Cb, Cr | used |
| +4, +8 | address >> 2 of pixels or luma; of chroma (image) or per-pixel alpha (over) | alpha: stock |
| +0xc, +0x10, +0x14 | height:width, row length in pixels (12 bits), y:x | used |
| +0x18, +0x1c, +0x20 | alpha (255 covers), colour of a grey layer, key colour in RGB888 | +0x1c: stock |

**LCM, base `0x20800000`.** Panel windows start at `0x60000000`.

| Register | Meaning |
|---|---|
| +0x00 `LCM_CFG0` | turnaround times, `cs_position` in bits 1:0 |
| +0x08 `LCM_STS0` | bit 1 = busy, bit 0 = write buffer busy |
| +0x10 + 0x10 * cs | splitting: `1` = one bus cycle per halfword (commands), `0x28` = two bytes, high byte first (pixels) |
| +0x14 + 0x10 * cs | write and read timing |

**Invariants**

- Layer addresses are 4-byte aligned; stride and height ≤ 0xfff; YUV width is even (`Layer::valid`).
- The D-cache is cleaned before every DMA read. For write-back, `out` is 32-byte aligned and a multiple of 16 pixels long, because its cache lines are invalidated.
- Panel registers are written only in command mode (`Lcm::command_mode`); LCDC DMA needs `Lcm::pixel_mode`. The mode may change only when the bus is idle.
- In RGB666 mode `compose` to the panel returns `Err(3)`: that path sends 16-bit pixels only.
- The colour mode is not saved, so every boot starts in RGB565.

### 3. Execution Flow (Critical Path)

**Partial refresh** (`transfer` → `send_band`)

1. Changed rows become bands; gaps of up to 24 rows are merged (`MERGE`), because each band has a fixed setup cost.
2. `wait_done` polls +0x118 bit 0, clears it in +0x114, then spins about 0.3 ms. Without that delay the last pixels were garbled (bright dots near the right edge).
3. The band is extended by one unchanged row, so a damaged tail repeats what is on the glass.
4. Command mode → panel window (`0x2a`, `0x2b`, `0x2c`) → pixel mode → sizes and address → cache clean → start.

**RGB666** (`send_band_666`): the CPU expands RGB565 rows into R, G, B bytes (6 bits in D7..D2), 3 halfwords per 2 pixels, in two 32-row buffers (`SCRATCH`, 46 KB). The LCDC sends them as RGB565 rows 360 pixels wide.

**Layers** (`compose_layers`): synchronous, 200 ms timeout, restores the image layer and +0xe0/+0xe4 afterwards. Rows it paints are marked `stale` and redrawn by the next transfer. Only the service test calls it.

**Measured on the phone**

| Case | Result |
|---|---|
| Full RGB565 frame to the panel | 19 ms |
| YUV 240 x 180 to the panel | 11 ms; the picture on the glass was not checked |
| RGB565 240 x 320 to memory | 5 ms, every pixel exact |
| YUV 4:2:0 and 4:2:2 to memory | 6 ms, mean difference 0.7 of 255 from full-range BT.601 |
| Colour key; layer alpha 0 / 64 / 128 | exact; linear |
| Dithering, YUV to RGB565 (one run) | mean error 0.6 of 255 with it, 1.0 without; no slower |

Bus cost, calculated: 6 + 6 cycles of WE# plus 1 of turnaround at 104 MHz ≈ 125 ns per byte. That gives 19.2 ms for RGB565 and about 29 ms for RGB666 before band overhead (RGB666 not measured).

### 4. Vendor Firmware Evidences (Disasm References)

Addresses are the `@` comments in `vendor/ergo/e281/re/ps.S`. LCDC setters are at `0x25118..0x260dc`; `0x2398c` programs a frame, `0x24aa4` the image layer.

| Адреса / Символ вендора | Що робить у стоковій прошивці | Вплив на наш код (файл/символ) |
|---|---|---|
| `0x45fc4`, `0x460b0`, `0x460d2` | Wait on LCM +8 bit 1 (`ldr r1,[r0,#8]; lsls r1,#30; bmi`) before a mode change or a panel write; then write `0x28` or `1` | Same modes. **Mismatch:** `lcd.rs::wait_idle` polls +0 bit 1, which is `cs_position`, so it does not wait |
| `0x25ddc` | +0xe0 bits 7:5 for memory (0), interface type 5 (1), LCM (2) | `LcdcDisplay::new`, `compose_layers` |
| `0x240cc..0x24148` | Interface type 5: +0 bits 7:5 = 7; otherwise LCM pixel mode and 0 | We use the LCM branch |
| `0x24314`, called at `0x5a9c` and `0x6e14` | Stores +0 bit 1 = 1, bit 2 = 0 for each display; `0x239b0` applies them and forces bit 1 during write-back | `LcdcDisplay::new` |
| `0x253f8`, `0x245dc` | Format in bits 7:4; bytes per pixel: 4 for formats 3 and 4, 2 for 5 and 6 | `set_layer` |
| `0x25b54` | Write-back format: layer formats 3, 4, 5 become 0, 1, 2 | `compose_layers` |
| `0x23ee8`, `0x24e44`, `0x23f30` | Dithering is cleared if any enabled layer is RGB565 | Dithering only helps sources with more bits, such as YUV |
| `0x23e18..0x23ed4`, `0x25e70` | Key colour widened from 565 by the same rule as +0 bits 17:16 | Key repeats the top bits |
| `0x24450` | YUV registers = 1, `0x40`, `0x40`, 0 | `compose_layers` |
| `0x7315c` | Reads panel command `0x04`, compares with `0x9307` | `gc9307::read_id` |
| `0x72e24`, reached from `0x7308e` in the panel table `0xa4400` | Full GC9307 init: MADCTL `0x48`, COLMOD `0x05`, `0x35 0x00`, `0x44 0x00 0x0a`, own gamma | `gc9307::init` sends the same values since 2026-12-27; before that `0x89`, `0xec`, `0xc3`, `0xc4`, `0xc9`, `0xf0..0xf3` came from fpdoom |
| `0xa4430` | Bus timing 30, 150, 150, 40, 50, 50 ns | Equal to `gc9307::TIMING` |

### Picture settings (Settings > Display & theme > Screen picture)

- `Picture` in `os/hal`, page in `os/shell/src/picture.rs`, registers in `gc9307::set_picture`. Applied without redrawing.
- **Contrast**: only `0xc9` (vrh), 2 codes = 0.04 V a step. The swing is 3.7 V + 0.02 V * vrh in both polarities (datasheet 6.4.4 to 6.4.6), so its middle stays.
- **Middle tones**: levels 20 and 43 in `0xf0..0xf3`, 3 codes a step, both polarities alike.
- `0xc3`, `0xc4` are not offered: they move the middle of the swing, which must match the module (flicker, image left on the glass). Calculated middle: stock 0.66 V, fpdoom set 0.88 V.
- The panel has one curve for red, green and blue, so warmth would cost CPU time per pixel.

### 5. Build & Tooling

- Layer, colour depth and speed tests: `screen_layers`, `colour_depth`, `display_speed` in `os/shell/src/testrun.rs` (service menu, `#*56767*#`).
- Colour ramps, a 565 strip over a 666 strip: `color_test` in `os/shell/src/runner.rs`.
- Panel datasheet: GC9307 (kept outside the repository).

### Open Hypotheses / TODO

- Polling LCM +8 bit 1 in `wait_idle` may remove the need for the 0.3 ms delay and the extra row; needs a phone test.
- RGB666 mode (colours, word order, frame time) has not been confirmed on the phone; see `docs/need_improve/human-check-needed.md`.
- LCM splitting `0x70` should send 3 bytes per 32-bit word (datasheet table 5.4-3), which would allow RGB666 without CPU expansion; untested.
- LCDC +0 bit 1 probably means "do not wait for FMARK". Command `0x35` turns the panel's TE output **on**; whether the E281 routes it to the FMARK pin is unknown.
- Whether the stock gamma and voltages look better than the fpdoom ones (`SOFT`), and whether "Middle tones" to the right makes them lighter, is untested on the phone.
- Meaning of layer bits 15 and 16, and of +0xe0 bits 10:8, 15 and 16, is unknown.
