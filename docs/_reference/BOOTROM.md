# SC6531E ARM9 reset and download investigation · E281

Scope is the ARM9 mask ROM. The external SPI NOR image, IRAM FDL1 and the
Bluetooth Cortex-M4 ROM are separate artifacts. References below use the local
SC6531E_clean.pdf in ~/gigos/doc_sc6531e, PDF pages 75–76 and 814–815.

## Confirmed result

A watchdog reset with CALL held reached the USB downloader on this E281
without a cable change. The host received the actual ROM version, not merely
a matching VID/PID. No software-only reboot flag was established.
For the reproducible test see the hardware table below.

## Entry decisions from the specification

1. §10.2 checks the production PTEST path first. Function DMA copies to IRAM,
   remaps and transfers to address zero. This path was not exercised.
2. The next decision depends on secure boot. The prose on the enabled branch
   is incomplete. No inference about this handset's fuse settings follows.
3. For the normal download selection in Table 15-1, low usb_dload_en OR
   a closed KEYIN0–KEYOUT0 contact selects USB. With high strap and open
   contact the UART identification window precedes SPI NOR. The UART text
   gives inconsistent counts for 0x7e. Neither the exact threshold nor the
   sampling interval can be established from this table alone.
4. §5.2.1 Table 5-1 maps 88 KiB IROM to 0x00000000..0x00015fff at remap=1
   and 0x10000000..0x10015fff at remap=0. External memory occupies the
   opposite window. The FDL read uses the low alias before NOR boot.
   §5.3.2 explicitly includes non-boot code in the 88 KiB.

## Pins and peripheral inputs

| Signal | Pin and mux | Meaning |
|---|---|---|
| KEYOUT0 | U8, 0x8c00013c, GPIO6 | Reset output low |
| KEYIN0 | U5, 0x8c000148, GPIO11 | Reset input pulled high |
| GPIO bank 0 | 0x8a000000 DATA, +4 DMSK, +8 DIR | Bits 6 and 11 if GPIO function selected |
| Keypad | 0x87000000 CTRL, +8 RAW, +0x2c STATUS | Confirmed ROM reads at 0x2094 and 0x2096 |

See §3 pin tables, §5.17, os/platform/sc6531/src/{board,periph}.rs.
E281 maps col 0 row 0 to CALL in vendor/ergo/e281/src/main.rs.
A synthetic OS key event cannot close the physical contact at reset.
The public custom_fdl/channel.c reads bits 15:8 of 0x8b000228 as a channel
indicator. That use does not establish it as a mode request.

## Captured revision and evidence

2026-12-20 17:53:54 UTC, E281, manual USB boot with key, RAM reader only.
Two 90,112-byte scans agreed byte for byte. The low window differs from NOR,
has an ARM vector table, consistent IRAM relocation and the observed USB
version string. Local artifacts relative to build/bootrom/20261220T175354Z/

- irom.bin SHA-256 6b0b520002dd9bda5d9c10b2efa582c0bee3ef9dc4ca7006be611dc481f1b3e8
- capture.json, irom.arm.txt, irom.thumb.txt, words.txt
- Reader SHA-256 b62ca474eb63cc555f942a92d90a66456a15104eda566fcb3239128e75c69053
- Reader entry samples 0x8b00035c/360/364 = 0x36320000/0x53433635/1,
  consistent with chip ID 0x65620001. Both pad words were 0x82000.
  The channel register was 0x5a00. These are post-selection values.
  Capture began disconnected, so prior EDB1 identity was not bound to a port.

## Reconstructed execution path

Addresses are byte offsets with ROM mapped low. Thumb entry addresses
below omit the state bit. Names describe observed roles, not debug symbols.

| Offset | State | Evidence and next step |
|---|---|---|
| 0x0000, 0x0020 | ARM | Reset loads PC from 0x54. SVC, interrupts masked, SP = 0x40001d24 via 0x4c and 0x2bcc. |
| 0x0058–0x0120 | ARM | Relocation tables at 0x2bd4 and 0x2bf8. Copy 32 bytes from 0x2c10 to 0x40000004. Zero ranges include 0x40000024..0x40001dab. |
| 0x278c–0x27a8 | ARM | Runtime startup. PC-relative displacement at 0x27b8 resolves to 0x1e33, BX enters Thumb. |
| 0x1e32, 0x20c8 | Thumb | Early dispatch checks 0x205000e0 bit 2. Set branches via 0x2b1c to the IRAM stub calling the pointer at 0x20500164. Consistent with PTEST, not tested. |
| 0x22e8 | Thumb | Early peripheral init includes UART at 0x1fa4, keypad at 0x1fdc and NOR at 0x2294. |
| 0x1e68–0x1e7e | Thumb | Flush UART RX at 0x1c54. Boot policy at 0x2112 gates download selection. Zero calls 0x1e0c. Nonzero or selector return proceeds to 0x1c16. |
| 0x1e0c | Thumb | UART identification at 0x1cd2 **precedes** USB decision at 0x2080 on this revision, unlike the prose in §10. |
| 0x1c16, 0x2b10 | Thumb, ARM | Normal NOR handoff after policy and optional retained-image checks. BX 0x40000015 runs the relocated stub from 0x2c20. It writes zero to 0x205000e0 and calls address zero in ARM state after remap. |

### UART and USB selection

0x1f7c double-reads the 1 ms system counter at 0x81003004 (§5.11).
0x1c7a counts 0x7e on each UART separately, without clearing on intervening
bytes. 0x1cd2 selects at least three on one channel. It checks 0x84000000
first, then 0x83000000 (RX +4, status +0xc), and gives up when elapsed
time exceeds 80 ticks. The UART handlers use channel codes 0x6a and 0x7a.

Keypad setup at 0x1fdc ORs 0x80040 into 0x8b0000a8 and pulses bit 0 of
0x8b000068. The controller base is 0x87000000.

| Offset | Register | Boot operation |
|---|---|---|
| +0x10 | CLR | Write 0xfff at 0x2006 |
| +0x18 | POLARITY | Write 0xffff |
| +0x28 | CLKDIV | Write 0 |
| +0x1c | DEBOUNCE | Write 15 |
| +0x00 | CTRL | Set bit 0 |
| +0x08 | RAW | Test slot 0 press bit 0 |
| +0x2c | STATUS | Test slot 0 column and row via mask 0x77 |

At 0x2080, bit 1 clear in 0x205000e0 immediately selects USB. Its
interpretation as usb_dload_en is inferred from Table 15-1. The physical
strap was not altered. Otherwise 0x1f90 waits 20 ms, then the decision is
`(RAW & 1) != 0 && (STATUS & 0x77) == 0`. The selector does not read
GPIO DATA or a key code from the OS. No direct GPIO6/11 sampling was found
in this decision. 0x201e clears keypad events and disables APB bit 6
before either downloader.

Without a matching key, 0x20aa checks a retained IRAM record via 0x1be0.
A recognized record declines USB. Otherwise 0x20b8 compares the NOR
header at 0x10000020 to 0x36353632 (matches stock E281). A match declines
USB. A mismatch selects the recovery branch. This was inferred statically,
not tested by modifying storage. Do not alter NOR for mode selection.

0x1dfc passes 0x5a to 0x230c, which writes 0x5a00 to 0x8b000228.
This is a result of selection. 0x16ec calls 0x169c to enable AHB bit 4
at 0x20500080, pulse reset bit 4 at 0x20500040, enable USB at 0x90000000,
configure endpoints and set bit 5 at 0x8b000220. 0x13f8 polls input.
An idle wait exceeding 16000 ticks sets a timeout flag. 0x1724 checks sync
and timeout. On sync, 0x1744 builds the version response from SPRD3 plus
NUL at 0x2bac. 0x1658 handles subsequent packets. A silent host can miss
the initial window.

### Hardware matrix

| Trigger | Observation | Confidence |
|---|---|---|
| Cold USB + boot key | ROM handshake, IRAM reader, two matching scans | Direct |
| Cold USB without key | EDB1 build 20261220-194104-93789f80 after reader power removal | Direct |
| FDL normal reset | OS resumed after verified readback in earlier sessions | Prior hardware logs, not a CPU-only reset |
| Watchdog without key | OS uptime restarted, no downloader observed | Prior hardware logs, transient not excluded |
| Watchdog + CALL, cable unchanged | EDB1 uptime 155561 ms before reset, USB session changed at 20.14 s, valid version SPRD3 plus NUL at 20.37 s | Direct, one trial |

After the CALL trial, power cycling without the key returned the same build
at uptime 3573 ms. Its manifest is in ~/sc6531e_os/build/debug under that
ID. The earlier console before manual acquisition reported a different build,
20261220-190855-4b9843a9. This investigation did not write flash.
Post-cold-boot read-only snapshot in build/debug/20261220-195454-939d63ee.
No independent CPU-only reset source was tested.

For an explicitly coordinated repeat, run
`~/Downloads/uniflash-master/venv/bin/python -B tools/bootrom/watch.py --watchdog`
from a live, non-inherited EDB1 connection. After acknowledgement hold CALL
through the reset until the version reply. Release, then power cycle normally
to exit. The test sends only version sync after reset. It consumes the
initial handshake, so do not run it ahead of a loader in the same session.

### Software-only feasibility

A software watchdog plus a physical key is confirmed. No direct read of
HWRST_RTC or a host-written channel request was identified in the traced
selector. The retained-image check is not a software USB request. A call
to a raw Thumb offset from the running OS would have different mapping,
stack, IRAM contents, timer and peripheral state. No callable ROM ABI or
safe software-only entry is established. No direct jump was attempted.
The follow-up below exercises both RAM loaders and normal return.

### Earlier reset observations

See docs/DEBUG.md for build IDs and logs. Cold USB power with boot key
repeatedly reached a working loader handshake. Cold USB without the key
booted the OS. FDL normal reset returned to the OS after manual verification.
The corrected watchdog restarted uptime without observable USB download
enumeration over 35 s. A short transient is not excluded. HWRST_RTC SET
and STS at 0x8200157c (§13.1.1.96) showed apparent sticky high-byte OR.
The sweep did not isolate all four values. It provides no positive software
entry method and cannot rule out every flag. No deliberate strap changes.

The stock NOR string AUTODLOADER is at file offset 0xa64c4. The 0x8ba4
entry in ~/gigos/analysis/strrefs.tsv is code in NOR, not an IROM address.

## Local acquisition and review

Run sh tools/bootrom/build.sh using the local spreadtrum_flash-main/custom_fdl
sources for startup, linker and USB transport only. The tool excludes the
flash programming and eFuse handlers. Inspect the ELF and check its binary
digest against tools/bootrom/capture.py before use. GCC 16.2.0 produced
1248 bytes at 0x40004000 and 2056 B BSS at 0x40000000. Stack starts at
0x40009000. The reader stays in IRAM until power removal.

Start with the E281 debug console connected, or pass --disconnected with only the intended E281 to be attached. Run the following only when
ready for a manual cold boot on the same USB port. Disconnect after the
prompt, then reconnect with boot key held. After capture power cycle without
the key. Keep all dumps and listings private under ignored build/bootrom.

```sh
~/Downloads/uniflash-master/venv/bin/python -B tools/bootrom/capture.py
rom=build/bootrom/20261220T175354Z/irom.bin
python3 -B tools/bootrom/disassemble.py "$rom"
~/gigos/venv_emu/bin/python -B tools/bootrom/replay.py "$rom"
python3 -B -m unittest discover -s tools/bootrom
```

Two equal scans and matching metadata are necessary but insufficient for
ROM identification. Verify vectors, literal references and execution mode.
GNU objdump 2.47.20260726 produces both candidate listings, including data
misinterpreted as instructions. Do not execute candidate addresses.


Unicorn 2.1.4 replay starts at the normal selector 0x1e0c with synthetic
MMIO, clean IRAM and a stock header. It stops before transport or NOR
handoff. Nine checks passed including idle, low strap, CALL, wrong row,
wrong column, wrong slot, two sync bytes, UART1 priority over CALL and
UART0. It does not simulate electrical levels or measure wall-clock timing.

## Follow-up · 2026-12-20 · Software state and connected backup

§3.5.3 assigns USB download enable to the U1TXD strap. The pad table
lists U1TXD at offset 0x1b8. This establishes pin naming, not that software
can drive the sampled value through a watchdog reset. No pad was changed.
The capture does not prove that the routing on the E281 exposes that pin.

The offline replay now traces reads and writes from the normal selector
through its return or transport dispatch. With strap high, no UART input,
no key event and the normal E281 NOR header, all 20 combinations returned
to the NOR path. These were the Cartesian product of the following inputs.

- HWRST_RTC 0, 0x0100, 0xa500, 0xfe00 and 0xff00.
- Prior channel word 0 or 0x5a00.
- Empty IRAM record or the recognized record prefix at 0x40002000.

The selector reads the strap, timer, UART status, keypad event and slot,
and IRAM record prefix. Only an unrecognized prefix led to reading the NOR
header in these cases. It did not read the previous channel word or the
analog, GPIO or pin windows. A stale USB channel marker can remain after
selection of the NOR path. Do not use it alone to identify the active mode.
This trace starts after early init and boot policy. It cannot establish
reset retention, exclude earlier indirect effects or prove the final OS boot.

### Hardware trial with USB continuously attached

Run tools/e281 backup with a supported EDB1 build. Hold CALL when prompted
after watchdog acknowledgement, release on BootROM detection. The tool
loads FDL1 and FDL2 in RAM, reads NOR, validates the file on disk, requests
normal reset and compares the EDB1 build ID on the original USB port.

On the E281 the initial uptime was 403136 ms. Both loader handshakes
succeeded. The 4 MiB read took 12.5 s. Backup under
debug-backups/20261220-200415-86ab7f8e/before.bin has SHA-256
aeb0d5a077f21c57f652cf09bd3e8d88a35a2a69387b3f31a25ca064eb7fcafc.
The 747076-byte firmware region at offset 0x100000 matched firmware.bin
in ~/sc6531e_os/build/debug/20261220-194104-93789f80. These checks do
not constitute a second independent full-device read. The same build
returned at uptime 3507 ms. USB register and frame capture succeeded in
build/debug/20261220-200502-d72f0901. No NOR programming was attempted.

## Pad retention experiment · 2026-12-20

One E281, build 20261220-194104-93789f80, same physical USB port. The
operator held CALL for watchdog reset and again at USB power insertion.
The RAM probe snapshots registers before opening its own USB channel,
**after** mask ROM has selected download and handled the loader transfer.
Each pair of USB replies carries the same stored snapshot. Only one sample
was acquired per mode. The reader never writes pad configuration or NOR.

Both records in build/bootrom/pads-20261220-200834 (watchdog.json and
cold.json) agreed on all 14 words. The three chip words identify the same
revision as the IROM capture. For comparison the firmware column is the
embedded little-endian table in the running build's firmware.bin, not a
measurement of the live OS. The table is applied by hw::apply_pinmap.

| Address | Firmware table | Watchdog + CALL | Cold + CALL |
|---|---|---|---|
| 0x205000e0 | — | 0x3 | 0x3 |
| 0x8b000228 | — | 0x5a00 | 0x5a00 |
| 0x8c000004 | 0x43 | 0 | 0 |
| 0x8c000008 | — | 0 | 0 |
| 0x8c00013c, 0x8c000148 | 0x2014 | 0x82000 | 0x82000 |
| 0x8c00019c | 0x2044 | 0x82080 | 0x82080 |
| 0x8c0001a0 | 0x2094 | 0x82090 | 0x82090 |
| 0x8c0001b4 | 0x2045 | 0x82070 | 0x82070 |
| 0x8c0001b8, 0x8c0001bc | 0x2044 | 0x82070 | 0x82070 |

Bit 1 of 0x205000e0 is high in both snapshots. This is consistent with
key selection. §12.12.3.3 describes watchdog as a global reset. The pin
configuration observed after download does not retain the firmware table
values. This says nothing conclusive about pad levels at the instant of
strap sampling. ROM itself changes some pads before the snapshot, including
0x8c00019c and 0x8c0001a0 at Thumb 0x2054–0x207e.

The §3 mux tables list UART1 TX alternate functions on A2/U0RTS (GPIO35),
V5/KEYIN3 (GPIO14), and C15/SPI0_DO (GPIO24). The §3.5.3 strap name and
register label at +0x1b8 do not identify a bonded, controllable strap on
the E281 PCB. Do not infer which pin to drive from the signal name alone.
There is no demonstrated software-only route from these observations.

Reproduction requires coordinated physical key and cable handling.
Build with `sh tools/bootrom/build.sh pads` and inspect the ELF. The
1232-byte reader SHA-256 is
1116637886e45259a5178da37233280224cb9651c59215b613d029ad8c29463f.
Use UniFlash venv Python with `-B tools/bootrom/pads.py --compare`.
After the second capture power cycle without a key. EDB1 and USB registers
were verified after return (build/debug/20261220-200932-9400ebc3).

The new debug build 20261220-201013-86df840f adds
`tools/e281 run regs:bootpads` for a live OS baseline, excluding the three
chip ID words. Host-tested only. It was not installed in this trial.
