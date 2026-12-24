# Platform coverage: what the OS uses of the SC6531E, and what is next

## Coverage now (2026-12-24)
"phone" = seen working on the E281. Numbers are the tickets in `.scratch/platform-coverage/issues/`.

| Part | State | Still missing |
|---|---|---|
| Display, layers, rotation, hardware dithering | phone | owner's eye on dithering (12) |
| Keys, keypad light, vibration, torch | phone | - |
| SD card, USB storage | phone | - |
| Interrupts, light sleep, watchdog | phone | - |
| Speaker, microphone, recorder | phone | speech level of the recorder (04) |
| FM radio, also into a Bluetooth headset | phone | clock in the status bar to be checked (02) |
| Camera, JPEG both ways, films with sound (AVI) | phone | MPEG-4/H.263 (23), choice of format (24) |
| Bluetooth: pairing, files, music | phone | headset buttons: code ready (07); keyboards (11); calls (19) |
| GSM 900: network, SMS both ways, incoming calls with voice | phone | outgoing call (05); keypad tones: code ready (09); AMR and half rate (21); handover (22) |
| Codes to the network (USSD) | phone, one code | menus, refusals, Cyrillic (10) |
| GPRS | partly: attaches 10 of 10, one 10 KB file in 53 s | steady speed (15); internet for apps (16); USB modem (17); Class 12 (18) |
| GSM 1800 | not working: the cell is read, the line dies after 2 s | cause unknown (14) |
| RTC alarm, power off | partly: the alarm works with the phone on | power-on from off fails (03) |
| Deep sleep | test page written, runs in the emulator, which has no sleep registers; not on the phone yet | try on the phone (08) |
| CPU frequency | not used; stock's own switch is empty | proposed to close (13) |
| LZMA unpacker | code ready, works in the emulator, not on the phone yet | check on the phone (20), docs/LZMA_HW.md |
| MIDI (software) | not started | consent to download the synthesizer (06) |

## Interrupts, sleep, RTC alarm, power off (2026-12-22)
Phone results are from RAM trials 20261222-091216-ae41c013 and 20261222-091516-2df132c0.
| Item | State |
|---|---|
| Interrupts (`os/platform/sc6531/src/irq.rs`): high vectors, handlers per INTC line, IRQs open only while a handler is attached | **phone**: Tests > Interrupts gives Software 3 of 3, Timer 5 of 5, 50 ms for 5 x 10 ms, no stray lines. The timer is the system-timer alarm (INTC0 line 24): general-purpose timer 0 has no clock on the E281 and reads 0. |
| Crash screen: registers, or file and line of a panic | emu: undefined instruction and panic shown correctly. The data abort path is untested (all 4 GiB is mapped, so stray accesses do not fault). |
| Light sleep: up to 30 ms with the screen off, a key wakes it; not while USB, audio, FM, vibration, camera or Bluetooth run | **phone**: `WFI` returns on time (10.0 ms for 10, 50.0 ms for 50); about 40 s dark with light sleep and the watchdog on passed without a reset, and a key injected over USB lit the screen. A real key lights it at once (owner). emu: with the screen dark a key wakes the phone and the next keys work; time asleep not measured. On at boot. |
| RTC alarm (`power.rs` `rtc_alarm`): the next Clock alarm is written to the RTC, also meant to switch the phone on | **phone**: the status comes 2.9-3.0 s after an alarm set 3 s ahead. Power-on from off fails (2026-12-24, several runs without a cable). The emulator has no RTC alarm, so the test shows FAILED there. |
| Power off (Control panel, OK twice) | **phone**: the screen goes dark and stays dark (owner, 2026-12-22). **Open fault, 2026-12-24:** switched off without a cable, nothing starts the phone again, neither the power key held 5 s, nor plugging in the cable, nor the alarm; only the reset by holding the red key 8-12 s does. With the cable in it restarts at once. The same with `POWER_PD_HW` instead of `POWER_PD_SW` and with the stock's RC oscillator calibration before it. The analog registers `0x82001400..0x15cf` have their reset values except enabled modules, SD, `148c`, `1534` and the lights (sound not used in that run). From stock code, without the charger part of the stock sequence. emu: the confirmation, and "Power off failed" when the power stays on. |
| Keypad light, on and off with the screen; Tests switch | **phone**: the keys light up (owner). |
| Vibration, torch (Tests) | **phone**: both work (owner). |
| SD card, Tests > SD card speed | **phone**, KB/s read: 1-bit 374, 4-bit 429, 1-bit DMA 1347, 4-bit DMA 4266, 4-bit high-speed DMA 6736; writes through FAT with multi-block commands (2026-12-23, one run): 4-bit DMA 542, 4-bit high-speed DMA 571, without DMA 61 to 164; data equal in every mode. The fastest one is the default at mount, with fallback. |

Deep sleep: only a test page (feature `sleep-test`, Tests > Deep sleep, `os/platform/sc6531/src/deep.rs`), four stages of 3 s each.
It follows the stock sequence (`ps.bin` `0x31f94`; the `WFI` itself runs from internal RAM). Nothing of it tried on the phone: `.scratch/platform-coverage/issues/`, ticket 08.

Spec: `docs/sc6531/SC6531E-platform-capabilities.md`. Status 2026-12-19. "emu" = checked in the sc6531efm emulator only;
"phone" = checked on the E281.

## Done in this pass
| Item | State |
|---|---|
| Light sleep (`os/platform/sc6531/src/sleep.rs`, switch in service menu (dial `#*56767*#`)) | emu: same screen after 15 s, 25.4 M instructions instead of 45.0 M. Superseded by the section above. |

| Hardware watchdog (`watchdog.rs`, switch in service menu (dial `#*56767*#`), `Platform::watchdog_feed`, fed by the kernel event loop) | Builds, emulator boots with it and shows the same screen (the emulator has no watchdog). **phone**: the reset test restarted it after 19.8 s (2026-12-24). Off by default, absent from RAM test builds. |

| SD 4-bit bus (`periph.rs` `try_4bit`, switch "SD bus mode") | emu: ACMD6 is issued, block 0 reads back equal, screen unchanged. The emulator ignores the bus width, so only the sequence is checked. Not on the phone. Off by default. Falls back to 1 bit if the read-back differs or errors (DAT1-3 not wired or not muxed). Gain is small until SD uses DMA: PIO is CPU-bound. |

| SD DMA reads (`periph.rs` `read_dma`, `dma_selftest`, `cpu::flush_inval_dcache`, switch "SD bus mode") | emu: block 0 by SDMA equals the PIO read, 45 DMA reads in a boot, same screen, `tools/emu_test.py` gives 12 ok / 3 FAIL with and without all four features (the 3 FAILs are the `keys` app checks and exist without my changes). Multi-block (CMD18) DMA was not exercised, the emulator has no data cache so cache handling is untested. Not on the phone. Off by default. Self-test per card: DMA stays off unless block 0 by DMA equals block 0 by PIO. 8 KiB bounce buffer, reads up to 16 blocks, larger ones stay PIO. |

First flash with `wfi-idle`: the only unproven part is the interrupt-controller routing (channel 4 -> core). The timer itself is
probed first and sleeping is disabled if it fails the probe, but a wrong routing would make the first `WFI` not return (phone looks frozen
on the first idle). Test: service menu (dial `#*56767*#`) > Light sleep. The phone passed this on 2026-12-22; it is on at boot since.

## Order of the remaining work (what each one needs)
| # | Item | Blocked on | Can be built and checked without the phone |
|---|---|---|---|
| 1 | ~~Interrupt vector + handler~~ written, see above; then IRQ-driven audio ring buffer (fixes the DMA-restart buzz) | needs a full DMA channel; `dma_full_channels` probe result from the phone | handler and tests in the emulator |
| 2 | ~~Watchdog~~ written, the reset works on the phone (19.8 s); long runs with it on still have to prove the 20 s period is safe | phone | no |
| 3 | SD 4-bit bus and high-speed, then SD DMA | none for 4-bit (SDHCI standard bits) | emulator SD model |
| 4 | ~~Vibration motor~~ and keypad light: done, both work on the phone | - | no |
| 5 | FM radio | trace of stock `<Fm Sts>` path | **phone**: works, also into a Bluetooth headset (2026-12-24, E-BT-39); a wired headset is the antenna, without it a little crackle |
| 6 | Microphone / headset audio | audio-in path trace | no |
| 7 | ~~JPEG decoder~~ works on the phone (docs/JPEG_HW.md); ~~LCDC layers, rotation, dithering, writing the frame to memory~~ work (docs/LCD_LAYERS.md); ~~Motion-JPEG films~~ play with sound (apps/video); ~~JPEG encoder~~ films from the camera with sound (docs/CAMERA.md) | - | no |
| 8 | ~~USB mass storage~~ works on the phone | - | no |
| 9 | Deep sleep; RTC wake from off written, see above | phone | no |
| 10 | GSM/GPRS, SIM, DSP: calls in, SMS and GPRS work on 900 MHz (docs/GSM.md) | see the table at the top | protocol tests |
| 11 | ~~Bluetooth (Cortex-M4)~~ works on the phone (docs/BLUETOOTH.md) | see the table at the top | protocol tests |

Watchdog first flash: boot loop means a blocking step (SD scan, flash save, picture decode) is longer than 20 s, or the vendor left a shorter period running; switch it off in Tests. Test the reset itself with Tests > Watchdog reset test.

SD DMA first flash: a failed self-test is silent (falls back to PIO). To see which way it went, the Hardware page should show `SdCard::dma` (1 = works, 2 = off) and `four_bit`; that display is not written yet.

## service menu (dial `#*56767*#`) (2026-12-19)
The features are runtime switches now (all off at boot), so one flash exercises everything and nothing can break boot.
| Entry | What it shows |
|---|---|
| SD card speed | per bus mode (1-bit old, 4-bit, 1-bit DMA, 4-bit DMA, 4-bit high-speed, 4-bit HS DMA): read KB/s, write KB/s (64 KiB file through FAT), and whether the data read back equal (`OK`, `BAD rd`, `BAD wr`); `n/a` = the card or wiring refused the mode |
| Colour depth | RGB565 vs RGB666: bits per channel, KB per frame, ms per full frame (fps in the note) |
| Display speed | ms per flush for full / half / 1/8 / 1/32 of the screen in 565, 666 and 565 with the transfer fix off |
| Idle and sleep | asked vs measured ms for busy-wait and WFI sleep, watchdog state |
| Light sleep, Watchdog, SD bus mode | switches; the state is shown on the right |
| Watchdog reset test | stops feeding the watchdog; the phone must restart within about 20 s (gives up after 40 s and says so). Only in flash builds: RAM test builds (`ram-trial`) leave the switch out and answer "No watchdog on this phone" |
| Audio test, UI benchmark, Display test, Colour gradients, Hardware readings | the existing tests, moved here from Settings |

Checked in the emulator: all four tables fill with real measurements, switches change state. The emulator cannot do CMD24 writes or
CMD6, so write shows `fail` and high-speed `n/a` there; those two are only testable on the phone. SD DMA needs a 4 KiB bounce buffer in RAM.
SD bus mode, Light sleep and Watchdog are not saved: after a reboot light sleep is on, the watchdog off, the SD card in its fastest mode.
