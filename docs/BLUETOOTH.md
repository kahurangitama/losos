# Bluetooth on the SC6531E / E281 (research notes, 2026-12-19)

Status: **nothing implemented.** These are the findings of a first look.

## What the datasheet gives (chapter 7, `~/gigos/doc_sc6531e/kb/chapters/07-bluetooth.md`)
- Bluetooth 2.1 + EDR controller with its own RF transceiver, run by an **independent Cortex-M4** ("BT_TOP") with 8 KB caches, a 1 KB dual-port
  shared memory with the ARM9 (ARM9 side `0x3010_0000`, M4 side `0x5000_0000`), 32 KB + 4 + 4 KB IRAM shared with the ARM9 (the first 22 KB at
  `0x0000_0000` / `0x1000_0000` depending on the boot mapping, controlled by the ARM9 by default), UART0 as the data link M4 <-> ARM9
  (HCI-like), UART1 for the M4's log, 32 interrupt sources including `arm9_to_cm4_irq0/1` and the reverse (`TB_CM42ARM0..2_INT` in the stock firmware).
- Boot: the ARM9 keeps the M4 in reset, **loads the M4's boot code into the shared IRAM** (or an EMC/SFC image with a remap), switches the clock on, hands
  the shared RAM over and releases the reset.
- The M4's own registers (`CM4_AHB_reg`, `CM4_GLB_reg`) are **not in the datasheet** ("refer to the Excel sheet"). The ARM9-side address of the
  control/reset/clock bits is therefore unknown; it has to come from the stock firmware.
- Variants: SC6531M "No BT, No FM". The chip here reports SC6531EFM_AB (the E series, sold with FM). Whether Bluetooth is fused or
  simply not fitted on the E281 is not stated.

## What the stock firmware shows
- A BT *host* stack runs on the ARM9: threads `Q_BT_SCHED`, `Q_BT_SBC` (SBC audio codec), profile names (A2DP, FTP, HFG), `sbc_dsp`,
  "turning on bluetooth", "Local Bluetooth Address is %s", CPU-clock requests `BT_A2DP_FREQ`/`BT_FTP_FREQ`/`BT_HFG_FREQ`/`BT_IDLE_FREQ`.
  The assert handler dumps "BT IRAM / PSRAM / share memory".
- **No Cortex-M firmware image was found** in the flash dump or in the unpacked ps/user/rsrc/boot images (no vector table with Thumb handlers in
  RAM range; flash `0x0c0000..0x380000` is compressed and was covered by the unpacked images). Without an image the controller cannot run, which
  suggests that **this E281 ships without a working Bluetooth controller**, one generic firmware serving several models. Not proven:
  the scan assumed a plain vector table.
- All the host-side strings are in `user.bin` (the MMI), which is generic.

## What A2DP would need (if the controller exists)
1. The M4 firmware blob (from the stock dump, if present) and the ARM9-side bits to load, clock and release it.
2. UART0 link and HCI (controller side: reset, address, inquiry, ACL).
3. A host stack: L2CAP, SDP, AVDTP, AVRCP (optional), A2DP source, pairing (SSP).
4. An SBC encoder on the ARM9 (about 10-15 % of the CPU at 44.1 kHz stereo; our audio path is mono at the DAC).
5. A sink instead of the DAC in the audio driver, and interrupts for the UART (the OS has no IRQ support).
It is a multi-week project even with a working controller.

## Cheapest next steps
1. Check the stock phone for a Bluetooth menu/address (no flash needed).
2. Reverse the stock BT power-on routine (the code that references "turning on bluetooth" and the `Q_BT_SCHED` thread start) for the M4 control
   registers; a read-only probe of those registers on the phone then shows whether a controller is present.

## The M4 firmware IS in the stock flash (correction)

An earlier version of this file said no M4 image exists. That was wrong; the scan only looked for a vector table.

- `user.bin` (ARM9 address `0x08000000 + offset`) contains **Cortex-M4 Thumb-2 code** from about `0x0824f000` to `0x08285000` (~216 KB).
  An ARM926 cannot run it: it uses `orr.w`, `bfi`, `movw`, `cbz`, `wfi`. Found by counting M4-only encodings per 4 KB.
- It contains the string `SPREADTRUM BT` (`0x0827212c`) and the sleep code writes `0xe000ed10` (SCB->SCR) then `wfi` (`0x08251b58..0x08251cea`).
- Peripheral pools in that code: `0x52000000`, `0x5250xxxx` (34 uses of `0x52506000`), `0x52700000`, `0x50500000`, `0x50300xxx`, `0x50600xxx`, `0x8b000000/0x8b001000`,
  i.e. the M4's own address map (the ARM9 sees the BT shared memory at `0x3010_0000`, the M4 at `0x5000_0000`).
- Function-pointer tables at `0x0824e550` and `0x0824ede4..0x0824f100` point at `0x1000xxxx` (M4 image, ~200 KB) and `0x1f00xxxx` (looks like an
  M4 mask ROM that the image patches). Best code-base fit: flash `0x08251cec` = M4 `0x10000000` (56 of 139 pointers land on function prologues; not final).
- `ps.bin 0x3c23a` (earlier lead) is only an ARM9 clock/sleep routine and is unrelated.

Still unknown: the exact image start, the vector table, and the ARM9 routine that copies the image into IRAM/PSRAM and releases the M4 reset
(search `user.bin` for pools containing `0x24e000..0x252000` ARM9 addresses next).

## Image bounds and boot function (observed)

Artifacts: `~/gigos/unpacked/user.bin` (sha256 prefix `cd798d16c6f78551`), `ps.bin` (`4b9af0b58b84bb8b`). Addresses are ARM9 flash-mapped VAs.

- E-BT-01 (observed): `user.bin 0x08376cac` = `*r0 = 0x0824e518; return 0x37d4`; `0x08376cb4` = `*r0 = 0x08251cec; return 0x326c8`.
  So two blobs back to back: **blob A (data/tables) `0x0824e518..0x08251cec`**, **blob B (M4 code) `0x08251cec..0x082843b4`** (206 536 B).
  Blob B starts exactly where the M4 sleep code/pool region sits; the earlier 0x10000000 <-> 0x08251cec guess matches.
- E-BT-02 (observed): `ps.bin` ARM stubs `0x928f8` and `0x92900` (`ldr pc,=...`) jump to those accessors. Only caller: `ps.bin 0x3bd00`
  (ARM9 Thumb), at `0x3bd36` and `0x3bd48`, which prints blob pointer/size via `0x14034`.
- E-BT-03 (observed): `ps.bin 0x3bd00` is **BT-related**, and called from `0x3c25c` in the routine at `0x3c23a`. I earlier called `0x3c23a` a plain
  sleep/clock routine; that is retracted. `0x3bd00` reads two NV items (ids `0x192`, `0x1bb`/`0x10d`) with `0x18e3e`, packs them byte-wise into a
  structure, writes `[0x8b000280+0x20]=1`, `[0x8b001080+0x28] |= 0x8000`, `[0x8b000280+0x28] = [0x042ca508] + 0xfc000000`,
  `[0x8b000280+0x30] = [0x042ca50c]`. Pool strings `BT_A2DP_FREQ`, `BT_IDLE_FREQ`, `BT_FP_TP_FREQ`(?), `BT_HFG_FREQ` at `0x3bf2c..0x3bf60`
  (clock-frequency profiles; **A2DP is a known profile in the stock stack**).
- Inferred, not yet tested: the writes to `0x8b000280+0x20/+0x28/+0x30` hand the M4 its boot address / config. `[0x042ca508]` is an ARM9 RAM
  variable that must be traced to find which address is written.
- Next: trace who sets `0x042ca508`/`0x042ca50c`, and the code at `ps.bin 0x3c1fa` (called right after `0x3bd00`).

## BT PSRAM window (observed, follow-up)

- E-BT-04 (observed): `init_042ca4e8.bin` (initial RAM data) gives `[0x042ca508] = 0x04374000`, `[0x042ca50c] = 0x0003c000`. `ps.bin 0x3bd00` writes
  `[0x8b000280+0x28] = 0x04374000 + 0xfc000000 = 0x00374000` (offset inside the 0x04000000 PSRAM) and `[0x8b000280+0x30] = 0x3c000` (size).
- E-BT-05 (observed): `ps.bin 0x93990..0x939c0` is a memory-region table: `0x04000000 + 0x374000` (OS), then **`0x04374000`, size `0x3c000` (240 KB)**
  followed by `0x043b0000`. So the top 240 KB of the 4 MiB PSRAM is reserved for BT; the 220 KB image (blobs A+B) fits (0x35e9c < 0x3c000).
- E-BT-06 (inferred): the ARM9 copies blobs A and B into `0x04374000`, programs the window offset/size in `0x8b000280+0x28/+0x30`, and the M4 runs from it
  (the M4 `0x10000000` code base then equals the window). Not yet seen: the copy loop and the reset release (`0x8b001080+0x28 bit 15` is a candidate).
- `ps.bin 0x3c1fa` polls a flag byte in the BT state struct (`[0x042ce05c]+8+...`) with a sleep between polls: the ARM9 waits for the M4 to report up.
- Next discriminating experiment (read-only, phone): from our OS read `0x8b000280+0x20/+0x28/+0x30` and `0x8b001080+0x28` before any BT init. Stock-free
  reset state tells whether the M4 block exists; reads of these `0x8b00xxxx` GLB words are the same block the stock reads at boot.

## Stage 1 implemented: read-only probe (not yet run on the phone)

`Platform::bt_probe()` (hal) -> `hw::bt_probe()` reads `0x8b0000a8` (APB clock-enable word), `0x8b0002a0`, `0x8b0002a8`, `0x8b0002b0` and the Hardware page
row "BT control" shows `<bit15 of clock word> <a0> <a8> <b0>`. Nothing is written. Stock writes 1 / `0x00374000` / `0x3c000` into the last three
before starting the M4, so before any BT start they should read as reset values; a bus error or odd values mean the block is absent or gated.
Stages left: (2) ship blobs A+B in the flash image and copy them to PSRAM `0x04374000` (check our OS does not use that range), (3) program the
window, set APB bit 15, release the M4 reset (register not found yet), wait for the ready flag, (4) HCI over the shared-memory/UART link, (5) A2DP.

### Probe result from the phone (user report, our OS running, BT never started)

`BT control = 1 0 0 fffffff` -> APB clock word bit 15 = 1; `0x8b0002a0 = 0`; `0x8b0002a8 = 0`; `0x8b0002b0 = 0x0fffffff`.
- E-BT-07 (observed): the registers read without a fault, and `+0x30` has a non-zero reset value (`0x0fffffff`, a 256 MB limit), so it is a real
  register, not a floating bus. This does NOT yet prove the register belongs to the M4 window (it could be a general ARM9 remap/limit block).
- Bit 15 of the APB clock word is already set when our OS runs (bootloader/our hw init), so stock's `|= 0x8000` may be a no-op there.
- Stock order in `ps.bin 0x3bd00`: `+0x20 = 1`, then `+0x28 = 0x00374000`, then `+0x30 = 0x3c000` (limit narrowed from `0x0fffffff`).
- The blobs are NOT stored plainly in `flash.bin` (64-byte samples of `unpacked/user.bin` are not found), so they must be shipped from the unpacked
  file into our own image (local only, not committed).

## Boot sequence read from `ps.bin 0x3bd00` (static; E-BT-08, observed instructions, semantics inferred)

In order (ARM9 MMIO, 32-bit; `+set`/`+clr` = the `0x1000`/`0x2000` aliases, see `power.rs` `APB_ON/OFF/RESET_SET/RESET_CLEAR`):
1. `[0x8b0010a8] |= 0x8000` (APB clock enable, bit 15; already 1 on our OS per probe).
2. `[0x8b0002a0] = 1`; `[0x8b0002a8] = 0x04374000 - 0x04000000 = 0x00374000`; `[0x8b0002b0] = 0x3c000`.
3. NV items `0x192`, `0x10d/0x1bb` read and packed into a long parameter structure that is printed through `0x14034` (trace); the structure is
   NOT written to a register here (so the BT parameters probably travel through shared memory elsewhere).
4. `[0x8b000280] &= 0xfff7ffe3` (clears bit 19 and bits 4:2).
5. `[0x8b0010a8] = 1` (APB clock enable bit 0).
6. **`[0x8b001068] = 1<<26` then `[0x8b002068] = 1<<26`**: APB reset set then reset clear on bit 26 = the likely M4 reset pulse/release.
7. The BT state byte is cleared; `0x3c1fa` then polls a flag byte with a sleep between polls (waits for the M4).

Not found despite searching literals for the blob addresses/sizes in `ps.bin`/`user.bin`/init images: **the code that copies blobs A/B into
PSRAM `0x04374000`** (the accessor stubs are only used by this function's trace call). Blob A holds ARM9 callback pointers (e.g. `0x082f1063`)
so it is not purely M4 data. Without the copy step, releasing the reset would start the M4 on empty memory: do not add a start action yet.

## Stock "Bluetooth ON" traced end to end (E-BT-09..13, observed instructions; register meanings inferred)

- `user.bin 0x082e248c` (BT start, state byte set to 1 afterwards) calls the stub `0x08308b58` -> `ps.bin 0x3c23a`. `0x082e24aa` (stop) calls the stub
  `0x08308b60` -> `ps.bin 0x3c27e`. `Q_BT_SCHED` (`0x082e2948`) is only the host stack's message/timer scheduler; `mmi_bt_opendevice` is a
  semaphore name. The user.bin host stack has no register access to the controller; everything hardware is in `ps.bin 0x3c23a..0x3c2e0`.
- `ps.bin 0x3c23a`: (1) `0x31b72(1)` power domain on (see below); (2) `[0x8b0010a8] = 1<<29` if APB bit 29 was off; (3) `0x3bd00`; (4) wait flag
  (`0x3c1fa`); (5) APB bit 29 off again if stock turned it on.
- `0x31b72(1)`: `[0x8b001068] |= 1<<26` (M4 reset asserted), `[0x8b000274] &= ~(1<<25)`, `[0x8b00022c] &= ~(1<<18)`, `&= ~(1<<16)`, then poll
  `([0x8b000278] >> 10) & 0x1f == 0` with a timeout. With 0 it does the opposite (sets the bits, waits for status 7).
- **`0x3bd00` is the loader (corrects E-BT-02):** it calls `0x14034` (memcpy-like; r0 dst, r1 src, r2 size) twice with the blob accessors:
  blob A -> **`0x40002800`** (0x37d4 bytes; shared IRAM; it is the M4 vector table: word1 = reset `0x1000b109`, IRQ entries `0x1f0000xx`), blob B ->
  **`0x04374000`** (0x326c8 bytes; `[0x042ca508]`), then a 272-byte parameter block built from NV items is copied over the first 272 bytes of
  the window (blob B has zeros there). Alternative source if NV item 5 is present (`0x6e8d8(5)`): copies from that to `0x4000a000`.
- Then: window registers (see above), `[0x8b000280] &= 0xfff7ffe3`, `[0x8b0010a8]=1`, reset set + reset clear (bit 26). The M4 later raises
  `TB_CM42ARM*_INT`; `0x3c1fa` waits for the handler to set a flag byte.
- The M4 runs from the ROM `0x1f000000` (not in any image we have) plus these two blobs as patches/code: the stack itself lives in the M4's mask ROM.

## Stage 2 implemented (not run on the phone): Hardware page > "BT start"

`os/platform/sc6531/src/bt.rs`, `tools/bt_extract.py` (cuts the blobs from `~/gigos/unpacked/user.bin` into `build/bt/`, git-ignored; empty blobs ->
"no image"). The left softkey on the Hardware page runs the stock sequence once and shows `stage:domain-status shm0 shm1` in the "BT control" row
(stage `10` = reset released, `e0` no image, `e1` power domain did not settle, `e2` copy verify failed).
Known gaps: the 272-byte NV parameter block is zero (BT address etc. unknown); the flash-write shadow copy at `0x04300000` (cpu.rs `set_ram_exec`)
overlaps the window `0x04374000`, so do not save settings while the M4 runs; stage ordering of unexplained calls (`0x31b72`, `0x2a68e`) not reproduced.

### Phone result: the single-shot start hung. Now split into 6 steps ("BT step" softkey, one stage per press; row `stage: value shm0 shm1`)
Stages: 1 clock bit 29 + power domain, 2 blob A -> IRAM `0x40002800`, 3 blob B -> PSRAM `0x04374000`, 4 window registers, 5 control bits + APB bit 0,
6 release the M4 reset (300 ms wait, then shared memory words). The stage that hangs is the one after the last number shown.

### Phone result: stages 1 and 2 pass (`1: 0`, `2: 47d8` = first word of blob A read back), stage 3 hung
Cause (observed in code): `vendor/ergo/e281/src/main.rs` turns RAM execution on at boot, so the firmware runs from a copy at `0x04300000..` (~0xD3000 long with the
blobs; even without them it reaches `0x0439ce2c`). The window `0x04374000` lies inside it: copying blob B overwrote the running code.
Fix in `bt.rs` stage 3: `cpu::set_ram_exec(false, ...)` first (execute in place from flash). Consequence: no settings saves until reboot while testing.

### Phone result: the M4 boots (E-BT-14, observed on hardware, our OS, stock sequence reproduced by `bt.rs`)
Stages 1-9 pass (power domain settles to 0, blob A read back `47d8`, window words and both blob halves read back, window regs, control bits).
Stage 10 (reset set+clear on APB bit 26, 300 ms) row `a: fe 0001 00fe`: of the 256 shared-memory words (`0x30100000`), **254 changed from their
pre-release snapshot, 254 are non-zero, and 1 word was still changing 500 ms later**. Before the release the shared memory was essentially empty, so
something in the BT block ran and wrote it: this is strong evidence that the controller exists and executes the loaded image (a live counter/timer word
is the likely moving one). The phone stayed responsive. Not yet known: what the words contain (protocol), whether the 272-byte parameter block is needed,
the ready flag/interrupt (`TB_CM42ARM*_INT`), UART/HCI link. Next: read the content with the viewer (stage 11+ presses).

### Phone result, second run (E-BT-15, observed): `a: fe 0001 00fe`, `c: 400 0004 0001`
Stage 11 (new): 1024 of 1024 IRAM words above blob A (`0x40006000..`) changed across the release (one-time fill/scramble, not a stack); **4 words of
the 272-byte parameter block in the PSRAM window changed** (ordinary PSRAM, so something wrote them); after zeroing the shared memory exactly **1 word came back**
within 300 ms (live writer), the other 253 stayed zero. The random-looking shared-memory words from the first viewer (`b4bab8ac 8dce0281`, `10d01eb4 116b3796`)
are therefore a one-time fill, not protocol. The viewer now lists the 4 changed parameter words first (`d.<idx> new old`), then the live shared-memory word.

## Status: paused by the user (2026-12-19)
Done: blobs located, stock "Bluetooth ON" traced, `bt.rs` start test (Hardware > "BT step" stages 1-12, OK = `/BTDUMP.BIN` dump) runs on the phone; M4 shows activity
(param block words changed, live shared-memory word, descriptor-like `0x5000_0xxx` pointers).
To resume: run stages 1-12 then OK, read `BTDUMP.BIN`; reverse the ps.bin shared-memory/IRQ driver (TB_CM42ARM*_INT) for the HCI link; then HCI Reset.
Open: parameter block (NV items 0x192/0x1bb) content, RAM-exec/window overlap fix, none of this is committed.
