# Audio API

How sound works on the SC6531E, and the audio API the OS gives to apps.

Part 1 is for app authors, part 2 for whoever touches the driver.

The history of how this was found is in [AUDIO_LOG.md](AUDIO_LOG.md).

**Status:** speaker playback works, microphone and FM work too. A headphone mode and call audio are not implemented.

- [1. OS Audio API](#1-os-audio-api)
- [2. Chip audio subsystem](#2-chip-audio-subsystem)
- [3. Debugging](#3-debugging)
- [4. Known issues and open questions](#4-known-issues-and-open-questions)

# 1. OS Audio API

## Model

- One output stream, **mono, signed 16-bit PCM**.
- **Push** model: the app writes samples into a bounded queue whenever it likes. No callbacks, no threads.
- **Nothing blocks.** A full queue accepts fewer samples; an empty queue plays silence.

## Layers

```mermaid
flowchart TD
    app["<b>app</b><br/>sc_sdk::Sys::audio_*<br/><i>os/sdk/src/lib.rs</i>"]
    kernel["<b>kernel shims</b><br/>validates rate and pointer<br/><i>os/kernel/src/shims.rs</i>"]

    subgraph backend ["backend"]
        sc6531e["<b>SC6531E</b><br/>soc_sc6531e::audio<br/><i>os/platform/sc6531/src/audio.rs</i>"]
        sim["<b>simulator</b><br/>SimPlatform<br/><i>tools/sim/src/lib.rs</i>"]
    end

    app -->|"SysApi function table (C ABI)<br/><i>os/abi/src/sysapi.rs</i>"| kernel
    kernel -->|"sc_hal::Platform::audio_*<br/><i>os/hal/src/lib.rs</i>"| sc6531e
    kernel -->|"sc_hal::Platform::audio_*<br/><i>os/hal/src/lib.rs</i>"| sim
```

## Calls

| SDK (`Sys`) | `SysApi` (raw ABI) | Semantics |
|---|---|---|
| `has_audio() -> bool` | check `SysApi::size` | The OS has the audio calls. Says nothing about hardware. |
| `audio_open(rate_hz) -> bool` | `audio_open(ctx, rate_hz) -> i32` (0 ok, <0 error) | Start output. Fails on a rate not in `AUDIO_RATES` or a board without audio. Re-opening drops queued samples. |
| `audio_write(&[i16]) -> usize` | `audio_write(ctx, pcm, count) -> i32` | Queue samples; returns how many were taken, `0..=count`. The rest is the app's to retry or drop. The raw call returns -1 for a misaligned pointer. |
| `audio_space() -> usize` | `audio_space(ctx) -> i32` | How many samples (at the opened rate) fit now. 0 if not open. |
| `audio_volume(u8)` | `audio_volume(ctx, volume)` | 0 = mute, 255 = as loud as the system volume allows. Back to 255 when an app returns. |
| `system_volume(i32) -> Option<u8>` | `system_volume(ctx, change) -> i32` | Move the phone's volume (0..=`VOLUME_MAX` = 8, one per sound profile, starts at 4) by `change` steps and return it; 0 only reads. PCM, the radio and Bluetooth follow it. `None`: an older OS. |
| `audio_close()` | `audio_close(ctx)` | Stop and drop the queue. Safe if not open. The loader also calls it when an app returns. |

`AUDIO_RATES` = **8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000** Hz.

The calls were appended to `SysApi` without bumping the ABI version. The SDK wrappers check the table size, so an app built
with audio still runs (silently) on an older OS. Code using `SysApi` directly must do that check itself.

## Usage

A game loop that produces audio as it goes (this is what `apps/nes` does):

```rust
let audio = sys.audio_open(22_050);      // false: just run without sound
loop {
    let pcm = game.run_frame();          // ~368 samples per 60 Hz frame at 22050 Hz
    if audio {
        sys.audio_write(pcm);            // what doesn't fit is dropped
    }
    // draw, handle input, wait for the next frame
}
sys.audio_close();
```

A player that must not lose samples:

```rust
let mut pos = 0;
while pos < track.len() {
    pos += sys.audio_write(&track[pos..]);
    sys.poll_event(10);                  // don't spin
}
```

`audio_write` returning is not the sound having finished, and `audio_close` cuts off whatever is still queued.

## Guidelines for apps

- Treat `audio_open == false` as normal.
- Write once per frame or in chunks of a few hundred samples. On the phone every `audio_write` copies the queue and
  reprograms DMA, so sample-by-sample writes are expensive.
- Produce samples at least as fast as real time, or there will be gaps.
- Remove DC from generated audio and start/end waveforms near zero, otherwise the speaker clicks.

## Backends

| | SC6531E (phone) | Simulator |
|---|---|---|
| Queue | 150 ms | 4096 samples |
| Start-up latency | 50 ms of silence is put before the first samples, and again after an underrun; writes are collected for up to 64 ms before they are played (see below) | none |
| Resampling | linear interpolation to 96 kHz | none |
| Volume | software gain; 255 = about 1/4 of the 16-bit range, which is near full output because the VBC stage multiplies by 4 | recorded only |
| First `audio_open` after boot | slower: powers up and calibrates the codec | instant |

## Adding a backend for another board

Implement the five `audio_*` methods of `sc_hal::Platform`. They all default to "no audio". Requirements: accept every rate in
`AUDIO_RATES`, never block in `audio_write`, keep playing queued samples without further calls, and make `audio_close`
harmless when nothing is open.

# 2. Chip audio subsystem

Confidence is marked where it matters: **[phone]** observed on a real E281, **[stock]** read from or traced in the stock
firmware, **[datasheet]** from the datasheet and not independently checked. Addresses are physical.

## Signal path

```
 i16 samples in PSRAM
        |
   [ DMA ]        0x2010_0000   two channels, one per DAC side
        |
   [ VBC ]        0x8200_3000   voice-band codec interface: FIFOs DA0 (+0), DA1 (+4), filters, digital gain
        |  IIS
   [ AUD ]        0x8a00_2000   digital codec: sigma-delta DAC front end
        |  die-to-die link
 ======================== analog die, reached over ADI ========================
   [ Aud_dig ]    0x8200_1280   digital side of the analog die
        |
   [ Aud_ana ]    0x8200_1380   DACs, output mixers, gains, power amplifier
        |
     speaker                    passive; the amplifier is inside the chip
```

```mermaid
flowchart TD
    psram["<b>i16 samples in PSRAM</b>"]
    dma["<b>DMA</b><br/><code>0x2010_0000</code><br/>two channels, one per DAC side"]
    vbc["<b>VBC</b><br/><code>0x8200_3000</code><br/>voice-band codec interface:<br/>FIFOs DA0 (+0), DA1 (+4), filters, digital gain"]
    aud["<b>AUD</b><br/><code>0x8a00_2000</code><br/>digital codec: sigma-delta DAC front end"]

    subgraph analog_die ["analog die, reached over ADI"]
        aud_dig["<b>Aud_dig</b><br/><code>0x8200_1280</code><br/>digital side of the analog die"]
        aud_ana["<b>Aud_ana</b><br/><code>0x8200_1380</code><br/>DACs, output mixers, gains, power amplifier"]
    end

    speaker["<b>speaker</b><br/>passive; the amplifier is inside the chip"]

    psram --> dma
    dma --> vbc
    vbc -->|"IIS"| aud
    aud -->|"die-to-die link"| aud_dig
    aud_dig --> aud_ana
    aud_ana --> speaker
```

**The DSP is not involved** in PCM playback. It matters for phone calls, which are out of scope here.

## Register access

- DMA, VBC, AUD and the global registers are ordinary 32-bit MMIO.
- `0x8200_1xxx` registers (Aud_dig, Aud_ana, analog globals) are **16-bit registers behind the ADI bus**. Use
  `hw::adi_read` / `hw::adi_write`, which wait on the ADI FIFO.
- Several global registers have set/clear aliases: `+0x1000` sets the written bits, `+0x2000` clears them.

## Clocks, gates, resets

| Register | Value / bits | Purpose | Source |
|---|---|---|---|
| `0x8b0000a8` APB enable (set via `0x8b0010a8`) | bit 28; driver sets `0xd7ebcfde` | audio APB clock; the full value is stock's | [stock] |
| `0x20500080` AHB enable (set via `0x20501080`) | `0x0009d3d7` | includes DMA | [stock] |
| `0x8b0001c4` | bit 2 | VBC on for the ARM. Clear in a call: the DSP works the VBC then, and the ARM reads 0 (GSM.md E-094) | [stock] [phone] |
| | bits 6, 5 | DAC0, DAC1 clocks | [stock] |
| | bits 4, 3 | ADC0, ADC1 clocks | [stock] |
| | bit 8 | **VBC access.** Keep set while playing and in a call: when clear, VBC reads 0 and drops writes | [phone] |
| | bits 10, 9 | **AUD gate.** When clear, every AUD register reads 0 | [phone] |
| `0x8d2000b8[1:0]` = 2, `0x8d2000bc[2:0]` = 2 | | VBC clock source and divider | [stock] |
| `0x8b0002d8` | bit 18 | VBC clock enable | [stock] |
| `0x8b000068` (set `+0x1000`, clear `+0x2000`) | bit 18 / bit 21 | soft reset of VBC / AUD | [stock] |
| ADI `0x82001408` MODULE_EN0 | `0xbf` (bit 4 = AUD) | analog-die module enables | [stock] |
| ADI `0x8200140c` ARM_CLK_EN0 | `0xe7` | analog-die clocks, incl. audio | [stock] |
| ADI `0x82001414` SOFT_RST0 | bit 6 | audio interface reset, pulsed together with the AUD reset | [stock] |

The datasheet places the VBC control bits in `0x8b000044`. **On this chip they are in `0x8b0001c4`.**

## Boot-time analog setup (without it: silence)

Everything can read back correctly, the amplifier can click, and there is still no sound until this has been done. Stock does
it while booting, far away from its audio code. Once per power-up:

| ADI register | Operation |
|---|---|
| `0x82001408` | `\|= 0xbf` |
| `0x8200140c` | `\|= 0xe7` |
| `0x82001410` | `\|= 0xe` |
| `0x82001534` | `= 0x132` |
| `0x8200151c` | `= 0x20` |
| `0x820014c4` | `= 0x4000` |
| `0x82001478` LDO_DCXO_REG1, 26 MHz oscillator supply | ramp from reset value `0x3c` to `0x4b`, one step per 2 ms |

[phone] The group as a whole is required and sufficient. The oscillator supply is the suspected key write, but it has **not
been isolated**: lowering it back to `0x3c` afterwards does not silence the DAC. Keep all of them.

The analog die keeps these registers across firmware restarts, so a warm phone can make a broken init look fine. Test init
changes from a cold start.

## Power-up order

The driver's `power_on()` (once per boot) and `codec_on()` (every `audio_open`) are the reference. In outline:

1. APB clock, MODULE_EN0, ARM_CLK_EN0, `0x8b0001c4 |= 0x600`.
2. Pulse the AUD reset (`0x8b000068` bit 21 + `SOFT_RST0` bit 6), wait 5 ms.
3. VBC clock and enable; `0x8b0001c4 |= 0x160`; if `VBC+0x10` does not read back a write, pulse the VBC reset.
4. Aud_ana init: load defaults, run the clock calibration, wait for `B+0x54` bits 12 and 10 (stock `0x4852c`).
5. Aud_ana routing and DAC power-up, wait for `B+0x54` bits 4 and 3 (stock `0x48962`, `0x485ee`, `0x48af4`).
6. DAC, driver and mixer enables; Aud_dig enables; AUD and VBC output registers (tables below).
7. Boot-time analog setup (first time only), then repeat 2-6.
8. Power amplifier on.
9. Start DMA, then the VBC.

## VBC, `0x82003000`

| Offset | Name | Value used | Meaning |
|---|---|---|---|
| `+0x00`, `+0x04` | DA0, DA1 | DMA destination | sample FIFOs, 16-bit writes |
| `+0x10` | VBBUFFSIZE | `0x9f9f` | 160-sample ping-pong buffers |
| `+0x18` | control | `0x6000`, then `0xe000` | bit 15 VBENABLE; bits 14, 13 DMA request enables; bit 10 RAMSW_EN (CPU access to the buffers); bit 9 buffer select |
| `+0x44` | DADGCTL | `0x1818` | DAC digital gain |
| `+0x48` | DAHPCTL | `0x017f` | IIR filter bypassed, bit 8 = 24-bit output. With this setting the stage has **4x gain**. Stock uses `0xd7f` (IIR and ALC on) |

## AUD, `0x8a002000`

| Offset | Value used | Meaning |
|---|---|---|
| `+0x00` | `5` | DAC L + R enable |
| `+0x0c` | low nibble `3` | `DAC_FS_MODE` [datasheet]: 0=96k 1=48k 2=44.1k 3=32k 4=24k 5=22.05k 6=16k 7=12k 8=11.025k 9=9.6k 10=8k. **The DAC runs at 96 kHz with 3 written here**, see open questions. Bit 15 mute enable, bit 14 soft mute |
| `+0x10` | `0x100` | codec control (= reset value) |
| `+0x14` | `8` | codec control (= reset value). Contains sigma-delta test bits |
| `+0x38`, `+0x3c` | `0x9999`, `1` | `DAC_SDM_DC`. Toggling it drives the DAC directly, **extremely loud** |

## Aud_dig, ADI `0x82001280`

| Register | Value used | Meaning |
|---|---|---|
| `0x820012b0` | `\|= 0x14` | DAC L/R on (stock `0x4889a`) |
| `0x820012b8` | `\|= 0x1f` | interface on (stock `0x484fe`) |

## Aud_ana, ADI `B = 0x82001380`

| Register | Bits | Meaning |
|---|---|---|
| `B+0x00` | 15, 13, 12, 11, 9 | power and reference enables, set by stock's open sequence |
| `B+0x10` | 8, 7 | DAC L, R power. Must be on before the DAC enables |
| `B+0x14` | 10 | pulsed before enabling the amplifier |
| `B+0x18` | 8:6, 5:0 | output gain fields; driver writes `0x112` to 8:0 |
| `B+0x1c` | `0x3823` | DAC L/R enables and output drivers |
| `B+0x20` | 2, 7 | headphone mixer |
| | 5, 11 | loudspeaker mixer |
| | 9, 8 | earpiece mixer (stock 0x48bd0, used in calls; GSM.md E-089) |
| | 12 | part of stock's full speaker state (`0x1ba4`) |
| | **0** | **power amplifier enable on the E281** (stock's "state 4") |
| | 1 | amplifier enable of stock's other board variant ("state 3", with `B+0x00 \|= 0x580`); stock chooses by ADC channel 6 at boot |
| `B+0x24` | 13:12, 11:8, 7:4, 3:0 | analog volume fields; driver writes `0x0444`. **No audible effect on the E281, and every write clicks.** Do volume in software |
| `B+0x28` | 11, 10, 6 | amplifier mode: 1, 0, 0 on the E281 |
| `B+0x2c` | 5, 4, 0 | used during init |
| `B+0x54` | 12, 10 / 4, 3 | ready flags: clock calibration done / DAC power-up done |

There is no amplifier-enable GPIO on this board.

## DMA, `0x20100000`

Channel registers are at `0x20101000 + (channel_id - 1) * 0x40`.

| Sink | Channel id | Base | Request mapping |
|---|---|---|---|
| VBC DA0 | 4 | `0x201010c0` | `0x20102028 = 4` (request 11) |
| VBC DA1 | 3 | `0x20101080` | `0x2010202c = 3` (request 12) |

| Offset | Name | Notes |
|---|---|---|
| `+0x08` | CFG | prepare with `0x00030000`, start with `0x00020001`, stop with `0`. Reads 0 after the block completes. `0x00100001` = wrap error |
| `+0x0c` | INT | `0x1f000002` clears flags and arms. Bit 9 = block done (raw, pollable) |
| `+0x10` | SRC | RAM address. Advances while running, usable as the play position |
| `+0x14` | DST | FIFO address |
| `+0x18` | FRAG_LEN | `0x50300140`: halfword to halfword, fixed destination, 320 bytes per fragment |
| `+0x1c` | BLK_LEN | block length in bytes, below 128 KiB |

- [phone] These are **linear one-shot channels**. Hardware address wrap (ring buffer) gives a wrap error.
- [phone] Both channels are fed the same mono buffer.
- DMA reads PSRAM behind the CPU's write-back cache: **`cpu::clean_dcache` before starting a transfer.**

## How the driver streams

No ring buffer and no interrupts, so `audio.rs` uses two buffers:

1. Read SRC to find how much of buffer A is still unplayed.
2. Copy that rest into buffer B, append the new samples resampled to 96 kHz, add a silent tail, clean the D-cache.
3. Stop both channels, read each one's final position, and restart it at the matching offset in B.

If the app stops writing, the channels run into the silent tail and finish. The next write starts over with 50 ms of silence
in front.

## Shutdown

`close()` turns the amplifier off (`B+0x20` bit 0), clears `VBC+0x18` and stops both channels. Clocks and the codec stay
powered.

## Microphone

`os/platform/sc6531/src/audio/mic.rs`; the sequence and its stock addresses are in the file. The analog outputs stay off while
recording. Rates are multiples of 4000 Hz up to 48 kHz, there is no 44.1 kHz. `gain` 0..=255 selects PGA step 0..=7. Noise of a quiet
room at 16 kHz (rms, 16-bit): 0.6 at step 0, 2.9 at 4, 5.9 at 5, 18 at 6 and 7. The first 125 ms are dropped (the DC settles) and
a low-cut filter follows.

# 3. Debugging

| Symptom | Look at |
|---|---|
| AUD registers all read 0 | `0x8b0001c4` bits 10:9 |
| VBC reads 0 or ignores writes | `0x8b0001c4` bit 8, bit 2; VBC clock |
| Click when audio opens, then silence, all registers look right | boot-time analog setup |
| No click at all | amplifier: `B+0x20` bit 0, `B+0x28` |
| Click but no tone on a warm *and* cold phone | mixer `B+0x20` bits 5, 11; `B+0x10` bits 8, 7; Aud_dig enables |
| DMA consumes nothing | CFG for an error code, AHB enable, request mapping |
| Old or garbage samples | missing `clean_dcache` |
| Buzzes only above some volume | suspect the speaker itself first; compare with stock firmware on the same phone |

Tools:

- `tools/vendor_audio_trace.py`: runs individual stock firmware routines offline and prints their register writes.
- `sc6531efm` boots the stock firmware and can trace MMIO. It does not model the audio hardware or DMA data movement, and it
  reports headphones as plugged in, so stock takes the headphone path there.
- [nokia105-emu](https://github.com/rohit746/nokia105-emu): independent model of this audio path on the same SoC.

**Protect the speaker.** Start every experiment at low amplitude (a few hundred out of 32767) and be especially careful with
`DAC_SDM_DC` and test bits, which bypass the sample path and its volume. Loud test tones are the likely cause of a damaged
speaker on our development phone.

# 4. Known issues and open questions

Open:

- **96 kHz.** The DAC consumes 95920 samples/s with `DAC_FS_MODE` = 3 (32 kHz) written. Why is unknown. The driver resamples to
  96 kHz, so fixing this would save CPU and memory bandwidth but is not needed for correct pitch.
- **Which boot-time write enables sound** is not isolated (see above).
- **Switching DMA buffers while running** is not verified in isolation. NES plays with it, but sound quality has only been heard
  on a damaged speaker. If a good speaker buzzes at all volumes, check this first.

**Collecting writes (2026-12-18).** Every push stops and restarts both DMA channels, and on the phone that was audible: a buzz at the
write cadence (16 and 32 ms writes buzzed, 64 ms did not). `write` therefore only collects samples in a 2048-sample stage and pushes them
when 64 ms have arrived, 64 ms have passed, the stage is full, or less than 40 ms is left to play. `audio_space` reports what the stage and
the queue can still take. The knob is Settings > Audio test > "Collect" (0 = old behaviour, 32/64/100 ms). The cause is not proven; see
HARDWARE_RESEARCH.md. There is no full DMA channel on this chip (probed), so a restart-free ring needs an interrupt handler.

Limitations of the current driver:

- The codec is not powered down after `audio_close`; the battery cost is not measured.
- The resampler has no low-pass filter, and its 16.16 step overflows for input rates above 65535 Hz (unreachable through
  `AUDIO_RATES`, relevant if that list grows).
- One stream, no mixing: no system sounds on top of an app's audio.

Headset detection (2026-12-19, **polarity not yet confirmed on a phone**): the OS polls the chip's EIC inputs every 500 ms
(`power::jack_raw`: pad inputs `0x8a001000` and the analog die's inputs 16-23 at ADI `0x82001200`; datasheet 5.18: 20 = headset
button, 21 = headset detect, 18 = charger interrupt). It treats analog input 21 high as "plugged", shows a speaker glyph in the status bar,
toasts on change, and prints both raw bytes on Settings > About > Hardware ("Jack inputs"). Nothing is rerouted yet: the headphone
mixer bits are always on, so a headset plays together with the loudspeaker unless Settings > Sound > Speaker is Off.

Not started: a proper headphone mode (speaker off when plugged), the headset button, the headset's microphone, call audio.

# Audio sweep (lab)

Settings > Audio test > **Sweep** (OK or the left soft key) plays a fixed list of 25 output settings in a row (levels at the default
analog gain, the analog Gain L/R from 0 to 15, Digital 0-3, DAC mode 0-2), 3.7 s each. Every step starts with a 1.5 kHz marker beep. The
signal is a steady 55 Hz + 440 Hz mix (amplitudes 6:3). Any key stops the sweep and puts the three settings back. The screen is not redrawn
while it runs. The list is `STEPS` in `os/shell/src/sweep.rs` and in `tools/audio_sweep.py`; keep both equal.

`tools/audio_sweep.py gen out.wav` writes the ideal sweep; `analyze rec.wav` cuts a recording (any format afconvert reads) at the
markers and prints for each step the 55 Hz level, the distortion of the bass and of the tone, the 440-to-55 Hz ratio (ideal -6.0 dB),
the other energy and the share of flat-topped samples (clipping). Best capture: a 3.5 mm cable from the headset jack into the computer's
input; the recording gain does not matter, only the differences between steps do. Running it on `build/etalon/sweep_ideal.wav` gives the
baseline (all distortion 0).

The test signal's sine is an integer approximation (parabola bent towards a sine, error below 0.1 %). The first version was a plain parabola,
about 5 % distorted, so bass tests before 2026-12-19 carried that much distortion of their own.
