/* The bring-up binary only; the firmware is laid out by map.x.
   Ergo E281 (SC6531E, 4 MiB SPI-NOR, 4 MiB PSRAM).
   The vendor ps (0x0..0xb0000) runs first: clocks, PSRAM, pins. It is entered through the
   patched `blx 0xed0` at 0x90bd4 and jumps to ROM origin below (see tools/mkapp flash).
   The firmware starts in place from flash, then runs from its copy in RAM; data/bss/arena/stack live in the PSRAM the vendor kernel
   would otherwise use for its heap. */
MEMORY
{
  /* one megabyte, see layout.x */
  CODE (rx)    : ORIGIN = 0x00100000, LENGTH = 0x74000
  WINDOW (r)   : ORIGIN = 0x00174000, LENGTH = 0x3c000
  ROM (rx)     : ORIGIN = 0x001b0000, LENGTH = 0x3f000
  BEHIND (rw)  : ORIGIN = 0x043ef000, LENGTH = 0x11000
  /* past the megabyte: stays in the flash, never copied */
  COLD (rx)    : ORIGIN = 0x00200000, LENGTH = 0x00100000
  /* 0x04300000..0x04400000 is left out: the firmware copies itself there and executes from the copy */
  RAM (rwx) : ORIGIN = 0x04100000, LENGTH = 0x00200000
}
_arena_size = 1M;   /* max RAM an app (image + bss) may use */
_stack_size = 64K;

/* Code that may be slow, executed in place, so the megabyte has room for the rest: the hidden service pages, and the USB
   loader of a resident image (feature ram-resident) with its signature check, HTTPS and the store's page (feature
   store), the list of the apps, building a page of the menu when it opens,
   the screens of the shell and their data (contacts, messages, the call log, settings). Nothing that runs while the flash is being written may be here. The big built-in icons are only data. */
SECTIONS
{
  .cold ORIGIN(COLD) : {
    INCLUDE cold.x
  } > COLD
}
