/* How the firmware's megabyte is divided, for memory.x (flash) and trial.x (loaded into RAM by USB).
   Running, it is the PSRAM at 0x04300000..0x04400000: a copy of the flash, or the load itself.

     CODE    code and constants, filled first
     WINDOW  0x04374000..0x043b0000 belongs to the Bluetooth controller, a processor of its own. Its image (blob B) is linked
             here, so it is in place without a second copy. Nothing of the firmware may be here once it runs.
     ROM     what did not fit CODE (the linker moves whole sections on, --enable-non-contiguous-regions), load data of .data
     BEHIND  free RAM behind the image, for a large buffer; cleared by `__main` */
SECTIONS
{
  .code ORIGIN(CODE) : {
    KEEP(*(.vectors))
    *(.text .text.*)
    *(.rodata .rodata.*)
  } > CODE

  .bt_image ORIGIN(WINDOW) : { KEEP(*(.bt_image)) } > WINDOW

  .behind (NOLOAD) : ALIGN(4) {
    _sbehind = .;
    *(.bss.behind_image)
    . = ALIGN(4);
    _ebehind = .;
  } > BEHIND
}
