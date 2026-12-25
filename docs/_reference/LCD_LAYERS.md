# Screen layers of the LCDC (SC6531E)

The display controller puts an image and a second picture over it together while it sends them, turns them, converts YUV to RGB,
and can write the result to memory instead of the panel. Driver: `compose` in `os/platform/sc6531/src/lcd.rs`, types in
`os/hal/src/layer.rs`. Test: service menu (dial `#*56767*#`) > Screen layers. Nothing uses it yet; it is meant for video.

## Measured on the phone (2026-12-22, RAM build)

| What | Result |
|---|---|
| RGB565 240 x 320 into memory | every pixel right, 5 ms |
| YUV 4:2:0 and 4:2:2 into memory | mean difference from full-range BT.601 in software 0.7 of 255, 6 ms |
| Colour key | every pixel right |
| Layer alpha 0 / 64 / 128, white over green | red 0 / 8 / 16 of 31: linear, 255 covers |
| Turn 1, 2, 3 | 90, 180, 270 degrees clockwise |
| Dithering, grey slope of 48 levels over 240 pixels, YUV into RGB565 memory (2026-12-24, one run) | works: mean of 8 x 8 pixels off by 0.6 of 255 with it, 1.0 without; 51,918 of 76,560 pixels unlike the one above, 0 without; 5 ms, no slower |
| YUV 240 x 180 to the panel | 11 ms (the time of the 8-bit bus); the picture on the glass has not been looked at |

## Registers (base 0x20d00000)

From the vendor's setters at ps 0x25118..0x260dc and their callers 0x2398c, 0x24aa4 (`~/gigos/flash.bin`). "Tried" = used by our
driver on the phone; the rest is only read from the code.

Layers: +0x20 image, +0x50 over it; the vendor code also has setters for +0x80 and +0xb0, but the datasheet promises two layers.

| Offset in layer | Meaning | |
|---|---|---|
| +0 bit 0 | on | tried |
| +0 bit 1 | colour key on (not the image) | tried |
| +0 bits 3:2 | 1 = one alpha for the layer, always so for RGB565; other values: alpha per pixel | 1 tried |
| +0 bits 7:4 | 0 YUV 4:2:2, 1 YUV 4:2:0, 5 RGB565 tried; 2 grey, 3 RGB888, 4 RGB666, 6 RGB555 by the datasheet's order | |
| +0 bits 9:8 | byte order: 2 for RGB565, 1 for luma bytes | tried |
| +0 bits 12:10 | quarter turns clockwise; the size register keeps the size in memory | 0..3 tried |
| +0 bits 14:13 | chroma byte order: 1 = Cb, Cr | tried |
| +0 bits 15, 16 | unknown | |
| +4, +8 | address >> 2 of the pixels or luma, and of the chroma (image) or alpha (over) | tried but alpha |
| +0xc, +0x10, +0x14 | height:width, pixels from row to row, y:x | tried |
| +0x18 | alpha | tried |
| +0x1c | colour of a grey layer | |
| +0x20 | key colour, RGB888 (565 widened by repeating the top bits) | tried |

| Register | Meaning | |
|---|---|---|
| +0x00 bit 4 | dithering; the vendor switches it off when a layer is RGB565 | tried, YUV in, RGB565 out |
| +0x00 bits 17:16 | how 565 is widened: 0 repeat the top bits, 1 zeroes, 2 repeat the lowest bit | 0 tried |
| +0xe0 bit 0 | write to memory instead of the panel | tried |
| +0xe0 bits 2:1, 4:3 | its format (0 RGB888, 1 RGB666, 2 RGB565) and byte order (2 for RGB565) | 565 tried |
| +0xe0 bits 7:6 | 1 with bit 5 clear for memory, 2 with bit 5 set for the panel | tried |
| +0xe4, +0xe8, +0xec, +0xf0 | address >> 2, y:x, height:width, row length | tried |
| +0x100, +0x104, +0x108, +0x10c | YUV conversion on, contrast 0x40, saturation 0x40, brightness 0 (signed, 9 bits) | tried |

## Limits

- No scaling was found in the vendor's setters; the JPEG decoder can halve and quarter (docs/JPEG_HW.md).
- In the RGB666 colour mode `compose` refuses to draw to the panel: the controller sends 16-bit pixels only.
- `compose` waits until the transfer is over. Video will want to decode the next frame meanwhile.
