# LCD: what the SC6531E can do, and what limits us on the E281

> **Historic numbers:** measured while the UI was LVGL (since replaced by the native UI, `docs/NATIVE_UI.md`); mentions of LVGL below describe that build.

Sources: the SC6531E datasheet knowledge base (`~/gigos/doc_sc6531e/kb`, chapters 1.2.3.2 and 5.4), the GC9307 datasheet
(`docs/GC9307.pdf`), and our driver (`os/platform/sc6531/src/lcd.rs`, `os/drivers/lcd/gc9307`). Statements marked
**(measured)** come from our own phone or emulator runs; **(estimate)** are arithmetic from the numbers here, not tested.

## 1. Summary

| Layer | Limit |
|---|---|
| SoC (LCDC + LCM) | Not the limit. Takes RGB888 in, can output RGB888 over 8, 16 or 24 data pins, dithers, blends two layers |
| Panel (GC9307) | **262,144 colours: 6 bits per channel.** No 24 bit-per-pixel mode. This is the colour ceiling |
| Wiring (E281) | 8-bit LCM bus. Each byte costs a bus write cycle, so more bits per pixel means longer frames |
| Our software | RGB565 everywhere (LVGL, framebuffers, app API). Moving past 16 bits is a software project |

True RGB888 on screen is impossible on the E281 because of the panel. RGB666 is the practical maximum.

## 2. SoC capabilities

### 2.1 LCDC (display controller, registers at 0x20D0_0000)

| Feature | Datasheet (1.2.3.2) |
|---|---|
| Layers | 2: one image layer, one OSD layer, with alpha blending |
| Image layer formats | YUV422, YUV420, YUV400, RGB888, RGB666, RGB565, RGB555 |
| OSD layer formats | RGB888, RGB666, RGB565, RGB555, grey |
| Colour key | one, on one layer |
| Dithering | yes |
| Write-back to memory | RGB888, RGB666, RGB565 |
| Panel sync | FMARK (tearing-effect signal) supported |
| Output | MCU interface via the LCM |

The LCDC reads the framebuffer from RAM by DMA through the external memory controller (EMC). The CPU and the LCDC share that path
(see the bus-channel table in chapter 5), so a transfer in flight competes with CPU memory traffic.

### 2.2 LCM (the MCU/i80 bus, chapter 5.4.2.2)

| Feature | Datasheet |
|---|---|
| Interface type | DBI type B (i80) only |
| Pixel formats on the bus | RGB565 on 8 or 16 bits; RGB666 on 9 or 18 bits; RGB888 on 8, 16 or 24 bits |
| Data bus width | up to 32 bits in the controller; 8, 9, 16, 18 or 24 on actual chips |
| Splitting modes | 8, 9, 12, 16 or 32 (none) bits per transfer; one to four parts per word |
| Chip selects | up to 4 |
| Timing | per chip select: write cycle 1 to 31 cycles, WE# low 0 to 15 cycles, start delay 0 to 7 cycles; same for reads |
| FMARK | usable while DMA refreshes the LCM |

The "RGB565/RGB666, 8-bit/9-bit" line in 1.2.3.2 describes the NLCM path; chapter 5.4 lists the wider set above. Which of them are
wired out on a given package is board-specific.

### 2.3 What the SoC does not have

- The LCM, which is the display output path, supports only DBI type B (i80); the datasheet lists no MIPI DSI and no RGB (DPI) output for it.
- The LCDC feature list (1.2.3.2) names no scaling or rotation. (Rotation does exist: docs/LCD_LAYERS.md.) The camera "review" path scales, but is limited to 480 pixels output width and
  is not a display feature. (Absence from the list is not proof: nobody has read the LCDC register chapter for hidden features.)
- No GPU. Blending beyond the two LCDC layers is done by the CPU.

## 3. The E281

| Item | Value |
|---|---|
| Panel | GC9307, 240 x 320 (an ST7789 is also accepted by the driver) |
| Panel colour depth | 16 bits per pixel (65k colours) or 18 bits (262k) via COLMOD `0x3A`; **no 24-bit mode** |
| Panel interface | 8/9/16/18-bit i80 or serial; the board uses the 8-bit parallel form |
| Pixel format we use | RGB565: COLMOD `0x05`, LCM mode `0x28` (8-bit, two bytes per pixel), image layer RGB565 |
| Framebuffer | 240 x 320 x 2 = 150 KB in PSRAM; LVGL renders into two of them |
| LCM write timing | `wlpw` 50 ns + `whpw` 50 ns per byte (`os/drivers/lcd/gc9307/src/lib.rs`) |
| Full frame | 19 ms **(measured)**, about 8 MB/s |

### 3.1 Cost of other formats (estimates)

Throughput is fixed by the byte write cycle, so frame time scales with bytes per pixel.

| Format on the wire | Bytes per pixel | Full frame (estimate) | Best full-screen rate |
|---|---|---|---|
| RGB565 | 2 | 19 ms (measured) | about 50 fps |
| RGB666 (three 8-bit transfers) | 3 | about 29 ms | about 35 fps |
| RGB888 | 3 | about 29 ms | panel keeps 6 bits per channel, so no visual gain over 666 |

Partial updates (changed rows only) already hide most of this for the UI. Full-screen content (video, NES) feels it.

## 4. Limits in our software

- **LVGL:** `LV_COLOR_DEPTH 16` in `os/lvgl/c/lv_conf.h`. Higher depth means 32-bit framebuffers (2 x 307 KB) and slower blending: the ARM926
  has no SIMD.
- **App API:** `blit`, `fill_rect`, `Obj::image` and `rgb()` are RGB565 (`docs/APP_API.md`). A wider format is an ABI addition.
- **Image decoders** (wallpaper, album art, gallery) convert to RGB565 and do not dither, which shows as banding in gradients.
- **RAM:** 4 MiB PSRAM total; code is copied to the last megabyte and the app arena is 1 MiB. Bigger framebuffers compete with those.

## 5. Quirks found on silicon

- **"Frame done" comes early.** The LCDC reports completion while the LCM FIFO is still draining. Switching the bus to 8-bit command mode at once
  garbles the last pixels (bright dots near the right edge). The driver waits about 0.3 ms and ends every band on an unchanged row
  **(measured)**. The emulator does not model this.
- **Band setup cost.** Each partial-refresh band has a fixed cost, so bands closer than 24 rows are merged (`MERGE` in `lcd.rs`).
- **Two LCM modes.** Panel registers are written in 8-bit command mode (mode `1`, `Lcm::command_mode`); the LCDC DMA needs pixel mode (`0x28`, `Lcm::pixel_mode`). Switching too early after a frame is what triggers the previous quirk.

## 6. Options for better colour

| Option | Gain | Cost |
|---|---|---|
| Dither to RGB565 in the image decoders (ordered or error diffusion) | Removes most banding | CPU time at decode only; no format change |
| RGB666 for static content (wallpaper) | 4x the shades | 3-byte transfers, new framebuffer format path, mode switching |
| RGB666 everywhere | Best the panel can show | LVGL at 32-bit depth, 2x RAM, about 50% more bus time, ABI change |
| RGB888 | None on this panel | Same cost as above |

Recommended: dithering first. Test RGB666 on the phone before committing.

## 7. Open questions

1. How the LCM packs 18-bit pixels on an 8-bit bus in practice: the datasheet lists the modes, but we have not run `COLMOD = 0x06` with 3 bytes per pixel on the phone.
2. What LCDC dithering does for a 666 output. For RGB565 it works (docs/LCD_LAYERS.md); it needs a source with more bits, such as YUV, so it does nothing for frames the shell draws in RGB565.
3. Whether the EMC contention with the CPU matters at 3 bytes per pixel (our 19 ms frame already shares it).
4. FMARK is supported by the LCDC; whether the E281 routes the panel's TE line to it, which would allow tear-free full-frame updates.

## 8. What the stock firmware tells us (disassembly of `~/gigos/flash.bin`, ARM code at flash offset = address)

The vendor LCDC driver is the cluster of small register-setter functions at 0x25100..0x26200 (literal pool at 0x25800..0x25878, base `0x20D00000`).

| Function | Register field | Notes |
|---|---|---|
| 0x253f8 `set_layer_format(layer, fmt)` | layer control, **bits 7:4** | layers at LCDC +0x20 (image), +0x50, +0x80, +0xB0; our code writes `5 << 4` (= RGB565) |
| 0x2533c `set_layer_endian/swap(layer, a, b)` | bits 9:8 and, for layer 0, bits 14:13 | matches our `2 << 8` |
| 0x25878 | layer control, bits 3:2 | called with 1 when format == 5, else with another struct field |
| 0x25e50 `set_mode(n)` | LCDC +0x00, **bits 7:5** | stock uses 7 or 0 (refresh/capture mode), not a pixel format |
| 0x25ddc `set_e0_mode(0..2)` | LCDC +0xE0 bit 5 and bits 7:6 | case 2 = `0x20` + `2 << 6`, which is exactly what our init writes |
| 0x25e90 | LCDC +0xE0, bits 10:8 | set from a panel/config struct field |
| 0x25d08, 0x25e70 | LCDC +0x00 bits 15:8 and 17:16 | |

What this confirms: the format field exists where we thought and the vendor code special-cases the value **5** (our RGB565).
What it does not give us:
- The numeric values for RGB666 and RGB888. They come from a config struct filled elsewhere, and the stock phone only drives this
  panel in RGB565 (its panel init writes `COLMOD = 0x05`), so there is no working 666 or 888 example in the dump to copy.
  The Spreadtrum enum order (0 YUV422, 1 YUV420, 2 YUV400, 3 RGB888, 4 RGB666, 5 RGB565, 6 RGB555) fits the value 5 for RGB565,
  but that is from memory of other Spreadtrum LCDC drivers, not from this chip's documents.
- Which LCM splitting setting (`rf_data_num`) makes the bus send three bytes per pixel.

Next experiment: add a Display test page that switches the image layer to the guessed RGB888/RGB666 values, LCM splitting to three
parts and `COLMOD` to `0x06`, and shows a gradient. A wrong guess shows garbage on screen but cannot damage the phone (it touches only
display registers; nothing is written to flash).

## 9. RGB666 switch and colour test page (built, not yet run on the phone)

- **Settings > Display > Colour mode** toggles RGB565 / RGB666 (`Display::set_color_mode`). Not saved: every boot starts in RGB565, so a bad 666 path can never lock the user out.
- RGB666 mode writes `COLMOD = 0x06` and still uses the LCDC DMA: the CPU expands the changed rows of the 565 frame into the panel's byte
  stream (R, G, B per pixel, six bits in D7..D2; GC9307 datasheet table 12, 8080-I 8-bit bus) in a small scratch buffer, packed as 16-bit words
  (3 words per 2 pixels), and the DMA sends it as 360-pixel-wide RGB565 rows. The first version let the CPU write every byte to the bus and was
  visibly laggy. Source pixels are still RGB565 (widened by repeating the top bit), so the UI gains nothing in colour.
  The scratch is 2 x 32 rows (46 KB, made possible by halving LVGL's heap, see `docs/RAM.md`): a full frame is 10 DMA chunks, each paying the
  0.3 ms "frame done" wait (estimate: 666 full frame about 32 ms against 19 ms in 565; not measured).
  The LCDC 666/888 layer values (section 8) are still guessed and not used.
- **Settings > Colour test** draws four ramps (grey, red, green, blue), each as a 565 strip above a 666 strip, straight to the panel
  (`Display::color_ramp`). If 666 works, grey/red/blue bands are half as wide in the lower strip; green (6 bits in both) is the control and must match.
- Verified: host tests, device-target build, Display page rendering. Pending on hardware: the 666 colours themselves, the DMA word packing, frame time in 666 mode.
