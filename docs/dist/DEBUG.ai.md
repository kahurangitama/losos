---
source_path: docs/DEBUG.md
source_rev: 82aff71 # restored in the working tree over 2bfb851; code checked at 589ba80
status: active
canon_ref: docs/canon.ai.md
---

# USB debug console (lab)

## Scope & Layer

- `OS_HW_BRIDGE`: vendor USB interface in the running OS (keys, screenshots, register reads, reset) and the host tool that also backs up, writes and verifies NOR. Lab only, never in a release.
- Everything below is `soc:sc6531e`, board E281. Signed RAM images: `RAM_BOOT.ai.md`. Mask ROM: `docs/_reference/BOOTROM.md`.

## Contracts

**USB**: `1209:0001`, interface `ff/65/01`, bulk OUT `0x02`, IN `0x83`, 64-byte packets. After an FDL reset macOS may keep the loader identity (`1782:4d00`, `ff/00/00`); only a valid INFO reply proves the OS is running.

**EDB1 request**, 16 bytes little-endian: `"EDB1"`, `u8` op, `u8` 0, `u16` seq, `u32` arg, `u32` duration.
**Reply**, 64 bytes: first 8 request bytes with status at byte 5, data from byte 8. Status: `0` ok, `1` unsupported, `2` key already held, `3` watchdog did not start.

| op | Action | Host step |
|---|---|---|
| 1 | info: `u32` uptime ms, `u16` width, `u16` height, build ID (max 48 bytes) | `info` |
| 2 | key press: arg = key code, duration 20..=5000 ms | `key:<name>[:ms]` (default 120) |
| 3 | read one listed register | `reg:`, `regs:` |
| 4 | screenshot: size, then a separate 153600-byte RGB565 IN transfer | `shot` |
| 5 | watchdog reset; arg must be `0x52535432` (RST2) | `reboot`, `probe-rom` |
| 6 | write the low 8 bits of `HWRST_RTC`; arg = `0x525443 << 8 \| value` | `rtc:<value>` |
| 7 | RAM boot role and key; `ram-resident`, `ram-trial` only | `ram-cycle` |
| 8 | word of the last camera register snapshot (RAM copy) | `snap` |
| 9 | entry of the last USB storage session log | `msclog` |
| 10..=18 | driver bring-up, `ram-trial` only | `btlast` = op 10 |

- Register groups: `clock pads bootpads reset usb ui dcam`. `reg:<name or addr>:<expected>` compares the full word and stops on a mismatch.
- Writes: op 6; in `ram-trial` also ops 11 + 12, FM registers only. There is no arbitrary write.
- **NOR image**, 4 MiB: live handset dump + ARM branches at `0x90b34` (our start) and `0x90c14` + firmware in `0x100000..0x300000`. Everything else comes from the live dump.

## Entrypoints & Refs

- Console, read list (`sample`), opcodes -> `os/platform/sc6531/src/usb/debug.rs` (`Console::initialize`, `poll`)
- Controller hand-over -> `os/platform/sc6531/src/usb.rs` (`MSC_OWNS_USB`, `detach`, `restart`), `os/platform/sc6531/src/periph.rs` (`usb_open`, `usb_poll`, `usb_close`)
- HAL seam -> `os/hal/src/lib.rs` (`debug_poll`, `debug_status`); called from `os/kernel/src/lib.rs` (`key_change`)
- Watchdog -> `os/platform/sc6531/src/watchdog.rs` (`arm_debug_reset`)
- Host CLI -> `tools/debug/e281.py`, loader and merge -> `tools/debug/loader.py` (`compose`, `program`, `verify_reset`), wrapper `tools/e281`
- Tests -> `os/usb-msc/tests/console.rs`, `tools/debug/test_debug.py`
- Release check -> `tools/check_release.sh`

## Hard Constraints

- Only `cycle --write`, `flash --write` and `hook-write` write NOR. Ask the user before each.
- Never repeat a write after a timeout. `END 0xa4` is not a verification; use `tools/e281 verify --manual <id>`, which only reads.
- A readback timeout inside a manual or CALL-entry write triggers one automatic read-only retry. With `--hub` it does not.
- The loader accepts only the pinned SHA-256 of `unicmd.py`, FDL1 and FDL2, and refuses a live boot region (first 1 MiB) that differs from the stock dump outside known patches.
- One controller: USB storage takes it from the console (`MSC_OWNS_USB`). The console is silent during the session and re-enumerates after it. A session no computer picks up ends after 20 s.
- Leaving the bus needs the USB LDO off (`0x8200147c` bit 0 = 1). Clearing `USB_EN` or PHY reset is not enough for macOS.
- Start order: AHB clock bit 4 -> `0x8b000220` bit 5 -> LDO on -> PHY reset released (`0x8c000000` bit 0) -> `SELF_PWR` -> `USB_EN`. One retry after 1 s if `USB_EN` did not stick.
- Watchdog block is ADI `0x82001040` (LOCK `+0x20`, unlock `0xe551`); write LOAD_HIGH before LOAD_LOW. `0x82001480/84/88` are USB and camera supplies: builds 0004 and older wrote there, do not run the reset test on them.
- A watchdog reset reaches BootROM only with CALL held through it (~20 s). Without CALL the OS boots again.
- The console runs inside the event loop: a blocked driver or an app that does not poll cannot answer. A screenshot stops rendering for up to about 5 s.
- Dumps, backups and screenshots are private: `build/` and `debug-backups/` stay uncommitted.

## Open Hypotheses

- Meaning of `0x8b000220` bit 5: stock sets it before `USB_CTRL`. Check: start with the bit clear and read `regs:usb`.
- The `USB_EN` retry has only been tested on the host. Check: a cold start that shows `USB abc/def gh` with digits in the second group.
- `--hub` power cut: never run with a real hub. Check: `backup --hub` on a handset without a battery.
- Mass-storage `power_on` and `close` change the LDO with plain `clr`/`set`, so the read skips the ADI command that `adi_read` uses. Check: read `0x8200147c` with `adi_read` after `close`. `[DRIFT_VS_CANON]` `audio.adi_bus`
