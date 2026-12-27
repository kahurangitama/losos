/* The firmware in the flash and in RAM (Ergo E281: 4 MiB SPI-NOR, 4 MiB PSRAM). docs/need_improve/MEMORY_MAP_V2.md has the figures.
   The same image is tried from RAM: then the MMU shows a copy of .boot, .cold and .bt_image, at the end of the arena, in place of the flash.

   Everything that stays lies side by side; all that is left is one arena, and its size follows from the rest.

   PSRAM  0x04000000  stack, growing down to where the MMU shows nothing: an overflow faults instead of writing over something
                      .bss, .data, .low (code that did not fit .high)
                      arena
          0x04374000  240 KiB of the Bluetooth controller; the address is part of its image
          0x043b0000  .high (code and constants, filled first)

   Code is linked below 0x00800000 instead of where it lies in the PSRAM, so that calls between it and the flash stay short;
   `sc_enter_mapped` (os/platform/sc6531/src/cpu.rs) copies it and sets up these two views:
     VA = PA - 0x03f00000 for .high, VA = PA - 0x03b00000 for .low */
MEMORY
{
  NOR (rx)  : ORIGIN = 0x00100000, LENGTH = 0x00200000
  HIGH (rx) : ORIGIN = 0x004b0000, LENGTH = 0x00050000
  LOW (rx)  : ORIGIN = 0x00500000, LENGTH = 0x00300000
  RAM (rw)  : ORIGIN = 0x04000000, LENGTH = 0x00374000
}
_stack_size = 128K;
ENTRY(_start)

SECTIONS
{
  /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) *(.comment) *(.note*) }

  /* runs before anything has been copied: may use nothing of the other sections */
  .boot ORIGIN(NOR) : {
    KEEP(*(.vectors))
    *(.text.sc_map .text.sc_boot .text.sc_boot_init .rodata.sc_boot)
    . = ALIGN(4);
    _early_start = .; /* runs from the bottom of the stack */
    *(.text.sc_early)
    . = ALIGN(4);
    _early_end = .;
  } > NOR
  .cold : ALIGN(4) {
    INCLUDE cold.x
  } > NOR
  .bt_image : ALIGN(4) { KEEP(*(.bt_image)) } > NOR

  /* What does not fit goes on to .low (--enable-non-contiguous-regions), the last ones first. The sections named here take about
     305 KB, so the end falls among a few thousand constants of some 50 bytes, 16 to 32 KB into the sorted ones, and next to nothing
     is left over. With other sizes it still links, only less tightly: tools/ramgaps.py tells. */
  .high ORIGIN(HIGH) : ALIGN(32) {
    *(.text*11soc_sc6531e* .text*8sc_shell* .text*9sc_kernel* .text*15losos_wallpaper*)
    *(.rodata*13BUILTIN_ICONS* .rodata*8fontdata*)
    *(SORT_BY_ALIGNMENT(.rodata) SORT_BY_ALIGNMENT(.rodata.*))
    . = ALIGN(32);
  } > HIGH AT> NOR
  _high_load = LOADADDR(.high);
  _high_start = ADDR(.high) + 0x03f00000;
  _high_end = _high_start + SIZEOF(.high);

  .stack ORIGIN(RAM) (NOLOAD) : { . += _stack_size; } > RAM
  _stack_low = ORIGIN(RAM);
  _stack_top = ORIGIN(RAM) + _stack_size;
  .bss (NOLOAD) : ALIGN(32) {
    _sbss = .;
    *(.bss.*TTB*) /* aligned to 16 KiB: first, or the gap is lost */
    *(SORT_BY_ALIGNMENT(.bss) SORT_BY_ALIGNMENT(.bss.*)) *(COMMON)
    . = ALIGN(4);
    _ebss = .;
  } > RAM
  .data : ALIGN(4) {
    _sdata = .;
    *(.data .data.*)
    . = ALIGN(32);
    _edata = .;
  } > RAM AT> NOR
  _sidata = LOADADDR(.data);

  .low (_edata - 0x03b00000) : {
    *(.text .text.*)
    *(SORT_BY_ALIGNMENT(.rodata) SORT_BY_ALIGNMENT(.rodata.*))
    . = ALIGN(32);
  } > LOW AT> NOR
  _low_load = LOADADDR(.low);
  _low_start = ADDR(.low) + 0x03b00000;
  _low_end = _low_start + SIZEOF(.low);

  _arena_start = _low_end;
  _arena_end = ORIGIN(RAM) + LENGTH(RAM);
  _enter = sc_enter_mapped;
  _boot = sc_boot_entry;
  _stays = ADDR(.bt_image) + SIZEOF(.bt_image);

  ASSERT(_low_end <= _arena_end, "RAM overflow: the code reaches into the Bluetooth controller's window")
  ASSERT(_arena_end - _arena_start >= _arena_least, "less than 2 MiB left for apps")
  /* tried from RAM (cpu.rs, `launch`), the image lies at the end of the arena while the code is copied out of it */
  ASSERT(_low_end + (_low_load + SIZEOF(.low) - ORIGIN(NOR)) + 8K <= _arena_end, "no room to try the image from RAM")
  ASSERT(_low_load + SIZEOF(.low) <= 0x00300000, "the image is too long for the flash tools (END in tools/debug/loader.py)")
}
