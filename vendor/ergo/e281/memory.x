/* Ergo E281 (SC6531E, 4 MiB SPI-NOR, 4 MiB PSRAM).
   The vendor ps (0x0..0xb0000) runs first: clocks, PSRAM, pins. It is entered through the
   patched `blx 0xed0` at 0x90bd4 and jumps to ROM origin below (see tools/mkapp flash).
   Code runs in place from flash; data/bss/arena/stack live in the PSRAM the vendor kernel
   would otherwise use for its heap. */
MEMORY
{
  ROM (rx)  : ORIGIN = 0x00100000, LENGTH = 0x00200000
  /* 0x04300000..0x04400000 is left out: the firmware copies itself there and executes from the copy */
  RAM (rwx) : ORIGIN = 0x04100000, LENGTH = 0x00200000
}
_arena_size = 1M;   /* max RAM an app (image + bss) may use */
_stack_size = 64K;
