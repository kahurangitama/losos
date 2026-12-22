# Platform coverage: what the OS uses of the SC6531E, and what is next

Spec: `docs/sc6531/SC6531E-platform-capabilities.md`. Status 2026-12-19. "emu" = checked in the sc6531efm emulator only;
"phone" = checked on the E281.

## Done in this pass
| Item | State |
|---|---|
| Light sleep (`soc-sc6531e/src/sleep.rs`, switch in Settings > Tests) | emu: same screen after 15 s, 25.4 M instructions instead of 45.0 M. Not on the phone. Off by default. |

| Hardware watchdog (`watchdog.rs`, switch in Settings > Tests, `Platform::watchdog_feed`, fed by the kernel event loop) | Builds, emulator boots with it and shows the same screen (the emulator has no watchdog, so the reset itself is untested). `make test` passes. Not on the phone. Off by default. |

| SD 4-bit bus (`periph.rs` `try_4bit`, switch "SD bus mode") | emu: ACMD6 is issued, block 0 reads back equal, screen unchanged. The emulator ignores the bus width, so only the sequence is checked. Not on the phone. Off by default. Falls back to 1 bit if the read-back differs or errors (DAT1-3 not wired or not muxed). Gain is small until SD uses DMA: PIO is CPU-bound. |

| SD DMA reads (`periph.rs` `read_dma`, `dma_selftest`, `cpu::flush_inval_dcache`, switch "SD bus mode") | emu: block 0 by SDMA equals the PIO read, 45 DMA reads in a boot, same screen, `tools/emu_test.py` gives 12 ok / 3 FAIL with and without all four features (the 3 FAILs are the `keys` app checks and exist without my changes). Multi-block (CMD18) DMA was not exercised, the emulator has no data cache so cache handling is untested. Not on the phone. Off by default. Self-test per card: DMA stays off unless block 0 by DMA equals block 0 by PIO. 8 KiB bounce buffer, reads up to 16 blocks, larger ones stay PIO. |

First flash with `wfi-idle`: the only unproven part is the interrupt-controller routing (channel 4 -> core). The timer itself is
probed first and sleeping is disabled if it fails the probe, but a wrong routing would make the first `WFI` not return (phone looks frozen
on the first idle). Test: Settings > Tests > Light sleep. It is off at boot, so a freeze only happens when you switch it on (battery out to recover).

## Order of the remaining work (what each one needs)
| # | Item | Blocked on | Can be built and checked without the phone |
|---|---|---|---|
| 1 | Interrupt vector + handler, then IRQ-driven audio ring buffer (fixes the DMA-restart buzz) | needs a full DMA channel; `dma_full_channels` probe result from the phone | handler and tests in the emulator |
| 2 | ~~Watchdog~~ written, see above; needs the phone to prove the 20 s period is safe | phone | no |
| 3 | SD 4-bit bus and high-speed, then SD DMA | none for 4-bit (SDHCI standard bits) | emulator SD model |
| 4 | ~~Vibration motor~~ driver written (docs/VIBRATOR.md), phone test pending; keypad LED (analog die 0x8200_1540, `KPLED_CTRL`) | phone | no |
| 5 | FM radio | trace of stock `<Fm Sts>` path | no |
| 6 | Microphone / headset audio | audio-in path trace | no |
| 7 | Camera + JPEG engine, rotation, LCDC layers | sensor model, trace | no |
| 8 | USB mass storage | first run on the phone (USB LDO and clock registers unknown) | draft exists |
| 9 | Deep sleep, RTC wake from off | needs 1 first | no |
| 10 | GSM/GPRS, SIM, DSP | very large; DSP command format + RF calibration | SIM driver runs on the phone, no card read yet; SMS formats host-tested (docs/GSM.md) |
| 11 | Bluetooth (Cortex-M4) | no M4 image found in stock flash | no |

Watchdog first flash: boot loop means a blocking step (SD scan, flash save, picture decode) is longer than 20 s, or the vendor left a shorter period running; switch it off in Tests. Test the reset itself with Tests > Watchdog reset test.

SD DMA first flash: a failed self-test is silent (falls back to PIO). To see which way it went, the Hardware page should show `SdCard::dma` (1 = works, 2 = off) and `four_bit`; that display is not written yet.

## Settings > Tests (2026-12-19)
The features are runtime switches now (all off at boot), so one flash exercises everything and nothing can break boot.
| Entry | What it shows |
|---|---|
| SD card speed | per bus mode (1-bit old, 4-bit, 1-bit DMA, 4-bit DMA, 4-bit high-speed, 4-bit HS DMA): read KB/s, write KB/s (64 KiB file through FAT), and whether the data read back equal (`OK`, `BAD rd`, `BAD wr`); `n/a` = the card or wiring refused the mode |
| Colour depth | RGB565 vs RGB666: bits per channel, KB per frame, ms per full frame (fps in the note) |
| Display speed | ms per flush for full / half / 1/8 / 1/32 of the screen in 565, 666 and 565 with the transfer fix off |
| Idle and sleep | asked vs measured ms for busy-wait and WFI sleep, watchdog state |
| Light sleep, Watchdog, SD bus mode | switches; the state is shown on the right |
| Watchdog reset test | stops feeding the watchdog; the phone must restart within about 20 s (gives up after 40 s and says so) |
| Audio test, UI benchmark, Display test, Colour gradients, Hardware readings | the existing tests, moved here from Settings |

Checked in the emulator: all four tables fill with real measurements, switches change state. The emulator cannot do CMD24 writes or
CMD6, so write shows `fail` and high-speed `n/a` there; those two are only testable on the phone. SD DMA needs a 4 KiB bounce buffer in RAM.
SD bus mode, Light sleep and Watchdog are not saved: they are off again after a reboot.
