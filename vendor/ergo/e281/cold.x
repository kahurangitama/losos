/* What is executed or read in place from the flash, for map.x and memory.x: input sections of `.cold`. */
*(.text*8sc_shell7testrun*)
*(.text*8sc_shell*5Shell4showINt* .text*8sc_shell*5Shell9key_innerINt*)
*(.text*8sc_shell7journal* .text*8sc_shell3sms* .text*8sc_shell5write* .text*8sc_shell4book* .text*8sc_shell7options* .text*8sc_shell8personal* .text*8sc_shell8settings* .text*8sc_shell6editor* .text*8sc_shell4home* .text*8sc_shell8contacts* .text*8sc_shell8messages* .text*8sc_shell5calls* .text*8sc_shell9bluetooth* .text*8sc_shell5menus* .text*8sc_shell4ussd* .text*8sc_shell6online* .text*8sc_shell7cpuinfo*)
*(.text*6sc_abi6header* .text*9sc_kernel3ext* .text*9sc_kernel5synth* .text*9sc_kernel7install* .text*8sc_shell8pictures* .text*8sc_shell6ringer*)
*(.text*sc_ramboot* .text*ed25519_dalek* .text*curve25519_dalek* .text*4sha2* .text*6digest*)
*(.rodata*sc_ramboot* .rodata*ed25519_dalek* .rodata*curve25519_dalek* .rodata*4sha2*)
*(.text*sc_https* .text*embedded_tls* .text*4p256* .text*4p384* .text*10primeorder* .text*14elliptic_curve* .text*13crypto_bigint* .text*5ecdsa* .text*3aes* .text*7aes_gcm* .text*5ghash* .text*7polyval* .text*6webpki*)
*(.rodata*sc_https* .rodata*embedded_tls* .rodata*4p256* .rodata*4p384* .rodata*10primeorder* .rodata*14elliptic_curve* .rodata*13crypto_bigint* .rodata*5ecdsa* .rodata*3aes* .rodata*7aes_gcm* .rodata*5ghash* .rodata*7polyval* .rodata*6webpki*)
*(.text*6caviar* .text*8sc_store* .text*_3der* .text*16rustls_pki_types* .text*9const_oid*)
*(.text*9sc_appmgr*)
*(.rodata.bundled_app)
/* the passport of a phone, filled in after the build */
KEEP(*(.rodata.phone))
*(.rodata*8sc_shell8launcher13BUILTIN_ICONS*3S48*)
/* blobs that are copied to where they run once, when the modem or Bluetooth starts */
*(.rodata.once)
