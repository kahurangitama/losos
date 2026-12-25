# Torch (flashlight)

## Overview & Boundaries

The Ergo E281 torch is an active-high LED on SC6531E GPIO 1. The [SC6531E platform](../../os/platform/sc6531/src/periph.rs#L118) implements the [Rust HAL](../../os/hal/src/lib.rs#L602) with direct GPIO writes through [`board::gpio_out`](../../os/platform/sc6531/src/board.rs#L54).

## Memory Map & Hardware Invariants

GPIO 1 is bank 0, bit 1 (mask `0x0000_0002`). The SC6531E/SC6531M [pin table](../library/SC6531E.pdf#page=39) lists `GPIO_1` on ball F2 with alternate functions including `EXTINT7` and `KEYIN7`. The pad must already be muxed to GPIO when the driver is called.

| Address | Register | Driver operation |
|---|---|---|
| `0x8b00_10a8` | `APB_PWR_ON` | Write `0x0080_0080` before accessing GPIO. |
| `0x8a00_0004` | `DMSK` | Set bit 1 to enable writes to the pin. |
| `0x8a00_0008` | `DIR` | Set bit 1 for output. |
| `0x8a00_0000` | `DATA` | Set bit 1 for on, clear it for off. |

The bank base is `0x8a00_0000`. GPIO banks have 16 pins and a stride of `0x80`. The GPIO updates use volatile read-modify-write through [`hw::set` and `hw::clr`](../../os/platform/sc6531/src/hw.rs#L6).

## Execution Flow

1. The [shell's Torch switch](../../os/shell/src/testrun.rs#L147) in the [service menu](../../os/shell/src/tests.rs#L65) (`#*56767*#`) inverts the value from `torch_on()` and calls `set_torch`.
2. `set_torch` drives `TORCH_GPIO` and records the requested level. The switch displays [`On` or `Off`](../../os/shell/src/testrun.rs#L27) from that cached state, which starts at `false` in [`TORCH`](../../os/platform/sc6531/src/periph.rs#L35).

## Vendor Firmware Evidence

Addresses follow the Ergo E281 listings [`user.S`](../../vendor/ergo/e281/re/user.S) and [`ps.S`](../../vendor/ergo/e281/re/ps.S).

| Vendor address / symbol | Stock firmware evidence | SC6531E implementation |
|---|---|---|
| USER [`0x080b8f56`](../../vendor/ergo/e281/re/user.S#L376378), [`0x08323288`](../../vendor/ergo/e281/re/user.S#L1596112) | The MMI handler reads the byte at `0x042cce8e` (`ldrb [r0, #2]` with base `0x042cce8c`). It calls `0x081c4b90` with 1 for a zero byte or 0 otherwise, and passes resource ID `0x4000076c` or `0x4000076d`, respectively, to `0x0828e39c`. | The shell switch uses the HAL's own cached state. |
| USER [`0x081c4b90`](../../vendor/ergo/e281/re/user.S#L911956), [`0x08243de8`](../../vendor/ergo/e281/re/user.S#L1176982); PS [`0x0000513e`](../../vendor/ergo/e281/re/ps.S#L9510) | The wrapper checks for 0 or 1 and calls the ARM veneer at `0x08243de8`. Its literal `0x0000513f` selects Thumb entry `0x0000513e`, which moves the requested level to `r1`, loads device ID `0x59` into `r0`, and calls `0x00004af4`. | `Platform::set_torch` drives the resolved GPIO directly. |
| USER [`0x082906b6`](../../vendor/ergo/e281/re/user.S#L1296487) | The Chip Test handler calls the same veneer with 1 at `0x082906fa` and with 0 at `0x08290716`, `0x08290756`, and `0x08290766`. | The service-menu switch exercises both output levels. |
| PS [`L_00004f0e`](../../vendor/ergo/e281/re/ps.S#L9213), [`L_00004ac4`](../../vendor/ergo/e281/re/ps.S#L8556), [`0x00096734`](../../vendor/ergo/e281/re/ps.S#L290354) | The initializer obtains the source table at `0x00096654` through `0x000202da` and copies 16-byte records to `0x042d7114 + (id << 4)`. The lookup uses the same stride and verifies the stored ID. The torch's source words are `00000059 00000000 00010001 00000000`, decoding to ID `0x59` at `+0` (u32), type 0 at `+4` (u32), polarity 1 at `+8` (u16), pin 1 at `+0x0a` (u16), and a null callback at `+0x0c` (u32). | `TORCH_GPIO = 1`, active high. |
| PS [`L_00004af4`](../../vendor/ergo/e281/re/ps.S#L8589), [`L_0000b2aa`](../../vendor/ergo/e281/re/ps.S#L20136), [`0x00030e64`](../../vendor/ergo/e281/re/ps.S#L96503), [`L_00030ef2`](../../vendor/ergo/e281/re/ps.S#L96595) | The dispatcher inverts the level for polarity 0. Type 0 dispatches to `0x0000b2aa(pin, level)`. The GPIO path computes the bank base and bit index with shifts at `0x00030e64`–`0x00030e74` and updates the DATA bit with `bics`/`orrs` at `0x00030f20`/`0x00030f22`. | `gpio_out` uses the same bank and bit mapping. |

## Verification

- On-device smoke test via **Torch** in the service menu. Press OK twice and check that the LED lights and then goes out, with the displayed value changing from `Off` to `On` and back to `Off`.

## Open Hypotheses / TODO

- `[UNVERIFIED_DISASM]` Identify the stock boot configuration that selects GPIO mode for F2.
