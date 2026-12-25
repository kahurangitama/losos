# sc6531efm — SC6531E (ARM926EJ-S) emulator in Rust

Runs the real 4 MiB SPI-NOR dump (`flash.bin`, Ergo E281) by execute-in-place from flash.

    cargo build --release
    ./target/release/sc6531efm <flash.bin> <N instructions>

Models: ARMv5TEJ ARM/Thumb CPU + CP15 MMU, INTC (2 banks), GP timers, system timer, GPIO, ADI + analog die,
SFC + SPI-NOR, LZMA accelerator (paged and direct modes), DSP shared-RAM stand-in, LCM bus with an ST7789-style panel, SDHCI clock regs, misc stubs.

Env switches (debugging): QUIET, MMIO=lo-hi[:budget] (hex), MMIO_FROM=<us>, WATCH=pc,..., WDUMP=addr,..., WSTR=1,
WWATCH=addr,..., RING=pc,..., DUMP=addr,..., POKE=pc:physaddr:byte, TRACE_AT=<icount>, LZLOG, SFCLOG, SHOT=out.ppm.
`tools/dis.sh <bin> <base> <start> <stop> [thumb|arm]` disassembles.

## Run with a window
    GUI=1 ./target/release/sc6531efm ~/gigos/flash.bin 100000000000
Shows the 240x320 LCD (1x; SCALE=2 for 2x) with a clickable on-screen keypad below it (src/pad.rs). Keys: digits 0-9, A = `*`, S = `#`, Z/X = left/right soft, arrows, Enter = OK, C = call, V/B = E281 side keys EXT_A/EXT_B (buttons E and F). Esc quits.
Each firmware has its own key matrix: at start the emulator finds the table in the image (src/keymap.rs), prints it as `keymap: ...` and binds the keys by key code. Without a table (our own OS) it uses the E281 layout. Keys the firmware lacks are dark. END/power is not in the matrix.
Headless screenshot: `SHOT=out.ppm` (`python3 -I tools/ppm2png.py out.ppm out.png`). Scripted keys: `KEYS=key:press_us:hold_us,...`, key = a name (`OK`, `K5`, `STAR`, `HASH`, `UP`, `SOFT_L`, `CALL`, `EXT_A`), a hex key code (`0x2f`) or a decimal E281 index (col*5+row).

## Status
Boots to the real MMI: Ergo logo, then the "Set date" (Встановити дату) wizard screen with status bar and soft keys.
LCDC (0x20D00000) blends layers and feeds the panel; keypad (0x87000000) events reach the firmware's key task and MMI code,
but I have not yet seen a keypress change the screen. Still missing: real DSP responses, UART, flash write-back.

## Keypad notes
The first key press after the backlight/LCD goes idle (lcd_on=false) only wakes the screen; later keys act (e.g. 2,5,3 on the date wizard).
Verified on the wizard: digits type, idx 7/15 = Up/Down (inc/dec), 5/9 = Left/Right, 6/8/10 = OK. "Back" key not found yet.

## GUI timing
In the window, virtual time runs at boot speed until BOOT_MS (default 20000 ms virtual), then is paced to wall-clock (SPEED=1.0; e.g. SPEED=2). Without pacing, idle fast-forward made a 0.1 s mouse click look like many seconds to the firmware (long-press/timeout bursts). `PACELOG=1` prints virtual time per second.

## I2C / camera sensor stub
`src/i2c.rs` models the Spreadtrum 2-wire master at 0x86000000 with one fake camera sensor at 8-bit address 0xdc/0xdd.
The firmware's sensor identify routine (flash 0x8516c) reads regs 0xfc/0xfd and expects 0x00/0x01, so the stub returns those; the sensor then accepts the init register writes.
`I2CLOG=1` prints every I2C command; `SENSOR_REGS=fc=00,fd=01` overrides the ID registers.
No camera frames are produced (no DCAM model), so the Chip Test / camera preview body stays the 0x0040 colour-key fill.

## LCDC compositing
`lcdc_blit` composes layers 0..3 (ctl +0x20/+0x50/+0x80/+0xb0: bit0 enable, bits[5:4] format 1=RGB565 3=ARGB8888 with per-pixel alpha; +4 addr<<2, +8 pos, +0xc size, +0x10 pitch).
backupp.bin (a working firmware dump, no Chip Test) uses a separate ARGB status-bar layer, which needed this; it boots to the idle screen.

LCDC blend writes into memory use the destination pitch (+0xf0) and blend on top of the existing buffer contents (only covered pixels are written), so partial-rectangle updates no longer smear.
Debug: `REGSET=pc:reg:value` forces a register when pc is hit (e.g. `REGSET=5f71a:0:0` on backupp.bin skips the 1 s wait-for-layer1 assert after a key press); `SCAN=addr:len` counts nonzero words.

## JPEG engine (wallpapers, "SJPG")
0x20200000/0x20210000 is the Spreadtrum hardware JPEG decoder; wallpapers are an SJPG wrapper (12-byte header + baseline 4:2:2 entropy data, standard Huffman tables, no markers).
`src/jpg.rs` decodes the stream (standard tables; quant tables are read back from the engine's quant RAM at 0x20200300.., stored with bit-reversed row/col index = q70 std tables).
Protocol as emulated: write 0x20210400 bit31 = start (decode whole image from the pointer in 0x20200050); each slice start (write 0x20210800 bit0) fills output set A (0x20200040 Y, 0x20200044 CbCr) or B (0x48/0x4c) selected by 0x20211810 (1/2) with `0x2021087c` MCUs (a 240x104 slice): Y raster (stride 240) + interleaved Cb,Cr (NV16). 0x20210418 bit31 = done, 0x20200000 bit7 = table-load ready, 0x20211808 progress.
`JPGTEST=entropy.bin` decodes a raw SJPG payload to /tmp/jpgtest.ppm for checking.

## GSM L1 stub
On backupp.bin a key press makes the MMI call PS `0x5f6d8`, which posts to `T_P_LAYER1` (GSM layer 1) and waits up to 1 s for a reply that only the DSP frame IRQ would trigger. It is stubbed to return 0 (`cpu.hle_ret0`, only when the code at 0x5f6d8 matches; `NO_GSM_STUB=1` disables). `STOP_US=<virtual us>` stops a headless run at that time (use with SHOT; the phone auto-locks again later, so end-of-run shots can look locked).

Assert stub: the RTOS assert wrapper at 0x3634 (threadx_os.c) is also stubbed to return (`NO_ASSERT_STUB=1` disables). After `lsoft` + `*` on the lock screen a burst of posts overflows the MMI queue ("The queue was full"); on the real chip the L1/PS tasks drain it, here the assert froze the UI at `b .` (0x1b6c). Unlock now completes but takes ~6 s of virtual time (a 3 s SIM power-poll timer runs twice). ADI reg 0x3d4 reports the power-up bits as ready after 30 virtual s. Debug env: `WATCH_FROM_US`, `TIMLOG=<us>`, `STOP_US`.

## Menu redraw / JPEG status / latency (backupp.bin)
- LCDC layer regs: +0x14 = destination position (y<<16|x), +8 = source offset, +0x18 = global alpha. `LCDLOG=2` prints raw layer regs.
- JPEG engine: `0x20211810` bit2 reads as "slice done". Without it the driver's final-slice poll timed out, reported failure and skipped the
  background decode that the menus use to clear the screen before every redraw (ghost frames, overlapping titles).
- User code `0x08008840` waits up to 3 s for event 0x100 (image-decode done, set by an unmodelled ISR). It is skipped (`JPG_WAIT=1` restores the wait),
  which removes a 3 s stall per redraw.
- `WATCH_BUDGET`, `WATCH_FROM_US`, `TIMLOG`, `STOP_US` are debug aids.
