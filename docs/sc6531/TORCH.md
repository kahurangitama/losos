# Torch Spec

- **Driver**: GPIO 1 (bank 0, bit 1 at `0x8A000000`, active high).
- **HAL**: `Platform::set_torch` (`os/platform/sc6531/src/board.rs::gpio_out`); `Platform::set_torch(on)` / `torch_on()` enables GPIO APB clock, sets `DMSK`/`DIR` bit 1, then `DATA` bit 1.
- **Test**: `#*56767*#` > Torch, press OK: LED lights, `Off` -> `On`; OK again -> off.

## Evidence (`flash.bin`, `~/gigos/out/ergo_e281_v5_merged.c`, `user.bin` @ `0x08000000`)

- E-1: MMI handler `FUN_080b8f56` reads `FUN_08323288` (`DAT_042cce8e`), calls `FUN_081c4b90(on)`, strings `0x4000076c`/`0x4000076d` (1899/1900, `rsrc.bin` group 0, `/tmp/tres` via `tools/tres_parse.py`).
- E-2: `FUN_081c4b90(0|1)` -> ps `FUN_0000513e(on)` -> `FUN_00004af4(0x59, on)` (id `0x59` = 89).
- E-3: Chip Test `FUN_082906b6` calls `FUN_0000513e(1)` on open, `(0)` on close.
- E-4: Table lookup `FUN_00004ac4` (16B entries `{id u32, type u32, polarity u16 @8, pin u16 @10, callback u32 @0xc}`, max `0x5a`); polarity 0 inverts; type 0 = `FUN_0000b2aa` (GPIO), type 1 = `FUN_0001f842` (expander), type 3 = callback.
- E-5: `ps.bin` @ `0x96734`: `{89, type 0, polarity 1, pin 1, cb 0}` (neighbors: 88 pin `0x15`, 90 pin `0x12`).
- E-6: Emulator MMIO trace (`backup_phone.bin`, pc `0x31316`): bank 0 bit 1 output low (`DATA=0, DMSK=2, DIR=2` at `0x8A000000/4/8`); bank 1 bits 2/5 (pins 18, 21).
- E-7: Ball F2 `GPIO_1` (GPIO_1, EXTINT7, KEYIN7, BT/CM4 GPIOs); no stock pin-mux observed; pad register absent from datasheet pin-control map.

## Troubleshooting

- [ ] Verify GPIO 1 pad function (E-7) or alternate device ID.
- [ ] Capture `board::Snapshot` with stock torch on; diff GPIO/pad registers.


## Open Questions

- [ ] Shell triggers: long-press OK (~0.8 s) on Home/Lock; control panel flashlight toggle (`docs/UX.md`). Pending (only `Tests > Torch`).
- [ ] Lock/sleep behavior: auto-off vs persistent state byte (stock turns off on Chip Test close).
