# Hardware research: what the E281 (SC6531E) offers, what is known, what to do next

Written from the datasheet knowledge base (`~/gigos/doc_sc6531e/kb`, chapter numbers below are its chapters), the stock
firmware analysis (`~/gigos/analysis`: `strrefs.tsv`, `calls.tsv`) and what this repo has already proven on the phone.
**Nothing here was tested on hardware unless it says so.** "Risk" is the risk to the phone's flash/boot, not to the code.

The method that worked for the battery ADC applies to most items below: boot the stock firmware, let it set the hardware
up, and take over from it (`devices/e281-hook`, see `docs/BRINGUP.md`), then compare register state with ours and put
the differences back one at a time. It needs the phone and costs one flash round trip per experiment, so each item
below ends with the cheapest experiment.

## Summary

| Item | Chip support | Status in this OS | Effort | Risk |
|---|---|---|---|---|
| SD card write | SDIO host, PIO + DMA (ch. 6.10) | read only | small | low (card data only) |
| USB mass storage | full-speed device, 5 endpoints (6.1) | logic done (`crates/usb-msc`), no driver | medium | low |
| Power bank (USB-A) | no host/OTG: it is a boost converter on a GPIO | none | small once the pin is known | medium (battery) |
| Audio buzzing | codec + class-D PA (ch. 11) | plays, buzzes | unknown | low |
| FM radio | integrated FM core (ch. 8), antenna = headset wire | none | large | low |
| Bluetooth | separate Cortex-M4 subsystem needing firmware (ch. 7) | none | very large | low |
| Camera | DCAM block + I2C sensor (ch. 5) | none | large | low |
| Cellular (calls, SMS) | GSM/GPRS modem, DSP + RF | none | very large | medium |
| IrDA | UART has an IrDA mode (6.2); needs an IR LED/receiver on the board | none | tiny if hardware exists | low |

## SD card write
- The controller is a standard SD Host Controller (SDHCI 2.0 register layout, 1/4-bit, up to 48 MHz, PIO and DMA).
  The OS already reads blocks with it, so init, clocks and pins work.
- Missing: single/multi block write (CMD24/CMD25) in `soc-sc6531e` plus `BlockDevice::write_block`, then FAT write in
  `crates/fat` (create, extend, delete, rename; the FAT driver is read-only today). The emulator's SDHCI model is read
  only, so first extend it to accept writes and verify against an image with `fsck.vfat`.
- Do it in this order: block write + emulator model, FAT write with host tests on image files, then one real write to a
  spare card. A write bug can corrupt the card's filesystem, never the phone's flash.
- Unlocks: saving for NES/Music playlists/Books position, Files delete/rename/mkdir, Gallery delete, screenshots.

## USB mass storage (internal memory and SD over USB)
- The controller is a USB 1.1 full-speed **device** only (12 Mbit/s, ~1 MB/s in practice): endpoint 0 handled in
  hardware; EP1 bulk/interrupt IN, EP2 OUT, EP3 IN, EP4 OUT, with FIFO and DMA (6.1). VBUS detect is interrupt 37.
- `crates/usb-msc` already implements descriptors, Bulk-Only Transport and SCSI READ/WRITE/INQUIRY/CAPACITY/SENSE with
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
  state 3 at 0x4845c, B = state 4 at 0x48f2e, switch at 0x48d6c; see `devices/e281/src/bin/audiolab.rs`). Driving the
  wrong one for this board revision gives a distorted/buzzing output. The ADC now works, so read the same channel and
  choose like stock.
- Other candidates, cheapest first: (1) DAC DC offset / gain staging, sweep the digital gain down and see if the buzz
  scales; (2) clock for the audio path (the doc table row "audio 26M path force on" / `AUDIO_CHP_CLK divide enable`);
  (3) DMA buffer switching glitches (the doc flags it unverified); (4) PA mode: class-D needs the bypass bits stock sets.
- Experiment: audiolab already has a test menu. Add the ADC-driven PA choice as a new test and compare with a 1 kHz tone
  at three digital levels. Record which of the above changes the buzz. Constraint from memory: no DSP for PCM audio.

## FM radio
- Integrated FM receiver (76-108 MHz), digital core with its own register map (ch. 8.3, ~60+ registers), RF configured
  over an internal RF SPI master, digital audio out over I2S to the audio block (IIS_CONFIG1-4). The headset cable is the
  antenna, so FM works only with it plugged in: needs **headset detect** (bit 1 of `0x8a001000` per AUDIO.md).
- Stock uses a 64 MHz clock named `CLK_64M_FM` and prints `<Fm Sts>`; those are the places to trace.
- Order: headphone output + jack detect (prerequisite, also useful for music), then FM power/clock, tune + seek
  following the datasheet's SEEK/TUNE description, route I2S into the audio path. Large, because RF register values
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
