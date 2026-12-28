# Audio on the SC6531E (Ergo E281)

## Overview & Boundaries

The ARM plays app PCM without the DSP: [`audio.rs`](../../os/platform/sc6531/src/audio.rs) (Rust `no_std`) feeds DMA → VBC → AUD → analog codec, and the amplifier is inside the chip. Apps reach it through the `SysApi` C ABI ([`sysapi.rs`](../../os/abi/src/sysapi.rs)), the kernel [shims](../../os/kernel/src/shims.rs) and the [`Platform`](../../os/hal/src/lib.rs) trait. In a phone call the DSP owns the VBC and `audio_open` fails.

```mermaid
flowchart LR
    app["app"] -->|"SysApi"| kernel["kernel shims"]
    kernel -->|"Platform::audio_*"| queue["queue in PSRAM"]
    queue --> dma["DMA"] --> vbc["VBC"] --> aud["AUD"] --> ana["analog die (ADI)"] --> spk["speaker"]
    mic["microphone"] --> ana
    fm["FM receiver"] -->|"side tone, no DMA"| vbc
    dsp["GSM DSP"] <-->|"calls only"| vbc
```

| Source | Owns |
|---|---|
| [`audio.rs`](../../os/platform/sc6531/src/audio.rs) | Power-up, amplifier, playback queue |
| [`audio/mic.rs`](../../os/platform/sc6531/src/audio/mic.rs) | Microphone recording |
| [`audio/fm.rs`](../../os/platform/sc6531/src/audio/fm.rs) | FM sound path, the shared recording DMA (`record`) |
| [`audio/voice.rs`](../../os/platform/sc6531/src/audio/voice.rs) | Call audio, handing the VBC to the DSP and back |

## Memory Map, ABI & Hardware Invariants

### App ABI contracts

- One stream, mono signed 16-bit PCM. The app pushes; nothing blocks, and there are no callbacks.
- `AUDIO_RATES`: 8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000 Hz. `MIC_RATES`: 8000, 12000, 16000, 24000, 32000, 48000 Hz.
- The calls were appended to `SysApi`. Raw users must check `SysApi::size`; the [SDK](../../os/sdk/src/lib.rs) does it and falls back to silence.

| Call | Contract that is easy to miss |
|---|---|
| `audio_open` | Drops queued samples, closes FM. Failure is normal: carry on without sound. |
| `audio_write` | Takes `0..=count` samples; the rest is the caller's to retry or drop. Raw call: -1 for an odd pointer. |
| `audio_volume` | 0–255, relative to the system volume. Reset to 255 when an app returns. |
| `system_volume` | 0–`VOLUME_MAX` (8), shared by PCM, radio and Bluetooth. `None` on an older OS. |
| `audio_close` | Cuts off what is still queued. The loader also calls it when an app returns. |
| `mic_open`, `mic_read` | Need the `microphone` permission. Recording stops playback, and playback ends the recording. `mic_read` needs room for at least 512 samples. |

App rules: write chunks of a few hundred samples, keep up with real time, remove DC, and start and end near zero.

A new backend must accept every rate in `AUDIO_RATES`, never block in `audio_write`, keep draining without further calls, and allow `audio_close` when nothing is open.

### Blocks

| Block | Base | Access |
|---|---|---|
| DMA | `0x2010_0000`, channel at `0x2010_1000 + (id - 1) * 0x40` | MMIO |
| VBC | `0x8200_3000` | MMIO |
| AUD, digital codec | `0x8a00_2000` | MMIO |
| Aud_dig | `0x8200_1280` | ADI, 16-bit |
| Aud_ana, called `B` below | `0x8200_1380` | ADI, 16-bit |

ADI registers need `hw::adi_read` / `hw::adi_write`. Global registers at `0x8b00_0xxx` have aliases: `+0x1000` sets bits, `+0x2000` clears them.

### Clocks, gates and resets

| Register | Bits | Meaning |
|---|---|---|
| `0x8b00_01c4` | 10, 9 | AUD gate. Clear: every AUD register reads 0. |
| | 8 | VBC access. Clear: VBC reads 0 and drops writes. Stays set in calls too. |
| | 6, 5 / 4, 3 | DAC0, DAC1 / ADC0, ADC1 clocks |
| | 2 | ARM owns the VBC. Clear: the DSP does. |
| `0x8d20_00b8[1:0]`, `0x8d20_00bc[2:0]` | 2, 2 | VBC clock source, divider |
| `0x8b00_02d8` | 18 | VBC clock enable |
| `0x8b00_0068` | 18 / 21 | Soft reset of VBC / AUD |
| ADI `0x8200_1414` | 6 | Audio interface reset, pulsed together with the AUD reset |

The datasheet puts the VBC controls at `0x8b00_0044`; stock and the phone use `0x8b00_01c4`.

### VBC

| Offset | Value | Meaning |
|---|---|---|
| `+0x00`, `+0x04` | DMA destination | DAC FIFOs, 16-bit writes |
| `+0x10` | `0x9f9f` | Two 160-sample halves |
| `+0x18` | `0x6000`, then `0xe000` | Bits 14:13 DMA requests, bit 15 enable. Bit 11 ADC DMA, bit 10 CPU access to the buffers, bit 9 buffer half. |
| `+0x3c[1:0]`, `+0x40` | 1, `0b0101` | FM: input select, side tone added to the DAC |
| `+0x44` | `0x1818` | Digital gain; `0xa0a0` is +6 dB |
| `+0x48` | `0x017f` | Filter bypassed, 24-bit output. This stage then amplifies 4×, so full volume is a quarter of the 16-bit range. |
| `+0x78`, `+0x7c` | `0x18` = 0 dB | Side tone gain (FM volume), behind the DAC gain |

### AUD

| Offset | Value | Meaning |
|---|---|---|
| `+0x00` | 5, `\|= 0xa` | DAC L/R, ADC L/R enable |
| `+0x0c` | low nibble 3 | DAC rate code. Bits 15, 14: mute enable, soft mute. |
| `+0x10`, `+0x14` | `0x100`, 8 | Codec control, as stock |
| `+0x18` | low nibble = rate / 4000 | ADC rate |
| `+0x38`, `+0x3c` | `0x9999`, 1 | `DAC_SDM_DC`. **Never toggle it:** it bypasses the volume and is extremely loud. |

### Analog codec

| Register | Bits | Meaning |
|---|---|---|
| `0x8200_12b0` / `0x8200_12b8` | 4, 2 / 4:0 | DAC L/R / interface on |
| `B+0x10` | 8, 7 | DAC L/R power, before the DAC enables |
| `B+0x14` | 10 | Pulsed before the amplifier goes on |
| `B+0x24` | 7:4, 3:0 / 11:8 / 13:12 | Analog gain L, R: 0 loudest, 2 to 10 falling, 11 to 14 as loud as 1, 15 mute (GSM E-154) / gain that stock mutes with 15 / the loudspeaker's gain: 0, +2.7, +4.2, +7 dB (measured 2026-12-27 with a 1 kHz tone and a computer's microphone, two passes within 1 dB; 7:0, 11:8 and `B+0x18` 8:6 do nothing there). Every write clicks, so volume is done in software. |
| `B+0x18` | 8:6 | 3-bit gain; the microphone PGA while recording |
| `B+0x1c` | `0x3823` | DAC enables, output drivers |
| `B+0x20` | 0 / 1 | Amplifier B (E281) / amplifier A |
| | 11, 5 | Loudspeaker mixer |
| | 9, 8 | Headphone mixer, left and right; calls with a headset plugged in |
| | 7, 2 | Earpiece mixer; calls and the radio |
| `B+0x28` | 11, 10, 6 | Amplifier mode: 1, 0, 0 for B; 0, 0, 1 for A |
| `B+0x54` | 12, 10 / 4, 3 | Ready: calibration / DAC power-up |

There is no amplifier GPIO. Why the driver fixes amplifier B: [HW_RESEARCH.md](HW_RESEARCH.all.md#speaker-amplifier).

### DMA

| Sink | Channel id | Base | Request map |
|---|---|---|---|
| DAC FIFO 0 | 4 | `0x2010_10c0` | `0x2010_2028` |
| DAC FIFO 1 | 3 | `0x2010_1080` | `0x2010_202c` |
| ADC (recording) | 5 | `0x2010_1100` | `0x2010_2020` |

- Channels play linear blocks only. Address wrap ends in `CFG = 0x0010_0001`, so there is no ring buffer.
- DMA reads PSRAM behind the write-back cache: call `cpu::clean_dcache` before a transfer.
- `SRC` advances while running and serves as the play position. `INT` bit 9 is block done and can be polled.

## Execution Flow

**First open after boot** (`power_on`):

1. APB clock, MODULE_EN0, ARM_CLK_EN0, then the AUD gate.
2. Pulse the AUD reset and wait 5 ms.
3. VBC clock and enable. If `VBC+0x10` does not keep a write, pulse the VBC reset.
4. `codec_on` (below).
5. Boot-time analog writes. **Without them everything reads back correctly and there is no sound:**

| ADI register | Operation |
|---|---|
| `0x8200_1408`, `0x8200_140c`, `0x8200_1410` | `\|= 0xbf`, `\|= 0xe7`, `\|= 0xe` |
| `0x8200_1534`, `0x8200_151c`, `0x8200_14c4` | `= 0x132`, `= 0x20`, `= 0x4000` |
| `0x8200_1478` (oscillator supply) | step to `0x4b`, 2 ms per step |

The analog die keeps these across firmware restarts. Test any init change from a cold start.

**Every open** (`codec_on`): AUD reset → VBC on → analog open and calibration → routing and DAC power-up → DAC, driver and mixer enables → AUD and VBC registers. The amplifier goes on last.

**Playback** (`write` → `push`):

1. Collect samples in a 2,048-sample stage. Push after 64 ms of data or waiting, when the stage is full, or with under 60 ms left to play.
2. Copy the unplayed rest into the other buffer, append the new samples resampled to 96 kHz, add a silent tail, clean the cache.
3. Pause both channels, wait until each has finished its fragment (`CHN_PAUSE`, bit 16), then restart each at its own position in the new buffer (`halt`). Switched off within a fragment, one of them now and then stood still: the queue looked full and there was a gap of 30 ms or more, up to 4 in 5 s in Tiny Kingdoms; none since (phone, 2026-12-27, console command 24).

- The queue holds 150 ms. The first push, and each one after an underrun, begins with 50 ms of silence.
- No interrupt is wired: collected samples move only when the app calls `audio_write` or `audio_space`.

**Close**: amplifier off, `VBC+0x18 = 0`, both channels stopped. The codec stays powered.

**Recording**: analog outputs stay off. The first 125 ms are dropped while DC settles, then a low-cut filter follows. `gain` 0–255 selects PGA step 0–7.

**Call**: zero both VBC halves, clear `VBC+0x18` bits 15:11, then clear `0x8b00_01c4` bit 2 with bit 8 still set. Afterwards the VBC is reset and the full power-up runs again at once, so no DSP setting stays.

## Vendor Firmware Evidence

Addresses are the values printed in the [PS](../../vendor/ergo/e281/re/ps.S) and [init](../../vendor/ergo/e281/re/init_042ca4e8.S) listings. Base pointers: AUD at init `0x042ce808`, Aud_ana at `0x042ce818`, Aud_dig at `0x042ce81c`.

| Vendor address / symbol | What stock does | Effect on our code |
|---|---|---|
| PS `0x00077a34` | Start-up state machine: `0x33d78(1)` → `0x33cf2` → `0x33ce8`, `0x479d2`, `0x33c96(1)` | Order in `power_on` |
| PS `0x00033c6c` | Sets `0x8b0001c4` bits 10:9 | AUD gate in `power_on` |
| PS `0x00033d78` | `0x8b0010a8 = 1 << 28`, `0x8200140c \|= 1` | Clocks in `power_on` |
| PS `0x00033cf2` | Pulses bit 21 at `0x8b001068`/`0x8b002068` with `0x82001414` bit 6 | `stock_aud_reset` |
| PS `0x00046cdc`, `0x00046ce4` | AUD `+0x10 = 0x100`, `+0x14 = 8`; `+0x38 = 0x9999`, `+0x3c = 1`, DAC enables | AUD writes in `codec_on` |
| PS `0x00046dec`, `0x00046d58` | DAC rate code in `+0x0c[3:0]`: 10 = 8 kHz, 9 = 9.6, 8 = 11.025, 7 = 12, 6 = 16, 5 = 22.05 | Rate code; call audio uses 10 |
| PS `0x00046d3a` | Writes the low nibble of AUD `+0x18` | ADC rate in `mic.rs` |
| PS `0x0008cfc2` | `0x8d2000b8[1:0] = 2`, `0x8d2000bc[2:0] = 2`, clock bit 18, `0x8b0001c4` bit 2 | `stock_vbc_on` |
| PS `0x0008cdf8`, `0x0008ce42` | `0x8b0001c4` bits 6, 5 and bits 4, 3 | DAC and ADC clocks |
| PS `0x0008cf5c` | Sets `0x8b0001c4` bit 8, then writes 160 zeros into each half through `VBC+0x18` bits 10 and 9 | Buffer clearing in `voice.rs` |
| PS `0x0008d004` | Pulses bit 18 at `0x8b001068`/`0x8b002068` | VBC reset in `power_on` |
| PS `0x00021070`, `0x0008d090` | `VBC+0x3c[1:0] = 1`; two-bit fields of `VBC+0x40` | Side tone path in `audio/fm.rs` |
| PS `0x000893be`–`0x00089416`, `0x00089110` | Writes channel ids to `0x20102000` `+0x2c`, `+0x28`, `+0x24`, `+0x20` | Request map of the `DMA` table and `record` |
| PS `0x0004852c`, table `0x0009aff4` | Loads 18 defaults, writes `0x6006`/`0xe006`, waits for `B+0x54` bits 12 and 10 | `stock_init`; `ANA_DEFAULT` matches all 18 |
| PS `0x000485ee` | DAC power-up, waits for `B+0x54` bits 4 and 3 | `stock_power_up` |
| PS `0x000487d0`, `0x00048962`, `0x00048af4` | Open, routing (`B+0x3c`/`+0x40`), playback start | `stock_open`, `route_config`, `stock_play` |
| PS `0x000484fe`, `0x0004889a` | `0x820012b8 \|= 0x1f`; `0x820012b0` bits 4 and 2 | Aud_dig writes in `codec_on` |
| PS `0x00077f1a` → `0x000488ca`, `0x00048864` | `B+0x10` bits 8 and 7, before the DAC enable | `0x180` in `codec_on` |
| PS `0x00048ca2`, `0x00048bd0`, `0x000488f0` | `B+0x20`: loudspeaker 11, 5; headphones 9, 8; earpiece 7, 2. Table PS `0x000a4c20`: mask 0x20 (Handsfree) → `0x784e8`, 0x10 (Headset) → `0x7829c`, 0x40 (Handset) → `0x78b3c` | `SPEAKER_MIX`, `voice.rs` (`HEADSET`, `EAR`), `audio/fm.rs` |
| PS `0x00048bf2`, `0x000484d8`, `0x000484b2`, `0x00048eb8` | Setters of `B+0x24` 7:0, 11:8, 13:12 and `B+0x18` 8:6 | `T_GAIN`, `apply_tune_analog` |
| PS `0x00048d6c`, `0x00048e96` | Amplifier enable, after a pulse of `B+0x14` bit 10 | `speaker` |
| PS `0x00048ce4` | Microphone: ADC clocks at Aud_dig `+0x30`, `B+0x14` bits 15 and 14 | `mic.rs` |
| PS `0x0002ef80`, `0x00031e1e` | `0x82001534`: sets bit 8; sets the low byte to `0x32` | `0x132` in `power_on` |
| PS `0x00030712` | `0x820014c4`: sets bit 14 | `0x4000` in `power_on` |
| init `0x042ce5fc` | Power-table row `0x2e`: register `0x82001478`, value `0x3c`, mask `0xff` | Start value of the oscillator supply ramp |

`[UNVERIFIED_DISASM]`: no literal in the listings for the ramp target `0x4b`, `0x82001410`, `0xd7ebcfde` and `0x0009d3d7`; `0x8200151c` is used, but the value `0x20` was not found. The code writes them.

## Measurements

Taken on one E281. Raw captures are not in the repository.

- The DAC consumes 95,920 samples/s although rate code 3 (32 kHz in the datasheet) is written, so the driver resamples to 96 kHz.
- Lowering `0x82001478` back to `0x3c` after start-up does not silence the DAC.
- Microphone noise in a quiet room at 16 kHz (rms, 16-bit): 0.6 at PGA step 0, 2.9 at 4, 5.9 at 5, 18 at 6 and 7.
- Loudspeaker buzz: see [HW_RESEARCH.md](HW_RESEARCH.all.md#speaker-buzz).

## Build & Tooling

**Protect the speaker:** begin every experiment at a few hundred out of 32,767. Loud test tones are the likely cause of the development phone's damaged speaker.

| Tool | Use |
|---|---|
| Settings > Audio test | Live tuning of amplifier, gains, DAC mode, collect time and DMA priority |
| Settings > Audio test > Sweep | Plays the 25 settings of `STEPS` in [`sweep.rs`](../../os/shell/src/sweep.rs), 3.7 s each |
| [`tools/audio_sweep.py`](../../tools/audio_sweep.py) `gen out.wav`, `analyze rec.wav` | Ideal sweep; per-step level, distortion and clipping of a recording. Its `STEPS` must equal those in `sweep.rs`. Record by cable from the headset jack. |
| [`tools/vendor_audio_trace.py`](../../tools/vendor_audio_trace.py) `FLASH.bin UNPACKED_DIR 0x33c96:1` | Runs one stock routine offline and prints its register writes |

| Symptom | Look at |
|---|---|
| All AUD registers read 0 | `0x8b00_01c4` bits 10:9 |
| VBC reads 0 or ignores writes | `0x8b00_01c4` bits 8 and 2, VBC clock |
| Click on open, then silence, registers look right | Boot-time analog writes |
| No click at all | Amplifier: `B+0x20` bit 0, `B+0x28`; Tests > Loudspeaker |
| Click but no tone | `B+0x20` bits 11, 5; `B+0x10` bits 8, 7; Aud_dig enables |
| DMA consumes nothing | `CFG` for an error code, AHB enable, request map |
| Old or garbage samples | Missing `clean_dcache` |

## Open Hypotheses / TODO

- Why the DAC runs at 96 kHz with rate code 3 is unknown.
- Which boot-time analog write enables sound is not isolated; the oscillator supply is the suspect.
- Moving DMA channels to a new buffer while they run was heard only on a damaged speaker. Repeat on a good one.
- Headset detection: analog EIC input 21 high is taken as plugged (`headset_plugged`), but the polarity is not confirmed on a phone.
- A headset switches the loudspeaker off (`set_way`): written 2026-12-27, not tried with a headset.
- The codec stays powered after `audio_close`; the battery cost is not measured.
- The resampler has no low-pass filter, and `rate << 16` overflows above 65,535 Hz, which `AUDIO_RATES` does not reach.
