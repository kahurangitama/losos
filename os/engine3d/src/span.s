@ The loops of span.rs, ARM926EJ-S (ARMv5TE), ARM state. r0 = Run. Every register but sp is in use, so all are saved.
@ A load gives its value one cycle late (halfwords and signed bytes two): other work stands behind it where there is some.

    .syntax unified
    .section .text.sc3d_span, "ax", %progbits
    .arm
    .p2align 5

.macro ENTER name
    .globl \name
    .type \name, %function
\name:
.endm
.macro FINISH name
    ldmfd sp!, {{r4-r11, pc}}
    .size \name, . - \name
.endm

@ ---- floor: r0 at, r1 end, r2 u, r3 du, r4 l, r5 dl, r6 texture, r7 tones, r8 along, r9 turn, lr = 0x7f << 6
.macro FLOOR_PIXEL
    mov   r10, r2, lsr #25
    add   r10, r6, r10, lsl #1
    ldrsh r10, [r10]
    add   r2, r2, r3
    mov   r12, r10, asr #11
    mov   r11, r10, lsl #21
    smulbt r12, r12, r8            @ slope along v
    mov   r11, r11, asr #27
    and   r10, r10, #0x3e
    smlabb r11, r11, r8, r12       @ slope along u
    add   r8, r8, r9
    add   r11, r11, r4, asr #4
    and   r11, lr, r11, asr #4
    orr   r10, r10, r11
    ldrh  r10, [r7, r10]
    add   r4, r4, r5
    strh  r10, [r0], #2
.endm
ENTER sc3d_floor
    stmfd sp!, {{r4-r11, lr}}
    mov   r12, r0
    ldmia r12!, {{r0, r1}}
    add   r12, r12, #8             @ no depth
    ldmia r12, {{r2-r9}}             @ u du l dl texture tones along turn
    mov   lr, #0x1fc0
    sub   r1, r1, #6
    cmp   r0, r1
    bhs   2f
1:  FLOOR_PIXEL
    FLOOR_PIXEL
    FLOOR_PIXEL
    FLOOR_PIXEL
    cmp   r0, r1
    blo   1b
2:  add   r1, r1, #6
    cmp   r0, r1
    bhs   4f
3:  FLOOR_PIXEL
    cmp   r0, r1
    blo   3b
4:
FINISH sc3d_floor

@ ---- walls: r0 at, r1 end, r2 d, r3 dd, r4 uv, r5 duv, r6 l, r7 dl, r8 texture, r9 tones, r10 along
.macro WALL name high tested
ENTER \name
    stmfd sp!, {{r4-r11, lr}}
    ldmia r0, {{r0-r10}}
    cmp   r0, r1
    bhs   3f
1:  add   lr, r0, #153600          @ the depth
    mov   r11, r2, asr #12
.if \tested
    ldrh  r12, [lr]
    add   r2, r2, r3
    cmp   r11, r12
    ble   2f
.else
    add   r2, r2, r3
.endif
    strh  r11, [lr]
    and   r11, r4, #(((1 << \high) - 1) << 8)
    mov   r12, r4, lsr #25
    orr   r11, r11, r12, lsl #1
    ldrsh r11, [r8, r11]
    mov   r12, r11, asr #11
    mov   lr, r11, lsl #21
    smulbt r12, r12, r10
    mov   lr, lr, asr #27
    and   r11, r11, #0x3e
    smlabb lr, lr, r10, r12
    add   lr, lr, r6, asr #4
    mov   lr, lr, asr #4
    and   lr, lr, #0x1fc0
    orr   r11, r11, lr
    ldrh  r11, [r9, r11]
    strh  r11, [r0]
2:  add   r0, r0, #2
    add   r4, r4, r5
    add   r6, r6, r7
    cmp   r0, r1
    blo   1b
3:
FINISH \name
.endm
    WALL sc3d_wall5 5 0
    WALL sc3d_wall6 6 0
    WALL sc3d_wall7 7 0
    WALL sc3d_face5 5 1
    WALL sc3d_face6 6 1
    WALL sc3d_face7 7 1

@ ---- models: r0 at, r1 end, r2 d, r3 dd, r4 uv, r5 duv, r6 l, r7 dl, r8 detail, r9 ramp, lr = way to the depth
.macro SOLID name glass
ENTER \name
    stmfd sp!, {{r4-r11, lr}}
    ldmia r0, {{r0-r9}}
    mov   lr, #153600
    cmp   r0, r1
    bhs   3f
1:  ldrh  r10, [r0, lr]
    mov   r12, r2, asr #12
    add   r2, r2, r3
    cmp   r12, r10
    ble   2f
    mov   r11, r4, lsr #6
    and   r11, r11, #0xfc0
    orr   r11, r11, r4, lsr #26
    ldrsb r11, [r8, r11]
    strh  r12, [r0, lr]
    add   r11, r11, r6, asr #8
    and   r11, r11, #255
    add   r11, r9, r11, lsl #1
    ldrh  r11, [r11]
.if \glass
    ldrh  r10, [r0]
    eor   r12, r10, r11
    bic   r12, r12, #0x820
    and   r10, r10, r11
    add   r11, r10, r12, lsr #1
.endif
    strh  r11, [r0]
2:  add   r0, r0, #2
    add   r4, r4, r5
    add   r6, r6, r7
    cmp   r0, r1
    blo   1b
3:
FINISH \name
.endm
    SOLID sc3d_solid 0
    SOLID sc3d_glass 1

@ ---- a tiny triangle: r0 at, r1 end of the row, r2 d, r3 dd, r4 two sides, r5 their step, r6 the third, r7 its step, r8 l, r9 dl, r10 ramp,
@ lr = way to the depth. On the stack: the block, the rows that are left
ENTER sc3d_tiny
    stmfd sp!, {{r4-r11, lr}}
    ldr   r11, [r0, #44]
    stmfd sp!, {{r0, r11}}
    ldmia r0, {{r0-r10}}
    mov   lr, #153600
    add   r1, r0, r1
1:  orr   r11, r4, r4, lsl #16
    orrs  r11, r11, r6
    bmi   2f
    ldrh  r11, [r0, lr]
    mov   r12, r2, asr #12
    cmp   r12, r11
    ble   2f
    mov   r11, r8, lsl #16
    strh  r12, [r0, lr]
    mov   r11, r11, lsr #24
    add   r11, r10, r11, lsl #1
    ldrh  r11, [r11]
    strh  r11, [r0]
2:  add   r0, r0, #2
    add   r2, r2, r3
    add   r4, r4, r5
    add   r6, r6, r7
    add   r8, r8, r9
    cmp   r0, r1
    blo   1b
    ldmia sp, {{r11, r12}}
    subs  r12, r12, #1
    beq   3f
    str   r12, [sp, #4]
    ldr   r1, [r11, #48]           @ the way to the next row
    ldr   r12, [r11, #52]
    add   r0, r0, r1
    add   r2, r2, r12
    ldr   r12, [r11, #56]
    ldr   r1, [r11, #60]
    add   r4, r4, r12
    ldr   r12, [r11, #64]
    add   r6, r6, r1
    ldr   r1, [r11, #4]
    add   r8, r8, r12
    add   r1, r0, r1
    b     1b
3:  add   sp, sp, #8
FINISH sc3d_tiny

@ ---- light: r0 at, r1 end, r2 d, r3 dd, r4 uv, r5 duv, r6 dim, r7 = 0x10821, r8 detail, r9 ramp, lr = way to the depth
ENTER sc3d_glow
    stmfd sp!, {{r4-r11, lr}}
    ldmia r0, {{r0-r9}}
    mov   lr, #153600
    mov   r7, #0x10000
    orr   r7, r7, #0x820
    orr   r7, r7, #1
    cmp   r0, r1
    bhs   3f
1:  mov   r10, r4, lsr #6
    and   r10, r10, #0xfc0
    orr   r10, r10, r4, lsr #26
    ldrsb r10, [r8, r10]
    add   r4, r4, r5
    adds  r10, r10, r6
    ble   2f
    ldrh  r11, [r0, lr]
    and   r10, r10, #127
    add   r10, r9, r10, lsl #1
    cmp   r11, r2, asr #12
    bgt   2f
    ldrh  r10, [r10]
    ldrh  r11, [r0]
    eor   r12, r10, r11
    and   r12, r12, r7
    add   r10, r10, r11
    sub   r10, r10, r12
    and   r12, r10, r7
    bic   r12, r12, #1             @ what ran over
    sub   r10, r10, r12
    sub   r12, r12, r12, lsr #5
    orr   r10, r10, r12
    strh  r10, [r0]
2:  add   r0, r0, #2
    add   r2, r2, r3
    cmp   r0, r1
    blo   1b
3:
FINISH sc3d_glow

@ ---- one colour: r0 at, r1 end, r2 d, r3 dd, r4 colour, lr way to the depth
ENTER sc3d_flat
    stmfd sp!, {{r4, lr}}
    mov   r4, r1
    mov   lr, r2
    ldmia r0, {{r0-r3}}
    cmp   r0, r1
    bhs   2f
1:  ldrh  r12, [r0, lr]
    cmp   r12, r2, asr #12
    movlt r12, r2, asr #12
    strhlt r12, [r0, lr]
    strhlt r4, [r0]
    add   r2, r2, r3
    add   r0, r0, #2
    cmp   r0, r1
    blo   1b
2:  ldmfd sp!, {{r4, pc}}
    .size sc3d_flat, . - sc3d_flat
