# Legacy ARM / Thumb verification

Use the target-confirmed architecture and compiler ABI, not modern ARM defaults. ARM926EJ-S is an ARMv5TEJ core; treat its presence on a specific board as a hardware/code hypothesis until evidenced. Reference the exact architecture manual and core TRM.

- ARM instructions are generally 32-bit aligned; classic Thumb instructions are generally 16-bit aligned, with legacy multi-halfword BL/BLX encodings. Do not assemble arbitrary Thumb-2 instructions or Cortex-M handlers for an ARMv5 target. Inspect the actual instruction encodings after compiling.
- BX/BLX and function pointers can select instruction state. For a tagged Thumb function pointer, preserve the state bit for a call; disassemble the mapped address with bit 0 cleared in Thumb mode. Do not apply that transformation to arbitrary integers.
- Architectural PC reads typically reflect instruction address plus 8 in ARM state or plus 4 in Thumb state; some operations round/alignment-adjust or have special semantics. Compute literal loads and branch targets from the relevant encoding and verify bytes.
- Confirm endian mode, vector location, CP15/cache setup, processor mode, CPSR/SPSR handling and stack ownership from target startup. Do not use Cortex-M's initial stack-pointer vector layout as a default.
- For a standard AAPCS call candidate: r0-r3 carry initial argument words; r0 is typical scalar result, r0-r1 for many 64-bit returns; r4-r8/r10/r11 are generally preserved, r9 platform-specific, r12 scratch, r13 SP, r14 LR, r15 PC. At public interfaces normal AAPCS stack alignment is 8 bytes. Legacy vendor ATPCS/private ABI may differ; inspect multiple callers, aggregate returns, variadics, compiler settings and interrupt veneers. Do not infer ABI solely from register usage.
- In exception paths, distinguish mode-specific banked registers, return semantics, saved state and interrupt masks. Check each precise exception type in the architecture manual, not a generic LR adjustment.
- CP15 MMU/cache/TLB operations, privilege and write buffering are architecture-specific. Volatile C does not make hardware accesses ordered relative to DMA; use verified platform cache maintenance and synchronization. Confirm cached/uncached aliases before interpreting a memory trace.
- Treat stores to literals that appear MMIO as candidates until mapped. Record width, access order, read-modify-write behavior and any mask field; never derive reset values from the first write alone.
- Recover stack bounds and ISR nesting separately from function-local frame. Avoid guessing function prototypes from decompiler casts.

## Cross-compiling candidates
Example only after validating the CPU and ABI:
```sh
arm-none-eabi-gcc -mcpu=arm926ej-s -marm -ffreestanding -c driver.c -o driver.o
arm-none-eabi-objdump -dr driver.o
arm-none-eabi-readelf -h -A -S driver.o
```
Choose `-mthumb` for verified compatible Thumb code. Choose the project's actual float/ABI/linker flags. Inspect whether veneers, relocation types, alignment, helper routines and linker script match the target. A relocatable object is not a bootable firmware image.
