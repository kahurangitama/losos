/* BT owns [0x04374000, 0x043b0000). No ARM9 section may overlap it. */
MEMORY
{
  CODE (rx) : ORIGIN = 0x04300000, LENGTH = 0x74000
  ROM (r)   : ORIGIN = 0x043b0000, LENGTH = 0x50000
  RAM (rwx) : ORIGIN = 0x04100000, LENGTH = 0x00200000
}
_arena_size = 1M;
_stack_size = 64K;

/* Consume code and selected constants before the common link.x places
   remaining constants and the data load image in upper ROM. */
SECTIONS {
  .bt_code ORIGIN(CODE) : {
    KEEP(*(.vectors))
    *(.text .text.*)
    *(.bt_image)
    *(.rodata.*BUILTIN_ICONS*)
  } > CODE
}
