# Hardware LZMA unpacker (SC6531E)

Block at `0x20e0_0000`. **Not run on the phone yet**: everything here is from the datasheet, the stock firmware's code, host tests
and the emulator. Code: `os/lzma` (the packed format, both ways, in software), `os/platform/sc6531/src/lzma.rs` (driver),
`Platform::lzma_unpack`. Test: service menu > LZMA unpacker, only in builds with the feature `lzma-test`.

## Registers (datasheet, section 5.15; names shortened)
| Offset | Register | Bits used |
|---|---|---|
| 0x00 | CTRL | 0 start, 1 transfer, 2 buffer enable, 3 buffer full |
| 0x04 | STATUS | |
| 0x08 | INT | raw: 24 finished, 25 bus error, 26 data error, 27 output length, 28 buffer length; masked 16-20; clear 8-12; enable 0-4 |
| 0x0c / 0x10 | source / destination address | |
| 0x14 / 0x18 | source / destination length | |
| 0x1c-0x34 | output in pieces through a buffer, stop | not used |

The datasheet prints the offsets with 0x1000 added; the base comes from the stock firmware's table of register ranges.

## Stock driver (ps.bin, ARM mode, 0x4f884..0x4fa54; start 0x349d8)
Clock bit 16 of `0x20501080` (off: `0x20502080`), reset bit 13 (`0x20501040` / `0x20502040`), `0x8d200088 |= 3`, interrupt line 45.
Its wrapper (0x34abc) works around some sources that are off a cache line; our driver takes only addresses on 32 bytes. We poll,
with a time limit, and reset the block after a failure so that it cannot go on writing to memory.

## Format
The 13-byte header of `.lzma` (properties 0x5a = lc 0, lp 0, pb 2; window 256 KB; 64-bit size), then LZMA in which a literal after a
match is coded like any other literal. **Ordinary `.lzma` / `.xz` files do not work**; pack with
`cargo run --release -p sc-lzma --example lzma pack IN OUT`. Basis: the one packed piece in the stock firmware (its DSP patch)
unpacks fully with these rules. That the chip accepts other data of this kind is not proven.

## Sizes (host, own packer; every packed file but `.code` checked with a second, independent decoder)
| Data | Bytes | Packed | |
|---|---|---|---|
| Bluetooth controller image | 206,536 | 112,540 | 54% |
| Bluetooth first image | 14,292 | 5,787 | 40% |
| DSP patch | 52,404 | 22,050 | 42% |
| `.code` | 474,940 | 321,346 | 68% |
| `.text` | 210,008 | 76,925 | 37% |
| `.cold` (runs in place from flash) | 40,776 | 30,203 | 74% |
| music.cvr / gb.cvr (on the card) | 245,684 / 119,156 | 108,147 / 48,574 | 44% / 41% |

The first three together: 273,232 -> 140,377, so **about 133 KB of flash**. No RAM is saved: they run from RAM unpacked.

## Decision (provisional, until the phone has run the test)
Apps: `.cvr` files are packed in this format (`docs/CAVIAR.md`). The loader tries the block first and unpacks in software when it
fails or the CRC-32 does not match, so a wrong result cannot start. Not covered: a block that writes outside its output; the test
page looks for that ("BEYOND"), so run it on the phone before packed apps.

Images inside the firmware are not packed now: flash is not short. If it gets short, start with the three images above. Costs: the Bluetooth driver
re-reads single pages of its image from flash (`fresh()`), which would become unpacking all of it again; the DSP patch is used in
place from flash and would need 52 KB of RAM while it is loaded.

## Emulator
The page's five data sets unpack correctly in software and in the emulator's model of the block. Its times say nothing about the
chip, and the model reports no errors, so the row Damaged shows "missed" there.

## Running it on the phone
The page and the packer do not fit a RAM trial beside everything else, so some crates are built for size:
`E281_FEATURES=lzma-test E281_RAM_SMALL=losos-wallpaper,sc-image,sc-nui,sc-bluetooth tools/e281 ram-build`.
Expected: five rows with times in both columns, Damaged "seen" / an error code or "missed". "WRONG" = different data, "BEYOND" = the
chip wrote past its output, `ERR xx01` bad input, `xx02` reported by the chip, `xx03` timeout (`xx` = top byte of INT).
