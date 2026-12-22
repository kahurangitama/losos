# GSM: SIM card, SMS, calls

State 2026-12-22, branch `feature/gsm`. The SIM driver has run on the phone without a card; **no card has been read yet.** No SMS can be sent and no call made: the radio side (step 3 below) does not exist.

| Step | Part | State |
|---|---|---|
| 1 | SIM card: controller driver, T=0, files, PIN | code done, protocol host-tested, driver runs on the phone, reading a card is untested |
| 2 | SMS formats: GSM 7-bit and UCS-2 text, long messages, DELIVER/SUBMIT, CP/RP envelopes | code done, host-tested |
| 3 | Layer 1: DSP and RF (find cells, receive, then transmit) | started: the DSP runs its patch on the phone and has taken its whole set-up with the calibration tables; RF, frame timing and reception are not done |
| 4 | LAPDm, RR, MM (register with the network) | not started, needs 3 to be useful |
| 5 | SMS over the air, then call control and voice path | not started |

## Code
- `os/gsm` (`sc-gsm`): no hardware, no allocation. `atr`, `t0`, `sim` (GSM 11.11), `gsm7`, `tpdu` (03.40), `relay` (04.11), `bcd`. Tests: `cargo test -p sc-gsm`.
  Status reports are not parsed. A UCS-2 text and the GSM alphabet are chosen by content: Ukrainian goes out as UCS-2, 70 characters (67 per part).
- `os/platform/sc6531/src/sim.rs`: the driver. `Platform::sim_probe(slot)` powers the card, reads it, powers it down.
- Tests → "SIM card 1" / "SIM card 2". Reads only: it never sends a PIN and never writes to the card. Shows the last 4 digits of the serial number and the first 5 of the IMSI.

## SIM controller (0x8900_0000)
Source "stock" = code in the stock firmware (`ps.bin` at 0x0, `user.bin` at 0x0800_0000). The addresses and values are observed; bit names are inferred from use.

| ID | Claim | State | Source |
|---|---|---|---|
| E-001 | One controller serves both slots; the slot select is 0x8b00_01e0 bits 3:2 | base observed, mux meaning inferred | stock 0xe768, 0xef52, 0x082cb7c2 |
| E-002 | Clock gate bit 2 of 0x8b00_10a8 (on) / 0x8b00_20a8 (off); reset bit 7 of 0x8b00_1068 / 0x8b00_2068 | observed | device table ps.bin 0x97f28 |
| E-003 | Source 26 MHz, divider 8 → card clock 3.25 MHz; +0x20 and +0x34 = 8 x 372 | observed | stock 0xe9d0, table 0x95a10 |
| E-004 | Supply: 0x8200_1444 / 0x8200_1450 bits 7:0 = (mV - 1200) / 10, bit 0 of 0x8200_1448 / 0x8200_1454 = off. 1.8 V first, then 3.0 V | observed | stock LDO tables, 0xea9a |
| E-005 | +0x00 transmit, +0x04 receive FIFO, 64 bytes; +0x40 counts (6:0 receive, 14:8 transmit) | observed | stock 0xe89c, 0xe4f0, 0xe94a, 0xeaee |
| E-006 | +0x18: bits 1:0 convention, 2 parity, 4 and 5 receive and transmit FIFO reset, 6 RST line, 7 active, 9 and 10 receive and transmit on, 15 I/O off | use observed, names inferred | stock 0xe8a8-0xe96c, 0xeb4a, 0xecf6 |
| E-007 | +0x1c: bits 10:8 divider, bit 11 card clock on | observed | stock 0xe85e, 0xe9d0 |
| E-008 | The receive FIFO holds no echo of sent bytes: stock takes the first byte after a header as the procedure byte | inferred | stock 0x082cd512 |
| E-009 | The SIM pads keep their reset function; the stock pin table has no entry for them | observed | pinmap 0x1e8-0x1fc |

Differences from stock: polled instead of interrupts and DMA (interrupt enable stays 0), always 372 clocks per bit (no speed negotiation).

The datasheet text lists 0x8900_0000-0x8900_003c, but under the RTC timer: a misprint there, not this block's registers.

## DSP (shared memory 0x3000_0000-0x3000_0fff, 16-bit access only)
The DSP runs from its own ROM plus a patch the ARM loads. `tools/dsp_extract.py` cuts the patch out of the unpacked stock firmware into `build/dsp/patch.bin` (local only, never commit; without it the build still works and the test says there is no image).

| ID | Claim | State | Source |
|---|---|---|---|
| E-010 | The patch is packed at ps.bin 0x9bda4, 0x560c bytes, 26202 words unpacked. Behind the marker 5a5a a5a5 at word 24578 is a table of 49 ROM fixes: length, then address and data | observed | stock descriptor 0xa13b0, 0x376e0 |
| E-011 | Boot: reset bit 16 of 0x8b00_1068 (on) / 0x8b00_2068 (off); 0x8b00_01c0 bits 7:3 = 4 selects loading; the patch starts at DSP address 0xa800. Signals from the DSP: 0x8b00_0140, to the DSP and clearing: 0x8b00_0160 | observed | stock, and the phone run below |
| E-012 | Two queues of 8 records of 5 words. Commands: +0x33c, last written +0x38c, last read +0x38e. Events: +0x390, +0x3e0, +0x3e2. Command = 0, id, 3 values; its data goes to +0x6f6 | observed | stock 0x36776, 0x54bde, 0x369a2 |
| E-013 | Event 15 confirms the set-up command whose id is its word 1. Set-up order: 0 (the ROM fixes, one part each), 16, 1, 3-15, 16 | observed | stock 0x9baf4, 0x37c92, 0x57cfe |
| E-014 | Command 16 is not confirmed: stock marks it done itself | observed | stock 0x37884, 0x3780e; no event on the phone |
| E-015 | Commands 1 and 3-15 carry NV: command 1 = record 1 (0x3f4 bytes), the others are parts of record 2 (0x16de bytes from byte 2; 3-7 and 12-15 cover it without gaps, 8-11 repeat small parts). 4-7 are sent only if bytes 0x2a, 0x2c, 0x2d, 0x2e of record 3 are not 0. Meaning of the tables: unknown | observed | stock 0x3776c-0x37886 |
| E-016 | The fixed NV is a chain of (id, length, data, padded to 4) from 0x3b0004 | format observed | stock 0x18c90 |
| E-017 | The copy at 0x3b0000 is the live one, the one at 0x3a8000 a default: records 1 and 2 differ between them, the stock layout table names only 0x3b0000-0x3b7c00, and no stock code holds 0x3a8000. How the table reaches 0x042cc7d4 was not followed | inferred | ps.bin 0x3e0, stock 0x04003614 |

Phone, 2026-12-22, builds run from RAM, Tests → "Modem DSP": 26 blocks loaded in 9 ms, 49 of 49 ROM fixes confirmed (four runs), 14 of 14 NV tables confirmed (one run), command 16 taken from the queue, no other event in 1 s, no error message. So the patch runs and has its set-up. NV is only read, and nothing from it is shown. Nothing is shown about the radio: it stays unpowered, the DSP gets no radio or sound command, and the test leaves it in reset.

Next: the frame command queue (26 records of 11 words at +0x000, last written +0x23c, last read +0x23e, stock 0x3645c) and what starts the frame timing, then the clock and power of the RF part, then a power measurement.

## Emulator
It has no SIM model. Both test pages end with "no answer" and registers `0 26c3 a00 0`: the menu, the bounded waits and the register writes work, nothing more is shown by it.

## Phone test
2026-12-22, build 0364, E281, no card, "SIM card 1": "no answer", registers `2 26c3 ca00 0`. The phone boots and does not hang.
- +0x18 reads back what the driver wrote (0x26c3), so the block is clocked and takes writes.
- +0x1c has bits 15 and 14 set, which the driver did not set. Meaning unknown; the stock clock setup and activation do not touch them either.
- Interrupt status bit 1 (transmit done, inferred) is set with nothing sent; receive count 0: no false bytes on an empty slot.
- Not shown by this: supply voltage, clock, slot select, or that a card is read.

### Pending
Tests → "SIM card 1" with a card in slot 1, without a card, and with a card that asks for a PIN. Expected: "ready" and the operator's 5 digits / "no answer" / "PIN needed".
On failure the two lines at the bottom matter: the answer to reset, and the registers (interrupt status, +0x18, +0x1c, +0x40).

## Rules for the radio work
- Never write NV: it holds the calibration and the IMEI.
- Receive first. No transmitting before calibration, timing and power control are understood and checked.
