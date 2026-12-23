/* USB RAM trial only. ARM entry is physical PSRAM, no flash alias. */
MEMORY
{
  /* see layout.x */
  CODE (rx)    : ORIGIN = 0x04300000, LENGTH = 0x74000
  WINDOW (r)   : ORIGIN = 0x04374000, LENGTH = 0x3c000
  ROM (rx)     : ORIGIN = 0x043b0000, LENGTH = 0x3f000
  BEHIND (rw)  : ORIGIN = 0x043ef000, LENGTH = 0x11000
  RAM (rwx) : ORIGIN = 0x04100000, LENGTH = 0x00200000
}
_arena_size = 1M;
_stack_size = 64K;
