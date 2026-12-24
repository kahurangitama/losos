/* USB RAM trial only. ARM entry is physical PSRAM, no flash alias. */
MEMORY
{
  /* see layout.x */
  CODE (rx)    : ORIGIN = 0x04300000, LENGTH = 0x74000
  WINDOW (r)   : ORIGIN = 0x04374000, LENGTH = 0x3c000
  ROM (rx)     : ORIGIN = 0x043b0000, LENGTH = 0x50000
  /* The trial needs this space for code. Put the Bluetooth file buffer below the image. */
  BEHIND (rw)  : ORIGIN = 0x042ef000, LENGTH = 0x11000
  RAM (rwx)    : ORIGIN = 0x04100000, LENGTH = 0x001ef000
}
_arena_size = 896K;
_stack_size = 64K;
