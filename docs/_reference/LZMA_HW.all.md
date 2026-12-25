# SC6531E hardware LZMA unpacker

## Overview & Boundaries

The SC6531E platform implements [`Platform::lzma_unpack`](../../os/hal/src/lib.rs) with a [polled Rust MMIO driver](../../os/platform/sc6531/src/lzma.rs). [`sc-lzma`](../../os/lzma/src/lib.rs) provides the matching software packer and decoder. Two software decoders agree on the stock Ergo E281 DSP stream. Acceptance of newly packed streams by the physical accelerator remains unverified.

## Memory Map, ABI & Hardware Invariants

Registers are relative to `0x20e0_0000`, the base used in the stock driver. [SC6531E device specification §5.15.3](../library/SC6531E.pdf) lists the same register sequence starting at offset `0x1000`.

| Offset | Register | Driver contract |
|---|---|---|
| `0x00` / `0x04` | CTRL / STATUS | Set CTRL.START (bit 0) in the value read from STATUS. |
| `0x08` | INT | Raw bits 24–28 carry completion, master error, decode error, destination length and buffer length, respectively. The driver polls raw bits and clears them with bits 8–12 (`0x1f00`). Masked status is at bits 16–20 and enables are at bits 0–4. |
| `0x0c` / `0x14` | SRC / SRC_LEN | Packed stream address and byte count, including the header. |
| `0x10` / `0x18` | DST / DST_LEN | Destination address and declared unpacked byte count. |

- [Clock and reset](../../os/platform/sc6531/src/hw.rs) use AHB set/clear aliases. Clock bit 16 uses `0x20501080` / `0x20502080`, and reset bit 13 uses `0x20501040` / `0x20502040`. Clock-source setup ORs `3` into `0x8d200088`.
- The Rust driver requires 32-byte-aligned source and destination addresses and a destination slice length divisible by 32. The packed length and the programmed `DST_LEN` can be unaligned. Before starting, the driver cleans source cache lines and writes back and invalidates destination cache lines. [Cache helpers](../../os/platform/sc6531/src/cpu.rs)
- The [packer](../../os/lzma/src/pack.rs) emits a 13-byte header with property `0x5a` (`lc=0, lp=0, pb=2`), a 256 KiB dictionary field and a 64-bit little-endian unpacked length. The payload uses the normal literal tree even after a match. Use a stream produced by `sc-lzma` for this format.
- The hardware wrapper checks the property and uses the low 32 bits of the unpacked length, which must be nonzero and fit in the destination slice. The software decoder additionally requires the high 32 bits to be zero. Neither wrapper validates the dictionary field.

## Execution Flow (Critical Path)

1. Validate the header and buffer alignment, prepare the cache, enable the clock, reset the block and configure its clock source.
2. Program the source and destination, clear pending flags and start. Poll for completion or any raw error bit. The timeout is `50 + unpacked_bytes / 256` ms, with the loop exiting when elapsed time exceeds that value.
3. Clear the flags and gate the clock. On timeout or hardware error, reset the block before gating its clock to stop outstanding work. The low error byte is `01` for invalid input, `02` for a hardware error and `03` for timeout. The sampled INT top byte occupies error bits 8–15.
4. For a packed `.cvr`, the [loader](../../os/kernel/src/loader.rs) checks the returned length and executable-body CRC-32 before laying out the executable. It retries with the software decoder if either check fails or hardware returns an error. A second failure returns `LoadError::Damaged`. The CRC covers the body only.

## Vendor Firmware Evidence

Addresses in this table are offsets in the unpacked stock [`ps.bin` disassembly](../../vendor/ergo/e281/re/ps.S). The driver entries are ARM unless noted.

| Stock offset | Observed behavior | Project counterpart |
|---|---|---|
| [`0x4fa5c`](../../vendor/ergo/e281/re/ps.S#L160239), [`0x98c60`](../../vendor/ergo/e281/re/ps.S#L292733) | The driver's literal pool and register-range table both contain `0x20e00000`. | MMIO base in `lzma::unpack`. |
| [`0x4f9e0–0x4fa58`](../../vendor/ergo/e281/re/ps.S#L160204) | Writes `0x2000` to reset aliases at `+0x40`, `0x10000` to the selected clock alias at `+0x80`, and ORs `3` at clock-source offset `+0x88`. Initialization installs and enables IRQ 45. | AHB setup in `lzma::unpack`, which polls. |
| [`0x349d8`](../../vendor/ergo/e281/re/ps.S#L104910), [`0x4f8bc–0x4f9c0`](../../vendor/ergo/e281/re/ps.S#L160114) | Programs source and destination with `str` at `+0x0c/+0x14` and `+0x10/+0x18`. Clears INT with `0x1f00` and starts with `ldr` from `+0x04`, `orr #1` and `str` to `+0x00`. The polling path tests INT bit 24, checks errors with `0x1e000000` and reads the reported unpacked size at `+0x30`. | The Rust driver uses the same start sequence and raw flags, and returns the length parsed from the header on success. |
| [`0x34abc`](../../vendor/ergo/e281/re/ps.S#L104974) | After a device check, tests `src & 31 == 28`. For that case with packed length at most `0x1400`, copies to the aligned buffer at `0x042ffa60` before calling the unpack routine. | The Rust wrapper requires aligned input at entry. |
| [`0x6e976–0x6e99e`](../../vendor/ergo/e281/re/ps.S#L223383) (Thumb), [`0xa13cc–0xa13d0`](../../vendor/ergo/e281/re/ps.S#L301451) and [`0x9bda4`](../../vendor/ergo/e281/re/ps.S#L295886) | The Thumb caller compares the low 24 bits of the first four bytes with `0x5a` before calling the ARM entry. The DSP descriptor points to a `0x560c`-byte stream whose header gives property `0x5a`, dictionary `0x40000` and output length `0x19990`. | `sc-lzma` and the [independent DSP extractor](../../tools/dsp_extract.py) both decode the 22,028-byte stock stream to the same 104,848 bytes, including two identical 52,404-byte patch copies. |

## Build & Tooling

Pack or unpack an individual stream with the [host example](../../os/lzma/examples/lzma.rs).

```sh
cargo run --release -p sc-lzma --example lzma -- pack IN OUT
cargo run --release -p sc-lzma --example lzma -- unpack IN OUT
```

The E281 [`lzma-test` feature](../../vendor/ergo/e281/Cargo.toml) adds **LZMA unpacker** to the service menu. `E281_RAM_SMALL` applies size optimization to the listed crates in the [RAM trial build](../../tools/debug/ram.py).

```sh
E281_FEATURES=lzma-test E281_RAM_SMALL=losos-wallpaper,sc-image,sc-nui,sc-bluetooth tools/e281 ram-build
```

The [test page](../../os/shell/src/testrun.rs) compares five valid cases and one deliberately damaged stream. `WRONG` means a valid case produced different bytes, `BEYOND` means a sentinel byte changed within the checked region beyond the expected output, and `missed` means the hardware returned success with differing bytes for the damaged stream.

## Open Hypotheses / TODO

- Verify on the [physical Ergo E281](../human-check-needed.md) that the accelerator decodes newly packed streams and check the damaged case for errors and changes to the output guard.
