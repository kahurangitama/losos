	.syntax unified
	.text
	.byte 0x00	@40000000
	.byte 0xa3	@40000001
	.byte 0x18	@40000002
	.byte 0x47	@40000003
	.byte 0x1f	@40000004
	.byte 0x00	@40000005
	.byte 0x2d	@40000006
	.byte 0xe9	@40000007
	.byte 0x00	@40000008
	.byte 0x30	@40000009
	.byte 0xa0	@4000000a
	.byte 0xe1	@4000000b
	.byte 0x88	@4000000c
	.byte 0x10	@4000000d
	.byte 0x9f	@4000000e
	.byte 0xe5	@4000000f
	.word 0xe3a02001	@40000010
	.word 0xe5812000	@40000014
	.word 0xe3530000	@40000018
	.word 0x1a000007	@4000001c
	.word 0xe59f1090	@40000020
	.word 0xe5912000	@40000024
	.word 0xe3822018	@40000028
	.word 0xe5812000	@4000002c
	.word 0xe3a01020	@40000030
	.word 0xe2411001	@40000034
	.word 0xe3510000	@40000038
	.word 0x1afffffc	@4000003c
	.word 0xe92d4000	@40000040
	.word 0xeb000055	@40000044
	.word 0xe8bd4000	@40000048
	.word 0xe3a00000	@4000004c
	.word 0xee070f90	@40000050
	.word 0xe1a00000	@40000054
	.word 0xe1a00000	@40000058
	.word 0xe1a00000	@4000005c
	.word 0xe1a00000	@40000060
	.word 0xe1a00000	@40000064
	.word 0xe1a00000	@40000068
	.word 0xe1a00000	@4000006c
	.word 0xe1a00000	@40000070
	.word 0xe1a00000	@40000074
	.word 0xe1a00000	@40000078
	.word 0xe1a00000	@4000007c
	.word 0xe1a00000	@40000080
	.word 0xe3a01c01	@40000084
	.word 0xe2411001	@40000088
	.word 0xe3510000	@4000008c
	.word 0x1afffffc	@40000090
	.word 0xe8bd001f	@40000094
	.word 0xe12fff1e	@40000098
	.word 0x042cc5ec	@4000009c
	.word 0x042cc604	@400000a0
	.word 0x042cc5f0	@400000a4
	.arm
	ldr	r1, [pc, #12]	@400000a8
	mov	r2, #1	@400000ac
	str	r2, [r1]	@400000b0
	mov	pc, r0	@400000b4
	.word 0x205000d4	@400000b8
	.word 0x205000e0	@400000bc
	.thumb
	push	{r3, r4, r5, r6, r7, lr}	@400000c0
	movs	r6, r0	@400000c2
	ldr	r0, [pc, #196]	@400000c4
	ldr	r5, [pc, #200]	@400000c6
	movs	r4, #129	@400000c8
	lsls	r4, r4, #24	@400000ca
	str	r0, [sp, #0]	@400000cc
	.thumb_func
L_400000ce:
	ldr	r7, [r4, #36]	@400000ce
	ldr	r0, [r4, #36]	@400000d0
	cmp	r7, r0	@400000d2
	bne.n	L_400000ce	@400000d4
	ldr	r0, [pc, #188]	@400000d6
	movs	r1, r6	@400000d8
	blx	L_400001a8	@400000da
	ldr	r0, [pc, #180]	@400000de
	movs	r1, r7	@400000e0
	.inst.n 0x1c40	@ adds	r0, r0, #1	@400000e2
	blx	L_400001a8	@400000e4
	adds	r0, r6, #1	@400000e8
	bne.n	L_40000112	@400000ea
	b.n	L_40000108	@400000ec
	.thumb_func
L_400000ee:
	ldr	r0, [r4, #36]	@400000ee
	ldr	r1, [r4, #36]	@400000f0
	cmp	r0, r1	@400000f2
	bne.n	L_400000ee	@400000f4
	subs	r0, r7, r0	@400000f6
	cmp	r0, #85	@400000f8
	bls.n	L_40000108	@400000fa
	ldrh	r1, [r5, #0]	@400000fc
	movs	r0, r7	@400000fe
	blx	L_400001b0	@40000100
	cmp	r0, #0	@40000104
	bne.n	L_40000110	@40000106
	.thumb_func
L_40000108:
	ldrh	r0, [r5, #0]	@40000108
	ldr	r1, [sp, #0]	@4000010a
	cmp	r0, r1	@4000010c
	beq.n	L_400000ee	@4000010e
	.thumb_func
L_40000110:
	pop	{r3, r4, r5, r6, r7, pc}	@40000110
	.thumb_func
L_40000112:
	cmp	r6, #0	@40000112
	beq.n	L_40000110	@40000114
	movs	r5, #75	@40000116
	lsls	r5, r5, #5	@40000118
	cmp	r6, r5	@4000011a
	bhi.n	L_40000120	@4000011c
	movs	r5, r6	@4000011e
	.thumb_func
L_40000120:
	ldr	r2, [pc, #116]	@40000120
	movs	r1, #0	@40000122
	ldr	r3, [r2, #8]	@40000124
	movs	r0, r1	@40000126
	movs	r6, #128	@40000128
	lsls	r3, r3, #24	@4000012a
	bpl.n	L_4000013a	@4000012c
	ldr	r3, [r2, #8]	@4000012e
	bics	r3, r6	@40000130
	str	r3, [r2, #8]	@40000132
	.thumb_func
L_40000134:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@40000134
	cmp	r1, #10	@40000136
	bcc.n	L_40000134	@40000138
	.thumb_func
L_4000013a:
	movs	r3, #26	@4000013a
	muls	r3, r5	@4000013c
	ldr	r5, [pc, #92]	@4000013e
	cmp	r3, r5	@40000140
	bls.n	L_40000146	@40000142
	movs	r3, r5	@40000144
	.thumb_func
L_40000146:
	str	r3, [r2, #0]	@40000146
	movs	r1, #0	@40000148
	.thumb_func
L_4000014a:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@4000014a
	cmp	r1, #10	@4000014c
	bcc.n	L_4000014a	@4000014e
	ldr	r3, [r2, #12]	@40000150
	movs	r1, #8	@40000152
	orrs	r3, r1	@40000154
	str	r3, [r2, #12]	@40000156
	ldr	r3, [r2, #8]	@40000158
	orrs	r3, r6	@4000015a
	str	r3, [r2, #8]	@4000015c
	b.n	L_40000166	@4000015e
	.thumb_func
L_40000160:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@40000160
	cmp	r0, r5	@40000162
	bhi.n	L_4000016c	@40000164
	.thumb_func
L_40000166:
	ldr	r3, [r2, #12]	@40000166
	lsls	r3, r3, #30	@40000168
	bpl.n	L_40000160	@4000016a
	.thumb_func
L_4000016c:
	ldr	r0, [r2, #12]	@4000016c
	orrs	r0, r1	@4000016e
	str	r0, [r2, #12]	@40000170
	ldr	r0, [r2, #8]	@40000172
	bics	r0, r6	@40000174
	str	r0, [r2, #8]	@40000176
	.thumb_func
L_40000178:
	ldr	r1, [r4, #36]	@40000178
	ldr	r0, [r4, #36]	@4000017a
	cmp	r1, r0	@4000017c
	bne.n	L_40000178	@4000017e
	ldr	r0, [pc, #16]	@40000180
	.inst.n 0x1c80	@ adds	r0, r0, #2	@40000182
	blx	L_400001a8	@40000184
	pop	{r3, r4, r5, r6, r7, pc}	@40000188
	.byte 0x00	@4000018a
	.byte 0x00	@4000018b
	.word 0x00005a5a	@4000018c
	.word 0x30000fda	@40000190
	.word 0x90525020	@40000194
	.word 0x81000040	@40000198
	.word 0x0000ffff	@4000019c
	.word 0xe51ff004	@400001a0
	.word 0x00093670	@400001a4
L_400001a8:
	.arm
	ldr	pc, [pc, #-4]	@400001a8
	.word 0x000090d7	@400001ac
L_400001b0:
	ldr	pc, [pc, #-4]	@400001b0
	.word 0x0000bc6d	@400001b4
