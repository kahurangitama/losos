# Hardware JPEG decoder (SC6531E)

The video block (`0x2021_0000`) decodes baseline JPEG and writes through the camera block (DCAM, `0x2020_0000`). It is not in the
datasheet. Source of the values: the stock firmware's picture decode (`user.bin` `0x081a333c..`) plus RAM trials on the E281,
2026-12-22. Code: `os/hal/src/jpeg.rs` (headers), `os/platform/sc6531/src/jpeg.rs` (driver), `sc_image::Planar` (colours),
`System::picture_load` and the app call `picture_load` (Gallery, wallpapers). Test: service menu (dial `#*56767*#`) > JPEG decoder.

## Observed on the phone
- Luma plane in plain byte order; chroma plane is Cb, Cr pairs. 4:2:0, 4:4:0 and 1x4 files give chroma halved both ways; 4:2:2 and
  4:4:4 halved across only; grey files give none. Full, 1/2 and 1/4 size work, so do restart markers and optimised Huffman tables.
- The end flag (`0x20211810` bit 2) comes only if zeroes follow the data (128 bytes are enough; the minimum is not known).
- Two bitstream buffers, addresses `0x20200050/54`, words in each in the low bits of `0x20210400`. Bit 31 / 30 = buffer 0 / 1 is
  ready; the hardware clears it when that buffer is used up, takes the other one, and waits if neither is ready.
- **The address registers move with the reading**: write the address again before setting a ready bit, or the data comes from
  behind the buffer.
- **Start order**: addresses and length before the tables, both ready bits together after them. Setting the length to 0 first and the
  ready bits one at a time left the reader dead (`0x20210418` bit 31 stayed 0; which of the two mattered was not separated).
- One row of MCUs can be decoded at a time into two output buffers in turn (`0x20200040/44`, `48/4c`, chosen by `0x20211810` = 1 / 2).
  The next row is decoded while the CPU converts the one before.

## Films (`film_frame`, `apps/video`)
Motion-JPEG AVI. Sound: plain PCM only (8 or 16 bits, mono or stereo, up to 48 kHz), the picture follows it; other sound (MP3) is
skipped and the film plays silent. Up/Down change the volume of the phone, in sideways full screen Left/Right.
Sound is tested in the simulator only (2026-12-23), not yet on the phone. Frames may lack Huffman tables (the standard ones are used). In full screen the picture is drawn into a
second frame at the end of the app arena while the one before is still being sent; it needs 150 KB behind the app's memory, else the
display's own frame is used and each picture waits for the transfer. Measured on the phone, 2026-12-22:

| Film | Window | Full screen, sideways |
|---|---|---|
| 320x240, 25 fps | 27.5 ms a frame, every frame shown (before rows overlapped) | a frame every 41.8 ms, about 24 fps |
| 640x480 4:2:2, 15 fps | 69 ms a frame (before rows overlapped) | 65 ms of work a frame, just inside the 66.7 ms there are |

## Not done, not known
- 4:1:1 (4x1): not tested, goes to the software decoder. So do progressive files, 12-bit files and widths over 4096.
  The software decoder cannot do progressive files either: Gallery says "Can't open this picture".
- Gallery on the phone (2026-12-22): 16 of the 17 pictures on the card are decoded by the hardware, seen with a build that painted refused ones; the 17th is progressive.
- Interrupts of the block are not used. The encoder works on the phone (2026-12-23, one run): 12 ms for a 240x320 frame, 12,272 bytes, the decoded picture matches. It reads 4:2:2 strips of 8 rows whatever sampling is asked for, so only 4:2:2 is used; the scan may be closed only after the output has stopped growing (`jpeg::encode`). It takes the camera's DCAM, which has to be started again afterwards. Stock code: `FUN_0822f4fa`, `f56a`, `f5ba`, `f604`, `08395124`, `083951ea`, `08300a24`, `0839522a`, `083950e0`; bits are written through `0x20210408` (command), `0x2021040c` (data), `0x20210414` (count), codes through `0x20210c04`.
