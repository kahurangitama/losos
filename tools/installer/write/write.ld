/* The writer lies where `launch::place` puts an image of 16 KB: right before 0x04374000. Its statics are part of the image. */
OUTPUT_FORMAT("elf32-littlearm")
OUTPUT_ARCH(arm)
ENTRY(phone_write)
SECTIONS {
	.text 0x04370000 : {
		KEEP(*(.text.head)) *(.text .text.*)
		*(.rodata .rodata.*) *(.data .data.*)
		*(.bss .bss.* COMMON)
		. = 0x4000;
	}
	/DISCARD/ : { *(.ARM.exidx .ARM.exidx.*) }
}
