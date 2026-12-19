# SC6531E technical reference library
## Companion to SC6531E-platform-capabilities.md

Target: SC6531E / SC6531M documentation, with SC6531E and Ergo E281 as the engineering target. Compiled 2026-12-19.

This index links external documentation, specifications, datasheets and useful implementation references. It does not bundle external PDFs. The original SC6531E device specification remains authoritative for chip-specific registers and electrical limits; the actual board, part markings and measurements remain authoritative for populated hardware.

**Classification**
- **D** — documented platform technology; generic standard still does not prove every optional feature.
- **C** — conditional board component or firmware feature; identity or support needs verification.
- **R** — engineering reference/example, not proof of SC6531E support.
- **P0** — read before low-level driver/OS development; **P1** — subsystem driver work; **P2** — optional feature development.
- Sources marked *mirror* are publisher-authored documents hosted elsewhere. Some standards are archived, withdrawn, paywalled or login-gated. Links were researched, not all downloaded or parsed in full.

## 1. Processor, architecture and toolchain

| Priority | Class | Reference | Use and limitation |
|---|---|---|---|
| P0 | D | Arm [ARM926EJ-S TRM, DDI0198](https://support.arm.com/documentation/ddi0198/e) | Exact ARM9 application core; CP15, MMU, TLB, cache maintenance, write buffer, exception handling and debugging. |
| P0 | D | Arm [ARM Architecture Reference Manual, DDI0100](https://support.arm.com/documentation/ddi0100/latest) | ARMv5TEJ instruction sets, ARM/Thumb semantics, exception modes, registers and CPSR/SPSR. Do not import ARMv7-only instructions. |
| P0 | R | Arm [ABI for the Arm Architecture](https://github.com/ARM-software/abi-aa) | AAPCS32, AAELF32, DWARF; identify compiler/ABI variants in existing firmware, use soft-float as appropriate. |
| P1 | D | Arm [Cortex-M4 TRM, DDI0439](https://support.arm.com/documentation/ddi0439/b/Introduction) ([PDF mirror](https://pages.hmc.edu/brake/class/e155/fa23/assets/doc/DDI0439B_cortex_m4_r0p0.pdf)) | Secondary Bluetooth subsystem instruction set, interrupts, exception entry. Does not establish application ownership or FPU presence. |
| P1 | D | Arm [ARMv7-M Architecture Reference Manual, DDI0403](https://support.arm.com/documentation/ddi0403/latest) | M-profile exception model and memory attributes; separate from ARM926. |
| P1 | D | [DSP Group TeakLite architecture overview](https://www.edn.com/dsp-group-teaklite/) | Introductory DSP architecture lead only, not a complete instruction/register programming reference. Exact TeakLite core manual not located. |
| P0 | R | GCC [ARM target options](https://gcc.gnu.org/onlinedocs/gcc-4.5.4/gcc/ARM-Options.html) | ARM9 instruction target, Thumb and floating-point ABI; historical version, check locally installed compiler. |
| P0 | R | GNU binutils [linker scripts](https://www.sourceware.org/binutils/docs/ld/Scripts.html) | ROM/RAM mappings, VMA/LMA, vector placement, .data copy, .bss zeroing, heap/stack. |

## 2. Bus architecture, debug and electrical interfaces

| Priority | Class | Reference | Use and limitation |
|---|---|---|---|
| P0 | D | Arm [AMBA AHB, IHI0033](https://support.arm.com/documentation/ihi0033/latest/) and [AMBA 3 AHB-Lite, IHI0033A PDF mirror](https://www.eecs.umich.edu/courses/eecs373/readings/ARM_IHI0033A_AMBA_AHB-Lite_SPEC.pdf) | AHB-Lite transfer phases, ready/response, burst types and bus timing. The newer spec is not automatically the revision of the chip. |
| P0 | D | Arm [AMBA APB, IHI0024](https://support.arm.com/documentation/ihi0024/e/?sc_lang=en) | Peripheral bus transfer semantics; verify supported APB generation and optional signals. |
| P1 | D | Arm [Debug Interface Architecture v5, IHI0031](https://documentation-service.arm.com/static/622222b2e6f58973271ebc21) | Debug port, access ports, SWD and JTAG concepts. Board routing and debug accessibility remain unverified. |
| P1 | C | IEEE [1149.1 working group (JTAG)](https://grouper.ieee.org/groups/1149/1/) | Boundary scan/Test Access Port background, not proof of exposed handset JTAG pins. |
| P0 | D | Analog Devices [AN-877, SPI interface conventions](https://www.analog.com/media/en/technical-documentation/application-notes/AN-877.pdf) | CPOL/CPHA and serial framing examples. SPI has implementation variations; flash/LCD datasheets govern timing. |
| P0 | D | NXP [UM10204 I²C-bus specification](https://community.nxp.com/pwmxy87654/attachments/pwmxy87654/other/19118/1/UM10204.pdf) | Addressing, start/stop, ACK/NACK, clock stretching, timing; use documented SC6531E clock/routing limits. |
| P1 | D | NXP [UM11732 I²S bus specification](https://www.nxp.com/docs/en/user-manual/UM11732.pdf) | Audio framing, word select, clock and bit alignment. Do not confuse I²S with I²C. |
| P1 | D | TI [serial interface reference](https://www.ti.com/lit/an/scea065b/scea065b.pdf) | Electrical-level translation context for UART and other links; actual pad voltage must be measured/identified. |
| P2 | D | [IrDA Physical Layer v1.4](https://www.irda.org/standards/pubs/IrPHY_1p4.pdf) | Infrared coding, timing and transceiver layer; optical hardware must be populated. |

## 3. NOR flash and PSRAM

The standard SC6531E configuration is documented as 4 MiB packaged PSRAM and 4 MiB NOR, not interchangeable. The chip's serial-flash controller ceiling does not establish an upgrade path. Full Winbond part suffix and package are required to select the actual datasheet; a W25Q family marking alone is insufficient.

| Priority | Class | Reference | Use and limitation |
|---|---|---|---|
| P0 | C | Winbond [W25Q32JV product page](https://www.winbond.com/hq/product/code-storage-flash/qspi-nor/w25q-jv/?__locale=en&partNo=W25Q32JVSSIQ) and [32-Mbit JV datasheet PDF mirror](https://devzone.nordicsemi.com/cfs-file/__key/communityserver-discussions-components-files/4/W25Q32JV-RevI-05042021-Plus.pdf) | 4 MiB SPI NOR example; JEDEC ID, read/program/erase geometry, status, timing, voltage. Not confirmed exact part. |
| P0 | C | Winbond [W25Q32FV datasheet PDF mirror](https://media.digikey.com/pdf/Data%20Sheets/Winbond%20PDFs/W25Q32FV.pdf) | Older 32-Mbit family variant; distinguish from JV/JW. |
| P0 | C | Winbond [W25Q32JW product page](https://www.winbond.com/hq/product/code-storage-flash/qspi-nor/w25q-jw/?__locale=en&partNo=W25Q32JWBYIM) | Example of 1.8 V series; verify supply before connecting a programmer or replacement part. |
| P1 | C | Winbond [W25Q64JV datasheet mirror](https://media.digikey.com/pdf/Data%20Sheets/Winbond%20PDFs/W25Q64JV_RevK_3-10-21.pdf) | 8 MiB reference for potential larger NOR; not compatibility proof. |
| P1 | C | Winbond [W25Q128JV datasheet mirror](https://s3.amazonaws.com/snapeda/datasheet/W25Q128JVEIQ_Winbond_Electronics.pdf) | 16 MiB reference, upper extent of ordinary 24-bit byte addresses. |
| P1 | C | Winbond [W25Q256JV product page](https://www.winbond.com/hq/product/code-storage-flash/qspi-nor/w25q-jv/?__locale=en&partNo=W25Q256JVBIQ) | 32 MiB candidate study; address mode, boot ROM, package, voltage and register constraints must be validated. |
| P0 | R | JEDEC [JESD216 Serial Flash Discoverable Parameters, PDF mirror](https://www.taterli.com/wp-content/uploads/2017/07/JESD216.pdf) | SFDP structure to discover supported flash features where implemented; compare exact chip datasheet. |
| P1 | R | Micron [32-Mbit CellularRAM datasheet mirror](https://www.micro-semiconductor.com/datasheet/8b-MT45W2MW16PGA-70-IT-TR.pdf) | PSRAM concepts: asynchronous/page access, refresh and timing. This x16 example is NOT the confirmed SC6531E internal die or a substitute. |
| P2 | R | Infineon [S71VS/XS-R flash + PSRAM multi-chip package datasheet](https://www.infineon.com/assets/row/public/documents/non-assigned/49/infineon-s71vs-xs-r-mirrorbit-1.8-v-simultaneous-read-write-burst-mode-multiplexed-flash-and-burst-mode-psram-datasheet-en.pdf) | Example of co-packaged storage/RAM architecture; not the SC6531E package or electrically interchangeable. |

Outstanding: locate actual embedded PSRAM vendor/die documentation if anyone can establish its identity. Record package markings, flash JEDEC ID and SFDP before making upgrade claims. Read-only acquisition and identifier checks precede any write/erase.

## 4. Display interface, graphics and camera

| Priority | Class | Reference | Use and limitation |
|---|---|---|---|
| P0 | C | GalaxyCore [GC9307 LCD controller datasheet PDF mirror](https://www.buydisplay.com/download/ic/GC9307.pdf) | Reported LCD ID 0x9307 is a strong lead. Review GRAM, RGB565/RGB666, address windows, display orientation, pixel transfer, sleep and panel-specific initialization; ID alone is not final identification. |
| P0 | D | MIPI Alliance [specification index — DBI-2](https://www.mipi.org/current-specifications) | Display Bus Interface Type B / parallel MCU interface and serial variants. Availability may require membership; compare DBI revision against LCM chapter. |
| P1 | R | MIPI Alliance [Display Command Set (DCS)](https://www.mipi.org/specifications/display-command-set) | Standard display command concepts; use exact GalaxyCore/controller command table, not assumptions about modern DCS or MIPI DSI. |
| P1 | R | ITU-R [BT.601](https://www.itu.int/rec/R-REC-BT.601) | RGB/YCbCr conversion and digital component video reference; hardware coefficients/range unspecified. |
| P1 | D | ITU-T [T.81 JPEG specification](https://www.itu.int/itu-t/recommendations/rec.aspx?id=2633&lang=en) | JPEG markers, quantization, Huffman coding, subsampling, baseline and progressive syntax. Hardware supports only documented subset. |
| P2 | R | JEITA [Exif specification CP-3451D](https://home.jeita.or.jp/tsc/std-pdf/CP-3451D.pdf) | Camera metadata, image orientation and thumbnails. Newer metadata is optional software work. |
| P2 | R | W3C [PNG specification](https://www.w3.org/TR/png-3/) | Optional software asset codec, not documented PNG hardware decoding. |

Actual panel module, flex connector, pinout, power/voltage, bus width, offsets and camera sensor datasheet remain board-level research tasks. An IPS replacement must match interface and electrical requirements, not merely dimensions.

## 5. SD storage, filesystems and USB

| Priority | Class | Reference | Use and limitation |
|---|---|---|---|
| P0 | D | SD Association [Simplified Specification archive](https://www.sdcard.org/downloads/pls/archives/) | Find historical SD Physical Layer v2.00 and SDIO v2.00 documents appropriate to the documented controller. Commands, responses, initialization, card addressing, transfer widths. |
| P1 | R | SD Association [current simplified specs](https://www.sdcard.org/downloads/pls/) | Compare newer card and host specs for compatibility research; not proof of UHS, SDXC or faster modes. |
| P0 | R | ChaN [FatFs](https://elm-chan.org/fsw/ff/) and [FAT filesystem documentation](https://elm-chan.org/docs/fat_e.html) | Lightweight FAT12/16/32 filesystem and sector-layer integration; verify long filename, Unicode and memory settings. |
| P2 | R | Microsoft [exFAT specification](https://learn.microsoft.com/en-us/windows/win32/fileio/exfat-specification) | Optional removable-media filesystem implementation; does not establish stock OS support. |
| P2 | R | littlefs [design documentation](https://github.com/littlefs-project/littlefs/blob/master/DESIGN.md) | Power-loss-conscious NOR filesystem for a reserved partition in a new OS; not known original firmware filesystem. |
| P0 | D | USB-IF [USB document library](https://usb.org/documents) and [USB 1.1 September 1998 PDF mirror](https://www.alsa-project.org/files/pub/datasheets/usb/usb11.pdf) | Full-speed device enumeration, descriptors, endpoint transactions, control/bulk/interrupt transfers. Do not assume USB 2.0 high-speed, host, OTG or isochronous transfers. |
| P1 | C | USB-IF [Mass Storage Bulk-Only Transport 1.0](https://www.usb.org/sites/default/files/usbmassbulk_10.pdf) | Possible USB mass-storage device implementation; requires endpoint/DMA and media ownership management. |
| P1 | C | USB-IF [CDC class documents](https://www.usb.org/documents?search=CDC) | Possible virtual serial/ACM firmware; verify controller endpoints and host compatibility. |
| P1 | R | T10 [SCSI primary command codes](https://www.t10.org/lists/1spc-lst.htm) | Study command families used by USB storage; use appropriate SBC/MSC definitions for actual read/write semantics. |

## 6. Multimedia codecs and compression

| Priority | Class | Reference | Use and limitation |
|---|---|---|---|
| P1 | D | ITU-T [H.263](https://www.itu.int/itu-t/recommendations/rec.aspx?rec=H.263) | Video decoder bitstream; verify supported annexes, resolution, profile and buffers. |
| P1 | D | ISO/IEC [14496-2:2004 MPEG-4 Visual](https://www.iso.org/standard/39259.html) | MPEG-4 Part 2 Simple Profile; not H.264/AVC (Part 10). Full text may be paywalled. |
| P1 | C | MPEG [MPEG-1 Audio, ISO/IEC 11172-3](https://www.mpeg.org/standards/MPEG-1/3/) | MP3 elementary bitstream and decoding; identify whether stock decoder is software or DSP. |
| P1 | R | ID3.org [ID3v2.3](https://id3.org/id3v2.3.0) and [ID3v2.4 developer docs](https://id3.org/Developer%20Information) | MP3 metadata and APIC embedded cover art; parse bounded frames, handle encodings and unsynchronization. Not a hardware feature. |
| P2 | C | MIDI Association [MIDI 1.0 detailed specification](https://midi.org/midi-1-0-detailed-specification) | MIDI message semantics for optional ringtone/music features; playback requires synthesis. |
| P0 | D | 7-Zip [LZMA SDK](https://d3.7-zip.org/sdk.html) | Reference decoder, encoder, formats and LZMA documentation. SC6531E hardware is described as modified LZMA; do not assume byte-for-byte compatibility. |
| P2 | R | Tukaani [XZ Embedded](https://tukaani.org/xz/embedded.html) | Optional constrained-memory XZ/LZMA2 software decompression; distinct from vendor hardware format. |

## 7. Wireless, modem, SIM and radio

| Priority | Class | Reference | Use and limitation |
|---|---|---|---|
| P1 | D | Bluetooth SIG [Core 2.1 + EDR](https://www.bluetooth.com/specifications/specs/core-specification-2-1-edr/) | Archived/withdrawn historical target; Classic BR/EDR, HCI, L2CAP, SDP, RFCOMM, pairing. Does not imply BLE. |
| P1 | C | Bluetooth SIG [A2DP 1.2](https://www.bluetooth.com/specifications/specs/advanced-audio-distribution-profile-1-2/) | Historical stereo headset streaming profile, codec negotiation and SBC. Support/source role not established by core version. |
| P1 | C | Bluetooth SIG [HFP 1.0](https://www.bluetooth.com/specifications/specs/hands-free-profile-1-0/) | Historical headset telephony profile. Profile version is reference only, not identified installed stack. |
| P2 | C | Bluetooth SIG [AVRCP 1.6.3](https://files.bluetooth.com/wp-content/uploads/dlm_uploads/2024/10/AVRCP_v1.6.3.pdf) | Media transport controls and metadata study. Much newer than target; identify historical subset and negotiate features. |
| P1 | D | 3GPP [Release 1999](https://www.3gpp.org/specifications-technologies/releases/release-1999) | Historical release context; does not identify exact modem conformance release. |
| P1 | D | ETSI [GSM 03.64 / TS 101350, GPRS radio interface Stage 2](https://www.etsi.org/deliver/etsi_TS/101300_101399/101350/07.00.00_60/ts_101350v070000p.pdf) | GPRS air-interface design and architecture. |
| P1 | D | 3GPP [TS 23.060 GPRS Stage 2](https://portal.3gpp.org/desktopmodules/Specifications/SpecificationDetails.aspx?specificationId=758) | Packet data architecture, mobility and session states. Select historical revision applicable to stack. |
| P1 | C | 3GPP [TS 27.007 AT command set](https://portal.3gpp.org/desktopmodules/Specifications/SpecificationDetails.aspx?specificationId=1515) | Standard AT command semantics; OEM commands and accessible routing differ. |
| P1 | C | 3GPP [TS 27.005 SMS/CBS terminal interface](https://portal.3gpp.org/desktopmodules/Specifications/SpecificationDetails.aspx?specificationId=1514) | Text/PDU mode and SMS commands; verify implementation. |
| P1 | D | ETSI [GSM 11.11 SIM-ME interface, v7.3.0](https://www.etsi.org/deliver/etsi_ts/100900_100999/100977/07.03.00_60/ts_100977v070300p.pdf) | Legacy SIM electrical and command behavior. |
| P1 | R | ETSI [TS 102 221 v5.10.0 UICC-terminal interface](https://www.etsi.org/deliver/etsi_ts/102200_102299/102221/05.10.00_60/ts_102221v051000p.pdf) | UICC physical/logical reference; not proof of every UICC application or newer mode. |
| P1 | D | ITU-R [BS.450-4 FM sound broadcasting](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.450-4-201910-I%21%21PDF-E.pdf) | Broadcast FM modulation and transmission background; receiver implementation is vendor-specific. |
| P2 | C | IEC [62106-1 Radio Data System](https://webstore.iec.ch/en/publication/60236) | Optional RDS data feature reference, not evidence that RDS decoding is exposed by firmware. |

**Bluetooth headphones:** verify A2DP source for stereo playback, HFP audio-gateway role for call audio, and AVRCP role for remote controls. A Bluetooth 2.1+EDR controller alone cannot demonstrate any of these.

## 8. OS/UI and open engineering references

| Priority | Class | Reference | Use and limitation |
|---|---|---|---|
| P0 | R | [fpdoom project](https://github.com/ilyakurdyukov/fpdoom) | Public feature-phone port and platform examples including SC6531E; inspect the applicable revision and board configuration, do not assume compatibility with arbitrary firmware. |
| P0 | R | [spreadtrum_flash](https://github.com/ilyakurdyukov/spreadtrum_flash) | Public Spreadtrum platform acquisition/research reference. Read-only backup workflow for authorized devices; support differs by target. |
| P1 | R | LVGL [v8.2 documentation archive PDF](https://docs.lvgl.io/8.2/_downloads/39cea4971f327964c804e4e6bc96bfb4/LVGL.pdf) | Embedded widgets, graphics buffers and display flush callbacks. Version chosen as a historical embedded reference, not a bundled firmware library. |
| P1 | R | LVGL [font converter](https://github.com/lvgl/lv_font_conv/blob/master/README.md) | Offline conversion of fonts into compact glyph bitmap assets, subsets and coverage. |
| P1 | R | FreeType [rasterization and hinting background](https://freetype.org/autohinting/background.html) | Understand outlines, grid fitting and grayscale coverage; offline conversion reduces device-side footprint. |
| P2 | R | Microsoft [OpenType specification overview](https://learn.microsoft.com/en-us/typography/opentype/spec/overview) | TTF/OTF structures; full runtime rendering is optional and needs memory/performance validation. |
| P1 | R | Unicode Consortium [UTF and BOM FAQ](https://www.unicode.org/faq/utf_bom.html) | Character encoding and UTF handling for UI, filenames and ID3 metadata; shaping and font coverage are separate. |
| P2 | R | IETF [RFC 9293 TCP](https://www.rfc-editor.org/rfc/rfc9293.html) | Optional networking stack reference; use verified modem packet-data path and consider constrained RAM. |
| P2 | R | IETF [RFC 9110 HTTP semantics](https://www.rfc-editor.org/rfc/rfc9110.pdf) | Optional browser/network client reference; not proof of an existing browser, TLS, or adequate bandwidth. |

## 9. What documentation is still missing

| Gap | Evidence to acquire |
|---|---|
| Exact Winbond NOR | Complete top marking/photo, read-only JEDEC ID, SFDP, Vcc, package and connection topology; then exact vendor datasheet. |
| Packaged PSRAM die | Vendor and revision from package/BOM or manufacturer documentation; capacity controller setup and measured timing. |
| LCD module | Physical part/flex markings, connector/pinout, interface wiring, voltage, exact panel and controller revision. |
| Camera module | Exact sensor part number, interface/clock/power wiring, supplier datasheet. |
| TeakLite DSP | Exact core revision, programmer reference, assembler/ABI, firmware ownership. The architecture overview is insufficient. |
| Bluetooth stack | HCI traces or firmware metadata from authorized hardware, supported services and profiles/roles, codec negotiation. |
| GSM stack | Exact stack release, IPC interface, regulatory and network availability constraints. |
| PMU, RF and clocks | Board schematic/BOM, crystal and component markings, actual rails; only target-specific documented settings are valid. |
| DMA/cache and framebuffer | Chip-specific register definitions plus verified ownership, timing, coherence and display throughput; generic AMBA standard cannot supply these. |

## 10. Suggested local library structure

~~~
docs/
  sc6531e/        # primary specification, errata, memory map
  arm/            # ARM926, ARMv5, ABI, Cortex-M4, debug
  buses/          # AHB, APB, SPI, I2C, I2S, UART
  components/     # exact flash, LCD, camera, PSRAM documents
  storage/        # SD, USB, FAT, optional filesystem specifications
  graphics/       # DBI, GC9307, JPEG, font formats
  multimedia/     # codecs, ID3, compression
  modem-radio/    # GSM/GPRS, SIM, Bluetooth, FM
  implementation/# open-source project version notes
  evidence/       # source ledger, test results, contradictions
~~~

For each acquired document keep title, publisher, revision/date, exact URL, acquisition date, SHA-256, target applicability, and relevant sections/pages. Pin repository commit IDs separately. Preserve originals; put annotated copies and local notes elsewhere. Use the appropriate historical revision even where newer specs are more easily obtained.

## 11. Reading plan for the custom OS

1. **ARM926 + ARMv5 + AAPCS32 + linker scripts:** understand boot, exceptions, sections, RAM layout and executable formats.
2. **AHB/APB + SC6531E memory map + exact NOR datasheet:** understand MMIO, coherent ownership, DMA and storage geometry.
3. **GC9307 + DBI + verified LCD identity:** display flush and RGB565 tile rendering before full GUI.
4. **SD v2.00 + FatFs:** reliable user media, file APIs and bounded buffers.
5. **I²S + codec and ID3 specs:** audio playback and embedded album art, with memory budgets.
6. **Bluetooth Classic and GSM references:** integrate only verified interfaces/profiles, with separate subsystem ownership.
7. **LVGL/font conversion, JPEG and optional filesystem:** add features after measuring RAM, throughput and latency on the target.

Document which claims are normative from standards, explicitly stated by the SoC specification, inferred from firmware, observed on the board or not yet established. Do not conflate these categories.

## 12. Source ledger template

| ID | Document/revision | Publisher | URL | Acquired date | SHA-256 | Applies to | Page/section | Claim | Verification status |
|---|---|---|---|---|---|---|---|---|---|
| EX-001 | ARM926EJ-S DDI0198 | Arm | Link above | TBD | TBD | ARM9 core | TBD | Cache maintenance semantics | Need local reading and target test |

For measured claims add hardware revision, firmware hash, tool versions, measurement procedure, result and uncertainty. For incompatible documents or revisions, retain the rationale for exclusion in the ledger.
