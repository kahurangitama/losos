/* Shared SC6531E linker script. The device crate supplies memory.x defining:
     MEMORY { ROM, RAM }, and symbols  _arena_size, _stack_size
   ROM may equal RAM when the bootloader loads the whole image into RAM. */
INCLUDE memory.x
ENTRY(_start)

SECTIONS
{
  /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) *(.comment) *(.note*) }

  .text ORIGIN(ROM) : {
    KEEP(*(.vectors))
    *(.text .text.*)
    *(.rodata .rodata.*)
  } > ROM

  .data : ALIGN(4) {
    _sdata = .;
    *(.data .data.*)
    . = ALIGN(4);
    _edata = .;
  } > RAM AT > ROM
  _sidata = LOADADDR(.data);

  .bss (NOLOAD) : ALIGN(4) {
    _sbss = .;
    *(.bss .bss.*) *(COMMON)
    . = ALIGN(4);
    _ebss = .;
  } > RAM

  /* App arena: sized per device in memory.x. Everything not used by stack/bss goes to apps if
     the device sets _arena_size accordingly. */
  .arena (NOLOAD) : ALIGN(4) {
    _arena_start = .;
    . += _arena_size;
    _arena_end = .;
  } > RAM

  _stack_top = ORIGIN(RAM) + LENGTH(RAM);
  ASSERT(_stack_top - _arena_end >= _stack_size, "RAM overflow: bss + arena + stack do not fit")

}
