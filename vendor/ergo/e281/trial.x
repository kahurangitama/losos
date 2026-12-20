/* USB RAM trial only. ARM entry is physical PSRAM, no flash alias. */
MEMORY
{
  ROM (rx)  : ORIGIN = 0x04300000, LENGTH = 0x00100000
  RAM (rwx) : ORIGIN = 0x04100000, LENGTH = 0x00200000
}
_arena_size = 1M;
_stack_size = 64K;
