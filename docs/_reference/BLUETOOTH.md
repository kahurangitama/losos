# Bluetooth on the SC6531E / E281 (research notes, 2026-12-19)

**State 2026-12-22: music plays in Bluetooth headphones (A2DP source, SBC), heard clean by the user; pairing and file transfer work both ways. FM radio over Bluetooth is written, untested.** The notes below are older and describe the way there.

Current work on feature/bluetooth targets the E281 as an A2DP **source**.
Pairing and file transfer (Object Push, both ways) work, see E-BT-33 to
E-BT-35. Music playback over Bluetooth is not yet available. Earlier entries describe the state at the time.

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

## Historical pause (2026-12-19)
Done: blobs located, stock "Bluetooth ON" traced, `bt.rs` start test (Hardware > "BT step" stages 1-12, OK = `/BTDUMP.BIN` dump) runs on the phone; M4 shows activity
(param block words changed, live shared-memory word, descriptor-like `0x5000_0xxx` pointers).
To resume: run stages 1-12 then OK, read `BTDUMP.BIN`; reverse the ps.bin shared-memory/IRQ driver (TB_CM42ARM*_INT) for the HCI link; then HCI Reset.
Open: parameter block (NV items 0x192/0x1bb) content, RAM-exec/window overlap fix, none of this is committed.

## 2026-12-21 · Controller and A2DP source

E-BT-16 (observed, Thumb file offsets). PS SHA-256
`4b9af0b58b84bb8b0321b67a6a39c0c212ca8d48536991a815a8de099d41d3dd`.
ARM9 at 0x19dc..0x19f0 reads a halfword at 0x301003f0 and compares
with 0x5a5a (pool 0x1d10). On mismatch it sets bit 16 at 0x8b000160.
Meaning unknown. M4 blob B SHA-256
`0466fd373a4bc3ccc2bc95462f6d9edf2b2fc8aad52044e25f14d8e418eb5d3e`.
Thumb-2 offsets 0xb3e4..0xb400 use a base of 0x301003d4 and store
0x1400 at +12, 0x13ff at +4, 0x043a6000 at +8 and 0x10037000 at +24.
These are candidates for a ring descriptor. No HCI role is established.
Stage 11 now compares shared words with stage 10 without zeroing them.

### Reproduction

Keep the locally extracted E281 blobs in build/bt. Run
`tools/e281 ram-build` for an offline build or
`tools/e281 ram-cycle shot` for a signed RAM test.
See [RAM boot](RAM_BOOT.md) for key setup. Every build has Bluetooth
since 2026-12-23. The linker puts code and constants below 0x04374000
and the rest from 0x043b0000; the 240 KiB between belong to the
controller, and its image (blob B) is linked right there
(`vendor/ergo/e281/layout.x`). Before each start a flash build puts blob B
back from the flash. This is needed: the controller writes to the first ten
4 KiB pages of blob B (observed on the phone, 2026-12-23, same ten in three
off/on cycles), and without restoring them it does not start again. A RAM
build has no second copy, so it keeps the four of these pages that are not
all zeros (0, 1, 8, 9; 16 KiB) and checks the sums of the others (0xe2).
Without `build/bt` the firmware builds too, and Bluetooth ends with 0xe0.

On Settings → About phone → Hardware use the left softkey once per
stage. Stop on error. After stage 11 use `tools/e281 run btsnap`.
The local file contains two consecutive 1024-byte samples (little-endian,
ARM9 base 0x30100000). Debug opcode 10 reads saved words only. Do not
press OK on Hardware unless intentionally saving a dump to SD.

### E-BT-35 · Object Push in both directions

Verified against macOS on 2026-12-21 and 2026-12-22 in RAM trials.
Server `os/bluetooth/src/opp.rs`, client `opp_client.rs`, board glue
`os/platform/sc6531/src/bt/pairing.rs`.

- Files stream between the card and a 64 KB ring in 32 KB parts, so RAM
  does not limit the size. FAT32 limits a file to 4 GiB minus 1 byte. The
  largest file actually transferred is 1.5 MB.
- Phone to Mac: 170,884 B in 30.2 s including connecting, identical by `cmp`.
- Mac to phone: 170,884 B in 35.2 s and 1,499,444 B in 318.8 s, 4.6 KB/s.
  The card copy of the larger file was not compared byte for byte.
- The rate is far below the link limit. Gaps of 37 and 67 ms between
  frames are unexplained. No other peer has been measured.
- macOS grants 0 RFCOMM credits and drops replies in credit mode. The PN
  reply therefore declines credit flow. UIH from the responder uses CR=0
  and the MSC reply echoes the full body.
- Test: `tools/bt/opp_send.swift` on the Mac, then `tools/e281 run btpair`
  for the trace.

### E-BT-36 · Bluetooth in the common layout

Observed on the phone, 2026-12-23, RAM build 20261223-215852-7620ebf4; no
flash write. The flash build only booted to the menu in the emulator, its
Bluetooth start (clean copy from the flash) has not run on a phone.

- Off and on again three times: starts each time (but see the power domain
  below). The build before it
  (20261223-215449-dd808b1a) did not start a second time, because the
  controller had written to pages 0 to 9 of blob B.
- Mac to phone: 40,000 B twice, 1.5 s after the answer (about 23 KB/s), one
  of them over the calculator, which went on with its number. Phone to Mac:
  21,791 B. All identical by SHA-1.
- No answer: the phone declined 31 s after the request (OBEX 0xc3), the Mac
  test sender was still waiting. `End` declines and leaves the app open.
- Power domain, found after that: now and then it does not come up (`e1`,
  status field `0x12` for 100 ms, though it was 7, off, before). Cause
  unknown. A failed start also left the shared IRAM to the controller, so
  every later start ended with `e2` until a reboot. Now each failed start
  goes through the whole shutdown, and stage 1 switches the domain off and
  on once more. Build 20261223-221805-318e948d: 30 of 30 starts, the second
  try was needed once (start 18) and worked. Before: 1 failure in 10.
- The earbuds connect by themselves after the bond file was put back.
- With a bond the phone cannot be made visible and a computer that is not
  the bonded one does not get through (connection timeout after 15 s).

### E-BT-37 · The test page and the traces are gone

2026-12-23. The service menu's Bluetooth page ("BT step", link test,
`/BTDUMP.BIN`) and the driver's snapshots and event traces are removed, and
with them the console steps `bthci`, `btinfo`, `btscan`, `btstats`, `btrf`,
`btlink`, `btsnap` and `btpair` named in the older entries. They are in Git
up to commit `2dc97da`.

- What is left for a failure: the result of the last start or search. In a RAM
  trial `tools/e281 run btlast` prints it, and the "BT control" row of
  Service menu > Hardware shows `error <code>`. Codes: see `start` in
  `os/platform/sc6531/src/bt.rs`.
- Release image, measured: 8,988 B less code and constants, 4,184 B less RAM.
- On the phone after the removal: power on and off (E-BT-38). Not repeated:
  search, headphones, file transfer, the "BT control" row.

### E-BT-38 · Switched off asleep, the controller did not start again

2026-12-23, RAM builds on the phone; no flash write.

- Observed: after an "on" of 9 s every later start failed with `0xec` (no
  answer to the startup command) until a reboot; after an "on" of 3.8 s the
  next start worked. The length of the "off" (1.3 or 4 s) made no difference.
  Runs 20261223-230122-37a65a1c, 20261223-230525-4010ea4a.
- Observed, build 20261223-231255-f4aacc84, registers read before and after:

  | Register | After boot | Switched off asleep, and after the failed start |
  |---|---|---|
  | `0x8b0002e4` | `0x7b0003` | `0x3b0003` (bit 22 cleared) |
  | `0x8b000324` | `0x1df` | `0x1d3` (bits 2, 3 cleared) |

- The controller's own sleep routine (blob A) clears these bits and sets them
  again when it wakes up. Switched off in between, they stay cleared.
- Fix: stage 1 of the start sets them before the power-up. Build
  20261223-231556-8c151f4d: 19 of 19 starts. The first after boot, 4 with a short "on", 4 with 9 s,
  then 10 cycles of 5 s on and 2.5 s off (run 20261223-231858-00eeef55), the
  rhythm that failed before.
- Tried and dropped: the stock shutdown order with its goodbye command. Every
  start after the first failed (run 20261223-230907-8d29b748).
- The waits after the reset release are then 0.6 s instead of 1.1 s (stages
  10 and 11, 300 ms each). Build 20261223-232429-6a6282b4: 20 of 20 starts, 5
  of them after 9 s on, ten in the rhythm above (last run
  20261223-233451-1d429efb). USB was lost between the two halves; the phone
  answered again without a restart after the cable was plugged in anew.
- Commit `2dc97da` does not set the bits either, so the fault is probably
  older than E-BT-37. Not tested: that commit was not run in this rhythm.

### E-BT-39 · FM radio in the headset: gaps came from the screen

2026-12-24, RAM builds `20261224-010049-a7cdad55` (before) and `20261224-011905-5fef4029` (after), OPPO headset.

- Observed before: a gap of about 1/4 s every second (user). The main loop
  stopped for 210-230 ms about 1.3 times a second, with 150 ms of sound kept
  ahead. The Radio app drew its whole page at every change of the signal level.
- Change: the app draws only the signal and the volume again. Longest stop
  35 ms; the user hears no gaps.
- Observed after, runs of 100 and 109 s: no recording buffer ran full, the
  queue refused no sample. It ran dry once, 15-20 s into the first run: about
  0.14 s of sound had not come from the receiver. Cause unknown.
- Crackle: weak reception. By the window with a wired headset as the antenna the
  sound is clean, without it there is a little crackle (user, same build).
- Headset switched off and on again while the radio plays: the loudspeaker stays
  silent, the app answers its keys, the sound comes back (user).
- A periodic beep the user heard before the change is gone with the new build;
  what caused it was not found.

### Protocol core

`cargo test --offline -p sc-bluetooth` exercises a no_std initiator
against synthetic responses. It expects complete AVDTP signaling SDUs,
single-packet replies, an audio sink and a separately established media
channel. It selects SBC stereo, 44.1 or 48 kHz, 16 blocks, 8 subbands,
loudness. Input to media() is already encoded. Output is one RTP
payload type 96 packet per call with complete frames only. The HCI
module handles command completion and outgoing ACL fragmentation.
No board transport is assumed. The caller must provide connection
management, timeouts, controller credits and fresh RTP identifiers.

References: [A2DP 1.4.1](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/a2dp_v1-4-1_1752513648/A2DP_v1.4.1/out/en/index-en.html)
and [AVDTP 1.3](https://www.bluetooth.com/specifications/specs/a-v-distribution-transport-protocol-1-3/).

### E-BT-17 · Live controller on RAM trials

- Observed on E281, 20261221-020500-8ff91790 (SHA-256
  `7de051e562d37ce49aa3ff73c521dac0456270b1d68c3ad8a852da9d77ece530`).
  The ELF .bt_code ends at 0x04370010 exclusive. First upper section
  starts at 0x043b0000. Build 20261221-020329-d54cca4e previously timed
  out awaiting ACK. With the final signature ACK timeout raised to 45 s,
  the 1015096-byte image transferred and verified in 30 s.
  USB sample 20261221-020706-4ea97f28/003-bt.bin SHA-256
  `8c03e8070852fef266620312644aab516a85a1e8caae904a86f1003f72008bf3`.
  All four candidate descriptor values from E-BT-16 match. Only +0x3e4
  changed (0x97d to 0x62f3). This exceeds 0x1400, so a simple byte index
  into that region is unlikely.
- Reproduced on 20261221-020838-078dc8c3 (SHA-256
  `c9b22e3e9334f09cc3b46a35e985ac37d89d58b1e9fccd783e72b145321a53ed`).
  USB sample 20261221-020958-5cd1a5db/005-link.bin SHA-256
  `2b9199a4a478ee0a23213c5043c1061390214ece24dcb22305257f6371217285`.
  `tools/e281 run btlink` saves three 32-byte register samples before
  release and at stages 10 and 11. ARM9 UART2 (0x85000000, 32-bit
  offsets 08/0c/10/18/1c/20/24/2c) read zero throughout. No FIFO reads.
  The trailing 5120 bytes from 0x043a6000 were exactly the final 1736
  bytes of blob B and zeros. No evidence for HCI traffic at that address.

### E-BT-18 · Shared HCI transport

Local init_042ca4e8.bin SHA-256
`28f35aae50073e3817a99c55deb6ee493a28c1f11fd335f9a8b1d6163c91c744`,
offset 0x1f40 (ARM9 VA 0x042cc428). The table lists 0x30100400 TX,
0x301005f4 RX, 0x301003fc TX length, 0x301003f8 RX length, interrupt
IDs 30 and 29 with Thumb callbacks 0x2a6fd and 0x2a71f, capacity 500.
The payload area extends beyond the documented first KiB.
PS Thumb file offsets 0x2a68e..0x2a6fa initialize the buffers.
0x2a570..0x2a5f4 publishes TX length, copies data and sets bit 13
at ARM9 MMIO 0x8b000160. RX handler 0x2a71e sets bit 14, and
0x2a42c..0x2a540 copies received bytes, compares the hex string
040e0401030c00 (successful HCI Reset), then sets bit 12.
These observations supersede the UART-only hypothesis.

### E-BT-19 · HCI verified on E281

After the first eleven stages of the BT trial, press the left softkey
once more on Hardware. Stage 12 sends only HCI Reset, then Read Buffer
Size if Reset succeeds. Wait three seconds and run `tools/e281 run bthci`.
A successful row shows `10: 1 0001 0007`. Debug opcode 10 reads an
in-memory trace. The USB host cannot supply arbitrary HCI commands.
No inquiry, pairing or calibration writes are included in this test.

- 20261221-021208-d91a3765 firmware SHA-256
  `16d504b6ff8175f65c894f6159f762e0daad99f2ef2882485c240ffd58ea4c6b`.
  Reset responded with 7 bytes. The RX length remained nonzero after
  notification and the second command was skipped. Results in
  20261221-021330-13b871f9/results.json.
- 20261221-021353-d66980da firmware SHA-256
  `74a85337cfa4f386d34f3357daa861119d74ab7213369be1d6e277f005d1d1aa`.
  Added TX acknowledgement and cleared the polling length before RX
  release. Both events were observed in 20261221-021459-739a1953/results.json.
  Reset returned `04 0e 04 01 03 0c 00`. Read Buffer Size returned
  `04 0e 0b 01 05 10 00 fd 03 b4 05 00 09 00`. The ACL payload limit
  is 1021 bytes with five credits. Keep each H4 ACL packet within
  500 bytes (495 bytes of ACL data) until multi-transfer support is tested.
  The host tests use these values and exercise credit exhaustion and recovery.
  The current synchronous probe assumes one outstanding command and no
  interleaved events. It is not a streaming driver.

Pending: implement asynchronous HCI RX/TX and disconnect handling, establish
the stock controller parameter requirements before radio use, add pairing,
SDP discovery, L2CAP channel setup and an SBC encoder connected to the audio
path. AVDTP and RTP have only been exercised with test vectors.

### E-BT-20 · E281 local capabilities and NV layout

Target receiver is OPPO Enco Buds3 Pro. [OPPO specifications](https://www.oppo.com/en/accessories/enco-buds3-pro/specs/)
list SBC and AAC. Use SBC first. Neither pairing nor a media session has been tested.

Stage 12 also reads local version, supported features
and address status. Run `tools/e281 run btinfo`. The USB trace includes only
an address classification. The test neither sends an inquiry nor connects to peers.
The SD dump action is disabled in RAM trials.

- Zero-filled parameters, 20261221-021937-9ffa1027, firmware SHA-256
  `ba56ad88407cc04f433d240fd234033c63b41c84d377457fd777bd3dec9acedc`.
  Capture 20261221-022043-264b38a0/results.json returned zero address
  and feature bytes 0000000000000040.
- Correction to earlier notes. In PS Thumb at 0x3bd7a..0x3bd98 the actual
  NV IDs are 0xff + 0x92 = 0x191 (8 bytes) and 0xff + 0xbb = 0x1ba
  (0xff + 0x0d = 268 bytes). The stock flash SHA-256 is
  `e6950e4838447f0956fc3747367ccc6e8540f892d1628c7f8cf1cc67831a96e0`.
  Five matching identity headers contain two distinct payloads. After
  16 s of stock emulation (sc6531efm, STOP_US=16000000), only the
  six-byte candidate at offset 0x3b6120 occurred in PSRAM (0x04344838).
  The same record also occurs at header offsets 0x3f8c68 and 0x3fed98.
  Check these three on the handset and compare both 268-byte records
  at headers 0x3aea70 and 0x3b6240. Abort with E5 on mismatch. These
  are fixed offsets specific to this flash layout.
- `~/gigos/venv_emu/bin/python -B tools/bt_params.py` replays the stock
  Thumb copy loops with synthetic bytes. Output bytes 76..81 are the
  first six identity bytes. No personal data is printed or embedded.
  The lab path assumes no compatibility-bit mask, uses the NV value
  instead of an unverified OTP override at PS 0x3c14c, and uses board
  flag zero at 0x3c168. Confirm these branches before over-air tests.
- Handset parameters, 20261221-022345-1adc2f85, firmware SHA-256
  `337abb82bce48b3d918813038c29f2793c06a5e13e9b41f7246f9f2ff3ea6ecd`.
  Capture 20261221-022500-d87bd0f9/results.json returned HCI/LMP version
  6, feature bytes ffff8dfedb3d7bc3, BR/EDR, SSP, extended inquiry
  and a nonzero, nonbroadcast address. These are controller capabilities
  only. The phone's flash and calibration records were not written.

### E-BT-21 · Stock trim and bounded inquiry

- Local PS Thumb 0x3c14c..0x3c166 calls 0xaf6c for chip value 0x000a0002.
  That routine uses selector 14 at 0xaf74. Replayed PS 0x30638 and
  ARM dispatch at 0x04002ac0 (init_04000000.bin SHA-256
  `6689e400ea257195b6c312757d783cb21e9e28e7fed826972b1723fa3edb819f`)
  with Unicorn. Selector 11 returned block 5 (known ADC path), selector
  14 returned block 3. The shifts at 0xaf9e and 0x3c162 select bits
  14..17. RAM trial uses the existing read-only eFuse routine and writes
  the nibble to RAM parameter offset 248. No OTP programming.
  For this E281 the stock boot model reads zero from 0x042d2670 and
  0x042ca56c. Keep the compatibility bit intact and board flag zero.
  Those two flags are stock emulation observations only.
- E281 20261221-022825-36054d08 SHA-256
  `0946032de24a9c014e78611708a46dab5d438e33b2b2a85d4d1520111e36a403`,
  capture 20261221-022957-bf901481. HCI checks still pass, SSP and
  extended inquiry available.
- In this BT trial only, after checking step 12 on Hardware, one more
  left softkey press runs an active 6.4 s BR/EDR inquiry. Leave the
  phone idle for 10 s. `tools/e281 run btscan` reads the previous
  result without starting a new inquiry. Status 0x11 means complete
  with no exact Complete Local Name match, 0x12 one match, 0x13
  ambiguous. 0xe6..0xe9 indicate preflight or configuration failure,
  0xea controller error, 0xeb timeout. No addresses are exported.
  A name is not proof of identity. No automatic pairing.
  See [Bluetooth HCI](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core-54/out/en/host-controller-interface/host-controller-interface-functional-specification.html).

### E-BT-22 · Inquiry hears nothing with discoverable peers

- E281 RAM trial 20261221-024847-a0668521, firmware SHA-256
  `ea00333cd0138b775b0e3bb15f0a32dcceb9059d69a30e93f63345599a4cfcb8`.
  HCI checks pass as in E-BT-21. Captures 20261221-025029-797643b8
  (step 13 basic, step 14 extended) and 20261221-025251-7ad1cdfa
  (extended, with the target earbuds in pairing mode and a smartphone
  on its Bluetooth settings screen next to the handset).
- Every run: 10242 ms, 2 frames (Command Status, Inquiry Complete
  status 0), 0 result events, 0 ignored, 0 stray. The controller runs
  the full 8 x 1.28 s inquiry but receives no responses.
- Conclusion (inferred): the host/mailbox path works; the radio does not
  transmit or receive. Suspects: the 268-byte NV record 0x1ba (RF/
  calibration), unverified PS branches at 0x3c14c/0x3c168, and stock
  steps after reset release that `bt.rs` does not reproduce (vendor HCI
  commands, RF/analog enables). No connection or A2DP test is possible
  until inquiry sees at least one peer. Two more control runs
  (20261221-025352-6c9a7994, peers still discoverable) gave the same result.

### E-BT-23 · Optional stock IRAM patch path

- Static trace of `ps.bin` (SHA-256
  `4b9af0b58b84bb8b0321b67a6a39c0c212ca8d48536991a815a8de099d41d3dd`):
  at file offset `0x3bd10`, the loader queries resource item 5 via
  `0x6e8d8(5)` and `0x6e8f8(5)`. If the returned pointer is neither null nor
  `-1`, it copies the returned length to ARM9 IRAM VA `0x4000a000`.
- The item accessors `0x6e8d8(5)` / `0x6e8f8(5)` call the PS collection
  validator at `0x6e864`, which checks `DRPS` / `COLB` metadata. Its root
  lookup passes through init code at `0x040036d5` and an opaque ROM trampoline
  at `0x51c5`. `tools/tres_parse.py` parses the separate `rsrc.bin` TRES UI
  groups and cannot establish item-5 presence or size in this runtime path.
  The static slot result and handset probe are recorded in E-BT-25/26.
- The stock startup caller at `0x3c23a` invokes `0x2a68e` at `0x3c264` after
  setup calls; its role and RF relevance are refined in E-BT-27.
- `0x32452(0)` toggles bit 20 in RAM state at `0x042cc600`, not an MMIO
  register, and remains a weaker RF lead.

### E-BT-24 · Parameter tail depends on stock RAM flags

- Re-running `tools/bt_params.py` against the pinned PS image reports
  `variant byte offsets [252]`. This is a synthetic replay of the copy loop,
  not a handset observation.
- PS at file offset `0x3bda4` calls a thunk to user code at VA `0x0833f65f`
  (user.bin SHA-256
  `cd798d16c6f78551df1214a0c6d44741833de3d9afb58e5515a42003313dea10`).
  Its getter reads byte `0x042d2670`. If nonzero, PS at `0x3bdac` clears bit
  3 of NV byte 66 before packing. `params.rs` currently preserves that bit;
  this matches stock only when the flag is zero.
- PS at `0x3c168` calls its helper at file offset `0x88a`, which reads the
  word at `0x042ca56c`. The stock packer sets output byte 252 to 1 only when
  that word equals `0x00000d09`; `params.rs` currently leaves it zero.
  The stock emulator observed zero at both RAM locations, but neither value
  has been confirmed on the handset.
- These are stock-initialized RAM values, not NV bytes. The custom RAM trial
  does not establish that the corresponding stock globals are initialized,
  so reading them there could yield stale data. Do not change the parameter
  packer until both branch inputs are observed on a valid stock-initialized
  path.

### E-BT-25 · Resource probe environment on the handset

- RAM trial `20261221-040224-8cd13c9f`, firmware SHA-256
  `4eb33b8a5eeb22ca54d7174f4772fea49a304a3f5bcbbe0cebde30b41a52ff56`.
  Flash was not written. Inquiry completed in 10,242 ms with two HCI frames
  and zero inquiry-result events.
- A metadata-only probe compared four instruction/data signatures before
  attempting the accessor: bit 0 = PS function at `0x6e864`, bit 1 =
  init code at `0x040036d4`, bit 2 = init trampoline at `0x04004bbc`,
  bit 3 = its `0x51c5` target literal. Result mask `0x1` confirms the PS
  image is present at its expected address, but the init helpers are not
  resident. The accessor was not called; no pointer or resource bytes were
  exported.

### E-BT-26 · Item 5 is absent in the pinned stock PS image

- Static trace in PS SHA-256
  `4b9af0b58b84bb8b0321b67a6a39c0c212ca8d48536991a815a8de099d41d3dd`:
  helper at file offset `0x51c4` returns `0x434`. `0x6e7ac` dispatches
  resource ID 5 to the root slot at `0x434 + 8 + 4*5 = 0x450`; that word is
  `0xffffffff`. The neighboring ID-1 slot at `0x440` points to `0x000b0dc0`,
  matching the DRPS container start.
- `0x6e7ac` converts the invalid slot to `-1`; `0x6e864` rejects null/`-1`,
  so `0x6e8d8(5)` returns null and stock skips the optional copy at `0x3bd10`.
  For this exact PS image, item 5 is not a missing patch explanation. No
  resource content was exported.
- Remaining leads: verify the parameter-tail flags on stock-initialized
  hardware and locate any vendor HCI/RF enable sequence before changing
  controller startup.

### E-BT-27 · Post-ready setup starts a shared-data service task

- Static trace in the same pinned PS image (SHA-256 as E-BT-26): startup
  caller `0x3c23a` calls `0x31b72(1)`, `0x32452(0)`, the optional
  copy wrapper `0x3bd00`, the ready wait `0x3c1fa`, then `0x2a68e` at
  `0x3c264`. In `0x2a68e`, several buffers are zeroed through `0x14cb4`
  (which delegates to fill routine `0x8ee48`), a state byte is set, and a
  task is created with entry `0x2a3f3` and literal name `SHMDATAREADTIMER`.
  It then invokes `0x10a8` twice on service-object handles. `0x10a8` forwards
  to `0xbad2`, which looks up a handle in a 58-entry object table and updates
  its associated state/notification data.
- The task entry waits on a service handle and processes shared-buffer data;
  the inspected setup/task instructions do not issue an HCI command or
  directly access an RF/MMIO register. This supports classifying
  `0x2a68e` as host-side shared-data/service initialization, not an observed
  RF-enable sequence. Indirect effects or dependencies elsewhere remain
  unknown, so omitting it is not proven harmless to the full stock stack.
- No RAM copy or handset experiment was made. Next: inspect the two
  parameter-branch inputs on a valid stock-initialized path and search for
  separate vendor HCI/RF startup commands; do not copy vendor code into the
  reserved region.

### E-BT-28 · Stock user-facing pairing and file-transfer workflow

- In `rsrc.bin` (SHA-256
  `a674714d97e42942a70d05c39206d9f1dbb962284effb319b69127af42d5c31b`),
  help text at file offsets `0xc80b0`, `0xc80ec`, and `0xc8144` says to open
  Bluetooth, set visibility to show for discovery, and use Paired device to
  list paired devices or add a new one. Other labels include Found the device,
  Pairing failed, Send via bluetooth, Bluetooth file storage, and Receive
  data. `user.bin` also contains `application/sdp` and `OBEX Object Push`.
  This is concrete evidence that the stock MMI exposes peer discovery,
  pairing, and file-transfer workflows suitable for a computer; it does not
  prove a successful over-air session on this handset.
- In `user.bin` (SHA-256
  `cd798d16c6f78551df1214a0c6d44741833de3d9afb58e5515a42003313dea10`,
  ARM9 base `0x08000000`), the event parser at `0x81d7504`, called by
  `0x81d7d78`, references `+PASSKEYREQ:` (`0x81d716c`),
  `+PAIRCOMPLETE:0/1` (`0x81d75bc`/`0x81d75cc`), and
  `+CONNECTED`/`+DISCONNECTED` (`0x81d75dc`/`0x81d75e8`). This confirms
  host-side handling for passkey, pairing-result, and link-state
  notifications. The meaning of the `PAIRCOMPLETE` status values and the
  underlying HCI opcode sequence remain to be traced.
- The stock enable path and controller load/reset sequence are already
  recorded in E-BT-09..13. The remaining useful trace is the MMI
  “add new device” action through inquiry, connection, authentication, SDP,
  and OBEX; no A2DP dependency is needed for this baseline.

### E-BT-29 · Laptop-side discovery

- In the signed BT RAM trial, open Hardware → Bluetooth and complete the
  twelve startup steps. OK enables Classic inquiry scan for up to 60 s
  with the complete name `LosOS BT` in the extended inquiry response.
  Search from the laptop while that row is visible. Stop, Back, and the
  timeout end the window. This is a radio test with page scan disabled.
  [Bluetooth Core HCI specification](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core-54/out/en/host-controller-interface/host-controller-interface-functional-specification.html)
- E281 trial `20261221-191229-9a3d6864` (1,016,304 bytes, SHA-256
  `a6b3ddb80d91a589f0127d657947740892f18d0a4eecabcef764258acdef05a7`).
  Capture `20261221-191359-daff950b/035.png` shows successful HCI
  configuration for visibility. An E281 inquiry afterward completed in
  10,242 ms with two frames and zero responses
  (`20261221-191452-1a0d40fc/results.json`). The Mac's scripted Classic
  inquiry timed out without a start callback, so it did not validate
  reception.

### E-BT-30 · Stock HCI startup handshake

- In the pinned PS image, Thumb `0x3c224..0x3c22c` stores the value of
  the system millisecond counter at shared ARM9 VA `0x3010032c` after
  readiness. The call chain `0x178fe → 0x84b6 → 0x325f8 → 0xf4ae`
  reads `0x8100300c`. The trial writes this timestamp before HCI setup.
- In the pinned user image, ARM9 Thumb VA `0x083768f0..0x08376976`
  copies 13 bytes from `0x08376ba4` via PS Thumb `0x3c2e2` to shared
  ARM9 VA `0x30100335`. It then sends H4 `01 a1 fc 03 00 00 01`,
  waits for the flag set by receipt of `04 0e 06 01 a1 fc 00 00 01`
  (PS `0x2a4c4..0x2a4dc`, expected bytes encoded at `0x2a7a4`),
  and sends HCI Reset. The stock shutdown path sends the same vendor
  opcode with the last byte zero. The exact internal effect is unknown.
- The RAM trial now reproduces the startup block and handshake before
  Reset. Stage 12 reports `ec` and holds the M4 in reset if the expected
  reply is missing or differs. The USB console exposes no new command
  input.
- E281 trial `20261221-191708-4eb0bc32` (1,016,308 bytes, SHA-256
  `c50061c374900923b1d9f89c84eb82adca9c7bbcd8a7431ae25207d8373c78fb`)
  passed the handshake, Reset, buffer-size, version, features, and address
  checks. Basic and extended inquiry each completed in 10,243 ms with
  zero responses and no malformed events
  (`20261221-191843-036fbfea/results.json`). The visibility commands
  succeeded again. The user checked macOS Nearby Devices during the
  test and did not see the handset.

### E-BT-31 · Radio supply readback and first-start flag

- Stock PS `0x3c2ce..0x3c2dc` sets bit 0 of ADI `0x8200146c` at
  shutdown. SC6531E analog-register section 13.1.1.28 identifies bit 0
  as `LDO_BTPA_PD`. Blob B M4 Thumb-2 `0x1000dff4..0x1000e00c`
  stores zero at that address and sets bit 11 at `0x8b0002c8`.
  The trial samples these two bits around startup and during inquiry.
  Read the saved samples with `tools/e281 run btrf` after a scan.
- Control trial `20261221-192333-d5d07fef` (SHA-256
  `3c5a4101aa20dd8f89fa737e043f97a800ead81835899dcc947f79b1fb7ee1eb`)
  measured `LDO_BTPA_PD=1` before reset release and `0` after M4
  startup, after HCI initialization, and during inquiry. GLB bit 11
  changed from 0 to 1 by the end of HCI initialization. The scan
  completed with zero replies. The regulator bit reflects a control
  setting and does not measure the supply voltage or RF output.
- Pinned init image `init_042ca4e8.bin` (hash in E-BT-18), offset
  `0x3b74`, initializes ARM9 RAM halfword `0x042ce05c` to 1.
  Stock PS Thumb `0x3c12e..0x3c144` copies that halfword into
  parameter bytes 244–245 and clears the source. The Unicorn replay
  in `tools/bt_params.py` now checks this input against the pinned
  init image and confirms the first startup sets byte 244 to 1.
  Stock emulation at 16 s also retains that halfword as 1 and reports
  stock chip selector `0x000a0002` at `0x042ca564`, corroborating
  the eFuse trim branch for this image in the model.
  M4 Thumb-2 `0x1000b22c..0x1000b23c` reads the field twice, with a
  distinct branch at `0x1000e264` for value 1. The trial now supplies
  the stock value at the first M4 release in each OS boot.
- E281 trial `20261221-192510-69708534` (SHA-256
  `3b2fb49c9ac4acf7b9a5f378c3df6ccfbcc87bce0689810474d6254679dbe9c2`)
  received one response each in basic and extended inquiry. The
  extended result displayed the laptop as a MacBook Pro, class
  computer. See `040.png` and `results.json` in that trial directory.

### E-BT-32 · Phone-initiated laptop link test

- Run extended inquiry from the Bluetooth page. When a single computer
  is found and there are no dropped devices, Call tests a connection
  to that computer. The phone sends HCI Create Connection, checks the
  peer address and ACL link type in Connection Complete, then closes
  the link with HCI Disconnect. Pairing and application traffic are
  outside this test.
  [Bluetooth Core HCI specification](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core-54/out/en/host-controller-interface/host-controller-interface-functional-specification.html)
- E281 trial `20261221-192801-c013ca00` (1,016,392 bytes, SHA-256
  `1d1b4df81ad9d3f42e8a4439b1e3c85f1fd761af1c0e081c325680b83facfa0c`)
  discovered the MacBook Pro and reported `ACL link verified` after a
  successful Connection Complete and Disconnection Complete. The
  phone screen is captured in `040.png`. A second connection and
  disconnect passed in `20261221-193027-9d7240cf/002.png`, followed by
  another successful extended inquiry. The firmware ran from PSRAM.

### E-BT-33 · Pairing initiated from the Mac

- On the Bluetooth page of the RAM trial, complete controller startup,
  press OK, and select **LosOS BT** in macOS Bluetooth settings within
  60 seconds. The phone now provides both a local name and an extended
  inquiry name, advertises a phone Class of Device, and enables both
  inquiry scan and page scan. Compare the six digits shown on both
  devices and only accept when they match. Stop turns the controller
  off. The phone holds one authenticated bond in RAM for this boot.
  [Bluetooth Core HCI specification](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core-54/out/en/host-controller-interface/host-controller-interface-functional-specification.html)
- First incoming test `20261221-193607-3443cec5` accepted the Mac's
  page. The Mac's pairing helper ended before confirmation. Adding HCI
  Authentication Requested after Connection Complete reached the numeric
  comparison callback on both devices in `20261221-193925-4160608d`.
  Event sequence captured in `20261221-194150-611f7360/results.json`.
  That attempt timed out while the screenshot comparison tool was
  running. `tools/e281 run btpair` exposes opcodes, event codes and
  status bytes. Passkeys, addresses and bond keys are excluded.
- A retry after the timeout reproduced stage 2 error `e2` when the M4
  had been held in reset without restoring IRAM ownership. Stop now
  restores the stock ownership bits at ARM9 MMIO `0x8b000280` and
  powers the M4 domain down, following PS Thumb `0x3c27e` and
  `0x31b72(0)`.
- Trial `20261221-194353-998df8c2` (1,016,920 bytes, SHA-256
  `6512d63099eda95f90de0c1cfcd97c2b48ecc7f2cc7fa026e7455b2c149a691e`)
  restarted after failure without a RAM reboot. Both devices displayed
  matching six-digit codes. The phone returned success for HCI User
  Confirmation Request Reply. The Mac helper invoked Apple's
  confirmation API, but macOS logged a pending confirmation timeout.
  The controller reported Simple Pairing Complete status `05` and the
  Mac reported no bond. See `20261221-195051-cda0a475/results.json`.
  Completion through macOS System Settings remains to be verified.

### E-BT-34 · Pairing initiated from the phone

- After the user reported no confirmation prompt, capture
  `20261221-195731-60bb4b3e/001.png` showed `ACL link verified`.
  The earlier Right action only opened and closed a test link, so
  it could not generate a pairing prompt.
- Right now starts pairing with the single computer in the current
  scan result. Call runs the standalone ACL test. On a successful page,
  the phone requests SSP authentication and displays the comparison
  code. The laptop can present its pairing dialog in response to this
  request without first finding LosOS BT in its device list.
