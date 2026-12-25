# SC6531E hardware JPEG

## Overview and boundaries

The VSP processes JPEG scans and uses DCAM to transfer bitstream and pixel buffers. The [HAL parser](../../os/hal/src/jpeg.rs#L210) prepares tables from the JPEG headers. The [SC6531E driver](../../os/platform/sc6531/src/jpeg.rs) programs MMIO and polls for completion. The [kernel](../../os/kernel/src/lib.rs#L124) streams scan bytes from storage and passes decoded strips to [RGB565 conversion](../../os/image/src/lib.rs#L302).

## Memory map and hardware contracts

| Register or window | Driver contract |
|---|---|
| `0x2020_0000` DCAM configuration | Write `0x19` and poll bit 7 before writing table RAM. Write `0x09` to return the window to the accelerator. |
| `0x2020_0040/44`, `0x2020_0048/4c` | Luma and chroma addresses for two MCU-row banks. Decode writes to these banks. Encode reads from them. |
| `0x2020_0050/54`, `0x2021_0400` | Bitstream bank addresses and bank length in 32-bit words. In decode mode, bits 31 and 30 publish bank 0 and bank 1. The hardware clears a ready bit after consuming its bank. Reload the bank address before publishing it again. |
| `0x2021_0418`, `0x2021_0800` | The decoder waits for BSM bit 31 before starting VLD. It polls VLD bit 30 for errors. |
| `0x2021_1808`, `0x2021_1810`, `0x2020_0068` | MBIO position reports intermediate-row progress. MBIO bits 0 and 1 select banks and bit 2 reports end of the last decode row. Before consuming decoded pixels, wait for DCAM bit 0 to clear. |
| `0x2020_0300`, `0x2020_2000` | Quantization table RAM and entropy table RAM. Decode loads Huffman symbols in the second window. Encode loads packed Huffman codes there. |
| `0x2021_0c04`, `0x2021_0408/0c/14` | Encoder VLC close control, BSM command, BSM data, and output bit count. |

Register writes and polling conditions are defined in [`load`](../../os/platform/sc6531/src/jpeg.rs#L47), [`Bits`](../../os/platform/sc6531/src/jpeg.rs#L60), [`run`](../../os/platform/sc6531/src/jpeg.rs#L95), and [`encode`](../../os/platform/sc6531/src/jpeg.rs#L239).

- DCAM is exclusive to the JPEG operation. [`powered`](../../os/platform/sc6531/src/jpeg.rs#L211) enables the clock, resets the block, and restores clock state after the operation. For video capture, [`Preview::film`](../../os/platform/sc6531/src/camera.rs#L948) pauses camera DMA around encoding and restarts DCAM afterward.
- [`decode`](../../os/platform/sc6531/src/jpeg.rs#L186) aligns the two pixel banks and two bitstream banks to 256 bytes. Each bitstream bank is 2–32 KiB. The CPU cleans input banks before DMA and flushes/invalidates decoded banks before reading them.
- The [header parser](../../os/hal/src/jpeg.rs#L264) accepts 8-bit sequential SOF0/SOF1 with all components in one scan. The driver supports full, half, and quarter scale, rejects horizontal 4:1:1, and caps **MCU-padded** dimensions at 4096 × 8192 and MCU counts at 1023 per axis. Gallery and [Video](../../apps/video/src/lib.rs#L356) can try software decoding when hardware fails. The [software JPEG decoder](../../os/image/src/lib.rs#L1) supports baseline JPEG.
- Output is byte luma followed by interleaved Cb/Cr, one pair per two luma pixels horizontally. Chroma covers two luma rows for 4:2:0, vertical 4:2:2, and vertical 4:1:1. It covers one row for 4:2:2 and 4:4:4. Grayscale has no chroma plane. [Sampling conversion](../../os/hal/src/jpeg.rs#L18) · [Pixel conversion](../../os/image/src/lib.rs#L302)
- The encoder uses 4:2:2 input in strips of eight lines, with equal luma and interleaved Cb/Cr byte counts per strip. It requires width divisible by 16, height divisible by 8, and 256-byte-aligned bitstream output. [Encoder buffer setup](../../os/platform/sc6531/src/jpeg.rs#L239)

## Critical path

### Decode

1. Load both bitstream bank addresses and set the bank length before loading the tables. Clean the banks and zero-fill unread bytes on short reads, including at EOF. After installing the tables and geometry, publish both ready bits in one write and wait for BSM readiness.
2. Clear DC predictors and program the restart interval from DRI. Start one MCU row at a time in alternating MBIO banks. Refill input when the decoder is paused or starved, rewriting the input address before publishing each bank.
3. Use the MBIO position for intermediate rows. For the last row, require MBIO bit 2. Require DCAM idle before making the row available to the CPU. Start the next bank before converting the preceding row. [Driver sequencing](../../os/platform/sc6531/src/jpeg.rs#L107)

Motion-JPEG AVI supplies one JPEG scan per frame through `film_frame`. The HAL supplies standard Huffman tables when a frame omits them. Full-screen output can alternate the display framebuffer with a second RGB565 frame behind the app arena. At 240 × 320 the second frame takes 150 KiB plus any alignment padding. When space is unavailable, the direct framebuffer path waits for the preceding display transfer. [Video frame path](../../apps/video/src/lib.rs#L356) · [HAL test](../../os/hal/src/jpeg.rs#L405) · [Framebuffer allocation](../../os/kernel/src/lib.rs#L256)

### Encode

1. Alternate the two 4:2:2 input strip banks. Wait for each strip bit to clear and DCAM to become idle before reusing the bank.
2. After the last strip, wait for MBIO end and a stable BSM bit count before closing VLC. Wait for BSM write readiness, write the EOI marker `0xffd9`, flush BSM, then read the output size as bits divided by eight. [Encode and flush sequence](../../os/platform/sc6531/src/jpeg.rs#L285)

## Stock firmware evidence

Addresses are virtual addresses printed after `@` in the Ergo E281 [`user.S` listing](../../vendor/ergo/e281/re/user.S).

| Stock address | Instruction or register evidence | Driver consequence |
|---|---|---|
| [`0x081a333c`](../../vendor/ergo/e281/re/user.S#L855327), [`0x081a36e8–0x081a3704`](../../vendor/ergo/e281/re/user.S#L855827) | Thumb picture-decode entry and slice launch. The `str` sequence programs MBIO bank control, slice size and start, then writes 1 to VLD. | `run` starts each MCU row through MBIO and VLD. |
| [`0x081a3710–0x081a3738`](../../vendor/ergo/e281/re/user.S#L855848) | The Thumb poll tests VLD bit 30, MBIO bit 2 at `0x2021_1810`, and DCAM bit 0 at `0x2020_0068` through literal bases and offsets. | `run` checks decode errors and waits for end plus bus idle on the last row. |
| [`0x081b3cfc–0x081b3d18`](../../vendor/ergo/e281/re/user.S#L891221), [`0x081b3d5c–0x081b3d60`](../../vendor/ergo/e281/re/user.S#L891246) | Stock table loading writes `0x19`, polls for `0x80`, and packs two quantizers into a word with `orr` and `lsl #16` before the store. | `load` uses the table-access handshake. The HAL packs quantizers into two 16-bit lanes. |
| [`0x08395124`](../../vendor/ergo/e281/re/user.S#L1842831), [`0x083951ea`](../../vendor/ergo/e281/re/user.S#L1842933), [`0x083950e0`](../../vendor/ergo/e281/re/user.S#L1842793) | Thumb setup stores DCAM size and buffer addresses. BSM capacity is written in words with `asrs #2`. The start routine writes the VLC and MBIO registers. | `encode` programs DCAM banks and BSM capacity before submitting strips. |
| [`0x0822f5ba–0x0822f5f4`](../../vendor/ergo/e281/re/user.S#L1140953), [`0x0822f63a–0x0822f65c`](../../vendor/ergo/e281/re/user.S#L1141017) | Thumb stores close VLC at `0x2021_0c04`, send `0xffd9` through BSM, then issue BSM command 2 and read the bit count with `lsrs #3`. | `encode` closes the scan, writes EOI, and flushes before returning the byte count. |

## Verification

- Host table and header tests: `cargo test -p sc-hal jpeg::tests`. They check stock register values, encoder table packing, and Motion-JPEG frames with omitted Huffman tables. [HAL tests](../../os/hal/src/jpeg.rs#L358)
- On-device decoder comparison: dial `#*56767*#` and select **JPEG decoder**. It compares software output with full, half, and quarter hardware output and exercises repeated refills with small buffers. [Service menu](../../os/shell/src/tests.rs#L1) · [Test implementation](../../os/shell/src/testrun.rs#L610)

## Open hypotheses

- The minimum zero-filled tail needed to reach the final decode flag is unverified. The driver zero-fills the unused portion of each input bank.
- The output layout for horizontal 4:1:1 is unverified. The hardware driver declines that mode.
- A hardware signal that directly confirms the last encoded block has reached BSM is unverified. The driver waits for the output bit count to stay unchanged for more than 1 ms before closing VLC.
