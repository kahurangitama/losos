# Hardware research: what the E281 (SC6531E) offers, what is known, what to do next

Written from the datasheet knowledge base (`~/gigos/doc_sc6531e/kb`, chapter numbers below are its chapters), the stock
firmware analysis (`~/gigos/analysis`: `strrefs.tsv`, `calls.tsv`) and what this repo has already proven on the phone.
**Nothing here was tested on hardware unless it says so.** "Risk" is the risk to the phone's flash/boot, not to the code.

The method that worked for the battery ADC applies to most items below: boot the stock firmware, let it set the hardware
up, and take over from it (`vendor/ergo/e281-hook`, see `docs/BRINGUP.md`), then compare register state with ours and put
the differences back one at a time. It needs the phone and costs one flash round trip per experiment, so each item
below ends with the cheapest experiment.

## Summary

| Item | Chip support | Status in this OS | Effort | Risk |
|---|---|---|---|---|
| SD card write | SDIO host, PIO + DMA (ch. 6.10) | read only | small | low (card data only) |
| USB mass storage | full-speed device, 5 endpoints (6.1) | logic done (`os/usb-msc`), no driver | medium | low |
| Power bank (USB-A) | no host/OTG: it is a boost converter on a GPIO | none | small once the pin is known | medium (battery) |
| Audio buzzing | codec + class-D PA (ch. 11) | plays, buzzes | unknown | low |
| FM radio | integrated FM core (ch. 8), works with or without a headset | none | large | low |
| Bluetooth | separate Cortex-M4 subsystem needing firmware (ch. 7) | none | very large | low |
| Camera | DCAM block + I2C sensor (ch. 5) | none | large | low |
| Cellular (calls, SMS) | GSM/GPRS modem, DSP + RF | none | very large | medium |
| IrDA | UART has an IrDA mode (6.2); needs an IR LED/receiver on the board | none | tiny if hardware exists | low |

## SD card write
- The controller is a standard SD Host Controller (SDHCI 2.0 register layout, 1/4-bit, up to 48 MHz, PIO and DMA).
  The OS already reads blocks with it, so init, clocks and pins work.
- Missing: single/multi block write (CMD24/CMD25) in `soc-sc6531e` plus `BlockDevice::write_block`, then FAT write in
  `os/fat` (create, extend, delete, rename; the FAT driver is read-only today). The emulator's SDHCI model is read
  only, so first extend it to accept writes and verify against an image with `fsck.vfat`.
- Do it in this order: block write + emulator model, FAT write with host tests on image files, then one real write to a
  spare card. A write bug can corrupt the card's filesystem, never the phone's flash.
- Unlocks: saving for NES/Music playlists/Books position, Files delete/rename/mkdir, Gallery delete, screenshots.

## USB mass storage (internal memory and SD over USB)
- The controller is a USB 1.1 full-speed **device** only (12 Mbit/s, ~1 MB/s in practice): endpoint 0 handled in
  hardware; EP1 bulk/interrupt IN, EP2 OUT, EP3 IN, EP4 OUT, with FIFO and DMA (6.1). VBUS detect is interrupt 37.
- `os/usb-msc` already implements descriptors, Bulk-Only Transport and SCSI READ/WRITE/INQUIRY/CAPACITY/SENSE with
  host tests. The driver for the controller is the missing piece; `fpdoom`'s `usbio.c` (referenced in `todo.md`) shows the
  FIFO/endpoint sequence after the ROM bootloader already enumerated.
- Cheapest experiment: a bring-up binary that prints the USB registers/interrupts on screen when the cable is plugged,
  then enumerates with EP0 only (shows up as an unknown device on the PC), then bulk EP2/EP3 with MSC.
- The internal "memory" is a 50 KB FAT12 volume in the vendor NV log (`docs/LVGL.md`, Phone memory), not a block
  device; exposing it needs the OS to render it as a flat disk image and to stop using it while the host owns it. Expose
  the SD card first. Always unmount the OS's view while the host has the card (FAT cache invalidation on exit).
- Risk: low, but the phone can stop being detected until reboot if the PHY is mis-set. Flashing uses the same port: keep
  a known-good image and the boot-key flashing path in mind.

## Power bank (USB type A)
- The SC6531E has no USB host or OTG. A type-A output means a **boost converter** (5 V from the battery) behind an enable
  pin, almost certainly one GPIO, maybe plus a load-detect input. The stock menu shows the percentage, so stock already
  reads the battery ADC (solved) in that mode.
- Plan: boot stock, switch power-bank mode on, take over with the hook and diff the GPIO banks (the `Snapshot` in
  `board.rs` already records the five GPIO banks' data/direction/mask) and the analog die. Expected result: one GPIO
  data bit. Then the OS needs a Settings entry and a rule to turn it off at low battery (below ~3.3 V under load).
- Risk: medium. A boost converter drawing from a deeply discharged cell, or back-feeding when a charger is attached, is
  a battery safety matter. Never enable it while the charger bit (`0x8200155c` bit 2) is set, and add the low-battery
  cutoff before the first test.

## Audio: buzzing when playing anything
- Facts from `docs/AUDIO.md` / `AUDIO_LOG.md`: PA, mixer and speaker work (clicks and tones were heard); analog volume
  writes have no audible effect and click, so volume is done in software; the first listening was on a damaged speaker
  and the doc says to re-check on a good one.
- Strongest lead: stock has **two speaker-amplifier enables** and picks one by an ADC reading at boot (vendor 0x486f6; A =
  state 3 at 0x4845c, B = state 4 at 0x48f2e, switch at 0x48d6c; see `vendor/ergo/e281/src/bin/audiolab.rs`). Driving the
  wrong one for this board revision gives a distorted/buzzing output. The ADC now works, so read the same channel and
  choose like stock.
- Other candidates, cheapest first: (1) DAC DC offset / gain staging, sweep the digital gain down and see if the buzz
  scales; (2) clock for the audio path (the doc table row "audio 26M path force on" / `AUDIO_CHP_CLK divide enable`);
  (3) DMA buffer switching glitches (the doc flags it unverified); (4) PA mode: class-D needs the bypass bits stock sets.
- Experiment: audiolab already has a test menu. Add the ADC-driven PA choice as a new test and compare with a 1 kHz tone
  at three digital levels. Record which of the above changes the buzz. Constraint from memory: no DSP for PCM audio.

## FM radio
- Integrated FM receiver (76-108 MHz), digital core with its own register map (ch. 8.3, ~60+ registers), RF configured
  over an internal RF SPI master, digital audio out over I2S to the audio block (IIS_CONFIG1-4). FM works with or
  without a headset (corrected by the owner; an earlier version of this note wrongly said the headset cable is required as the
  antenna). Headset detect (bit 1 of `0x8a001000` per AUDIO.md) is still useful, but only to route the audio to the headphones or the
  speaker, not as a prerequisite for receiving.
- Stock uses a 64 MHz clock named `CLK_64M_FM` and prints `<Fm Sts>`; those are the places to trace.
- Order: FM power/clock first (no headset needed), tune + seek
  following the datasheet's SEEK/TUNE description, route I2S into the audio path (speaker or headphones by jack detect). Large, because RF register values
  usually come from the vendor's tables; take them from the stock takeover trace.
- Risk: low.

## Bluetooth
- BT_TOP is a **separate ARM Cortex-M4 subsystem** (4+4 KB cache, 40 KB IRAM shared with the ARM9, 1 KB dual-port shared
  memory, UART0 dedicated to data between the two, UART1 for logs, boots from IRAM or external memory) - Bluetooth 2.1 +
  EDR (ch. 7). The ARM9 must load the controller firmware into the shared IRAM and start the core; stock does this
  (it prints `Local Bluetooth Address`, `turning on bluetooth`). So the firmware blob exists in the stock flash and can be
  reused as an opaque blob, and the ARM9 then speaks HCI over the dedicated UART.
- Not trivial: a Bluetooth host stack (L2CAP, SDP, A2DP/AVRCP or HFP) on top. A first useful goal is audio: A2DP sink/source
  needs SBC encoding on the ARM9 (no DSP for PCM audio per earlier decision, SBC is CPU work, ~15-25% of an ARM926 at
  200 MHz is a rough estimate, not measured).
- First experiment: find the blob and the loader in the stock analysis (strings around `Bluetooth_Event_Timer`), bring
  the core up, read the HCI version. Classic phone-to-phone calls over BT also need the cellular work below.
- Risk: low, but very large effort. Put in its own branch.

## Camera
- Digital camera block (DCAM, base `0x2020_0000`, interrupt 38): sensor interface for JPEG-output sensors up to 5 MP, YUV
  up to 2 MP, SPI sensors to 0.3 MP; scaling 1/4x to 2x in capture, crop, frame decimation; plus the JPEG codec block for
  encode/decode (baseline, up to 2 MP) and an LCDC that can take YUV and do the scaling for preview (ch. 1.2.3).
- Sensor control is over one of the two I2C controllers. Stock logs `Sensor name:` and has an `IMG SENSOR SYNC MUTEX` and a
  `DCAMERA` task. The sensor model of this particular E281 is unknown; identify it by tracing the stock's I2C traffic
  (slave address + ID register read) with the takeover method, or by opening the phone.
- Order: I2C + sensor power (LDO, reset, clock out from the chip) and ID read, then preview into the LCD, then JPEG
  capture to a file (needs SD write), then UI (Camera app, Gallery already reads JPEG).
- Risk: low. Effort: large, mostly sensor register tables (take them from the stock trace).

## Cellular: calls, SMS, data
- GSM/GPRS (quad-band, CS1-CS4, AMR/EFR/FR/HR vocoders, A5/1-3) runs on the **DSP and RF** parts, not the ARM9. The ARM9 talks to the
  DSP through shared RAM (MCU-DSP shared and switched RAM, ch. 5.3.3-5.3.4) and the DSP image and RF tables must be
  loaded first. Stock's protocol stack is a large body of code (MN/SMS tasks, SIM tasks, `NO SIM CARD`, `SMS send`).
- This is the one area where the existing decision "no DSP for PCM audio, DSP only when we do phone calls" applies: calls
  mean loading the DSP, an uplink/downlink audio path through the codec and the modem control interface.
- Realistic staging: (1) read SIM presence and the IMSI over the SIM interface (ISO 7816 over the chip's SIM controller:
  local, ARM9-only, no DSP); (2) load the DSP and bring up registration (needs RF calibration data, found in NV items of
  the stock flash - **do not overwrite NV**); (3) SMS over the stack's service interface; (4) voice.
  Steps 2-4 are a research project of their own, and it can place calls only on a real network, so testing costs money
  and can interfere with the network if the RF setup is wrong. Keep it in a branch, never ship it untested.
- Risk: medium-high (RF transmit with bad parameters; corrupting the NV calibration partition, which holds the
  phone's IMEI and RF calibration, loses it for good). Always dump flash first.

## IrDA
- The UARTs include an IrDA mode (6.2.4.1, enabled by `UART_CTRL0` bit 15, selectable polarity and 3/4 cycle pulse width), so
  the chip can do it; whether the E281 has an IR LED and receiver is a hardware question. No such string was found in
  the stock firmware (searched for irda/infra), which suggests **it does not**. Confirm by looking at the phone (a dark
  window on the top edge) and at the stock menu: a Connectivity entry for IR would settle it. Until then: not supported.

## Suggested order (value per effort)
1. SD write (+ FAT write): unlocks saving, screenshots, Books position, Files operations.
2. Audio buzzing fix (ADC-driven PA choice): makes the Music app usable.
3. USB mass storage for the SD card.
4. Power bank, with the low-battery cutoff.
5. Headphone detect, then FM radio.
6. Camera.
7. Bluetooth, cellular (branches, long-running).

---

# Second pass (2026-12-18): what was decoded, and what was drafted

Draft code lives on branches (nothing here ran on hardware). `hw-drafts` = the three branches below merged; it builds and
passes the host tests and the emulator boot.

## USB mass storage: branch `hw-usb-msc`
- **A working reference exists**: `~/gigos/ref/spreadtrum_flash/custom_fdl/usbio.c` is the vendor download loader's polling
  driver for this very chip (`USB_BASE 0x9000_0000` for SC6531E). It confirms the register names of datasheet 6.1 and adds what
  the datasheet does not say:
  - the top-level `INT_STS` bits that matter are 8 (endpoint 0), 10 (endpoint 2 OUT), 11 (endpoint 3 IN); reset-from-host is bit 3;
  - endpoint 0 answers set-address / set-configuration in hardware; the CPU only gets the SETUP interrupt (`INT_CTRL_ENDP0` bit 8)
    for GET_DESCRIPTOR and class requests, reads `REQ_SETUP_LOW/HIGH`, and sends the answer through the EP0 IN FIFO (`+0x80000`)
    in one go after setting `MAX_PL_SZ` and `TR_SIZE_IN_ENDP0` to its length, then sets `DATA_READY` (bit 27);
  - FIFOs take 32-bit words with the first byte in the most significant position; the OUT FIFO is read in pairs of words;
    after reading an OUT packet `BUFF_READY` (bit 28 of `ENDP2_CTRL`) must be set again; an IN packet is done when
    `INT_STS_ENDP3` bit 9 (TRANSFER_END) is set;
  - the loader's endpoints: EP2 = bulk OUT, EP3 = bulk IN, 64-byte packets; its descriptors use addresses 0x83 and 0x02.
- **Draft**: `os/platform/sc6531/src/usb.rs` (driver + `UsbMsc` glue to `os/usb-msc`), `Platform::usb_open/usb_poll/usb_close`,
  `Storage::raw_device/remount`, `SdCard::block_count` (CSD parse, verified against the card, else bisection), Settings >
  USB storage (blocks the phone from the card until Stop/End).
- **Unknown, to settle on the phone**: how stock powers the transceiver (`LDO_USB_REG0` analog `0x8200147c` bit 0 = power down; `PIN_CTRL_REG0`
  bit 0 `USB_PORN`, base unconfirmed) and the AHB clock enable. The ROM did this for the loader, so the loader never needed to.
  First test: open Settings > USB storage with the cable in and look at the three states (Waiting / Connecting / Connected);
  `USB_STS` bits 9:7 give Default/Address/Configured. If the PC sees nothing, diff the clock/LDO registers against a stock takeover.
- Not done: the internal "Phone memory" volume (not a block device), SD write caches (we write through), a safe eject notice.

## Speaker amplifier choice: branch `hw-audio-pa`
- Decoded vendor `0x486f6` exactly: ADC channel 6 (flag argument 1, which clears channel-control bit 5 where 0 sets it), five
  samples averaged, repeated up to five times until `min / (max - min) >= 10`; **average above 0xbff -> amplifier B (state 4),
  otherwise A (state 3)**. The OS used B always.
- `audio.rs` now chooses like stock (B when the converter does not answer). The Hardware page shows the reading and the choice
  ("Speaker ADC  3412  (amp B)"). **Test**: read that row first. If it says B, nothing changed and the buzzing has another cause
  (next suspects: the 24-bit output bit `DAHPCTL` bit 8 that stock sets, the oscillator supply ramp, DMA buffer switching).
  If it says A, the first sound in this OS finally uses the amplifier stock uses on this board.

## Power bank: branch `hw-powerbank`
- No USB host exists in the chip (datasheet 6.1: device only), so type A output = boost converter + one enable pin. The GPIO registers
  are `0x8a00_0000 + bank * 0x80` with DATA/DMSK/DIR at +0/+4/+8 (16 pins per bank), already snapshotted by `board::Snapshot`.
- Draft: the safety rules (`os/shell/src/powerbank.rs`, tested: start only unplugged, >= 3.7 V and >= 25 %; stop at <= 3.3 V
  under load, <= 8 %, charger present, or no reading), the Control panel row (On/Off), the runner loop that obeys them, and
  `board::gpio_out`. `POWER_BANK_PIN` is `None` until the pin is found, so the row says "Not available yet" and nothing is driven.
- To find the pin: stock menu -> power bank on, take over with the hook, diff the five GPIO banks' DATA against power bank off.
  Put the number (bank * 16 + bit) in `periph.rs`. Check the pin mux as well if the diff shows a function change.

## FM radio (research only)
- FM register block at `0x8800_2000` (the driver's address on the E281; an earlier version of this note wrongly said `0x400B_0000`; datasheet 8.3, about 90 registers: `FM_CTRL` 0x00, `FM_EN` 0x04, `CHAN` 0x0c, `BAND_LMT`
  0x1c, `BAND_SPACE` 0x20, `INT_EN/CLR/STS` 0x30/34/38, `HW_MUTE` 0x84, `IIS_CONFIG1-4` 0x108..0x114...). It needs the 64 MHz clock
  (stock names it `CLK_64M_FM`) and talks to the RF front end through its own RF SPI master (`RFCTRL` 0x24).
- Seek/tune is a hardware state machine: write the channel, set `FM_EN`, wait for the interrupt (`INT_STS`), read RSSI/status
  registers (~50 ms per channel). The RF-side values (calibration, gain tables, AGC) are the unknown part: take them from stock's FM
  init (ps.bin near `0x21070`, first routines write `FM_CTRL` and the RF SPI table) or a takeover trace while the radio plays.
- No headset prerequisite: FM works with and without one. Jack detect (EIC bit 1, see the audio notes) only chooses the output.

## Camera (research only)
- Pins show a parallel CCIR interface: `CCIRD[7:0]`, `CCIRHS`, `CCIRVS`, `CMPCLK` (sensor clock out), `CAM_PD` (power down), `VCAM`
  (sensor LDO), sensor control on I2C0 (`SCL0`/`SDA0`). DCAM block at `0x2020_0000`, interrupt 38.
- Order stays: VCAM on, clock out, I2C ID read (sensor unknown), then DCAM capture into a buffer shown through the LCD.

## Bluetooth, cellular (research only, unchanged)
- No new facts that change the plan; both stay long-running branch projects (see above) and need the phone for every step.

## IrDA
- The datasheet lists IrDA support in the UART block (6.2) but the E281 pin list shows no IR LED/receiver pins, and the stock firmware
  has no IR strings. Conclusion unchanged: not supported on this phone.

## Buzzing, new evidence (owner, 2026-12-18) and the Audio test page
Observation: the same in Music and NES, so the fault is in the shared output path. Music plays but **very quiet at maximum volume**,
with **loud buzzing that comes and goes and seems tied to the bass** (not a constant buzz).

What that points to, most likely first:
1. **Output stage overloaded by large excursions** - the symptom that follows bass is typical of an amplifier that clips or hits
   its protection when the signal swings far, while a quiet signal looks fine. Candidates: the wrong speaker amplifier mode (A/B,
   see the ADC rule above), or analog gain fields set so that the DAC is driven hard into an attenuated stage.
2. **The signal is much smaller than assumed.** `audio.rs` limits the maximum to a quarter of full scale ("the bypassed gain stage
   multiplies by 4"). If the real gain is not 4 (stock plays with the 6-band IIR and ALC on, `DAHPCTL` 0xd7f, which also
   normalises level), music is simply 12-24 dB too quiet. The analog gain fields (`B+0x24`, `B+0x18[8:6]`) are set to a middle
   value (4); one of them is known to be a mute at 15, so **they may be attenuations where 0 is loudest**.
3. **Supply sag**: class-D current at bass peaks pulling the battery rail or the 26 MHz oscillator LDO (`0x8200_1478`, ramped to 0x4b)
   and upsetting the DAC clock. A sag would also explain "random".
4. Buffer glitches would sound like ticks at buffer boundaries, not bass-related; less likely.

**Settings > Audio test** (branch `hw-audio-tune`, merged in `hw-drafts`) plays a looping test signal (55 Hz bass bursts plus a 440 Hz
tone, or either alone) and lets you change, live while it plays: PA amplifier (auto/A/B), the four analog gain fields, the DAC mode
(24-bit bypass / stock IIR+ALC / 16-bit), and digital gain (software shift 10/9/8, or shift 8 plus 6 dB in the VBC). Suggested
order: 1) Bass only at level 4: does the buzz appear? 2) Flip PA amp A/B. 3) Lower "Gain L/R" toward 0 (louder if it is an
attenuation) with the signal at a low level first. 4) DAC mode 1. 5) Digital 1..3. Note which combination is loud and clean.
Start with a low level: the Level row goes 0-8 and 8 is near full scale.

## Buzzing: next suspect is the DMA restart on every write (2026-12-18, analysis only, nothing tested on the phone)
The driver (`audio.rs` `write`) builds a new buffer and **stops and restarts both DMA channels on every `audio_write`**: 60 times a
second for NES, about every 16 ms in the Audio test page. Two things make that a good suspect for "buzz that follows the bass":
1. It reads each channel's position from `SRC` after stopping it and continues from there. If the DMA has already pulled words into its
   internal FIFO (INCR8 bursts, fragment 160 samples) that never reached the VBC, every restart skips or repeats a few to a few dozen
   samples. That is a step in the waveform; its size grows with the signal level and slope, so a loud bass line steps hard and a quiet
   tone hardly at all. A 60 Hz train of steps is a buzz.
2. The 440 Hz tone and the bass tone in the test page go through the same restarts, so if restarts were harmless the tone would be clean.
The datasheet (5.7) says only **full** DMA channels have address wrap and link lists (`WRAP_PTR`/`WRAP_TO`, `LLIST_PTR`, `LLIST_END`); the
two channels used here (3 and 4) are standard ones, which is why the ring buffer test in AUDIO_LOG.md ended in a wrap error. A link list
that points at itself would play a ring buffer with no CPU involvement and no restart at all, which is the proper fix.

New in this build (no behaviour change to normal playback):
- **Hardware page > "DMA full ch."**: probes all 32 channels (idle ones only, bit put back) and lists those that keep the link-list enable
  bit (CFG bit 4). "none" means the SoC has no usable full channel and a ring needs an interrupt handler instead (the OS has no IRQ yet).
- **Settings > Audio test > "Write 16/32/64 ms"**: how much the test signal writes at a time. Fewer, larger writes mean fewer restarts.

Test script (about 10 minutes, start with Level 2, the speaker was damaged once by loud test tones):
1. Hardware page: note "Speaker ADC" (A or B) and "DMA full ch." (which numbers, or none).
2. Audio test: Signal = Bass, Level 4, Write 16 ms. Listen. Then Write 32 ms, then 64 ms. **Write down whether the buzz gets rarer, lower in pitch
   or disappears.** If it changes with the write size, restarts are the cause. If it does not change at all, go on with 3.
3. Signal = Tone (440 Hz), Level 4, Write 16 ms: is the tone clean? A rough or "ticking" tone also points at restarts.
4. If still buzzing: PA amp 1 vs 2, Gain L/R toward 0 (louder if it is an attenuation) at Level 2 first, DAC mode 1, Digital 1..3.
Report which combination is loud and clean.

What I would do with each answer:
- Write size changes the buzz, and "DMA full ch." lists channels: switch the VBC requests to a full channel and play a two-buffer ring with a
  self-pointing link list (nodes have the layout of the channel registers, `LLIST_END` clear, `REQ_MODE` = link list). No restarts.
- Write size changes the buzz, and no full channel: write an IRQ handler (vector, INTC enable, DMA block-done interrupt re-arming the
  other half), as stock does.
- Write size does not change anything: the DMA is innocent, go on with the analog gain and PA suspects above.

### Phone results (owner, 2026-12-18) and what was done about them
- **Speaker ADC 2650 -> amplifier A** (threshold 0xbff = 3071). Until now the OS drove B; the build with the ADC rule drives A on this phone.
- **DMA full ch.: none.** The SoC has no full DMA channel here, so no link-list or wrap ring. A gapless stream needs an interrupt handler.
- **Tone, write size**: buzz at 16 and 32 ms, none at 64 ms. So the buzz depends on how often the driver restarts the DMA.
- **The buzz is random**: a different pitch and period each time, it comes and goes, changes when the menu is moved and is worse above
  Level 2. Pitch and period following what the CPU is doing (UI redraws, write cadence) fits restarts / bus activity more than a fixed analog fault, and a
  louder signal makes any glitch louder.

Changes (`audio.rs`):
1. **The driver now collects writes** (Audio test row "Collect off / 32 / 64 / 100 ms", default **64 ms**) in a 2048-sample stage and restarts
   the DMA once per batch, or earlier when less than 40 ms is left to play. NES (a write per frame) restarted the DMA 60 times a second, it now does
   it about 15 times a second, for every app, with the 64 ms that was clean in the test. "Collect off" is the old behaviour for comparison.
   Cost: up to 64 ms more delay and 4 KB RAM; `audio_space` shrinks by what is collected.
2. **"DMA prio" row** (0..3): the audio DMA channels ran at the lowest priority, and the LCD controller reads PSRAM at the same time as the UI
   redraws. If a starved DMA is behind the random clicks, priority 3 stops them. Changes at the next restart.
Test: Collect 64 ms with Write 16 ms (the app-style small writes), Level 4-6, move the menu: does the buzz stay away? Then Collect off to hear
it again, then DMA prio 3 with Collect off: if prio alone also removes it, the cause is bus starvation, not the restarts.

### The owner's video (IMG_6290.MOV, 5 min, 2026-12-18): what the audio says
Audio extracted with `afconvert` and analysed with plain FFTs (the video itself is not in git). Readings on the same phone: **Speaker ADC 2650 (amp A) on one
boot, 4095 (amp B) on another**, so the stock ADC rule flips the amplifier between boots; the OS now defaults to B (as at the first tests) and keeps
"auto" as a choice.
1. **The buzz is there with the input at zero.** With Level 0 (digital silence) the output is still a steady ~1.2 kHz buzz (rms ~250 against ~10 for the
   quiet room). So it is not distortion of the test signal and not the DMA data.
2. **It is a click train at 54.8 Hz**, with harmonics at 110 and 165 Hz, exciting the speaker's resonance around 0.8-1.4 kHz (that is why the pitch seems to
   wander: the comb is wide, which lines are loudest changes). Envelope spectrum of the 700 Hz+ band, same 54.8 Hz line in every segment tried: Level 0 with
   Write 16 ms / Collect 64 ms, Write 64 ms with Collect 100 ms, Write 64 ms with Collect off. **It does not move with the write size or the Collect
   setting, so it is not the DMA restarts** (that idea is dropped). Only the Tone at Level 8 segment looked different (irregular, 12-28 Hz).
3. **It only exists while the speaker amplifier is on** (the menu moments between tests are silent), so something periodic at 54.8 Hz (period 18.25 ms) in the
   phone leaks into the amplifier. Candidates, with the cheap test for each, all in the Audio test page of this build:
   - the **keypad scanner**: the driver runs it continuously (sleep off, `KPD_CLKDIV` 1); pressing keys changes the noise, which fits "changes when I move
     through the menu". Test: "Keypad scan" 0..3 (divider 1, 0, 7, 31). If the comb moves (54.8 -> 109 -> 7 -> 1.7 Hz) the scanner is the source.
   - the **backlight driver / panel refresh**: "Backlight" normal / dim / off.
   - the **UI loop**: "Loop spins / sleeps" (the test loop busy-waits; sleeping 4 ms between rounds changes the CPU and bus activity).
4. Also fixed: collecting writes was defeated by my own 40 ms "low" rule (the queue sat exactly at the threshold, so it pushed every ~20 ms); it is 15 ms now.
Test: Level 0, then flip the three switches one at a time and say which one makes the buzz stop or change its pitch. Listen on the speaker, no recording needed (or record again).

### Phone result of the switches (2026-12-18): keypad scan, backlight and loop change nothing
The buzz stayed with every setting. New suspect: **the panel's own refresh.** The GC9307 frame rate is `47.62 kHz / (136 * (RTN1 + 4) + RTN2)`
(datasheet 6.4.1, command E8h). The init sequence writes `E8 = 0x12, 0x00` (1-dot inversion, RTN1 = 2), which is **58.4 Hz**; the
buzz measured 54.8 Hz in one video and ~57.5 Hz in another (the internal oscillator drifts with temperature and the panel
is never refreshed by us at that rate, so it runs freely). Inversion toggles the whole panel's capacitance every frame: a classic source of a
frame-rate whine in a shared supply. The Audio test page now has a **Panel** row instead of Loop: normal / off (`0x28`) /
column inversion (DINV 0, `E8 = 0x02 0x00`, the quietest) / 87 Hz (`E8 = 0x10 0x00`). If the pitch follows the setting, the panel is
the source and the fix is the frame-rate command in the init sequence.

## FM radio: sound and RDS (measured on the phone, 2026-12-22)

- The receiver's signal joins behind the DAC gain (`VBC+0x44`), which does not touch it. Its volume is the side tone gain (`VBC+0x78/0x7c`
  bits 10:4): `0x18` = 0 dB, a **higher** code is **quieter**, 0.75 dB a step (48 steps: peak 17706 -> 222).
- `B+0x20` bits 2 and 7 also reach the loudspeaker, with `B & 0x580` = 0 and `B+0x20 & 0x1823` = 0. With them on and digital silence, bus
  activity is audible.
- ADC data goes to memory through DMA request 9 (`0x20102020`), at about 32 kHz.
- RDS: the datasheet (8.4 D) names `FM_RDS_REG0..11` and `FM_RDS_BUF` but gives no addresses. With the receiver running, no register of the page
  the ARM9 sees (`0x88002000..0x88002fff`) fits: `+0x150..0x15c`, `+0x178..0x3fc` and `+0x480..0xffc` ignore writes, the RDS bits 3:1 of `INT_EN`
  too, and `+0x160` is `DB_COMP`. Stock never touches RDS.
- The datasheet's FM chapter gives other base addresses, `0x400b0000`, `0x400b1000`, `0x400b2000`; `0x400b0000` is also the FM base of the SC2342
  in Spreadtrum's Linux driver, so the chapter probably came from another chip. This chip's own feature list (1.2.5) and FM block diagrams
  (8-1, 8-2) have no RDS. From the ARM9 the three pages read 0 (first 80 bytes at `+0` and `+0x800` of each, receiver running).
- On the SC2342 the chip's firmware does RDS, behind HCI vendor command `0xfc8c`. Our M4 answers that command (GET_RSSI, `0x13`) with Command
  Status 01, "unknown command", the same as for the unassigned `0x0fff`. The M4 blobs hold no FM code either.
- RDS in software, the taps tried (station 103.1 MHz, weak reception):
  - VBC data: 32 kHz sound in all 16 `dump_mod` settings, the 57 kHz subcarrier is not in it.
  - `FREQ_OFF_STS` (`+0xbc`) with `FOC_MOD` 0: the demodulator's output, new about every 5.5 us (~180 kHz), but behind a low-pass filter. Above
    ~25 kHz only rounding noise is left. Modes 1 and 2 update at 5 and 12 kHz.
  - `CALI_STS` (`+0xe0`): I/Q averages, restarted through `CALI_CTRL` bit 8, 200-500 thousand a second with shift 6..8. Taken before the channel
    filter: stations show as peaks, but demodulating in software gave no 19 kHz pilot. Reading them takes the whole ARM9. Not tried with a strong
    station.
