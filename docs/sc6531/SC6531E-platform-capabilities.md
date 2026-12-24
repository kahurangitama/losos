# SC6531E platform engineering reference
## Capabilities, limits, and implications for custom feature-phone firmware

**Target:** Spreadtrum SC6531E / Ergo E281 research.  
**Source:** user-supplied *SC6531E and SC6531M Device Specification* (`SC6531E_clean.pdf`, 969 PDF pages).  
**Citation convention:** all page references below use the numbers printed on the document, not PDF viewer page numbers. For the body of this copy, printed page 23 is PDF page 3 (the first page is the cover).  
**Scope:** subsystem-level capability inventory; not a register-by-register transcription or a verified Ergo E281 board configuration.

### How to interpret the document

- **Documented:** explicitly described in this draft, not necessarily present or enabled on the particular handset.
- **Controller capability:** maximum protocol/addressability/format of a hardware block; not a guarantee that packages, pins, board routing, firmware or memory can sustain the maximum.
- **Conditional:** dependent on revision, hardware wiring, peripheral ownership, software, or memory.
- **Unverified:** a capability not established by the supplied specification, or a conflict between sections. No device measurements were made for this report.
- The specification combines SC6531E and SC6531M, includes development-stage terminology and older IP descriptions, and has internal contradictions. Prefer validated SC6531E-specific configurations and the actual board over broader controller descriptions.
- Values described as “KB/MB/Mbit” in the draft are interpreted as binary memory capacities when appropriate (32 Mbit memory density = 4 MiB). Transfer rates use decimal Mbps/MB/s. Do not confuse bits and bytes.

## 1. Executive summary

| Subsystem | Useful capability | Primary constraint | Source (printed pages) |
|---|---|---|---|
| Main processor | 32-bit ARM926EJ-S; up to 208 MHz | ARMv5TEJ; no VFP; small caches; clock conflict | 23, 95 |
| Secondary processing | Independent Cortex-M4 subsystem and TeakLite DSP | Dedicated Bluetooth/RF and signal processing responsibilities; shared memory ownership | 22, 27, 747–748 |
| Main memory | 4 MiB packaged PSRAM in standard E configuration | Controller ceiling is not installed RAM | 23, 95–99 |
| Nonvolatile storage | 4 MiB standard NOR flash; serial flash controller | Package/flash routing, boot and addressing restrictions | 23–24, 209–210 |
| Display | Two-layer compositor, alpha/color-key, dithering; several pixel formats | Only two hardware layers; interface, panel and RAM constraints | 25, 27, 113–114, 481 |
| Camera/image | Scaling, colorspace conversion, JPEG hardware claims | Sensor interface, memory and profile dependencies | 24–25 |
| Video | MPEG-4 Simple and H.263 decoding; claimed HVGA 30 fps | Codec profiles, frame buffers and unsupported modern formats | 25 |
| Audio | Stereo playback, digital audio paths, DMA, hardware filtering | Codec software and board audio path; sample-rate inconsistencies | 25–26, 598, 836 |
| Storage | SDIO 2.0, 1-/4-bit SD; controller claims 10 MB/s | Actual clock, card, bus, driver and filesystem | 713–714 |
| Communications | GSM/GPRS, Bluetooth 2.1 + EDR, FM receiver | No documented LTE/Wi-Fi/BLE; network/profile/antenna dependencies | 24–26, 747, 779 |
| Timing | RTC, periodic/one-shot timers, 1 ms system timer, watchdog | Low-frequency domains, synchronization delays and wake semantics | 293, 314, 319, 332 |
| USB | USB 1.1 full-speed device, DMA, endpoints | 12 Mbit/s line rate; no documented host/OTG or isochronous support | 424–426 |
| Power | Integrated PMU, LDOs, charging, ADC, backlight/vibration | Board-specific electrical design and firmware power transitions | 89–93, 858–895 |
| Debug and boot | Boot ROM, SPI NOR boot, USB/UART download, SWD/DAP | Device security configuration, physical pads and boot policy | 833–835 |

## 2. Processing architecture

### 2.1 Main ARM9 application CPU

| Capability | Description and constraints |
|---|---|
| Core | ARM926EJ-S, 32-bit RISC (ARMv5TEJ). Executes legacy ARM and classic Thumb instruction sets; the specification also advertises Jazelle Java extension. |
| Clock | Overview specifies up to 208 MHz; detailed processor section says 204 MHz. Do not assume actual clock, divider or safe overclock. Measure/derive from verified clock configuration. |
| I-cache | 8 KiB instruction cache; favors compact, frequently executed code. Code fetches outside the working set incur memory latency. |
| D-cache | 8 KiB data cache; locality and sequential access matter. Cache is not extra general-purpose RAM. |
| Floating point | VFP coprocessor explicitly removed. Use integer/fixed-point when practical; software FP must be benchmarked. ARMv5TEJ does not include NEON, Thumb-2 or modern hardware division instructions. |
| Memory management | ARM9's address space and remapping are documented. Core architecture provides memory-management facilities, but the running firmware's MMU configuration, cache attributes and OS isolation are not established. |
| Software | The overview describes an RTOS for control, GSM/GPRS stack and UI. The actual RTOS family, scheduler API and available application ABI must be recovered from the target. Jazelle does not establish Java ME application availability. |

Sources: pp. 22–23, 95–99. CPU implications are architectural interpretation.

### 2.2 Cortex-M4 Bluetooth subsystem

The chip diagram and Bluetooth chapter show an independent Cortex-M4 CPU, separate interconnect, cache and dedicated control interfaces. The diagram labels a 32 KiB ROM in the CM4 section; the block description lists instruction/data cache arrangements of 4+4 KiB with other configurations cited. It describes 40 KiB of shared IRAM (32+4+4), an asynchronous AHB bridge for separate clock operation and 1 KiB dual-port shared communication memory. UART paths handle data exchange and logging.

**Limit:** memory-map revisions also show a reduced 22 KiB CM4 IRAM configuration and cache/calibration banks. The older “ARM7” labels are inconsistent with the CM4 diagram. Do not add any CM4 shared memory or cache banks to the main application's free heap. Establish actual ownership, firmware responsibilities and available clock before considering custom offload. The document does not establish the CM4 clock speed, FPU availability or safe independent application execution.

Sources: pp. 27, 97–102, 747–748, 757–760.

### 2.3 TeakLite DSP and fixed-function baseband

A separate 16-bit DSP and hardware blocks are allocated to cellular signal processing: channel decoding, equalization, modulation, burst processing, speech codec handling, frequency/timing tracking and related tasks. The diagram shows distinct program/X/Y memory paths and dedicated accelerators. Shared/switched memory interfaces allow transfer with the ARM9 controller.

**Limit:** the DSP is not a general-purpose ARM execution target. Its ISA, firmware interfaces, ownership and real-time modem constraints differ. Preserve the existing modem, radio calibration, regulatory operation and device identity. The specification does not establish an application-facing DSP SDK or free compute budget.

Sources: pp. 22, 24, 27, 105–110.

## 3. Memory and firmware storage

### 3.1 Physical memory ledger

| Memory type | Documented standard or capability | Intended use | Limitation |
|---|---|---|---|
| PSRAM | 32 Mbit = 4 MiB, embedded/package-integrated, 8-bit interface | Main heap, stack, code/data where copied, graphics, filesystem and codec buffers | Actual usable capacity is less; max controller support of 128 Mbit = 16 MiB is not an upgrade promise |
| Dedicated ARM SRAM | 10 KiB in overview and later cost-reduced mapping | Startup and latency-sensitive routines/buffers | Older sections state 16 KiB; shared/other RAM regions do not automatically belong to ARM9 |
| I-cache / D-cache | 8 KiB each | Instructions / data | Hardware managed, not general RAM |
| ARM9 boot ROM | 88 KiB | Boot/download and ROM routines | Immutable; routines/ABI and accessible locations need verification |
| Standard internal NOR | 32 Mbit = 4 MiB | Firmware and persistent resources | Exact package/board storage arrangement must be checked |
| CM4 IRAM/cache banks | 40 KiB shared in BT chapter; reduced mapping elsewhere | Bluetooth firmware and communication | Revision, owner, live Bluetooth state and cache allocation matter |
| DSP shared/switched RAM | Multiple banks described, including 8 KiB default ARM-controlled switched region | ARM/DSP exchange or dedicated processing | No safe free-space conclusion from address ranges; bank switching can interfere with DSP |
| External microSD | Storage via SDIO | Media and potentially assets/filesystem | Not direct DRAM; no automatic swap or XIP from microSD |

Sources: pp. 23, 95–102, 109–112, 747. The specification lists memory controller capabilities separately from product configurations.

### 3.2 Embedded PSRAM

The overview documents asynchronous access and synchronous SDR/DDR bursts up to 104 MHz, over an 8-bit PSRAM interface. A purely theoretical 8-bit transfer at 104 MHz gives 104 MB/s SDR or 208 MB/s DDR, before protocol/setup/refresh/turnaround/arbitration and cache effects. This is not measured bandwidth. The more generic SMC chapter describes 16-bit memory devices and controller banks; do not treat those external-memory options as available pins on SC6531E.

**Firmware implications:** account for cache, DMA coherency, physical bank boundaries, and memory-controller latency. Main RAM is volatile and cannot replace NOR. Actual available heap and stack depend on all resident firmware tasks.

Sources: pp. 23, 122–124.

### 3.3 Serial flash controller (SFC)

| Capability | Documented detail | Limitation |
|---|---|---|
| NOR support | Serial SPI flash, Dual/Quad SPI and QPI; Winbond/MXIC/EON/Numonyx mentioned | Exact flash model, voltage, JEDEC ID, commands, dummy cycles and board config must be verified |
| Density | Overview lists a controller maximum of 256 Mbit (32 MiB) | Standard E configuration is 4 MiB; not proof that a W25Q256 replacement works |
| Chip selects | Overview one CS; controller chapter two CS | Use actual packaged/board-routed CS; not two guaranteed devices |
| Clock | Overview 104 MHz SDR/DDR; controller chapter 156 MHz | Cannot assume higher IP limit is safe on this handset |
| Commands | Configurable dummy clocks; controller describes 24-bit command addresses, up to 40 bytes per program transaction | 24-bit plain byte address covers only 16 MiB; larger capacities require verified addressing mechanism. SPI flash page size is different from controller transaction limit |
| Mapped access | ARM9 memory mapping includes SFC memory windows | Verify XIP configuration, address mapping and execution restrictions during programming/erase |

A larger W25Q may increase persistent storage, not main RAM. Confirm the actual role of the Winbond part first. Do not modify flash without correct backup/recovery, layout, exact target and approved procedure.

Sources: pp. 23–24, 95–96, 209–211.

### 3.4 Address mapping reference (documented, not tested)

The specification's ARM9 memory maps identify remappable ROM/flash/PSRAM windows and register regions. Development versions are included; use as candidate anchors rather than hardcoded truth.

| Region | Candidate base / description | Source |
|---|---|---|
| Boot ROM | Remapped at 0x00000000 or 0x10000000 | pp. 95–96 |
| SFC mapped space | In external-memory windows at 0x00000000 or 0x10000000 depending on remap | pp. 95–96 |
| PSRAM window | 0x04000000 or 0x14000000, depending on remap | pp. 95–96 |
| ARM-dedicated SRAM | Later map 0x40000000–0x400027FF inclusive | p. 98 |
| System controller/interrupt/peripheral space | AHB configuration and APB windows, many sub-blocks | pp. 96–102 |
| LCD compositor, LCM, SDIO, DMA, serial flash, camera | Listed as distinct register blocks in AHB map | pp. 96–99 |
| GPIO, UART, I2C, keypad, PWM, SIM, audio, clocks/pin control | APB map | pp. 100–102 |

Do not confuse mapped aperture with installed physical memory. Some registers and ranges differ between chapters; confirm read/write width, clocks, power domains, remap and aliases before access.

## 4. System interconnect, DMA and interrupts

| Feature | Description | Limitation |
|---|---|---|
| Multi-layer AHB-Lite | High-performance system fabric connecting CPU and bus masters to memory/controllers | The CPU clock is not necessarily the bus frequency; shared targets can contend |
| APB | Lower-complexity, low-power configuration/peripheral bus | Not designed for sustained high-bandwidth transfers |
| DMA | 32 logical request channels share one physical transfer engine; two 32-bit AHB master interfaces for read and write; software/hardware requests, 4 priorities, linked-list scatter/gather, fixed/incrementing/wrapped addressing and interrupts | 32 logical channels ≠ 32 transfers simultaneously. Transfers need valid addresses, ownership/cache maintenance; configuration slave word accesses only |
| DMA limits | Documented fragment/block length up to 128 KiB minus one byte, and transaction length up to 256 MiB minus one byte; byte/halfword/word data widths | These fields do not imply enough RAM for such transfers; validate alignment and actual bus/device limits |
| Interrupt controller | Separate IRQ/FIQ enable/mask/status, 30 hardware channels plus one software and one special channel per described controller | Source mapping appears to span more than 32 IDs; verify controller banks and routed interrupts |
| Bus monitor | Address/data-range and mask-based read/write monitoring, widths and trigger metadata | A monitor is not unlimited trace storage or a guarantee every bus transaction is captured |

DMA can help LCD flushes, audio buffering, serial I/O and SD transfers. Use asynchronous completion and measure contention when display+audio+storage run together. Do not treat a CPU-side cache flush as optional when a verified noncoherent DMA path requires it.

Sources: pp. 23, 27, 247–248, 269–271, 284.

## 5. LCD and graphic composition

### 5.1 LCDC (composition engine)

| Feature | Capability | Limitation |
|---|---|---|
| Hardware layers | One OSD + one image layer | Not a modern GPU with arbitrary layers or shaders |
| Alpha blending | Two-layer composition | Exact alpha semantics, supported coverage formats and per-pixel alpha capability are not established by the overview |
| Image inputs | YUV422/420/400 and RGB888/565/666/555 | Layout, strides, alignment and format conversion must be verified |
| OSD inputs | RGB888/565/666/555 and grayscale | Grayscale alone does not prove an alpha-mask or glyph acceleration mode |
| Color key | One layer with same color key | Not comprehensive per-pixel transparency |
| Dithering | Supported | Output quality and format depend on hardware mode |
| Writeback | Can write composed RGB888/565/666 to memory | Consumes RAM and bandwidth |
| FMARK | Synchronization with compatible panel | Only if panel/board supplies the signal |
| Panel interface | Overview RGB565/666 interface, 8-/9-bit bus | Other widths supported by generic LCM controller are not necessarily routed |

Source: p. 25. Block diagram separates LCDC compositor, LCM controller and panel serial interface (p. 27). No full LCDC register-level programming chapter is present in the extracted heading inventory.

### 5.2 Display transfer / panel interface

The LCM chapter describes DBI type B (8080/i80) MCU interface, configurable read/write timings, burst-related buffering and up to four generic chip selects. It lists RGB565 by 8-/16-bit interface; RGB666 by 9-/18-bit, and RGB888 by 8-/16-/24-bit. The SPI chapter explicitly describes 3-wire 9-bit and 4-wire 8-bit LCD modes.

**Limit:** SC6531E overview and actual pin mux/routing determine which electrical modes are possible. No documented MIPI DSI or HDMI. Controller support does not prove a particular LCD panel, bus width or maximum resolution. Panel controller GRAM reads, command set, color order, offsets and rotations must be tested. An IPS label or diagonal measurement does not establish compatibility.

Sources: pp. 25, 28, 37–67, 113–114, 481.

### 5.3 Rotation, scaling, rendering

The system block diagram and map include a rotation block, and the DMA request list names rotation. Its detailed supported angle/format/stride semantics are not established by the overview. The camera/review path advertises scaling and RGB/YUV conversion; its availability as an arbitrary UI accelerator is unverified.

**Software implications:** use the two-layer compositor for eligible content, but keep software fallback. Draw text, widgets and alpha masks into bounded RGB565 tiles or buffers. Hardware layer blending is not proof of built-in font rasterization or general 2D draw primitives.

| RGB565 240×320 allocation | Bytes | KiB | Share of 4 MiB |
|---|---:|---:|---:|
| Single scanline | 480 | 0.469 | 0.011% |
| 8 scanlines | 3,840 | 3.75 | 0.092% |
| 16 scanlines | 7,680 | 7.5 | 0.183% |
| Full framebuffer | 153,600 | 150 | 3.66% |
| Double framebuffer | 307,200 | 300 | 7.32% |
| Full RGB888 (packed 3 B/pixel) | 230,400 | 225 | 5.49% |

Assumptions: tightly packed rows, no alignment padding or compositor state. Horizontal 320×240 uses the same total frame memory; individual tile/line widths differ. At 30 full RGB565 frames/s, raw pixel payload alone is 4.608 MB/s, excluding bus overhead and all other traffic. This is a target workload, not a measured frame rate.

**Fonts:** a 16×16 tightly packed glyph costs 32/64/128/256 B at 1/2/4/8 bits per pixel. A 96-glyph 4 bpp Latin subset costs 12 KiB of coverage data; headers and metrics add overhead. A larger Unicode set changes this dramatically. LUT or fixed-point alpha and cached glyphs are practical; software rendering is still required unless the exact hardware path supports the format. LVGL feasibility depends on actual RAM budget, version, display flush performance and feature configuration. Start with tile rendering and a limited font set.

Sources: pp. 25, 27, 99, 247. Calculations independently derived.

## 6. Image, camera and video processing

### 6.1 Digital camera (DCAM) and review pipeline

| Capability | Documented maximum or behavior | Caveat |
|---|---|---|
| JPEG-output sensors | 1.3/2/3/5 megapixel sensor modes | Sensor may perform its own compression; engine decode/encode limit is lower |
| YUV capture | Up to 2 MP subject to external-memory configuration | Standard 4 MiB RAM may not fit full resolution plus firmware |
| SPI sensor | Up to 0.3 MP | Board pin, timing and driver dependent |
| Capture/preview scaling | 1/4 to 2× | Preview output width limited to 480 pixels |
| Review scaling | 1/4 to 4× | Normal review width ≤480; slice review horizontal output up to 4092 |
| Processing | Crop, downsample, frame decimation; RGB↔YUV conversion; YUV422/RGB565 output | Hardware formats, alignment, buffers and slice constraints |
| Review input | YUV422/420/400, planar Y/U/V, RGB888/565 | Does not imply arbitrary image formats or scaling modes |

A 2 MP YUV422 frame is approximately 4,000,000 bytes, ~3.81 MiB, essentially the whole standard PSRAM. A 2 MP YUV420 frame is approximately 3,000,000 bytes (~2.86 MiB). Slice processing may reduce memory but needs actual driver support.

Sources: pp. 24–25, 27.

### 6.2 JPEG

- Decode: baseline profile; inputs YUV444/422/420/411 and grayscale; up to 2 MP; outputs YUV420/422/411.
- Encode: baseline, YUV422, adjustable quality, up to 2 MP limited by frame buffer.
- Pixel-domain 1/2 or 1/4 downsampling in both dimensions; slice-level operation.
- The overview also claims progressive JPEG support but does not clarify enc/dec details or limitations. Verify progressive assets with real decoder/firmware; for initial custom UI or album art, prefer small baseline JPEGs.

**Not established:** PNG, WebP, HEIF, AVIF, JPEG XL or arbitrary lossless image acceleration. Software parsers/decoders can be implemented with appropriate bounded memory and CPU work.

Sources: p. 25.

### 6.3 Video

| Codec | Documented | Limitation |
|---|---|---|
| MPEG-4 Part 2 Simple Profile | HVGA at 30 fps claim | Typically 480×320 class; actual stream complexity, storage and memory matter |
| MPEG-4 ASP B frames | Decoding claim | No full ASP level or bitrate guarantee |
| H.263 Profile 0 | HVGA at 30 fps claim | Legacy format/profile, not modern AVC |
| Flash video | Overview mentions this format | Container and exact codec profile are unclear |

No established H.264/AVC, H.265/HEVC, VP8/VP9 or AV1 hardware decoding. Do not confuse MPEG-4 Part 2 with MP4 containers or H.264. Treat frame-rate claim as codec engine capability, not guaranteed playback on any panel/firmware. Audio sync, buffering and filesystem performance still matter.

Source: p. 25.

## 7. Audio subsystem

| Component | Capability | Limitation |
|---|---|---|
| Digital/analog codec | Stereo output, differential microphone inputs, analog mixing, programmable gain, headphone amplifier, mic bias | Board may route only one microphone/speaker or expose mono playback |
| PCM | 16-bit linear PCM in overview; DMA-supported | Digital PCM conversion is not an MP3/AAC file decoder |
| Rates | Overview lists common 8–48 kHz ADC/DAC; audio chapter lists DAC through 96 kHz and ADC through 52 kHz with different valid rates | Confirm revision, actual clock/divider and analog/driver path |
| VBC | Two DAC channels; ADC0/ADC1 (one reserved); ping-pong buffers with up to 160 samples per channel; DSP/ARM control; DMA in ARM mode | Shared ownership; do not reconfigure active telephony path |
| Filters | Digital gain, IIR sections, ALC/limiter, notch filter, sidetone, loopback; DAC 16/24-bit selection in VBC | Configuration-specific, 24-bit digital path does not establish 24-bit analog resolution |
| MIDI | Wavetable synthesis, up to 64 tones in overview | Exact file format/polyphony and engine API need verification |
| I2S/PCM | Serial audio interface, 8/16/32-bit word sizes, master/slave, integer/fractional clock dividers (mode-dependent), two 32-word FIFOs, DMA | Pinned/routed external interface and internal multiplexing vary |

Storage and firmware must separately implement compressed audio formats. For example, MP3, AAC, FLAC, Opus and Ogg are not established as dedicated hardware decoders by this overview; stock firmware might contain software codecs.

A 44.1 kHz stereo 16-bit PCM stream requires 176,400 B/s (about 172.3 KiB/s); two 20 ms buffers total 7,056 B tightly packed. Read/decode in batches and use DMA completion to reduce interrupts. Measure underruns under UI and storage load.

Sources: pp. 25–26, 533–534, 598–599, 836–838.

## 8. External interfaces and peripherals

| Block | Features | Limitation |
|---|---|---|
| SDIO | SD Host/SDIO 2.0, MMC 3.31/4.0, 1-/4-bit data, host clock 0–48 MHz, DMA/PIO, card detect, CRC integrity, suspend/resume; up to 10 MB/s controller claim | SDXC/exFAT, maximum card size, bus voltage, actual 48 MHz operation and cards need independent verification |
| USB | USB 1.1 full-speed device, 12 Mbit/s raw, integrated PHY, bulk/control/interrupt, suspend/resume/remote wakeup; 5 endpoints (EP0 + four data endpoints), six dedicated DMA paths in chapter | No documented host/OTG, high-speed USB or isochronous support; practical bulk speed below 1.5 MB/s raw ceiling; firmware must implement USB classes |
| UART | Overview two UARTs up to 4.8 Mbaud; full duplex, 128-byte FIFO, 5–8 bit words, parity, flow control, DMA, errors, loopback, IrDA | Map includes an additional UART2 for internal ARM/BT links and shared logs; not necessarily three exposed ports, actual baud/voltage/routing vary |
| SPI | Programmable clock/polarity, 1–32-bit words, separate 32-word TX/RX FIFO, DMA, MSB/LSB, transmit/receive modes, 3+4-wire display modes | Overview one external SPI; map lists SPI0/SPI1, not guaranteed exposed. Slave operation is restricted by mode (MICROWIRE/PLUS described) |
| I2C | Two controllers in overview; interrupt-driven, repeated start, clock stretching, programmable frequency, 8-word buffer, standard/fast/high-speed up to documented 3.5 Mbit/s | Single-master design; map labels I2C2 reserved; actual bus rate depends on pull-ups/devices |
| GPIO | More than 100 GPIO functions described; configurable input/output, edge/level interrupts, masks, wake events | Multiplexed with other functions, package pins and board routing; not 100 free expansion pins |
| Keypad | Overview 5×5; controller chapter up to 8×8 programmable, up to 4-key multi-key detection, long-press, debounce, scan speed, wake/sleep and triangle/ghost detection | Actual handset matrix and pinout decide size; not unlimited simultaneous key presses |
| PWM | Hardware PWM outputs listed | Channel count, frequency, duty range and board routing require verification |
| EIC | Debounced, latched, asynchronous and synchronous external interrupts; hardware debounce 1 ms to 4 s, up to 8 debounce sources | Short pulses omitted in debounce mode; synchronization and additional settling delays affect exact event timing |
| SIM | Two SIM interfaces, 1.8 V/3.0 V in overview | Dual SIM does not establish two independent active radio calls; board and firmware determine dual-SIM behavior |
| Auxiliary ADC | Overview 12-bit auxiliary ADC; modem section also describes 10-bit auxiliary inputs | Determine channel-specific actual resolution/reference/calibration; no global ADC accuracy guarantee |

Sources: pp. 23–24, 100–102, 380, 389–390, 423–426, 461, 481, 533–534, 567, 579, 670–680, 713–714.

**MicroSD interpretation for your tests:** your previous computer-side read/write speeds do not establish the handset's storage throughput. Benchmark safe test files using actual firmware, file sizes, cache/flush conditions and card type. The SC6531E host-controller claim of ~10 MB/s is not comparable to a Mac card reader speed without the same path. Avoid raw-sector writes during benchmarks.

## 9. Communications and radio

### GSM/GPRS modem

- Legacy GSM/GPRS Release 1999, DCS1800 and PCS1900 references; multiband support.
- Modem DSP and accelerators for channel coding, equalization, GMSK modulation and related PHY operations; CS1–CS4 GPRS coding schemes, speech codecs AMR/EFR/FR/HR, single-antenna interference cancellation.
- Voice codec and microphone bias integrated.
- Packet data is possible on supported networks, but throughput depends on coding, timeslots, network and protocol stack. No EDGE/3G/4G/5G feature is established by the overview.
- Cellular internet does not imply a practical modern HTTPS browser: memory, TLS, certificates, DNS/network stack, UI, content formats and network latency are separate software constraints.

Keep the working cellular firmware, calibrated RF data and identity information intact. Network availability and certified board/band configuration are not established by the SoC document.

Source: pp. 22, 24, 27.

### Bluetooth

- Bluetooth Classic 2.1 + EDR, Piconet/Scatternet, Adaptive Frequency Hopping, coexistence handshake signals, receiver sensitivity claimed -88 dBm.
- Dedicated Cortex-M4 subsystem with communication and logging paths.

**Limit:** BLE, advanced modern Bluetooth features or Wi-Fi integration are not established; coexistence refers to coordination with a separate radio. A2DP source/sink, headset profiles and supported codecs are software/profile features. The silicon's Bluetooth capability does not prove your Ergo E281 can pair with wireless headphones or stream MP3 audio. Determine stock firmware profiles and test an actual pairing/audio path.

Sources: pp. 26–27, 747–748.

### FM radio

- 76–108 MHz receiver, stereo decode and mono blending, weak-signal processing, noise blanking, de-emphasis (50/75 µs), AGC, RSSI/signal-quality detection, seek/tune and frequency-offset correction.
- Signal path includes I2S audio output. FM system diagram labels RDS/RBDS, but full driver availability/decoding behavior needs validation.
- Antenna path and headphone-cable dependency are board-specific. Integrated FM receiver does not establish transmitter operation.

Sources: pp. 26, 779–783.

## 10. Timers, low-power behavior, and platform control

| Block | Features | Limitations |
|---|---|---|
| General-purpose timer | Two independent RTC-clocked 32-bit down counters; one-shot/periodic; backup timer block also mapped | Exact available timer channels and delay across clock domains need verification |
| System timer | 32-bit increasing counter, 1 ms step, configurable alarm/IRQ, deep-sleep wake | Wrap after ~49.71 days at 1 ms; use wrap-aware time arithmetic |
| Calendar RTC | Seconds/minutes/hours and 16-bit day counter, periodic interrupts/alarm, wake and power-on alarm where supported | Separate power domain and oscillator accuracy; firmware must implement calendar conversion/timezones |
| Watchdog | 32-bit RTC-clocked down counter, interrupt/reset/combined modes | Must be serviced by healthy firmware; not a substitute for bounded operations |
| Charger safety watchdog | Separate charge-protection watchdog described internally | Safety-critical; preserve stock policy and protections |
| Clock system | 26 MHz master reference, 32.768 kHz RTC; APLL/CPLL spec lists 624/832 MHz PLL frequencies | PLL frequencies are not CPU frequencies; dividers, power and timing constraints need target proof |
| Sleep/wake | Low-frequency operation, peripheral clocks and LDO modes, RTC/GPIO/EIC/USB wake capabilities | Context/clock/power retention and recovery vary by mode and wake source |

Sources: pp. 22–24, 92–93, 293–295, 314–320, 332, 345, 858, 895.

## 11. Hardware accelerators and service blocks

| Block | Intended operation | Important limitation |
|---|---|---|
| LCDC | Compose OSD/image surfaces and optionally write back | Two layers; not a general GPU |
| DCAM / image review | Sensor capture, scaling, crop, format conversion | Buffer and mode constraints; reuse for UI not established |
| JPEG codec | JPEG decode/encode, downsample and slice | Profile/size restrictions; detailed interface verification needed |
| Video engine | Legacy MPEG-4/H.263 decoding | No demonstrated modern codec support |
| LZMA (ZIP0) | Modified LZMA decompression with buffer/slice/segment output; source can be flash or RAM, destination RAM | Marked “for internal only”; cannot assume regular .xz/.lzma file support, compatible dictionary format, or usable API; verify fixtures and memory bounds |
| Rotation | Named in system map and DMA request list | Angle, dimensions, pixel formats and exact operation remain unverified |
| MIDI | Wavetable synthesis | Not a general sound decoder |
| Baseband cipher/processing | Legacy protocol-specific dedicated hardware incl. GEA/EPT, GSM coding and DSP support | Not a general secure accelerator for modern TLS; do not reuse modem/protection blocks without a supported design |
| Bus monitor | Debug/monitor address/data traffic and trigger events | Not a hardware performance counter suite by implication |
| MCHK / eFuse | Named memory-check/one-time-fuse related blocks | Actual features and safe access not established; eFuse may be irreversible; avoid writes |

Sources: pp. 25–27, 96–101, 247, 284, 352–353, 368.

Update 2026-12-24: registers, stream format and a driver are in docs/LZMA_HW.md; not run on the phone yet.

**High-value opportunity:** LZMA hardware could help compressed ROM assets if exact accepted stream format and driver behavior are established; start with small owned test fixtures. Do not assume standard compressed files decode on this block. PNG/JPEG/LZMA use separate concepts and hardware pathways.

## 12. Power, package and physical hardware

### Supply and PMU

| Parameter / feature | Documented | Interpretation |
|---|---|---|
| Battery supply recommended | 3.2–4.5 V, typical 3.6 V in table 4-2 | Analog table gives 3.3–4.35 V; reconcile board/rail-specific limits |
| Charger input recommended | 4.5–5.5 V, typical 5 V | Absolute maximum and protection thresholds are not working voltages |
| Digital I/O | Typically 1.8 V; overview mentions 2.8 V or 1.8 V domains | Never assume 3.3 V interface tolerance; check pad-specific voltage |
| Core supply | Typical 1.1 V | On-chip supply regulation, not externally interchangeable |
| RTC | Separate backup supply | Date/time retention depends on battery/rail |
| LDO regulators | 14 external, one internal audio and one backup LDO in PMU description | Each rail has separate loads/voltage ranges and sequencing; not free general-purpose outputs |
| Battery charger | Lithium-ion charging support, protection and charge watchdog | Board circuit, battery spec and manufacturer safety policy determine actual charge parameters; do not alter protection thresholds |
| Drivers | Keypad/display LED, vibrator, power/reset control | Available driver/current depends on physical board |
| Sleep current | Deep power-down typical 40 µA in DC table | Chip-level test condition, not overall phone standby current |
| Thermal | Recommended ambient -40 to +85 °C; junction -20 to +125 °C per table | Ratings do not guarantee complete handset operation across range |

Sources: pp. 23, 89–93, 345, 858–862, 895. Use recommended operating limits, not absolute maximums.

### Package and pin multiplexing

SC6531E package described as TF-BGA, 7.8×7.8 mm, 175 balls, 0.4 mm pitch, 0.25 mm ball size, 19×19 matrix; moisture sensitivity MSL 3.

Package and pin mux chapter supplies ball assignments, electrical pad properties, alternate functions, pin configuration and GPIO mapping. Several alternate functions cannot be used simultaneously on the same pin. A custom SC6531E PCB requires an exact package revision, compatible RAM/flash variant, verified reference design, power and antenna design, BGA assembly, RF compliance and manufacturing tests.

Sources: pp. 30–34, 36–88.

## 13. Boot, debugging and recovery

| Capability | Description | Limitation |
|---|---|---|
| ROM boot | 88 KiB ARM9 on-chip ROM; serial NOR mode, memory remap | Actual boot policy/format depends on chip revision and security configuration |
| Download modes | USB/UART documented; production-test DMA boot also described | Cannot assume unrestricted loading/flashing, safe production test or support on every board |
| Debug access | Overview calls it JTAG; detailed chapter describes two-wire SWD via DAP to ARM9/CM4/AHB | Actual pad availability, voltage, debug policy and target configuration remain unknown; do not assume standard four-wire JTAG |
| Boot security | Boot flow includes secure-boot decision | Preserve security policy and validated recovery; do not infer it is disabled |
| Reset/wake | PMU power-on, reset and wake controls; RTC and watchdog | May reset hardware domains or invalidate state; safe recovery must be tested |

For engineering changes: preserve immutable, hashed acquisitions, identify board and firmware revision, maintain reproducible local builds, validate changed regions, and obtain approval before hardware writes. Use documented, authorized acquisition and recovery tooling. The PDF is not proof of a safe installer or write capability.

Sources: pp. 23, 833–835, 858, 883–895.

## 14. Practical custom OS feasibility matrix

These are engineering judgments based on the stated capabilities, **not tested achievements**.

| Feature | Assessment | Reason / next validation |
|---|---|---|
| Modern icon-based feature-phone GUI | Strong candidate | RGB565, compositor, ~4 MiB standard RAM; benchmark actual panel flush |
| Font antialiasing 1–8 bpp | Strong candidate | Packed glyphs, integer blend; benchmark quality/flash and cache on target |
| Partial/tile rendering | Strong candidate | Very small buffers; validate display windows/stride and DMA |
| Full single framebuffer | Likely practical if room | 150 KiB at 240×320; measure free RAM and display bandwidth |
| Full double framebuffer | Conditional | 300 KiB + render state; may not improve serial panel speed |
| LVGL | Conditional but realistic | Compile a lean configuration; measure binary size, heap/stack and actual latency |
| Native image viewer | Strong candidate | JPEG/scale pipeline claims and tile decode; validate codec access and formats |
| Text/e-book reader | Strong candidate | Stream pages from SD; compact fonts, bounded parsing |
| Music player, album art, tags | Conditional | PCM and SDIO exist; compressed codec and ID3 parser support must be implemented/verified |
| Bluetooth headphones | Conditional | Bluetooth Classic radio and CM4; A2DP/AVRCP/HFP are separate firmware profile issues |
| USB device transfer | Strong candidate | Full-speed device controller; implement correct USB class, bounded buffers |
| Higher-capacity flash | Conditional | SFC ceiling > standard flash; verify electrical/JEDEC/addressing/boot layout |
| Main RAM upgrade | Not established | PSRAM is package-embedded; max 16 MiB controller support does not establish user-replaceable RAM |
| FM player | Conditional | Receiver present for E; actual board antenna/audio path and driver access |
| Local legacy video player | Conditional | Claimed hardware MPEG-4/H.263; profiles, bitrate and memory uncertain |
| Simple browser via rendering proxy / WAP-like subset | Difficult but possible in principle | GPRS, tiny RAM, CPU, TLS and content pipeline are limiting |
| Full modern web browser | Impractical target | 4 MiB RAM, legacy CPU, no modern GPU, GPRS; not realistic for general current web |
| Repurposing Cortex-M4/DSP | Research only | Ownership conflicts, firmware/ISA, radio responsibilities, revision differences |
| Replacing 2.8-inch LCD with horizontal 2-inch IPS | Conditional hardware project | Requires verified panel bus, power, flex pinout, init, mechanical fit and rotation |
| 4G/5G or modern Wi-Fi | Not documented | Not supported by listed integrated protocols; separate hardware/software would be required |
| Hardware 3D acceleration | Not documented | 2D composition and codec blocks are not OpenGL-class hardware |

### Minimal implementation order

1. Establish immutable firmware hash and target board/SoC/panel/flash identification. Confirm installed memory and existing memory allocations.
2. Read existing driver and clock initialization; recover memory map, RTOS scheduling and peripheral ownership. Identify real screen resolution, pixel format and bus.
3. Establish a repeatable non-destructive baseline: known drawing, frame timing, input events and available heap/stack.
4. Implement a portable rendering and input layer; use RGB565 tile buffers, packed precomputed fonts, bounded asset decoding, and storage streaming.
5. Prioritize measured driver performance: asynchronous display flush, DMA where supported, SD read throughput, audio buffers and scheduling/wakeup.
6. Only then investigate hardware compositor/rotation, image codecs and modified LZMA acceleration. Add each feature behind a tested fallback.
7. Treat cellular, charging, power and Bluetooth subsystem modifications as separate projects with safety/ownership/recovery requirements.

## 15. Conflicts and open questions register

| Topic | Conflicting or incomplete statements | Recommended interpretation |
|---|---|---|
| CPU clock | p. 23: 208 MHz max; p. 95: 204 MHz | 208 MHz headline maximum, actual frequency unknown |
| ARM SRAM | p. 23 and later map p. 98: 10 KiB; p. 109 and older map p. 97: 16 KiB | Use 10 KiB conservative documented E figure, verify exact map; not all SRAM is free |
| CM4 IRAM | p. 747: 40 KiB shared; pp. 97–98 report progressively reduced alternatives | Never total all alternatives; validate revision and bank ownership |
| Secondary processor naming | ARM7 names in map vs CM4 in architecture diagram and section 7 | Likely inherited names; verify chip and subsystem |
| PSRAM | 8-bit embedded overview vs generic 16-bit SMC chapter | Use 8-bit package config as baseline; generic controller features not proof exposed |
| Flash density/addressing | 256 Mbit max but serial commands use 24-bit address | Above 16 MiB requires specific verified handling; do not infer upgrade |
| Flash CS/clock | 1 CS / 104 MHz overview vs 2 CS / 156 MHz IP chapter | Board/part-specific limit; use conservative verified operating setup |
| LCD | 8/9-bit overview vs broad i80 widths and SPI modes in detailed chapters | Actual pin mux/board/panel determines usable mode |
| Keypad | Overview 5×5 vs chapter up to 8×8 | Hardware controller ceiling differs from exposed application config |
| UART/SPI | Overview counts differ from mapping/internal links | Exposed interfaces are not equal to all register blocks |
| USB | EP1/EP2 direction wording inconsistent in sub-sections; map has extra DMA source | Verify endpoint direction/packet semantics in hardware before implementing |
| ADC | 12-bit auxiliary vs 10-bit modem auxiliary descriptions | Treat as channel/block-specific until confirmed |
| Audio rates | Overview 8–48 kHz vs digital audio section higher/alternate rates | Use confirmed supported rates only |
| JPEG | Baseline explicitly supported plus progressive claim | Test actual progressive decode and format limits |
| LZMA | “Modified” and “internal only” documentation | Treat as research candidate, not a standard LZMA service |
| Debug | JTAG overview vs SWD detailed | Verify real SWD pads, DAP access and voltage |
| Radio | Shared E/M document; table says M lacks BT/FM | Do not assume M capabilities or actual E handset profiles; verify package and board |
| Memory/feature ownership | Address windows and shared/switched memory are not installed capacity | Keep evidence of owner, reserved regions and verified usable bytes |

## Source section roadmap

| Printed page range | Main material |
|---|---|
| 22–29 | Platform overview, variants, features and system diagrams |
| 30–88 | Package, ballout, pin electrical functions, multiplexing and pin control |
| 89–94 | Electrical ratings, clocks, USB PHY |
| 95–112 | ARM9 processor, memory mapping, internal/shared memory |
| 113–246 | LCM interface, SRAM memory controller and serial flash |
| 247–344 | DMA, interrupts, bus monitor, timers, RTC and watchdog |
| 345–423 | Charger watchdog, LZMA, EPT, GPIO/EIC and UART sharing |
| 424–746 | USB, UART/IrDA, SPI, IIS/PCM, I2C, keypad, VBC, GPIO/EIC, SDIO |
| 747–778 | Bluetooth/CM4 subsystem and timers |
| 779–832 | FM receiver |
| 833–835 | Debug and boot |
| 836–857 | Audio system |
| 858–906 | PMU, power/reset, sleep |
| 907 onward | Analog control/register tables |

This report is a descriptive synthesis of the supplied document and selected controller sections, with derived memory arithmetic and architecture-based implications. It intentionally does not promise undocumented hardware access, a working device driver, a confirmed memory expansion, or a tested custom OS.
