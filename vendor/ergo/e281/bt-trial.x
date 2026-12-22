/* BT owns [0x04374000, 0x043b0000) once started. Only load data may sit there:
   `.bt_icons` is copied to RAM at boot, before the controller can start. */
MEMORY
{
  CODE (rx) : ORIGIN = 0x04300000, LENGTH = 0x74000
  GAP (r)   : ORIGIN = 0x04374000, LENGTH = 0x3c000
  ROM (r)   : ORIGIN = 0x043b0000, LENGTH = 0x50000
  RAM (rwx) : ORIGIN = 0x04100000, LENGTH = 0x00200000
}
/* 48K less than the flash build: some icons and the cache of drawn letters are in RAM here. */
_arena_size = 976K;
_stack_size = 64K;

/* Consume code and selected constants before the common link.x places
   remaining constants and the data load image in upper ROM. */
SECTIONS {
  .bt_code ORIGIN(CODE) : {
    KEEP(*(.vectors))
    *(.text .text.*)
    *(.bt_image)
    /* Smaller sizes of the icon sets; what is not named here (s_, 32 px of s1_) goes to ROM. */
    *(.rodata.*BUILTIN_ICONS3S48* .rodata.*BUILTIN_ICONSs0_3S[1-3]*)
  } > CODE
  .bt_icons : ALIGN(4) {
    _sbticons = .;
    *(.rodata.*BUILTIN_ICONSs0_3S48* .rodata.*BUILTIN_ICONSs1_3S48*)
    *(.rodata.*BUILTIN_ICONS3S64* .rodata.*BUILTIN_ICONSs0_3S64* .rodata.*BUILTIN_ICONSs1_3S64*)
    . = ALIGN(4);
    _ebticons = .;
  } > RAM AT > GAP
  _sibticons = LOADADDR(.bt_icons);
}
