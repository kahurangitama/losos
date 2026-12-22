# GSM: SIM card, SMS, calls

State 2026-12-22, branch `feature/gsm`. The SIM driver has run on the phone without a card; **no card has been read yet.** No SMS can be sent and no call made: the radio side (step 3 below) does not exist.

| Step | Part | State |
|---|---|---|
| 1 | SIM card: controller driver, T=0, files, PIN | code done, protocol host-tested, driver runs on the phone, reading a card is untested |
| 2 | SMS formats: GSM 7-bit and UCS-2 text, long messages, DELIVER/SUBMIT, CP/RP envelopes | code done, host-tested |
| 3 | Layer 1: DSP and RF (find cells, receive, then transmit) | not started: the ARM-DSP command format is unknown |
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
