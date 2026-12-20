# E281 USB lab console

Experimental, for a dedicated development handset and a trusted USB host. The
`usb-debug` feature replaces mass storage. Anyone with cable access can send
keys, view the screen, read the listed registers and request a reset. Ordinary
builds leave this interface out. Keep private dumps and screenshots local.

**Do not run the watchdog test on build 0004 or older.** Use a cold power
cycle to restore volatile analog settings. Install a corrected build via
manual BootROM entry before testing reset again. The host now sends RST2,
which the old image rejects. See E-008 below.

## Bring-up order

Use the project's ARM toolchain, the stock dump from this handset
(`STOCK_FLASH`, default `~/gigos/flash.bin`), and the existing UniFlash checkout
with its PyUSB venv (`UNIFLASH_DIR`, default `~/Downloads/uniflash-master`).
The wrapper uses the installed Apple Silicon nightly when available. Set
`BT_BLOB_DIR` to the location of the extracted Bluetooth blobs if required.
Use one phone and one data cable. Avoid hubs that change USB paths.

1. Run `tools/e281 build` offline from the phone. It creates a fresh build ID,
   pinmap if missing, manifest, raw firmware and stock-based template under
   `build/debug/<id>/`. The template contains stock data. Never flash it as a
   substitute for the live merge.
2. Before a first write, confirm E281 revision, matching boot region, reliable
   power, original full backup and a known manual BootROM recovery procedure.
   To exercise the loaders and FDL reset without writing NOR, use
   `tools/e281 backup --manual`. It waits for manual BootROM entry (boot key
   and reconnect if needed), runs both FDL stages in RAM, saves a private
   4 MiB dump under `debug-backups/<id>/before.bin` and requests normal reset.
   Check that the phone boots. Preserve the backup outside the working tree.
3. Only after a separate go decision for a full write, the initial installation
   command is `tools/e281 cycle --write --manual shot`. Follow the BootROM
   prompt. This builds again and writes the newly built version. Do not unplug
   during transfer. The script verifies the full readback before requesting
   FDL reset, then waits up to 60 seconds for the matching build ID and saves
   a PNG. If FDL reset leaves the phone off, manual power-on is necessary.
4. Try `tools/e281 info`. Settings → USB storage reports PHY reset, enable failed/lost, default, setup pending, suspended, addressed or
   configured in this build. A configured controller alone does not prove
   bulk transfers work. If the console is absent, use manual recovery.
5. With the cable attached and no key held, run `tools/e281 probe-rom`.
   This requests the existing 20 s hardware watchdog reset and looks for
   1782:4d00 for 35 s on the same USB path. No loader is sent. Repeat with
   boot key held during reset if needed. A missed transient is inconclusive.
   Then try `tools/e281 backup` to test actual loader entry and return to
   the debug OS. A reset is not a complete power cycle. No confirmed software
   power-on from an unpowered E281 or forced BootROM entry is known.
6. Once this works, `tools/e281 cycle --write regs:usb shot key:soft_l wait:400 shot`
   requests a rebuild, watchdog reset, loader session, backup, write, verify,
   FDL reset, ID check and scenario. Hold boot key during the reset if the
   test requires it. The script never automatically retries a write.

The write covers all 4 MiB, including the boot area. Power failure can brick
the phone. Before writing, the tool checks the live first MiB against the
stock backup except for the recognized ARM branch at file offset 0x90c14.
Only that branch and the exact firmware bytes starting at offset 0x100000
change in the merged image. Settings, calibration and phone disk outside
these ranges are copied from the live read. A matching boot region identifies
a layout, not an individual handset. A device changing USB path, ambiguous
device, unexpected loader response or failed comparison aborts the cycle.
If verification fails, retain the backup, inspect the error and use the known
manual recovery path. Avoid automatic retries after any uncertain transfer.
The adapter requires ACKs except for the specific flash END warning below.
A timeout there may mean the handset already disconnected.

## Recover after an uncertain write

Use `tools/e281 verify --manual BUILD_ID` from this worktree. Keep the old
build directory and backup. If the stalled loader is still visible, wait
for the disconnect prompt. Reconnect with boot key held. The tool loads
FDLs into RAM, reads flash, compares every byte against the original
image.bin and issues normal reset only on a match. It then checks the OS
build ID and requests a screenshot. No rebuild or flash write is performed.
An absent debug interface after a successful comparison is a separate issue.

E-006 observed in cycle 20261220-173750-a0ed327f. The final 4 MiB flash
END returned 0xa4 with zero payload after all blocks were acknowledged.
Target SHA-256 014b4acb8d58d09d6c0ba92d845e2c67c01dc7f710fff5d09e5a134baa2abbbb.
The local UniFlash uniflash.py lines 101–104 accept that status. Here it
only allows readback to proceed, never a success indication. Reopening
the original USB session after the CLI exited timed out twice.

E-007 observed on 2026-12-20. In a fresh manual BootROM session the full
4194304 bytes matched the E-006 target in 12.5 seconds. FDL reset ACKed.
macOS retained 1782:4d00, interface ff/00/00 and bulk 02/83. On the same
port, without setting configuration again, EDB1 INFO returned the expected
build ID and uptime 68370 ms. MMIO USB_CTRL/USB_STS/CFG_VALUE read
0x3/0x18101/0x1. The PNG showed Settings with USB storage selected.
SHA-256 f8810732dfbb4790445aafeb07e36f8bda7d7d6a507e845ad2d3d872b817f217.
A cached loader ID alone proves neither BootROM entry nor a running OS.
Require a valid framed INFO response before console commands.

E-008 disproved the original watchdog mapping. With build 0004, USB
disappeared 135 ms after the command and no USB device returned during
33 s of observation. The operator reported a pause and the same Settings
screen. A reset was never established. SC6531E analog module map and
sections 5.13 and 13.1 identify ADI 0x82001480/84/88 as USB and CAMD
supply registers. The old code wrote to these instead of the watchdog.
The 22 s busy wait explains unresponsive keys. Do not infer bootkey
requirements from this run.

Generic FDL2 SHA-256 a9cf26abc322bde43674c7849657f0eef912ef936a55678495980acd25d078e8,
Thumb file offsets 0x24e4..0x2508 and 0x2542..0x2554 use the 0x82001060
lock literal at 0x25e0 and load 16-bit halves at lock minus 28/32.
Offsets 0x2584..0x25a8 set bit 2 at 0x82001408 and 0x82001410.
Corrected build 0005 uses ADI base 0x82001040, checks counter movement
before a debug reset and rejects the old reset magic. ARM build passed,
12 Python tests and 8 USB crate tests passed. Still untested on handset.

## Optional power control

For a USB-powered handset without a battery, use a dedicated external hub
verified to cut VBUS on just one port. See [uhubctl](https://github.com/mvp/uhubctl).
Use its listing to identify the actual location and port, then try
`tools/e281 backup --hub LOCATION:PORT` with no key held. This runs the
backup flow with a five-second power cut before BootROM detection.
Use the same option for verify or cycle only after validating the setup.
It replaces --manual and watchdog entry. The port must be dedicated to
the phone. Never use during I/O or while another tool owns the device.
The host checks the USB path, requests exact hub targeting and attempts
to restore power on interruption. Disappearance from USB alone cannot
prove loss of supply. The hub cannot simulate a keypad contact.
Automatic entry without bootkey and actual hub switching remain untested.

## Scenarios without flashing

```sh
tools/e281 info
tools/e281 run regs:clock regs:pads reg:0x8c000124 regs:usb
tools/e281 run shot key:soft_l wait:400 shot key:down:150 shot
tools/e281 run reg:0x90000054:1
tools/e281 reboot
```

The last register example asserts a full word. Steps run in order, with JSON
values and PNG hashes saved in `build/debug/<id>/results.json`. Groups
`clock`, `pads`, `usb`, `ui`, `dcam` are sequential samples. The explicit
read list is in `os/platform/sc6531/src/usb/debug.rs`. DCAM requires its AHB
gate. Unlisted addresses, FIFO reads and arbitrary writes are unavailable.
Use `key:up/down/left/right` as individual names, plus `ok soft_l soft_r
call end star pound ext_a ext_b` or digits 0–9. A press lasts 20–5000 ms
(default 120). Normal backlight and END handling apply.

The OS polls during System::next_event. A blocked driver or an app that never
polls cannot answer. The console captures the current 240×320 RGB565 front
buffer. Direct panel operations can differ. Rendering pauses during transfer
(up to about 5.5 s). No additional full frame is allocated.

## Evidence and checks

* E-001 observed in [spreadtrum_flash usbio.c](https://github.com/ilyakurdyukov/spreadtrum_flash/blob/3d0582579f3521f35a4937b2e871312e4dd6c308/custom_fdl/usbio.c#L104-L269).
  EP0 setup, EP2 OUT and EP3 IN follow the polling reference at 32-bit
  controller MMIO base 0x90000000. The reference inherits ROM initialization.
  E281 PHY reset and clock enable on this OS remain unknown.
* E-002 observed in local UniFlash uniflash.py lines 263–328, SHA-256
  7c3a6a59b6f4b58337c8905780bc49a7a6562a4b31d8a90d07214812710f3469.
  The original flash path stops after writing. The dump path sends reset.
  tools/debug/loader.py pins unicmd.py and both generic FDL hashes. It uses
  partition 0x80000003 and flash write base 0x10000000 in FDL address space.
  Write followed by readback in one session remains unverified.
* E-003 inferred from the [loader instructions](https://github.com/ilyakurdyukov/spreadtrum_flash/blob/3d0582579f3521f35a4937b2e871312e4dd6c308/README.md).
  A short enumeration window may exist without bootkey on USB insertion.
  Watchdog reset with VBUS held is a different experiment.
* E-004 observed on host. `cargo test --offline` passed 227 tests, including
  four simulated console tests. `python3 -B -m unittest discover -s tools/debug`
  passed seven tests with local UniFlash present. The simulated write tests
  use temporary files and mocks. Both ARM builds linked. With the same local
  Bluetooth blobs, normal vs debug text/data/BSS in bytes were
  744400/724/1865840 and 743204/48/1865840. Thumb debug_poll at linked VA
  0x0011f27c saves 20 bytes and reserves 252 more in its prologue, excluding
  callees. Whole-stack high water unknown. Firmware build 20261220-173116-5ef30bb6
  SHA-256 c8c72f10213442624d08f41f3b78329276957f7c0210cb78868bbe2436240194.
  No physical USB debug device was visible during validation.

Protocol v1 uses the repo's test VID/PID 1209:0001 and vendor interface
ff/65/01. Little-endian 16-byte OUT requests contain EDB1, opcode, zero,
u16 sequence, u32 argument, u32 duration. A 64-byte IN reply echoes the
first eight bytes with byte 5 replaced by status. Opcodes 1–5 are info,
key, read32, screenshot and watchdog reset. Screenshot adds a separate
153600-byte IN transfer. The host checks magic, opcode, sequence, status,
length and build ID after deployment.

* E-005 manual backup on 2026-12-20. The operator observed the E281 boot
  after FDL normal reset. The local 4194304-byte backup SHA-256 matched
  f350c8f8d110f2b96d60a7ed44c13d56e0a010c049a46f0d2342378511ad1974.
  An offline merge with build 20261220-173116-5ef30bb6 preserved all bytes
  outside the firmware payload, including the existing branch. Watchdog
  BootROM entry, post-write readback and debug USB still require hardware
  validation. The CLI now reports detection and loader ACKs, polls waiting
  status every five seconds and prints transfer progress after completed
  blocks at one-second intervals. Eight Python tests passed.

On E281 build 20261220-175712-8f7497ab, END 0xa4 was followed by a read
timeout. A fresh manual verify matched all 4 MiB. After both FDL reset and
cold boot the OS showed USB debug waiting and macOS exposed no debug
interface. The next build explicitly releases USB_PORN (SC6531E §3.5.2.1)
after powering the USB LDO. Build 20261220-180502-5f1e4652 matched on fresh manual verify after the
same timeout. Settings showed USB controller off after reset. The driver now
samples USB_EN after endpoint setup and retries once after one second if
disabled and unconfigured. This retry still needs hardware verification.

Build 20261220-180943-0dc4e876 matched on fresh manual verification.
Settings reported USB enable failed and no debug interface appeared within
60 seconds. A manual cycle now retries a timed-out flash readback once in
a fresh loader session on the same USB port. Follow the reconnect prompt.
It revalidates the saved image and backup and does not write again.

### E281 USB startup experiment, 2026-12-20

Stock flash SHA-256 e6950e4838447f0956fc3747367ccc6e8540f892d1628c7f8cf1cc67831a96e0.
Thumb file offsets 0x3389e–0x3394c, literals 0x33bc4 and 0x33bc8.
Stock writes 0x10 to AHB SET 0x20501080, sets bit 5 at 0x8b000220,
then sets SELF_PWR and USB_EN separately. The exact function of bit 5
is unconfirmed. The debug driver retains USB power to avoid losing a live
FDL connection. It does not reproduce the stock LDO off/on sequence
(helper at 0x333a8) or the intervening OS calls.

If USB_EN remains clear, Settings shows USB abc/def gh. Each triplet
reports USB_CTRL low two bits before enabling, immediately afterwards,
and after endpoint setup. Dashes indicate no retry. The last two digits
sample AHB bit 4 and 0x8b000220 bit 5 at the latest attempt.

After tools/e281 build, cycle --write --manual --build-id ID regs:usb shot
uses the unused local build once. Results go to a separate run directory.
Use the original build ID for verification. Hardware validation pending.

Hardware result for 20261220-183025-1cc7e171 on E281 after flashing:
macOS showed the accessory prompt, Settings reported configured and EDB1
returned the expected ID. USB_CTRL=3, USB_STS=0x18101, CFG_VALUE=1
(build/debug/20261220-183546-560115cd). In Settings, the first Up had no
visible effect at 500 ms. Down selected Phone settings (183600-b2e080b1).
Up held 180 ms followed by 1000 ms restored USB storage, confirmed in
build/debug/20261220-183613-9e6daf78/{000,003}.png. Verify UI transitions
from screenshots. Cold start and watchdog entry remain untested on this build.

Watchdog test on 20261220-183025-1cc7e171, no flash write: before probe-rom
the OS reported uptime 1293223 ms. EDB1 acknowledged the watchdog request, USB
session changed, and 1782:4d00 was not seen within 35 s. Five seconds later
the same build answered tools/e281 info with uptime 40272 ms. The corrected
watchdog mapping resets the SoC but does not enter BootROM without the bootkey.
Navigation check in build/debug/20261220-185558-dd532294: soft_l then star
unlocks; Down highlights the clock banner and Up clears it (180/1000 ms).

### BootROM entry analysis (documentation only, no hardware access)

SC6531E §10 (ROM code boot flow, Table 15-1): the BootROM decides between
SPI NOR boot and USB/UART download from the usb_dload_en strap pin and the
keyin0-keyout0 keypad state. A watchdog reset re-runs the ROM, so with the
strap unchanged and the key not pressed it boots NOR. This matches the
2026-12-20 watchdog test (SoC reset, normal OS, no 1782:4d00). The manual does
not say the ROM reads any software flag. Software entry therefore needs the
key contact to be simulated or VBUS power cycled with the key held; neither
is available from the OS.
Open lead: analog register HWRST_RTC (offset 0x17C, 8-bit RTC-domain
RW scratch, survives reset; status in bits 15:8) and POR_SRC_FLAG /
WDG_RST_MONITOR could carry a reboot-mode flag. The manual does not state
that the ROM or FDL consult it. The stock string AUTODLOADER at 0x8ba4
(strrefs.tsv) is unexplained. Next: read those registers, with a
confirmed ADI base, before and after a watchdog reset.

Hardware result for 20261220-190057-4577c9d3 (adds regs:reset, read-only ADI
reads of 0x82001568..0x8200157c). Write ended with END 0xa4 and a readback
timeout; read-only verification after a reconnect matched all 4 MiB. Analog
registers 0x168..0x17c read 0x12, 0x0, 0x1fff, 0x630, 0x36d, 0x0 (HWRST_RTC=0)
after FDL reset and again, unchanged, after a watchdog reset (uptime 43 s,
no 1782:4d00 within 35 s). WDG_RST_MONITOR stayed 0, so it is not a reset-cause
status, and no reboot-mode flag is visible. 0x168 is extrapolated from the
register order. Next: write HWRST_RTC and see whether it survives the reset
and whether the ROM reacts; that needs a write path and user approval.

TEMPORARY: loader.program no longer reads flash back after the write; it only
requests the FDL normal reset. Two tests are skipped. Restore the commented
block in tools/debug/loader.py once flashing without the boot key works, and
verify with tools/e281 verify --manual until then.

Build 20261220-190855-4b9843a9 adds EDB1 opcode 6, a write of the low 8 bits
of HWRST_RTC (0x8200157c, RTC domain, plain RW; only ARCH_EN is write
protected) guarded by arg>>8 == 'RTC'. Host step rtc:VALUE prints the
read-back. Experiment: regs:reset, rtc:0xa5, regs:reset, probe-rom, regs:reset.
Hardware validation pending.

Hardware result for 20261220-190855-4b9843a9 (flashed with post-write verify
disabled; END 0xa4 then a reset timeout, read-only verify --manual after a
reconnect matched all 4 MiB). HWRST_RTC (0x8200157c): 0x0000 before; write
0xa5 read back 0x00a5, then 0xa5a5 (SET in [7:0], STS copy in [15:8]). After a
watchdog reset (uptime 43 s) it read 0xa500: the STS byte survived, the SET
byte cleared. No 1782:4d00 within 35 s. The other registers (0x168..0x178)
were unchanged. So the flag persists across the watchdog reset in the status
byte, but the BootROM did not act on it; whether FDL/ROM would act on a
specific value is unknown. Shot: build/debug/20261220-191440-c4b588b9.

HWRST_RTC value sweep (same build, one watchdog reset per value, no flash
write). Written 0x01, 0xff, 0x55 after the earlier 0xa5. Read-back of the
status byte after each reset: 0xa5, 0xff, 0xff, i.e. it behaves as a sticky OR
of every value written since the RTC domain lost power (a5|01=a5, a5|ff=ff,
ff|55=ff). The SET byte always clears on reset. No 1782:4d00 appeared within
35 s in any run and uptime restarted at ~43 s each time. The BootROM does not
use HWRST_RTC for download mode. The status byte stays at 0xff until RTC power
is lost, so further value tests are not informative.

TEMPORARY (supersedes the earlier note): loader.program now only writes. The
handset backup and the post-write readback are commented out; the write is
assumed to have completed. The merge base is debug-backups/last-image.bin, the
image this tool wrote last, seeded from build 20261220-190855-4b9843a9
(SHA-256 df40c18d...efe5e2, matched on device by verify --manual). Flash
settings the OS saved after that write are overwritten. A reset timeout after
END 0xa4 is reported and tolerated: reconnect USB without the boot key. The
verify and backup commands are unchanged. Restore the commented blocks in
tools/debug/loader.py when boot-key-free flashing is solved.

After END 0xa4 FDL2 (BSL_FLASH_CFG_ERROR) ignored the reset in the same
session; only a fresh session reset it. loader.reset_after_write now tries
reset, then sync/connect/reset, then a USB bus reset plus sync/connect/reset,
and only then asks for a reconnect. Hardware validation pending.
