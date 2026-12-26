/* Ergo E281 (SC6531E, 4 MiB SPI-NOR, 4 MiB PSRAM).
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
    *(.text*8sc_shell7testrun*)
    *(.text*8sc_shell*5Shell4showINt* .text*8sc_shell*5Shell9key_innerINt*)
    *(.text*8sc_shell7journal* .text*8sc_shell3sms* .text*8sc_shell5write* .text*8sc_shell4book* .text*8sc_shell7options* .text*8sc_shell8personal* .text*8sc_shell8settings* .text*8sc_shell6editor* .text*8sc_shell4home* .text*8sc_shell8contacts* .text*8sc_shell8messages* .text*8sc_shell5calls* .text*8sc_shell9bluetooth* .text*8sc_shell5menus* .text*8sc_shell4ussd* .text*8sc_shell6online* .text*8sc_shell7cpuinfo*)
    *(.text*sc_ramboot* .text*ed25519_dalek* .text*curve25519_dalek* .text*4sha2* .text*6digest*)
    *(.rodata*sc_ramboot* .rodata*ed25519_dalek* .rodata*curve25519_dalek* .rodata*4sha2*)
    *(.text*sc_https* .text*embedded_tls* .text*4p256* .text*4p384* .text*10primeorder* .text*14elliptic_curve* .text*13crypto_bigint* .text*5ecdsa* .text*3aes* .text*7aes_gcm* .text*5ghash* .text*7polyval* .text*6webpki*)
    *(.rodata*sc_https* .rodata*embedded_tls* .rodata*4p256* .rodata*4p384* .rodata*10primeorder* .rodata*14elliptic_curve* .rodata*13crypto_bigint* .rodata*5ecdsa* .rodata*3aes* .rodata*7aes_gcm* .rodata*5ghash* .rodata*7polyval* .rodata*6webpki*)
    *(.text*6caviar* .text*8sc_store* .text*_3der* .text*16rustls_pki_types* .text*9const_oid*)
    *(.text*9sc_appmgr*)
    *(.rodata.bundled_app)
    *(.rodata*8sc_shell8launcher13BUILTIN_ICONS*3S48*)
  } > COLD
}
