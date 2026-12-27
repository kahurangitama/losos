---
source_path: docs/need_improve/PLATFORM_COVERAGE.md, docs/need_improve/TODO.md, docs/need_improve/DECISIONS.md, docs/need_improve/human-check-needed.md
source_rev: 08e3275
status: active
canon_ref: docs/guides/CANON.all.md
---

# Power: sleep, interrupts, watchdog, RTC alarm, power off, battery

## Scope & Layer

- `OS_HW_BRIDGE`, `soc:sc6531e`: drivers in `os/platform/sc6531/src`, reached through `Platform` (`os/hal/src/lib.rs`).
- `OS_CORE`: the event loop in `os/kernel/src/lib.rs` feeds the watchdog and asks for idle time.
- "phone" = the source records a run on an E281. Nothing was re-run on a phone in this audit.

## Contracts

| Part | Contract | Evidence |
|---|---|---|
| Interrupts | High vectors at `0xffff0000`. INTC0 `0x80000000` = lines 0..31, INTC1 `0x80001000` = 32..63: status `+0`, enable `+8`, disable `+0xc`, software `+0x10`. Level triggered. IRQs are open only while a handler is attached | phone, 2026-12-22 |
| Light sleep | `WFI`, at most `nap_ms` = 30 ms per step; 4 ms (busy) while USB storage, sound, call audio, FM, vibration, camera, Bluetooth or an HTTPS load is active. A key ends it. On at boot | phone: 10.0 ms for 10, 50.0 for 50 |
| Wake timer | GP timer 0 (line 4) is probed first; on the E281 it has no clock, so the system-timer alarm (`0x81003000`, line 24) is used. If both probes fail, sleep stays off and `idle` spins | phone |
| Background job | `task.rs`: one job, own 32 KiB stack, entered from the timer interrupt and never interrupted; the main program gets at least 4 ms between its turns; `light_sleep` then waits on its ticks | code |
| Watchdog | 20 s, ADI `0x82001040`; off at boot in release, on in a build tried from RAM. Register map: canon `watchdog.adi_map` | phone: reset after 19.8 s, 2026-12-24 |
| RTC | Counters `0x82001180..8c` (s, min, h, day), read until two reads agree. Never written: the OS stores an offset | code |
| RTC alarm | `ALM_UPD` `+0x20..2c`, enable `+0x30` bit 4, raw `+0x34`, clear `+0x38`. `RTC_SPARE` `+0x50` / update `+0x54`: low byte `0xa5` = may power on, `0xa4` = may not; high byte `0xbb` = clean power-off | phone: status 2.9-3.0 s after an alarm set 3 s ahead |
| Power off | `RTC_SPARE` -> LDO power-down bits (CAMD, RF, USB, SIM1, SIM0, SD, CAMA, BTPA) -> unlock `0x82001588` = `0x6e7f`, wait for `0x8000` (100 ms) -> `POWER_PD_SW` `0x82001418` = `0x1f`. If the unlock fails, the LDOs are restored and it returns | phone: goes dark; see Hypotheses |
| Battery | AUXADC channel 2, median of 7; calibration from efuse block 5 (default 3504 / 3008 = raw at 4200 / 3600 mV); separate charge and discharge curves from stock | phone: raw 2949 = 3813 mV, 53 % (stock 50 %) |
| Charger | `CHGR_STATUS` `0x8200155c`: any of bits 4:2 = connected. Bit 4 = constant voltage (4.06 V as we leave it): a nearly full battery or none, the readings are the same (2026-12-27), shown as charged. `os/kernel/src/charger.rs` knows of a battery once the phone ran without the cable or it took a current for 30 s. **Limit of 80 %**: `CHGR_CTRL0` `0x82001550` bit 0 stops the charger (stock `0x454ee`, `0x45506`), near the limit in turns of 10 min charging and 5 min rest, judged by the rested voltage: 3940 mV (75 %) and less is charged on. Never without a known battery: the phone would go off. Released at boot and before power off, so the limit holds only while the phone is on | readings: phone; limit: model of a cell only |
| Keypad light | `0x82001540`: level in bits 15:12, bit 11 = off; follows the screen | phone |

## Entrypoints & Refs

- vectors, dispatch, crash record -> `os/platform/sc6531/src/irq.rs`; crash screen -> `vendor/ergo/e281/src/main.rs` (`crash_screen`)
- light sleep -> `os/platform/sc6531/src/sleep.rs`; background job -> `task.rs`; watchdog -> `watchdog.rs`
- RTC, power off, battery, efuse, keypad light -> `power.rs`
- deep sleep test -> `deep.rs`, feature `sleep-test`
- policy -> `periph.rs` (`idle`, `nap_ms`), `os/kernel/src/lib.rs` (`next_event`), `os/shell/src/settings.rs` (`alarm_rtc`)
- service menu `#*56767*#`, not in a release -> `os/shell/src/tests.rs`, `testrun.rs`: Idle and sleep, Light sleep, Watchdog, Watchdog reset test, Interrupts, Idle hold

## Vendor evidence (`soc:sc6531e`, `ps.S`)

- Alarm set `0xe0c4`, disable `0xe1e2`; power off `0xa14`, `0x99e`; ADC conversion `0x1139c`; efuse read `0xafb6`; keypad light `0x117c8`.
- Deep sleep: entry `0x31f94`, one-time preparation `0x31d96`, gates `0x31cc0`; the halt runs from IRAM `0x40000000`.
- CPU clock: selector read at `0x892`, 208 MHz set once at `0x91d74`. The frequency manager ends in `0x11a38`, a bare `bx lr`: stock never changes the clock at run time.

## Hard Constraints

- An IRQ handler must not touch the analog die (ADI is command + data) and must quiet its own line. Main code sharing the ADI with the background job relies on the masking in `hw.rs`.
- A step longer than 20 s without `watchdog_feed` resets the phone when the watchdog is on.
- Leave 200 ms between RTC-domain writes (`RTC_UPDATE_MS`); a second write before the first arrives is lost.
- Efuse: only the read command, ever.
- Light sleep, watchdog and SD bus mode switches are not saved; a reboot restores the defaults.

## Open Hypotheses

- **Fault:** switched off without a cable, nothing but holding the red key 8-12 s starts the phone: not the key for 5 s, the cable or the alarm. Same with `POWER_PD_HW`, with RC calibration, and without an alarm set. Contradicts the comment on `power_off` in `power.rs`. Check: compare with a stock power-off. Log: `.scratch/platform-coverage/issues/03-alarm-power-on.md`.
- Deep sleep never ran on a phone. Check: `sleep-test`, stages 1-4 in order. Open: RTC wake (line 36), automatic entry, DSP state. Ticket 08.
- Data abort path of the crash screen is untested: all 4 GiB are mapped, so stray accesses do not fault. Check: map one section as no-access.
- Watchdog in long daily use is unproven. Check: a day with the switch on.
- Battery percentage is not smoothed; curves are fixed to the E281 cell (4.2 V). Check: move them next to the board definition before a second phone.
- Consumption was never measured, for sleep or for moving wallpapers. Check: "Idle hold (power meter)".
