# GSM: SIM card, SMS, calls

State 2026-12-22, branch `feature/gsm`. The SIM driver has run on the phone without a card; **no card has been read yet.** No SMS can be sent and no call made: the radio side (step 3 below) only listens to cells so far.

| Step | Part | State |
|---|---|---|
| 1 | SIM card: controller driver, T=0, files, PIN | code done, protocol host-tested, driver runs on the phone, reading a card is untested |
| 2 | SMS formats: GSM 7-bit and UCS-2 text, long messages, DELIVER/SUBMIT, CP/RP envelopes | code done, host-tested |
| 3 | Layer 1: DSP and RF (find cells, receive, then transmit) | started: the DSP runs its patch on the phone and has taken its whole set-up with the calibration tables; it measures all channels, finds a cell and reads its broadcast channel (System Information 1-4: network, area, cell) and its common channels (pages, channel assignments). Staying on a cell is next; nothing is transmitted |
| 4 | LAPDm, RR, MM (register with the network) | not started, needs 3 to be useful |
| 5 | SMS over the air, then call control and voice path | not started |

## Code
- `os/gsm` (`sc-gsm`): no hardware, no allocation. `atr`, `t0`, `sim` (GSM 11.11), `gsm7`, `tpdu` (03.40), `relay` (04.11), `bcd`, `system` (System Information). Tests: `cargo test -p sc-gsm`.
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
| E-018 | Frame queue: 26 records of 11 words at +0x000, last written +0x23c, last read +0x23e, 3 more words for each at +0xeea. Kind = word 0 bits 4:0 (0 idle, 1 skip word 3 frames), 0x8200 in word 0 = report it with event 4; frame number = word 1 bits 15:9 and word 2. Command (1, 0) starts it, after (47, 1) | observed | stock 0x3645c, 0x587a8, 0x58560, 0x3544c |
| E-019 | The started DSP counts TDMA frames without anything else being switched on by us: a skip of 100 and 224 idle records took 1495 ms, 324 frames of 4.615 ms; the marked record gave event 4 with flags 0x41 (bit 6 unknown) | observed, 1 run | phone, RAM build 20261222-132728-eed5d1b9 |
| E-020 | Frame record kind 11 measures the level of up to 6 channels (words 6-9 and 2 of the extra words: channel in bits 9:0, gain in 15:10, 0x3ff = none). Answers: ring of 30 × 4 words at +0x5c0, written +0x6b0, read +0x6b2: channel, level × 16, unknown, state (1 good; 2, 3 the gain did not fit, the value says the better one) | observed | stock 0x58146, 0x3626a, 0x6657c, 0x50bd4 |
| E-021 | DSP channel numbers: 1-124 GSM 900, 125-498 = ARFCN 512-885, 499-547 = ARFCN 975-1023, 548-671 = ARFCN 128-251. First gain = half of byte 0x58 of NV record 1 | observed | stock 0x5fdd4, 0x57738 |
| E-022 | The radio receives without anything being switched on by us (`LDO_RF_REG0` is only read). All 547 channels get a level in one test; ARFCN 867 is at 32-35 in every run, the lowest at 5. The scale in dBm is unknown | observed, 6 runs | phone, RAM builds 20261222-133237-b9406cf1 and -133557-7d0db2f3 |
| E-023 | Frame record kind 9 looks for the synchronisation bursts (FCCH, then SCH) of one channel for 13 or 26 frames: word 1 bits 7:4 = 1, word 3 length, word 4 = 0xff, word 6 channel and gain (45 at most, see E-030), word 10 = 0x3ff; its number is the frame it ends in. Decoded bursts: ring of 6 × 36 words at +0x40c, written +0x5bc, read +0x5be: kind (1 = SCH), error, frame number (2 words), frames left and length, gain, ?, timing, ?, then the data, high byte first | observed | stock 0x593b8, 0x50ab4, 0x36862, 0x52210, 0x67f96 |
| E-024 | The phone receives and decodes the SCH of a real network: ARFCN 867 twice with BSIC 30 and frame numbers 2700869 and 2702746, 1877 frames = 8.66 s apart, 8.64 s by the phone's clock. ARFCN 839 once with BSIC 6. One cell is found among the six strongest channels in each run, not always the same | observed, 3 runs | phone, RAM build 20261222-133557-7d0db2f3 |
| E-025 | A block of a cell found by E-023 = four records of kind 2 in consecutive frames: word 1 bits 7:4 = 7, bits 1:0 = part, word 4 bits 10:8 = low 3 bits of the BSIC (training sequence), word 6 gain and channel, word 10 = 0x1ff. It needs no command 3. The answer is in the ring of E-023 with kind 7, word 1 = 0 when good, the number of the last of the four frames and 23 bytes from word 9 | observed | stock 0x594de; phone |
| E-026 | Network frame = ours + (network frame from the SCH + length - our frame - frames left). Broadcast blocks start at network frame mod 51 = 2, common blocks at 6, 12, 16, 22 ... 46 | observed, the numbers agree with the blocks read | stock 0x560c4, 0x531e2; GSM 05.02; phone |
| E-027 | Received blocks fill a ring of 7 × 4 bytes at +0xfa0 (last written +0xfbc, last read +0xfbe), reported with event 0x27, about 3 entries a block. When it is not emptied the DSP stops for good at the third block: message 0xffff, code 0x1900. The stock sets read = written (0x57ee8, 0x37fb6). What the entries mean is unknown | observed; the cause is inferred from the cure: 440 of 440 frames after it, about 120 before | phone, RAM builds 20261222-134707-5d9445d4 and -134854-f119b6f8 |
| E-028 | The phone reads a real broadcast channel: System Information 1-4 all seen, networks 255-01 and 255-03. With the gain of E-030: 35 of 35 blocks good in 4 runs; before it 0 to 100 % from run to run | observed | phone, RAM builds 20261222-134854-f119b6f8 and -135915-09873dee |
| E-029 | The same records read the common channels: empty pages, pages, channel assignments; with the gain of E-030 311 of 311 blocks good in 4 runs. Only the message types are counted: pages name other people's phones | observed | phone, RAM build 20261222-135915-09873dee |
| E-030 | The gain field must be below the measured level (the level of E-022). Blocks received with -12, -8, -4, 0, +4, +8 in turn, 14 or so of each a run: 14-15, 14, 14, 12-14, 0-14, 0 good. We use -8. Not known: how far down it still works, which way the field turns the real gain, and whether -8 fits weak cells (all runs on one cell at level 30-39) | observed, 4 runs | phone, RAM build 20261222-135718-5d4caf95 |

Phone, 2026-12-22, builds run from RAM, Tests → "Modem DSP": 26 blocks loaded in 9 ms, 49 of 49 ROM fixes confirmed (four runs), 14 of 14 NV tables confirmed (one run), command 16 taken from the queue, no other event in 1 s, no error message. NV is only read, and nothing from it is shown. The test then receives only (E-020 to E-030): the DSP gets no transmit or sound command, and the test leaves it in reset.

Next: stay on a cell (make it the serving cell, command 3; follow its timing and level; read only our own paging block), receive only.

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
