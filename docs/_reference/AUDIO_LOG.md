# Audio bring-up log

Chronological notes from bringing audio up on the Ergo E281. Kept for the reasoning and the dead ends; **many early statements were
later disproved**. `audiolab`, the register viewer named here, was removed on 2026-12-24 once the sound driver
was complete (last in commit `969030a`). For how things work, read [AUDIO.md](AUDIO.md).

---

# Audio

## System API (implemented, append-only after `dir_list`)

Mono, signed 16-bit PCM, one stream at a time. Rates every backend must accept: `AUDIO_RATES` = 8000, 16000, 22050, 44100.

| Call | Meaning |
|------|---------|
| `audio_open(ctx, rate_hz) -> i32` | 0 = started; <0 = no audio hardware, or unsupported rate. Restarting discards queued samples. |
| `audio_write(ctx, pcm, count) -> i32` | Queue samples without blocking; returns how many were accepted (0..=count). The caller drops or retries. |
| `audio_space(ctx) -> i32` | Free queue space in samples (0 if not open). |
| `audio_volume(ctx, 0..=255)` | Output level. |
| `audio_close(ctx)` | Stop and drop the queue. The loader also calls it when an app returns, so a crashed/finished app never leaves the speaker running. |

Design choice: *push with a bounded queue*, not an app callback. The app keeps its own loop (see `docs/CAVIAR.md` section 5), the OS
drains the queue by DMA/interrupt, and a slow app simply underruns instead of being re-entered at interrupt time.
`sc_sdk::Sys` wraps the calls (`audio_open`, `audio_write`, ...) and degrades to silence on an OS without the table entries
(`has_audio()` checks `SysApi::size`).

Backends implement five defaulted methods on `sc_hal::Platform` (`audio_open/write/space/set_volume/close`). The default is
"no audio", which is what `Sc6531ePlatform` (the phone) does today. The host simulator has a real backend (`tools/sim`):
a 4096-sample queue drained as virtual time passes, recording everything played, used by the end-to-end test.

## NES APU (implemented, `apps/nes/core/src/apu.rs`)

Pulse x2 (envelope, sweep, length), triangle (linear counter), noise (both LFSR modes), DMC (reads PRG ROM), frame counter
(4/5-step, NTSC and PAL timing), non-linear mixer, DC blocker. Audio is rendered in bulk from the CPU's cycle count; no
per-cycle work and no floating point at run time (tables are computed at compile time). With audio off the same state
machine still runs, so games that poll `$4015` behave identically. Not modelled: APU IRQs reaching the CPU, DMC cycle
stealing, band-limiting (high pulse notes alias slightly), PAL noise/DMC period tables (NTSC values are used).
Host tests (`apps/nes/core/tests/apu.rs`) check pitch (440 Hz pulse, triangle), sample count per frame, length counters,
channel enables, DMC playback and the sound-off equivalence. Speed on the phone is not measured yet: my estimate is
+3-4% of a frame's CPU time at 22.05 kHz.

## Phone (SC6531E) hardware backend: NOT implemented yet

The phone plays no sound yet: `audio_open` returns -1 and the NES app runs silently.

PCM playback (music, games, ringtones) is done by the ARM. **The DSP is not part of this path** and is out of scope until
phone calls.

    PCM in RAM
      --> DMA controller    0x2010_0000 (channels at 0x2010_1000; VBC DAC0/DAC1 are hardware requests 15/16, datasheet 5.7)
      --> VBC DAC FIFOs     0x8200_3000 (left), 0x8200_3004 (right), datasheet 6.7
      --> AUD digital codec 0x8a00_2000, datasheet 11.5 (rate, mute, DAC enables), IIS master for the VBC
      --> analog codec      0x8200_1380 (Aud_ana, over ADI)
      --> speaker

Sources: the datasheet (`~/gigos/doc_sc6531e/kb`), the stock E281 `ps.bin`, and
[nokia105-emu](https://github.com/rohit746/nokia105-emu) (`audio.py`, `docs/HARDWARE.md` "Sound"), which plays ringtones from
stock firmware of the same SoC through exactly this path. It does not model clock gating.

### Stock AUD driver (ps.bin `0x46c70..0x46ef8`)

The driver reads its base from RAM `0x042ce808`, which the RAM-init image sets to `0x8a002000`.

| Routine | Effect |
|---|---|
| `0x46cdc(1)` codec on | `AUD+0x10 = 0x100`, `AUD+0x14 = 8` (both are also the reset values) |
| `0x46ce4(1, 8)` DAC path on | `AUD+0x38 = 0x9999`, `AUD+0x3c = 1`, `AUD+0x00 \|= 5` (DAC L+R enable) |
| `0x46dec(&rate)` | `AUD+0x0c[3:0]` = `DAC_FS_MODE` (0=96k 1=48k 2=44.1k 3=32k 4=24k 5=22.05k 6=16k 7=12k 8=11.025k 9=9.6k 10=8k) |
| `0x46e28(on)` | `AUD+0x0c` bit 15 (mute enable) set, bit 14 (soft mute) = `on`: ramps down / up |
| `0x46e80`, `0x46e8c` | `AUD+0x20` bits 4, 5: masked mute-start / mute-done interrupt status |
| `0x46e98`, `0x46eaa` | `AUD+0x24` bits 0, 1: interrupt clear |
| `0x46ebc`, `0x46ecc` | `AUD+0x28` bits 0, 1: interrupt enable |

### Stock audio power-on order (ps.bin state machine at `0x77a34`)

| Step | Routine | Writes (confirmed by running it in `vendor_audio_trace.py`) |
|---|---|---|
| at audio init | `0x33c6c(1)` | `0x8b0001c4 \|= 0x600` (gates AUD: without it every AUD register reads 0, confirmed on the phone) |
| 1. clocks | `0x33d78(1)` | `0x8b0010a8 = 1 << 28` (APB enable, set alias), ADI `0x8200140c \|= 1` |
| 2. reset pulse, then 5 ms | `0x33cf2` | `0x8b001068 = 1 << 21`, ADI `0x82001414 \|= 0x40`, short delay, `0x8b002068 = 1 << 21`, ADI `0x82001414 &= !0x40` |
| 3. codec on, then 5 ms | `0x33c96(1)` | `0x46cdc(1)` (AUD), then analog open `0x487d0(1)` |

### Stock VBC driver (ps.bin `0x8cdf8..0x8d2a4`)

**The datasheet is wrong about where the VBC controls are on this chip.** The bits it places in `0x8b00_0044` are in `0x8b00_01c4`:

| Register / bits | Meaning | Stock routine |
|---|---|---|
| `0x8b0001c4` bit 2 | VBC on | `0x8d266` |
| `0x8b0001c4` bits 6, 5 | DAC0, DAC1 clocks | `0x8cdf8(on, channels)` |
| `0x8b0001c4` bits 4, 3 | ADC0, ADC1 clocks | `0x8ce42(on, channels)` |
| `0x8b0001c4` bit 8 | ARM owns the VBC. Must stay set, also while playing: with it clear VBC registers read 0 and drop writes | `0x8d01a` |
| `0x8b0001c4` bits 10, 9 | AUD digital codec gate | `0x33c6c` |
| `0x8d2000b8[1:0] = 2`, `0x8d2000bc[2:0] = 2`, `0x8b0002d8` bit 18 | VBC clock source and enable | `0x8cfc2` |
| `0x8b000068` bit 18 (set `+0x1000`, clear `+0x2000`) | VBC soft reset | `0x8d004` |

Buffer fill (`0x8cf5c`): set `01c4` bits 8, 6, 5; `VBC+0x18 = RAMSW_EN`; `VBC+0x10 = 0x9f00`; write 160 samples to `VBC+0` and `VBC+4`
for each value of `VBC+0x18` bit 9 (1, then 0); clear `+0x18`; `VBC+0x10 = 0x9f9f`. Start (bit 8 still set): `VBC+0x18` bit 15. DMA mode: bits 14, 13.

Analog outputs on top of open + play: `Aud_ana+0x1c |= 0x3823`, `Aud_ana+0x20 |= 0x1084` (`0x33cc0(1,8)`, `0x33dce(0)`, `0x33db2(0)`).

Stock also accesses the VBC from the ARM
over APB (FM init at ps.bin `0x21070` writes `VBIISSEL`, `0x8200303c`).

Trace any of these without a phone:

    ~/gigos/venv_emu/bin/python tools/vendor_audio_trace.py ~/gigos/flash_kit/backup_phone.bin ~/gigos/unpacked 0x33c96:1 0x46ce4:1,8

> Correction (2026-12-17): earlier notes here attributed the `+0x10` / `+0x14` writes to the VBC. That came from the tracer
> overriding `0x042ce808` with `0x82003000`. They are AUD writes, and the "playback needs the DSP" theory built on top is dropped.

### Stock analog-codec driver (ps.bin `0x47000..0x4a000`)

Register helper `0x48288(set, reg, mask)`; `B = 0x82001380` is `Aud_ana`. `0x4852c` is init (clock-ready bits 12/10 of `B+0x54`),
`0x485ee` is power-up (ready bits 4/3), `0x48af4` is playback start. `audiolab` keys 3 and 4 replicate them, and on the phone they
bring `Aud_ana` to the vendor state (`380:ba00 384:840c 388:1200 390:380d 39c:029c 3cc:8589 3d0:1180 3d4:f7be`).

### State of on-phone experiments

* Analog codec: works (above).
* VBC: with our earlier attempts, `0x820031c0` read 0 (reset `0x4444`) and VBC writes did not stick, with `arm_vb_acc` set and
  various clock-enable combinations. No tone heard.
* 2026-12-17, stock AUD register sequence + analog + `arm_vb_acc` + stock APB/AHB enables, **without** the reset pulse and without
  `0x8b0001c4`: no hang; every AUD register read 0 (including non-zero reset values) and the VBC stayed dead.
* 2026-12-17, "AUD test 2": **AUD answers as soon as `0x8b0001c4 |= 0x600` is set** (the reset pulse alone does nothing), with all
  datasheet reset values. The VBC stayed dead: none of its enables in `01c4` had been set yet.
* 2026-12-17, "AUD test 3": **AUD and VBC both answer**, analog ready (`3d4 = f7be`). No sound: the test cleared `01c4` bit 8 before
  writing `VBENABLE`.
* 2026-12-17, "AUD test 4": **the VBC plays** (`VBC+0x18 = 8000`, `VBDACNT` moves) but the speaker is silent. The test lacked
  stock's writes to the digital side of the analog die: `0x820012b8 |= 0x1f` (vendor `0x484fe`) and `0x820012b0 |= 0x14`
  (vendor `0x4889a(1, 8)`), plus the gain fields `B+0x18[5:0] = 0x12` and `B+0x24[11:8] = 0xf`.
* 2026-12-17, "AUD test 5": all of the above read back (`12b0 = 16`, `12b8 = 1f`, `B+0x18 = 52`), still silent.
* Logical GPIO 30 (no pin on this board, calls `0x202cf` -> `0x48c80(1)`) only sets the output drivers, `B+0x1c` bits 13 and 0.
  **The speaker PA has a separate enable**, vendor `0x48d6c(on)`, which the tracer hides because it is gated on a RAM flag.
  It has two modes, chosen at boot by ADC channel 6 (vendor `0x486f6`):
  * state 3: `B+0x28` bit 11 = 0, bit 6 = 1; enable `B+0x00 |= 0x580`, `B+0x20 |= 2`
  * state 4: `B+0x28` bit 11 = 1, bit 6 = 0; enable `B+0x20 |= 1`
  * both: `B+0x28` bit 10 = 0, pulse `B+0x14` bit 10 before enabling
* 2026-12-17, "AUD test 6" (PA on first, beeps in state 3 "A", then state 4 "B"): bits landed in both, silent, no pop.
* Output mixers are per device, both in `B+0x20`: **headphones** are bits 2 and 7 (vendor `0x488f0`, reached from `0x33db2(0)`),
  the **loudspeaker** is bits 5 and 11 (vendor `0x48ca2(1, 8)`, called next to the speaker driver enable `0x48ca0(1)`).
  Tests up to 6 only had the headphone mixer on, so the PA had no input.
* 2026-12-17, "AUD test 7" (test 6 plus `B+0x20 |= 0x820`): **one click from the speaker**, no tone. PA, mixer and speaker work.
* 2026-12-17, "AUD test 8" (tone injected at `DAC_SDM_DC` and tone from the VBC, each in both PA states): click only when PA
  **state 4** came on, so that is this phone's PA (`B+0x20` bit 0). No tone from either source; `DAC_FIFO_STS` pointers move.
* Stock's playback state machine (`0x77f1a`) sets `B+0x10` bits 8 and 7 (vendor `0x488ca(1)`, `0x48864(1)`: DAC L/R power) right
  before the state that enables the DAC. No test so far had them set.
* 2026-12-17, "AUD test 9" (test 8 plus `B+0x10 |= 0x180`, PA state 4 only): silent.
* Running all of stock's turn-on functions in the tracer and diffing the final state against test 9 leaves two differences:
  `B+0x20` bits 9 and 8 (third output mixer, vendor `0x48bd0(1)`), and the output volume fields, which stock loads from runtime
  settings (vendor `0x46f44`) and we had never set, apart from writing 15 (stock's headphone mute value) into one of them:

  | Field | Bits | Vendor setter |
  |---|---|---|
  | 2-bit gain | `B+0x24[13:12]` | `0x484b2` |
  | 4-bit gain, muted with 15 | `B+0x24[11:8]` | `0x484d8` |
  | 4-bit gain L, R | `B+0x24[7:4]`, `B+0x24[3:0]` | `0x48bf2` |
  | 3-bit gain | `B+0x18[8:6]` | `0x48eb8` |

* 2026-12-17, "AUD test 10" (mixer bits added, beep at each of the 16 volume levels): a short click at each level. First logged
  as sound, but writing the analog gain fields clicks by itself (see test 14): **no sample from any source has been heard yet.**
* 2026-12-17, "AUD test 11": silent apart from the PA click, both by restarting the VBC and by refilling on `VBDACNT` wraps (volume
  fields were set to `0x1444` / 0, a combination not heard before). Refill counter: 1799 wraps in 3 s with `DAC_FS_MODE` written
  as 3 (32 kHz), where 600 are expected. That is the rate of 96 kHz (mode 0, the reset value): unexplained.
* 2026-12-17, "AUD test 12": silent at every volume tried and both feeding methods. `DAC_FS_MODE` works (96k measured 95360 Hz).
  AUD `00=0005 08=0780 0c=83f0`, VBC `44=1818 48=007f`.
* The stock firmware boots in `sc6531efm` and runs its whole audio bring-up and a playback ~10.3 s in, so its register writes can
  be traced (`MMIO=`, and `WATCH=a532` for ADI). It plays with `DAHPCTL = 0xd7f`: **bit 8 (`Wid_sel`, 24-bit output) set**, IIR on
  with the datasheet's pass-through coefficients, ALC on. Bit 8 resets to 0 (16-bit) and none of tests 1-12 set it, while AUD
  `IIS_CTL` resets to a 24-bit input: 16-bit words into it would be ~48 dB down.
* 2026-12-17, "AUD test 13": silent with `DAHPCTL` 0x17f, stock 0xd7f and 0x7f. 24-bit output alone is not the fix.
* Caveat on the stock traces: `sc6531efm` reads as "headset inserted", so the playback ~10.3 s in is the headphone path (no PA
  enable). Headset detect is bit 1 of `EIC_DBNC_DATA` (0x8a001000); with it set the icon goes away, but the backup's profile is
  silent and the UI gets stuck on "Chip Test", so no stock speaker playback has been traced yet.
* **Next:** `audiolab` key `0` ("AUD test 14") bisects the chain by ear: 1 PA toggled, 2 `DAC_SDM_DC` (0x8a002038/3c) toggled at
  500 Hz, 3 `DAC_SDM_TEST` bits (0x8a002014) toggled at 500 Hz, 4 VBC beep. UP/DOWN sweeps the die-link clock inversions
  (`AUDIO_CTRL0` 0x82001548 bits 4:0) in 2-3 and the IIS port selects in 4.

### Plan

1. Key `0` result: does it beep, and does `VBDACNT` move while it plays.
2. Tone by CPU writes to both VBC FIFOs, low volume (proves routing and the speaker amplifier).
3. DMA driver for requests 15/16; try polled completion before writing an INTC driver.
4. `Platform::audio_*` for the SC6531E with a resampler to the DAC rate (nokia105-emu measured 32 kHz on its phone).

## In-RTOS capture hook (`audiohook`) — EXPERIMENTAL, untested on hardware

**Removed 2026-12-24** together with its takeover test below: sound works without it. The last version is in commit
`969030a`. The camera and battery ADC captures of the same crate stay (`stockhook`).

Goal: see which registers the *stock* firmware has set when it plays a sound, in particular whatever un-gates the
VBC, which `audiolab` could not find.

How it works (`vendor/ergo/e281-hook`, `tools/mkapp/src/flash.rs::patch_adi_hook`):

- The stock firmware boots untouched. Only the vendor ADI-write routine at `0xa532` (10 bytes) is replaced by a
  jump to a stub in the free flash gap `0x3a38a0..0x3a8000`.
- The stub replays the displaced instructions. When the write is `0x820013d4 <- value with bit 9 set` (the vendor
  playback-start in Aud_ana) it jumps to the hook image, otherwise it continues the vendor routine unchanged.
- The hook image stops the analog watchdog, reads all audio/global registers (`dump.rs`, read-only), brings up the
  LCD and shows the non-zero ones. UP/DOWN scroll.

Use:

1. `make flash-audiohook` → `build/flash_audiohook.bin` (needs `STOCK_FLASH=$HOME/gigos/flash_kit/backup_phone.bin`).
2. Flash it with the usual USB flow, boot, let the phone start normally, then trigger a sound (alarm, ringtone
   preview, key tone).
3. Photograph the frozen screen (scroll with UP/DOWN). For comparison photograph `audiolab` key `6` ("dump")
   which prints our own state in the same layout.

Unknowns: the vendor MMU may not map/execute the gap (prefetch abort), the LCD may need other state, and the
trigger may never fire. Failure shows up as a hang or reset; the phone stays recoverable with boot key + USB
flashing (full backup: `~/gigos/flash_kit/backup_phone.bin`). Nothing but 10 bytes at `0xa532` and the 0xFF gap
is modified (checked by `tools/mkapp/tests/adi_hook.rs`).

## Takeover test (`audiohook`, feature `takeover`)

"AUD test 14" result (2026-12-17): none of the four tones audible, including the AUD DC and test-output toggles; changing the
analog volume clicks. So gain stage to speaker is live and the break is at or before the analog DAC, or in how we feed it.

`make flash-audiohook-takeover STOCK_FLASH=...` builds stock + a hook that lets stock set up and play a sound on the speaker,
takes over at the moment stock clears the PA enable (`B+0x20` bit 0), and plays our VBC square wave without initialising
anything (only VBC gain/IIR set to bypass and AUD soft mute cleared). It splits the problem:

- beep audible: our sample path is fine, we are missing some init; diff the on-screen dump against `audiolab` key 6.
- beep silent: init is not the problem, the way we feed samples is (stock uses DMA).

`HOOK_FEATURE=takeover-emu` is the same hook triggering on `B+0x20` bit 12, for `sc6531efm`, which plays through headphones.
Verified there end to end; the `takeover` image boots identically to stock in the emulator.

The takeover image did not take over on the phone (cause unknown).

## Test 15: stock's boot-time setup

All tests so far run on a chip stock never initialised. Diffing every register write of stock (boot to playback) against
`audiolab` shows groups we never touch: DCXO LDO voltage and related analog globals, clock source selects `0x8d200038..88`,
`APB_MCU_CTL0` memory switch `0x8b0001a0` and neighbours, AHB enable bit 1, pin and GPIO setup. `audiolab` key `0` now plays an
alternating tone (1 s VBC, 1 s `DAC_SDM_DC`) and replays one more group on each press of RIGHT.

**Result (2026-12-17): first sound.** Silent at groups 0 and 1, beeping from group 2 (oscillator supply) on, and on re-runs
(the analog die keeps its registers). Prime suspect: `LDO_DCXO_REG1` (`0x82001478`), reset 0x3c, ramped by stock to 0x4b.
The analog volume fields had no audible effect (beep was at full loudness).

## Test 16: confirm

`audiolab` key `0`: 1 VBC beep, 2 `DAC_SDM_DC` beep, 3 VBC beep with `0x82001478` back at 0x3c, 4 five notes from the VBC.
LEFT changes the digital amplitude.

Result (2026-12-17): 1 beeps, 2 beeps (very loud), 3 still beeps, 4 changes pitch, digital amplitude works. So the VBC sample path
works. Putting `0x82001478` back to 0x3c afterwards does not silence it: either it only matters at start-up, or the fix is one of
the other writes in that group (`0x82001534`, `0x8200151c`, `0x820014c4`). Not narrowed down; the driver applies all of them.

## Test 17: DMA

`audiolab` key `0`: 32000 samples in RAM fed to the VBC by DMA (channel ids 4/3 = `0x201010c0`/`0x20101080`, requests 11/12, as
stock). 1: hardware address wrap (ring buffer, no CPU). 2: one block as stock programs it, re-armed on the block-done flag.
Shows the measured consumption rate and the osc supply value found at start (`3c` = cold chip).

## Test 17 result and the driver

Result on the phone:

- The power-on sequence works from a cold boot (oscillator supply read 0x3c before it).
- DMA ring (address wrap): not supported by these channels, CFG reads 0x00100001 (wrap error), nothing is consumed.
- DMA blocks: play fine. 66 re-arms without trouble, **95920 samples/s**: the DAC runs at 96 kHz even though rate mode 3
  (32 kHz in the datasheet) is written to AUD+0x0c. Why the mode has no effect is not known; the driver does not depend
  on it and resamples to 96 kHz.

The driver is `os/platform/sc6531/src/audio.rs`, behind `Platform::audio_*`. Two buffers: each write builds the other one
from the unplayed rest plus the new samples and moves both DMA channels over. Checked before the first flash by running
NES + Zelda in an emulator patched to model the two DMA channels (music streams continuously), and by diffing its
analog-die writes against the test 17 build. Moving a channel to a new buffer *while it is running* is the one operation
test 17 did not do on hardware.
