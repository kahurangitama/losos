# Torch (flashlight) on the Ergo E281

**Result (found in the stock firmware, confirmed on the phone 2026-12-22): the torch LED is GPIO 1 (bank 0, bit 1 of the GPIO block
at `0x8A00_0000`), active high.** Our OS drives it with `Platform::set_torch` (`os/platform/sc6531/src/board.rs::gpio_out`).
Test it from service menu (dial `#*56767*#`) > **Torch** (a switch; off at boot).

## Evidence (stock `flash.bin`/`backup_phone.bin`, Ghidra export `~/gigos/out/ergo_e281_v5_merged.c`, `user.bin` runs at `0x08000000`)

| # | Claim | Where | State |
|---|---|---|---|
| E-1 | The MMI window handler for "Torchlight on/off" is `FUN_080b8f56` (user, `0x080b8f56`). It reads the state byte `FUN_08323288` (`DAT_042cce8e`), calls `FUN_081c4b90(on)` and shows text `0x4000076c / 0x4000076d` (strings 1899/1900 "Torchlight on/off", `rsrc.bin` group 0, `/tmp/tres` from `tools/tres_parse.py`) | `user.bin` | Observed (decompile) |
| E-2 | `FUN_081c4b90(on)` (accepts only 0/1) calls ps `FUN_0000513e(on)` = `FUN_00004af4(0x59, on)`: board device **id 0x59 = 89** | ps `0x513e`, `0x4af4` | Observed |
| E-3 | The Chip Test "Torch Light test" window (`FUN_082906b6`) calls the same `FUN_0000513e(1)` when it opens and `(0)` when it closes | `user.bin` | Observed |
| E-4 | `FUN_00004af4(id, v)` looks the id up in a 16-byte-entry table (`FUN_00004ac4`: `{id u32, type u32, polarity u16 @8, pin u16 @10, callback u32 @0xc}`, ids up to 0x5a). Polarity 0 inverts the value; type 0 = `FUN_0000b2aa(pin, v)` (SoC GPIO), type 1 = `FUN_0001f842` (external expander), type 3 = callback only | ps | Observed |
| E-5 | The board table entry for id 89 is `{89, type 0 (GPIO), polarity 1 (active high), pin 1, no callback}` at ps file offset `0x96734` (neighbours: id 88 pin 0x15, id 90 pin 0x12) | `ps.bin` | Observed (bytes) |
| E-6 | In the sc6531efm emulator, the stock boot configures bank 0 bit 1 as an output driven low (`DATA=0, DMSK=2, DIR=2` at `0x8A000000/4/8`, pc `0x31316`), and bank 1 bits 2/5 (= pins 18 and 21 = ids 90 and 88 above). So pin 1 is initialised "off" at boot, as the table says | emulator MMIO trace of `backup_phone.bin` | Corroborates E-5 |
| E-7 | Datasheet pin table: ball F2 is `GPIO_1` (functions GPIO_1, EXTINT7, KEYIN7, BT/CM4 GPIOs); GPIO is its first function. The stock boot sets no pin-mux for it that we know of (its pad register is not in the pin-control map of the datasheet) | datasheet 3.x pin table | Inferred |

Not found: anything between the key and the window. The "long press OK" detection is in the idle-screen key handler (not located); only the
action is. It does not matter for our OS: the shell decides what a long OK does.

## What our OS needs

1. `Platform::set_torch(on)` / `torch_on()` (done): GPIO 1 output, via the existing `board::gpio_out(1, on)` (turns the GPIO APB clock on,
   sets DMSK and DIR bit 1, then DATA bit 1).
2. A trigger in the shell: long press OK (about 0.8 s) on Home/Lock, and the "flashlight" toggle of the control panel (`docs/UX.md`).
   Not done yet: Tests > Torch is the only trigger so far.
3. Behaviour to decide: turn the torch off when the phone locks/sleeps? The stock firmware keeps a state byte and shows a toast
   ("Torchlight on/off"); it also switches it off when the Chip Test window closes.

## First phone test

Flash the image, open service menu (dial `#*56767*#`) > Torch, press OK. Expected: the torch LED lights, `Off` becomes `On`; OK again turns it off.
If nothing lights: the pad function of GPIO 1 may need setting (E-7), or the LED is behind another id. Next experiment then: the
`adcfind` hook style snapshot (`board::Snapshot`) while the stock firmware has the torch on, and diff the GPIO/pad registers.
