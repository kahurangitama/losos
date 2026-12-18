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
