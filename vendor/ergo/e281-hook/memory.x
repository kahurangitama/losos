/* audiohook lives in the only free flash gap of the stock dump (0x3a389c..0x3a8000, 18276 bytes) so the
   vendor firmware (ps + user image) stays intact and boots normally. RAM is the vendor's PSRAM: it is only
   touched after the vendor has been frozen, so overwriting its heap is fine. */
MEMORY
{
  ROM (rx)  : ORIGIN = 0x003a38a0, LENGTH = 0x4760
  RAM (rwx) : ORIGIN = 0x04100000, LENGTH = 0x00300000
}
_arena_size = 4K;
_stack_size = 32K;
