	.syntax unified
	.text
L_04000000:
	.word 0x2200b578	@04000000
	.word 0x68029200	@04000004
	.word 0x0615466b	@04000008
	.word 0x701d0e2d	@0400000c
	.word 0x0e1e0413	@04000010
	.word 0x705e466b	@04000014
	.word 0x0e1c0213	@04000018
	.word 0x466b0e12	@0400001c
	.word 0x2901709c	@04000020
	.word 0xd10970da	@04000024
	.word 0x022278d9	@04000028
	.word 0x04324311	@0400002c
	.word 0x431a062b	@04000030
	.word 0x60014311	@04000034
	.word 0xbd782003	@04000038
	.word 0x042a0231	@0400003c
	.word 0x43214311	@04000040
	.word 0x20026001	@04000044
	.byte 0x78	@04000048
	.byte 0xbd	@04000049
	.thumb_func
L_0400004a:
	.thumb
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@0400004a
	movs	r4, #0	@0400004c
	ldr	r6, [pc, #996]	@0400004e
	subs	r5, r4, #1	@04000050
	mov	lr, r0	@04000052
	b.n	L_04000092	@04000054
	.thumb_func
L_04000056:
	ldr	r2, [sp, #8]	@04000056
	lsls	r0, r4, #1	@04000058
	adds	r0, r0, r4	@0400005a
	adds	r0, r0, r2	@0400005c
	ldrb	r0, [r0, #2]	@0400005e
	movs	r2, #0	@04000060
	mov	ip, r0	@04000062
	.thumb_func
L_04000064:
	movs	r3, #12	@04000064
	muls	r3, r2	@04000066
	ldr	r7, [pc, #972]	@04000068
	ldrb	r7, [r7, r3]	@0400006a
	cmp	r7, ip	@0400006c
	bne.n	L_0400008a	@0400006e
	ldr	r7, [pc, #964]	@04000070
	adds	r3, r3, r7	@04000072
	ldr	r7, [r3, #4]	@04000074
	cmp	r7, lr	@04000076
	bne.n	L_0400008a	@04000078
	ldr	r3, [r3, #8]	@0400007a
	cmp	r3, r1	@0400007c
	bhi.n	L_0400008a	@0400007e
	subs	r3, r1, r3	@04000080
	cmp	r3, r5	@04000082
	bcs.n	L_0400008a	@04000084
	movs	r5, r3	@04000086
	movs	r6, r2	@04000088
	.thumb_func
L_0400008a:
	.inst.n 0x1c52	@ adds	r2, r2, #1	@0400008a
	cmp	r2, #97	@0400008c
	bcc.n	L_04000064	@0400008e
	.inst.n 0x1c64	@ adds	r4, r4, #1	@04000090
	.thumb_func
L_04000092:
	ldr	r0, [sp, #12]	@04000092
	cmp	r4, r0	@04000094
	bcc.n	L_04000056	@04000096
	ldr	r0, [pc, #920]	@04000098
	cmp	r6, r0	@0400009a
	bne.n	L_040000a4	@0400009c
	movs	r0, #107	@0400009e
	.thumb_func
L_040000a0:
	add	sp, #16	@040000a0
	pop	{r4, r5, r6, r7, pc}	@040000a2
	.thumb_func
L_040000a4:
	movs	r1, #12	@040000a4
	muls	r1, r6	@040000a6
	ldr	r0, [pc, #908]	@040000a8
	ldrb	r0, [r0, r1]	@040000aa
	b.n	L_040000a0	@040000ac
	.thumb_func
L_040000ae:
	movs	r0, #0	@040000ae
	bx	lr	@040000b0
	.thumb_func
L_040000b2:
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@040000b2
	sub	sp, #108	@040000b4
	movs	r0, #2	@040000b6
	movs	r5, #0	@040000b8
	str	r0, [sp, #8]	@040000ba
	ldr	r0, [sp, #116]	@040000bc
	ldr	r6, [sp, #144]	@040000be
	movs	r7, r5	@040000c0
	movs	r4, r5	@040000c2
	cmp	r0, #4	@040000c4
	str	r3, [sp, #4]	@040000c6
	bls.n	L_040000ce	@040000c8
	blx	L_04004b7c	@040000ca
	.thumb_func
L_040000ce:
	cmp	r6, #8	@040000ce
	bls.n	L_040000d6	@040000d0
	blx	L_04004b7c	@040000d2
	.thumb_func
L_040000d6:
	ldr	r0, [sp, #108]	@040000d6
	ldrb	r0, [r0, #24]	@040000d8
	cmp	r0, #1	@040000da
	bne.n	L_040000e0	@040000dc
	movs	r5, #2	@040000de
	.thumb_func
L_040000e0:
	ldr	r0, [sp, #116]	@040000e0
	cmp	r0, #1	@040000e2
	beq.n	L_040000f4	@040000e4
	cmp	r0, #2	@040000e6
	beq.n	L_0400011e	@040000e8
	cmp	r0, #3	@040000ea
	beq.n	L_04000122	@040000ec
	cmp	r0, #4	@040000ee
	bne.n	L_040000f4	@040000f0
	movs	r7, #3	@040000f2
	.thumb_func
L_040000f4:
	ldr	r0, [sp, #112]	@040000f4
	movs	r1, #0	@040000f6
	ldrb	r0, [r0, #0]	@040000f8
	movs	r2, #1	@040000fa
	cmp	r6, #4	@040000fc
	str	r7, [sp, #16]	@040000fe
	str	r5, [sp, #28]	@04000100
	str	r1, [sp, #24]	@04000102
	str	r0, [sp, #12]	@04000104
	bls.n	L_04000140	@04000106
	lsls	r0, r6, #30	@04000108
	lsrs	r0, r0, #30	@0400010a
	beq.n	L_0400012a	@0400010c
	cmp	r0, #1	@0400010e
	beq.n	L_0400012c	@04000110
	cmp	r0, #2	@04000112
	beq.n	L_04000126	@04000114
	cmp	r0, #3	@04000116
	bne.n	L_0400012c	@04000118
	movs	r4, #2	@0400011a
	b.n	L_0400012c	@0400011c
	.thumb_func
L_0400011e:
	movs	r7, #1	@0400011e
	b.n	L_040000f4	@04000120
	.thumb_func
L_04000122:
	movs	r7, #2	@04000122
	b.n	L_040000f4	@04000124
	.thumb_func
L_04000126:
	movs	r4, #1	@04000126
	b.n	L_0400012c	@04000128
	.thumb_func
L_0400012a:
	movs	r4, #3	@0400012a
	.thumb_func
L_0400012c:
	movs	r0, #3	@0400012c
	str	r1, [sp, #36]	@0400012e
	str	r5, [sp, #52]	@04000130
	str	r1, [sp, #60]	@04000132
	str	r2, [sp, #48]	@04000134
	str	r5, [sp, #76]	@04000136
	str	r4, [sp, #64]	@04000138
	str	r2, [sp, #72]	@0400013a
	str	r0, [sp, #40]	@0400013c
	b.n	L_0400016a	@0400013e
	.thumb_func
L_04000140:
	cmp	r6, #0	@04000140
	beq.n	L_04000168	@04000142
	cmp	r6, #1	@04000144
	beq.n	L_04000156	@04000146
	cmp	r6, #2	@04000148
	beq.n	L_04000160	@0400014a
	cmp	r6, #3	@0400014c
	beq.n	L_04000164	@0400014e
	cmp	r6, #4	@04000150
	bne.n	L_04000156	@04000152
	movs	r4, #3	@04000154
	.thumb_func
L_04000156:
	str	r5, [sp, #52]	@04000156
	str	r4, [sp, #40]	@04000158
	str	r2, [sp, #48]	@0400015a
	str	r1, [sp, #36]	@0400015c
	b.n	L_0400016c	@0400015e
	.thumb_func
L_04000160:
	movs	r4, #1	@04000160
	b.n	L_04000156	@04000162
	.thumb_func
L_04000164:
	movs	r4, #2	@04000164
	b.n	L_04000156	@04000166
	.thumb_func
L_04000168:
	movs	r0, #1	@04000168
	.thumb_func
L_0400016a:
	str	r0, [sp, #8]	@0400016a
	.thumb_func
L_0400016c:
	ldr	r0, [sp, #108]	@0400016c
	ldr	r3, [sp, #4]	@0400016e
	ldr	r0, [r0, #0]	@04000170
	ldr	r2, [sp, #8]	@04000172
	ldr	r0, [r0, #4]	@04000174
	add	r1, sp, #12	@04000176
	bl	L_04002772	@04000178
	.thumb_func
L_0400017c:
	add	sp, #124	@0400017c
	pop	{r4, r5, r6, r7, pc}	@0400017e
	.thumb_func
L_04000180:
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@04000180
	movs	r0, #0	@04000182
	sub	sp, #108	@04000184
	movs	r6, r0	@04000186
	movs	r7, r0	@04000188
	movs	r4, r0	@0400018a
	str	r0, [sp, #8]	@0400018c
	str	r0, [sp, #4]	@0400018e
	ldr	r0, [sp, #116]	@04000190
	movs	r5, r3	@04000192
	cmp	r0, #4	@04000194
	bls.n	L_0400019c	@04000196
	blx	L_04004b7c	@04000198
	.thumb_func
L_0400019c:
	ldr	r0, [sp, #144]	@0400019c
	cmp	r0, #4	@0400019e
	bls.n	L_040001b4	@040001a0
	blx	L_04004b7c	@040001a2
	b.n	L_040001b4	@040001a6
	.thumb_func
L_040001a8:
	ldrb	r0, [r5, #0]	@040001a8
	lsls	r1, r4, #3	@040001aa
	.inst.n 0x1c6d	@ adds	r5, r5, #1	@040001ac
	lsls	r0, r1	@040001ae
	orrs	r7, r0	@040001b0
	.inst.n 0x1c64	@ adds	r4, r4, #1	@040001b2
	.thumb_func
L_040001b4:
	ldr	r0, [sp, #144]	@040001b4
	cmp	r4, r0	@040001b6
	bcc.n	L_040001a8	@040001b8
	ldr	r0, [sp, #108]	@040001ba
	ldrb	r0, [r0, #24]	@040001bc
	cmp	r0, #1	@040001be
	bne.n	L_040001c6	@040001c0
	movs	r0, #2	@040001c2
	str	r0, [sp, #8]	@040001c4
	.thumb_func
L_040001c6:
	ldr	r0, [sp, #116]	@040001c6
	cmp	r0, #1	@040001c8
	beq.n	L_040001f2	@040001ca
	cmp	r0, #2	@040001cc
	beq.n	L_040001f6	@040001ce
	cmp	r0, #3	@040001d0
	beq.n	L_040001fa	@040001d2
	cmp	r0, #4	@040001d4
	bne.n	L_040001da	@040001d6
	movs	r6, #3	@040001d8
	.thumb_func
L_040001da:
	ldr	r0, [sp, #144]	@040001da
	movs	r1, #0	@040001dc
	cmp	r0, #1	@040001de
	beq.n	L_040001fe	@040001e0
	cmp	r0, #2	@040001e2
	beq.n	L_04000202	@040001e4
	cmp	r0, #3	@040001e6
	beq.n	L_04000208	@040001e8
	cmp	r0, #4	@040001ea
	bne.n	L_0400020c	@040001ec
	movs	r0, #3	@040001ee
	b.n	L_04000204	@040001f0
	.thumb_func
L_040001f2:
	movs	r6, #0	@040001f2
	b.n	L_040001da	@040001f4
	.thumb_func
L_040001f6:
	movs	r6, #1	@040001f6
	b.n	L_040001da	@040001f8
	.thumb_func
L_040001fa:
	movs	r6, #2	@040001fa
	b.n	L_040001da	@040001fc
	.thumb_func
L_040001fe:
	movs	r0, #0	@040001fe
	b.n	L_04000204	@04000200
	.thumb_func
L_04000202:
	movs	r0, #1	@04000202
	.thumb_func
L_04000204:
	str	r0, [sp, #4]	@04000204
	b.n	L_04000210	@04000206
	.thumb_func
L_04000208:
	movs	r0, #2	@04000208
	b.n	L_04000204	@0400020a
	.thumb_func
L_0400020c:
	cmp	r0, #0	@0400020c
	beq.n	L_0400022e	@0400020e
	.thumb_func
L_04000210:
	ldr	r0, [sp, #112]	@04000210
	movs	r2, #2	@04000212
	ldrb	r0, [r0, #0]	@04000214
	str	r1, [sp, #24]	@04000216
	str	r6, [sp, #16]	@04000218
	str	r0, [sp, #12]	@0400021a
	ldr	r0, [sp, #8]	@0400021c
	str	r7, [sp, #36]	@0400021e
	str	r0, [sp, #28]	@04000220
	ldr	r0, [sp, #4]	@04000222
	str	r1, [sp, #48]	@04000224
	str	r0, [sp, #40]	@04000226
	ldr	r0, [sp, #8]	@04000228
	str	r0, [sp, #52]	@0400022a
	b.n	L_0400023e	@0400022c
	.thumb_func
L_0400022e:
	ldr	r0, [sp, #112]	@0400022e
	movs	r2, #1	@04000230
	ldrb	r3, [r0, #0]	@04000232
	ldr	r0, [sp, #8]	@04000234
	str	r6, [sp, #16]	@04000236
	str	r3, [sp, #12]	@04000238
	str	r1, [sp, #24]	@0400023a
	str	r0, [sp, #28]	@0400023c
	.thumb_func
L_0400023e:
	ldr	r0, [sp, #108]	@0400023e
	movs	r3, #0	@04000240
	ldr	r0, [r0, #0]	@04000242
	add	r1, sp, #12	@04000244
	ldr	r0, [r0, #4]	@04000246
	bl	L_04002772	@04000248
	b.n	L_0400017c	@0400024c
	.thumb_func
L_0400024e:
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@0400024e
	sub	sp, #12	@04000250
	ldr	r7, [sp, #48]	@04000252
	movs	r0, #0	@04000254
	movs	r6, r1	@04000256
	movs	r4, r3	@04000258
	str	r0, [sp, #8]	@0400025a
	bl	L_04000a4c	@0400025c
	movs	r5, r0	@04000260
	.thumb_func
L_04000262:
	movs	r2, #1	@04000262
	ldr	r0, [sp, #12]	@04000264
	add	r1, sp, #20	@04000266
	add	r3, sp, #8	@04000268
	str	r2, [sp, #0]	@0400026a
	bl	L_040000b2	@0400026c
	ldr	r0, [sp, #8]	@04000270
	cmp	r7, #0	@04000272
	beq.n	L_0400027c	@04000274
	tst	r0, r4	@04000276
	beq.n	L_04000286	@04000278
	b.n	L_04000280	@0400027a
	.thumb_func
L_0400027c:
	tst	r0, r4	@0400027c
	bne.n	L_04000286	@0400027e
	.thumb_func
L_04000280:
	movs	r0, #0	@04000280
	.thumb_func
L_04000282:
	add	sp, #28	@04000282
	pop	{r4, r5, r6, r7, pc}	@04000284
	.thumb_func
L_04000286:
	bl	L_04000a4c	@04000286
	subs	r0, r0, r5	@0400028a
	cmp	r0, r6	@0400028c
	bcc.n	L_04000262	@0400028e
	movs	r0, #0	@04000290
	mvns	r0, r0	@04000292
	b.n	L_04000282	@04000294
	.thumb_func
L_04000296:
	push	{r4, lr}	@04000296
	bl	L_04004178	@04000298
	cmp	r0, #0	@0400029c
	beq.n	L_040002a4	@0400029e
	movs	r0, #0	@040002a0
	pop	{r4, pc}	@040002a2
	.thumb_func
L_040002a4:
	movs	r0, #0	@040002a4
	mvns	r0, r0	@040002a6
	pop	{r4, pc}	@040002a8
	.thumb_func
L_040002aa:
	push	{r0, r1, r4, r5, lr}	@040002aa
	movs	r4, r0	@040002ac
	ldrb	r0, [r0, #24]	@040002ae
	movs	r5, #0	@040002b0
	sub	sp, #4	@040002b2
	cmp	r0, #1	@040002b4
	bne.n	L_040002bc	@040002b6
	blx	L_04004b7c	@040002b8
	.thumb_func
L_040002bc:
	movs	r2, #0	@040002bc
	str	r2, [sp, #0]	@040002be
	movs	r2, #1	@040002c0
	movs	r0, r4	@040002c2
	movs	r3, #0	@040002c4
	add	r1, sp, #8	@040002c6
	bl	L_04000180	@040002c8
	movs	r0, #1	@040002cc
	strb	r0, [r4, #24]	@040002ce
	movs	r0, r5	@040002d0
	pop	{r1, r2, r3, r4, r5, pc}	@040002d2
	.thumb_func
L_040002d4:
	push	{r2, r3, r4, r5, r6, lr}	@040002d4
	movs	r5, r0	@040002d6
	movs	r0, #6	@040002d8
	movs	r2, #0	@040002da
	movs	r4, #125	@040002dc
	str	r2, [sp, #0]	@040002de
	str	r0, [sp, #4]	@040002e0
	lsls	r4, r4, #4	@040002e2
	movs	r2, #1	@040002e4
	movs	r0, r5	@040002e6
	movs	r3, #0	@040002e8
	add	r1, sp, #4	@040002ea
	bl	L_04000180	@040002ec
	movs	r2, #1	@040002f0
	str	r2, [sp, #0]	@040002f2
	movs	r2, #5	@040002f4
	movs	r1, r4	@040002f6
	movs	r0, r5	@040002f8
	movs	r3, #2	@040002fa
	bl	L_0400024e	@040002fc
	pop	{r2, r3, r4, r5, r6, pc}	@04000300
	.thumb_func
L_04000302:
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@04000302
	movs	r4, r0	@04000304
	ldrb	r0, [r0, #24]	@04000306
	movs	r7, r2	@04000308
	movs	r6, #0	@0400030a
	cmp	r0, #1	@0400030c
	sub	sp, #56	@0400030e
	bne.n	L_04000314	@04000310
	movs	r6, #2	@04000312
	.thumb_func
L_04000314:
	ldr	r1, [r4, #20]	@04000314
	movs	r0, r7	@04000316
	blx	L_04002ad8	@04000318
	cmp	r1, #0	@0400031c
	beq.n	L_04000328	@0400031e
	movs	r0, #0	@04000320
	mvns	r0, r0	@04000322
	.thumb_func
L_04000324:
	add	sp, #68	@04000324
	pop	{r4, r5, r6, r7, pc}	@04000326
	.thumb_func
L_04000328:
	movs	r0, r4	@04000328
	bl	L_040002d4	@0400032a
	movs	r5, r0	@0400032e
	bne.n	L_0400036a	@04000330
	str	r7, [sp, #52]	@04000332
	ldrb	r1, [r4, #25]	@04000334
	add	r0, sp, #52	@04000336
	bl	L_04000000	@04000338
	ldr	r1, [sp, #60]	@0400033c
	ldr	r2, [sp, #52]	@0400033e
	str	r1, [sp, #4]	@04000340
	movs	r1, #0	@04000342
	str	r1, [sp, #8]	@04000344
	str	r6, [sp, #20]	@04000346
	str	r1, [sp, #16]	@04000348
	str	r6, [sp, #44]	@0400034a
	str	r2, [sp, #28]	@0400034c
	str	r1, [sp, #40]	@0400034e
	str	r0, [sp, #32]	@04000350
	ldr	r0, [r4, #0]	@04000352
	movs	r2, #2	@04000354
	ldr	r0, [r0, #4]	@04000356
	movs	r3, #0	@04000358
	add	r1, sp, #4	@0400035a
	bl	L_04002772	@0400035c
	ldr	r1, [pc, #216]	@04000360
	movs	r0, r4	@04000362
	bl	L_04000296	@04000364
	movs	r5, r0	@04000368
	.thumb_func
L_0400036a:
	ldr	r0, [r4, #0]	@0400036a
	bl	L_0400275e	@0400036c
	movs	r0, r5	@04000370
	b.n	L_04000324	@04000372
	.thumb_func
L_04000374:
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@04000374
	movs	r1, #0	@04000376
	movs	r5, r2	@04000378
	movs	r2, r1	@0400037a
	sub	sp, #136	@0400037c
	add	r0, sp, #8	@0400037e
	stmia	r0!, {r1, r2}	@04000380
	movs	r6, r1	@04000382
	movs	r4, r1	@04000384
	movs	r7, r1	@04000386
	cmp	r5, #8	@04000388
	str	r1, [sp, #4]	@0400038a
	bls.n	L_04000392	@0400038c
	blx	L_04004b7c	@0400038e
	.thumb_func
L_04000392:
	ldr	r0, [sp, #136]	@04000392
	ldrb	r0, [r0, #24]	@04000394
	cmp	r0, #0	@04000396
	beq.n	L_0400039e	@04000398
	blx	L_04004b7c	@0400039a
	.thumb_func
L_0400039e:
	ldr	r0, [sp, #136]	@0400039e
	ldr	r0, [r0, #28]	@040003a0
	lsls	r1, r0, #30	@040003a2
	lsrs	r1, r1, #30	@040003a4
	cmp	r1, #2	@040003a6
	beq.n	L_040003ae	@040003a8
	cmp	r1, #1	@040003aa
	bne.n	L_040003b0	@040003ac
	.thumb_func
L_040003ae:
	str	r1, [sp, #4]	@040003ae
	.thumb_func
L_040003b0:
	lsls	r1, r0, #28	@040003b0
	lsrs	r1, r1, #30	@040003b2
	cmp	r1, #2	@040003b4
	bne.n	L_040003bc	@040003b6
	movs	r6, #2	@040003b8
	b.n	L_040003c2	@040003ba
	.thumb_func
L_040003bc:
	cmp	r1, #1	@040003bc
	bne.n	L_040003c2	@040003be
	movs	r6, #1	@040003c0
	.thumb_func
L_040003c2:
	lsls	r1, r0, #26	@040003c2
	lsrs	r1, r1, #30	@040003c4
	cmp	r1, #2	@040003c6
	bne.n	L_040003ce	@040003c8
	movs	r4, #2	@040003ca
	b.n	L_040003d4	@040003cc
	.thumb_func
L_040003ce:
	cmp	r1, #1	@040003ce
	bne.n	L_040003d4	@040003d0
	movs	r4, #1	@040003d2
	.thumb_func
L_040003d4:
	lsls	r0, r0, #24	@040003d4
	lsrs	r0, r0, #30	@040003d6
	cmp	r0, #2	@040003d8
	bne.n	L_040003e0	@040003da
	movs	r7, #2	@040003dc
	b.n	L_040003e6	@040003de
	.thumb_func
L_040003e0:
	cmp	r0, #1	@040003e0
	bne.n	L_040003e6	@040003e2
	movs	r7, #1	@040003e4
	.thumb_func
L_040003e6:
	ldr	r0, [sp, #140]	@040003e6
	ldr	r1, [sp, #4]	@040003e8
	str	r0, [sp, #16]	@040003ea
	movs	r0, #0	@040003ec
	str	r1, [sp, #32]	@040003ee
	ldr	r1, [sp, #136]	@040003f0
	str	r0, [sp, #20]	@040003f2
	str	r0, [sp, #28]	@040003f4
	ldrb	r3, [r1, #25]	@040003f6
	movs	r1, #2	@040003f8
	movs	r2, #3	@040003fa
	cmp	r3, #1	@040003fc
	str	r0, [sp, #40]	@040003fe
	bne.n	L_04000406	@04000400
	str	r2, [sp, #44]	@04000402
	b.n	L_04000408	@04000404
	.thumb_func
L_04000406:
	str	r1, [sp, #44]	@04000406
	.thumb_func
L_04000408:
	movs	r3, #1	@04000408
	cmp	r5, #4	@0400040a
	str	r6, [sp, #56]	@0400040c
	str	r0, [sp, #52]	@0400040e
	bls.n	L_0400045a	@04000410
	lsls	r5, r5, #30	@04000412
	lsrs	r5, r5, #30	@04000414
	str	r2, [sp, #8]	@04000416
	beq.n	L_04000440	@04000418
	cmp	r5, #1	@0400041a
	beq.n	L_0400042a	@0400041c
	cmp	r5, #2	@0400041e
	beq.n	L_0400042e	@04000420
	cmp	r5, #3	@04000422
	bne.n	L_04000442	@04000424
	str	r1, [sp, #12]	@04000426
	b.n	L_04000442	@04000428
	.thumb_func
L_0400042a:
	str	r0, [sp, #12]	@0400042a
	b.n	L_04000442	@0400042c
	.thumb_func
L_0400042e:
	str	r3, [sp, #12]	@0400042e
	b.n	L_04000442	@04000430
	.byte 0x00	@04000432
	.byte 0x00	@04000433
	.word 0x0000ffff	@04000434
	.word 0x04004c1c	@04000438
	.word 0x0001e848	@0400043c
	.thumb_func
L_04000440:
	str	r2, [sp, #12]	@04000440
	.thumb_func
L_04000442:
	ldr	r1, [sp, #8]	@04000442
	str	r0, [sp, #64]	@04000444
	str	r1, [sp, #68]	@04000446
	ldr	r1, [sp, #12]	@04000448
	str	r4, [sp, #80]	@0400044a
	movs	r2, #4	@0400044c
	str	r0, [sp, #76]	@0400044e
	str	r0, [sp, #88]	@04000450
	str	r4, [sp, #104]	@04000452
	str	r1, [sp, #92]	@04000454
	str	r0, [sp, #100]	@04000456
	b.n	L_0400048c	@04000458
	.thumb_func
L_0400045a:
	cmp	r5, #0	@0400045a
	beq.n	L_0400048a	@0400045c
	cmp	r5, #1	@0400045e
	beq.n	L_0400047e	@04000460
	cmp	r5, #2	@04000462
	beq.n	L_04000482	@04000464
	cmp	r5, #3	@04000466
	beq.n	L_04000486	@04000468
	cmp	r5, #4	@0400046a
	bne.n	L_04000470	@0400046c
	str	r2, [sp, #8]	@0400046e
	.thumb_func
L_04000470:
	ldr	r1, [sp, #8]	@04000470
	movs	r2, #3	@04000472
	str	r0, [sp, #64]	@04000474
	str	r4, [sp, #80]	@04000476
	str	r1, [sp, #68]	@04000478
	str	r0, [sp, #76]	@0400047a
	b.n	L_0400048c	@0400047c
	.thumb_func
L_0400047e:
	str	r0, [sp, #8]	@0400047e
	b.n	L_04000470	@04000480
	.thumb_func
L_04000482:
	str	r3, [sp, #8]	@04000482
	b.n	L_04000470	@04000484
	.thumb_func
L_04000486:
	str	r1, [sp, #8]	@04000486
	b.n	L_04000470	@04000488
	.thumb_func
L_0400048a:
	movs	r2, #2	@0400048a
	.thumb_func
L_0400048c:
	ldr	r0, [sp, #136]	@0400048c
	movs	r3, r7	@0400048e
	ldr	r0, [r0, #0]	@04000490
	add	r1, sp, #16	@04000492
	ldr	r0, [r0, #4]	@04000494
	bl	L_04002804	@04000496
	movs	r0, #0	@0400049a
	add	sp, #148	@0400049c
	pop	{r4, r5, r6, r7, pc}	@0400049e
	.thumb_func
L_040004a0:
	push	{r4, r5, r6, r7, lr}	@040004a0
	movs	r7, r1	@040004a2
	movs	r6, r0	@040004a4
	movs	r5, r2	@040004a6
	movs	r1, #0	@040004a8
	movs	r2, r1	@040004aa
	sub	sp, #132	@040004ac
	add	r0, sp, #4	@040004ae
	movs	r4, #2	@040004b0
	stmia	r0!, {r1, r2}	@040004b2
	cmp	r5, #8	@040004b4
	bls.n	L_040004bc	@040004b6
	blx	L_04004b7c	@040004b8
	.thumb_func
L_040004bc:
	ldrb	r0, [r6, #24]	@040004bc
	cmp	r0, #1	@040004be
	beq.n	L_040004c6	@040004c0
	blx	L_04004b7c	@040004c2
	.thumb_func
L_040004c6:
	movs	r0, #0	@040004c6
	str	r0, [sp, #16]	@040004c8
	str	r7, [sp, #12]	@040004ca
	str	r4, [sp, #28]	@040004cc
	str	r0, [sp, #24]	@040004ce
	ldrb	r3, [r6, #25]	@040004d0
	movs	r1, #2	@040004d2
	movs	r2, #3	@040004d4
	cmp	r3, #1	@040004d6
	str	r0, [sp, #36]	@040004d8
	bne.n	L_040004e4	@040004da
	str	r4, [sp, #52]	@040004dc
	str	r2, [sp, #40]	@040004de
	str	r0, [sp, #48]	@040004e0
	b.n	L_040004ea	@040004e2
	.thumb_func
L_040004e4:
	str	r1, [sp, #40]	@040004e4
	str	r1, [sp, #52]	@040004e6
	str	r0, [sp, #48]	@040004e8
	.thumb_func
L_040004ea:
	movs	r3, #1	@040004ea
	cmp	r5, #4	@040004ec
	bls.n	L_0400052a	@040004ee
	lsls	r5, r5, #30	@040004f0
	lsrs	r5, r5, #30	@040004f2
	str	r2, [sp, #4]	@040004f4
	beq.n	L_04000510	@040004f6
	cmp	r5, #1	@040004f8
	beq.n	L_04000508	@040004fa
	cmp	r5, #2	@040004fc
	beq.n	L_0400050c	@040004fe
	cmp	r5, #3	@04000500
	bne.n	L_04000512	@04000502
	str	r1, [sp, #8]	@04000504
	b.n	L_04000512	@04000506
	.thumb_func
L_04000508:
	str	r0, [sp, #8]	@04000508
	b.n	L_04000512	@0400050a
	.thumb_func
L_0400050c:
	str	r3, [sp, #8]	@0400050c
	b.n	L_04000512	@0400050e
	.thumb_func
L_04000510:
	str	r2, [sp, #8]	@04000510
	.thumb_func
L_04000512:
	ldr	r1, [sp, #4]	@04000512
	str	r0, [sp, #60]	@04000514
	str	r1, [sp, #64]	@04000516
	ldr	r1, [sp, #8]	@04000518
	str	r4, [sp, #76]	@0400051a
	movs	r2, #4	@0400051c
	str	r0, [sp, #72]	@0400051e
	str	r0, [sp, #84]	@04000520
	str	r4, [sp, #100]	@04000522
	str	r1, [sp, #88]	@04000524
	str	r0, [sp, #96]	@04000526
	b.n	L_0400055c	@04000528
	.thumb_func
L_0400052a:
	cmp	r5, #0	@0400052a
	beq.n	L_0400055a	@0400052c
	cmp	r5, #1	@0400052e
	beq.n	L_0400054e	@04000530
	cmp	r5, #2	@04000532
	beq.n	L_04000552	@04000534
	cmp	r5, #3	@04000536
	beq.n	L_04000556	@04000538
	cmp	r5, #4	@0400053a
	bne.n	L_04000540	@0400053c
	str	r2, [sp, #4]	@0400053e
	.thumb_func
L_04000540:
	ldr	r1, [sp, #4]	@04000540
	movs	r2, #3	@04000542
	str	r0, [sp, #60]	@04000544
	str	r4, [sp, #76]	@04000546
	str	r1, [sp, #64]	@04000548
	str	r0, [sp, #72]	@0400054a
	b.n	L_0400055c	@0400054c
	.thumb_func
L_0400054e:
	str	r0, [sp, #4]	@0400054e
	b.n	L_04000540	@04000550
	.thumb_func
L_04000552:
	str	r3, [sp, #4]	@04000552
	b.n	L_04000540	@04000554
	.thumb_func
L_04000556:
	str	r1, [sp, #4]	@04000556
	b.n	L_04000540	@04000558
	.thumb_func
L_0400055a:
	movs	r2, #2	@0400055a
	.thumb_func
L_0400055c:
	ldr	r0, [r6, #0]	@0400055c
	movs	r3, r4	@0400055e
	ldr	r0, [r0, #4]	@04000560
	add	r1, sp, #12	@04000562
	bl	L_04002804	@04000564
	movs	r0, #0	@04000568
	add	sp, #132	@0400056a
	pop	{r4, r5, r6, r7, pc}	@0400056c
	.thumb_func
L_0400056e:
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@0400056e
	movs	r0, #40	@04000570
	sub	sp, #324	@04000572
	str	r0, [sp, #316]	@04000574
	ldr	r0, [r1, #24]	@04000576
	ldr	r2, [r1, #0]	@04000578
	str	r0, [sp, #308]	@0400057a
	str	r0, [sp, #304]	@0400057c
	ldr	r0, [sp, #324]	@0400057e
	str	r2, [sp, #312]	@04000580
	ldr	r1, [r0, #0]	@04000582
	movs	r7, #0	@04000584
	ldr	r1, [r1, #4]	@04000586
	str	r7, [sp, #296]	@04000588
	str	r1, [sp, #300]	@0400058a
	str	r7, [sp, #292]	@0400058c
	ldr	r0, [r0, #16]	@0400058e
	ldr	r1, [sp, #360]	@04000590
	movs	r5, r3	@04000592
	movs	r6, r7	@04000594
	cmp	r0, r1	@04000596
	bcs.n	L_0400059e	@04000598
	blx	L_04004b7c	@0400059a
	.thumb_func
L_0400059e:
	ldr	r0, [sp, #324]	@0400059e
	ldrb	r0, [r0, #24]	@040005a0
	cmp	r0, #1	@040005a2
	bne.n	L_040005ae	@040005a4
	movs	r0, #2	@040005a6
	str	r0, [sp, #296]	@040005a8
	str	r0, [sp, #292]	@040005aa
	b.n	L_040005d6	@040005ac
	.thumb_func
L_040005ae:
	ldr	r0, [sp, #324]	@040005ae
	ldr	r0, [r0, #28]	@040005b0
	lsls	r1, r0, #22	@040005b2
	lsrs	r1, r1, #30	@040005b4
	cmp	r1, #2	@040005b6
	beq.n	L_040005be	@040005b8
	cmp	r1, #1	@040005ba
	bne.n	L_040005c0	@040005bc
	.thumb_func
L_040005be:
	str	r1, [sp, #296]	@040005be
	.thumb_func
L_040005c0:
	lsls	r1, r0, #20	@040005c0
	lsrs	r1, r1, #30	@040005c2
	cmp	r1, #2	@040005c4
	beq.n	L_040005cc	@040005c6
	cmp	r1, #1	@040005c8
	bne.n	L_040005ce	@040005ca
	.thumb_func
L_040005cc:
	str	r1, [sp, #292]	@040005cc
	.thumb_func
L_040005ce:
	lsls	r0, r0, #16	@040005ce
	lsrs	r0, r0, #30	@040005d0
	cmp	r0, #2	@040005d2
	bne.n	L_040005da	@040005d4
	.thumb_func
L_040005d6:
	movs	r6, #2	@040005d6
	b.n	L_040005e0	@040005d8
	.thumb_func
L_040005da:
	cmp	r0, #1	@040005da
	bne.n	L_040005e0	@040005dc
	movs	r6, #1	@040005de
	.thumb_func
L_040005e0:
	movs	r0, #0	@040005e0
	str	r0, [sp, #320]	@040005e2
	b.n	L_040006a0	@040005e4
	.thumb_func
L_040005e6:
	movs	r0, r1	@040005e6
	ldr	r1, [sp, #320]	@040005e8
	ldr	r4, [sp, #316]	@040005ea
	subs	r0, r0, r1	@040005ec
	cmp	r0, r4	@040005ee
	bhi.n	L_040005f4	@040005f0
	movs	r4, r0	@040005f2
	.thumb_func
L_040005f4:
	ldr	r0, [sp, #324]	@040005f4
	bl	L_040002d4	@040005f6
	movs	r7, r0	@040005fa
	bne.n	L_040006a6	@040005fc
	ldr	r0, [sp, #308]	@040005fe
	str	r0, [sp, #304]	@04000600
	ldr	r0, [sp, #324]	@04000602
	ldrb	r1, [r0, #25]	@04000604
	add	r0, sp, #304	@04000606
	bl	L_04000000	@04000608
	ldr	r3, [sp, #312]	@0400060c
	movs	r2, #0	@0400060e
	str	r3, [sp, #4]	@04000610
	str	r2, [sp, #16]	@04000612
	ldr	r3, [sp, #296]	@04000614
	str	r0, [sp, #32]	@04000616
	str	r3, [sp, #20]	@04000618
	ldr	r3, [sp, #304]	@0400061a
	ldr	r0, [sp, #292]	@0400061c
	str	r2, [sp, #8]	@0400061e
	str	r2, [sp, #40]	@04000620
	movs	r2, #2	@04000622
	str	r0, [sp, #44]	@04000624
	movs	r0, #0	@04000626
	add	r1, sp, #4	@04000628
	str	r3, [sp, #28]	@0400062a
	b.n	L_04000678	@0400062c
	.thumb_func
L_0400062e:
	subs	r3, r4, r0	@0400062e
	cmp	r3, #4	@04000630
	bcc.n	L_0400064e	@04000632
	movs	r3, #24	@04000634
	ldmia	r5!, {r7}	@04000636
	muls	r3, r2	@04000638
	.inst.n 0x1c52	@ adds	r2, r2, #1	@0400063a
	str	r7, [r1, r3]	@0400063c
	movs	r7, #3	@0400063e
	adds	r3, r3, r1	@04000640
	str	r7, [r3, #4]	@04000642
	movs	r7, #0	@04000644
	str	r7, [r3, #12]	@04000646
	.inst.n 0x1d00	@ adds	r0, r0, #4	@04000648
	str	r6, [r3, #16]	@0400064a
	b.n	L_04000678	@0400064c
	.thumb_func
L_0400064e:
	lsls	r7, r3, #30	@0400064e
	beq.n	L_04000678	@04000650
	movs	r0, #0	@04000652
	cmp	r3, #1	@04000654
	beq.n	L_04000662	@04000656
	cmp	r3, #2	@04000658
	beq.n	L_040006ac	@0400065a
	cmp	r3, #3	@0400065c
	bne.n	L_04000662	@0400065e
	movs	r0, #2	@04000660
	.thumb_func
L_04000662:
	movs	r3, #24	@04000662
	muls	r3, r2	@04000664
	ldr	r7, [r5, #0]	@04000666
	str	r7, [r1, r3]	@04000668
	adds	r3, r3, r1	@0400066a
	str	r0, [r3, #4]	@0400066c
	movs	r0, #0	@0400066e
	str	r6, [r3, #16]	@04000670
	.inst.n 0x1c52	@ adds	r2, r2, #1	@04000672
	str	r0, [r3, #12]	@04000674
	movs	r0, r4	@04000676
	.thumb_func
L_04000678:
	cmp	r0, r4	@04000678
	bcc.n	L_0400062e	@0400067a
	ldr	r0, [sp, #300]	@0400067c
	movs	r3, #0	@0400067e
	add	r1, sp, #4	@04000680
	bl	L_04002772	@04000682
	ldr	r1, [pc, #980]	@04000686
	ldr	r0, [sp, #324]	@04000688
	bl	L_04000296	@0400068a
	subs	r7, r0, #0	@0400068e
	blt.n	L_040006a6	@04000690
	ldr	r0, [sp, #320]	@04000692
	adds	r0, r0, r4	@04000694
	str	r0, [sp, #320]	@04000696
	ldr	r0, [sp, #308]	@04000698
	adds	r0, r0, r4	@0400069a
	str	r0, [sp, #308]	@0400069c
	ldr	r0, [sp, #320]	@0400069e
	.thumb_func
L_040006a0:
	ldr	r1, [sp, #360]	@040006a0
	cmp	r0, r1	@040006a2
	bcc.n	L_040005e6	@040006a4
	.thumb_func
L_040006a6:
	movs	r0, r7	@040006a6
	add	sp, #340	@040006a8
	pop	{r4, r5, r6, r7, pc}	@040006aa
	.thumb_func
L_040006ac:
	movs	r0, #1	@040006ac
	b.n	L_04000662	@040006ae
	.thumb_func
L_040006b0:
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@040006b0
	movs	r0, r1	@040006b2
	movs	r1, #0	@040006b4
	sub	sp, #68	@040006b6
	movs	r5, r1	@040006b8
	str	r1, [sp, #8]	@040006ba
	ldr	r1, [sp, #68]	@040006bc
	ldr	r1, [r1, #16]	@040006be
	str	r1, [sp, #64]	@040006c0
	blx	L_04002ad8	@040006c2
	movs	r6, r0	@040006c6
	movs	r7, r1	@040006c8
	movs	r4, #0	@040006ca
	b.n	L_04000730	@040006cc
	.thumb_func
L_040006ce:
	ldr	r1, [sp, #64]	@040006ce
	subs	r0, r0, r4	@040006d0
	subs	r1, r1, r7	@040006d2
	cmp	r0, r1	@040006d4
	bcc.n	L_040006da	@040006d6
	movs	r0, r1	@040006d8
	.thumb_func
L_040006da:
	str	r0, [sp, #60]	@040006da
	ldr	r0, [sp, #68]	@040006dc
	bl	L_040002d4	@040006de
	subs	r5, r0, #0	@040006e2
	blt.n	L_04000736	@040006e4
	ldr	r0, [sp, #104]	@040006e6
	ldr	r1, [sp, #8]	@040006e8
	str	r0, [sp, #12]	@040006ea
	movs	r0, #0	@040006ec
	str	r1, [sp, #28]	@040006ee
	str	r0, [sp, #24]	@040006f0
	ldr	r1, [sp, #64]	@040006f2
	str	r0, [sp, #16]	@040006f4
	muls	r1, r6	@040006f6
	str	r0, [sp, #48]	@040006f8
	adds	r1, r1, r7	@040006fa
	str	r1, [sp, #36]	@040006fc
	movs	r1, #3	@040006fe
	str	r1, [sp, #40]	@04000700
	ldr	r0, [sp, #8]	@04000702
	ldr	r2, [sp, #60]	@04000704
	str	r0, [sp, #52]	@04000706
	str	r2, [sp, #0]	@04000708
	ldr	r0, [sp, #80]	@0400070a
	movs	r2, #2	@0400070c
	adds	r3, r0, r4	@0400070e
	ldr	r0, [sp, #68]	@04000710
	add	r1, sp, #12	@04000712
	bl	L_0400056e	@04000714
	subs	r5, r0, #0	@04000718
	blt.n	L_04000736	@0400071a
	ldr	r1, [pc, #828]	@0400071c
	ldr	r0, [sp, #68]	@0400071e
	bl	L_04000296	@04000720
	movs	r5, r0	@04000724
	bne.n	L_04000736	@04000726
	ldr	r0, [sp, #60]	@04000728
	.inst.n 0x1c76	@ adds	r6, r6, #1	@0400072a
	movs	r7, #0	@0400072c
	adds	r4, r4, r0	@0400072e
	.thumb_func
L_04000730:
	ldr	r0, [sp, #76]	@04000730
	cmp	r4, r0	@04000732
	bcc.n	L_040006ce	@04000734
	.thumb_func
L_04000736:
	ldr	r0, [sp, #68]	@04000736
	ldr	r0, [r0, #0]	@04000738
	bl	L_0400275e	@0400073a
	movs	r0, r5	@0400073e
	add	sp, #84	@04000740
	pop	{r4, r5, r6, r7, pc}	@04000742
	.thumb_func
L_04000744:
	push	{r2, r3, r4, r5, r6, lr}	@04000744
	movs	r5, r0	@04000746
	movs	r0, #102	@04000748
	movs	r2, #0	@0400074a
	movs	r4, #1	@0400074c
	str	r2, [sp, #0]	@0400074e
	str	r0, [sp, #4]	@04000750
	movs	r2, r4	@04000752
	movs	r0, r5	@04000754
	movs	r3, #0	@04000756
	add	r1, sp, #4	@04000758
	bl	L_04000180	@0400075a
	movs	r0, #153	@0400075e
	movs	r2, #0	@04000760
	str	r2, [sp, #0]	@04000762
	str	r0, [sp, #4]	@04000764
	movs	r2, #1	@04000766
	movs	r0, r5	@04000768
	movs	r3, #0	@0400076a
	add	r1, sp, #4	@0400076c
	bl	L_04000180	@0400076e
	ldr	r3, [pc, #748]	@04000772
	movs	r1, #0	@04000774
	ldr	r2, [r3, #8]	@04000776
	movs	r0, r1	@04000778
	lsls	r5, r2, #24	@0400077a
	movs	r2, #128	@0400077c
	cmp	r5, #0	@0400077e
	bge.n	L_0400078e	@04000780
	ldr	r5, [r3, #8]	@04000782
	bics	r5, r2	@04000784
	str	r5, [r3, #8]	@04000786
	.thumb_func
L_04000788:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04000788
	cmp	r1, #10	@0400078a
	bcc.n	L_04000788	@0400078c
	.thumb_func
L_0400078e:
	movs	r1, #195	@0400078e
	ldr	r5, [pc, #720]	@04000790
	lsls	r1, r1, #2	@04000792
	str	r1, [r3, #0]	@04000794
	movs	r1, #0	@04000796
	.thumb_func
L_04000798:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04000798
	cmp	r1, #10	@0400079a
	bcc.n	L_04000798	@0400079c
	ldr	r6, [r3, #12]	@0400079e
	movs	r1, #8	@040007a0
	orrs	r6, r1	@040007a2
	str	r6, [r3, #12]	@040007a4
	ldr	r6, [r3, #8]	@040007a6
	orrs	r6, r2	@040007a8
	str	r6, [r3, #8]	@040007aa
	b.n	L_040007b4	@040007ac
	.thumb_func
L_040007ae:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@040007ae
	cmp	r0, r5	@040007b0
	bhi.n	L_040007ba	@040007b2
	.thumb_func
L_040007b4:
	ldr	r6, [r3, #12]	@040007b4
	lsls	r6, r6, #30	@040007b6
	bpl.n	L_040007ae	@040007b8
	.thumb_func
L_040007ba:
	ldr	r0, [r3, #12]	@040007ba
	orrs	r0, r1	@040007bc
	str	r0, [r3, #12]	@040007be
	ldr	r0, [r3, #8]	@040007c0
	bics	r0, r2	@040007c2
	str	r0, [r3, #8]	@040007c4
	lsls	r0, r4, #24	@040007c6
	lsrs	r0, r0, #24	@040007c8
	pop	{r2, r3, r4, r5, r6, pc}	@040007ca
	.thumb_func
L_040007cc:
	push	{r0, r4, r5, r6, r7, lr}	@040007cc
	sub	sp, #48	@040007ce
	movs	r5, #0	@040007d0
	movs	r4, #1	@040007d2
	movs	r6, #2	@040007d4
	movs	r7, #102	@040007d6
	ldr	r0, [sp, #48]	@040007d8
	movs	r2, r4	@040007da
	movs	r3, r5	@040007dc
	mov	r1, sp	@040007de
	str	r5, [sp, #4]	@040007e0
	str	r7, [sp, #0]	@040007e2
	str	r6, [sp, #16]	@040007e4
	str	r5, [sp, #12]	@040007e6
	bl	L_04002772	@040007e8
	movs	r0, #153	@040007ec
	str	r0, [sp, #0]	@040007ee
	ldr	r0, [sp, #48]	@040007f0
	movs	r2, #1	@040007f2
	movs	r3, #0	@040007f4
	mov	r1, sp	@040007f6
	str	r5, [sp, #4]	@040007f8
	str	r6, [sp, #16]	@040007fa
	str	r5, [sp, #12]	@040007fc
	bl	L_04002772	@040007fe
	ldr	r0, [sp, #48]	@04000802
	movs	r2, #1	@04000804
	movs	r3, #0	@04000806
	mov	r1, sp	@04000808
	str	r5, [sp, #4]	@0400080a
	str	r5, [sp, #12]	@0400080c
	str	r7, [sp, #0]	@0400080e
	str	r5, [sp, #16]	@04000810
	bl	L_04002772	@04000812
	movs	r0, #153	@04000816
	str	r0, [sp, #0]	@04000818
	ldr	r0, [sp, #48]	@0400081a
	movs	r2, #1	@0400081c
	movs	r3, #0	@0400081e
	mov	r1, sp	@04000820
	str	r5, [sp, #4]	@04000822
	str	r5, [sp, #12]	@04000824
	str	r5, [sp, #16]	@04000826
	bl	L_04002772	@04000828
	ldr	r3, [pc, #560]	@0400082c
	movs	r1, #0	@0400082e
	ldr	r2, [r3, #8]	@04000830
	movs	r0, r1	@04000832
	lsls	r5, r2, #24	@04000834
	movs	r2, #128	@04000836
	cmp	r5, #0	@04000838
	bge.n	L_04000848	@0400083a
	ldr	r5, [r3, #8]	@0400083c
	bics	r5, r2	@0400083e
	str	r5, [r3, #8]	@04000840
	.thumb_func
L_04000842:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04000842
	cmp	r1, #10	@04000844
	bcc.n	L_04000842	@04000846
	.thumb_func
L_04000848:
	movs	r1, #195	@04000848
	ldr	r5, [pc, #536]	@0400084a
	lsls	r1, r1, #2	@0400084c
	str	r1, [r3, #0]	@0400084e
	movs	r1, #0	@04000850
	.thumb_func
L_04000852:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04000852
	cmp	r1, #10	@04000854
	bcc.n	L_04000852	@04000856
	ldr	r6, [r3, #12]	@04000858
	movs	r1, #8	@0400085a
	orrs	r6, r1	@0400085c
	str	r6, [r3, #12]	@0400085e
	ldr	r6, [r3, #8]	@04000860
	orrs	r6, r2	@04000862
	str	r6, [r3, #8]	@04000864
	b.n	L_0400086e	@04000866
	.thumb_func
L_04000868:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04000868
	cmp	r0, r5	@0400086a
	bhi.n	L_04000874	@0400086c
	.thumb_func
L_0400086e:
	ldr	r6, [r3, #12]	@0400086e
	lsls	r6, r6, #30	@04000870
	bpl.n	L_04000868	@04000872
	.thumb_func
L_04000874:
	ldr	r0, [r3, #12]	@04000874
	orrs	r0, r1	@04000876
	str	r0, [r3, #12]	@04000878
	ldr	r0, [r3, #8]	@0400087a
	bics	r0, r2	@0400087c
	str	r0, [r3, #8]	@0400087e
	lsls	r0, r4, #24	@04000880
	lsrs	r0, r0, #24	@04000882
	add	sp, #52	@04000884
	pop	{r4, r5, r6, r7, pc}	@04000886
	push	{r4, lr}	@04000888
	movs	r2, #0	@0400088a
	movs	r1, #3	@0400088c
	str	r2, [r0, #28]	@0400088e
	bl	L_04000374	@04000890
	pop	{r4, pc}	@04000894
	push	{r3, r4, r5, lr}	@04000896
	movs	r4, r2	@04000898
	movs	r2, #2	@0400089a
	str	r2, [sp, #0]	@0400089c
	movs	r2, r4	@0400089e
	bl	L_040006b0	@040008a0
	pop	{r3, r4, r5, pc}	@040008a4
	push	{r2, r3, r4, lr}	@040008a6
	movs	r1, #117	@040008a8
	movs	r2, #0	@040008aa
	str	r2, [sp, #0]	@040008ac
	str	r1, [sp, #4]	@040008ae
	movs	r2, #1	@040008b0
	movs	r3, #0	@040008b2
	add	r1, sp, #4	@040008b4
	bl	L_04000180	@040008b6
	movs	r0, #0	@040008ba
	pop	{r2, r3, r4, pc}	@040008bc
	push	{r2, r3, r4, lr}	@040008be
	movs	r1, #122	@040008c0
	movs	r2, #0	@040008c2
	str	r2, [sp, #0]	@040008c4
	str	r1, [sp, #4]	@040008c6
	movs	r2, #1	@040008c8
	movs	r3, #0	@040008ca
	add	r1, sp, #4	@040008cc
	bl	L_04000180	@040008ce
	movs	r0, #0	@040008d2
	pop	{r2, r3, r4, pc}	@040008d4
	push	{r2, r3, r4, lr}	@040008d6
	movs	r4, r0	@040008d8
	movs	r0, #199	@040008da
	str	r0, [sp, #4]	@040008dc
	movs	r0, r4	@040008de
	bl	L_040002d4	@040008e0
	movs	r2, #0	@040008e4
	str	r2, [sp, #0]	@040008e6
	movs	r2, #1	@040008e8
	movs	r0, r4	@040008ea
	movs	r3, #0	@040008ec
	add	r1, sp, #4	@040008ee
	bl	L_04000180	@040008f0
	ldr	r1, [pc, #368]	@040008f4
	movs	r0, r4	@040008f6
	bl	L_04000296	@040008f8
	movs	r0, #1	@040008fc
	pop	{r2, r3, r4, pc}	@040008fe
	push	{r4, r5, lr}	@04000900
	movs	r0, #0	@04000902
	b.n	L_04000912	@04000904
	.thumb_func
L_04000906:
	ldrb	r5, [r1, #0]	@04000906
	movs	r4, r3	@04000908
	.inst.n 0x1c5b	@ adds	r3, r3, #1	@0400090a
	.inst.n 0x1c49	@ adds	r1, r1, #1	@0400090c
	.inst.n 0x1c40	@ adds	r0, r0, #1	@0400090e
	strb	r5, [r4, #0]	@04000910
	.thumb_func
L_04000912:
	cmp	r0, r2	@04000912
	bcc.n	L_04000906	@04000914
	movs	r0, #0	@04000916
	pop	{r4, r5, pc}	@04000918
	.thumb_func
L_0400091a:
	push	{r4, lr}	@0400091a
	movs	r4, r0	@0400091c
	bne.n	L_04000924	@0400091e
	blx	L_04004b7c	@04000920
	.thumb_func
L_04000924:
	ldrb	r1, [r4, #24]	@04000924
	movs	r0, #0	@04000926
	cmp	r1, #1	@04000928
	beq.n	L_0400092e	@0400092a
	strb	r0, [r4, #24]	@0400092c
	.thumb_func
L_0400092e:
	ldr	r0, [r4, #32]	@0400092e
	cmp	r0, #0	@04000930
	bne.n	L_04000938	@04000932
	ldr	r0, [pc, #308]	@04000934
	str	r0, [r4, #32]	@04000936
	.thumb_func
L_04000938:
	ldr	r0, [r4, #36]	@04000938
	cmp	r0, #0	@0400093a
	bne.n	L_04000942	@0400093c
	ldr	r0, [pc, #304]	@0400093e
	str	r0, [r4, #36]	@04000940
	.thumb_func
L_04000942:
	ldr	r0, [r4, #40]	@04000942
	cmp	r0, #0	@04000944
	bne.n	L_0400094c	@04000946
	blx	L_04004b7c	@04000948
	.thumb_func
L_0400094c:
	ldr	r0, [r4, #44]	@0400094c
	cmp	r0, #0	@0400094e
	bne.n	L_04000956	@04000950
	ldr	r0, [pc, #288]	@04000952
	str	r0, [r4, #44]	@04000954
	.thumb_func
L_04000956:
	ldr	r0, [r4, #48]	@04000956
	cmp	r0, #0	@04000958
	bne.n	L_04000960	@0400095a
	ldr	r0, [pc, #280]	@0400095c
	str	r0, [r4, #48]	@0400095e
	.thumb_func
L_04000960:
	ldr	r0, [r4, #52]	@04000960
	cmp	r0, #0	@04000962
	bne.n	L_0400096a	@04000964
	ldr	r0, [pc, #276]	@04000966
	str	r0, [r4, #52]	@04000968
	.thumb_func
L_0400096a:
	ldr	r0, [r4, #56]	@0400096a
	cmp	r0, #0	@0400096c
	bne.n	L_04000974	@0400096e
	ldr	r0, [pc, #268]	@04000970
	str	r0, [r4, #56]	@04000972
	.thumb_func
L_04000974:
	ldr	r0, [r4, #72]	@04000974
	cmp	r0, #0	@04000976
	bne.n	L_0400097e	@04000978
	ldr	r0, [pc, #264]	@0400097a
	str	r0, [r4, #72]	@0400097c
	.thumb_func
L_0400097e:
	pop	{r4, pc}	@0400097e
	.thumb_func
L_04000980:
	push	{r4, r5, lr}	@04000980
	movs	r4, r1	@04000982
	sub	sp, #60	@04000984
	bl	L_04002760	@04000986
	movs	r5, r0	@0400098a
	bne.n	L_04000994	@0400098c
	.thumb_func
L_0400098e:
	movs	r0, #0	@0400098e
	.thumb_func
L_04000990:
	add	sp, #60	@04000990
	pop	{r4, r5, pc}	@04000992
	.thumb_func
L_04000994:
	movs	r0, r5	@04000994
	bl	L_0400274e	@04000996
	cmp	r0, #0	@0400099a
	bne.n	L_04000a44	@0400099c
	movs	r0, #159	@0400099e
	str	r0, [sp, #12]	@040009a0
	movs	r0, #0	@040009a2
	movs	r1, #2	@040009a4
	str	r0, [sp, #28]	@040009a6
	str	r1, [sp, #40]	@040009a8
	movs	r1, #1	@040009aa
	str	r0, [sp, #16]	@040009ac
	str	r0, [sp, #24]	@040009ae
	str	r0, [sp, #36]	@040009b0
	str	r1, [sp, #48]	@040009b2
	str	r0, [sp, #52]	@040009b4
	movs	r2, #2	@040009b6
	movs	r0, r4	@040009b8
	add	r1, sp, #12	@040009ba
	add	r3, sp, #4	@040009bc
	bl	L_04002772	@040009be
	mov	r3, sp	@040009c2
	ldrb	r0, [r3, #4]	@040009c4
	cmp	r0, #224	@040009c6
	beq.n	L_04000a34	@040009c8
	bgt.n	L_040009e6	@040009ca
	cmp	r0, #31	@040009cc
	beq.n	L_04000a3e	@040009ce
	cmp	r0, #32	@040009d0
	beq.n	L_04000a3e	@040009d2
	cmp	r0, #194	@040009d4
	beq.n	L_040009fe	@040009d6
	cmp	r0, #200	@040009d8
	bne.n	L_04000a3e	@040009da
	movs	r0, r5	@040009dc
	add	r1, sp, #4	@040009de
	bl	L_04000e02	@040009e0
	b.n	L_04000a26	@040009e4
	.thumb_func
L_040009e6:
	cmp	r0, #239	@040009e6
	beq.n	L_04000a08	@040009e8
	cmp	r0, #248	@040009ea
	bne.n	L_04000a3e	@040009ec
	mov	r3, sp	@040009ee
	ldrb	r0, [r3, #5]	@040009f0
	cmp	r0, #66	@040009f2
	bne.n	L_04000a12	@040009f4
	ldrb	r0, [r3, #6]	@040009f6
	cmp	r0, #24	@040009f8
	bne.n	L_04000a3e	@040009fa
	b.n	L_04000a1e	@040009fc
	.thumb_func
L_040009fe:
	movs	r0, r5	@040009fe
	add	r1, sp, #4	@04000a00
	bl	L_0400129e	@04000a02
	b.n	L_04000a26	@04000a06
	.thumb_func
L_04000a08:
	movs	r0, r5	@04000a08
	add	r1, sp, #4	@04000a0a
	bl	L_04001936	@04000a0c
	b.n	L_04000a26	@04000a10
	.thumb_func
L_04000a12:
	cmp	r0, #67	@04000a12
	bne.n	L_04000a3e	@04000a14
	mov	r3, sp	@04000a16
	ldrb	r0, [r3, #6]	@04000a18
	cmp	r0, #23	@04000a1a
	bne.n	L_04000a3e	@04000a1c
	.thumb_func
L_04000a1e:
	movs	r0, r5	@04000a1e
	add	r1, sp, #4	@04000a20
	bl	L_040025b0	@04000a22
	.thumb_func
L_04000a26:
	movs	r4, r0	@04000a26
	beq.n	L_04000a3e	@04000a28
	movs	r0, r5	@04000a2a
	bl	L_0400275e	@04000a2c
	movs	r0, r4	@04000a30
	b.n	L_04000990	@04000a32
	.thumb_func
L_04000a34:
	movs	r0, r5	@04000a34
	add	r1, sp, #4	@04000a36
	bl	L_04001ffc	@04000a38
	b.n	L_04000a26	@04000a3c
	.thumb_func
L_04000a3e:
	movs	r0, r5	@04000a3e
	bl	L_0400275e	@04000a40
	.thumb_func
L_04000a44:
	movs	r0, r5	@04000a44
	bl	L_0400274c	@04000a46
	b.n	L_0400098e	@04000a4a
	.thumb_func
L_04000a4c:
	ldr	r2, [pc, #56]	@04000a4c
	ldr	r0, [r2, #12]	@04000a4e
	b.n	L_04000a54	@04000a50
	.thumb_func
L_04000a52:
	movs	r0, r1	@04000a52
	.thumb_func
L_04000a54:
	ldr	r1, [r2, #12]	@04000a54
	cmp	r0, r1	@04000a56
	bne.n	L_04000a52	@04000a58
	bx	lr	@04000a5a
	.word 0x00004e20	@04000a5c
	.word 0x81000040	@04000a60
	.word 0x0000ffff	@04000a64
	.word 0x0001e848	@04000a68
	.word 0x04000901	@04000a6c
	.word 0x04000897	@04000a70
	.word 0x040008d7	@04000a74
	.word 0x04000745	@04000a78
	.word 0x040008a7	@04000a7c
	.word 0x040008bf	@04000a80
	.word 0x04000889	@04000a84
	.word 0x81003000	@04000a88
	push	{r4, lr}	@04000a8c
	ldr	r1, [r0, #0]	@04000a8e
	ldr	r1, [r1, #4]	@04000a90
	lsls	r1, r1, #24	@04000a92
	lsrs	r1, r1, #24	@04000a94
	ldr	r2, [pc, #1020]	@04000a96
	ldrb	r2, [r2, r1]	@04000a98
	movs	r1, #11	@04000a9a
	bl	L_040004a0	@04000a9c
	pop	{r4, pc}	@04000aa0
	push	{r4, lr}	@04000aa2
	ldr	r1, [r0, #0]	@04000aa4
	movs	r3, #128	@04000aa6
	ldr	r1, [r1, #4]	@04000aa8
	str	r3, [r0, #28]	@04000aaa
	lsls	r2, r1, #24	@04000aac
	ldr	r3, [pc, #996]	@04000aae
	lsrs	r2, r2, #24	@04000ab0
	ldrb	r2, [r3, r2]	@04000ab2
	movs	r1, #107	@04000ab4
	bl	L_04000374	@04000ab6
	pop	{r4, pc}	@04000aba
	push	{r3, r4, r5, lr}	@04000abc
	movs	r5, #1	@04000abe
	movs	r4, r2	@04000ac0
	lsls	r5, r5, #15	@04000ac2
	movs	r2, #50	@04000ac4
	str	r5, [r0, #28]	@04000ac6
	str	r2, [sp, #0]	@04000ac8
	movs	r2, r4	@04000aca
	bl	L_040006b0	@04000acc
	pop	{r3, r4, r5, pc}	@04000ad0
	.thumb_func
L_04000ad2:
	push	{r4, lr}	@04000ad2
	sub	sp, #24	@04000ad4
	movs	r4, r0	@04000ad6
	movs	r0, #0	@04000ad8
	str	r0, [sp, #20]	@04000ada
	str	r0, [sp, #16]	@04000adc
	movs	r0, #5	@04000ade
	movs	r2, #1	@04000ae0
	str	r0, [sp, #12]	@04000ae2
	movs	r0, r4	@04000ae4
	add	r1, sp, #12	@04000ae6
	add	r3, sp, #20	@04000ae8
	str	r2, [sp, #0]	@04000aea
	bl	L_040000b2	@04000aec
	movs	r0, #53	@04000af0
	movs	r2, #1	@04000af2
	str	r0, [sp, #12]	@04000af4
	movs	r0, r4	@04000af6
	add	r1, sp, #12	@04000af8
	add	r3, sp, #16	@04000afa
	str	r2, [sp, #0]	@04000afc
	bl	L_040000b2	@04000afe
	movs	r0, r4	@04000b02
	bl	L_040002d4	@04000b04
	movs	r0, #1	@04000b08
	mov	r3, sp	@04000b0a
	str	r0, [sp, #12]	@04000b0c
	ldrb	r0, [r3, #16]	@04000b0e
	ldrb	r1, [r3, #20]	@04000b10
	movs	r2, #2	@04000b12
	lsls	r0, r0, #8	@04000b14
	orrs	r0, r1	@04000b16
	movs	r1, #1	@04000b18
	lsls	r1, r1, #9	@04000b1a
	orrs	r0, r1	@04000b1c
	str	r2, [sp, #0]	@04000b1e
	str	r0, [sp, #8]	@04000b20
	movs	r2, #1	@04000b22
	movs	r0, r4	@04000b24
	add	r1, sp, #12	@04000b26
	add	r3, sp, #8	@04000b28
	bl	L_04000180	@04000b2a
	ldr	r1, [pc, #872]	@04000b2e
	movs	r0, r4	@04000b30
	bl	L_04000296	@04000b32
	add	sp, #24	@04000b36
	pop	{r4, pc}	@04000b38
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@04000b3a
	ldr	r0, [pc, #860]	@04000b3c
	movs	r5, r1	@04000b3e
	movs	r4, r2	@04000b40
	movs	r6, #0	@04000b42
	lsls	r1, r1, #20	@04000b44
	bne.n	L_04000c2a	@04000b46
	movs	r1, #1	@04000b48
	lsls	r1, r1, #12	@04000b4a
	cmp	r4, r1	@04000b4c
	bcc.n	L_04000c2a	@04000b4e
	lsls	r1, r4, #20	@04000b50
	bne.n	L_04000c2a	@04000b52
	lsrs	r0, r5, #16	@04000b54
	lsls	r0, r0, #16	@04000b56
	cmp	r0, r5	@04000b58
	beq.n	L_04000c24	@04000b5a
	subs	r1, r0, r5	@04000b5c
	movs	r0, #1	@04000b5e
	lsls	r0, r0, #16	@04000b60
	adds	r0, r1, r0	@04000b62
	cmp	r0, r4	@04000b64
	bls.n	L_04000b6a	@04000b66
	movs	r0, r4	@04000b68
	.thumb_func
L_04000b6a:
	lsrs	r1, r5, #15	@04000b6a
	lsls	r1, r1, #15	@04000b6c
	cmp	r1, r5	@04000b6e
	beq.n	L_04000bf0	@04000b70
	subs	r2, r1, r5	@04000b72
	movs	r1, #1	@04000b74
	lsls	r1, r1, #15	@04000b76
	adds	r7, r2, r1	@04000b78
	cmp	r7, r4	@04000b7a
	bls.n	L_04000b80	@04000b7c
	movs	r7, r4	@04000b7e
	.thumb_func
L_04000b80:
	cmp	r0, r7	@04000b80
	bne.n	L_04000bc0	@04000b82
	b.n	L_04000b9e	@04000b84
	.thumb_func
L_04000b86:
	ldr	r0, [sp, #0]	@04000b86
	movs	r2, r5	@04000b88
	movs	r1, #32	@04000b8a
	bl	L_04000302	@04000b8c
	movs	r6, r0	@04000b90
	bne.n	L_04000c7a	@04000b92
	movs	r0, #1	@04000b94
	lsls	r0, r0, #12	@04000b96
	adds	r5, r5, r0	@04000b98
	subs	r7, r7, r0	@04000b9a
	subs	r4, r4, r0	@04000b9c
	.thumb_func
L_04000b9e:
	movs	r0, #1	@04000b9e
	lsls	r0, r0, #12	@04000ba0
	cmp	r7, r0	@04000ba2
	bcs.n	L_04000b86	@04000ba4
	b.n	L_04000c24	@04000ba6
	.thumb_func
L_04000ba8:
	ldr	r0, [sp, #0]	@04000ba8
	movs	r2, r5	@04000baa
	movs	r1, #32	@04000bac
	bl	L_04000302	@04000bae
	movs	r6, r0	@04000bb2
	bne.n	L_04000c7a	@04000bb4
	movs	r0, #1	@04000bb6
	lsls	r0, r0, #12	@04000bb8
	adds	r5, r5, r0	@04000bba
	subs	r7, r7, r0	@04000bbc
	subs	r4, r4, r0	@04000bbe
	.thumb_func
L_04000bc0:
	movs	r0, #1	@04000bc0
	lsls	r0, r0, #12	@04000bc2
	cmp	r7, r0	@04000bc4
	bcs.n	L_04000ba8	@04000bc6
	lsls	r7, r0, #3	@04000bc8
	cmp	r4, r7	@04000bca
	bcs.n	L_04000bf8	@04000bcc
	movs	r7, r0	@04000bce
	b.n	L_04000bea	@04000bd0
	.thumb_func
L_04000bd2:
	adds	r5, r5, r7	@04000bd2
	subs	r4, r4, r7	@04000bd4
	b.n	L_04000c24	@04000bd6
	.thumb_func
L_04000bd8:
	ldr	r0, [sp, #0]	@04000bd8
	movs	r2, r5	@04000bda
	movs	r1, #32	@04000bdc
	bl	L_04000302	@04000bde
	movs	r6, r0	@04000be2
	bne.n	L_04000c7a	@04000be4
	adds	r5, r5, r7	@04000be6
	subs	r4, r4, r7	@04000be8
	.thumb_func
L_04000bea:
	cmp	r4, r7	@04000bea
	bcs.n	L_04000bd8	@04000bec
	b.n	L_04000c24	@04000bee
	.thumb_func
L_04000bf0:
	movs	r7, #1	@04000bf0
	lsls	r7, r7, #15	@04000bf2
	cmp	r4, r7	@04000bf4
	bcc.n	L_04000c1c	@04000bf6
	.thumb_func
L_04000bf8:
	ldr	r0, [sp, #0]	@04000bf8
	movs	r2, r5	@04000bfa
	movs	r1, #82	@04000bfc
	bl	L_04000302	@04000bfe
	movs	r6, r0	@04000c02
	beq.n	L_04000bd2	@04000c04
	b.n	L_04000c7a	@04000c06
	.thumb_func
L_04000c08:
	ldr	r0, [sp, #0]	@04000c08
	movs	r2, r5	@04000c0a
	movs	r1, #32	@04000c0c
	bl	L_04000302	@04000c0e
	movs	r6, r0	@04000c12
	bne.n	L_04000c7a	@04000c14
	adds	r5, r5, r7	@04000c16
	subs	r4, r4, r7	@04000c18
	b.n	L_04000c20	@04000c1a
	.thumb_func
L_04000c1c:
	movs	r7, #1	@04000c1c
	lsls	r7, r7, #12	@04000c1e
	.thumb_func
L_04000c20:
	cmp	r4, r7	@04000c20
	bcs.n	L_04000c08	@04000c22
	.thumb_func
L_04000c24:
	movs	r7, #1	@04000c24
	lsls	r7, r7, #16	@04000c26
	b.n	L_04000c3e	@04000c28
	.thumb_func
L_04000c2a:
	b.n	L_04000c84	@04000c2a
	.thumb_func
L_04000c2c:
	ldr	r0, [sp, #0]	@04000c2c
	movs	r2, r5	@04000c2e
	movs	r1, #216	@04000c30
	bl	L_04000302	@04000c32
	movs	r6, r0	@04000c36
	bne.n	L_04000c7a	@04000c38
	adds	r5, r5, r7	@04000c3a
	subs	r4, r4, r7	@04000c3c
	.thumb_func
L_04000c3e:
	cmp	r4, r7	@04000c3e
	bcs.n	L_04000c2c	@04000c40
	movs	r7, #1	@04000c42
	lsls	r7, r7, #15	@04000c44
	b.n	L_04000c5a	@04000c46
	.thumb_func
L_04000c48:
	ldr	r0, [sp, #0]	@04000c48
	movs	r2, r5	@04000c4a
	movs	r1, #82	@04000c4c
	bl	L_04000302	@04000c4e
	movs	r6, r0	@04000c52
	bne.n	L_04000c7a	@04000c54
	adds	r5, r5, r7	@04000c56
	subs	r4, r4, r7	@04000c58
	.thumb_func
L_04000c5a:
	cmp	r4, r7	@04000c5a
	bcs.n	L_04000c48	@04000c5c
	movs	r7, #1	@04000c5e
	lsls	r7, r7, #12	@04000c60
	b.n	L_04000c76	@04000c62
	.thumb_func
L_04000c64:
	ldr	r0, [sp, #0]	@04000c64
	movs	r2, r5	@04000c66
	movs	r1, #32	@04000c68
	bl	L_04000302	@04000c6a
	movs	r6, r0	@04000c6e
	bne.n	L_04000c7a	@04000c70
	adds	r5, r5, r7	@04000c72
	subs	r4, r4, r7	@04000c74
	.thumb_func
L_04000c76:
	cmp	r4, r7	@04000c76
	bcs.n	L_04000c64	@04000c78
	.thumb_func
L_04000c7a:
	ldr	r0, [sp, #0]	@04000c7a
	ldr	r0, [r0, #0]	@04000c7c
	bl	L_0400275e	@04000c7e
	movs	r0, r6	@04000c82
	.thumb_func
L_04000c84:
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@04000c84
	push	{r4, r5, r6, r7, lr}	@04000c86
	movs	r7, r0	@04000c88
	movs	r0, r1	@04000c8a
	movs	r1, r2	@04000c8c
	movs	r2, #0	@04000c8e
	sub	sp, #20	@04000c90
	movs	r5, r2	@04000c92
	str	r2, [sp, #16]	@04000c94
	str	r2, [sp, #12]	@04000c96
	str	r2, [sp, #8]	@04000c98
	str	r2, [sp, #4]	@04000c9a
	ldr	r2, [r7, #12]	@04000c9c
	movs	r3, #1	@04000c9e
	lsls	r3, r3, #21	@04000ca0
	cmp	r2, r3	@04000ca2
	bne.n	L_04000cac	@04000ca4
	ldr	r6, [pc, #504]	@04000ca6
	movs	r4, #19	@04000ca8
	b.n	L_04000ce6	@04000caa
	.thumb_func
L_04000cac:
	movs	r3, #1	@04000cac
	lsls	r3, r3, #22	@04000cae
	cmp	r2, r3	@04000cb0
	bne.n	L_04000cba	@04000cb2
	ldr	r6, [pc, #488]	@04000cb4
	adds	r6, #57	@04000cb6
	b.n	L_04000cd4	@04000cb8
	.thumb_func
L_04000cba:
	movs	r3, #1	@04000cba
	lsls	r3, r3, #23	@04000cbc
	cmp	r2, r3	@04000cbe
	bne.n	L_04000cc8	@04000cc0
	ldr	r6, [pc, #476]	@04000cc2
	adds	r6, #120	@04000cc4
	b.n	L_04000cd4	@04000cc6
	.thumb_func
L_04000cc8:
	movs	r3, #1	@04000cc8
	lsls	r3, r3, #24	@04000cca
	cmp	r2, r3	@04000ccc
	bne.n	L_04000cd8	@04000cce
	ldr	r6, [pc, #460]	@04000cd0
	adds	r6, #183	@04000cd2
	.thumb_func
L_04000cd4:
	movs	r4, #21	@04000cd4
	b.n	L_04000ce6	@04000cd6
	.thumb_func
L_04000cd8:
	movs	r3, #1	@04000cd8
	lsls	r3, r3, #25	@04000cda
	cmp	r2, r3	@04000cdc
	bne.n	L_04000cf2	@04000cde
	ldr	r6, [pc, #444]	@04000ce0
	adds	r6, #246	@04000ce2
	movs	r4, #23	@04000ce4
	.thumb_func
L_04000ce6:
	movs	r3, r4	@04000ce6
	movs	r2, r6	@04000ce8
	bl	L_0400004a	@04000cea
	movs	r1, #0	@04000cee
	b.n	L_04000d08	@04000cf0
	.thumb_func
L_04000cf2:
	movs	r0, #0	@04000cf2
	mvns	r0, r0	@04000cf4
	.thumb_func
L_04000cf6:
	add	sp, #20	@04000cf6
	pop	{r4, r5, r6, r7, pc}	@04000cf8
	.thumb_func
L_04000cfa:
	lsls	r2, r1, #1	@04000cfa
	adds	r2, r2, r1	@04000cfc
	adds	r5, r2, r6	@04000cfe
	ldrb	r2, [r5, #2]	@04000d00
	cmp	r2, r0	@04000d02
	beq.n	L_04000d0c	@04000d04
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04000d06
	.thumb_func
L_04000d08:
	cmp	r1, r4	@04000d08
	bcc.n	L_04000cfa	@04000d0a
	.thumb_func
L_04000d0c:
	cmp	r5, #0	@04000d0c
	bne.n	L_04000d14	@04000d0e
	subs	r0, r5, #2	@04000d10
	b.n	L_04000cf6	@04000d12
	.thumb_func
L_04000d14:
	cmp	r1, r4	@04000d14
	beq.n	L_04000db2	@04000d16
	movs	r0, #5	@04000d18
	movs	r2, #1	@04000d1a
	str	r0, [sp, #16]	@04000d1c
	movs	r0, r7	@04000d1e
	add	r1, sp, #16	@04000d20
	add	r3, sp, #12	@04000d22
	str	r2, [sp, #0]	@04000d24
	bl	L_040000b2	@04000d26
	movs	r0, #53	@04000d2a
	movs	r2, #1	@04000d2c
	str	r0, [sp, #16]	@04000d2e
	movs	r0, r7	@04000d30
	add	r1, sp, #16	@04000d32
	add	r3, sp, #8	@04000d34
	str	r2, [sp, #0]	@04000d36
	bl	L_040000b2	@04000d38
	mov	r3, sp	@04000d3c
	ldrb	r0, [r3, #8]	@04000d3e
	movs	r1, #65	@04000d40
	movs	r6, #125	@04000d42
	ands	r1, r0	@04000d44
	movs	r4, #1	@04000d46
	lsls	r6, r6, #4	@04000d48
	cmp	r1, #0	@04000d4a
	beq.n	L_04000d80	@04000d4c
	ldrb	r1, [r3, #12]	@04000d4e
	ldrb	r2, [r5, #1]	@04000d50
	lsls	r1, r1, #30	@04000d52
	lsrs	r1, r1, #30	@04000d54
	orrs	r2, r1	@04000d56
	movs	r1, #190	@04000d58
	ands	r0, r1	@04000d5a
	str	r2, [sp, #12]	@04000d5c
	str	r0, [sp, #8]	@04000d5e
	ldrb	r0, [r3, #8]	@04000d60
	ldrb	r1, [r3, #12]	@04000d62
	lsls	r0, r0, #8	@04000d64
	orrs	r0, r1	@04000d66
	str	r0, [sp, #4]	@04000d68
	movs	r0, r7	@04000d6a
	bl	L_040002d4	@04000d6c
	movs	r2, #2	@04000d70
	str	r2, [sp, #0]	@04000d72
	movs	r2, #1	@04000d74
	movs	r0, r7	@04000d76
	add	r1, sp, #16	@04000d78
	add	r3, sp, #4	@04000d7a
	str	r4, [sp, #16]	@04000d7c
	b.n	L_04000da6	@04000d7e
	.thumb_func
L_04000d80:
	ldrb	r0, [r3, #12]	@04000d80
	ldrb	r1, [r5, #1]	@04000d82
	lsrs	r2, r0, #2	@04000d84
	lsls	r2, r2, #2	@04000d86
	cmp	r2, r1	@04000d88
	beq.n	L_04000db2	@04000d8a
	lsls	r0, r0, #30	@04000d8c
	lsrs	r0, r0, #30	@04000d8e
	orrs	r1, r0	@04000d90
	movs	r0, r7	@04000d92
	str	r1, [sp, #12]	@04000d94
	bl	L_040002d4	@04000d96
	movs	r2, #1	@04000d9a
	movs	r0, r7	@04000d9c
	add	r1, sp, #16	@04000d9e
	add	r3, sp, #12	@04000da0
	str	r4, [sp, #16]	@04000da2
	str	r2, [sp, #0]	@04000da4
	.thumb_func
L_04000da6:
	bl	L_04000180	@04000da6
	movs	r1, r6	@04000daa
	movs	r0, r7	@04000dac
	bl	L_04000296	@04000dae
	.thumb_func
L_04000db2:
	movs	r0, #0	@04000db2
	b.n	L_04000cf6	@04000db4
	.byte 0x3e	@04000db6
	.byte 0xb5	@04000db7
	.word 0x20000004	@04000db8
	.word 0x20059001	@04000dbc
	.word 0x90022201	@04000dc0
	.word 0xa9020020	@04000dc4
	.word 0x9200ab01	@04000dc8
	.word 0xf971f7ff	@04000dcc
	.word 0x7918466b	@04000dd0
	.word 0x0f800780	@04000dd4
	.word 0x00209001	@04000dd8
	.arm
	blx	0x5ebede0	@04000ddc
	andcs	r0, r1, r5	@04000de0
	andls	r0, r2, r2	@04000de4
	eoreq	r9, r0, r0	@04000de8
	blge	0x406b1fc	@04000dec
	.word 0xf9c6f7ff	@04000df0
	.word 0x0109217d	@04000df4
	.word 0xf7ff0020	@04000df8
	.word 0x0028fa4c	@04000dfc
	.byte 0x3e	@04000e00
	.byte 0xbd	@04000e01
	.thumb_func
L_04000e02:
	.thumb
	push	{r1, r2, r3, r4, r5, r6, r7, lr}	@04000e02
	ldrb	r3, [r1, #1]	@04000e04
	ldrb	r5, [r1, #2]	@04000e06
	movs	r4, #0	@04000e08
	ldr	r6, [pc, #152]	@04000e0a
	movs	r2, r4	@04000e0c
	lsls	r3, r3, #8	@04000e0e
	orrs	r5, r3	@04000e10
	.thumb_func
L_04000e12:
	movs	r3, #20	@04000e12
	muls	r3, r2	@04000e14
	adds	r3, r3, r6	@04000e16
	ldrh	r7, [r3, #0]	@04000e18
	cmp	r7, r5	@04000e1a
	beq.n	L_04000e24	@04000e1c
	.inst.n 0x1c52	@ adds	r2, r2, #1	@04000e1e
	cmp	r2, #7	@04000e20
	bcc.n	L_04000e12	@04000e22
	.thumb_func
L_04000e24:
	cmp	r2, #7	@04000e24
	beq.n	L_04000e3e	@04000e26
	ldr	r2, [r0, #4]	@04000e28
	cmp	r2, #0	@04000e2a
	bne.n	L_04000e32	@04000e2c
	ldr	r4, [pc, #120]	@04000e2e
	b.n	L_04000e3a	@04000e30
	.thumb_func
L_04000e32:
	cmp	r2, #1	@04000e32
	bne.n	L_04000e3a	@04000e34
	ldr	r4, [pc, #112]	@04000e36
	adds	r4, #84	@04000e38
	.thumb_func
L_04000e3a:
	cmp	r4, #0	@04000e3a
	bne.n	L_04000e42	@04000e3c
	.thumb_func
L_04000e3e:
	movs	r0, #0	@04000e3e
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@04000e40
	.thumb_func
L_04000e42:
	str	r3, [r4, #80]	@04000e42
	str	r0, [r4, #0]	@04000e44
	ldr	r2, [r3, #12]	@04000e46
	str	r2, [r4, #4]	@04000e48
	ldrb	r2, [r1, #1]	@04000e4a
	ldrb	r5, [r1, #0]	@04000e4c
	ldrb	r6, [r1, #2]	@04000e4e
	lsls	r1, r2, #8	@04000e50
	lsls	r2, r5, #16	@04000e52
	orrs	r1, r2	@04000e54
	orrs	r1, r6	@04000e56
	movs	r2, #0	@04000e58
	str	r1, [r4, #8]	@04000e5a
	strb	r2, [r4, #24]	@04000e5c
	strb	r2, [r4, #25]	@04000e5e
	ldr	r2, [pc, #72]	@04000e60
	str	r2, [r4, #40]	@04000e62
	ldr	r2, [pc, #72]	@04000e64
	str	r2, [r4, #32]	@04000e66
	ldr	r2, [pc, #72]	@04000e68
	str	r2, [r4, #48]	@04000e6a
	ldr	r2, [pc, #72]	@04000e6c
	str	r2, [r4, #68]	@04000e6e
	ldr	r2, [pc, #72]	@04000e70
	str	r2, [r4, #72]	@04000e72
	ldr	r2, [pc, #72]	@04000e74
	str	r2, [r4, #60]	@04000e76
	ldr	r2, [pc, #72]	@04000e78
	str	r2, [r4, #64]	@04000e7a
	ldrh	r2, [r3, #2]	@04000e7c
	str	r2, [r4, #16]	@04000e7e
	ldrh	r2, [r3, #2]	@04000e80
	ldrh	r5, [r3, #4]	@04000e82
	muls	r2, r5	@04000e84
	str	r2, [r4, #20]	@04000e86
	ldrh	r5, [r3, #2]	@04000e88
	ldrh	r2, [r3, #4]	@04000e8a
	ldrh	r6, [r3, #6]	@04000e8c
	ldrh	r7, [r3, #8]	@04000e8e
	muls	r5, r2	@04000e90
	b.n	L_04000ec8	@04000e92
	.word 0x042cc05c	@04000e94
	.word 0x00030d40	@04000e98
	.word 0xffffffff	@04000e9c
	.word 0x040050a8	@04000ea0
	.word 0x040051e4	@04000ea4
	.word 0x042f4aa0	@04000ea8
	.word 0x04000b3b	@04000eac
	.word 0x04000901	@04000eb0
	.word 0x04000745	@04000eb4
	.word 0x04000a8d	@04000eb8
	.word 0x04000aa3	@04000ebc
	.word 0x04000c87	@04000ec0
	.word 0x04000db7	@04000ec4
	.thumb_func
L_04000ec8:
	muls	r6, r7	@04000ec8
	ldr	r2, [pc, #164]	@04000eca
	muls	r5, r6	@04000ecc
	str	r5, [r4, #12]	@04000ece
	ldrb	r3, [r3, #18]	@04000ed0
	cmp	r3, #2	@04000ed2
	beq.n	L_04000f54	@04000ed4
	movs	r6, #16	@04000ed6
	adds	r5, r2, #2	@04000ed8
	cmp	r3, #4	@04000eda
	beq.n	L_04000ef8	@04000edc
	movs	r7, #3	@04000ede
	cmp	r3, #6	@04000ee0
	bne.n	L_04000f20	@04000ee2
	lsls	r1, r1, #24	@04000ee4
	lsrs	r1, r1, #24	@04000ee6
	movs	r3, #32	@04000ee8
	cmp	r1, #22	@04000eea
	beq.n	L_04000ef2	@04000eec
	cmp	r1, #23	@04000eee
	bne.n	L_04000f1c	@04000ef0
	.thumb_func
L_04000ef2:
	ldr	r1, [r0, #4]	@04000ef2
	strb	r3, [r5, r1]	@04000ef4
	b.n	L_04000f20	@04000ef6
	.thumb_func
L_04000ef8:
	lsls	r1, r1, #24	@04000ef8
	lsrs	r1, r1, #24	@04000efa
	cmp	r1, #21	@04000efc
	beq.n	L_04000f08	@04000efe
	cmp	r1, #22	@04000f00
	beq.n	L_04000f08	@04000f02
	cmp	r1, #23	@04000f04
	bne.n	L_04000f0e	@04000f06
	.thumb_func
L_04000f08:
	ldr	r1, [r0, #4]	@04000f08
	strb	r6, [r5, r1]	@04000f0a
	b.n	L_04000f14	@04000f0c
	.thumb_func
L_04000f0e:
	ldr	r3, [r0, #4]	@04000f0e
	movs	r1, #0	@04000f10
	strb	r1, [r5, r3]	@04000f12
	.thumb_func
L_04000f14:
	movs	r1, #2	@04000f14
	.thumb_func
L_04000f16:
	ldr	r0, [r0, #4]	@04000f16
	strb	r1, [r2, r0]	@04000f18
	b.n	L_04000f24	@04000f1a
	.thumb_func
L_04000f1c:
	ldr	r1, [r0, #4]	@04000f1c
	strb	r6, [r5, r1]	@04000f1e
	.thumb_func
L_04000f20:
	ldr	r0, [r0, #4]	@04000f20
	strb	r7, [r2, r0]	@04000f22
	.thumb_func
L_04000f24:
	ldr	r0, [r4, #80]	@04000f24
	ldrb	r0, [r0, #16]	@04000f26
	cmp	r0, #1	@04000f28
	bne.n	L_04000f58	@04000f2a
	ldr	r0, [pc, #68]	@04000f2c
	str	r0, [r4, #36]	@04000f2e
	movs	r0, #192	@04000f30
	str	r0, [sp, #4]	@04000f32
	movs	r0, r4	@04000f34
	bl	L_04000ad2	@04000f36
	movs	r1, #56	@04000f3a
	movs	r0, r4	@04000f3c
	bl	L_040002aa	@04000f3e
	ldr	r3, [pc, #44]	@04000f42
	movs	r2, #1	@04000f44
	movs	r0, r4	@04000f46
	.inst.n 0x1c9b	@ adds	r3, r3, #2	@04000f48
	add	r1, sp, #4	@04000f4a
	str	r2, [sp, #0]	@04000f4c
	bl	L_04000180	@04000f4e
	b.n	L_04000f62	@04000f52
	.thumb_func
L_04000f54:
	movs	r1, #1	@04000f54
	b.n	L_04000f16	@04000f56
	.thumb_func
L_04000f58:
	ldr	r0, [pc, #28]	@04000f58
	str	r0, [r4, #36]	@04000f5a
	movs	r0, r4	@04000f5c
	bl	L_04000ad2	@04000f5e
	.thumb_func
L_04000f62:
	ldr	r0, [r4, #80]	@04000f62
	ldrb	r1, [r0, #17]	@04000f64
	movs	r0, r4	@04000f66
	bl	L_040000ae	@04000f68
	movs	r0, r4	@04000f6c
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@04000f6e
	.word 0x042cc05c	@04000f70
	.word 0x04000897	@04000f74
	.word 0x04000abd	@04000f78
	push	{r2, r3, r4, lr}	@04000f7c
	movs	r1, #176	@04000f7e
	movs	r2, #0	@04000f80
	str	r2, [sp, #0]	@04000f82
	str	r1, [sp, #4]	@04000f84
	movs	r2, #1	@04000f86
	movs	r3, #0	@04000f88
	add	r1, sp, #4	@04000f8a
	bl	L_04000180	@04000f8c
	movs	r0, #0	@04000f90
	pop	{r2, r3, r4, pc}	@04000f92
	push	{r2, r3, r4, lr}	@04000f94
	movs	r1, #48	@04000f96
	movs	r2, #0	@04000f98
	str	r2, [sp, #0]	@04000f9a
	str	r1, [sp, #4]	@04000f9c
	movs	r2, #1	@04000f9e
	movs	r3, #0	@04000fa0
	add	r1, sp, #4	@04000fa2
	bl	L_04000180	@04000fa4
	movs	r0, #0	@04000fa8
	pop	{r2, r3, r4, pc}	@04000faa
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@04000fac
	movs	r5, r1	@04000fae
	movs	r4, r2	@04000fb0
	movs	r6, #0	@04000fb2
	lsls	r1, r1, #20	@04000fb4
	ldr	r0, [pc, #1020]	@04000fb6
	bne.n	L_0400109c	@04000fb8
	movs	r1, #1	@04000fba
	lsls	r1, r1, #12	@04000fbc
	cmp	r4, r1	@04000fbe
	bcc.n	L_0400109c	@04000fc0
	lsls	r1, r4, #20	@04000fc2
	bne.n	L_0400109c	@04000fc4
	lsrs	r0, r5, #16	@04000fc6
	lsls	r0, r0, #16	@04000fc8
	cmp	r0, r5	@04000fca
	beq.n	L_04001096	@04000fcc
	subs	r1, r0, r5	@04000fce
	movs	r0, #1	@04000fd0
	lsls	r0, r0, #16	@04000fd2
	adds	r0, r1, r0	@04000fd4
	cmp	r0, r4	@04000fd6
	bls.n	L_04000fdc	@04000fd8
	movs	r0, r4	@04000fda
	.thumb_func
L_04000fdc:
	lsrs	r1, r5, #15	@04000fdc
	lsls	r1, r1, #15	@04000fde
	cmp	r1, r5	@04000fe0
	beq.n	L_04001062	@04000fe2
	subs	r2, r1, r5	@04000fe4
	movs	r1, #1	@04000fe6
	lsls	r1, r1, #15	@04000fe8
	adds	r7, r2, r1	@04000fea
	cmp	r7, r4	@04000fec
	bls.n	L_04000ff2	@04000fee
	movs	r7, r4	@04000ff0
	.thumb_func
L_04000ff2:
	cmp	r0, r7	@04000ff2
	bne.n	L_04001032	@04000ff4
	b.n	L_04001010	@04000ff6
	.thumb_func
L_04000ff8:
	ldr	r0, [sp, #0]	@04000ff8
	movs	r2, r5	@04000ffa
	movs	r1, #32	@04000ffc
	bl	L_04000302	@04000ffe
	movs	r6, r0	@04001002
	bne.n	L_040010ec	@04001004
	movs	r0, #1	@04001006
	lsls	r0, r0, #12	@04001008
	adds	r5, r5, r0	@0400100a
	subs	r7, r7, r0	@0400100c
	subs	r4, r4, r0	@0400100e
	.thumb_func
L_04001010:
	movs	r0, #1	@04001010
	lsls	r0, r0, #12	@04001012
	cmp	r7, r0	@04001014
	bcs.n	L_04000ff8	@04001016
	b.n	L_04001096	@04001018
	.thumb_func
L_0400101a:
	ldr	r0, [sp, #0]	@0400101a
	movs	r2, r5	@0400101c
	movs	r1, #32	@0400101e
	bl	L_04000302	@04001020
	movs	r6, r0	@04001024
	bne.n	L_040010ec	@04001026
	movs	r0, #1	@04001028
	lsls	r0, r0, #12	@0400102a
	adds	r5, r5, r0	@0400102c
	subs	r7, r7, r0	@0400102e
	subs	r4, r4, r0	@04001030
	.thumb_func
L_04001032:
	movs	r0, #1	@04001032
	lsls	r0, r0, #12	@04001034
	cmp	r7, r0	@04001036
	bcs.n	L_0400101a	@04001038
	lsls	r7, r0, #3	@0400103a
	cmp	r4, r7	@0400103c
	bcs.n	L_0400106a	@0400103e
	movs	r7, r0	@04001040
	b.n	L_0400105c	@04001042
	.thumb_func
L_04001044:
	adds	r5, r5, r7	@04001044
	subs	r4, r4, r7	@04001046
	b.n	L_04001096	@04001048
	.thumb_func
L_0400104a:
	ldr	r0, [sp, #0]	@0400104a
	movs	r2, r5	@0400104c
	movs	r1, #32	@0400104e
	bl	L_04000302	@04001050
	movs	r6, r0	@04001054
	bne.n	L_040010ec	@04001056
	adds	r5, r5, r7	@04001058
	subs	r4, r4, r7	@0400105a
	.thumb_func
L_0400105c:
	cmp	r4, r7	@0400105c
	bcs.n	L_0400104a	@0400105e
	b.n	L_04001096	@04001060
	.thumb_func
L_04001062:
	movs	r7, #1	@04001062
	lsls	r7, r7, #15	@04001064
	cmp	r4, r7	@04001066
	bcc.n	L_0400108e	@04001068
	.thumb_func
L_0400106a:
	ldr	r0, [sp, #0]	@0400106a
	movs	r2, r5	@0400106c
	movs	r1, #82	@0400106e
	bl	L_04000302	@04001070
	movs	r6, r0	@04001074
	beq.n	L_04001044	@04001076
	b.n	L_040010ec	@04001078
	.thumb_func
L_0400107a:
	ldr	r0, [sp, #0]	@0400107a
	movs	r2, r5	@0400107c
	movs	r1, #32	@0400107e
	bl	L_04000302	@04001080
	movs	r6, r0	@04001084
	bne.n	L_040010ec	@04001086
	adds	r5, r5, r7	@04001088
	subs	r4, r4, r7	@0400108a
	b.n	L_04001092	@0400108c
	.thumb_func
L_0400108e:
	movs	r7, #1	@0400108e
	lsls	r7, r7, #12	@04001090
	.thumb_func
L_04001092:
	cmp	r4, r7	@04001092
	bcs.n	L_0400107a	@04001094
	.thumb_func
L_04001096:
	movs	r7, #1	@04001096
	lsls	r7, r7, #16	@04001098
	b.n	L_040010b0	@0400109a
	.thumb_func
L_0400109c:
	b.n	L_040010f6	@0400109c
	.thumb_func
L_0400109e:
	ldr	r0, [sp, #0]	@0400109e
	movs	r2, r5	@040010a0
	movs	r1, #216	@040010a2
	bl	L_04000302	@040010a4
	movs	r6, r0	@040010a8
	bne.n	L_040010ec	@040010aa
	adds	r5, r5, r7	@040010ac
	subs	r4, r4, r7	@040010ae
	.thumb_func
L_040010b0:
	cmp	r4, r7	@040010b0
	bcs.n	L_0400109e	@040010b2
	movs	r7, #1	@040010b4
	lsls	r7, r7, #15	@040010b6
	b.n	L_040010cc	@040010b8
	.thumb_func
L_040010ba:
	ldr	r0, [sp, #0]	@040010ba
	movs	r2, r5	@040010bc
	movs	r1, #82	@040010be
	bl	L_04000302	@040010c0
	movs	r6, r0	@040010c4
	bne.n	L_040010ec	@040010c6
	adds	r5, r5, r7	@040010c8
	subs	r4, r4, r7	@040010ca
	.thumb_func
L_040010cc:
	cmp	r4, r7	@040010cc
	bcs.n	L_040010ba	@040010ce
	movs	r7, #1	@040010d0
	lsls	r7, r7, #12	@040010d2
	b.n	L_040010e8	@040010d4
	.thumb_func
L_040010d6:
	ldr	r0, [sp, #0]	@040010d6
	movs	r2, r5	@040010d8
	movs	r1, #32	@040010da
	bl	L_04000302	@040010dc
	movs	r6, r0	@040010e0
	bne.n	L_040010ec	@040010e2
	adds	r5, r5, r7	@040010e4
	subs	r4, r4, r7	@040010e6
	.thumb_func
L_040010e8:
	cmp	r4, r7	@040010e8
	bcs.n	L_040010d6	@040010ea
	.thumb_func
L_040010ec:
	ldr	r0, [sp, #0]	@040010ec
	ldr	r0, [r0, #0]	@040010ee
	bl	L_0400275e	@040010f0
	movs	r0, r6	@040010f4
	.thumb_func
L_040010f6:
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@040010f6
	push	{r4, r5, r6, lr}	@040010f8
	ldr	r1, [r0, #0]	@040010fa
	movs	r5, r0	@040010fc
	ldr	r1, [r1, #4]	@040010fe
	ldrb	r0, [r0, #24]	@04001100
	lsls	r4, r1, #24	@04001102
	lsrs	r4, r4, #24	@04001104
	cmp	r0, #1	@04001106
	beq.n	L_0400110e	@04001108
	blx	L_04004b7c	@0400110a
	.thumb_func
L_0400110e:
	ldr	r0, [pc, #680]	@0400110e
	movs	r1, #235	@04001110
	ldrb	r2, [r0, r4]	@04001112
	movs	r0, r5	@04001114
	bl	L_040004a0	@04001116
	movs	r0, #0	@0400111a
	pop	{r4, r5, r6, pc}	@0400111c
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@0400111e
	movs	r0, r1	@04001120
	sub	sp, #16	@04001122
	movs	r1, r2	@04001124
	movs	r7, #0	@04001126
	ldr	r2, [sp, #16]	@04001128
	str	r7, [sp, #12]	@0400112a
	str	r7, [sp, #8]	@0400112c
	ldr	r2, [r2, #12]	@0400112e
	movs	r3, #1	@04001130
	movs	r4, r7	@04001132
	lsls	r3, r3, #23	@04001134
	cmp	r2, r3	@04001136
	bne.n	L_04001140	@04001138
	ldr	r6, [pc, #640]	@0400113a
	movs	r5, #15	@0400113c
	b.n	L_0400114e	@0400113e
	.thumb_func
L_04001140:
	movs	r3, #1	@04001140
	lsls	r3, r3, #24	@04001142
	cmp	r2, r3	@04001144
	bne.n	L_0400117a	@04001146
	ldr	r6, [pc, #624]	@04001148
	adds	r6, #45	@0400114a
	movs	r5, #18	@0400114c
	.thumb_func
L_0400114e:
	movs	r3, r5	@0400114e
	movs	r2, r6	@04001150
	bl	L_0400004a	@04001152
	movs	r1, #0	@04001156
	b.n	L_04001168	@04001158
	.thumb_func
L_0400115a:
	lsls	r2, r1, #1	@0400115a
	adds	r2, r2, r1	@0400115c
	adds	r4, r2, r6	@0400115e
	ldrb	r2, [r4, #2]	@04001160
	cmp	r2, r0	@04001162
	beq.n	L_0400116c	@04001164
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04001166
	.thumb_func
L_04001168:
	cmp	r1, r5	@04001168
	bcc.n	L_0400115a	@0400116a
	.thumb_func
L_0400116c:
	cmp	r4, #0	@0400116c
	bne.n	L_04001176	@0400116e
	subs	r0, r4, #2	@04001170
	.thumb_func
L_04001172:
	add	sp, #28	@04001172
	pop	{r4, r5, r6, r7, pc}	@04001174
	.thumb_func
L_04001176:
	cmp	r1, r5	@04001176
	bne.n	L_04001180	@04001178
	.thumb_func
L_0400117a:
	movs	r0, #0	@0400117a
	mvns	r0, r0	@0400117c
	b.n	L_04001172	@0400117e
	.thumb_func
L_04001180:
	movs	r0, #5	@04001180
	movs	r2, #1	@04001182
	str	r0, [sp, #12]	@04001184
	ldr	r0, [sp, #16]	@04001186
	add	r1, sp, #12	@04001188
	add	r3, sp, #8	@0400118a
	str	r2, [sp, #0]	@0400118c
	bl	L_040000b2	@0400118e
	ldrb	r0, [r6, #0]	@04001192
	movs	r6, #1	@04001194
	movs	r5, #188	@04001196
	cmp	r0, #255	@04001198
	beq.n	L_040011f0	@0400119a
	movs	r0, #21	@0400119c
	movs	r2, #1	@0400119e
	str	r0, [sp, #12]	@040011a0
	ldr	r0, [sp, #16]	@040011a2
	add	r1, sp, #12	@040011a4
	add	r3, sp, #4	@040011a6
	str	r7, [sp, #4]	@040011a8
	str	r2, [sp, #0]	@040011aa
	bl	L_040000b2	@040011ac
	ldr	r0, [sp, #4]	@040011b0
	ldrb	r2, [r4, #0]	@040011b2
	movs	r1, #8	@040011b4
	ands	r0, r1	@040011b6
	cmp	r0, r2	@040011b8
	bne.n	L_040011c6	@040011ba
	ldr	r0, [sp, #8]	@040011bc
	ldrb	r2, [r4, #1]	@040011be
	ands	r0, r5	@040011c0
	cmp	r0, r2	@040011c2
	beq.n	L_04001228	@040011c4
	.thumb_func
L_040011c6:
	ldr	r0, [sp, #8]	@040011c6
	bics	r0, r5	@040011c8
	str	r0, [sp, #8]	@040011ca
	ldrb	r2, [r4, #1]	@040011cc
	orrs	r2, r0	@040011ce
	ldr	r0, [sp, #4]	@040011d0
	str	r2, [sp, #8]	@040011d2
	bics	r0, r1	@040011d4
	str	r0, [sp, #4]	@040011d6
	ldrb	r1, [r4, #0]	@040011d8
	orrs	r1, r0	@040011da
	lsls	r0, r1, #8	@040011dc
	orrs	r0, r2	@040011de
	str	r0, [sp, #8]	@040011e0
	ldr	r0, [sp, #16]	@040011e2
	str	r1, [sp, #4]	@040011e4
	bl	L_040002d4	@040011e6
	movs	r2, #2	@040011ea
	str	r6, [sp, #12]	@040011ec
	b.n	L_04001210	@040011ee
	.thumb_func
L_040011f0:
	ldr	r0, [sp, #8]	@040011f0
	ldrb	r2, [r4, #1]	@040011f2
	movs	r1, r0	@040011f4
	ands	r1, r5	@040011f6
	cmp	r1, r2	@040011f8
	beq.n	L_04001228	@040011fa
	bics	r0, r5	@040011fc
	str	r0, [sp, #8]	@040011fe
	ldrb	r1, [r4, #1]	@04001200
	orrs	r1, r0	@04001202
	ldr	r0, [sp, #16]	@04001204
	str	r1, [sp, #8]	@04001206
	bl	L_040002d4	@04001208
	movs	r2, #1	@0400120c
	str	r6, [sp, #12]	@0400120e
	.thumb_func
L_04001210:
	str	r2, [sp, #0]	@04001210
	ldr	r0, [sp, #16]	@04001212
	movs	r2, #1	@04001214
	add	r1, sp, #12	@04001216
	add	r3, sp, #8	@04001218
	bl	L_04000180	@0400121a
	movs	r1, #125	@0400121e
	ldr	r0, [sp, #16]	@04001220
	lsls	r1, r1, #4	@04001222
	bl	L_04000296	@04001224
	.thumb_func
L_04001228:
	movs	r0, #0	@04001228
	b.n	L_04001172	@0400122a
	push	{r4, r5, lr}	@0400122c
	sub	sp, #20	@0400122e
	movs	r4, r0	@04001230
	movs	r0, #0	@04001232
	str	r0, [sp, #12]	@04001234
	str	r0, [sp, #8]	@04001236
	str	r0, [sp, #4]	@04001238
	movs	r0, #5	@0400123a
	movs	r2, #1	@0400123c
	str	r0, [sp, #16]	@0400123e
	movs	r0, r4	@04001240
	add	r1, sp, #16	@04001242
	add	r3, sp, #12	@04001244
	str	r2, [sp, #0]	@04001246
	bl	L_040000b2	@04001248
	movs	r0, #21	@0400124c
	movs	r2, #1	@0400124e
	str	r0, [sp, #16]	@04001250
	movs	r0, r4	@04001252
	add	r1, sp, #16	@04001254
	add	r3, sp, #8	@04001256
	str	r2, [sp, #0]	@04001258
	bl	L_040000b2	@0400125a
	mov	r3, sp	@0400125e
	ldrb	r0, [r3, #8]	@04001260
	movs	r1, #8	@04001262
	movs	r2, #188	@04001264
	ands	r0, r1	@04001266
	lsls	r1, r0, #8	@04001268
	ldrb	r0, [r3, #12]	@0400126a
	ands	r0, r2	@0400126c
	orrs	r1, r0	@0400126e
	movs	r0, r4	@04001270
	str	r1, [sp, #4]	@04001272
	bl	L_040002d4	@04001274
	movs	r5, r0	@04001278
	movs	r0, #1	@0400127a
	movs	r2, #2	@0400127c
	str	r2, [sp, #0]	@0400127e
	movs	r2, r0	@04001280
	str	r0, [sp, #16]	@04001282
	movs	r0, r4	@04001284
	add	r1, sp, #16	@04001286
	add	r3, sp, #4	@04001288
	bl	L_04000180	@0400128a
	movs	r1, #125	@0400128e
	lsls	r1, r1, #4	@04001290
	movs	r0, r4	@04001292
	bl	L_04000296	@04001294
	movs	r0, r5	@04001298
	add	sp, #20	@0400129a
	pop	{r4, r5, pc}	@0400129c
	.thumb_func
L_0400129e:
	push	{r3, r4, r5, r6, r7, lr}	@0400129e
	ldrb	r2, [r1, #1]	@040012a0
	ldrb	r6, [r1, #2]	@040012a2
	ldr	r7, [pc, #276]	@040012a4
	movs	r4, #0	@040012a6
	lsls	r2, r2, #8	@040012a8
	movs	r5, r4	@040012aa
	orrs	r6, r2	@040012ac
	adds	r7, #100	@040012ae
	.thumb_func
L_040012b0:
	movs	r2, #20	@040012b0
	muls	r2, r5	@040012b2
	adds	r2, r2, r7	@040012b4
	ldrh	r3, [r2, #0]	@040012b6
	cmp	r3, r6	@040012b8
	beq.n	L_040012c2	@040012ba
	.inst.n 0x1c6d	@ adds	r5, r5, #1	@040012bc
	cmp	r5, #8	@040012be
	bcc.n	L_040012b0	@040012c0
	.thumb_func
L_040012c2:
	cmp	r5, #8	@040012c2
	beq.n	L_040012dc	@040012c4
	ldr	r3, [r0, #4]	@040012c6
	cmp	r3, #0	@040012c8
	bne.n	L_040012d0	@040012ca
	ldr	r4, [pc, #240]	@040012cc
	b.n	L_040012d8	@040012ce
	.thumb_func
L_040012d0:
	cmp	r3, #1	@040012d0
	bne.n	L_040012d8	@040012d2
	ldr	r4, [pc, #232]	@040012d4
	adds	r4, #84	@040012d6
	.thumb_func
L_040012d8:
	cmp	r4, #0	@040012d8
	bne.n	L_040012e0	@040012da
	.thumb_func
L_040012dc:
	movs	r0, #0	@040012dc
	pop	{r3, r4, r5, r6, r7, pc}	@040012de
	.thumb_func
L_040012e0:
	str	r2, [r4, #80]	@040012e0
	str	r0, [r4, #0]	@040012e2
	ldr	r0, [r2, #12]	@040012e4
	str	r0, [r4, #4]	@040012e6
	ldrb	r0, [r1, #1]	@040012e8
	ldrb	r5, [r1, #0]	@040012ea
	ldrb	r3, [r1, #2]	@040012ec
	lsls	r0, r0, #8	@040012ee
	lsls	r1, r5, #16	@040012f0
	orrs	r0, r1	@040012f2
	ldr	r1, [pc, #204]	@040012f4
	orrs	r0, r3	@040012f6
	str	r1, [r4, #36]	@040012f8
	str	r0, [r4, #8]	@040012fa
	ldr	r0, [pc, #200]	@040012fc
	str	r0, [r4, #40]	@040012fe
	ldr	r0, [pc, #200]	@04001300
	str	r0, [r4, #32]	@04001302
	ldr	r0, [pc, #200]	@04001304
	str	r0, [r4, #68]	@04001306
	ldr	r0, [pc, #200]	@04001308
	str	r0, [r4, #52]	@0400130a
	ldr	r0, [pc, #200]	@0400130c
	str	r0, [r4, #56]	@0400130e
	ldr	r0, [pc, #200]	@04001310
	str	r0, [r4, #60]	@04001312
	ldr	r0, [pc, #200]	@04001314
	str	r0, [r4, #64]	@04001316
	ldrh	r0, [r2, #2]	@04001318
	str	r0, [r4, #16]	@0400131a
	ldrh	r0, [r2, #2]	@0400131c
	ldrh	r1, [r2, #4]	@0400131e
	muls	r0, r1	@04001320
	str	r0, [r4, #20]	@04001322
	ldrh	r0, [r2, #2]	@04001324
	ldrh	r1, [r2, #4]	@04001326
	ldrh	r3, [r2, #6]	@04001328
	ldrh	r5, [r2, #8]	@0400132a
	muls	r0, r1	@0400132c
	muls	r3, r5	@0400132e
	muls	r0, r3	@04001330
	str	r0, [r4, #12]	@04001332
	ldrb	r0, [r2, #16]	@04001334
	cmp	r0, #1	@04001336
	bne.n	L_04001340	@04001338
	movs	r0, r4	@0400133a
	bl	L_0400134e	@0400133c
	.thumb_func
L_04001340:
	ldr	r0, [r4, #80]	@04001340
	ldrb	r1, [r0, #17]	@04001342
	movs	r0, r4	@04001344
	bl	L_040000ae	@04001346
	movs	r0, r4	@0400134a
	pop	{r3, r4, r5, r6, r7, pc}	@0400134c
	.thumb_func
L_0400134e:
	push	{r4, r5, r6, r7, lr}	@0400134e
	ldr	r1, [r0, #80]	@04001350
	movs	r4, r0	@04001352
	ldr	r0, [r0, #0]	@04001354
	ldr	r2, [pc, #96]	@04001356
	ldr	r0, [r0, #4]	@04001358
	ldrb	r1, [r1, #18]	@0400135a
	.inst.n 0x1c92	@ adds	r2, r2, #2	@0400135c
	lsls	r0, r0, #24	@0400135e
	lsrs	r0, r0, #24	@04001360
	subs	r3, r2, #2	@04001362
	movs	r5, #0	@04001364
	movs	r6, #5	@04001366
	cmp	r1, #2	@04001368
	sub	sp, #20	@0400136a
	beq.n	L_040013fa	@0400136c
	movs	r7, #160	@0400136e
	cmp	r1, #6	@04001370
	beq.n	L_04001400	@04001372
	cmp	r1, #10	@04001374
	bne.n	L_0400137c	@04001376
	strb	r7, [r2, r0]	@04001378
	strb	r6, [r3, r0]	@0400137a
	.thumb_func
L_0400137c:
	movs	r2, #1	@0400137c
	movs	r0, r4	@0400137e
	add	r1, sp, #8	@04001380
	add	r3, sp, #12	@04001382
	str	r6, [sp, #8]	@04001384
	str	r5, [sp, #12]	@04001386
	str	r2, [sp, #0]	@04001388
	bl	L_040000b2	@0400138a
	movs	r0, r4	@0400138e
	bl	L_040002d4	@04001390
	movs	r5, r0	@04001394
	movs	r0, #1	@04001396
	mov	r3, sp	@04001398
	str	r0, [sp, #8]	@0400139a
	ldrb	r0, [r3, #12]	@0400139c
	movs	r1, #64	@0400139e
	movs	r2, #1	@040013a0
	orrs	r0, r1	@040013a2
	str	r0, [sp, #4]	@040013a4
	movs	r0, r4	@040013a6
	add	r1, sp, #8	@040013a8
	add	r3, sp, #4	@040013aa
	str	r2, [sp, #0]	@040013ac
	bl	L_04000180	@040013ae
	b.n	L_040013e4	@040013b2
	.word 0xffffffff	@040013b4
	.word 0x042cc060	@040013b8
	.word 0x04005270	@040013bc
	.word 0x042f4b48	@040013c0
	.word 0x04000897	@040013c4
	.word 0x04000fad	@040013c8
	.word 0x04000901	@040013cc
	.word 0x040010f9	@040013d0
	.word 0x04000f7d	@040013d4
	.word 0x04000f95	@040013d8
	.word 0x0400111f	@040013dc
	.word 0x0400122d	@040013e0
	.thumb_func
L_040013e4:
	ldr	r1, [pc, #32]	@040013e4
	movs	r0, r4	@040013e6
	bl	L_04000296	@040013e8
	movs	r1, #53	@040013ec
	movs	r0, r4	@040013ee
	bl	L_040002aa	@040013f0
	movs	r0, r5	@040013f4
	add	sp, #20	@040013f6
	pop	{r4, r5, r6, r7, pc}	@040013f8
	.thumb_func
L_040013fa:
	movs	r1, #2	@040013fa
	strb	r5, [r2, r0]	@040013fc
	b.n	L_04001404	@040013fe
	.thumb_func
L_04001400:
	movs	r1, #3	@04001400
	strb	r7, [r2, r0]	@04001402
	.thumb_func
L_04001404:
	strb	r1, [r3, r0]	@04001404
	b.n	L_0400137c	@04001406
	.word 0x00030d40	@04001408
	push	{r4, r5, r6, lr}	@0400140c
	ldr	r1, [r0, #0]	@0400140e
	movs	r5, r0	@04001410
	ldr	r1, [r1, #4]	@04001412
	ldrb	r0, [r0, #24]	@04001414
	lsls	r4, r1, #24	@04001416
	lsrs	r4, r4, #24	@04001418
	cmp	r0, #1	@0400141a
	beq.n	L_04001422	@0400141c
	blx	L_04004b7c	@0400141e
	.thumb_func
L_04001422:
	lsls	r0, r4, #2	@04001422
	ldr	r1, [pc, #1020]	@04001424
	ldr	r0, [r1, r0]	@04001426
	movs	r1, #235	@04001428
	lsls	r2, r0, #24	@0400142a
	lsrs	r2, r2, #24	@0400142c
	movs	r0, r5	@0400142e
	bl	L_040004a0	@04001430
	pop	{r4, r5, r6, pc}	@04001434
	push	{r3, r4, r5, lr}	@04001436
	movs	r5, #1	@04001438
	movs	r4, r2	@0400143a
	lsls	r5, r5, #15	@0400143c
	movs	r2, #50	@0400143e
	str	r5, [r0, #28]	@04001440
	str	r2, [sp, #0]	@04001442
	movs	r2, r4	@04001444
	bl	L_040006b0	@04001446
	movs	r0, #0	@0400144a
	pop	{r3, r4, r5, pc}	@0400144c
	push	{r4, lr}	@0400144e
	ldr	r1, [r0, #0]	@04001450
	movs	r3, #168	@04001452
	ldr	r1, [r1, #4]	@04001454
	str	r3, [r0, #28]	@04001456
	ldr	r3, [pc, #968]	@04001458
	lsls	r2, r1, #24	@0400145a
	lsrs	r2, r2, #22	@0400145c
	ldr	r2, [r3, r2]	@0400145e
	movs	r1, #235	@04001460
	lsls	r2, r2, #24	@04001462
	lsrs	r2, r2, #24	@04001464
	bl	L_04000374	@04001466
	pop	{r4, pc}	@0400146a
	.thumb_func
L_0400146c:
	push	{r4, r5, r6, lr}	@0400146c
	movs	r5, #0	@0400146e
	sub	sp, #24	@04001470
	str	r5, [sp, #20]	@04001472
	str	r5, [sp, #16]	@04001474
	str	r5, [sp, #12]	@04001476
	ldr	r1, [r0, #80]	@04001478
	movs	r4, r0	@0400147a
	ldr	r0, [r0, #0]	@0400147c
	ldrb	r1, [r1, #18]	@0400147e
	ldr	r0, [r0, #4]	@04001480
	ldr	r2, [pc, #928]	@04001482
	lsls	r0, r0, #24	@04001484
	lsrs	r0, r0, #24	@04001486
	movs	r6, #1	@04001488
	cmp	r1, #2	@0400148a
	beq.n	L_0400149e	@0400148c
	cmp	r1, #4	@0400148e
	beq.n	L_040014a4	@04001490
	cmp	r1, #6	@04001492
	beq.n	L_040014a8	@04001494
	cmp	r1, #8	@04001496
	bne.n	L_040014ae	@04001498
	movs	r1, #4	@0400149a
	b.n	L_040014aa	@0400149c
	.thumb_func
L_0400149e:
	lsls	r0, r0, #2	@0400149e
	str	r6, [r2, r0]	@040014a0
	b.n	L_040014ae	@040014a2
	.thumb_func
L_040014a4:
	movs	r1, #2	@040014a4
	b.n	L_040014aa	@040014a6
	.thumb_func
L_040014a8:
	movs	r1, #3	@040014a8
	.thumb_func
L_040014aa:
	lsls	r0, r0, #2	@040014aa
	str	r1, [r2, r0]	@040014ac
	.thumb_func
L_040014ae:
	movs	r0, #5	@040014ae
	movs	r2, #1	@040014b0
	str	r0, [sp, #12]	@040014b2
	movs	r0, r4	@040014b4
	add	r1, sp, #12	@040014b6
	add	r3, sp, #20	@040014b8
	str	r2, [sp, #0]	@040014ba
	bl	L_040000b2	@040014bc
	movs	r0, #53	@040014c0
	movs	r2, #1	@040014c2
	str	r0, [sp, #12]	@040014c4
	movs	r0, r4	@040014c6
	add	r1, sp, #12	@040014c8
	add	r3, sp, #16	@040014ca
	str	r2, [sp, #0]	@040014cc
	bl	L_040000b2	@040014ce
	movs	r0, r4	@040014d2
	bl	L_040002d4	@040014d4
	mov	r3, sp	@040014d8
	str	r6, [sp, #12]	@040014da
	ldrb	r0, [r3, #16]	@040014dc
	ldrb	r1, [r3, #20]	@040014de
	movs	r2, #2	@040014e0
	lsls	r0, r0, #8	@040014e2
	orrs	r0, r1	@040014e4
	movs	r1, #1	@040014e6
	lsls	r1, r1, #9	@040014e8
	orrs	r0, r1	@040014ea
	str	r2, [sp, #0]	@040014ec
	str	r0, [sp, #8]	@040014ee
	movs	r2, #1	@040014f0
	movs	r0, r4	@040014f2
	add	r1, sp, #12	@040014f4
	add	r3, sp, #8	@040014f6
	bl	L_04000180	@040014f8
	movs	r1, #100	@040014fc
	movs	r0, r4	@040014fe
	bl	L_04000296	@04001500
	movs	r0, r5	@04001504
	add	sp, #24	@04001506
	pop	{r4, r5, r6, pc}	@04001508
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@0400150a
	ldr	r0, [pc, #792]	@0400150c
	movs	r5, r1	@0400150e
	movs	r4, r2	@04001510
	movs	r6, #0	@04001512
	lsls	r1, r1, #20	@04001514
	bne.n	L_040015fa	@04001516
	movs	r1, #1	@04001518
	lsls	r1, r1, #12	@0400151a
	cmp	r4, r1	@0400151c
	bcc.n	L_040015fa	@0400151e
	lsls	r1, r4, #20	@04001520
	bne.n	L_040015fa	@04001522
	lsrs	r0, r5, #16	@04001524
	lsls	r0, r0, #16	@04001526
	cmp	r0, r5	@04001528
	beq.n	L_040015f4	@0400152a
	subs	r1, r0, r5	@0400152c
	movs	r0, #1	@0400152e
	lsls	r0, r0, #16	@04001530
	adds	r0, r1, r0	@04001532
	cmp	r0, r4	@04001534
	bls.n	L_0400153a	@04001536
	movs	r0, r4	@04001538
	.thumb_func
L_0400153a:
	lsrs	r1, r5, #15	@0400153a
	lsls	r1, r1, #15	@0400153c
	cmp	r1, r5	@0400153e
	beq.n	L_040015c0	@04001540
	subs	r2, r1, r5	@04001542
	movs	r1, #1	@04001544
	lsls	r1, r1, #15	@04001546
	adds	r7, r2, r1	@04001548
	cmp	r7, r4	@0400154a
	bls.n	L_04001550	@0400154c
	movs	r7, r4	@0400154e
	.thumb_func
L_04001550:
	cmp	r0, r7	@04001550
	bne.n	L_04001590	@04001552
	b.n	L_0400156e	@04001554
	.thumb_func
L_04001556:
	ldr	r0, [sp, #0]	@04001556
	movs	r2, r5	@04001558
	movs	r1, #32	@0400155a
	bl	L_04000302	@0400155c
	movs	r6, r0	@04001560
	bne.n	L_0400164a	@04001562
	movs	r0, #1	@04001564
	lsls	r0, r0, #12	@04001566
	adds	r5, r5, r0	@04001568
	subs	r7, r7, r0	@0400156a
	subs	r4, r4, r0	@0400156c
	.thumb_func
L_0400156e:
	movs	r0, #1	@0400156e
	lsls	r0, r0, #12	@04001570
	cmp	r7, r0	@04001572
	bcs.n	L_04001556	@04001574
	b.n	L_040015f4	@04001576
	.thumb_func
L_04001578:
	ldr	r0, [sp, #0]	@04001578
	movs	r2, r5	@0400157a
	movs	r1, #32	@0400157c
	bl	L_04000302	@0400157e
	movs	r6, r0	@04001582
	bne.n	L_0400164a	@04001584
	movs	r0, #1	@04001586
	lsls	r0, r0, #12	@04001588
	adds	r5, r5, r0	@0400158a
	subs	r7, r7, r0	@0400158c
	subs	r4, r4, r0	@0400158e
	.thumb_func
L_04001590:
	movs	r0, #1	@04001590
	lsls	r0, r0, #12	@04001592
	cmp	r7, r0	@04001594
	bcs.n	L_04001578	@04001596
	lsls	r7, r0, #3	@04001598
	cmp	r4, r7	@0400159a
	bcs.n	L_040015c8	@0400159c
	movs	r7, r0	@0400159e
	b.n	L_040015ba	@040015a0
	.thumb_func
L_040015a2:
	adds	r5, r5, r7	@040015a2
	subs	r4, r4, r7	@040015a4
	b.n	L_040015f4	@040015a6
	.thumb_func
L_040015a8:
	ldr	r0, [sp, #0]	@040015a8
	movs	r2, r5	@040015aa
	movs	r1, #32	@040015ac
	bl	L_04000302	@040015ae
	movs	r6, r0	@040015b2
	bne.n	L_0400164a	@040015b4
	adds	r5, r5, r7	@040015b6
	subs	r4, r4, r7	@040015b8
	.thumb_func
L_040015ba:
	cmp	r4, r7	@040015ba
	bcs.n	L_040015a8	@040015bc
	b.n	L_040015f4	@040015be
	.thumb_func
L_040015c0:
	movs	r7, #1	@040015c0
	lsls	r7, r7, #15	@040015c2
	cmp	r4, r7	@040015c4
	bcc.n	L_040015ec	@040015c6
	.thumb_func
L_040015c8:
	ldr	r0, [sp, #0]	@040015c8
	movs	r2, r5	@040015ca
	movs	r1, #82	@040015cc
	bl	L_04000302	@040015ce
	movs	r6, r0	@040015d2
	beq.n	L_040015a2	@040015d4
	b.n	L_0400164a	@040015d6
	.thumb_func
L_040015d8:
	ldr	r0, [sp, #0]	@040015d8
	movs	r2, r5	@040015da
	movs	r1, #32	@040015dc
	bl	L_04000302	@040015de
	movs	r6, r0	@040015e2
	bne.n	L_0400164a	@040015e4
	adds	r5, r5, r7	@040015e6
	subs	r4, r4, r7	@040015e8
	b.n	L_040015f0	@040015ea
	.thumb_func
L_040015ec:
	movs	r7, #1	@040015ec
	lsls	r7, r7, #12	@040015ee
	.thumb_func
L_040015f0:
	cmp	r4, r7	@040015f0
	bcs.n	L_040015d8	@040015f2
	.thumb_func
L_040015f4:
	movs	r7, #1	@040015f4
	lsls	r7, r7, #16	@040015f6
	b.n	L_0400160e	@040015f8
	.thumb_func
L_040015fa:
	b.n	L_04001654	@040015fa
	.thumb_func
L_040015fc:
	ldr	r0, [sp, #0]	@040015fc
	movs	r2, r5	@040015fe
	movs	r1, #216	@04001600
	bl	L_04000302	@04001602
	movs	r6, r0	@04001606
	bne.n	L_0400164a	@04001608
	adds	r5, r5, r7	@0400160a
	subs	r4, r4, r7	@0400160c
	.thumb_func
L_0400160e:
	cmp	r4, r7	@0400160e
	bcs.n	L_040015fc	@04001610
	movs	r7, #1	@04001612
	lsls	r7, r7, #15	@04001614
	b.n	L_0400162a	@04001616
	.thumb_func
L_04001618:
	ldr	r0, [sp, #0]	@04001618
	movs	r2, r5	@0400161a
	movs	r1, #82	@0400161c
	bl	L_04000302	@0400161e
	movs	r6, r0	@04001622
	bne.n	L_0400164a	@04001624
	adds	r5, r5, r7	@04001626
	subs	r4, r4, r7	@04001628
	.thumb_func
L_0400162a:
	cmp	r4, r7	@0400162a
	bcs.n	L_04001618	@0400162c
	movs	r7, #1	@0400162e
	lsls	r7, r7, #12	@04001630
	b.n	L_04001646	@04001632
	.thumb_func
L_04001634:
	ldr	r0, [sp, #0]	@04001634
	movs	r2, r5	@04001636
	movs	r1, #32	@04001638
	bl	L_04000302	@0400163a
	movs	r6, r0	@0400163e
	bne.n	L_0400164a	@04001640
	adds	r5, r5, r7	@04001642
	subs	r4, r4, r7	@04001644
	.thumb_func
L_04001646:
	cmp	r4, r7	@04001646
	bcs.n	L_04001634	@04001648
	.thumb_func
L_0400164a:
	ldr	r0, [sp, #0]	@0400164a
	ldr	r0, [r0, #0]	@0400164c
	bl	L_0400275e	@0400164e
	movs	r0, r6	@04001652
	.thumb_func
L_04001654:
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@04001654
	push	{r4, r5, r6, r7, lr}	@04001656
	movs	r7, r0	@04001658
	movs	r0, r1	@0400165a
	movs	r1, r2	@0400165c
	movs	r2, #0	@0400165e
	sub	sp, #20	@04001660
	movs	r4, r2	@04001662
	str	r2, [sp, #16]	@04001664
	str	r2, [sp, #12]	@04001666
	str	r2, [sp, #8]	@04001668
	str	r2, [sp, #4]	@0400166a
	ldr	r2, [r7, #12]	@0400166c
	movs	r3, #1	@0400166e
	lsls	r3, r3, #22	@04001670
	cmp	r2, r3	@04001672
	bne.n	L_0400167a	@04001674
	ldr	r6, [pc, #436]	@04001676
	b.n	L_04001694	@04001678
	.thumb_func
L_0400167a:
	movs	r3, #1	@0400167a
	lsls	r3, r3, #23	@0400167c
	cmp	r2, r3	@0400167e
	bne.n	L_04001688	@04001680
	ldr	r6, [pc, #424]	@04001682
	adds	r6, #63	@04001684
	b.n	L_04001694	@04001686
	.thumb_func
L_04001688:
	movs	r3, #1	@04001688
	lsls	r3, r3, #24	@0400168a
	cmp	r2, r3	@0400168c
	bne.n	L_04001698	@0400168e
	ldr	r6, [pc, #408]	@04001690
	adds	r6, #126	@04001692
	.thumb_func
L_04001694:
	movs	r5, #21	@04001694
	b.n	L_040016a6	@04001696
	.thumb_func
L_04001698:
	movs	r3, #1	@04001698
	lsls	r3, r3, #25	@0400169a
	cmp	r2, r3	@0400169c
	bne.n	L_040016d2	@0400169e
	ldr	r6, [pc, #392]	@040016a0
	adds	r6, #189	@040016a2
	movs	r5, #38	@040016a4
	.thumb_func
L_040016a6:
	movs	r3, r5	@040016a6
	movs	r2, r6	@040016a8
	bl	L_0400004a	@040016aa
	movs	r1, #0	@040016ae
	b.n	L_040016c0	@040016b0
	.thumb_func
L_040016b2:
	lsls	r2, r1, #1	@040016b2
	adds	r2, r2, r1	@040016b4
	adds	r4, r2, r6	@040016b6
	ldrb	r2, [r4, #2]	@040016b8
	cmp	r2, r0	@040016ba
	beq.n	L_040016c4	@040016bc
	.inst.n 0x1c49	@ adds	r1, r1, #1	@040016be
	.thumb_func
L_040016c0:
	cmp	r1, r5	@040016c0
	bcc.n	L_040016b2	@040016c2
	.thumb_func
L_040016c4:
	cmp	r4, #0	@040016c4
	bne.n	L_040016ce	@040016c6
	subs	r0, r4, #2	@040016c8
	.thumb_func
L_040016ca:
	add	sp, #20	@040016ca
	pop	{r4, r5, r6, r7, pc}	@040016cc
	.thumb_func
L_040016ce:
	cmp	r1, r5	@040016ce
	bne.n	L_040016d8	@040016d0
	.thumb_func
L_040016d2:
	movs	r0, #0	@040016d2
	mvns	r0, r0	@040016d4
	b.n	L_040016ca	@040016d6
	.thumb_func
L_040016d8:
	ldr	r1, [r7, #12]	@040016d8
	movs	r2, #1	@040016da
	movs	r0, #5	@040016dc
	lsls	r2, r2, #24	@040016de
	movs	r5, #21	@040016e0
	movs	r6, #53	@040016e2
	cmp	r1, r2	@040016e4
	str	r0, [sp, #16]	@040016e6
	bls.n	L_04001794	@040016e8
	movs	r2, #1	@040016ea
	movs	r0, r7	@040016ec
	add	r1, sp, #16	@040016ee
	add	r3, sp, #12	@040016f0
	str	r2, [sp, #0]	@040016f2
	bl	L_040000b2	@040016f4
	movs	r2, #1	@040016f8
	movs	r0, r7	@040016fa
	add	r1, sp, #16	@040016fc
	add	r3, sp, #8	@040016fe
	str	r6, [sp, #16]	@04001700
	str	r2, [sp, #0]	@04001702
	bl	L_040000b2	@04001704
	movs	r2, #1	@04001708
	movs	r0, r7	@0400170a
	add	r1, sp, #16	@0400170c
	add	r3, sp, #4	@0400170e
	str	r5, [sp, #16]	@04001710
	str	r2, [sp, #0]	@04001712
	bl	L_040000b2	@04001714
	mov	r3, sp	@04001718
	ldrb	r1, [r3, #12]	@0400171a
	ldrb	r0, [r4, #1]	@0400171c
	lsrs	r2, r1, #2	@0400171e
	lsls	r2, r2, #2	@04001720
	cmp	r2, r0	@04001722
	beq.n	L_0400174e	@04001724
	lsls	r1, r1, #30	@04001726
	lsrs	r1, r1, #30	@04001728
	orrs	r0, r1	@0400172a
	str	r0, [sp, #12]	@0400172c
	movs	r0, r7	@0400172e
	bl	L_040002d4	@04001730
	movs	r0, #1	@04001734
	movs	r2, r0	@04001736
	str	r0, [sp, #16]	@04001738
	str	r0, [sp, #0]	@0400173a
	movs	r0, r7	@0400173c
	add	r1, sp, #16	@0400173e
	add	r3, sp, #12	@04001740
	bl	L_04000180	@04001742
	movs	r1, #100	@04001746
	movs	r0, r7	@04001748
	bl	L_04000296	@0400174a
	.thumb_func
L_0400174e:
	mov	r3, sp	@0400174e
	ldrb	r0, [r3, #8]	@04001750
	ldrb	r2, [r4, #0]	@04001752
	movs	r1, #65	@04001754
	ands	r1, r0	@04001756
	cmp	r1, r2	@04001758
	beq.n	L_0400178a	@0400175a
	movs	r1, #190	@0400175c
	ands	r0, r1	@0400175e
	str	r0, [sp, #8]	@04001760
	ldrb	r0, [r4, #0]	@04001762
	ldrb	r1, [r3, #8]	@04001764
	orrs	r0, r1	@04001766
	str	r0, [sp, #8]	@04001768
	movs	r0, r7	@0400176a
	bl	L_040002d4	@0400176c
	movs	r0, #49	@04001770
	movs	r2, #1	@04001772
	str	r0, [sp, #16]	@04001774
	movs	r0, r7	@04001776
	add	r1, sp, #16	@04001778
	add	r3, sp, #8	@0400177a
	str	r2, [sp, #0]	@0400177c
	bl	L_04000180	@0400177e
	movs	r1, #100	@04001782
	movs	r0, r7	@04001784
	bl	L_04000296	@04001786
	.thumb_func
L_0400178a:
	mov	r3, sp	@0400178a
	ldrb	r0, [r3, #4]	@0400178c
	lsls	r1, r0, #29	@0400178e
	bpl.n	L_04001878	@04001790
	b.n	L_04001852	@04001792
	.thumb_func
L_04001794:
	movs	r2, #1	@04001794
	movs	r0, r7	@04001796
	add	r1, sp, #16	@04001798
	add	r3, sp, #12	@0400179a
	str	r2, [sp, #0]	@0400179c
	bl	L_040000b2	@0400179e
	movs	r2, #1	@040017a2
	movs	r0, r7	@040017a4
	add	r1, sp, #16	@040017a6
	add	r3, sp, #8	@040017a8
	str	r6, [sp, #16]	@040017aa
	str	r2, [sp, #0]	@040017ac
	bl	L_040000b2	@040017ae
	ldr	r0, [r7, #8]	@040017b2
	lsls	r0, r0, #24	@040017b4
	lsrs	r0, r0, #24	@040017b6
	cmp	r0, #23	@040017b8
	beq.n	L_040017cc	@040017ba
	movs	r2, #1	@040017bc
	movs	r0, r7	@040017be
	add	r1, sp, #16	@040017c0
	add	r3, sp, #4	@040017c2
	str	r5, [sp, #16]	@040017c4
	str	r2, [sp, #0]	@040017c6
	bl	L_040000b2	@040017c8
	.thumb_func
L_040017cc:
	mov	r3, sp	@040017cc
	ldrb	r0, [r3, #12]	@040017ce
	ldrb	r1, [r4, #1]	@040017d0
	lsrs	r2, r0, #2	@040017d2
	lsls	r2, r2, #2	@040017d4
	cmp	r2, r1	@040017d6
	beq.n	L_04001802	@040017d8
	lsls	r0, r0, #30	@040017da
	lsrs	r0, r0, #30	@040017dc
	orrs	r1, r0	@040017de
	movs	r0, r7	@040017e0
	str	r1, [sp, #12]	@040017e2
	bl	L_040002d4	@040017e4
	movs	r0, #1	@040017e8
	movs	r2, r0	@040017ea
	str	r0, [sp, #16]	@040017ec
	str	r0, [sp, #0]	@040017ee
	movs	r0, r7	@040017f0
	add	r1, sp, #16	@040017f2
	add	r3, sp, #12	@040017f4
	bl	L_04000180	@040017f6
	movs	r1, #100	@040017fa
	movs	r0, r7	@040017fc
	bl	L_04000296	@040017fe
	.thumb_func
L_04001802:
	mov	r3, sp	@04001802
	ldrb	r0, [r3, #8]	@04001804
	movs	r1, #65	@04001806
	tst	r0, r1	@04001808
	beq.n	L_04001840	@0400180a
	movs	r1, #190	@0400180c
	ands	r0, r1	@0400180e
	str	r0, [sp, #8]	@04001810
	movs	r0, r7	@04001812
	bl	L_040002d4	@04001814
	movs	r0, #49	@04001818
	movs	r2, #1	@0400181a
	add	r1, sp, #16	@0400181c
	str	r2, [sp, #0]	@0400181e
	str	r0, [sp, #16]	@04001820
	b.n	L_04001830	@04001822
	.word 0x042cc064	@04001824
	.word 0xffffffff	@04001828
	.word 0x04005374	@0400182c
	.thumb_func
L_04001830:
	movs	r0, r7	@04001830
	add	r3, sp, #8	@04001832
	bl	L_04000180	@04001834
	movs	r1, #100	@04001838
	movs	r0, r7	@0400183a
	bl	L_04000296	@0400183c
L_04001840:
	.arm
	ldmdbvc	r8, {r0, r1, r3, r5, r6, r9, sl, lr}	@04001840
	ldrle	r0, [r7, #-1857]	@04001844
	.word 0x060968b9	@04001848
	.word 0x29170e09	@0400184c
	.byte 0x12	@04001850
	.byte 0xd0	@04001851
	.thumb_func
L_04001852:
	.thumb
	movs	r1, #251	@04001852
	ands	r0, r1	@04001854
	str	r0, [sp, #4]	@04001856
	movs	r0, r7	@04001858
	bl	L_040002d4	@0400185a
	movs	r0, #17	@0400185e
	movs	r2, #1	@04001860
	str	r0, [sp, #16]	@04001862
	movs	r0, r7	@04001864
	add	r1, sp, #16	@04001866
	add	r3, sp, #4	@04001868
	str	r2, [sp, #0]	@0400186a
	bl	L_04000180	@0400186c
	movs	r1, #100	@04001870
	movs	r0, r7	@04001872
	bl	L_04000296	@04001874
	.thumb_func
L_04001878:
	movs	r0, #0	@04001878
	b.n	L_040016ca	@0400187a
	push	{r0, r1, r2, r3, r4, r5, r6, lr}	@0400187c
	movs	r4, r0	@0400187e
	movs	r0, #0	@04001880
	str	r0, [sp, #12]	@04001882
	str	r0, [sp, #8]	@04001884
	ldr	r2, [r4, #12]	@04001886
	movs	r3, #1	@04001888
	lsls	r3, r3, #24	@0400188a
	movs	r1, #5	@0400188c
	movs	r5, #1	@0400188e
	cmp	r2, r3	@04001890
	bls.n	L_040018f8	@04001892
	movs	r2, #1	@04001894
	str	r1, [sp, #12]	@04001896
	str	r0, [sp, #4]	@04001898
	movs	r0, r4	@0400189a
	add	r1, sp, #12	@0400189c
	add	r3, sp, #8	@0400189e
	str	r2, [sp, #0]	@040018a0
	bl	L_040000b2	@040018a2
	movs	r0, #53	@040018a6
	movs	r2, #1	@040018a8
	str	r0, [sp, #12]	@040018aa
	movs	r0, r4	@040018ac
	add	r1, sp, #12	@040018ae
	add	r3, sp, #4	@040018b0
	str	r2, [sp, #0]	@040018b2
	bl	L_040000b2	@040018b4
	movs	r0, r4	@040018b8
	bl	L_040002d4	@040018ba
	mov	r3, sp	@040018be
	ldrb	r0, [r3, #8]	@040018c0
	movs	r1, #190	@040018c2
	movs	r2, #1	@040018c4
	lsls	r0, r0, #30	@040018c6
	lsrs	r0, r0, #30	@040018c8
	str	r0, [sp, #8]	@040018ca
	ldrb	r0, [r3, #4]	@040018cc
	add	r3, sp, #8	@040018ce
	str	r5, [sp, #12]	@040018d0
	ands	r0, r1	@040018d2
	str	r0, [sp, #4]	@040018d4
	movs	r0, r4	@040018d6
	add	r1, sp, #12	@040018d8
	str	r2, [sp, #0]	@040018da
	bl	L_04000180	@040018dc
	movs	r1, #100	@040018e0
	movs	r0, r4	@040018e2
	bl	L_04000296	@040018e4
	movs	r0, #49	@040018e8
	movs	r2, #1	@040018ea
	str	r0, [sp, #12]	@040018ec
	movs	r0, r4	@040018ee
	add	r1, sp, #12	@040018f0
	add	r3, sp, #4	@040018f2
	str	r2, [sp, #0]	@040018f4
	b.n	L_04001924	@040018f6
	.thumb_func
L_040018f8:
	movs	r2, #1	@040018f8
	str	r1, [sp, #12]	@040018fa
	movs	r0, r4	@040018fc
	add	r1, sp, #12	@040018fe
	add	r3, sp, #8	@04001900
	str	r2, [sp, #0]	@04001902
	bl	L_040000b2	@04001904
	mov	r3, sp	@04001908
	ldrb	r0, [r3, #8]	@0400190a
	lsls	r0, r0, #30	@0400190c
	lsrs	r0, r0, #30	@0400190e
	str	r0, [sp, #8]	@04001910
	movs	r0, r4	@04001912
	bl	L_040002d4	@04001914
	movs	r2, #1	@04001918
	movs	r0, r4	@0400191a
	add	r1, sp, #12	@0400191c
	add	r3, sp, #8	@0400191e
	str	r5, [sp, #12]	@04001920
	str	r2, [sp, #0]	@04001922
	.thumb_func
L_04001924:
	bl	L_04000180	@04001924
	movs	r1, #100	@04001928
	movs	r0, r4	@0400192a
	bl	L_04000296	@0400192c
	movs	r0, #0	@04001930
	add	sp, #16	@04001932
	pop	{r4, r5, r6, pc}	@04001934
	.thumb_func
L_04001936:
	push	{r1, r2, r3, r4, r5, r6, r7, lr}	@04001936
	ldrb	r2, [r1, #1]	@04001938
	movs	r4, #0	@0400193a
	ldr	r7, [pc, #348]	@0400193c
	lsls	r6, r2, #8	@0400193e
	ldrb	r2, [r1, #2]	@04001940
	movs	r5, r4	@04001942
	orrs	r6, r2	@04001944
	.thumb_func
L_04001946:
	movs	r2, #20	@04001946
	muls	r2, r5	@04001948
	adds	r2, r2, r7	@0400194a
	ldrh	r3, [r2, #0]	@0400194c
	cmp	r6, r3	@0400194e
	beq.n	L_04001958	@04001950
	.inst.n 0x1c6d	@ adds	r5, r5, #1	@04001952
	cmp	r5, #11	@04001954
	bcc.n	L_04001946	@04001956
	.thumb_func
L_04001958:
	cmp	r5, #11	@04001958
	beq.n	L_04001972	@0400195a
	ldr	r3, [r0, #4]	@0400195c
	cmp	r3, #0	@0400195e
	bne.n	L_04001966	@04001960
	ldr	r4, [pc, #316]	@04001962
	b.n	L_0400196e	@04001964
	.thumb_func
L_04001966:
	cmp	r3, #1	@04001966
	bne.n	L_0400196e	@04001968
	ldr	r4, [pc, #308]	@0400196a
	adds	r4, #84	@0400196c
	.thumb_func
L_0400196e:
	cmp	r4, #0	@0400196e
	bne.n	L_04001976	@04001970
	.thumb_func
L_04001972:
	movs	r0, #0	@04001972
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@04001974
	.thumb_func
L_04001976:
	str	r2, [r4, #80]	@04001976
	str	r0, [r4, #0]	@04001978
	ldr	r0, [r2, #12]	@0400197a
	movs	r6, #1	@0400197c
	str	r0, [r4, #4]	@0400197e
	ldrb	r0, [r1, #1]	@04001980
	ldrb	r5, [r1, #0]	@04001982
	ldrb	r3, [r1, #2]	@04001984
	lsls	r0, r0, #8	@04001986
	lsls	r1, r5, #16	@04001988
	orrs	r0, r1	@0400198a
	orrs	r0, r3	@0400198c
	movs	r1, #0	@0400198e
	str	r0, [r4, #8]	@04001990
	strb	r1, [r4, #24]	@04001992
	strb	r1, [r4, #25]	@04001994
	ldrb	r0, [r2, #2]	@04001996
	movs	r5, r6	@04001998
	lsls	r5, r0	@0400199a
	ldrb	r0, [r2, #16]	@0400199c
	cmp	r0, #1	@0400199e
	bne.n	L_040019a6	@040019a0
	ldr	r0, [pc, #256]	@040019a2
	b.n	L_040019a8	@040019a4
	.thumb_func
L_040019a6:
	ldr	r0, [pc, #256]	@040019a6
	.thumb_func
L_040019a8:
	str	r0, [r4, #36]	@040019a8
	ldr	r0, [pc, #256]	@040019aa
	str	r0, [r4, #40]	@040019ac
	ldr	r0, [pc, #256]	@040019ae
	str	r0, [r4, #32]	@040019b0
	ldr	r0, [pc, #256]	@040019b2
	str	r0, [r4, #48]	@040019b4
	ldr	r0, [pc, #256]	@040019b6
	str	r0, [r4, #44]	@040019b8
	ldr	r0, [pc, #256]	@040019ba
	str	r0, [r4, #68]	@040019bc
	ldr	r0, [pc, #256]	@040019be
	str	r0, [r4, #72]	@040019c0
	ldr	r0, [pc, #256]	@040019c2
	str	r0, [r4, #60]	@040019c4
	ldr	r0, [pc, #256]	@040019c6
	str	r5, [r4, #16]	@040019c8
	str	r0, [r4, #64]	@040019ca
	ldrh	r0, [r2, #4]	@040019cc
	muls	r0, r5	@040019ce
	str	r0, [r4, #20]	@040019d0
	ldrh	r0, [r2, #4]	@040019d2
	ldrh	r1, [r2, #6]	@040019d4
	muls	r0, r1	@040019d6
	ldrh	r1, [r2, #8]	@040019d8
	muls	r1, r5	@040019da
	muls	r0, r1	@040019dc
	str	r0, [r4, #12]	@040019de
	movs	r0, r4	@040019e0
	bl	L_04000744	@040019e2
	ldr	r0, [r4, #12]	@040019e6
	movs	r1, #1	@040019e8
	lsls	r1, r1, #24	@040019ea
	cmp	r0, r1	@040019ec
	bls.n	L_04001a06	@040019ee
	movs	r0, #183	@040019f0
	movs	r2, #0	@040019f2
	str	r2, [sp, #0]	@040019f4
	str	r0, [sp, #4]	@040019f6
	movs	r2, #1	@040019f8
	movs	r0, r4	@040019fa
	movs	r3, #0	@040019fc
	add	r1, sp, #4	@040019fe
	bl	L_04000180	@04001a00
	strb	r6, [r4, #25]	@04001a04
	.thumb_func
L_04001a06:
	ldr	r0, [r4, #80]	@04001a06
	ldrb	r0, [r0, #16]	@04001a08
	cmp	r0, #1	@04001a0a
	bne.n	L_04001a16	@04001a0c
	movs	r0, r4	@04001a0e
	bl	L_04001a2a	@04001a10
	b.n	L_04001a1c	@04001a14
	.thumb_func
L_04001a16:
	movs	r0, r4	@04001a16
	bl	L_0400146c	@04001a18
	.thumb_func
L_04001a1c:
	ldr	r0, [r4, #80]	@04001a1c
	ldrb	r1, [r0, #17]	@04001a1e
	movs	r0, r4	@04001a20
	bl	L_040000ae	@04001a22
	movs	r0, r4	@04001a26
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@04001a28
	.thumb_func
L_04001a2a:
	push	{r1, r2, r3, r4, r5, lr}	@04001a2a
	movs	r5, #0	@04001a2c
	str	r5, [sp, #8]	@04001a2e
	str	r5, [sp, #4]	@04001a30
	ldr	r1, [r0, #80]	@04001a32
	movs	r4, r0	@04001a34
	ldr	r0, [r0, #0]	@04001a36
	ldrb	r1, [r1, #18]	@04001a38
	ldr	r0, [r0, #4]	@04001a3a
	ldr	r2, [pc, #140]	@04001a3c
	lsls	r0, r0, #24	@04001a3e
	lsrs	r0, r0, #24	@04001a40
	cmp	r1, #2	@04001a42
	beq.n	L_04001a88	@04001a44
	cmp	r1, #4	@04001a46
	beq.n	L_04001a8c	@04001a48
	cmp	r1, #6	@04001a4a
	beq.n	L_04001a94	@04001a4c
	cmp	r1, #8	@04001a4e
	bne.n	L_04001a5c	@04001a50
	movs	r1, #48	@04001a52
	str	r1, [sp, #4]	@04001a54
	movs	r1, #4	@04001a56
	.thumb_func
L_04001a58:
	lsls	r0, r0, #2	@04001a58
	str	r1, [r2, r0]	@04001a5a
	.thumb_func
L_04001a5c:
	movs	r0, r4	@04001a5c
	bl	L_0400146c	@04001a5e
	movs	r1, #56	@04001a62
	movs	r0, r4	@04001a64
	bl	L_040002aa	@04001a66
	movs	r0, #192	@04001a6a
	movs	r2, #1	@04001a6c
	str	r0, [sp, #8]	@04001a6e
	movs	r0, r4	@04001a70
	add	r1, sp, #8	@04001a72
	add	r3, sp, #4	@04001a74
	str	r2, [sp, #0]	@04001a76
	bl	L_04000180	@04001a78
	movs	r1, #100	@04001a7c
	movs	r0, r4	@04001a7e
	bl	L_04000296	@04001a80
	movs	r0, r5	@04001a84
	pop	{r1, r2, r3, r4, r5, pc}	@04001a86
	.thumb_func
L_04001a88:
	movs	r1, #1	@04001a88
	b.n	L_04001a58	@04001a8a
	.thumb_func
L_04001a8c:
	movs	r1, #16	@04001a8c
	str	r1, [sp, #4]	@04001a8e
	movs	r1, #2	@04001a90
	b.n	L_04001a58	@04001a92
	.thumb_func
L_04001a94:
	movs	r1, #32	@04001a94
	str	r1, [sp, #4]	@04001a96
	movs	r1, #3	@04001a98
	b.n	L_04001a58	@04001a9a
	.word 0x040054a4	@04001a9c
	.word 0x042f4bf0	@04001aa0
	.word 0x04000897	@04001aa4
	.word 0x04001437	@04001aa8
	.word 0x0400150b	@04001aac
	.word 0x04000901	@04001ab0
	.word 0x04000745	@04001ab4
	.word 0x040008d7	@04001ab8
	.word 0x0400140d	@04001abc
	.word 0x0400144f	@04001ac0
	.word 0x04001657	@04001ac4
	.word 0x0400187d	@04001ac8
	.word 0x042cc064	@04001acc
	push	{r4, r5, r6, lr}	@04001ad0
	ldr	r1, [r0, #0]	@04001ad2
	movs	r5, r0	@04001ad4
	ldr	r1, [r1, #4]	@04001ad6
	ldrb	r0, [r0, #24]	@04001ad8
	lsls	r4, r1, #24	@04001ada
	lsrs	r4, r4, #24	@04001adc
	cmp	r0, #1	@04001ade
	beq.n	L_04001ae6	@04001ae0
	blx	L_04004b7c	@04001ae2
	.thumb_func
L_04001ae6:
	lsls	r0, r4, #2	@04001ae6
	ldr	r1, [pc, #1020]	@04001ae8
	ldr	r0, [r1, r0]	@04001aea
	movs	r1, #235	@04001aec
	lsls	r2, r0, #24	@04001aee
	lsrs	r2, r2, #24	@04001af0
	movs	r0, r5	@04001af2
	bl	L_040004a0	@04001af4
	pop	{r4, r5, r6, pc}	@04001af8
	push	{r3, r4, r5, lr}	@04001afa
	movs	r5, #1	@04001afc
	movs	r4, r2	@04001afe
	lsls	r5, r5, #15	@04001b00
	movs	r2, #50	@04001b02
	str	r5, [r0, #28]	@04001b04
	str	r2, [sp, #0]	@04001b06
	movs	r2, r4	@04001b08
	bl	L_040006b0	@04001b0a
	movs	r0, #0	@04001b0e
	pop	{r3, r4, r5, pc}	@04001b10
	push	{r4, lr}	@04001b12
	ldr	r1, [r0, #0]	@04001b14
	movs	r3, #168	@04001b16
	ldr	r1, [r1, #4]	@04001b18
	str	r3, [r0, #28]	@04001b1a
	ldr	r3, [pc, #968]	@04001b1c
	lsls	r2, r1, #24	@04001b1e
	lsrs	r2, r2, #22	@04001b20
	ldr	r2, [r3, r2]	@04001b22
	movs	r1, #235	@04001b24
	lsls	r2, r2, #24	@04001b26
	lsrs	r2, r2, #24	@04001b28
	bl	L_04000374	@04001b2a
	pop	{r4, pc}	@04001b2e
	.thumb_func
L_04001b30:
	push	{r4, r5, r6, lr}	@04001b30
	movs	r4, r0	@04001b32
	movs	r0, #0	@04001b34
	sub	sp, #24	@04001b36
	str	r0, [sp, #20]	@04001b38
	str	r0, [sp, #16]	@04001b3a
	str	r0, [sp, #12]	@04001b3c
	ldr	r0, [r4, #0]	@04001b3e
	ldr	r1, [r4, #80]	@04001b40
	ldr	r0, [r0, #4]	@04001b42
	ldrb	r1, [r1, #18]	@04001b44
	lsls	r0, r0, #24	@04001b46
	ldr	r2, [pc, #924]	@04001b48
	lsrs	r0, r0, #24	@04001b4a
	movs	r5, #1	@04001b4c
	cmp	r1, #2	@04001b4e
	beq.n	L_04001b62	@04001b50
	cmp	r1, #4	@04001b52
	beq.n	L_04001b68	@04001b54
	cmp	r1, #6	@04001b56
	beq.n	L_04001b6c	@04001b58
	cmp	r1, #8	@04001b5a
	bne.n	L_04001b72	@04001b5c
	movs	r1, #4	@04001b5e
	b.n	L_04001b6e	@04001b60
	.thumb_func
L_04001b62:
	lsls	r0, r0, #2	@04001b62
	str	r5, [r2, r0]	@04001b64
	b.n	L_04001b72	@04001b66
	.thumb_func
L_04001b68:
	movs	r1, #2	@04001b68
	b.n	L_04001b6e	@04001b6a
	.thumb_func
L_04001b6c:
	movs	r1, #3	@04001b6c
	.thumb_func
L_04001b6e:
	lsls	r0, r0, #2	@04001b6e
	str	r1, [r2, r0]	@04001b70
	.thumb_func
L_04001b72:
	movs	r0, #5	@04001b72
	movs	r2, #1	@04001b74
	str	r0, [sp, #12]	@04001b76
	movs	r0, r4	@04001b78
	add	r1, sp, #12	@04001b7a
	add	r3, sp, #20	@04001b7c
	str	r2, [sp, #0]	@04001b7e
	bl	L_040000b2	@04001b80
	movs	r0, #53	@04001b84
	movs	r2, #1	@04001b86
	str	r0, [sp, #12]	@04001b88
	movs	r0, r4	@04001b8a
	add	r1, sp, #12	@04001b8c
	add	r3, sp, #16	@04001b8e
	str	r2, [sp, #0]	@04001b90
	bl	L_040000b2	@04001b92
	movs	r0, r4	@04001b96
	bl	L_040002d4	@04001b98
	mov	r3, sp	@04001b9c
	str	r5, [sp, #12]	@04001b9e
	movs	r6, r0	@04001ba0
	ldrb	r0, [r3, #16]	@04001ba2
	ldrb	r1, [r3, #20]	@04001ba4
	movs	r2, #2	@04001ba6
	lsls	r0, r0, #8	@04001ba8
	orrs	r0, r1	@04001baa
	movs	r1, #1	@04001bac
	lsls	r1, r1, #9	@04001bae
	orrs	r0, r1	@04001bb0
	str	r2, [sp, #0]	@04001bb2
	str	r0, [sp, #8]	@04001bb4
	movs	r2, #1	@04001bb6
	movs	r0, r4	@04001bb8
	add	r1, sp, #12	@04001bba
	add	r3, sp, #8	@04001bbc
	bl	L_04000180	@04001bbe
	movs	r1, #100	@04001bc2
	movs	r0, r4	@04001bc4
	bl	L_04000296	@04001bc6
	movs	r0, r6	@04001bca
	add	sp, #24	@04001bcc
	pop	{r4, r5, r6, pc}	@04001bce
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@04001bd0
	ldr	r0, [pc, #792]	@04001bd2
	movs	r5, r1	@04001bd4
	movs	r4, r2	@04001bd6
	movs	r6, #0	@04001bd8
	lsls	r1, r1, #20	@04001bda
	bne.n	L_04001cc0	@04001bdc
	movs	r1, #1	@04001bde
	lsls	r1, r1, #12	@04001be0
	cmp	r4, r1	@04001be2
	bcc.n	L_04001cc0	@04001be4
	lsls	r1, r4, #20	@04001be6
	bne.n	L_04001cc0	@04001be8
	lsrs	r0, r5, #16	@04001bea
	lsls	r0, r0, #16	@04001bec
	cmp	r0, r5	@04001bee
	beq.n	L_04001cba	@04001bf0
	subs	r1, r0, r5	@04001bf2
	movs	r0, #1	@04001bf4
	lsls	r0, r0, #16	@04001bf6
	adds	r0, r1, r0	@04001bf8
	cmp	r0, r4	@04001bfa
	bls.n	L_04001c00	@04001bfc
	movs	r0, r4	@04001bfe
	.thumb_func
L_04001c00:
	lsrs	r1, r5, #15	@04001c00
	lsls	r1, r1, #15	@04001c02
	cmp	r1, r5	@04001c04
	beq.n	L_04001c86	@04001c06
	subs	r2, r1, r5	@04001c08
	movs	r1, #1	@04001c0a
	lsls	r1, r1, #15	@04001c0c
	adds	r7, r2, r1	@04001c0e
	cmp	r7, r4	@04001c10
	bls.n	L_04001c16	@04001c12
	movs	r7, r4	@04001c14
	.thumb_func
L_04001c16:
	cmp	r0, r7	@04001c16
	bne.n	L_04001c56	@04001c18
	b.n	L_04001c34	@04001c1a
	.thumb_func
L_04001c1c:
	ldr	r0, [sp, #0]	@04001c1c
	movs	r2, r5	@04001c1e
	movs	r1, #32	@04001c20
	bl	L_04000302	@04001c22
	movs	r6, r0	@04001c26
	bne.n	L_04001d10	@04001c28
	movs	r0, #1	@04001c2a
	lsls	r0, r0, #12	@04001c2c
	adds	r5, r5, r0	@04001c2e
	subs	r7, r7, r0	@04001c30
	subs	r4, r4, r0	@04001c32
	.thumb_func
L_04001c34:
	movs	r0, #1	@04001c34
	lsls	r0, r0, #12	@04001c36
	cmp	r7, r0	@04001c38
	bcs.n	L_04001c1c	@04001c3a
	b.n	L_04001cba	@04001c3c
	.thumb_func
L_04001c3e:
	ldr	r0, [sp, #0]	@04001c3e
	movs	r2, r5	@04001c40
	movs	r1, #32	@04001c42
	bl	L_04000302	@04001c44
	movs	r6, r0	@04001c48
	bne.n	L_04001d10	@04001c4a
	movs	r0, #1	@04001c4c
	lsls	r0, r0, #12	@04001c4e
	adds	r5, r5, r0	@04001c50
	subs	r7, r7, r0	@04001c52
	subs	r4, r4, r0	@04001c54
	.thumb_func
L_04001c56:
	movs	r0, #1	@04001c56
	lsls	r0, r0, #12	@04001c58
	cmp	r7, r0	@04001c5a
	bcs.n	L_04001c3e	@04001c5c
	lsls	r7, r0, #3	@04001c5e
	cmp	r4, r7	@04001c60
	bcs.n	L_04001c8e	@04001c62
	movs	r7, r0	@04001c64
	b.n	L_04001c80	@04001c66
	.thumb_func
L_04001c68:
	adds	r5, r5, r7	@04001c68
	subs	r4, r4, r7	@04001c6a
	b.n	L_04001cba	@04001c6c
	.thumb_func
L_04001c6e:
	ldr	r0, [sp, #0]	@04001c6e
	movs	r2, r5	@04001c70
	movs	r1, #32	@04001c72
	bl	L_04000302	@04001c74
	movs	r6, r0	@04001c78
	bne.n	L_04001d10	@04001c7a
	adds	r5, r5, r7	@04001c7c
	subs	r4, r4, r7	@04001c7e
	.thumb_func
L_04001c80:
	cmp	r4, r7	@04001c80
	bcs.n	L_04001c6e	@04001c82
	b.n	L_04001cba	@04001c84
	.thumb_func
L_04001c86:
	movs	r7, #1	@04001c86
	lsls	r7, r7, #15	@04001c88
	cmp	r4, r7	@04001c8a
	bcc.n	L_04001cb2	@04001c8c
	.thumb_func
L_04001c8e:
	ldr	r0, [sp, #0]	@04001c8e
	movs	r2, r5	@04001c90
	movs	r1, #82	@04001c92
	bl	L_04000302	@04001c94
	movs	r6, r0	@04001c98
	beq.n	L_04001c68	@04001c9a
	b.n	L_04001d10	@04001c9c
	.thumb_func
L_04001c9e:
	ldr	r0, [sp, #0]	@04001c9e
	movs	r2, r5	@04001ca0
	movs	r1, #32	@04001ca2
	bl	L_04000302	@04001ca4
	movs	r6, r0	@04001ca8
	bne.n	L_04001d10	@04001caa
	adds	r5, r5, r7	@04001cac
	subs	r4, r4, r7	@04001cae
	b.n	L_04001cb6	@04001cb0
	.thumb_func
L_04001cb2:
	movs	r7, #1	@04001cb2
	lsls	r7, r7, #12	@04001cb4
	.thumb_func
L_04001cb6:
	cmp	r4, r7	@04001cb6
	bcs.n	L_04001c9e	@04001cb8
	.thumb_func
L_04001cba:
	movs	r7, #1	@04001cba
	lsls	r7, r7, #16	@04001cbc
	b.n	L_04001cd4	@04001cbe
	.thumb_func
L_04001cc0:
	b.n	L_04001d1a	@04001cc0
	.thumb_func
L_04001cc2:
	ldr	r0, [sp, #0]	@04001cc2
	movs	r2, r5	@04001cc4
	movs	r1, #216	@04001cc6
	bl	L_04000302	@04001cc8
	movs	r6, r0	@04001ccc
	bne.n	L_04001d10	@04001cce
	adds	r5, r5, r7	@04001cd0
	subs	r4, r4, r7	@04001cd2
	.thumb_func
L_04001cd4:
	cmp	r4, r7	@04001cd4
	bcs.n	L_04001cc2	@04001cd6
	movs	r7, #1	@04001cd8
	lsls	r7, r7, #15	@04001cda
	b.n	L_04001cf0	@04001cdc
	.thumb_func
L_04001cde:
	ldr	r0, [sp, #0]	@04001cde
	movs	r2, r5	@04001ce0
	movs	r1, #82	@04001ce2
	bl	L_04000302	@04001ce4
	movs	r6, r0	@04001ce8
	bne.n	L_04001d10	@04001cea
	adds	r5, r5, r7	@04001cec
	subs	r4, r4, r7	@04001cee
	.thumb_func
L_04001cf0:
	cmp	r4, r7	@04001cf0
	bcs.n	L_04001cde	@04001cf2
	movs	r7, #1	@04001cf4
	lsls	r7, r7, #12	@04001cf6
	b.n	L_04001d0c	@04001cf8
	.thumb_func
L_04001cfa:
	ldr	r0, [sp, #0]	@04001cfa
	movs	r2, r5	@04001cfc
	movs	r1, #32	@04001cfe
	bl	L_04000302	@04001d00
	movs	r6, r0	@04001d04
	bne.n	L_04001d10	@04001d06
	adds	r5, r5, r7	@04001d08
	subs	r4, r4, r7	@04001d0a
	.thumb_func
L_04001d0c:
	cmp	r4, r7	@04001d0c
	bcs.n	L_04001cfa	@04001d0e
	.thumb_func
L_04001d10:
	ldr	r0, [sp, #0]	@04001d10
	ldr	r0, [r0, #0]	@04001d12
	bl	L_0400275e	@04001d14
	movs	r0, r6	@04001d18
	.thumb_func
L_04001d1a:
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@04001d1a
	push	{r4, r5, r6, r7, lr}	@04001d1c
	movs	r7, r0	@04001d1e
	movs	r0, r1	@04001d20
	movs	r1, r2	@04001d22
	movs	r2, #0	@04001d24
	sub	sp, #20	@04001d26
	movs	r4, r2	@04001d28
	str	r2, [sp, #16]	@04001d2a
	str	r2, [sp, #12]	@04001d2c
	str	r2, [sp, #8]	@04001d2e
	str	r2, [sp, #4]	@04001d30
	ldr	r2, [r7, #12]	@04001d32
	movs	r3, #1	@04001d34
	lsls	r3, r3, #22	@04001d36
	cmp	r2, r3	@04001d38
	bne.n	L_04001d40	@04001d3a
	ldr	r6, [pc, #432]	@04001d3c
	b.n	L_04001d5a	@04001d3e
	.thumb_func
L_04001d40:
	movs	r3, #1	@04001d40
	lsls	r3, r3, #23	@04001d42
	cmp	r2, r3	@04001d44
	bne.n	L_04001d4e	@04001d46
	ldr	r6, [pc, #420]	@04001d48
	adds	r6, #63	@04001d4a
	b.n	L_04001d5a	@04001d4c
	.thumb_func
L_04001d4e:
	movs	r3, #1	@04001d4e
	lsls	r3, r3, #24	@04001d50
	cmp	r2, r3	@04001d52
	bne.n	L_04001d5e	@04001d54
	ldr	r6, [pc, #408]	@04001d56
	adds	r6, #126	@04001d58
	.thumb_func
L_04001d5a:
	movs	r5, #21	@04001d5a
	b.n	L_04001d6c	@04001d5c
	.thumb_func
L_04001d5e:
	movs	r3, #1	@04001d5e
	lsls	r3, r3, #25	@04001d60
	cmp	r2, r3	@04001d62
	bne.n	L_04001d98	@04001d64
	ldr	r6, [pc, #392]	@04001d66
	adds	r6, #189	@04001d68
	movs	r5, #38	@04001d6a
	.thumb_func
L_04001d6c:
	movs	r3, r5	@04001d6c
	movs	r2, r6	@04001d6e
	bl	L_0400004a	@04001d70
	movs	r1, #0	@04001d74
	b.n	L_04001d86	@04001d76
	.thumb_func
L_04001d78:
	lsls	r2, r1, #1	@04001d78
	adds	r2, r2, r1	@04001d7a
	adds	r4, r2, r6	@04001d7c
	ldrb	r2, [r4, #2]	@04001d7e
	cmp	r2, r0	@04001d80
	beq.n	L_04001d8a	@04001d82
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04001d84
	.thumb_func
L_04001d86:
	cmp	r1, r5	@04001d86
	bcc.n	L_04001d78	@04001d88
	.thumb_func
L_04001d8a:
	cmp	r4, #0	@04001d8a
	bne.n	L_04001d94	@04001d8c
	subs	r0, r4, #2	@04001d8e
	.thumb_func
L_04001d90:
	add	sp, #20	@04001d90
	pop	{r4, r5, r6, r7, pc}	@04001d92
	.thumb_func
L_04001d94:
	cmp	r1, r5	@04001d94
	bne.n	L_04001d9e	@04001d96
	.thumb_func
L_04001d98:
	movs	r0, #0	@04001d98
	mvns	r0, r0	@04001d9a
	b.n	L_04001d90	@04001d9c
	.thumb_func
L_04001d9e:
	ldr	r1, [r7, #12]	@04001d9e
	movs	r2, #1	@04001da0
	movs	r0, #5	@04001da2
	lsls	r2, r2, #24	@04001da4
	movs	r5, #21	@04001da6
	movs	r6, #53	@04001da8
	cmp	r1, r2	@04001daa
	str	r0, [sp, #16]	@04001dac
	bls.n	L_04001e5a	@04001dae
	movs	r2, #1	@04001db0
	movs	r0, r7	@04001db2
	add	r1, sp, #16	@04001db4
	add	r3, sp, #12	@04001db6
	str	r2, [sp, #0]	@04001db8
	bl	L_040000b2	@04001dba
	movs	r2, #1	@04001dbe
	movs	r0, r7	@04001dc0
	add	r1, sp, #16	@04001dc2
	add	r3, sp, #8	@04001dc4
	str	r6, [sp, #16]	@04001dc6
	str	r2, [sp, #0]	@04001dc8
	bl	L_040000b2	@04001dca
	movs	r2, #1	@04001dce
	movs	r0, r7	@04001dd0
	add	r1, sp, #16	@04001dd2
	add	r3, sp, #4	@04001dd4
	str	r5, [sp, #16]	@04001dd6
	str	r2, [sp, #0]	@04001dd8
	bl	L_040000b2	@04001dda
	mov	r3, sp	@04001dde
	ldrb	r1, [r3, #12]	@04001de0
	ldrb	r0, [r4, #1]	@04001de2
	lsrs	r2, r1, #2	@04001de4
	lsls	r2, r2, #2	@04001de6
	cmp	r2, r0	@04001de8
	beq.n	L_04001e14	@04001dea
	lsls	r1, r1, #30	@04001dec
	lsrs	r1, r1, #30	@04001dee
	orrs	r0, r1	@04001df0
	str	r0, [sp, #12]	@04001df2
	movs	r0, r7	@04001df4
	bl	L_040002d4	@04001df6
	movs	r0, #1	@04001dfa
	movs	r2, r0	@04001dfc
	str	r0, [sp, #16]	@04001dfe
	str	r0, [sp, #0]	@04001e00
	movs	r0, r7	@04001e02
	add	r1, sp, #16	@04001e04
	add	r3, sp, #12	@04001e06
	bl	L_04000180	@04001e08
	movs	r1, #100	@04001e0c
	movs	r0, r7	@04001e0e
	bl	L_04000296	@04001e10
	.thumb_func
L_04001e14:
	mov	r3, sp	@04001e14
	ldrb	r0, [r3, #8]	@04001e16
	ldrb	r2, [r4, #0]	@04001e18
	movs	r1, #65	@04001e1a
	ands	r1, r0	@04001e1c
	cmp	r1, r2	@04001e1e
	beq.n	L_04001e50	@04001e20
	movs	r1, #190	@04001e22
	ands	r0, r1	@04001e24
	str	r0, [sp, #8]	@04001e26
	ldrb	r0, [r4, #0]	@04001e28
	ldrb	r1, [r3, #8]	@04001e2a
	orrs	r0, r1	@04001e2c
	str	r0, [sp, #8]	@04001e2e
	movs	r0, r7	@04001e30
	bl	L_040002d4	@04001e32
	movs	r0, #49	@04001e36
	movs	r2, #1	@04001e38
	str	r0, [sp, #16]	@04001e3a
	movs	r0, r7	@04001e3c
	add	r1, sp, #16	@04001e3e
	add	r3, sp, #8	@04001e40
	str	r2, [sp, #0]	@04001e42
	bl	L_04000180	@04001e44
	movs	r1, #100	@04001e48
	movs	r0, r7	@04001e4a
	bl	L_04000296	@04001e4c
	.thumb_func
L_04001e50:
	mov	r3, sp	@04001e50
	ldrb	r0, [r3, #4]	@04001e52
	lsls	r1, r0, #29	@04001e54
	bpl.n	L_04001f3e	@04001e56
	b.n	L_04001f18	@04001e58
	.thumb_func
L_04001e5a:
	movs	r2, #1	@04001e5a
	movs	r0, r7	@04001e5c
	add	r1, sp, #16	@04001e5e
	add	r3, sp, #12	@04001e60
	str	r2, [sp, #0]	@04001e62
	bl	L_040000b2	@04001e64
	movs	r2, #1	@04001e68
	movs	r0, r7	@04001e6a
	add	r1, sp, #16	@04001e6c
	add	r3, sp, #8	@04001e6e
	str	r6, [sp, #16]	@04001e70
	str	r2, [sp, #0]	@04001e72
	bl	L_040000b2	@04001e74
	ldr	r0, [r7, #8]	@04001e78
	lsls	r0, r0, #24	@04001e7a
	lsrs	r0, r0, #24	@04001e7c
	cmp	r0, #23	@04001e7e
	beq.n	L_04001e92	@04001e80
	movs	r2, #1	@04001e82
	movs	r0, r7	@04001e84
	add	r1, sp, #16	@04001e86
	add	r3, sp, #4	@04001e88
	str	r5, [sp, #16]	@04001e8a
	str	r2, [sp, #0]	@04001e8c
	bl	L_040000b2	@04001e8e
	.thumb_func
L_04001e92:
	mov	r3, sp	@04001e92
	ldrb	r0, [r3, #12]	@04001e94
	ldrb	r1, [r4, #1]	@04001e96
	lsrs	r2, r0, #2	@04001e98
	lsls	r2, r2, #2	@04001e9a
	cmp	r2, r1	@04001e9c
	beq.n	L_04001ec8	@04001e9e
	lsls	r0, r0, #30	@04001ea0
	lsrs	r0, r0, #30	@04001ea2
	orrs	r1, r0	@04001ea4
	movs	r0, r7	@04001ea6
	str	r1, [sp, #12]	@04001ea8
	bl	L_040002d4	@04001eaa
	movs	r0, #1	@04001eae
	movs	r2, r0	@04001eb0
	str	r0, [sp, #16]	@04001eb2
	str	r0, [sp, #0]	@04001eb4
	movs	r0, r7	@04001eb6
	add	r1, sp, #16	@04001eb8
	add	r3, sp, #12	@04001eba
	bl	L_04000180	@04001ebc
	movs	r1, #100	@04001ec0
	movs	r0, r7	@04001ec2
	bl	L_04000296	@04001ec4
	.thumb_func
L_04001ec8:
	mov	r3, sp	@04001ec8
	ldrb	r0, [r3, #8]	@04001eca
	movs	r1, #65	@04001ecc
	tst	r0, r1	@04001ece
	beq.n	L_04001f06	@04001ed0
	movs	r1, #190	@04001ed2
	ands	r0, r1	@04001ed4
	str	r0, [sp, #8]	@04001ed6
	movs	r0, r7	@04001ed8
	bl	L_040002d4	@04001eda
	movs	r0, #49	@04001ede
	movs	r2, #1	@04001ee0
	add	r1, sp, #16	@04001ee2
	str	r2, [sp, #0]	@04001ee4
	b.n	L_04001ef4	@04001ee6
	.word 0x042cc06c	@04001ee8
	.word 0xffffffff	@04001eec
	.word 0x04005580	@04001ef0
	.thumb_func
L_04001ef4:
	str	r0, [sp, #16]	@04001ef4
	movs	r0, r7	@04001ef6
	add	r3, sp, #8	@04001ef8
	bl	L_04000180	@04001efa
	movs	r1, #100	@04001efe
	movs	r0, r7	@04001f00
	bl	L_04000296	@04001f02
	.thumb_func
L_04001f06:
	mov	r3, sp	@04001f06
	ldrb	r0, [r3, #4]	@04001f08
	lsls	r1, r0, #29	@04001f0a
	bpl.n	L_04001f3e	@04001f0c
	ldr	r1, [r7, #8]	@04001f0e
	lsls	r1, r1, #24	@04001f10
	lsrs	r1, r1, #24	@04001f12
	cmp	r1, #23	@04001f14
	beq.n	L_04001f3e	@04001f16
	.thumb_func
L_04001f18:
	movs	r1, #251	@04001f18
	ands	r0, r1	@04001f1a
	str	r0, [sp, #4]	@04001f1c
	movs	r0, r7	@04001f1e
	bl	L_040002d4	@04001f20
	movs	r0, #17	@04001f24
	movs	r2, #1	@04001f26
	str	r0, [sp, #16]	@04001f28
	movs	r0, r7	@04001f2a
	add	r1, sp, #16	@04001f2c
	add	r3, sp, #4	@04001f2e
	str	r2, [sp, #0]	@04001f30
	bl	L_04000180	@04001f32
	movs	r1, #100	@04001f36
	movs	r0, r7	@04001f38
	bl	L_04000296	@04001f3a
	.thumb_func
L_04001f3e:
	movs	r0, #0	@04001f3e
	b.n	L_04001d90	@04001f40
	push	{r0, r1, r2, r3, r4, r5, r6, lr}	@04001f42
	movs	r4, r0	@04001f44
	movs	r0, #0	@04001f46
	str	r0, [sp, #12]	@04001f48
	str	r0, [sp, #8]	@04001f4a
	ldr	r2, [r4, #12]	@04001f4c
	movs	r3, #1	@04001f4e
	lsls	r3, r3, #24	@04001f50
	movs	r1, #5	@04001f52
	movs	r5, #1	@04001f54
	cmp	r2, r3	@04001f56
	bls.n	L_04001fbe	@04001f58
	movs	r2, #1	@04001f5a
	str	r1, [sp, #12]	@04001f5c
	str	r0, [sp, #4]	@04001f5e
	movs	r0, r4	@04001f60
	add	r1, sp, #12	@04001f62
	add	r3, sp, #8	@04001f64
	str	r2, [sp, #0]	@04001f66
	bl	L_040000b2	@04001f68
	movs	r0, #53	@04001f6c
	movs	r2, #1	@04001f6e
	str	r0, [sp, #12]	@04001f70
	movs	r0, r4	@04001f72
	add	r1, sp, #12	@04001f74
	add	r3, sp, #4	@04001f76
	str	r2, [sp, #0]	@04001f78
	bl	L_040000b2	@04001f7a
	movs	r0, r4	@04001f7e
	bl	L_040002d4	@04001f80
	mov	r3, sp	@04001f84
	ldrb	r0, [r3, #8]	@04001f86
	movs	r1, #190	@04001f88
	movs	r2, #1	@04001f8a
	lsls	r0, r0, #30	@04001f8c
	lsrs	r0, r0, #30	@04001f8e
	str	r0, [sp, #8]	@04001f90
	ldrb	r0, [r3, #4]	@04001f92
	add	r3, sp, #8	@04001f94
	str	r5, [sp, #12]	@04001f96
	ands	r0, r1	@04001f98
	str	r0, [sp, #4]	@04001f9a
	movs	r0, r4	@04001f9c
	add	r1, sp, #12	@04001f9e
	str	r2, [sp, #0]	@04001fa0
	bl	L_04000180	@04001fa2
	movs	r1, #100	@04001fa6
	movs	r0, r4	@04001fa8
	bl	L_04000296	@04001faa
	movs	r0, #49	@04001fae
	movs	r2, #1	@04001fb0
	str	r0, [sp, #12]	@04001fb2
	movs	r0, r4	@04001fb4
	add	r1, sp, #12	@04001fb6
	add	r3, sp, #4	@04001fb8
	str	r2, [sp, #0]	@04001fba
	b.n	L_04001fea	@04001fbc
	.thumb_func
L_04001fbe:
	movs	r2, #1	@04001fbe
	str	r1, [sp, #12]	@04001fc0
	movs	r0, r4	@04001fc2
	add	r1, sp, #12	@04001fc4
	add	r3, sp, #8	@04001fc6
	str	r2, [sp, #0]	@04001fc8
	bl	L_040000b2	@04001fca
	mov	r3, sp	@04001fce
	ldrb	r0, [r3, #8]	@04001fd0
	lsls	r0, r0, #30	@04001fd2
	lsrs	r0, r0, #30	@04001fd4
	str	r0, [sp, #8]	@04001fd6
	movs	r0, r4	@04001fd8
	bl	L_040002d4	@04001fda
	movs	r2, #1	@04001fde
	movs	r0, r4	@04001fe0
	add	r1, sp, #12	@04001fe2
	add	r3, sp, #8	@04001fe4
	str	r5, [sp, #12]	@04001fe6
	str	r2, [sp, #0]	@04001fe8
	.thumb_func
L_04001fea:
	bl	L_04000180	@04001fea
	movs	r1, #100	@04001fee
	movs	r0, r4	@04001ff0
	bl	L_04000296	@04001ff2
	movs	r0, #0	@04001ff6
	add	sp, #16	@04001ff8
	pop	{r4, r5, r6, pc}	@04001ffa
	.thumb_func
L_04001ffc:
	push	{r1, r2, r3, r4, r5, r6, r7, lr}	@04001ffc
	ldrb	r2, [r1, #1]	@04001ffe
	movs	r4, #0	@04002000
	ldr	r7, [pc, #352]	@04002002
	lsls	r6, r2, #8	@04002004
	ldrb	r2, [r1, #2]	@04002006
	movs	r5, r4	@04002008
	orrs	r6, r2	@0400200a
	.thumb_func
L_0400200c:
	movs	r2, #20	@0400200c
	muls	r2, r5	@0400200e
	adds	r2, r2, r7	@04002010
	ldrh	r3, [r2, #0]	@04002012
	cmp	r6, r3	@04002014
	beq.n	L_0400201e	@04002016
	.inst.n 0x1c6d	@ adds	r5, r5, #1	@04002018
	cmp	r5, #11	@0400201a
	bcc.n	L_0400200c	@0400201c
	.thumb_func
L_0400201e:
	cmp	r5, #11	@0400201e
	beq.n	L_04002038	@04002020
	ldr	r3, [r0, #4]	@04002022
	cmp	r3, #0	@04002024
	bne.n	L_0400202c	@04002026
	ldr	r4, [pc, #316]	@04002028
	b.n	L_04002034	@0400202a
	.thumb_func
L_0400202c:
	cmp	r3, #1	@0400202c
	bne.n	L_04002034	@0400202e
	ldr	r4, [pc, #308]	@04002030
	adds	r4, #84	@04002032
	.thumb_func
L_04002034:
	cmp	r4, #0	@04002034
	bne.n	L_0400203c	@04002036
	.thumb_func
L_04002038:
	movs	r0, #0	@04002038
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@0400203a
	.thumb_func
L_0400203c:
	str	r2, [r4, #80]	@0400203c
	str	r0, [r4, #0]	@0400203e
	ldr	r0, [r2, #12]	@04002040
	movs	r6, #1	@04002042
	str	r0, [r4, #4]	@04002044
	ldrb	r0, [r1, #1]	@04002046
	ldrb	r5, [r1, #0]	@04002048
	ldrb	r3, [r1, #2]	@0400204a
	lsls	r0, r0, #8	@0400204c
	lsls	r1, r5, #16	@0400204e
	orrs	r0, r1	@04002050
	orrs	r0, r3	@04002052
	movs	r1, #0	@04002054
	str	r0, [r4, #8]	@04002056
	strb	r1, [r4, #24]	@04002058
	strb	r1, [r4, #25]	@0400205a
	ldrb	r0, [r2, #2]	@0400205c
	movs	r5, r6	@0400205e
	lsls	r5, r0	@04002060
	ldrb	r0, [r2, #16]	@04002062
	cmp	r0, #1	@04002064
	bne.n	L_0400206c	@04002066
	ldr	r0, [pc, #256]	@04002068
	b.n	L_0400206e	@0400206a
	.thumb_func
L_0400206c:
	ldr	r0, [pc, #256]	@0400206c
	.thumb_func
L_0400206e:
	str	r0, [r4, #36]	@0400206e
	ldr	r0, [pc, #256]	@04002070
	str	r0, [r4, #40]	@04002072
	ldr	r0, [pc, #256]	@04002074
	str	r0, [r4, #32]	@04002076
	ldr	r0, [pc, #256]	@04002078
	str	r0, [r4, #48]	@0400207a
	ldr	r0, [pc, #256]	@0400207c
	str	r0, [r4, #44]	@0400207e
	ldr	r0, [pc, #256]	@04002080
	str	r0, [r4, #68]	@04002082
	ldr	r0, [pc, #256]	@04002084
	str	r0, [r4, #72]	@04002086
	ldr	r0, [pc, #256]	@04002088
	str	r0, [r4, #60]	@0400208a
	ldr	r0, [pc, #256]	@0400208c
	str	r5, [r4, #16]	@0400208e
	str	r0, [r4, #64]	@04002090
	ldrh	r0, [r2, #4]	@04002092
	muls	r0, r5	@04002094
	str	r0, [r4, #20]	@04002096
	ldrh	r0, [r2, #4]	@04002098
	ldrh	r1, [r2, #6]	@0400209a
	muls	r0, r1	@0400209c
	ldrh	r1, [r2, #8]	@0400209e
	muls	r1, r5	@040020a0
	muls	r0, r1	@040020a2
	str	r0, [r4, #12]	@040020a4
	movs	r0, r4	@040020a6
	bl	L_04000744	@040020a8
	ldr	r0, [r4, #12]	@040020ac
	movs	r1, #1	@040020ae
	lsls	r1, r1, #24	@040020b0
	cmp	r0, r1	@040020b2
	bls.n	L_040020cc	@040020b4
	movs	r0, #183	@040020b6
	movs	r2, #0	@040020b8
	str	r2, [sp, #0]	@040020ba
	str	r0, [sp, #4]	@040020bc
	movs	r2, #1	@040020be
	movs	r0, r4	@040020c0
	movs	r3, #0	@040020c2
	add	r1, sp, #4	@040020c4
	bl	L_04000180	@040020c6
	strb	r6, [r4, #25]	@040020ca
	.thumb_func
L_040020cc:
	ldr	r0, [r4, #80]	@040020cc
	ldrb	r0, [r0, #16]	@040020ce
	cmp	r0, #1	@040020d0
	bne.n	L_040020dc	@040020d2
	movs	r0, r4	@040020d4
	bl	L_040020f0	@040020d6
	b.n	L_040020e2	@040020da
	.thumb_func
L_040020dc:
	movs	r0, r4	@040020dc
	bl	L_04001b30	@040020de
	.thumb_func
L_040020e2:
	ldr	r0, [r4, #80]	@040020e2
	ldrb	r1, [r0, #17]	@040020e4
	movs	r0, r4	@040020e6
	bl	L_040000ae	@040020e8
	movs	r0, r4	@040020ec
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@040020ee
	.thumb_func
L_040020f0:
	push	{r1, r2, r3, r4, r5, lr}	@040020f0
	movs	r4, r0	@040020f2
	movs	r0, #0	@040020f4
	str	r0, [sp, #8]	@040020f6
	str	r0, [sp, #4]	@040020f8
	ldr	r0, [r4, #0]	@040020fa
	ldr	r1, [r4, #80]	@040020fc
	ldr	r0, [r0, #4]	@040020fe
	ldrb	r1, [r1, #18]	@04002100
	lsls	r0, r0, #24	@04002102
	ldr	r2, [pc, #140]	@04002104
	lsrs	r0, r0, #24	@04002106
	cmp	r1, #2	@04002108
	beq.n	L_04002150	@0400210a
	cmp	r1, #4	@0400210c
	beq.n	L_04002154	@0400210e
	cmp	r1, #6	@04002110
	beq.n	L_0400215c	@04002112
	cmp	r1, #8	@04002114
	bne.n	L_04002122	@04002116
	movs	r1, #48	@04002118
	str	r1, [sp, #4]	@0400211a
	movs	r1, #4	@0400211c
	.thumb_func
L_0400211e:
	lsls	r0, r0, #2	@0400211e
	str	r1, [r2, r0]	@04002120
	.thumb_func
L_04002122:
	movs	r0, r4	@04002122
	bl	L_04001b30	@04002124
	movs	r5, r0	@04002128
	movs	r1, #56	@0400212a
	movs	r0, r4	@0400212c
	bl	L_040002aa	@0400212e
	movs	r0, #192	@04002132
	movs	r2, #1	@04002134
	str	r0, [sp, #8]	@04002136
	movs	r0, r4	@04002138
	add	r1, sp, #8	@0400213a
	add	r3, sp, #4	@0400213c
	str	r2, [sp, #0]	@0400213e
	bl	L_04000180	@04002140
	movs	r1, #100	@04002144
	movs	r0, r4	@04002146
	bl	L_04000296	@04002148
	movs	r0, r5	@0400214c
	pop	{r1, r2, r3, r4, r5, pc}	@0400214e
	.thumb_func
L_04002150:
	movs	r1, #1	@04002150
	b.n	L_0400211e	@04002152
	.thumb_func
L_04002154:
	movs	r1, #16	@04002154
	str	r1, [sp, #4]	@04002156
	movs	r1, #2	@04002158
	b.n	L_0400211e	@0400215a
	.thumb_func
L_0400215c:
	movs	r1, #32	@0400215c
	str	r1, [sp, #4]	@0400215e
	movs	r1, #3	@04002160
	b.n	L_0400211e	@04002162
	.word 0x040056b0	@04002164
	.word 0x042f4c98	@04002168
	.word 0x04000897	@0400216c
	.word 0x04001afb	@04002170
	.word 0x04001bd1	@04002174
	.word 0x04000901	@04002178
	.word 0x04000745	@0400217c
	.word 0x040008d7	@04002180
	.word 0x04001ad1	@04002184
	.word 0x04001b13	@04002188
	.word 0x04001d1d	@0400218c
	.word 0x04001f43	@04002190
	.word 0x042cc06c	@04002194
	push	{r4, r5, r6, lr}	@04002198
	ldr	r1, [r0, #0]	@0400219a
	movs	r5, r0	@0400219c
	ldr	r1, [r1, #4]	@0400219e
	ldrb	r0, [r0, #24]	@040021a0
	lsls	r4, r1, #24	@040021a2
	lsrs	r4, r4, #24	@040021a4
	cmp	r0, #1	@040021a6
	beq.n	L_040021ae	@040021a8
	blx	L_04004b7c	@040021aa
	.thumb_func
L_040021ae:
	ldr	r1, [pc, #1012]	@040021ae
	lsls	r0, r4, #2	@040021b0
	ldr	r0, [r1, r0]	@040021b2
	movs	r1, #235	@040021b4
	lsls	r2, r0, #24	@040021b6
	lsrs	r2, r2, #24	@040021b8
	movs	r0, r5	@040021ba
	bl	L_040004a0	@040021bc
	pop	{r4, r5, r6, pc}	@040021c0
	push	{r3, r4, r5, lr}	@040021c2
	movs	r5, #1	@040021c4
	movs	r4, r2	@040021c6
	lsls	r5, r5, #15	@040021c8
	movs	r2, #50	@040021ca
	str	r5, [r0, #28]	@040021cc
	str	r2, [sp, #0]	@040021ce
	movs	r2, r4	@040021d0
	bl	L_040006b0	@040021d2
	pop	{r3, r4, r5, pc}	@040021d6
	push	{r4, lr}	@040021d8
	ldr	r1, [r0, #0]	@040021da
	movs	r3, #168	@040021dc
	ldr	r1, [r1, #4]	@040021de
	str	r3, [r0, #28]	@040021e0
	ldr	r3, [pc, #960]	@040021e2
	lsls	r2, r1, #24	@040021e4
	lsrs	r2, r2, #22	@040021e6
	ldr	r2, [r3, r2]	@040021e8
	movs	r1, #235	@040021ea
	lsls	r2, r2, #24	@040021ec
	lsrs	r2, r2, #24	@040021ee
	bl	L_04000374	@040021f0
	pop	{r4, pc}	@040021f4
	.thumb_func
L_040021f6:
	push	{r4, r5, r6, lr}	@040021f6
	movs	r5, #0	@040021f8
	sub	sp, #24	@040021fa
	str	r5, [sp, #20]	@040021fc
	str	r5, [sp, #16]	@040021fe
	str	r5, [sp, #12]	@04002200
	ldr	r1, [r0, #80]	@04002202
	movs	r4, r0	@04002204
	ldr	r0, [r0, #0]	@04002206
	ldrb	r1, [r1, #18]	@04002208
	ldr	r0, [r0, #4]	@0400220a
	ldr	r2, [pc, #916]	@0400220c
	lsls	r0, r0, #24	@0400220e
	lsrs	r0, r0, #24	@04002210
	movs	r6, #1	@04002212
	cmp	r1, #2	@04002214
	beq.n	L_04002228	@04002216
	cmp	r1, #4	@04002218
	beq.n	L_0400222e	@0400221a
	cmp	r1, #6	@0400221c
	beq.n	L_04002232	@0400221e
	cmp	r1, #8	@04002220
	bne.n	L_04002238	@04002222
	movs	r1, #4	@04002224
	b.n	L_04002234	@04002226
	.thumb_func
L_04002228:
	lsls	r0, r0, #2	@04002228
	str	r6, [r2, r0]	@0400222a
	b.n	L_04002238	@0400222c
	.thumb_func
L_0400222e:
	movs	r1, #2	@0400222e
	b.n	L_04002234	@04002230
	.thumb_func
L_04002232:
	movs	r1, #3	@04002232
	.thumb_func
L_04002234:
	lsls	r0, r0, #2	@04002234
	str	r1, [r2, r0]	@04002236
	.thumb_func
L_04002238:
	movs	r0, #5	@04002238
	movs	r2, #1	@0400223a
	str	r0, [sp, #12]	@0400223c
	movs	r0, r4	@0400223e
	add	r1, sp, #12	@04002240
	add	r3, sp, #20	@04002242
	str	r2, [sp, #0]	@04002244
	bl	L_040000b2	@04002246
	movs	r0, #53	@0400224a
	movs	r2, #1	@0400224c
	str	r0, [sp, #12]	@0400224e
	movs	r0, r4	@04002250
	add	r1, sp, #12	@04002252
	add	r3, sp, #16	@04002254
	str	r2, [sp, #0]	@04002256
	bl	L_040000b2	@04002258
	movs	r0, r4	@0400225c
	bl	L_040002d4	@0400225e
	mov	r3, sp	@04002262
	str	r6, [sp, #12]	@04002264
	ldrb	r0, [r3, #16]	@04002266
	ldrb	r1, [r3, #20]	@04002268
	movs	r2, #2	@0400226a
	lsls	r0, r0, #8	@0400226c
	orrs	r0, r1	@0400226e
	movs	r1, #1	@04002270
	lsls	r1, r1, #9	@04002272
	orrs	r0, r1	@04002274
	str	r2, [sp, #0]	@04002276
	str	r0, [sp, #8]	@04002278
	movs	r2, #1	@0400227a
	movs	r0, r4	@0400227c
	add	r1, sp, #12	@0400227e
	add	r3, sp, #8	@04002280
	bl	L_04000180	@04002282
	movs	r1, #100	@04002286
	movs	r0, r4	@04002288
	bl	L_04000296	@0400228a
	movs	r0, r5	@0400228e
	add	sp, #24	@04002290
	pop	{r4, r5, r6, pc}	@04002292
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@04002294
	ldr	r0, [pc, #784]	@04002296
	movs	r5, r1	@04002298
	movs	r4, r2	@0400229a
	movs	r6, #0	@0400229c
	lsls	r1, r1, #20	@0400229e
	bne.n	L_04002384	@040022a0
	movs	r1, #1	@040022a2
	lsls	r1, r1, #12	@040022a4
	cmp	r4, r1	@040022a6
	bcc.n	L_04002384	@040022a8
	lsls	r1, r4, #20	@040022aa
	bne.n	L_04002384	@040022ac
	lsrs	r0, r5, #16	@040022ae
	lsls	r0, r0, #16	@040022b0
	cmp	r0, r5	@040022b2
	beq.n	L_0400237e	@040022b4
	subs	r1, r0, r5	@040022b6
	movs	r0, #1	@040022b8
	lsls	r0, r0, #16	@040022ba
	adds	r0, r1, r0	@040022bc
	cmp	r0, r4	@040022be
	bls.n	L_040022c4	@040022c0
	movs	r0, r4	@040022c2
	.thumb_func
L_040022c4:
	lsrs	r1, r5, #15	@040022c4
	lsls	r1, r1, #15	@040022c6
	cmp	r1, r5	@040022c8
	beq.n	L_0400234a	@040022ca
	subs	r2, r1, r5	@040022cc
	movs	r1, #1	@040022ce
	lsls	r1, r1, #15	@040022d0
	adds	r7, r2, r1	@040022d2
	cmp	r7, r4	@040022d4
	bls.n	L_040022da	@040022d6
	movs	r7, r4	@040022d8
	.thumb_func
L_040022da:
	cmp	r0, r7	@040022da
	bne.n	L_0400231a	@040022dc
	b.n	L_040022f8	@040022de
	.thumb_func
L_040022e0:
	ldr	r0, [sp, #0]	@040022e0
	movs	r2, r5	@040022e2
	movs	r1, #32	@040022e4
	bl	L_04000302	@040022e6
	movs	r6, r0	@040022ea
	bne.n	L_040023d4	@040022ec
	movs	r0, #1	@040022ee
	lsls	r0, r0, #12	@040022f0
	adds	r5, r5, r0	@040022f2
	subs	r7, r7, r0	@040022f4
	subs	r4, r4, r0	@040022f6
	.thumb_func
L_040022f8:
	movs	r0, #1	@040022f8
	lsls	r0, r0, #12	@040022fa
	cmp	r7, r0	@040022fc
	bcs.n	L_040022e0	@040022fe
	b.n	L_0400237e	@04002300
	.thumb_func
L_04002302:
	ldr	r0, [sp, #0]	@04002302
	movs	r2, r5	@04002304
	movs	r1, #32	@04002306
	bl	L_04000302	@04002308
	movs	r6, r0	@0400230c
	bne.n	L_040023d4	@0400230e
	movs	r0, #1	@04002310
	lsls	r0, r0, #12	@04002312
	adds	r5, r5, r0	@04002314
	subs	r7, r7, r0	@04002316
	subs	r4, r4, r0	@04002318
	.thumb_func
L_0400231a:
	movs	r0, #1	@0400231a
	lsls	r0, r0, #12	@0400231c
	cmp	r7, r0	@0400231e
	bcs.n	L_04002302	@04002320
	lsls	r7, r0, #3	@04002322
	cmp	r4, r7	@04002324
	bcs.n	L_04002352	@04002326
	movs	r7, r0	@04002328
	b.n	L_04002344	@0400232a
	.thumb_func
L_0400232c:
	adds	r5, r5, r7	@0400232c
	subs	r4, r4, r7	@0400232e
	b.n	L_0400237e	@04002330
	.thumb_func
L_04002332:
	ldr	r0, [sp, #0]	@04002332
	movs	r2, r5	@04002334
	movs	r1, #32	@04002336
	bl	L_04000302	@04002338
	movs	r6, r0	@0400233c
	bne.n	L_040023d4	@0400233e
	adds	r5, r5, r7	@04002340
	subs	r4, r4, r7	@04002342
	.thumb_func
L_04002344:
	cmp	r4, r7	@04002344
	bcs.n	L_04002332	@04002346
	b.n	L_0400237e	@04002348
	.thumb_func
L_0400234a:
	movs	r7, #1	@0400234a
	lsls	r7, r7, #15	@0400234c
	cmp	r4, r7	@0400234e
	bcc.n	L_04002376	@04002350
	.thumb_func
L_04002352:
	ldr	r0, [sp, #0]	@04002352
	movs	r2, r5	@04002354
	movs	r1, #82	@04002356
	bl	L_04000302	@04002358
	movs	r6, r0	@0400235c
	beq.n	L_0400232c	@0400235e
	b.n	L_040023d4	@04002360
	.thumb_func
L_04002362:
	ldr	r0, [sp, #0]	@04002362
	movs	r2, r5	@04002364
	movs	r1, #32	@04002366
	bl	L_04000302	@04002368
	movs	r6, r0	@0400236c
	bne.n	L_040023d4	@0400236e
	adds	r5, r5, r7	@04002370
	subs	r4, r4, r7	@04002372
	b.n	L_0400237a	@04002374
	.thumb_func
L_04002376:
	movs	r7, #1	@04002376
	lsls	r7, r7, #12	@04002378
	.thumb_func
L_0400237a:
	cmp	r4, r7	@0400237a
	bcs.n	L_04002362	@0400237c
	.thumb_func
L_0400237e:
	movs	r7, #1	@0400237e
	lsls	r7, r7, #16	@04002380
	b.n	L_04002398	@04002382
	.thumb_func
L_04002384:
	b.n	L_040023de	@04002384
	.thumb_func
L_04002386:
	ldr	r0, [sp, #0]	@04002386
	movs	r2, r5	@04002388
	movs	r1, #216	@0400238a
	bl	L_04000302	@0400238c
	movs	r6, r0	@04002390
	bne.n	L_040023d4	@04002392
	adds	r5, r5, r7	@04002394
	subs	r4, r4, r7	@04002396
	.thumb_func
L_04002398:
	cmp	r4, r7	@04002398
	bcs.n	L_04002386	@0400239a
	movs	r7, #1	@0400239c
	lsls	r7, r7, #15	@0400239e
	b.n	L_040023b4	@040023a0
	.thumb_func
L_040023a2:
	ldr	r0, [sp, #0]	@040023a2
	movs	r2, r5	@040023a4
	movs	r1, #82	@040023a6
	bl	L_04000302	@040023a8
	movs	r6, r0	@040023ac
	bne.n	L_040023d4	@040023ae
	adds	r5, r5, r7	@040023b0
	subs	r4, r4, r7	@040023b2
	.thumb_func
L_040023b4:
	cmp	r4, r7	@040023b4
	bcs.n	L_040023a2	@040023b6
	movs	r7, #1	@040023b8
	lsls	r7, r7, #12	@040023ba
	b.n	L_040023d0	@040023bc
	.thumb_func
L_040023be:
	ldr	r0, [sp, #0]	@040023be
	movs	r2, r5	@040023c0
	movs	r1, #32	@040023c2
	bl	L_04000302	@040023c4
	movs	r6, r0	@040023c8
	bne.n	L_040023d4	@040023ca
	adds	r5, r5, r7	@040023cc
	subs	r4, r4, r7	@040023ce
	.thumb_func
L_040023d0:
	cmp	r4, r7	@040023d0
	bcs.n	L_040023be	@040023d2
	.thumb_func
L_040023d4:
	ldr	r0, [sp, #0]	@040023d4
	ldr	r0, [r0, #0]	@040023d6
	bl	L_0400275e	@040023d8
	movs	r0, r6	@040023dc
	.thumb_func
L_040023de:
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@040023de
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@040023e0
	movs	r0, r1	@040023e2
	movs	r1, r2	@040023e4
	movs	r2, #0	@040023e6
	sub	sp, #24	@040023e8
	movs	r5, r2	@040023ea
	str	r2, [sp, #20]	@040023ec
	str	r2, [sp, #16]	@040023ee
	str	r2, [sp, #12]	@040023f0
	str	r2, [sp, #8]	@040023f2
	ldr	r2, [sp, #24]	@040023f4
	movs	r3, #1	@040023f6
	ldr	r2, [r2, #12]	@040023f8
	movs	r7, #0	@040023fa
	lsls	r3, r3, #22	@040023fc
	mvns	r7, r7	@040023fe
	cmp	r2, r3	@04002400
	bne.n	L_04002408	@04002402
	ldr	r6, [pc, #420]	@04002404
	b.n	L_04002414	@04002406
	.thumb_func
L_04002408:
	movs	r3, #1	@04002408
	lsls	r3, r3, #23	@0400240a
	cmp	r2, r3	@0400240c
	bne.n	L_04002418	@0400240e
	ldr	r6, [pc, #408]	@04002410
	adds	r6, #63	@04002412
	.thumb_func
L_04002414:
	movs	r4, #21	@04002414
	b.n	L_04002436	@04002416
	.thumb_func
L_04002418:
	movs	r3, #1	@04002418
	lsls	r3, r3, #24	@0400241a
	cmp	r2, r3	@0400241c
	bne.n	L_04002428	@0400241e
	ldr	r6, [pc, #392]	@04002420
	adds	r6, #126	@04002422
	movs	r4, #22	@04002424
	b.n	L_04002436	@04002426
	.thumb_func
L_04002428:
	movs	r3, #1	@04002428
	lsls	r3, r3, #25	@0400242a
	cmp	r2, r3	@0400242c
	bne.n	L_04002462	@0400242e
	ldr	r6, [pc, #376]	@04002430
	adds	r6, #192	@04002432
	movs	r4, #38	@04002434
	.thumb_func
L_04002436:
	movs	r3, r4	@04002436
	movs	r2, r6	@04002438
	bl	L_0400004a	@0400243a
	movs	r1, #0	@0400243e
	b.n	L_04002450	@04002440
	.thumb_func
L_04002442:
	lsls	r2, r1, #1	@04002442
	adds	r2, r2, r1	@04002444
	adds	r5, r2, r6	@04002446
	ldrb	r2, [r5, #2]	@04002448
	cmp	r2, r0	@0400244a
	beq.n	L_04002454	@0400244c
	.inst.n 0x1c49	@ adds	r1, r1, #1	@0400244e
	.thumb_func
L_04002450:
	cmp	r1, r4	@04002450
	bcc.n	L_04002442	@04002452
	.thumb_func
L_04002454:
	cmp	r5, #0	@04002454
	bne.n	L_0400245e	@04002456
	subs	r0, r5, #2	@04002458
	.thumb_func
L_0400245a:
	add	sp, #36	@0400245a
	pop	{r4, r5, r6, r7, pc}	@0400245c
	.thumb_func
L_0400245e:
	cmp	r1, r4	@0400245e
	bne.n	L_04002466	@04002460
	.thumb_func
L_04002462:
	movs	r0, r7	@04002462
	b.n	L_0400245a	@04002464
	.thumb_func
L_04002466:
	movs	r2, #1	@04002466
	movs	r0, #5	@04002468
	str	r2, [sp, #0]	@0400246a
	str	r0, [sp, #20]	@0400246c
	ldr	r0, [sp, #24]	@0400246e
	add	r1, sp, #20	@04002470
	add	r3, sp, #16	@04002472
	bl	L_040000b2	@04002474
	movs	r2, #1	@04002478
	movs	r0, #53	@0400247a
	str	r2, [sp, #0]	@0400247c
	str	r0, [sp, #20]	@0400247e
	ldr	r0, [sp, #24]	@04002480
	add	r1, sp, #20	@04002482
	add	r3, sp, #12	@04002484
	bl	L_040000b2	@04002486
	mov	r3, sp	@0400248a
	ldrb	r1, [r3, #16]	@0400248c
	ldrb	r0, [r5, #1]	@0400248e
	lsrs	r2, r1, #2	@04002490
	lsrs	r0, r0, #2	@04002492
	lsls	r2, r2, #2	@04002494
	lsls	r0, r0, #2	@04002496
	cmp	r2, r0	@04002498
	beq.n	L_040024e4	@0400249a
	lsls	r1, r1, #30	@0400249c
	lsrs	r1, r1, #30	@0400249e
	orrs	r0, r1	@040024a0
	str	r0, [sp, #16]	@040024a2
	ldrb	r0, [r3, #12]	@040024a4
	movs	r1, #190	@040024a6
	ands	r0, r1	@040024a8
	str	r0, [sp, #12]	@040024aa
	ldrb	r0, [r5, #0]	@040024ac
	movs	r1, #65	@040024ae
	ands	r0, r1	@040024b0
	ldrb	r1, [r3, #12]	@040024b2
	orrs	r0, r1	@040024b4
	str	r0, [sp, #12]	@040024b6
	ldrb	r0, [r3, #12]	@040024b8
	ldrb	r1, [r3, #16]	@040024ba
	lsls	r0, r0, #8	@040024bc
	orrs	r0, r1	@040024be
	str	r0, [sp, #8]	@040024c0
	ldr	r0, [sp, #24]	@040024c2
	bl	L_040002d4	@040024c4
	movs	r2, #2	@040024c8
	movs	r0, #1	@040024ca
	str	r2, [sp, #0]	@040024cc
	movs	r2, r0	@040024ce
	str	r0, [sp, #20]	@040024d0
	ldr	r0, [sp, #24]	@040024d2
	add	r1, sp, #20	@040024d4
	add	r3, sp, #8	@040024d6
	bl	L_04000180	@040024d8
	ldr	r0, [sp, #24]	@040024dc
	movs	r1, #100	@040024de
	bl	L_04000296	@040024e0
	.thumb_func
L_040024e4:
	movs	r0, #0	@040024e4
	b.n	L_0400245a	@040024e6
	push	{r0, r1, r2, r3, r4, r5, r6, lr}	@040024e8
	movs	r4, r0	@040024ea
	movs	r0, #0	@040024ec
	str	r0, [sp, #12]	@040024ee
	str	r0, [sp, #8]	@040024f0
	ldr	r2, [r4, #12]	@040024f2
	movs	r3, #1	@040024f4
	lsls	r3, r3, #24	@040024f6
	movs	r1, #5	@040024f8
	movs	r5, #1	@040024fa
	cmp	r2, r3	@040024fc
	bls.n	L_04002564	@040024fe
	movs	r2, #1	@04002500
	str	r1, [sp, #12]	@04002502
	str	r0, [sp, #4]	@04002504
	movs	r0, r4	@04002506
	add	r1, sp, #12	@04002508
	add	r3, sp, #8	@0400250a
	str	r2, [sp, #0]	@0400250c
	bl	L_040000b2	@0400250e
	movs	r0, #53	@04002512
	movs	r2, #1	@04002514
	str	r0, [sp, #12]	@04002516
	movs	r0, r4	@04002518
	add	r1, sp, #12	@0400251a
	add	r3, sp, #4	@0400251c
	str	r2, [sp, #0]	@0400251e
	bl	L_040000b2	@04002520
	movs	r0, r4	@04002524
	bl	L_040002d4	@04002526
	mov	r3, sp	@0400252a
	ldrb	r0, [r3, #8]	@0400252c
	movs	r1, #190	@0400252e
	movs	r2, #1	@04002530
	lsls	r0, r0, #30	@04002532
	lsrs	r0, r0, #30	@04002534
	str	r0, [sp, #8]	@04002536
	ldrb	r0, [r3, #4]	@04002538
	add	r3, sp, #8	@0400253a
	str	r5, [sp, #12]	@0400253c
	ands	r0, r1	@0400253e
	str	r0, [sp, #4]	@04002540
	movs	r0, r4	@04002542
	add	r1, sp, #12	@04002544
	str	r2, [sp, #0]	@04002546
	bl	L_04000180	@04002548
	movs	r1, #100	@0400254c
	movs	r0, r4	@0400254e
	bl	L_04000296	@04002550
	movs	r0, #49	@04002554
	movs	r2, #1	@04002556
	str	r0, [sp, #12]	@04002558
	movs	r0, r4	@0400255a
	add	r1, sp, #12	@0400255c
	add	r3, sp, #4	@0400255e
	str	r2, [sp, #0]	@04002560
	b.n	L_04002590	@04002562
	.thumb_func
L_04002564:
	movs	r2, #1	@04002564
	str	r1, [sp, #12]	@04002566
	movs	r0, r4	@04002568
	add	r1, sp, #12	@0400256a
	add	r3, sp, #8	@0400256c
	str	r2, [sp, #0]	@0400256e
	bl	L_040000b2	@04002570
	mov	r3, sp	@04002574
	ldrb	r0, [r3, #8]	@04002576
	lsls	r0, r0, #30	@04002578
	lsrs	r0, r0, #30	@0400257a
	str	r0, [sp, #8]	@0400257c
	movs	r0, r4	@0400257e
	bl	L_040002d4	@04002580
	movs	r2, #1	@04002584
	movs	r0, r4	@04002586
	add	r1, sp, #12	@04002588
	add	r3, sp, #8	@0400258a
	str	r5, [sp, #12]	@0400258c
	str	r2, [sp, #0]	@0400258e
	.thumb_func
L_04002590:
	bl	L_04000180	@04002590
	movs	r1, #100	@04002594
	movs	r0, r4	@04002596
	bl	L_04000296	@04002598
	movs	r0, #0	@0400259c
	add	sp, #16	@0400259e
	pop	{r4, r5, r6, pc}	@040025a0
	.byte 0x00	@040025a2
	.byte 0x00	@040025a3
	.word 0x042cc074	@040025a4
	.word 0xffffffff	@040025a8
	.word 0x0400578c	@040025ac
	.thumb_func
L_040025b0:
	push	{r1, r2, r3, r4, r5, r6, r7, lr}	@040025b0
	ldrb	r2, [r1, #1]	@040025b2
	movs	r4, #0	@040025b4
	ldr	r7, [pc, #352]	@040025b6
	lsls	r6, r2, #8	@040025b8
	ldrb	r2, [r1, #2]	@040025ba
	movs	r5, r4	@040025bc
	orrs	r6, r2	@040025be
	.thumb_func
L_040025c0:
	movs	r2, #20	@040025c0
	muls	r2, r5	@040025c2
	adds	r2, r2, r7	@040025c4
	ldrh	r3, [r2, #0]	@040025c6
	cmp	r6, r3	@040025c8
	beq.n	L_040025d2	@040025ca
	.inst.n 0x1c6d	@ adds	r5, r5, #1	@040025cc
	cmp	r5, #2	@040025ce
	bcc.n	L_040025c0	@040025d0
	.thumb_func
L_040025d2:
	cmp	r5, #2	@040025d2
	beq.n	L_040025ec	@040025d4
	ldr	r3, [r0, #4]	@040025d6
	cmp	r3, #0	@040025d8
	bne.n	L_040025e0	@040025da
	ldr	r4, [pc, #316]	@040025dc
	b.n	L_040025e8	@040025de
	.thumb_func
L_040025e0:
	cmp	r3, #1	@040025e0
	bne.n	L_040025e8	@040025e2
	ldr	r4, [pc, #308]	@040025e4
	adds	r4, #84	@040025e6
	.thumb_func
L_040025e8:
	cmp	r4, #0	@040025e8
	bne.n	L_040025f0	@040025ea
	.thumb_func
L_040025ec:
	movs	r0, #0	@040025ec
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@040025ee
	.thumb_func
L_040025f0:
	str	r2, [r4, #80]	@040025f0
	str	r0, [r4, #0]	@040025f2
	ldr	r0, [r2, #12]	@040025f4
	movs	r6, #1	@040025f6
	str	r0, [r4, #4]	@040025f8
	ldrb	r0, [r1, #1]	@040025fa
	ldrb	r5, [r1, #0]	@040025fc
	ldrb	r3, [r1, #2]	@040025fe
	lsls	r0, r0, #8	@04002600
	lsls	r1, r5, #16	@04002602
	orrs	r0, r1	@04002604
	orrs	r0, r3	@04002606
	movs	r1, #0	@04002608
	str	r0, [r4, #8]	@0400260a
	strb	r1, [r4, #24]	@0400260c
	strb	r1, [r4, #25]	@0400260e
	ldrb	r0, [r2, #2]	@04002610
	movs	r5, r6	@04002612
	lsls	r5, r0	@04002614
	ldrb	r0, [r2, #16]	@04002616
	cmp	r0, #1	@04002618
	bne.n	L_04002620	@0400261a
	ldr	r0, [pc, #256]	@0400261c
	b.n	L_04002622	@0400261e
	.thumb_func
L_04002620:
	ldr	r0, [pc, #256]	@04002620
	.thumb_func
L_04002622:
	str	r0, [r4, #36]	@04002622
	ldr	r0, [pc, #256]	@04002624
	str	r0, [r4, #40]	@04002626
	ldr	r0, [pc, #256]	@04002628
	str	r0, [r4, #32]	@0400262a
	ldr	r0, [pc, #256]	@0400262c
	str	r0, [r4, #48]	@0400262e
	ldr	r0, [pc, #256]	@04002630
	str	r0, [r4, #44]	@04002632
	ldr	r0, [pc, #256]	@04002634
	str	r0, [r4, #68]	@04002636
	ldr	r0, [pc, #256]	@04002638
	str	r0, [r4, #72]	@0400263a
	ldr	r0, [pc, #256]	@0400263c
	str	r0, [r4, #60]	@0400263e
	ldr	r0, [pc, #256]	@04002640
	str	r5, [r4, #16]	@04002642
	str	r0, [r4, #64]	@04002644
	ldrh	r0, [r2, #4]	@04002646
	muls	r0, r5	@04002648
	str	r0, [r4, #20]	@0400264a
	ldrh	r0, [r2, #4]	@0400264c
	ldrh	r1, [r2, #6]	@0400264e
	muls	r0, r1	@04002650
	ldrh	r1, [r2, #8]	@04002652
	muls	r1, r5	@04002654
	muls	r0, r1	@04002656
	str	r0, [r4, #12]	@04002658
	movs	r0, r4	@0400265a
	bl	L_04000744	@0400265c
	ldr	r0, [r4, #12]	@04002660
	movs	r1, #1	@04002662
	lsls	r1, r1, #24	@04002664
	cmp	r0, r1	@04002666
	bls.n	L_04002680	@04002668
	movs	r0, #183	@0400266a
	movs	r2, #0	@0400266c
	str	r2, [sp, #0]	@0400266e
	str	r0, [sp, #4]	@04002670
	movs	r2, #1	@04002672
	movs	r0, r4	@04002674
	movs	r3, #0	@04002676
	add	r1, sp, #4	@04002678
	bl	L_04000180	@0400267a
	strb	r6, [r4, #25]	@0400267e
	.thumb_func
L_04002680:
	ldr	r0, [r4, #80]	@04002680
	ldrb	r0, [r0, #16]	@04002682
	cmp	r0, #1	@04002684
	bne.n	L_04002690	@04002686
	movs	r0, r4	@04002688
	bl	L_040026a4	@0400268a
	b.n	L_04002696	@0400268e
	.thumb_func
L_04002690:
	movs	r0, r4	@04002690
	bl	L_040021f6	@04002692
	.thumb_func
L_04002696:
	ldr	r0, [r4, #80]	@04002696
	ldrb	r1, [r0, #17]	@04002698
	movs	r0, r4	@0400269a
	bl	L_040000ae	@0400269c
	movs	r0, r4	@040026a0
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@040026a2
	.thumb_func
L_040026a4:
	push	{r1, r2, r3, r4, r5, lr}	@040026a4
	movs	r5, #0	@040026a6
	str	r5, [sp, #8]	@040026a8
	str	r5, [sp, #4]	@040026aa
	ldr	r1, [r0, #80]	@040026ac
	movs	r4, r0	@040026ae
	ldr	r0, [r0, #0]	@040026b0
	ldrb	r1, [r1, #18]	@040026b2
	ldr	r0, [r0, #4]	@040026b4
	ldr	r2, [pc, #144]	@040026b6
	lsls	r0, r0, #24	@040026b8
	lsrs	r0, r0, #24	@040026ba
	cmp	r1, #2	@040026bc
	beq.n	L_04002702	@040026be
	cmp	r1, #4	@040026c0
	beq.n	L_04002706	@040026c2
	cmp	r1, #6	@040026c4
	beq.n	L_0400270e	@040026c6
	cmp	r1, #8	@040026c8
	bne.n	L_040026d6	@040026ca
	movs	r1, #48	@040026cc
	str	r1, [sp, #4]	@040026ce
	movs	r1, #4	@040026d0
	.thumb_func
L_040026d2:
	lsls	r0, r0, #2	@040026d2
	str	r1, [r2, r0]	@040026d4
	.thumb_func
L_040026d6:
	movs	r0, r4	@040026d6
	bl	L_040021f6	@040026d8
	movs	r1, #56	@040026dc
	movs	r0, r4	@040026de
	bl	L_040002aa	@040026e0
	movs	r0, #192	@040026e4
	movs	r2, #1	@040026e6
	str	r0, [sp, #8]	@040026e8
	movs	r0, r4	@040026ea
	add	r1, sp, #8	@040026ec
	add	r3, sp, #4	@040026ee
	str	r2, [sp, #0]	@040026f0
	bl	L_04000180	@040026f2
	movs	r1, #100	@040026f6
	movs	r0, r4	@040026f8
	bl	L_04000296	@040026fa
	movs	r0, r5	@040026fe
	pop	{r1, r2, r3, r4, r5, pc}	@04002700
	.thumb_func
L_04002702:
	movs	r1, #1	@04002702
	b.n	L_040026d2	@04002704
	.thumb_func
L_04002706:
	movs	r1, #16	@04002706
	str	r1, [sp, #4]	@04002708
	movs	r1, #2	@0400270a
	b.n	L_040026d2	@0400270c
	.thumb_func
L_0400270e:
	movs	r1, #32	@0400270e
	str	r1, [sp, #4]	@04002710
	movs	r1, #3	@04002712
	b.n	L_040026d2	@04002714
	.byte 0x00	@04002716
	.byte 0x00	@04002717
	.word 0x040058c0	@04002718
	.word 0x042f4d40	@0400271c
	.word 0x04000897	@04002720
	.word 0x040021c3	@04002724
	.word 0x04002295	@04002728
	.word 0x04000901	@0400272c
	.word 0x04000745	@04002730
	.word 0x040008d7	@04002734
	.word 0x04002199	@04002738
	.word 0x040021d9	@0400273c
	.word 0x040023e1	@04002740
	.word 0x040024e9	@04002744
	.word 0x042cc074	@04002748
	.thumb_func
L_0400274c:
	bx	lr	@0400274c
	.thumb_func
L_0400274e:
	cmp	r0, #0	@0400274e
	beq.n	L_04002758	@04002750
	ldr	r0, [r0, #4]	@04002752
	cmp	r0, #0	@04002754
	beq.n	L_0400275c	@04002756
	.thumb_func
L_04002758:
	movs	r0, #0	@04002758
	mvns	r0, r0	@0400275a
	.thumb_func
L_0400275c:
	bx	lr	@0400275c
	.thumb_func
L_0400275e:
	bx	lr	@0400275e
	.thumb_func
L_04002760:
	ldr	r3, [pc, #236]	@04002760
	lsls	r2, r1, #4	@04002762
	str	r0, [r3, r2]	@04002764
	adds	r0, r2, r3	@04002766
	str	r1, [r0, #4]	@04002768
	movs	r1, #0	@0400276a
	str	r1, [r0, #8]	@0400276c
	str	r1, [r0, #12]	@0400276e
	bx	lr	@04002770
	.thumb_func
L_04002772:
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@04002772
	movs	r7, r1	@04002774
	movs	r6, r2	@04002776
	movs	r5, r3	@04002778
	cmp	r2, #12	@0400277a
	sub	sp, #4	@0400277c
	bls.n	L_04002784	@0400277e
	blx	L_04004b7c	@04002780
	.thumb_func
L_04002784:
	ldr	r0, [sp, #4]	@04002784
	bl	L_040038d0	@04002786
	ldr	r0, [sp, #4]	@0400278a
	bl	L_04003e1a	@0400278c
	movs	r2, #0	@04002790
	ldr	r0, [sp, #4]	@04002792
	movs	r1, r2	@04002794
	movs	r3, r2	@04002796
	bl	L_04003830	@04002798
	movs	r4, #0	@0400279c
	b.n	L_040027d2	@0400279e
	.thumb_func
L_040027a0:
	movs	r1, #24	@040027a0
	muls	r1, r4	@040027a2
	movs	r0, #1	@040027a4
	adds	r1, r1, r7	@040027a6
	strb	r0, [r1, #8]	@040027a8
	movs	r0, #0	@040027aa
	str	r0, [r1, #20]	@040027ac
	ldr	r0, [r1, #12]	@040027ae
	cmp	r0, #0	@040027b0
	bne.n	L_040027be	@040027b2
	ldr	r0, [sp, #4]	@040027b4
	movs	r2, #0	@040027b6
	bl	L_04003d00	@040027b8
	b.n	L_040027d0	@040027bc
	.thumb_func
L_040027be:
	cmp	r0, #1	@040027be
	bne.n	L_040027cc	@040027c0
	ldr	r0, [sp, #4]	@040027c2
	movs	r2, #0	@040027c4
	bl	L_04003d66	@040027c6
	b.n	L_040027d0	@040027ca
	.thumb_func
L_040027cc:
	blx	L_04004b7c	@040027cc
	.thumb_func
L_040027d0:
	.inst.n 0x1c64	@ adds	r4, r4, #1	@040027d0
	.thumb_func
L_040027d2:
	cmp	r4, r6	@040027d2
	bcc.n	L_040027a0	@040027d4
	ldr	r0, [sp, #4]	@040027d6
	movs	r1, #0	@040027d8
	bl	L_04003e38	@040027da
	movs	r4, #0	@040027de
	b.n	L_040027fc	@040027e0
	.thumb_func
L_040027e2:
	movs	r0, #24	@040027e2
	muls	r0, r4	@040027e4
	adds	r0, r0, r7	@040027e6
	ldr	r0, [r0, #12]	@040027e8
	cmp	r0, #1	@040027ea
	bne.n	L_040027fa	@040027ec
	movs	r1, r5	@040027ee
	ldr	r0, [sp, #4]	@040027f0
	.inst.n 0x1d2d	@ adds	r5, r5, #4	@040027f2
	movs	r2, #1	@040027f4
	bl	L_04003dcc	@040027f6
	.thumb_func
L_040027fa:
	.inst.n 0x1c64	@ adds	r4, r4, #1	@040027fa
	.thumb_func
L_040027fc:
	cmp	r4, r6	@040027fc
	bcc.n	L_040027e2	@040027fe
	.thumb_func
L_04002800:
	add	sp, #20	@04002800
	pop	{r4, r5, r6, r7, pc}	@04002802
	.thumb_func
L_04002804:
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@04002804
	sub	sp, #4	@04002806
	ldr	r0, [sp, #4]	@04002808
	movs	r5, r1	@0400280a
	movs	r6, r2	@0400280c
	movs	r4, r3	@0400280e
	bl	L_040038d0	@04002810
	ldr	r0, [sp, #4]	@04002814
	bl	L_04003e1a	@04002816
	ldr	r0, [sp, #4]	@0400281a
	movs	r2, r4	@0400281c
	movs	r1, #1	@0400281e
	movs	r3, #0	@04002820
	bl	L_04003830	@04002822
	movs	r4, #0	@04002826
	movs	r7, #1	@04002828
	b.n	L_0400284a	@0400282a
	.thumb_func
L_0400282c:
	movs	r0, #24	@0400282c
	muls	r0, r4	@0400282e
	adds	r1, r0, r5	@04002830
	cmp	r4, #1	@04002832
	strb	r7, [r1, #8]	@04002834
	bne.n	L_0400283c	@04002836
	str	r7, [r5, #44]	@04002838
	b.n	L_04002840	@0400283a
	.thumb_func
L_0400283c:
	movs	r0, #0	@0400283c
	str	r0, [r1, #20]	@0400283e
	.thumb_func
L_04002840:
	ldr	r0, [sp, #4]	@04002840
	movs	r2, #0	@04002842
	bl	L_04003d00	@04002844
	.inst.n 0x1c64	@ adds	r4, r4, #1	@04002848
	.thumb_func
L_0400284a:
	cmp	r4, r6	@0400284a
	bcc.n	L_0400282c	@0400284c
	b.n	L_04002800	@0400284e
	.word 0x042ff9d8	@04002850
	.arm
	and	r3, r2, #255	@04002854
	orr	r2, r3, r3, lsl #8	@04002858
	orr	r2, r2, r2, lsl #16	@0400285c
	b	L_04004b84	@04002860
	orrs	ip, r0, r1	@04002864
	bmi	L_040029a0	@04002868
	rsbs	ip, r1, r0, lsr #1	@0400286c
	bcc	L_04002988	@04002870
	mov	r2, #0	@04002874
	rsbs	ip, r1, r0, lsr #4	@04002878
	bcc	L_04002954	@0400287c
	rsbs	ip, r1, r0, lsr #8	@04002880
	bcc	L_04002924	@04002884
	rsbs	ip, r1, r0, lsr #12	@04002888
	bcc	L_040028f0	@0400288c
	rsbs	ip, r1, r0, lsr #16	@04002890
	bcc	L_040028c0	@04002894
L_04002898:
	lsl	r1, r1, #8	@04002898
	rsbs	ip, r1, r0, lsr #16	@0400289c
	orr	r2, r2, #-16777216	@040028a0
	orrcs	r2, r2, #16711680	@040028a4
	lslcs	r1, r1, #8	@040028a8
	rsbs	ip, r1, r0, lsr #12	@040028ac
	bcc	L_040028f0	@040028b0
	rsbs	ip, r1, #0	@040028b4
	bcs	L_04002a7c	@040028b8
L_040028bc:
	lsrcs	r1, r1, #8	@040028bc
L_040028c0:
	rsbs	ip, r1, r0, lsr #15	@040028c0
	subcs	r0, r0, r1, lsl #15	@040028c4
	adc	r2, r2, r2	@040028c8
	rsbs	ip, r1, r0, lsr #14	@040028cc
	subcs	r0, r0, r1, lsl #14	@040028d0
	adc	r2, r2, r2	@040028d4
	rsbs	ip, r1, r0, lsr #13	@040028d8
	subcs	r0, r0, r1, lsl #13	@040028dc
	adc	r2, r2, r2	@040028e0
	rsbs	ip, r1, r0, lsr #12	@040028e4
	subcs	r0, r0, r1, lsl #12	@040028e8
	adc	r2, r2, r2	@040028ec
L_040028f0:
	rsbs	ip, r1, r0, lsr #11	@040028f0
	subcs	r0, r0, r1, lsl #11	@040028f4
	adc	r2, r2, r2	@040028f8
	rsbs	ip, r1, r0, lsr #10	@040028fc
	subcs	r0, r0, r1, lsl #10	@04002900
	adc	r2, r2, r2	@04002904
	rsbs	ip, r1, r0, lsr #9	@04002908
	subcs	r0, r0, r1, lsl #9	@0400290c
	adc	r2, r2, r2	@04002910
	rsbs	ip, r1, r0, lsr #8	@04002914
	subcs	r0, r0, r1, lsl #8	@04002918
	adcs	r2, r2, r2	@0400291c
	bcs	L_040028bc	@04002920
L_04002924:
	rsbs	ip, r1, r0, lsr #7	@04002924
	subcs	r0, r0, r1, lsl #7	@04002928
	adc	r2, r2, r2	@0400292c
	rsbs	ip, r1, r0, lsr #6	@04002930
	subcs	r0, r0, r1, lsl #6	@04002934
	adc	r2, r2, r2	@04002938
	rsbs	ip, r1, r0, lsr #5	@0400293c
	subcs	r0, r0, r1, lsl #5	@04002940
	adc	r2, r2, r2	@04002944
	rsbs	ip, r1, r0, lsr #4	@04002948
	subcs	r0, r0, r1, lsl #4	@0400294c
	adc	r2, r2, r2	@04002950
L_04002954:
	rsbs	ip, r1, r0, lsr #3	@04002954
	subcs	r0, r0, r1, lsl #3	@04002958
	adc	r2, r2, r2	@0400295c
	rsbs	ip, r1, r0, lsr #2	@04002960
	subcs	r0, r0, r1, lsl #2	@04002964
	adcs	r2, r2, r2	@04002968
	rsbs	ip, r1, r0, lsr #1	@0400296c
	subcs	r0, r0, r1, lsl #1	@04002970
	adc	r2, r2, r2	@04002974
	subs	r1, r0, r1	@04002978
	movcc	r1, r0	@0400297c
	adc	r0, r2, r2	@04002980
	bx	lr	@04002984
L_04002988:
	subs	r1, r0, r1	@04002988
	movcs	r0, #1	@0400298c
	bxcs	lr	@04002990
	mov	r1, r0	@04002994
	mov	r0, #0	@04002998
	bx	lr	@0400299c
L_040029a0:
	ands	r2, r1, #-2147483648	@040029a0
	rsbmi	r1, r1, #0	@040029a4
	eors	r3, r2, r0, asr #32	@040029a8
	rsbcs	r0, r0, #0	@040029ac
	rsbs	ip, r1, r0, lsr #4	@040029b0
	bcc	L_04002a30	@040029b4
	rsbs	ip, r1, r0, lsr #8	@040029b8
	bcc	L_04002a00	@040029bc
	lsl	r1, r1, #6	@040029c0
	rsbs	ip, r1, r0, lsr #8	@040029c4
	orr	r2, r2, #-67108864	@040029c8
	bcc	L_04002a00	@040029cc
	lsl	r1, r1, #6	@040029d0
	rsbs	ip, r1, r0, lsr #8	@040029d4
	orr	r2, r2, #66060288	@040029d8
	bcc	L_04002a00	@040029dc
	lsl	r1, r1, #6	@040029e0
	rsbs	ip, r1, r0, lsr #8	@040029e4
	orr	r2, r2, #1032192	@040029e8
	lslcs	r1, r1, #6	@040029ec
	orrcs	r2, r2, #16128	@040029f0
	rsbs	ip, r1, #0	@040029f4
	bcs	L_04002a74	@040029f8
L_040029fc:
	lsrcs	r1, r1, #6	@040029fc
L_04002a00:
	rsbs	ip, r1, r0, lsr #7	@04002a00
	subcs	r0, r0, r1, lsl #7	@04002a04
	adc	r2, r2, r2	@04002a08
	rsbs	ip, r1, r0, lsr #6	@04002a0c
	subcs	r0, r0, r1, lsl #6	@04002a10
	adc	r2, r2, r2	@04002a14
	rsbs	ip, r1, r0, lsr #5	@04002a18
	subcs	r0, r0, r1, lsl #5	@04002a1c
	adc	r2, r2, r2	@04002a20
	rsbs	ip, r1, r0, lsr #4	@04002a24
	subcs	r0, r0, r1, lsl #4	@04002a28
	adc	r2, r2, r2	@04002a2c
L_04002a30:
	rsbs	ip, r1, r0, lsr #3	@04002a30
	subcs	r0, r0, r1, lsl #3	@04002a34
	adc	r2, r2, r2	@04002a38
	rsbs	ip, r1, r0, lsr #2	@04002a3c
	subcs	r0, r0, r1, lsl #2	@04002a40
	adcs	r2, r2, r2	@04002a44
	bcs	L_040029fc	@04002a48
	rsbs	ip, r1, r0, lsr #1	@04002a4c
	subcs	r0, r0, r1, lsl #1	@04002a50
	adc	r2, r2, r2	@04002a54
	subs	r1, r0, r1	@04002a58
	movcc	r1, r0	@04002a5c
	adc	r0, r2, r2	@04002a60
	asrs	r3, r3, #31	@04002a64
	rsbmi	r0, r0, #0	@04002a68
	rsbcs	r1, r1, #0	@04002a6c
	bx	lr	@04002a70
L_04002a74:
	asrs	r3, r3, #31	@04002a74
	rsbmi	r0, r0, #0	@04002a78
L_04002a7c:
	push	{r0, lr}	@04002a7c
	mov	r0, #0	@04002a80
	bl	L_04004b8c	@04002a84
	pop	{r1, lr}	@04002a88
	bx	lr	@04002a8c
	mov	r3, #0	@04002a90
	b	L_04004b94	@04002a94
	mov	r2, r1	@04002a98
	umull	r0, r1, r2, r0	@04002a9c
	bx	lr	@04002aa0
	mov	r2, r1	@04002aa4
	smull	r0, r1, r2, r0	@04002aa8
	bx	lr	@04002aac
	umlal	r0, r1, r2, r3	@04002ab0
	bx	lr	@04002ab4
	smlal	r0, r1, r2, r3	@04002ab8
	bx	lr	@04002abc
L_04002ac0:
	ldrb	ip, [lr, #-1]	@04002ac0
	cmp	r3, ip	@04002ac4
	ldrbcc	r3, [lr, r3]	@04002ac8
	ldrbcs	r3, [lr, ip]	@04002acc
	add	ip, lr, r3, lsl #1	@04002ad0
	bx	ip	@04002ad4
L_04002ad8:
	rsbs	ip, r1, r0, lsr #4	@04002ad8
	mov	r2, #0	@04002adc
	bcc	L_04002954	@04002ae0
	rsbs	ip, r1, r0, lsr #8	@04002ae4
	bcc	L_04002924	@04002ae8
	rsbs	ip, r1, r0, lsr #12	@04002aec
	bcc	L_040028f0	@04002af0
	rsbs	ip, r1, r0, lsr #16	@04002af4
	bcc	L_040028c0	@04002af8
	b	L_04002898	@04002afc
	.thumb
	ldr	r0, [pc, #1020]	@04002b00
	ldrb	r0, [r0, #1]	@04002b02
	bx	lr	@04002b04
	push	{r4, lr}	@04002b06
	ldr	r4, [pc, #1012]	@04002b08
	ldr	r0, [r4, #96]	@04002b0a
	cmp	r0, #0	@04002b0c
	bne.n	L_04002b14	@04002b0e
	blx	L_04004b7c	@04002b10
	.thumb_func
L_04002b14:
	ldr	r0, [r4, #96]	@04002b14
	ldr	r0, [r0, #0]	@04002b16
	blx	r0	@04002b18
	ldr	r0, [r4, #96]	@04002b1a
	ldr	r1, [r4, #12]	@04002b1c
	ldr	r2, [r0, #56]	@04002b1e
	ldr	r0, [r4, #16]	@04002b20
	blx	r2	@04002b22
	movs	r1, #1	@04002b24
	add	r0, pc, #988	@04002b26
	blx	L_04004b9c	@04002b28
	str	r0, [r4, #8]	@04002b2c
	movs	r0, #1	@04002b2e
	pop	{r4, pc}	@04002b30
	ldr	r3, [pc, #972]	@04002b32
	push	{r4, lr}	@04002b34
	ldr	r4, [r3, #40]	@04002b36
	str	r4, [r0, #0]	@04002b38
	ldr	r0, [r3, #44]	@04002b3a
	strh	r0, [r1, #0]	@04002b3c
	ldr	r0, [r3, #48]	@04002b3e
	strh	r0, [r2, #0]	@04002b40
	pop	{r4, pc}	@04002b42
	push	{r4, r5, r6, lr}	@04002b44
	ldr	r5, [pc, #952]	@04002b46
	movs	r4, r0	@04002b48
	ldr	r0, [r5, #28]	@04002b4a
	cmp	r4, r0	@04002b4c
	bcc.n	L_04002b56	@04002b4e
	ldr	r1, [r5, #32]	@04002b50
	cmp	r4, r1	@04002b52
	bls.n	L_04002b8a	@04002b54
	.thumb_func
L_04002b56:
	ldr	r1, [r5, #56]	@04002b56
	cmp	r4, r1	@04002b58
	bcc.n	L_04002b62	@04002b5a
	ldr	r1, [r5, #60]	@04002b5c
	cmp	r4, r1	@04002b5e
	bls.n	L_04002b8a	@04002b60
	.thumb_func
L_04002b62:
	ldr	r1, [r5, #64]	@04002b62
	cmp	r4, r1	@04002b64
	bcc.n	L_04002b70	@04002b66
	ldr	r2, [r5, #40]	@04002b68
	adds	r1, r1, r2	@04002b6a
	cmp	r1, r4	@04002b6c
	bcs.n	L_04002b8a	@04002b6e
	.thumb_func
L_04002b70:
	ldr	r1, [r5, #80]	@04002b70
	cmp	r4, r1	@04002b72
	bcc.n	L_04002b7e	@04002b74
	ldr	r2, [r5, #84]	@04002b76
	adds	r1, r1, r2	@04002b78
	cmp	r1, r4	@04002b7a
	bcs.n	L_04002b8a	@04002b7c
	.thumb_func
L_04002b7e:
	ldr	r1, [r5, #88]	@04002b7e
	cmp	r4, r1	@04002b80
	bcc.n	L_04002ba2	@04002b82
	ldr	r1, [r5, #92]	@04002b84
	cmp	r4, r1	@04002b86
	bhi.n	L_04002ba2	@04002b88
	.thumb_func
L_04002b8a:
	cmp	r4, r0	@04002b8a
	bcs.n	L_04002b92	@04002b8c
	blx	L_04004b7c	@04002b8e
	.thumb_func
L_04002b92:
	ldr	r0, [r5, #28]	@04002b92
	ldr	r1, [r5, #40]	@04002b94
	subs	r0, r4, r0	@04002b96
	blx	L_04002ad8	@04002b98
	lsls	r0, r0, #16	@04002b9c
	lsrs	r0, r0, #16	@04002b9e
	pop	{r4, r5, r6, pc}	@04002ba0
	.thumb_func
L_04002ba2:
	ldr	r0, [pc, #892]	@04002ba2
	pop	{r4, r5, r6, pc}	@04002ba4
	ldr	r2, [pc, #856]	@04002ba6
	movs	r1, r0	@04002ba8
	ldr	r3, [r2, #44]	@04002baa
	movs	r0, #0	@04002bac
	mvns	r0, r0	@04002bae
	cmp	r1, r3	@04002bb0
	bcs.n	L_04002bbc	@04002bb2
	ldr	r0, [r2, #40]	@04002bb4
	ldr	r2, [r2, #28]	@04002bb6
	muls	r1, r0	@04002bb8
	adds	r0, r1, r2	@04002bba
	.thumb_func
L_04002bbc:
	bx	lr	@04002bbc
	push	{r3, r4, r5, r6, r7, lr}	@04002bbe
	movs	r4, r0	@04002bc0
	ldr	r0, [pc, #864]	@04002bc2
	ldr	r7, [pc, #824]	@04002bc4
	adds	r0, r4, r0	@04002bc6
	lsls	r6, r0, #16	@04002bc8
	ldr	r0, [r7, #28]	@04002bca
	movs	r5, r1	@04002bcc
	lsrs	r6, r6, #16	@04002bce
	cmp	r4, r0	@04002bd0
	bcc.n	L_04002bda	@04002bd2
	ldr	r0, [r7, #32]	@04002bd4
	cmp	r4, r0	@04002bd6
	bls.n	L_04002c12	@04002bd8
	.thumb_func
L_04002bda:
	ldr	r0, [r7, #56]	@04002bda
	cmp	r4, r0	@04002bdc
	bcc.n	L_04002be6	@04002bde
	ldr	r0, [r7, #60]	@04002be0
	cmp	r4, r0	@04002be2
	bls.n	L_04002c12	@04002be4
	.thumb_func
L_04002be6:
	ldr	r0, [r7, #64]	@04002be6
	cmp	r4, r0	@04002be8
	bcc.n	L_04002bf4	@04002bea
	ldr	r1, [r7, #40]	@04002bec
	adds	r0, r0, r1	@04002bee
	cmp	r0, r4	@04002bf0
	bcs.n	L_04002c12	@04002bf2
	.thumb_func
L_04002bf4:
	ldr	r0, [r7, #80]	@04002bf4
	cmp	r4, r0	@04002bf6
	bcc.n	L_04002c02	@04002bf8
	ldr	r1, [r7, #84]	@04002bfa
	adds	r0, r0, r1	@04002bfc
	cmp	r0, r4	@04002bfe
	bcs.n	L_04002c12	@04002c00
	.thumb_func
L_04002c02:
	ldr	r0, [r7, #88]	@04002c02
	cmp	r4, r0	@04002c04
	bcc.n	L_04002c0e	@04002c06
	ldr	r0, [r7, #92]	@04002c08
	cmp	r4, r0	@04002c0a
	bls.n	L_04002c12	@04002c0c
	.thumb_func
L_04002c0e:
	blx	L_04004b7c	@04002c0e
	.thumb_func
L_04002c12:
	ldr	r1, [r7, #28]	@04002c12
	adds	r0, r4, r5	@04002c14
	cmp	r0, r1	@04002c16
	bcc.n	L_04002c20	@04002c18
	ldr	r1, [r7, #32]	@04002c1a
	cmp	r0, r1	@04002c1c
	bls.n	L_04002c58	@04002c1e
	.thumb_func
L_04002c20:
	ldr	r1, [r7, #56]	@04002c20
	cmp	r0, r1	@04002c22
	bcc.n	L_04002c2c	@04002c24
	ldr	r1, [r7, #60]	@04002c26
	cmp	r0, r1	@04002c28
	bls.n	L_04002c58	@04002c2a
	.thumb_func
L_04002c2c:
	ldr	r1, [r7, #64]	@04002c2c
	cmp	r0, r1	@04002c2e
	bcc.n	L_04002c3a	@04002c30
	ldr	r2, [r7, #40]	@04002c32
	adds	r1, r1, r2	@04002c34
	cmp	r0, r1	@04002c36
	bls.n	L_04002c58	@04002c38
	.thumb_func
L_04002c3a:
	ldr	r1, [r7, #80]	@04002c3a
	cmp	r0, r1	@04002c3c
	bcc.n	L_04002c48	@04002c3e
	ldr	r2, [r7, #84]	@04002c40
	adds	r1, r1, r2	@04002c42
	cmp	r0, r1	@04002c44
	bls.n	L_04002c58	@04002c46
	.thumb_func
L_04002c48:
	ldr	r1, [r7, #88]	@04002c48
	cmp	r0, r1	@04002c4a
	bcc.n	L_04002c54	@04002c4c
	ldr	r1, [r7, #92]	@04002c4e
	cmp	r0, r1	@04002c50
	bls.n	L_04002c58	@04002c52
	.thumb_func
L_04002c54:
	blx	L_04004b7c	@04002c54
	.thumb_func
L_04002c58:
	ldr	r0, [r7, #96]	@04002c58
	cmp	r0, #0	@04002c5a
	bne.n	L_04002c62	@04002c5c
	blx	L_04004b7c	@04002c5e
	.thumb_func
L_04002c62:
	ldr	r0, [r7, #96]	@04002c62
	ldr	r0, [r0, #44]	@04002c64
	blx	r0	@04002c66
	ldr	r0, [r7, #96]	@04002c68
	ldr	r0, [r0, #60]	@04002c6a
	cmp	r0, #0	@04002c6c
	beq.n	L_04002cbc	@04002c6e
	b.n	L_04002c98	@04002c70
	.thumb_func
L_04002c72:
	ldr	r0, [r7, #96]	@04002c72
	ldr	r1, [r0, #60]	@04002c74
	movs	r0, r4	@04002c76
	blx	r1	@04002c78
	ldrh	r0, [r0, #0]	@04002c7a
	.inst.n 0x1ca4	@ adds	r4, r4, #2	@04002c7c
	adds	r0, r0, r6	@04002c7e
	lsls	r6, r0, #16	@04002c80
	lsrs	r6, r6, #16	@04002c82
	cmp	r5, #0	@04002c84
	beq.n	L_04002c98	@04002c86
	lsls	r0, r5, #23	@04002c88
	bne.n	L_04002c98	@04002c8a
	ldr	r0, [r7, #96]	@04002c8c
	ldr	r0, [r0, #48]	@04002c8e
	blx	r0	@04002c90
	ldr	r0, [r7, #96]	@04002c92
	ldr	r0, [r0, #44]	@04002c94
	blx	r0	@04002c96
	.thumb_func
L_04002c98:
	.inst.n 0x1e6d	@ subs	r5, r5, #1	@04002c98
	bcs.n	L_04002c72	@04002c9a
	b.n	L_04002cc0	@04002c9c
	.thumb_func
L_04002c9e:
	ldrh	r0, [r4, #0]	@04002c9e
	.inst.n 0x1ca4	@ adds	r4, r4, #2	@04002ca0
	adds	r0, r0, r6	@04002ca2
	lsls	r6, r0, #16	@04002ca4
	lsrs	r6, r6, #16	@04002ca6
	cmp	r5, #0	@04002ca8
	beq.n	L_04002cbc	@04002caa
	lsls	r0, r5, #23	@04002cac
	bne.n	L_04002cbc	@04002cae
	ldr	r0, [r7, #96]	@04002cb0
	ldr	r0, [r0, #48]	@04002cb2
	blx	r0	@04002cb4
	ldr	r0, [r7, #96]	@04002cb6
	ldr	r0, [r0, #44]	@04002cb8
	blx	r0	@04002cba
	.thumb_func
L_04002cbc:
	.inst.n 0x1e6d	@ subs	r5, r5, #1	@04002cbc
	bcs.n	L_04002c9e	@04002cbe
	.thumb_func
L_04002cc0:
	ldr	r0, [r7, #96]	@04002cc0
	ldr	r0, [r0, #48]	@04002cc2
	blx	r0	@04002cc4
	movs	r0, r6	@04002cc6
	pop	{r3, r4, r5, r6, r7, pc}	@04002cc8
	push	{r3, r4, r5, r6, r7, lr}	@04002cca
	ldr	r7, [pc, #560]	@04002ccc
	movs	r4, r0	@04002cce
	ldr	r0, [r7, #28]	@04002cd0
	movs	r5, r1	@04002cd2
	cmp	r4, r0	@04002cd4
	bcc.n	L_04002cde	@04002cd6
	ldr	r0, [r7, #32]	@04002cd8
	cmp	r4, r0	@04002cda
	bls.n	L_04002d16	@04002cdc
	.thumb_func
L_04002cde:
	ldr	r0, [r7, #56]	@04002cde
	cmp	r4, r0	@04002ce0
	bcc.n	L_04002cea	@04002ce2
	ldr	r0, [r7, #60]	@04002ce4
	cmp	r4, r0	@04002ce6
	bls.n	L_04002d16	@04002ce8
	.thumb_func
L_04002cea:
	ldr	r0, [r7, #64]	@04002cea
	cmp	r4, r0	@04002cec
	bcc.n	L_04002cf8	@04002cee
	ldr	r1, [r7, #40]	@04002cf0
	adds	r0, r0, r1	@04002cf2
	cmp	r0, r4	@04002cf4
	bcs.n	L_04002d16	@04002cf6
	.thumb_func
L_04002cf8:
	ldr	r0, [r7, #80]	@04002cf8
	cmp	r4, r0	@04002cfa
	bcc.n	L_04002d06	@04002cfc
	ldr	r1, [r7, #84]	@04002cfe
	adds	r0, r0, r1	@04002d00
	cmp	r0, r4	@04002d02
	bcs.n	L_04002d16	@04002d04
	.thumb_func
L_04002d06:
	ldr	r0, [r7, #88]	@04002d06
	cmp	r4, r0	@04002d08
	bcc.n	L_04002d12	@04002d0a
	ldr	r0, [r7, #92]	@04002d0c
	cmp	r4, r0	@04002d0e
	bls.n	L_04002d16	@04002d10
	.thumb_func
L_04002d12:
	blx	L_04004b7c	@04002d12
	.thumb_func
L_04002d16:
	ldr	r0, [r7, #28]	@04002d16
	cmp	r5, r0	@04002d18
	bcc.n	L_04002d22	@04002d1a
	ldr	r0, [r7, #32]	@04002d1c
	cmp	r5, r0	@04002d1e
	bls.n	L_04002d5a	@04002d20
	.thumb_func
L_04002d22:
	ldr	r0, [r7, #56]	@04002d22
	cmp	r5, r0	@04002d24
	bcc.n	L_04002d2e	@04002d26
	ldr	r0, [r7, #60]	@04002d28
	cmp	r5, r0	@04002d2a
	bls.n	L_04002d5a	@04002d2c
	.thumb_func
L_04002d2e:
	ldr	r0, [r7, #64]	@04002d2e
	cmp	r5, r0	@04002d30
	bcc.n	L_04002d3c	@04002d32
	ldr	r1, [r7, #40]	@04002d34
	adds	r0, r0, r1	@04002d36
	cmp	r0, r5	@04002d38
	bcs.n	L_04002d5a	@04002d3a
	.thumb_func
L_04002d3c:
	ldr	r0, [r7, #80]	@04002d3c
	cmp	r5, r0	@04002d3e
	bcc.n	L_04002d4a	@04002d40
	ldr	r1, [r7, #84]	@04002d42
	adds	r0, r0, r1	@04002d44
	cmp	r0, r5	@04002d46
	bcs.n	L_04002d5a	@04002d48
	.thumb_func
L_04002d4a:
	ldr	r0, [r7, #88]	@04002d4a
	cmp	r5, r0	@04002d4c
	bcc.n	L_04002d56	@04002d4e
	ldr	r0, [r7, #92]	@04002d50
	cmp	r5, r0	@04002d52
	bls.n	L_04002d5a	@04002d54
	.thumb_func
L_04002d56:
	blx	L_04004b7c	@04002d56
	.thumb_func
L_04002d5a:
	ldr	r0, [r7, #96]	@04002d5a
	cmp	r0, #0	@04002d5c
	bne.n	L_04002d64	@04002d5e
	blx	L_04004b7c	@04002d60
	.thumb_func
L_04002d64:
	lsls	r0, r4, #31	@04002d64
	beq.n	L_04002d6c	@04002d66
	blx	L_04004b7c	@04002d68
	.thumb_func
L_04002d6c:
	ldr	r0, [r7, #96]	@04002d6c
	ldr	r0, [r0, #44]	@04002d6e
	blx	r0	@04002d70
	ldr	r0, [r7, #96]	@04002d72
	ldr	r6, [pc, #424]	@04002d74
	ldr	r0, [r0, #60]	@04002d76
	cmp	r0, #0	@04002d78
	beq.n	L_04002dbc	@04002d7a
	b.n	L_04002d9e	@04002d7c
	.thumb_func
L_04002d7e:
	ldr	r0, [r7, #96]	@04002d7e
	ldr	r1, [r0, #60]	@04002d80
	movs	r0, r4	@04002d82
	blx	r1	@04002d84
	ldrh	r0, [r0, #0]	@04002d86
	cmp	r6, r0	@04002d88
	bne.n	L_04002dc0	@04002d8a
	.inst.n 0x1ca4	@ adds	r4, r4, #2	@04002d8c
	lsls	r0, r4, #23	@04002d8e
	bne.n	L_04002d9e	@04002d90
	ldr	r0, [r7, #96]	@04002d92
	ldr	r0, [r0, #48]	@04002d94
	blx	r0	@04002d96
	ldr	r0, [r7, #96]	@04002d98
	ldr	r0, [r0, #44]	@04002d9a
	blx	r0	@04002d9c
	.thumb_func
L_04002d9e:
	cmp	r4, r5	@04002d9e
	bcc.n	L_04002d7e	@04002da0
	b.n	L_04002dc0	@04002da2
	.thumb_func
L_04002da4:
	ldrh	r0, [r4, #0]	@04002da4
	cmp	r6, r0	@04002da6
	bne.n	L_04002dc0	@04002da8
	.inst.n 0x1ca4	@ adds	r4, r4, #2	@04002daa
	lsls	r0, r4, #23	@04002dac
	bne.n	L_04002dbc	@04002dae
	ldr	r0, [r7, #96]	@04002db0
	ldr	r0, [r0, #48]	@04002db2
	blx	r0	@04002db4
	ldr	r0, [r7, #96]	@04002db6
	ldr	r0, [r0, #44]	@04002db8
	blx	r0	@04002dba
	.thumb_func
L_04002dbc:
	cmp	r4, r5	@04002dbc
	bcc.n	L_04002da4	@04002dbe
	.thumb_func
L_04002dc0:
	ldr	r0, [r7, #96]	@04002dc0
	ldr	r0, [r0, #48]	@04002dc2
	blx	r0	@04002dc4
	movs	r0, #1	@04002dc6
	cmp	r4, r5	@04002dc8
	bcs.n	L_04002dce	@04002dca
	movs	r0, #0	@04002dcc
	.thumb_func
L_04002dce:
	pop	{r3, r4, r5, r6, r7, pc}	@04002dce
	push	{r3, r4, r5, r6, r7, lr}	@04002dd0
	ldr	r7, [pc, #300]	@04002dd2
	movs	r4, r0	@04002dd4
	ldr	r0, [r7, #28]	@04002dd6
	movs	r5, r1	@04002dd8
	movs	r6, r2	@04002dda
	cmp	r4, r0	@04002ddc
	bcc.n	L_04002de6	@04002dde
	ldr	r0, [r7, #32]	@04002de0
	cmp	r4, r0	@04002de2
	bls.n	L_04002e1e	@04002de4
	.thumb_func
L_04002de6:
	ldr	r0, [r7, #56]	@04002de6
	cmp	r4, r0	@04002de8
	bcc.n	L_04002df2	@04002dea
	ldr	r0, [r7, #60]	@04002dec
	cmp	r4, r0	@04002dee
	bls.n	L_04002e1e	@04002df0
	.thumb_func
L_04002df2:
	ldr	r0, [r7, #64]	@04002df2
	cmp	r4, r0	@04002df4
	bcc.n	L_04002e00	@04002df6
	ldr	r1, [r7, #40]	@04002df8
	adds	r0, r0, r1	@04002dfa
	cmp	r0, r4	@04002dfc
	bcs.n	L_04002e1e	@04002dfe
	.thumb_func
L_04002e00:
	ldr	r0, [r7, #80]	@04002e00
	cmp	r4, r0	@04002e02
	bcc.n	L_04002e0e	@04002e04
	ldr	r1, [r7, #84]	@04002e06
	adds	r0, r0, r1	@04002e08
	cmp	r0, r4	@04002e0a
	bcs.n	L_04002e1e	@04002e0c
	.thumb_func
L_04002e0e:
	ldr	r0, [r7, #88]	@04002e0e
	cmp	r4, r0	@04002e10
	bcc.n	L_04002e1a	@04002e12
	ldr	r0, [r7, #92]	@04002e14
	cmp	r4, r0	@04002e16
	bls.n	L_04002e1e	@04002e18
	.thumb_func
L_04002e1a:
	blx	L_04004b7c	@04002e1a
	.thumb_func
L_04002e1e:
	ldr	r1, [r7, #28]	@04002e1e
	lsls	r0, r6, #1	@04002e20
	adds	r0, r0, r4	@04002e22
	cmp	r0, r1	@04002e24
	bcc.n	L_04002e2e	@04002e26
	ldr	r1, [r7, #32]	@04002e28
	cmp	r0, r1	@04002e2a
	bls.n	L_04002e66	@04002e2c
	.thumb_func
L_04002e2e:
	ldr	r1, [r7, #56]	@04002e2e
	cmp	r0, r1	@04002e30
	bcc.n	L_04002e3a	@04002e32
	ldr	r1, [r7, #60]	@04002e34
	cmp	r0, r1	@04002e36
	bls.n	L_04002e66	@04002e38
	.thumb_func
L_04002e3a:
	ldr	r1, [r7, #64]	@04002e3a
	cmp	r0, r1	@04002e3c
	bcc.n	L_04002e48	@04002e3e
	ldr	r2, [r7, #40]	@04002e40
	adds	r1, r1, r2	@04002e42
	cmp	r0, r1	@04002e44
	bls.n	L_04002e66	@04002e46
	.thumb_func
L_04002e48:
	ldr	r1, [r7, #80]	@04002e48
	cmp	r0, r1	@04002e4a
	bcc.n	L_04002e56	@04002e4c
	ldr	r2, [r7, #84]	@04002e4e
	adds	r1, r1, r2	@04002e50
	cmp	r0, r1	@04002e52
	bls.n	L_04002e66	@04002e54
	.thumb_func
L_04002e56:
	ldr	r1, [r7, #88]	@04002e56
	cmp	r0, r1	@04002e58
	bcc.n	L_04002e62	@04002e5a
	ldr	r1, [r7, #92]	@04002e5c
	cmp	r0, r1	@04002e5e
	bls.n	L_04002e66	@04002e60
	.thumb_func
L_04002e62:
	blx	L_04004b7c	@04002e62
	.thumb_func
L_04002e66:
	lsls	r0, r4, #31	@04002e66
	beq.n	L_04002e6e	@04002e68
	blx	L_04004b7c	@04002e6a
	.thumb_func
L_04002e6e:
	ldr	r0, [r7, #96]	@04002e6e
	cmp	r0, #0	@04002e70
	bne.n	L_04002e78	@04002e72
	blx	L_04004b7c	@04002e74
	.thumb_func
L_04002e78:
	ldr	r0, [r7, #96]	@04002e78
	ldr	r0, [r0, #44]	@04002e7a
	blx	r0	@04002e7c
	b.n	L_04002eae	@04002e7e
	.thumb_func
L_04002e80:
	ldr	r0, [r7, #96]	@04002e80
	ldr	r1, [r0, #60]	@04002e82
	cmp	r1, #0	@04002e84
	beq.n	L_04002e94	@04002e86
	movs	r0, r4	@04002e88
	blx	r1	@04002e8a
	ldrh	r0, [r0, #0]	@04002e8c
	strh	r0, [r5, #0]	@04002e8e
	.inst.n 0x1cad	@ adds	r5, r5, #2	@04002e90
	b.n	L_04002e9c	@04002e92
	.thumb_func
L_04002e94:
	ldrh	r0, [r4, #0]	@04002e94
	adds	r1, r5, #2	@04002e96
	strh	r0, [r5, #0]	@04002e98
	movs	r5, r1	@04002e9a
	.thumb_func
L_04002e9c:
	.inst.n 0x1ca4	@ adds	r4, r4, #2	@04002e9c
	cmp	r6, #0	@04002e9e
	beq.n	L_04002eae	@04002ea0
	lsls	r0, r6, #23	@04002ea2
	bne.n	L_04002eae	@04002ea4
	ldr	r0, [r7, #96]	@04002ea6
	ldr	r0, [r0, #48]	@04002ea8
	blx	r0	@04002eaa
	b.n	L_04002e78	@04002eac
	.thumb_func
L_04002eae:
	.inst.n 0x1e76	@ subs	r6, r6, #1	@04002eae
	bcs.n	L_04002e80	@04002eb0
	ldr	r0, [r7, #96]	@04002eb2
	ldr	r0, [r0, #48]	@04002eb4
	blx	r0	@04002eb6
	pop	{r3, r4, r5, r6, r7, pc}	@04002eb8
	push	{r4, r5, r6, lr}	@04002eba
	ldr	r5, [pc, #64]	@04002ebc
	movs	r4, r0	@04002ebe
	ldr	r0, [r5, #28]	@04002ec0
	cmp	r4, r0	@04002ec2
	bcc.n	L_04002ecc	@04002ec4
	ldr	r0, [r5, #32]	@04002ec6
	cmp	r4, r0	@04002ec8
	bls.n	L_04002f2e	@04002eca
	.thumb_func
L_04002ecc:
	ldr	r0, [r5, #56]	@04002ecc
	cmp	r4, r0	@04002ece
	bcc.n	L_04002ed8	@04002ed0
	ldr	r0, [r5, #60]	@04002ed2
	cmp	r4, r0	@04002ed4
	bls.n	L_04002f2e	@04002ed6
	.thumb_func
L_04002ed8:
	ldr	r0, [r5, #64]	@04002ed8
	cmp	r4, r0	@04002eda
	bcc.n	L_04002ee6	@04002edc
	ldr	r1, [r5, #40]	@04002ede
	adds	r0, r0, r1	@04002ee0
	cmp	r0, r4	@04002ee2
	bcs.n	L_04002f2e	@04002ee4
	.thumb_func
L_04002ee6:
	ldr	r0, [r5, #80]	@04002ee6
	cmp	r4, r0	@04002ee8
	bcc.n	L_04002ef4	@04002eea
	ldr	r1, [r5, #84]	@04002eec
	adds	r0, r0, r1	@04002eee
	cmp	r0, r4	@04002ef0
	bcs.n	L_04002f2e	@04002ef2
	.thumb_func
L_04002ef4:
	ldr	r0, [r5, #88]	@04002ef4
	cmp	r4, r0	@04002ef6
	bcc.n	L_04002f2a	@04002ef8
	ldr	r0, [r5, #92]	@04002efa
	cmp	r4, r0	@04002efc
	b.n	L_04002f28	@04002efe
	.word 0x042cc7d4	@04002f00
	.word 0x73616c46	@04002f04
	.word 0x504f2068	@04002f08
	.word 0x54415245	@04002f0c
	.word 0x204e4f49	@04002f10
	.word 0x414d4553	@04002f14
	.word 0x524f4850	@04002f18
	.word 0x00000045	@04002f1c
	.word 0x0000ffff	@04002f20
	.word 0x0000c50f	@04002f24
	.thumb_func
L_04002f28:
	bls.n	L_04002f2e	@04002f28
	.thumb_func
L_04002f2a:
	blx	L_04004b7c	@04002f2a
	.thumb_func
L_04002f2e:
	ldr	r0, [r5, #96]	@04002f2e
	cmp	r0, #0	@04002f30
	bne.n	L_04002f38	@04002f32
	blx	L_04004b7c	@04002f34
	.thumb_func
L_04002f38:
	ldr	r0, [r5, #96]	@04002f38
	ldr	r1, [r0, #4]	@04002f3a
	movs	r0, r4	@04002f3c
	blx	r1	@04002f3e
	pop	{r4, r5, r6, pc}	@04002f40
	push	{r3, r4, r5, r6, r7, lr}	@04002f42
	movs	r4, r0	@04002f44
	movs	r7, r1	@04002f46
	movs	r6, r2	@04002f48
	ldr	r5, [pc, #1020]	@04002f4a
	ldr	r0, [r5, #28]	@04002f4c
	cmp	r4, r0	@04002f4e
	bcc.n	L_04002f58	@04002f50
	ldr	r0, [r5, #32]	@04002f52
	cmp	r4, r0	@04002f54
	bls.n	L_04002f90	@04002f56
	.thumb_func
L_04002f58:
	ldr	r0, [r5, #56]	@04002f58
	cmp	r4, r0	@04002f5a
	bcc.n	L_04002f64	@04002f5c
	ldr	r0, [r5, #60]	@04002f5e
	cmp	r4, r0	@04002f60
	bls.n	L_04002f90	@04002f62
	.thumb_func
L_04002f64:
	ldr	r0, [r5, #64]	@04002f64
	cmp	r4, r0	@04002f66
	bcc.n	L_04002f72	@04002f68
	ldr	r1, [r5, #40]	@04002f6a
	adds	r0, r0, r1	@04002f6c
	cmp	r0, r4	@04002f6e
	bcs.n	L_04002f90	@04002f70
	.thumb_func
L_04002f72:
	ldr	r0, [r5, #80]	@04002f72
	cmp	r4, r0	@04002f74
	bcc.n	L_04002f80	@04002f76
	ldr	r1, [r5, #84]	@04002f78
	adds	r0, r0, r1	@04002f7a
	cmp	r0, r4	@04002f7c
	bcs.n	L_04002f90	@04002f7e
	.thumb_func
L_04002f80:
	ldr	r0, [r5, #88]	@04002f80
	cmp	r4, r0	@04002f82
	bcc.n	L_04002f8c	@04002f84
	ldr	r0, [r5, #92]	@04002f86
	cmp	r4, r0	@04002f88
	bls.n	L_04002f90	@04002f8a
	.thumb_func
L_04002f8c:
	blx	L_04004b7c	@04002f8c
	.thumb_func
L_04002f90:
	ldr	r1, [r5, #28]	@04002f90
	adds	r0, r4, r6	@04002f92
	cmp	r0, r1	@04002f94
	bcc.n	L_04002f9e	@04002f96
	ldr	r1, [r5, #32]	@04002f98
	cmp	r0, r1	@04002f9a
	bls.n	L_04002fd6	@04002f9c
	.thumb_func
L_04002f9e:
	ldr	r1, [r5, #56]	@04002f9e
	cmp	r0, r1	@04002fa0
	bcc.n	L_04002faa	@04002fa2
	ldr	r1, [r5, #60]	@04002fa4
	cmp	r0, r1	@04002fa6
	bls.n	L_04002fd6	@04002fa8
	.thumb_func
L_04002faa:
	ldr	r1, [r5, #64]	@04002faa
	cmp	r0, r1	@04002fac
	bcc.n	L_04002fb8	@04002fae
	ldr	r2, [r5, #40]	@04002fb0
	adds	r1, r1, r2	@04002fb2
	cmp	r0, r1	@04002fb4
	bls.n	L_04002fd6	@04002fb6
	.thumb_func
L_04002fb8:
	ldr	r1, [r5, #80]	@04002fb8
	cmp	r0, r1	@04002fba
	bcc.n	L_04002fc6	@04002fbc
	ldr	r2, [r5, #84]	@04002fbe
	adds	r1, r1, r2	@04002fc0
	cmp	r0, r1	@04002fc2
	bls.n	L_04002fd6	@04002fc4
	.thumb_func
L_04002fc6:
	ldr	r1, [r5, #88]	@04002fc6
	cmp	r0, r1	@04002fc8
	bcc.n	L_04002fd2	@04002fca
	ldr	r1, [r5, #92]	@04002fcc
	cmp	r0, r1	@04002fce
	bls.n	L_04002fd6	@04002fd0
	.thumb_func
L_04002fd2:
	blx	L_04004b7c	@04002fd2
	.thumb_func
L_04002fd6:
	ldr	r0, [r5, #96]	@04002fd6
	cmp	r0, #0	@04002fd8
	bne.n	L_04002fe0	@04002fda
	blx	L_04004b7c	@04002fdc
	.thumb_func
L_04002fe0:
	ldr	r0, [r5, #96]	@04002fe0
	movs	r2, r6	@04002fe2
	ldr	r3, [r0, #8]	@04002fe4
	movs	r1, r7	@04002fe6
	movs	r0, r4	@04002fe8
	blx	r3	@04002fea
	pop	{r3, r4, r5, r6, r7, pc}	@04002fec
	push	{r3, r4, r5, r6, r7, lr}	@04002fee
	ldr	r6, [pc, #852]	@04002ff0
	movs	r4, r0	@04002ff2
	str	r0, [sp, #0]	@04002ff4
	ldr	r0, [r6, #28]	@04002ff6
	movs	r5, r1	@04002ff8
	movs	r7, r2	@04002ffa
	cmp	r4, r0	@04002ffc
	bcc.n	L_04003006	@04002ffe
	ldr	r0, [r6, #32]	@04003000
	cmp	r4, r0	@04003002
	bls.n	L_0400303e	@04003004
	.thumb_func
L_04003006:
	ldr	r0, [r6, #56]	@04003006
	cmp	r4, r0	@04003008
	bcc.n	L_04003012	@0400300a
	ldr	r0, [r6, #60]	@0400300c
	cmp	r4, r0	@0400300e
	bls.n	L_0400303e	@04003010
	.thumb_func
L_04003012:
	ldr	r0, [r6, #64]	@04003012
	cmp	r4, r0	@04003014
	bcc.n	L_04003020	@04003016
	ldr	r1, [r6, #40]	@04003018
	adds	r0, r0, r1	@0400301a
	cmp	r0, r4	@0400301c
	bcs.n	L_0400303e	@0400301e
	.thumb_func
L_04003020:
	ldr	r0, [r6, #80]	@04003020
	cmp	r4, r0	@04003022
	bcc.n	L_0400302e	@04003024
	ldr	r1, [r6, #84]	@04003026
	adds	r0, r0, r1	@04003028
	cmp	r0, r4	@0400302a
	bcs.n	L_0400303e	@0400302c
	.thumb_func
L_0400302e:
	ldr	r0, [r6, #88]	@0400302e
	cmp	r4, r0	@04003030
	bcc.n	L_0400303a	@04003032
	ldr	r0, [r6, #92]	@04003034
	cmp	r4, r0	@04003036
	bls.n	L_0400303e	@04003038
	.thumb_func
L_0400303a:
	blx	L_04004b7c	@0400303a
	.thumb_func
L_0400303e:
	ldr	r0, [r6, #28]	@0400303e
	cmp	r5, r0	@04003040
	bcc.n	L_0400304a	@04003042
	ldr	r0, [r6, #32]	@04003044
	cmp	r5, r0	@04003046
	bls.n	L_04003082	@04003048
	.thumb_func
L_0400304a:
	ldr	r0, [r6, #56]	@0400304a
	cmp	r5, r0	@0400304c
	bcc.n	L_04003056	@0400304e
	ldr	r0, [r6, #60]	@04003050
	cmp	r5, r0	@04003052
	bls.n	L_04003082	@04003054
	.thumb_func
L_04003056:
	ldr	r0, [r6, #64]	@04003056
	cmp	r5, r0	@04003058
	bcc.n	L_04003064	@0400305a
	ldr	r1, [r6, #40]	@0400305c
	adds	r0, r0, r1	@0400305e
	cmp	r0, r5	@04003060
	bcs.n	L_04003082	@04003062
	.thumb_func
L_04003064:
	ldr	r0, [r6, #80]	@04003064
	cmp	r5, r0	@04003066
	bcc.n	L_04003072	@04003068
	ldr	r1, [r6, #84]	@0400306a
	adds	r0, r0, r1	@0400306c
	cmp	r0, r5	@0400306e
	bcs.n	L_04003082	@04003070
	.thumb_func
L_04003072:
	ldr	r0, [r6, #88]	@04003072
	cmp	r5, r0	@04003074
	bcc.n	L_0400307e	@04003076
	ldr	r0, [r6, #92]	@04003078
	cmp	r5, r0	@0400307a
	bls.n	L_04003082	@0400307c
	.thumb_func
L_0400307e:
	blx	L_04004b7c	@0400307e
	.thumb_func
L_04003082:
	ldr	r0, [r6, #96]	@04003082
	cmp	r0, #0	@04003084
	bne.n	L_0400308c	@04003086
	blx	L_04004b7c	@04003088
	.thumb_func
L_0400308c:
	lsls	r0, r4, #31	@0400308c
	beq.n	L_04003094	@0400308e
	blx	L_04004b7c	@04003090
	.thumb_func
L_04003094:
	ldr	r0, [r6, #96]	@04003094
	ldr	r0, [r0, #44]	@04003096
	blx	r0	@04003098
	b.n	L_040030c0	@0400309a
	.thumb_func
L_0400309c:
	ldr	r0, [r6, #96]	@0400309c
	ldr	r1, [r0, #60]	@0400309e
	cmp	r1, #0	@040030a0
	beq.n	L_040030ac	@040030a2
	movs	r0, r4	@040030a4
	blx	r1	@040030a6
	ldrh	r0, [r0, #0]	@040030a8
	b.n	L_040030ae	@040030aa
	.thumb_func
L_040030ac:
	ldrh	r0, [r4, #0]	@040030ac
	.thumb_func
L_040030ae:
	cmp	r7, r0	@040030ae
	bcs.n	L_040030c4	@040030b0
	.inst.n 0x1ca4	@ adds	r4, r4, #2	@040030b2
	lsls	r0, r4, #23	@040030b4
	bne.n	L_040030c0	@040030b6
	ldr	r0, [r6, #96]	@040030b8
	ldr	r0, [r0, #48]	@040030ba
	blx	r0	@040030bc
	b.n	L_04003094	@040030be
	.thumb_func
L_040030c0:
	cmp	r4, r5	@040030c0
	bcc.n	L_0400309c	@040030c2
	.thumb_func
L_040030c4:
	ldr	r0, [r6, #96]	@040030c4
	ldr	r0, [r0, #48]	@040030c6
	blx	r0	@040030c8
	ldr	r0, [sp, #0]	@040030ca
	subs	r0, r4, r0	@040030cc
	lsls	r0, r0, #16	@040030ce
	lsrs	r0, r0, #16	@040030d0
	pop	{r3, r4, r5, r6, r7, pc}	@040030d2
	.thumb_func
L_040030d4:
	push	{r4, lr}	@040030d4
	ldr	r4, [pc, #624]	@040030d6
	ldr	r0, [r4, #8]	@040030d8
	cmp	r0, #0	@040030da
	bne.n	L_040030e2	@040030dc
	blx	L_04004b7c	@040030de
	.thumb_func
L_040030e2:
	ldr	r0, [pc, #616]	@040030e2
	ldr	r0, [r0, #0]	@040030e4
	cmp	r0, #0	@040030e6
	bne.n	L_040030f8	@040030e8
	ldr	r0, [r4, #8]	@040030ea
	blx	L_04004ba4	@040030ec
	cmp	r0, #0	@040030f0
	beq.n	L_040030f8	@040030f2
	blx	L_04004b7c	@040030f4
	.thumb_func
L_040030f8:
	pop	{r4, pc}	@040030f8
	.thumb_func
L_040030fa:
	push	{r4, lr}	@040030fa
	ldr	r4, [pc, #584]	@040030fc
	ldr	r0, [r4, #8]	@040030fe
	cmp	r0, #0	@04003100
	bne.n	L_04003108	@04003102
	blx	L_04004b7c	@04003104
	.thumb_func
L_04003108:
	ldr	r0, [pc, #576]	@04003108
	ldr	r0, [r0, #0]	@0400310a
	cmp	r0, #0	@0400310c
	bne.n	L_04003118	@0400310e
	subs	r1, r0, #1	@04003110
	ldr	r0, [r4, #8]	@04003112
	blx	L_04004bac	@04003114
	.thumb_func
L_04003118:
	pop	{r4, pc}	@04003118
	push	{r4, r5, r6, lr}	@0400311a
	ldr	r5, [pc, #552]	@0400311c
	movs	r4, r0	@0400311e
	ldr	r0, [r5, #28]	@04003120
	movs	r6, r1	@04003122
	cmp	r4, r0	@04003124
	bcc.n	L_0400312e	@04003126
	ldr	r0, [r5, #32]	@04003128
	cmp	r4, r0	@0400312a
	bls.n	L_04003166	@0400312c
	.thumb_func
L_0400312e:
	ldr	r0, [r5, #56]	@0400312e
	cmp	r4, r0	@04003130
	bcc.n	L_0400313a	@04003132
	ldr	r0, [r5, #60]	@04003134
	cmp	r4, r0	@04003136
	bls.n	L_04003166	@04003138
	.thumb_func
L_0400313a:
	ldr	r0, [r5, #64]	@0400313a
	cmp	r4, r0	@0400313c
	bcc.n	L_04003148	@0400313e
	ldr	r1, [r5, #40]	@04003140
	adds	r0, r0, r1	@04003142
	cmp	r0, r4	@04003144
	bcs.n	L_04003166	@04003146
	.thumb_func
L_04003148:
	ldr	r0, [r5, #80]	@04003148
	cmp	r4, r0	@0400314a
	bcc.n	L_04003156	@0400314c
	ldr	r1, [r5, #84]	@0400314e
	adds	r0, r0, r1	@04003150
	cmp	r0, r4	@04003152
	bcs.n	L_04003166	@04003154
	.thumb_func
L_04003156:
	ldr	r0, [r5, #88]	@04003156
	cmp	r4, r0	@04003158
	bcc.n	L_04003162	@0400315a
	ldr	r0, [r5, #92]	@0400315c
	cmp	r4, r0	@0400315e
	bls.n	L_04003166	@04003160
	.thumb_func
L_04003162:
	blx	L_04004b7c	@04003162
	.thumb_func
L_04003166:
	ldr	r0, [r5, #96]	@04003166
	cmp	r0, #0	@04003168
	bne.n	L_04003170	@0400316a
	blx	L_04004b7c	@0400316c
	.thumb_func
L_04003170:
	bl	L_040030fa	@04003170
	ldr	r0, [r5, #96]	@04003174
	movs	r1, r6	@04003176
	ldr	r2, [r0, #12]	@04003178
	movs	r0, r4	@0400317a
	blx	r2	@0400317c
	movs	r4, r0	@0400317e
	bl	L_040030d4	@04003180
	movs	r0, r4	@04003184
	pop	{r4, r5, r6, pc}	@04003186
	push	{r3, r4, r5, r6, r7, lr}	@04003188
	ldr	r5, [pc, #444]	@0400318a
	movs	r4, r0	@0400318c
	ldr	r0, [r5, #28]	@0400318e
	movs	r7, r1	@04003190
	movs	r6, r2	@04003192
	cmp	r4, r0	@04003194
	bcc.n	L_0400319e	@04003196
	ldr	r0, [r5, #32]	@04003198
	cmp	r4, r0	@0400319a
	bls.n	L_040031d6	@0400319c
	.thumb_func
L_0400319e:
	ldr	r0, [r5, #56]	@0400319e
	cmp	r4, r0	@040031a0
	bcc.n	L_040031aa	@040031a2
	ldr	r0, [r5, #60]	@040031a4
	cmp	r4, r0	@040031a6
	bls.n	L_040031d6	@040031a8
	.thumb_func
L_040031aa:
	ldr	r0, [r5, #64]	@040031aa
	cmp	r4, r0	@040031ac
	bcc.n	L_040031b8	@040031ae
	ldr	r1, [r5, #40]	@040031b0
	adds	r0, r0, r1	@040031b2
	cmp	r0, r4	@040031b4
	bcs.n	L_040031d6	@040031b6
	.thumb_func
L_040031b8:
	ldr	r0, [r5, #80]	@040031b8
	cmp	r4, r0	@040031ba
	bcc.n	L_040031c6	@040031bc
	ldr	r1, [r5, #84]	@040031be
	adds	r0, r0, r1	@040031c0
	cmp	r0, r4	@040031c2
	bcs.n	L_040031d6	@040031c4
	.thumb_func
L_040031c6:
	ldr	r0, [r5, #88]	@040031c6
	cmp	r4, r0	@040031c8
	bcc.n	L_040031d2	@040031ca
	ldr	r0, [r5, #92]	@040031cc
	cmp	r4, r0	@040031ce
	bls.n	L_040031d6	@040031d0
	.thumb_func
L_040031d2:
	blx	L_04004b7c	@040031d2
	.thumb_func
L_040031d6:
	ldr	r1, [r5, #28]	@040031d6
	adds	r0, r4, r6	@040031d8
	cmp	r0, r1	@040031da
	bcc.n	L_040031e4	@040031dc
	ldr	r1, [r5, #32]	@040031de
	cmp	r0, r1	@040031e0
	bls.n	L_0400321c	@040031e2
	.thumb_func
L_040031e4:
	ldr	r1, [r5, #56]	@040031e4
	cmp	r0, r1	@040031e6
	bcc.n	L_040031f0	@040031e8
	ldr	r1, [r5, #60]	@040031ea
	cmp	r0, r1	@040031ec
	bls.n	L_0400321c	@040031ee
	.thumb_func
L_040031f0:
	ldr	r1, [r5, #64]	@040031f0
	cmp	r0, r1	@040031f2
	bcc.n	L_040031fe	@040031f4
	ldr	r2, [r5, #40]	@040031f6
	adds	r1, r1, r2	@040031f8
	cmp	r0, r1	@040031fa
	bls.n	L_0400321c	@040031fc
	.thumb_func
L_040031fe:
	ldr	r1, [r5, #80]	@040031fe
	cmp	r0, r1	@04003200
	bcc.n	L_0400320c	@04003202
	ldr	r2, [r5, #84]	@04003204
	adds	r1, r1, r2	@04003206
	cmp	r0, r1	@04003208
	bls.n	L_0400321c	@0400320a
	.thumb_func
L_0400320c:
	ldr	r1, [r5, #88]	@0400320c
	cmp	r0, r1	@0400320e
	bcc.n	L_04003218	@04003210
	ldr	r1, [r5, #92]	@04003212
	cmp	r0, r1	@04003214
	bls.n	L_0400321c	@04003216
	.thumb_func
L_04003218:
	blx	L_04004b7c	@04003218
	.thumb_func
L_0400321c:
	ldr	r0, [r5, #96]	@0400321c
	cmp	r0, #0	@0400321e
	bne.n	L_04003226	@04003220
	blx	L_04004b7c	@04003222
	.thumb_func
L_04003226:
	bl	L_040030fa	@04003226
	ldr	r0, [pc, #292]	@0400322a
	movs	r1, r6	@0400322c
	blx	L_04004bb4	@0400322e
	ldr	r0, [r5, #96]	@04003232
	movs	r2, r6	@04003234
	ldr	r3, [r0, #16]	@04003236
	movs	r1, r7	@04003238
	movs	r0, r4	@0400323a
	blx	r3	@0400323c
	movs	r4, r0	@0400323e
	ldr	r0, [pc, #268]	@04003240
	movs	r1, r6	@04003242
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04003244
	blx	L_04004bb4	@04003246
	bl	L_040030d4	@0400324a
	movs	r0, r4	@0400324e
	pop	{r3, r4, r5, r6, r7, pc}	@04003250
	push	{r4, r5, r6, r7, lr}	@04003252
	movs	r4, r0	@04003254
	ldr	r0, [pc, #240]	@04003256
	movs	r5, r1	@04003258
	ldr	r0, [r0, #28]	@0400325a
	movs	r6, r2	@0400325c
	movs	r7, #1	@0400325e
	cmp	r4, r0	@04003260
	sub	sp, #68	@04003262
	bcc.n	L_0400326e	@04003264
	ldr	r0, [pc, #224]	@04003266
	ldr	r0, [r0, #32]	@04003268
	cmp	r4, r0	@0400326a
	bls.n	L_040032a8	@0400326c
	.thumb_func
L_0400326e:
	ldr	r1, [pc, #216]	@0400326e
	ldr	r0, [r1, #56]	@04003270
	cmp	r4, r0	@04003272
	bcc.n	L_0400327c	@04003274
	ldr	r0, [r1, #60]	@04003276
	cmp	r4, r0	@04003278
	bls.n	L_040032a8	@0400327a
	.thumb_func
L_0400327c:
	ldr	r0, [r1, #64]	@0400327c
	cmp	r4, r0	@0400327e
	bcc.n	L_0400328a	@04003280
	ldr	r2, [r1, #40]	@04003282
	adds	r0, r0, r2	@04003284
	cmp	r0, r4	@04003286
	bcs.n	L_040032a8	@04003288
	.thumb_func
L_0400328a:
	ldr	r0, [r1, #80]	@0400328a
	cmp	r4, r0	@0400328c
	bcc.n	L_04003298	@0400328e
	ldr	r2, [r1, #84]	@04003290
	adds	r0, r0, r2	@04003292
	cmp	r0, r4	@04003294
	bcs.n	L_040032a8	@04003296
	.thumb_func
L_04003298:
	ldr	r0, [r1, #88]	@04003298
	cmp	r4, r0	@0400329a
	bcc.n	L_040032a4	@0400329c
	ldr	r0, [r1, #92]	@0400329e
	cmp	r4, r0	@040032a0
	bls.n	L_040032a8	@040032a2
	.thumb_func
L_040032a4:
	blx	L_04004b7c	@040032a4
	.thumb_func
L_040032a8:
	ldr	r0, [pc, #156]	@040032a8
	ldr	r0, [r0, #28]	@040032aa
	cmp	r5, r0	@040032ac
	bcc.n	L_040032b8	@040032ae
	ldr	r0, [pc, #148]	@040032b0
	ldr	r0, [r0, #32]	@040032b2
	cmp	r5, r0	@040032b4
	bls.n	L_040032f2	@040032b6
	.thumb_func
L_040032b8:
	ldr	r1, [pc, #140]	@040032b8
	ldr	r0, [r1, #56]	@040032ba
	cmp	r5, r0	@040032bc
	bcc.n	L_040032c6	@040032be
	ldr	r0, [r1, #60]	@040032c0
	cmp	r5, r0	@040032c2
	bls.n	L_040032f2	@040032c4
	.thumb_func
L_040032c6:
	ldr	r0, [r1, #64]	@040032c6
	cmp	r5, r0	@040032c8
	bcc.n	L_040032d4	@040032ca
	ldr	r2, [r1, #40]	@040032cc
	adds	r0, r0, r2	@040032ce
	cmp	r0, r5	@040032d0
	bcs.n	L_040032f2	@040032d2
	.thumb_func
L_040032d4:
	ldr	r0, [r1, #80]	@040032d4
	cmp	r5, r0	@040032d6
	bcc.n	L_040032e2	@040032d8
	ldr	r2, [r1, #84]	@040032da
	adds	r0, r0, r2	@040032dc
	cmp	r0, r5	@040032de
	bcs.n	L_040032f2	@040032e0
	.thumb_func
L_040032e2:
	ldr	r0, [r1, #88]	@040032e2
	cmp	r5, r0	@040032e4
	bcc.n	L_040032ee	@040032e6
	ldr	r0, [r1, #92]	@040032e8
	cmp	r5, r0	@040032ea
	bls.n	L_040032f2	@040032ec
	.thumb_func
L_040032ee:
	blx	L_04004b7c	@040032ee
	.thumb_func
L_040032f2:
	ldr	r1, [pc, #84]	@040032f2
	adds	r0, r4, r6	@040032f4
	ldr	r1, [r1, #28]	@040032f6
	cmp	r0, r1	@040032f8
	bcc.n	L_04003304	@040032fa
	ldr	r1, [pc, #72]	@040032fc
	ldr	r1, [r1, #32]	@040032fe
	cmp	r0, r1	@04003300
	bls.n	L_0400333e	@04003302
	.thumb_func
L_04003304:
	ldr	r1, [pc, #64]	@04003304
	ldr	r2, [r1, #56]	@04003306
	cmp	r0, r2	@04003308
	bcc.n	L_04003312	@0400330a
	ldr	r2, [r1, #60]	@0400330c
	cmp	r0, r2	@0400330e
	bls.n	L_0400333e	@04003310
	.thumb_func
L_04003312:
	ldr	r2, [r1, #64]	@04003312
	cmp	r0, r2	@04003314
	bcc.n	L_04003320	@04003316
	ldr	r3, [r1, #40]	@04003318
	adds	r2, r2, r3	@0400331a
	cmp	r0, r2	@0400331c
	bls.n	L_0400333e	@0400331e
	.thumb_func
L_04003320:
	ldr	r2, [r1, #80]	@04003320
	cmp	r0, r2	@04003322
	bcc.n	L_0400332e	@04003324
	ldr	r3, [r1, #84]	@04003326
	adds	r2, r2, r3	@04003328
	cmp	r0, r2	@0400332a
	bls.n	L_0400333e	@0400332c
	.thumb_func
L_0400332e:
	ldr	r2, [r1, #88]	@0400332e
	cmp	r0, r2	@04003330
	bcc.n	L_0400333a	@04003332
	ldr	r1, [r1, #92]	@04003334
	cmp	r0, r1	@04003336
	bls.n	L_0400333e	@04003338
	.thumb_func
L_0400333a:
	blx	L_04004b7c	@0400333a
	.thumb_func
L_0400333e:
	ldr	r1, [pc, #8]	@0400333e
	adds	r0, r5, r6	@04003340
	ldr	r1, [r1, #28]	@04003342
	cmp	r0, r1	@04003344
	b.n	L_04003354	@04003346
	.word 0x042cc7d4	@04003348
	.word 0x042ca674	@0400334c
	.word 0x08096000	@04003350
	.thumb_func
L_04003354:
	bcc.n	L_0400335e	@04003354
	ldr	r1, [pc, #1004]	@04003356
	ldr	r1, [r1, #32]	@04003358
	cmp	r0, r1	@0400335a
	bls.n	L_04003398	@0400335c
	.thumb_func
L_0400335e:
	ldr	r1, [pc, #996]	@0400335e
	ldr	r2, [r1, #56]	@04003360
	cmp	r0, r2	@04003362
	bcc.n	L_0400336c	@04003364
	ldr	r2, [r1, #60]	@04003366
	cmp	r0, r2	@04003368
	bls.n	L_04003398	@0400336a
	.thumb_func
L_0400336c:
	ldr	r2, [r1, #64]	@0400336c
	cmp	r0, r2	@0400336e
	bcc.n	L_0400337a	@04003370
	ldr	r3, [r1, #40]	@04003372
	adds	r2, r2, r3	@04003374
	cmp	r0, r2	@04003376
	bls.n	L_04003398	@04003378
	.thumb_func
L_0400337a:
	ldr	r2, [r1, #80]	@0400337a
	cmp	r0, r2	@0400337c
	bcc.n	L_04003388	@0400337e
	ldr	r3, [r1, #84]	@04003380
	adds	r2, r2, r3	@04003382
	cmp	r0, r2	@04003384
	bls.n	L_04003398	@04003386
	.thumb_func
L_04003388:
	ldr	r2, [r1, #88]	@04003388
	cmp	r0, r2	@0400338a
	bcc.n	L_04003394	@0400338c
	ldr	r1, [r1, #92]	@0400338e
	cmp	r0, r1	@04003390
	bls.n	L_04003398	@04003392
	.thumb_func
L_04003394:
	blx	L_04004b7c	@04003394
	.thumb_func
L_04003398:
	ldr	r0, [pc, #936]	@04003398
	ldr	r0, [r0, #96]	@0400339a
	cmp	r0, #0	@0400339c
	bne.n	L_040033a4	@0400339e
	blx	L_04004b7c	@040033a0
	.thumb_func
L_040033a4:
	bl	L_040030fa	@040033a4
	b.n	L_040033d8	@040033a8
	.thumb_func
L_040033aa:
	ldr	r0, [pc, #920]	@040033aa
	movs	r2, #64	@040033ac
	ldr	r0, [r0, #96]	@040033ae
	add	r1, sp, #4	@040033b0
	ldr	r3, [r0, #8]	@040033b2
	movs	r0, r5	@040033b4
	blx	r3	@040033b6
	cmp	r0, #0	@040033b8
	beq.n	L_040033ce	@040033ba
	ldr	r0, [pc, #900]	@040033bc
	movs	r2, #64	@040033be
	ldr	r0, [r0, #96]	@040033c0
	add	r1, sp, #4	@040033c2
	ldr	r3, [r0, #16]	@040033c4
	movs	r0, r4	@040033c6
	blx	r3	@040033c8
	cmp	r0, #0	@040033ca
	bne.n	L_040033d2	@040033cc
	.thumb_func
L_040033ce:
	movs	r7, #0	@040033ce
	b.n	L_040033dc	@040033d0
	.thumb_func
L_040033d2:
	adds	r4, #64	@040033d2
	adds	r5, #64	@040033d4
	subs	r6, #64	@040033d6
	.thumb_func
L_040033d8:
	cmp	r6, #64	@040033d8
	bhi.n	L_040033aa	@040033da
	.thumb_func
L_040033dc:
	cmp	r6, #0	@040033dc
	beq.n	L_0400340a	@040033de
	cmp	r7, #0	@040033e0
	beq.n	L_0400340a	@040033e2
	ldr	r0, [pc, #860]	@040033e4
	movs	r2, r6	@040033e6
	ldr	r0, [r0, #96]	@040033e8
	add	r1, sp, #4	@040033ea
	ldr	r3, [r0, #8]	@040033ec
	movs	r0, r5	@040033ee
	blx	r3	@040033f0
	cmp	r0, #0	@040033f2
	beq.n	L_04003408	@040033f4
	ldr	r0, [pc, #844]	@040033f6
	movs	r2, r6	@040033f8
	ldr	r0, [r0, #96]	@040033fa
	add	r1, sp, #4	@040033fc
	ldr	r3, [r0, #16]	@040033fe
	movs	r0, r4	@04003400
	blx	r3	@04003402
	cmp	r0, #0	@04003404
	bne.n	L_0400340a	@04003406
	.thumb_func
L_04003408:
	movs	r7, #0	@04003408
	.thumb_func
L_0400340a:
	bl	L_040030d4	@0400340a
	movs	r0, r7	@0400340e
	add	sp, #68	@04003410
	pop	{r4, r5, r6, r7, pc}	@04003412
	push	{r3, r4, r5, r6, r7, lr}	@04003414
	ldr	r4, [pc, #812]	@04003416
	movs	r7, r0	@04003418
	ldr	r0, [r4, #96]	@0400341a
	movs	r6, r1	@0400341c
	movs	r5, r2	@0400341e
	cmp	r0, #0	@04003420
	bne.n	L_04003428	@04003422
	blx	L_04004b7c	@04003424
	.thumb_func
L_04003428:
	ldr	r0, [r4, #28]	@04003428
	cmp	r7, r0	@0400342a
	bcc.n	L_04003434	@0400342c
	ldr	r0, [r4, #32]	@0400342e
	cmp	r7, r0	@04003430
	bls.n	L_0400346c	@04003432
	.thumb_func
L_04003434:
	ldr	r0, [r4, #56]	@04003434
	cmp	r7, r0	@04003436
	bcc.n	L_04003440	@04003438
	ldr	r0, [r4, #60]	@0400343a
	cmp	r7, r0	@0400343c
	bls.n	L_0400346c	@0400343e
	.thumb_func
L_04003440:
	ldr	r0, [r4, #64]	@04003440
	cmp	r7, r0	@04003442
	bcc.n	L_0400344e	@04003444
	ldr	r1, [r4, #40]	@04003446
	adds	r0, r0, r1	@04003448
	cmp	r0, r7	@0400344a
	bcs.n	L_0400346c	@0400344c
	.thumb_func
L_0400344e:
	ldr	r0, [r4, #80]	@0400344e
	cmp	r7, r0	@04003450
	bcc.n	L_0400345c	@04003452
	ldr	r1, [r4, #84]	@04003454
	adds	r0, r0, r1	@04003456
	cmp	r0, r7	@04003458
	bcs.n	L_0400346c	@0400345a
	.thumb_func
L_0400345c:
	ldr	r0, [r4, #88]	@0400345c
	cmp	r7, r0	@0400345e
	bcc.n	L_04003468	@04003460
	ldr	r0, [r4, #92]	@04003462
	cmp	r7, r0	@04003464
	bls.n	L_0400346c	@04003466
	.thumb_func
L_04003468:
	blx	L_04004b7c	@04003468
	.thumb_func
L_0400346c:
	ldr	r1, [r4, #28]	@0400346c
	adds	r0, r7, r5	@0400346e
	cmp	r0, r1	@04003470
	bcc.n	L_0400347a	@04003472
	ldr	r1, [r4, #32]	@04003474
	cmp	r0, r1	@04003476
	bls.n	L_040034b2	@04003478
	.thumb_func
L_0400347a:
	ldr	r1, [r4, #56]	@0400347a
	cmp	r0, r1	@0400347c
	bcc.n	L_04003486	@0400347e
	ldr	r1, [r4, #60]	@04003480
	cmp	r0, r1	@04003482
	bls.n	L_040034b2	@04003484
	.thumb_func
L_04003486:
	ldr	r1, [r4, #64]	@04003486
	cmp	r0, r1	@04003488
	bcc.n	L_04003494	@0400348a
	ldr	r2, [r4, #40]	@0400348c
	adds	r1, r1, r2	@0400348e
	cmp	r0, r1	@04003490
	bls.n	L_040034b2	@04003492
	.thumb_func
L_04003494:
	ldr	r1, [r4, #80]	@04003494
	cmp	r0, r1	@04003496
	bcc.n	L_040034a2	@04003498
	ldr	r2, [r4, #84]	@0400349a
	adds	r1, r1, r2	@0400349c
	cmp	r0, r1	@0400349e
	bls.n	L_040034b2	@040034a0
	.thumb_func
L_040034a2:
	ldr	r1, [r4, #88]	@040034a2
	cmp	r0, r1	@040034a4
	bcc.n	L_040034ae	@040034a6
	ldr	r1, [r4, #92]	@040034a8
	cmp	r0, r1	@040034aa
	bls.n	L_040034b2	@040034ac
	.thumb_func
L_040034ae:
	blx	L_04004b7c	@040034ae
	.thumb_func
L_040034b2:
	cmp	r5, #0	@040034b2
	bne.n	L_040034ba	@040034b4
	.thumb_func
L_040034b6:
	movs	r0, #1	@040034b6
	pop	{r3, r4, r5, r6, r7, pc}	@040034b8
	.thumb_func
L_040034ba:
	ldr	r0, [pc, #648]	@040034ba
	ldr	r0, [r0, #96]	@040034bc
	ldr	r0, [r0, #44]	@040034be
	blx	r0	@040034c0
	lsrs	r4, r7, #1	@040034c2
	lsls	r4, r4, #1	@040034c4
	lsls	r0, r7, #31	@040034c6
	beq.n	L_040034ee	@040034c8
	ldr	r7, [pc, #632]	@040034ca
	ldr	r0, [r7, #96]	@040034cc
	ldr	r1, [r0, #60]	@040034ce
	cmp	r1, #0	@040034d0
	beq.n	L_040034dc	@040034d2
	movs	r0, r4	@040034d4
	blx	r1	@040034d6
	ldrh	r0, [r0, #0]	@040034d8
	b.n	L_040034de	@040034da
	.thumb_func
L_040034dc:
	ldrh	r0, [r4, #0]	@040034dc
	.thumb_func
L_040034de:
	ldrb	r1, [r6, #0]	@040034de
	lsls	r0, r0, #24	@040034e0
	lsrs	r0, r0, #24	@040034e2
	.inst.n 0x1ca4	@ adds	r4, r4, #2	@040034e4
	bics	r1, r0	@040034e6
	bne.n	L_0400354e	@040034e8
	.inst.n 0x1c76	@ adds	r6, r6, #1	@040034ea
	.inst.n 0x1e6d	@ subs	r5, r5, #1	@040034ec
	.thumb_func
L_040034ee:
	ldr	r7, [pc, #596]	@040034ee
	b.n	L_0400352a	@040034f0
	.thumb_func
L_040034f2:
	ldr	r0, [r7, #96]	@040034f2
	ldr	r1, [r0, #60]	@040034f4
	cmp	r1, #0	@040034f6
	beq.n	L_04003502	@040034f8
	movs	r0, r4	@040034fa
	blx	r1	@040034fc
	ldrh	r0, [r0, #0]	@040034fe
	b.n	L_04003504	@04003500
	.thumb_func
L_04003502:
	ldrh	r0, [r4, #0]	@04003502
	.thumb_func
L_04003504:
	ldrb	r1, [r6, #0]	@04003504
	ldrb	r2, [r6, #1]	@04003506
	.inst.n 0x1ca4	@ adds	r4, r4, #2	@04003508
	lsls	r1, r1, #8	@0400350a
	.inst.n 0x1cb6	@ adds	r6, r6, #2	@0400350c
	adds	r1, r1, r2	@0400350e
	lsls	r1, r1, #16	@04003510
	lsrs	r1, r1, #16	@04003512
	bics	r1, r0	@04003514
	bne.n	L_0400354e	@04003516
	lsls	r0, r5, #23	@04003518
	bne.n	L_04003528	@0400351a
	ldr	r0, [r7, #96]	@0400351c
	ldr	r0, [r0, #48]	@0400351e
	blx	r0	@04003520
	ldr	r0, [r7, #96]	@04003522
	ldr	r0, [r0, #44]	@04003524
	blx	r0	@04003526
	.thumb_func
L_04003528:
	.inst.n 0x1ead	@ subs	r5, r5, #2	@04003528
	.thumb_func
L_0400352a:
	cmp	r5, #1	@0400352a
	bhi.n	L_040034f2	@0400352c
	cmp	r5, #0	@0400352e
	beq.n	L_04003558	@04003530
	ldr	r0, [r7, #96]	@04003532
	ldr	r1, [r0, #60]	@04003534
	cmp	r1, #0	@04003536
	beq.n	L_04003542	@04003538
	movs	r0, r4	@0400353a
	blx	r1	@0400353c
	ldrh	r0, [r0, #0]	@0400353e
	b.n	L_04003544	@04003540
	.thumb_func
L_04003542:
	ldrh	r0, [r4, #0]	@04003542
	.thumb_func
L_04003544:
	ldrb	r1, [r6, #0]	@04003544
	lsrs	r0, r0, #8	@04003546
	ands	r0, r1	@04003548
	cmp	r1, r0	@0400354a
	beq.n	L_04003558	@0400354c
	.thumb_func
L_0400354e:
	ldr	r0, [r7, #96]	@0400354e
	ldr	r0, [r0, #48]	@04003550
	blx	r0	@04003552
	movs	r0, #0	@04003554
	pop	{r3, r4, r5, r6, r7, pc}	@04003556
	.thumb_func
L_04003558:
	ldr	r0, [r7, #96]	@04003558
	ldr	r0, [r0, #48]	@0400355a
	blx	r0	@0400355c
	b.n	L_040034b6	@0400355e
	push	{r4, lr}	@04003560
	ldr	r4, [pc, #480]	@04003562
	ldr	r0, [r4, #96]	@04003564
	cmp	r0, #0	@04003566
	bne.n	L_0400356e	@04003568
	blx	L_04004b7c	@0400356a
	.thumb_func
L_0400356e:
	ldr	r0, [r4, #96]	@0400356e
	ldr	r0, [r0, #24]	@04003570
	blx	r0	@04003572
	pop	{r4, pc}	@04003574
	push	{r4, r5, r6, lr}	@04003576
	ldr	r5, [pc, #456]	@04003578
	movs	r4, r0	@0400357a
	ldr	r0, [r5, #28]	@0400357c
	cmp	r4, r0	@0400357e
	bcc.n	L_04003588	@04003580
	ldr	r0, [r5, #32]	@04003582
	cmp	r4, r0	@04003584
	bls.n	L_040035c0	@04003586
	.thumb_func
L_04003588:
	ldr	r0, [r5, #56]	@04003588
	cmp	r4, r0	@0400358a
	bcc.n	L_04003594	@0400358c
	ldr	r0, [r5, #60]	@0400358e
	cmp	r4, r0	@04003590
	bls.n	L_040035c0	@04003592
	.thumb_func
L_04003594:
	ldr	r0, [r5, #64]	@04003594
	cmp	r4, r0	@04003596
	bcc.n	L_040035a2	@04003598
	ldr	r1, [r5, #40]	@0400359a
	adds	r0, r0, r1	@0400359c
	cmp	r0, r4	@0400359e
	bcs.n	L_040035c0	@040035a0
	.thumb_func
L_040035a2:
	ldr	r0, [r5, #80]	@040035a2
	cmp	r4, r0	@040035a4
	bcc.n	L_040035b0	@040035a6
	ldr	r1, [r5, #84]	@040035a8
	adds	r0, r0, r1	@040035aa
	cmp	r0, r4	@040035ac
	bcs.n	L_040035c0	@040035ae
	.thumb_func
L_040035b0:
	ldr	r0, [r5, #88]	@040035b0
	cmp	r4, r0	@040035b2
	bcc.n	L_040035bc	@040035b4
	ldr	r0, [r5, #92]	@040035b6
	cmp	r4, r0	@040035b8
	bls.n	L_040035c0	@040035ba
	.thumb_func
L_040035bc:
	blx	L_04004b7c	@040035bc
	.thumb_func
L_040035c0:
	ldr	r0, [r5, #96]	@040035c0
	cmp	r0, #0	@040035c2
	bne.n	L_040035ca	@040035c4
	blx	L_04004b7c	@040035c6
	.thumb_func
L_040035ca:
	bl	L_040030fa	@040035ca
	ldr	r0, [pc, #376]	@040035ce
	movs	r1, r4	@040035d0
	blx	L_04004bb4	@040035d2
	ldr	r0, [r5, #40]	@040035d6
	.inst.n 0x1e40	@ subs	r0, r0, #1	@040035d8
	bics	r4, r0	@040035da
	ldr	r0, [r5, #96]	@040035dc
	ldr	r1, [r0, #20]	@040035de
	movs	r0, r4	@040035e0
	blx	r1	@040035e2
	movs	r5, r0	@040035e4
	ldr	r0, [pc, #352]	@040035e6
	movs	r1, r4	@040035e8
	.inst.n 0x1c40	@ adds	r0, r0, #1	@040035ea
	blx	L_04004bb4	@040035ec
	bl	L_040030d4	@040035f0
	movs	r0, r5	@040035f4
	pop	{r4, r5, r6, pc}	@040035f6
	push	{r4, lr}	@040035f8
	ldr	r4, [pc, #328]	@040035fa
	ldr	r0, [r4, #96]	@040035fc
	cmp	r0, #0	@040035fe
	bne.n	L_04003606	@04003600
	blx	L_04004b7c	@04003602
	.thumb_func
L_04003606:
	ldr	r0, [r4, #96]	@04003606
	ldr	r0, [r0, #32]	@04003608
	blx	r0	@0400360a
	pop	{r4, pc}	@0400360c
	ldr	r0, [pc, #308]	@0400360e
	ldr	r0, [r0, #76]	@04003610
	bx	lr	@04003612
	push	{r4, r5, r6, lr}	@04003614
	movs	r4, r0	@04003616
	movs	r5, r1	@04003618
	cmp	r0, #0	@0400361a
	bne.n	L_04003622	@0400361c
	blx	L_04004b7c	@0400361e
	.thumb_func
L_04003622:
	cmp	r5, #0	@04003622
	bne.n	L_0400362a	@04003624
	blx	L_04004b7c	@04003626
	.thumb_func
L_0400362a:
	ldr	r0, [pc, #280]	@0400362a
	ldr	r1, [r0, #56]	@0400362c
	str	r1, [r4, #0]	@0400362e
	ldr	r0, [r0, #60]	@04003630
	str	r0, [r5, #0]	@04003632
	pop	{r4, r5, r6, pc}	@04003634
	ldr	r0, [pc, #268]	@04003636
	ldr	r0, [r0, #80]	@04003638
	bx	lr	@0400363a
	ldr	r0, [pc, #260]	@0400363c
	ldr	r0, [r0, #84]	@0400363e
	bx	lr	@04003640
	.thumb_func
L_04003642:
	push	{r4, lr}	@04003642
	ldr	r1, [pc, #252]	@04003644
	movs	r4, #1	@04003646
	ldr	r0, [r1, #84]	@04003648
	ldrb	r1, [r1, #1]	@0400364a
	lsls	r4, r4, #9	@0400364c
	lsls	r2, r4, #1	@0400364e
	cmp	r1, #0	@04003650
	beq.n	L_0400365c	@04003652
	lsls	r1, r2, #12	@04003654
	cmp	r0, r1	@04003656
	bhi.n	L_04003692	@04003658
	b.n	L_0400366e	@0400365a
	.thumb_func
L_0400365c:
	movs	r1, #1	@0400365c
	lsls	r1, r1, #21	@0400365e
	cmp	r0, r1	@04003660
	bls.n	L_04003696	@04003662
	ldr	r3, [pc, #228]	@04003664
	mvns	r1, r1	@04003666
	adds	r1, r0, r1	@04003668
	cmp	r1, r3	@0400366a
	bhi.n	L_04003672	@0400366c
	.thumb_func
L_0400366e:
	movs	r4, r2	@0400366e
	b.n	L_04003696	@04003670
	.thumb_func
L_04003672:
	ldr	r1, [pc, #220]	@04003672
	ldr	r2, [pc, #220]	@04003674
	adds	r1, r0, r1	@04003676
	cmp	r1, r2	@04003678
	bhi.n	L_04003682	@0400367a
	movs	r4, #1	@0400367c
	lsls	r4, r4, #11	@0400367e
	b.n	L_04003696	@04003680
	.thumb_func
L_04003682:
	ldr	r1, [pc, #212]	@04003682
	adds	r0, r0, r1	@04003684
	ldr	r1, [pc, #212]	@04003686
	cmp	r0, r1	@04003688
	bhi.n	L_04003692	@0400368a
	movs	r4, #1	@0400368c
	lsls	r4, r4, #12	@0400368e
	b.n	L_04003696	@04003690
	.thumb_func
L_04003692:
	blx	L_04004b7c	@04003692
	.thumb_func
L_04003696:
	movs	r0, r4	@04003696
	pop	{r4, pc}	@04003698
	push	{r4, lr}	@0400369a
	movs	r0, #0	@0400369c
	bl	L_04003642	@0400369e
	ldr	r1, [pc, #160]	@040036a2
	ldr	r2, [r1, #84]	@040036a4
	movs	r1, r0	@040036a6
	movs	r0, r2	@040036a8
	blx	L_04002ad8	@040036aa
	movs	r1, #1	@040036ae
	movs	r4, r0	@040036b0
	lsls	r1, r1, #13	@040036b2
	cmp	r0, r1	@040036b4
	bcc.n	L_040036bc	@040036b6
	blx	L_04004b7c	@040036b8
	.thumb_func
L_040036bc:
	movs	r0, r4	@040036bc
	pop	{r4, pc}	@040036be
	ldr	r0, [pc, #128]	@040036c0
	ldr	r0, [r0, #64]	@040036c2
	bx	lr	@040036c4
	ldr	r0, [pc, #124]	@040036c6
	ldrb	r0, [r0, #0]	@040036c8
	bx	lr	@040036ca
	ldr	r1, [pc, #116]	@040036cc
	movs	r0, #1	@040036ce
	str	r0, [r1, #72]	@040036d0
	bx	lr	@040036d2
	push	{r4, lr}	@040036d4
	blx	L_04004bbc	@040036d6
	pop	{r4, pc}	@040036da
	.thumb_func
L_040036dc:
	push	{r4, r5, r6, lr}	@040036dc
	movs	r5, r0	@040036de
	movs	r4, #0	@040036e0
	sub	sp, #24	@040036e2
	ldr	r1, [pc, #120]	@040036e4
	mvns	r4, r4	@040036e6
	movs	r2, #24	@040036e8
	mov	r0, sp	@040036ea
	blx	L_04004bc4	@040036ec
	ldr	r6, [pc, #80]	@040036f0
	ldr	r0, [r6, #24]	@040036f2
	cmp	r5, r0	@040036f4
	bcc.n	L_040036fc	@040036f6
	blx	L_04004b7c	@040036f8
	.thumb_func
L_040036fc:
	movs	r2, #6	@040036fc
	movs	r0, #0	@040036fe
	mov	r3, sp	@04003700
	.thumb_func
L_04003702:
	lsls	r1, r0, #2	@04003702
	ldr	r1, [r3, r1]	@04003704
	ldr	r1, [r1, #0]	@04003706
	cmp	r1, r5	@04003708
	bls.n	L_04003712	@0400370a
	cmp	r1, r4	@0400370c
	bcs.n	L_04003712	@0400370e
	movs	r4, r1	@04003710
	.thumb_func
L_04003712:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04003712
	cmp	r0, r2	@04003714
	bcc.n	L_04003702	@04003716
	ldr	r0, [r6, #24]	@04003718
	cmp	r4, r0	@0400371a
	bls.n	L_04003722	@0400371c
	blx	L_04004b7c	@0400371e
	.thumb_func
L_04003722:
	cmp	r4, r5	@04003722
	bhi.n	L_0400372a	@04003724
	blx	L_04004b7c	@04003726
	.thumb_func
L_0400372a:
	subs	r0, r4, #1	@0400372a
	add	sp, #24	@0400372c
	pop	{r4, r5, r6, pc}	@0400372e
	push	{r4, lr}	@04003730
	ldr	r4, [pc, #16]	@04003732
	movs	r1, #0	@04003734
	ldr	r0, [r4, #64]	@04003736
	bl	L_040036dc	@04003738
	ldr	r1, [r4, #64]	@0400373c
	subs	r0, r0, r1	@0400373e
	pop	{r4, pc}	@04003740
	.byte 0x00	@04003742
	.byte 0x00	@04003743
	.word 0x042cc7d4	@04003744
	.word 0x08096003	@04003748
	.word 0x001fffff	@0400374c
	.word 0xffbfffff	@04003750
	.word 0x003fffff	@04003754
	.word 0xff7fffff	@04003758
	.word 0x007fffff	@0400375c
	.word 0x00098d88	@04003760
	push	{r3, r4, r5, r6, r7, lr}	@04003764
	movs	r0, #0	@04003766
	str	r0, [sp, #0]	@04003768
	ldr	r0, [pc, #184]	@0400376a
	ldr	r4, [pc, #184]	@0400376c
	str	r0, [r4, #96]	@0400376e
	ldr	r0, [pc, #184]	@04003770
	ldr	r1, [r0, #4]	@04003772
	movs	r2, #3	@04003774
	orrs	r1, r2	@04003776
	str	r1, [r0, #4]	@04003778
	adds	r2, r4, #3	@0400377a
	subs	r1, r2, #1	@0400377c
	ldr	r0, [sp, #0]	@0400377e
	adds	r3, r1, #2	@04003780
	bl	L_0400438a	@04003782
	cmp	r0, #1	@04003786
	bne.n	L_04003798	@04003788
	ldrb	r2, [r4, #4]	@0400378a
	ldrb	r1, [r4, #3]	@0400378c
	ldrb	r0, [r4, #2]	@0400378e
	bl	L_04003e50	@04003790
	movs	r5, r0	@04003794
	bne.n	L_0400379c	@04003796
	.thumb_func
L_04003798:
	movs	r0, #0	@04003798
	pop	{r3, r4, r5, r6, r7, pc}	@0400379a
	.thumb_func
L_0400379c:
	ldr	r0, [r5, #24]	@0400379c
	ldr	r1, [r0, #0]	@0400379e
	str	r1, [r4, #68]	@040037a0
	ldr	r2, [r0, #4]	@040037a2
	str	r2, [r4, #44]	@040037a4
	ldr	r1, [r0, #8]	@040037a6
	mov	ip, r2	@040037a8
	str	r1, [r4, #48]	@040037aa
	ldr	r1, [r0, #12]	@040037ac
	str	r1, [r4, #40]	@040037ae
	ldr	r2, [r0, #16]	@040037b0
	.thumb_func
L_040037b2:
	str	r2, [r4, #20]	@040037b2
	ldr	r3, [r0, #20]	@040037b4
	mov	lr, r3	@040037b6
	str	r3, [r4, #28]	@040037b8
	ldr	r3, [r0, #24]	@040037ba
	str	r3, [r4, #52]	@040037bc
	ldr	r6, [r0, #28]	@040037be
	str	r6, [r4, #56]	@040037c0
	ldr	r7, [r0, #32]	@040037c2
	str	r7, [r4, #64]	@040037c4
	ldr	r7, [r0, #36]	@040037c6
	str	r7, [r4, #76]	@040037c8
	ldr	r7, [r0, #40]	@040037ca
	str	r7, [r4, #80]	@040037cc
	ldr	r7, [r0, #44]	@040037ce
	str	r7, [r4, #84]	@040037d0
	ldr	r7, [r0, #48]	@040037d2
	str	r7, [r4, #36]	@040037d4
	ldr	r0, [r0, #52]	@040037d6
	str	r0, [r4, #88]	@040037d8
	str	r0, [r4, #92]	@040037da
	adds	r0, r2, r3	@040037dc
	mov	r2, ip	@040037de
	muls	r2, r1	@040037e0
	mov	r3, lr	@040037e2
	str	r0, [r4, #24]	@040037e4
	adds	r0, r2, r3	@040037e6
	str	r0, [r4, #32]	@040037e8
	adds	r0, r6, r1	@040037ea
	str	r0, [r4, #60]	@040037ec
	ldr	r0, [sp, #0]	@040037ee
	bl	L_04004410	@040037f0
	blx	L_04004bbc	@040037f4
	cmp	r0, #0	@040037f8
	beq.n	L_04003808	@040037fa
	ldr	r0, [r0, #12]	@040037fc
	adds	r1, r0, #1	@040037fe
	beq.n	L_04003808	@04003800
	lsrs	r0, r0, #2	@04003802
	lsls	r0, r0, #2	@04003804
	str	r0, [r4, #76]	@04003806
	.thumb_func
L_04003808:
	ldr	r4, [r5, #24]	@04003808
	cmp	r4, #0	@0400380a
	beq.n	L_04003820	@0400380c
	ldr	r0, [r4, #16]	@0400380e
	movs	r1, r4	@04003810
	bl	L_040036dc	@04003812
	ldr	r2, [r4, #16]	@04003816
	movs	r1, r0	@04003818
	movs	r0, r2	@0400381a
	bl	L_04004882	@0400381c
	.thumb_func
L_04003820:
	movs	r0, #1	@04003820
	pop	{r3, r4, r5, r6, r7, pc}	@04003822
	.word 0x00093a70	@04003824
	.word 0x042cc7d4	@04003828
	.word 0x20a00200	@0400382c
	.thumb_func
L_04003830:
	push	{r4, r5, lr}	@04003830
	ldr	r4, [pc, #1000]	@04003832
	lsls	r5, r1, #31	@04003834
	ldr	r4, [r4, #0]	@04003836
	lsrs	r5, r5, #31	@04003838
	ldr	r1, [r4, #0]	@0400383a
	lsrs	r1, r1, #1	@0400383c
	lsls	r1, r1, #1	@0400383e
	orrs	r1, r5	@04003840
	str	r1, [r4, #0]	@04003842
	cmp	r0, #0	@04003844
	bne.n	L_04003864	@04003846
	ldr	r0, [r4, #0]	@04003848
	movs	r1, #6	@0400384a
	lsls	r2, r2, #30	@0400384c
	bics	r0, r1	@0400384e
	lsrs	r1, r2, #29	@04003850
	orrs	r0, r1	@04003852
	str	r0, [r4, #0]	@04003854
	ldr	r0, [r4, #0]	@04003856
	movs	r1, #24	@04003858
	lsls	r2, r3, #30	@0400385a
	bics	r0, r1	@0400385c
	lsrs	r1, r2, #27	@0400385e
	orrs	r0, r1	@04003860
	str	r0, [r4, #0]	@04003862
	.thumb_func
L_04003864:
	pop	{r4, r5, pc}	@04003864
	.thumb_func
L_04003866:
	ldr	r0, [pc, #948]	@04003866
	movs	r2, #1	@04003868
	ldr	r0, [r0, #0]	@0400386a
	ldr	r1, [r0, #4]	@0400386c
	orrs	r1, r2	@0400386e
	str	r1, [r0, #4]	@04003870
	bx	lr	@04003872
	.thumb_func
L_04003874:
	cmp	r0, #0	@04003874
	bne.n	L_04003896	@04003876
	ldr	r0, [pc, #928]	@04003878
	movs	r1, #0	@0400387a
	ldr	r0, [r0, #0]	@0400387c
	str	r1, [r0, #64]	@0400387e
	str	r1, [r0, #68]	@04003880
	str	r1, [r0, #72]	@04003882
	str	r1, [r0, #76]	@04003884
	str	r1, [r0, #80]	@04003886
	str	r1, [r0, #84]	@04003888
	str	r1, [r0, #88]	@0400388a
	str	r1, [r0, #92]	@0400388c
	str	r1, [r0, #96]	@0400388e
	str	r1, [r0, #100]	@04003890
	str	r1, [r0, #104]	@04003892
	str	r1, [r0, #108]	@04003894
	.thumb_func
L_04003896:
	bx	lr	@04003896
	.thumb_func
L_04003898:
	cmp	r0, #0	@04003898
	bne.n	L_040038a8	@0400389a
	ldr	r0, [pc, #892]	@0400389c
	movs	r2, #1	@0400389e
	ldr	r0, [r0, #0]	@040038a0
	ldr	r1, [r0, #8]	@040038a2
	orrs	r1, r2	@040038a4
	str	r1, [r0, #8]	@040038a6
	.thumb_func
L_040038a8:
	bx	lr	@040038a8
	.thumb_func
L_040038aa:
	cmp	r0, #0	@040038aa
	bne.n	L_040038ba	@040038ac
	ldr	r0, [pc, #876]	@040038ae
	movs	r2, #1	@040038b0
	ldr	r0, [r0, #0]	@040038b2
	ldr	r1, [r0, #12]	@040038b4
	orrs	r1, r2	@040038b6
	str	r1, [r0, #12]	@040038b8
	.thumb_func
L_040038ba:
	bx	lr	@040038ba
	.thumb_func
L_040038bc:
	ldr	r0, [pc, #860]	@040038bc
	ldr	r0, [r0, #0]	@040038be
	ldr	r0, [r0, #16]	@040038c0
	bx	lr	@040038c2
	.thumb_func
L_040038c4:
	cmp	r0, #0	@040038c4
	bne.n	L_040038ce	@040038c6
	ldr	r0, [pc, #848]	@040038c8
	ldr	r0, [r0, #0]	@040038ca
	str	r1, [r0, #28]	@040038cc
	.thumb_func
L_040038ce:
	bx	lr	@040038ce
	.thumb_func
L_040038d0:
	ldr	r1, [pc, #840]	@040038d0
	ldr	r1, [r1, #0]	@040038d2
	str	r0, [r1, #32]	@040038d4
	bx	lr	@040038d6
	.thumb_func
L_040038d8:
	push	{r4, lr}	@040038d8
	cmp	r0, #0	@040038da
	bne.n	L_0400390e	@040038dc
	ldr	r4, [pc, #828]	@040038de
	movs	r3, r1	@040038e0
	ldr	r0, [r4, #0]	@040038e2
	blx	L_04002ac0	@040038e4
	lsls	r4, r1, #28	@040038e8
	asrs	r4, r2, #28	@040038ea
	adds	r2, r3, #4	@040038ec
	movs	r3, #32	@040038ee
	cmp	r1, #38	@040038f0
	cmp	r7, #44	@040038f2
	asrs	r2, r6, #12	@040038f4
	ldr	r1, [r0, #64]	@040038f6
	str	r2, [r0, #64]	@040038f8
	ldr	r0, [r4, #4]	@040038fa
	ldr	r1, [pc, #800]	@040038fc
	lsls	r3, r0, #1	@040038fe
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04003900
	strh	r2, [r1, r3]	@04003902
	cmp	r0, #48	@04003904
	str	r0, [r4, #4]	@04003906
	bne.n	L_0400390e	@04003908
	movs	r0, #0	@0400390a
	str	r0, [r4, #4]	@0400390c
	.thumb_func
L_0400390e:
	pop	{r4, pc}	@0400390e
	ldr	r1, [r0, #68]	@04003910
	str	r2, [r0, #68]	@04003912
	pop	{r4, pc}	@04003914
	ldr	r1, [r0, #72]	@04003916
	str	r2, [r0, #72]	@04003918
	pop	{r4, pc}	@0400391a
	ldr	r1, [r0, #76]	@0400391c
	str	r2, [r0, #76]	@0400391e
	pop	{r4, pc}	@04003920
	ldr	r1, [r0, #80]	@04003922
	str	r2, [r0, #80]	@04003924
	pop	{r4, pc}	@04003926
	ldr	r1, [r0, #84]	@04003928
	str	r2, [r0, #84]	@0400392a
	pop	{r4, pc}	@0400392c
	ldr	r1, [r0, #88]	@0400392e
	str	r2, [r0, #88]	@04003930
	pop	{r4, pc}	@04003932
	ldr	r1, [r0, #92]	@04003934
	str	r2, [r0, #92]	@04003936
	pop	{r4, pc}	@04003938
	ldr	r1, [r0, #96]	@0400393a
	str	r2, [r0, #96]	@0400393c
	pop	{r4, pc}	@0400393e
	ldr	r1, [r0, #100]	@04003940
	str	r2, [r0, #100]	@04003942
	pop	{r4, pc}	@04003944
	ldr	r1, [r0, #104]	@04003946
	str	r2, [r0, #104]	@04003948
	pop	{r4, pc}	@0400394a
	ldr	r1, [r0, #108]	@0400394c
	str	r2, [r0, #108]	@0400394e
	pop	{r4, pc}	@04003950
	.thumb_func
L_04003952:
	movs	r2, r0	@04003952
	movs	r0, #0	@04003954
	push	{lr}	@04003956
	cmp	r2, #0	@04003958
	bne.n	L_04003976	@0400395a
	ldr	r2, [pc, #700]	@0400395c
	movs	r3, r1	@0400395e
	ldr	r2, [r2, #0]	@04003960
	blx	L_04002ac0	@04003962
	lsls	r4, r1, #28	@04003966
	lsrs	r1, r1, #12	@04003968
	lsrs	r5, r1, #28	@0400396a
	asrs	r1, r2, #12	@0400396c
	asrs	r5, r2, #28	@0400396e
	subs	r1, r3, r4	@04003970
	lsrs	r5, r3, #32	@04003972
	ldr	r0, [r2, #64]	@04003974
	.thumb_func
L_04003976:
	pop	{pc}	@04003976
	ldr	r0, [r2, #68]	@04003978
	pop	{pc}	@0400397a
	ldr	r0, [r2, #72]	@0400397c
	pop	{pc}	@0400397e
	ldr	r0, [r2, #76]	@04003980
	pop	{pc}	@04003982
	ldr	r0, [r2, #80]	@04003984
	pop	{pc}	@04003986
	ldr	r0, [r2, #84]	@04003988
	pop	{pc}	@0400398a
	ldr	r0, [r2, #88]	@0400398c
	pop	{pc}	@0400398e
	ldr	r0, [r2, #92]	@04003990
	pop	{pc}	@04003992
	ldr	r0, [r2, #96]	@04003994
	pop	{pc}	@04003996
	ldr	r0, [r2, #100]	@04003998
	pop	{pc}	@0400399a
	ldr	r0, [r2, #104]	@0400399c
	pop	{pc}	@0400399e
	ldr	r0, [r2, #108]	@040039a0
	pop	{pc}	@040039a2
	.thumb_func
L_040039a4:
	push	{r4, r5, r6, r7, lr}	@040039a4
	sub	sp, #40	@040039a6
	ldr	r7, [sp, #64]	@040039a8
	ldr	r6, [sp, #60]	@040039aa
	movs	r5, r3	@040039ac
	cmp	r0, #0	@040039ae
	bne.n	L_04003a8a	@040039b0
	lsls	r0, r2, #30	@040039b2
	lsrs	r0, r0, #29	@040039b4
	str	r0, [sp, #36]	@040039b6
	lsls	r0, r5, #30	@040039b8
	lsrs	r0, r0, #27	@040039ba
	str	r0, [sp, #32]	@040039bc
	lsls	r0, r6, #30	@040039be
	lsrs	r0, r0, #25	@040039c0
	str	r0, [sp, #28]	@040039c2
	lsls	r0, r7, #31	@040039c4
	lsrs	r0, r0, #24	@040039c6
	str	r0, [sp, #24]	@040039c8
	lsls	r0, r2, #30	@040039ca
	lsrs	r0, r0, #21	@040039cc
	str	r0, [sp, #20]	@040039ce
	movs	r3, r1	@040039d0
	lsls	r0, r5, #30	@040039d2
	lsrs	r1, r0, #19	@040039d4
	lsls	r0, r6, #30	@040039d6
	lsrs	r4, r0, #17	@040039d8
	lsls	r0, r7, #31	@040039da
	lsrs	r0, r0, #16	@040039dc
	str	r0, [sp, #16]	@040039de
	lsls	r0, r2, #30	@040039e0
	lsrs	r0, r0, #13	@040039e2
	str	r0, [sp, #12]	@040039e4
	lsls	r0, r5, #30	@040039e6
	lsrs	r0, r0, #11	@040039e8
	str	r0, [sp, #8]	@040039ea
	lsls	r0, r6, #30	@040039ec
	lsrs	r0, r0, #9	@040039ee
	str	r0, [sp, #4]	@040039f0
	lsls	r0, r7, #31	@040039f2
	lsrs	r0, r0, #8	@040039f4
	str	r0, [sp, #0]	@040039f6
	lsls	r0, r2, #30	@040039f8
	lsrs	r2, r0, #5	@040039fa
	lsls	r0, r5, #30	@040039fc
	lsrs	r5, r0, #3	@040039fe
	lsls	r0, r6, #30	@04003a00
	lsrs	r6, r0, #1	@04003a02
	ldr	r0, [pc, #532]	@04003a04
	lsls	r7, r7, #31	@04003a06
	ldr	r0, [r0, #0]	@04003a08
	blx	L_04002ac0	@04003a0a
	lsls	r4, r1, #28	@04003a0e
	ands	r1, r4	@04003a10
	strb	r5, [r3, #29]	@04003a12
	add	r7, sp, #580	@04003a14
	b.n	L_040037b2	@04003a16
	ldc2l	14, cr3, [lr, #1008]!	@04003a18
	ldr	r1, [r0, #112]	@04003a1c
	movs	r2, #1	@04003a1e
	orrs	r1, r2	@04003a20
	str	r1, [r0, #112]	@04003a22
	ldr	r1, [r0, #112]	@04003a24
	ldr	r2, [sp, #36]	@04003a26
	movs	r3, #6	@04003a28
	bics	r1, r3	@04003a2a
	orrs	r1, r2	@04003a2c
	str	r1, [r0, #112]	@04003a2e
	ldr	r1, [r0, #112]	@04003a30
	ldr	r2, [sp, #32]	@04003a32
	movs	r3, #24	@04003a34
	bics	r1, r3	@04003a36
	orrs	r1, r2	@04003a38
	str	r1, [r0, #112]	@04003a3a
	ldr	r3, [r0, #112]	@04003a3c
	ldr	r1, [sp, #28]	@04003a3e
	movs	r2, #96	@04003a40
	bics	r3, r2	@04003a42
	orrs	r3, r1	@04003a44
	str	r3, [r0, #112]	@04003a46
	ldr	r1, [r0, #112]	@04003a48
	ldr	r2, [sp, #24]	@04003a4a
	movs	r3, #128	@04003a4c
	b.n	L_04003a84	@04003a4e
	ldr	r2, [r0, #112]	@04003a50
	movs	r3, #255	@04003a52
	adds	r3, #1	@04003a54
	orrs	r2, r3	@04003a56
	str	r2, [r0, #112]	@04003a58
	ldr	r2, [r0, #112]	@04003a5a
	movs	r5, #3	@04003a5c
	ldr	r3, [sp, #20]	@04003a5e
	lsls	r5, r5, #9	@04003a60
	bics	r2, r5	@04003a62
	orrs	r2, r3	@04003a64
	str	r2, [r0, #112]	@04003a66
	ldr	r2, [r0, #112]	@04003a68
	lsls	r3, r5, #2	@04003a6a
	bics	r2, r3	@04003a6c
	orrs	r2, r1	@04003a6e
	str	r2, [r0, #112]	@04003a70
	ldr	r1, [r0, #112]	@04003a72
	lsls	r2, r3, #2	@04003a74
	bics	r1, r2	@04003a76
	orrs	r1, r4	@04003a78
	str	r1, [r0, #112]	@04003a7a
	ldr	r1, [r0, #112]	@04003a7c
	ldr	r2, [sp, #16]	@04003a7e
	movs	r3, #1	@04003a80
	lsls	r3, r3, #15	@04003a82
	.thumb_func
L_04003a84:
	bics	r1, r3	@04003a84
	orrs	r1, r2	@04003a86
	.thumb_func
L_04003a88:
	str	r1, [r0, #112]	@04003a88
	.thumb_func
L_04003a8a:
	add	sp, #40	@04003a8a
	pop	{r4, r5, r6, r7, pc}	@04003a8c
	ldr	r1, [r0, #112]	@04003a8e
	movs	r2, #1	@04003a90
	lsls	r2, r2, #16	@04003a92
	orrs	r1, r2	@04003a94
	str	r1, [r0, #112]	@04003a96
	ldr	r1, [r0, #112]	@04003a98
	movs	r3, #3	@04003a9a
	ldr	r2, [sp, #12]	@04003a9c
	lsls	r3, r3, #17	@04003a9e
	bics	r1, r3	@04003aa0
	orrs	r1, r2	@04003aa2
	str	r1, [r0, #112]	@04003aa4
	ldr	r1, [r0, #112]	@04003aa6
	ldr	r2, [sp, #8]	@04003aa8
	lsls	r3, r3, #2	@04003aaa
	bics	r1, r3	@04003aac
	orrs	r1, r2	@04003aae
	str	r1, [r0, #112]	@04003ab0
	ldr	r1, [r0, #112]	@04003ab2
	lsls	r2, r3, #2	@04003ab4
	ldr	r3, [sp, #4]	@04003ab6
	bics	r1, r2	@04003ab8
	orrs	r1, r3	@04003aba
	str	r1, [r0, #112]	@04003abc
	ldr	r1, [r0, #112]	@04003abe
	movs	r3, #1	@04003ac0
	ldr	r2, [sp, #0]	@04003ac2
	lsls	r3, r3, #23	@04003ac4
	b.n	L_04003a84	@04003ac6
	ldr	r1, [r0, #112]	@04003ac8
	movs	r3, #1	@04003aca
	lsls	r3, r3, #24	@04003acc
	orrs	r1, r3	@04003ace
	str	r1, [r0, #112]	@04003ad0
	ldr	r1, [r0, #112]	@04003ad2
	movs	r3, #3	@04003ad4
	lsls	r3, r3, #25	@04003ad6
	bics	r1, r3	@04003ad8
	orrs	r1, r2	@04003ada
	str	r1, [r0, #112]	@04003adc
	ldr	r1, [r0, #112]	@04003ade
	lsls	r2, r3, #2	@04003ae0
	bics	r1, r2	@04003ae2
	orrs	r1, r5	@04003ae4
	str	r1, [r0, #112]	@04003ae6
	ldr	r1, [r0, #112]	@04003ae8
	lsls	r2, r2, #2	@04003aea
	bics	r1, r2	@04003aec
	orrs	r1, r6	@04003aee
	str	r1, [r0, #112]	@04003af0
	ldr	r1, [r0, #112]	@04003af2
	lsls	r1, r1, #1	@04003af4
	lsrs	r1, r1, #1	@04003af6
	orrs	r1, r7	@04003af8
	b.n	L_04003a88	@04003afa
	ldr	r2, [r0, #116]	@04003afc
	movs	r1, #1	@04003afe
	orrs	r2, r1	@04003b00
	str	r2, [r0, #116]	@04003b02
	ldr	r1, [r0, #116]	@04003b04
	ldr	r2, [sp, #36]	@04003b06
	movs	r3, #6	@04003b08
	bics	r1, r3	@04003b0a
	orrs	r1, r2	@04003b0c
	str	r1, [r0, #116]	@04003b0e
	ldr	r1, [r0, #116]	@04003b10
	ldr	r2, [sp, #32]	@04003b12
	movs	r3, #24	@04003b14
	bics	r1, r3	@04003b16
	orrs	r1, r2	@04003b18
	str	r1, [r0, #116]	@04003b1a
	ldr	r1, [r0, #116]	@04003b1c
	ldr	r3, [sp, #28]	@04003b1e
	movs	r2, #96	@04003b20
	bics	r1, r2	@04003b22
	orrs	r1, r3	@04003b24
	str	r1, [r0, #116]	@04003b26
	ldr	r1, [r0, #116]	@04003b28
	ldr	r3, [sp, #24]	@04003b2a
	movs	r2, #128	@04003b2c
	b.n	L_04003b64	@04003b2e
	ldr	r2, [r0, #116]	@04003b30
	movs	r3, #255	@04003b32
	adds	r3, #1	@04003b34
	orrs	r2, r3	@04003b36
	str	r2, [r0, #116]	@04003b38
	ldr	r2, [r0, #116]	@04003b3a
	movs	r5, #3	@04003b3c
	ldr	r3, [sp, #20]	@04003b3e
	lsls	r5, r5, #9	@04003b40
	bics	r2, r5	@04003b42
	orrs	r2, r3	@04003b44
	str	r2, [r0, #116]	@04003b46
	ldr	r2, [r0, #116]	@04003b48
	lsls	r3, r5, #2	@04003b4a
	bics	r2, r3	@04003b4c
	orrs	r2, r1	@04003b4e
	str	r2, [r0, #116]	@04003b50
	ldr	r1, [r0, #116]	@04003b52
	lsls	r2, r3, #2	@04003b54
	bics	r1, r2	@04003b56
	orrs	r1, r4	@04003b58
	str	r1, [r0, #116]	@04003b5a
	ldr	r1, [r0, #116]	@04003b5c
	ldr	r3, [sp, #16]	@04003b5e
	movs	r2, #1	@04003b60
	lsls	r2, r2, #15	@04003b62
	.thumb_func
L_04003b64:
	bics	r1, r2	@04003b64
	orrs	r1, r3	@04003b66
	.thumb_func
L_04003b68:
	str	r1, [r0, #116]	@04003b68
	b.n	L_04003a8a	@04003b6a
	ldr	r1, [r0, #116]	@04003b6c
	movs	r2, #1	@04003b6e
	lsls	r2, r2, #16	@04003b70
	orrs	r1, r2	@04003b72
	str	r1, [r0, #116]	@04003b74
	ldr	r1, [r0, #116]	@04003b76
	movs	r3, #3	@04003b78
	ldr	r2, [sp, #12]	@04003b7a
	lsls	r3, r3, #17	@04003b7c
	bics	r1, r3	@04003b7e
	orrs	r1, r2	@04003b80
	str	r1, [r0, #116]	@04003b82
	ldr	r1, [r0, #116]	@04003b84
	ldr	r2, [sp, #8]	@04003b86
	lsls	r3, r3, #2	@04003b88
	bics	r1, r3	@04003b8a
	orrs	r1, r2	@04003b8c
	str	r1, [r0, #116]	@04003b8e
	ldr	r2, [r0, #116]	@04003b90
	lsls	r1, r3, #2	@04003b92
	ldr	r3, [sp, #4]	@04003b94
	bics	r2, r1	@04003b96
	orrs	r2, r3	@04003b98
	str	r2, [r0, #116]	@04003b9a
	ldr	r1, [r0, #116]	@04003b9c
	movs	r2, #1	@04003b9e
	ldr	r3, [sp, #0]	@04003ba0
	lsls	r2, r2, #23	@04003ba2
	b.n	L_04003b64	@04003ba4
	ldr	r1, [r0, #116]	@04003ba6
	movs	r3, #1	@04003ba8
	lsls	r3, r3, #24	@04003baa
	orrs	r1, r3	@04003bac
	str	r1, [r0, #116]	@04003bae
	ldr	r1, [r0, #116]	@04003bb0
	movs	r3, #3	@04003bb2
	lsls	r3, r3, #25	@04003bb4
	bics	r1, r3	@04003bb6
	orrs	r1, r2	@04003bb8
	str	r1, [r0, #116]	@04003bba
	ldr	r1, [r0, #116]	@04003bbc
	lsls	r2, r3, #2	@04003bbe
	bics	r1, r2	@04003bc0
	orrs	r1, r5	@04003bc2
	str	r1, [r0, #116]	@04003bc4
	ldr	r1, [r0, #116]	@04003bc6
	lsls	r2, r2, #2	@04003bc8
	bics	r1, r2	@04003bca
	orrs	r1, r6	@04003bcc
	str	r1, [r0, #116]	@04003bce
	ldr	r1, [r0, #116]	@04003bd0
	lsls	r1, r1, #1	@04003bd2
	lsrs	r1, r1, #1	@04003bd4
	orrs	r1, r7	@04003bd6
	b.n	L_04003b68	@04003bd8
	ldr	r2, [r0, #120]	@04003bda
	movs	r1, #1	@04003bdc
	orrs	r2, r1	@04003bde
	str	r2, [r0, #120]	@04003be0
	ldr	r1, [r0, #120]	@04003be2
	ldr	r2, [sp, #36]	@04003be4
	movs	r3, #6	@04003be6
	bics	r1, r3	@04003be8
	orrs	r1, r2	@04003bea
	str	r1, [r0, #120]	@04003bec
	ldr	r1, [r0, #120]	@04003bee
	ldr	r2, [sp, #32]	@04003bf0
	movs	r3, #24	@04003bf2
	bics	r1, r3	@04003bf4
	orrs	r1, r2	@04003bf6
	str	r1, [r0, #120]	@04003bf8
	ldr	r1, [r0, #120]	@04003bfa
	ldr	r3, [sp, #28]	@04003bfc
	movs	r2, #96	@04003bfe
	bics	r1, r2	@04003c00
	orrs	r1, r3	@04003c02
	b.n	L_04003c0c	@04003c04
	b.n	L_04003c9c	@04003c06
	b.n	L_04003c5e	@04003c08
	b.n	L_04003c24	@04003c0a
	.thumb_func
L_04003c0c:
	str	r1, [r0, #120]	@04003c0c
	ldr	r1, [r0, #120]	@04003c0e
	ldr	r3, [sp, #24]	@04003c10
	movs	r2, #128	@04003c12
	bics	r1, r2	@04003c14
	orrs	r1, r3	@04003c16
	b.n	L_04003c5a	@04003c18
	.byte 0x00	@04003c1a
	.byte 0x00	@04003c1b
	.word 0x042cb6d0	@04003c1c
	.word 0x042e2a98	@04003c20
	.thumb_func
L_04003c24:
	ldr	r2, [r0, #120]	@04003c24
	movs	r3, #255	@04003c26
	adds	r3, #1	@04003c28
	orrs	r2, r3	@04003c2a
	str	r2, [r0, #120]	@04003c2c
	ldr	r2, [r0, #120]	@04003c2e
	movs	r5, #3	@04003c30
	ldr	r3, [sp, #20]	@04003c32
	lsls	r5, r5, #9	@04003c34
	bics	r2, r5	@04003c36
	orrs	r2, r3	@04003c38
	str	r2, [r0, #120]	@04003c3a
	ldr	r2, [r0, #120]	@04003c3c
	lsls	r3, r5, #2	@04003c3e
	bics	r2, r3	@04003c40
	orrs	r2, r1	@04003c42
	str	r2, [r0, #120]	@04003c44
	ldr	r1, [r0, #120]	@04003c46
	lsls	r2, r3, #2	@04003c48
	bics	r1, r2	@04003c4a
	orrs	r1, r4	@04003c4c
	str	r1, [r0, #120]	@04003c4e
	ldr	r1, [r0, #120]	@04003c50
	movs	r3, #1	@04003c52
	ldr	r2, [sp, #16]	@04003c54
	lsls	r3, r3, #15	@04003c56
	b.n	L_04003c96	@04003c58
	.thumb_func
L_04003c5a:
	str	r1, [r0, #120]	@04003c5a
	b.n	L_04003a8a	@04003c5c
	.thumb_func
L_04003c5e:
	ldr	r1, [r0, #120]	@04003c5e
	movs	r2, #1	@04003c60
	lsls	r2, r2, #16	@04003c62
	orrs	r1, r2	@04003c64
	str	r1, [r0, #120]	@04003c66
	ldr	r1, [r0, #120]	@04003c68
	movs	r3, #3	@04003c6a
	ldr	r2, [sp, #12]	@04003c6c
	lsls	r3, r3, #17	@04003c6e
	bics	r1, r3	@04003c70
	orrs	r1, r2	@04003c72
	str	r1, [r0, #120]	@04003c74
	ldr	r1, [r0, #120]	@04003c76
	ldr	r2, [sp, #8]	@04003c78
	lsls	r3, r3, #2	@04003c7a
	bics	r1, r3	@04003c7c
	orrs	r1, r2	@04003c7e
	str	r1, [r0, #120]	@04003c80
	ldr	r1, [r0, #120]	@04003c82
	ldr	r2, [sp, #4]	@04003c84
	lsls	r3, r3, #2	@04003c86
	bics	r1, r3	@04003c88
	orrs	r1, r2	@04003c8a
	str	r1, [r0, #120]	@04003c8c
	ldr	r1, [r0, #120]	@04003c8e
	ldr	r2, [sp, #0]	@04003c90
	movs	r3, #1	@04003c92
	lsls	r3, r3, #23	@04003c94
	.thumb_func
L_04003c96:
	bics	r1, r3	@04003c96
	orrs	r1, r2	@04003c98
	b.n	L_04003c5a	@04003c9a
	.thumb_func
L_04003c9c:
	ldr	r1, [r0, #120]	@04003c9c
	movs	r3, #1	@04003c9e
	lsls	r3, r3, #24	@04003ca0
	orrs	r1, r3	@04003ca2
	str	r1, [r0, #120]	@04003ca4
	ldr	r1, [r0, #120]	@04003ca6
	movs	r3, #3	@04003ca8
	lsls	r3, r3, #25	@04003caa
	bics	r1, r3	@04003cac
	orrs	r1, r2	@04003cae
	str	r1, [r0, #120]	@04003cb0
	ldr	r1, [r0, #120]	@04003cb2
	lsls	r2, r3, #2	@04003cb4
	bics	r1, r2	@04003cb6
	orrs	r1, r5	@04003cb8
	str	r1, [r0, #120]	@04003cba
	ldr	r1, [r0, #120]	@04003cbc
	lsls	r2, r2, #2	@04003cbe
	bics	r1, r2	@04003cc0
	orrs	r1, r6	@04003cc2
	str	r1, [r0, #120]	@04003cc4
	ldr	r1, [r0, #120]	@04003cc6
	lsls	r1, r1, #1	@04003cc8
	lsrs	r1, r1, #1	@04003cca
	orrs	r1, r7	@04003ccc
	b.n	L_04003c5a	@04003cce
	.thumb_func
L_04003cd0:
	movs	r1, #0	@04003cd0
	cmp	r0, #0	@04003cd2
	bne.n	L_04003ce0	@04003cd4
	ldr	r0, [pc, #372]	@04003cd6
	ldr	r0, [r0, #0]	@04003cd8
	ldr	r0, [r0, #0]	@04003cda
	lsls	r0, r0, #27	@04003cdc
	lsrs	r1, r0, #30	@04003cde
	.thumb_func
L_04003ce0:
	cmp	r1, #0	@04003ce0
	beq.n	L_04003cfc	@04003ce2
	cmp	r1, #1	@04003ce4
	beq.n	L_04003cf4	@04003ce6
	cmp	r1, #2	@04003ce8
	beq.n	L_04003cf8	@04003cea
	cmp	r1, #3	@04003cec
	bne.n	L_04003cfc	@04003cee
	movs	r0, #4	@04003cf0
	bx	lr	@04003cf2
	.thumb_func
L_04003cf4:
	movs	r0, #6	@04003cf4
	bx	lr	@04003cf6
	.thumb_func
L_04003cf8:
	movs	r0, #5	@04003cf8
	bx	lr	@04003cfa
	.thumb_func
L_04003cfc:
	movs	r0, #7	@04003cfc
	bx	lr	@04003cfe
	.thumb_func
L_04003d00:
	push	{r2, r3, r4, r5, r6, r7, lr}	@04003d00
	ldr	r5, [pc, #328]	@04003d02
	movs	r7, r0	@04003d04
	movs	r4, r1	@04003d06
	movs	r6, r2	@04003d08
	cmp	r2, #1	@04003d0a
	bne.n	L_04003d26	@04003d0c
	movs	r0, r7	@04003d0e
	bl	L_04003874	@04003d10
	movs	r0, r7	@04003d14
	bl	L_04003898	@04003d16
	movs	r0, #0	@04003d1a
	str	r0, [r5, #8]	@04003d1c
	movs	r0, r7	@04003d1e
	bl	L_04003cd0	@04003d20
	str	r0, [r5, #12]	@04003d24
	.thumb_func
L_04003d26:
	cmp	r4, #0	@04003d26
	beq.n	L_04003d4e	@04003d28
	ldr	r2, [r4, #0]	@04003d2a
	ldr	r1, [r5, #8]	@04003d2c
	movs	r0, r7	@04003d2e
	bl	L_040038d8	@04003d30
	ldr	r2, [r4, #20]	@04003d34
	ldr	r1, [r4, #12]	@04003d36
	str	r2, [sp, #4]	@04003d38
	str	r1, [sp, #0]	@04003d3a
	ldr	r3, [r4, #4]	@04003d3c
	ldr	r2, [r4, #16]	@04003d3e
	ldr	r1, [r5, #8]	@04003d40
	movs	r0, r7	@04003d42
	bl	L_040039a4	@04003d44
	ldr	r0, [r5, #8]	@04003d48
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04003d4a
	str	r0, [r5, #8]	@04003d4c
	.thumb_func
L_04003d4e:
	cmp	r6, #2	@04003d4e
	bne.n	L_04003d64	@04003d50
	movs	r0, r7	@04003d52
	bl	L_040038aa	@04003d54
	bl	L_04003866	@04003d58
	.thumb_func
L_04003d5c:
	bl	L_040038bc	@04003d5c
	lsls	r0, r0, #30	@04003d60
	bpl.n	L_04003d5c	@04003d62
	.thumb_func
L_04003d64:
	pop	{r2, r3, r4, r5, r6, r7, pc}	@04003d64
	.thumb_func
L_04003d66:
	push	{r2, r3, r4, r5, r6, r7, lr}	@04003d66
	ldr	r5, [pc, #224]	@04003d68
	movs	r7, r0	@04003d6a
	movs	r4, r1	@04003d6c
	movs	r6, r2	@04003d6e
	cmp	r2, #1	@04003d70
	bne.n	L_04003d8c	@04003d72
	movs	r0, r7	@04003d74
	bl	L_04003874	@04003d76
	movs	r0, r7	@04003d7a
	bl	L_04003898	@04003d7c
	movs	r0, #0	@04003d80
	str	r0, [r5, #8]	@04003d82
	movs	r0, r7	@04003d84
	bl	L_04003cd0	@04003d86
	str	r0, [r5, #12]	@04003d8a
	.thumb_func
L_04003d8c:
	cmp	r4, #0	@04003d8c
	beq.n	L_04003db4	@04003d8e
	ldr	r2, [r4, #0]	@04003d90
	ldr	r1, [r5, #12]	@04003d92
	movs	r0, r7	@04003d94
	bl	L_040038d8	@04003d96
	ldr	r2, [r4, #20]	@04003d9a
	ldr	r1, [r4, #12]	@04003d9c
	str	r2, [sp, #4]	@04003d9e
	str	r1, [sp, #0]	@04003da0
	ldr	r3, [r4, #4]	@04003da2
	ldr	r2, [r4, #16]	@04003da4
	ldr	r1, [r5, #12]	@04003da6
	movs	r0, r7	@04003da8
	bl	L_040039a4	@04003daa
	ldr	r0, [r5, #12]	@04003dae
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04003db0
	str	r0, [r5, #12]	@04003db2
	.thumb_func
L_04003db4:
	cmp	r6, #2	@04003db4
	bne.n	L_04003dc2	@04003db6
	movs	r0, r7	@04003db8
	bl	L_040038aa	@04003dba
	bl	L_04003866	@04003dbe
	.thumb_func
L_04003dc2:
	bl	L_040038bc	@04003dc2
	lsls	r0, r0, #30	@04003dc6
	bpl.n	L_04003dc2	@04003dc8
	pop	{r2, r3, r4, r5, r6, r7, pc}	@04003dca
	.thumb_func
L_04003dcc:
	push	{r0, r1, r2, r4, r5, r6, r7, lr}	@04003dcc
	sub	sp, #4	@04003dce
	ldr	r0, [sp, #4]	@04003dd0
	movs	r7, r1	@04003dd2
	movs	r4, #0	@04003dd4
	bl	L_04003cd0	@04003dd6
	movs	r1, #0	@04003dda
	movs	r6, r0	@04003ddc
	mov	r5, sp	@04003dde
	str	r1, [sp, #0]	@04003de0
	b.n	L_04003e0a	@04003de2
	.thumb_func
L_04003de4:
	ldr	r0, [sp, #4]	@04003de4
	movs	r1, r6	@04003de6
	bl	L_04003952	@04003de8
	str	r0, [sp, #0]	@04003dec
	ldrb	r1, [r5, #0]	@04003dee
	ldrb	r0, [r5, #3]	@04003df0
	ldrb	r2, [r5, #2]	@04003df2
	lsls	r1, r1, #24	@04003df4
	orrs	r0, r1	@04003df6
	ldrb	r1, [r5, #1]	@04003df8
	lsls	r2, r2, #8	@04003dfa
	lsls	r1, r1, #16	@04003dfc
	orrs	r1, r2	@04003dfe
	orrs	r0, r1	@04003e00
	lsls	r1, r4, #2	@04003e02
	.inst.n 0x1c64	@ adds	r4, r4, #1	@04003e04
	.inst.n 0x1c76	@ adds	r6, r6, #1	@04003e06
	str	r0, [r7, r1]	@04003e08
	.thumb_func
L_04003e0a:
	ldr	r0, [pc, #64]	@04003e0a
	ldr	r0, [r0, #12]	@04003e0c
	cmp	r6, r0	@04003e0e
	bcs.n	L_04003e18	@04003e10
	ldr	r0, [sp, #12]	@04003e12
	cmp	r4, r0	@04003e14
	bcc.n	L_04003de4	@04003e16
	.thumb_func
L_04003e18:
	pop	{r0, r1, r2, r3, r4, r5, r6, r7, pc}	@04003e18
	.thumb_func
L_04003e1a:
	push	{lr}	@04003e1a
	movs	r3, r0	@04003e1c
	bl	L_04003874	@04003e1e
	movs	r0, r3	@04003e22
	bl	L_04003898	@04003e24
	ldr	r2, [pc, #32]	@04003e28
	movs	r0, #0	@04003e2a
	str	r0, [r2, #8]	@04003e2c
	movs	r0, r3	@04003e2e
	bl	L_04003cd0	@04003e30
	str	r0, [r2, #12]	@04003e34
	pop	{pc}	@04003e36
	.thumb_func
L_04003e38:
	push	{lr}	@04003e38
	bl	L_040038aa	@04003e3a
	bl	L_04003866	@04003e3e
	.thumb_func
L_04003e42:
	bl	L_040038bc	@04003e42
	lsls	r0, r0, #30	@04003e46
	bpl.n	L_04003e42	@04003e48
	pop	{pc}	@04003e4a
	.word 0x042cb6d0	@04003e4c
	.thumb_func
L_04003e50:
	push	{r4, r5, r6, r7, lr}	@04003e50
	ldr	r6, [pc, #44]	@04003e52
	movs	r3, #0	@04003e54
	b.n	L_04003e72	@04003e56
	.thumb_func
L_04003e58:
	adds	r5, r5, r6	@04003e58
	ldrh	r7, [r5, #2]	@04003e5a
	cmp	r7, r1	@04003e5c
	bne.n	L_04003e70	@04003e5e
	cmp	r4, r0	@04003e60
	bne.n	L_04003e70	@04003e62
	ldrh	r4, [r5, #4]	@04003e64
	cmp	r4, r2	@04003e66
	bne.n	L_04003e70	@04003e68
	lsls	r0, r3, #5	@04003e6a
	adds	r0, r0, r6	@04003e6c
	pop	{r4, r5, r6, r7, pc}	@04003e6e
	.thumb_func
L_04003e70:
	.inst.n 0x1c5b	@ adds	r3, r3, #1	@04003e70
	.thumb_func
L_04003e72:
	lsls	r5, r3, #5	@04003e72
	ldrh	r4, [r6, r5]	@04003e74
	cmp	r4, #0	@04003e76
	bne.n	L_04003e58	@04003e78
	movs	r0, #0	@04003e7a
	pop	{r4, r5, r6, r7, pc}	@04003e7c
	.byte 0x00	@04003e7e
	.byte 0x00	@04003e7f
	.word 0x00000064	@04003e80
	.word 0x2200b570	@04003e84
	.word 0x00d34cff	@04003e88
	.word 0x689d191b	@04003e8c
	.word 0x1c5268de	@04003e90
	.word 0x2a31c360	@04003e94
	.word 0x00d2d3f7	@04003e98
	.word 0x191054a0	@04003e9c
	.word 0xbd706041	@04003ea0
	.thumb_func
L_04003ea4:
	push	{r0, r1, r2, r3, r4, r5, r6, lr}	@04003ea4
	ldr	r1, [r0, #0]	@04003ea6
	movs	r5, r0	@04003ea8
	ldr	r4, [r1, #4]	@04003eaa
	movs	r0, #0	@04003eac
	str	r0, [sp, #12]	@04003eae
	str	r0, [sp, #8]	@04003eb0
	str	r0, [sp, #4]	@04003eb2
	ldr	r0, [pc, #980]	@04003eb4
	movs	r2, #1	@04003eb6
	ldrb	r0, [r0, r4]	@04003eb8
	movs	r0, #5	@04003eba
	add	r1, sp, #12	@04003ebc
	str	r0, [sp, #12]	@04003ebe
	movs	r0, r5	@04003ec0
	add	r3, sp, #8	@04003ec2
	str	r2, [sp, #0]	@04003ec4
	bl	L_040000b2	@04003ec6
	ldr	r0, [pc, #960]	@04003eca
	subs	r0, #10	@04003ecc
	ldrb	r0, [r0, r4]	@04003ece
	cmp	r0, #8	@04003ed0
	bcc.n	L_04003eea	@04003ed2
	cmp	r0, #255	@04003ed4
	beq.n	L_04003eea	@04003ed6
	movs	r0, #53	@04003ed8
	movs	r2, #1	@04003eda
	str	r0, [sp, #12]	@04003edc
	movs	r0, r5	@04003ede
	add	r1, sp, #12	@04003ee0
	add	r3, sp, #4	@04003ee2
	str	r2, [sp, #0]	@04003ee4
	bl	L_040000b2	@04003ee6
	.thumb_func
L_04003eea:
	mov	r3, sp	@04003eea
	ldrb	r0, [r3, #4]	@04003eec
	ldrb	r1, [r3, #8]	@04003eee
	add	sp, #16	@04003ef0
	lsls	r0, r0, #8	@04003ef2
	orrs	r0, r1	@04003ef4
	pop	{r4, r5, r6, pc}	@04003ef6
	.thumb_func
L_04003ef8:
	push	{r2, r3, r4, lr}	@04003ef8
	movs	r4, r0	@04003efa
	bl	L_04003898	@04003efc
	movs	r0, r4	@04003f00
	bl	L_04003874	@04003f02
	movs	r2, #0	@04003f06
	movs	r1, #1	@04003f08
	movs	r0, r4	@04003f0a
	movs	r3, r2	@04003f0c
	bl	L_04003830	@04003f0e
	movs	r2, #3	@04003f12
	movs	r1, #0	@04003f14
	movs	r0, r4	@04003f16
	bl	L_040038d8	@04003f18
	movs	r2, #0	@04003f1c
	movs	r1, r2	@04003f1e
	movs	r0, r4	@04003f20
	movs	r3, r2	@04003f22
	str	r2, [sp, #0]	@04003f24
	str	r2, [sp, #4]	@04003f26
	bl	L_040039a4	@04003f28
	movs	r1, #0	@04003f2c
	str	r1, [sp, #0]	@04003f2e
	ldr	r1, [pc, #856]	@04003f30
	movs	r2, #1	@04003f32
	str	r2, [sp, #4]	@04003f34
	lsls	r0, r4, #2	@04003f36
	adds	r1, #15	@04003f38
	ldr	r3, [r1, r0]	@04003f3a
	movs	r2, #0	@04003f3c
	movs	r1, #1	@04003f3e
	movs	r0, r4	@04003f40
	bl	L_040039a4	@04003f42
	movs	r1, #2	@04003f46
	movs	r0, r4	@04003f48
	bl	L_040038c4	@04003f4a
	pop	{r2, r3, r4, pc}	@04003f4e
	.thumb_func
L_04003f50:
	push	{r3, r4, r5, r6, r7, lr}	@04003f50
	movs	r1, r0	@04003f52
	lsls	r2, r0, #2	@04003f54
	ldr	r0, [pc, #820]	@04003f56
	ldr	r5, [pc, #820]	@04003f58
	adds	r0, #51	@04003f5a
	ldr	r0, [r0, r2]	@04003f5c
	ldr	r6, [pc, #820]	@04003f5e
	ldrb	r2, [r0, #24]	@04003f60
	movs	r4, #128	@04003f62
	movs	r7, #8	@04003f64
	cmp	r2, #1	@04003f66
	bne.n	L_04003fba	@04003f68
	ldr	r1, [r0, #68]	@04003f6a
	blx	r1	@04003f6c
	ldr	r2, [r6, #8]	@04003f6e
	movs	r1, #0	@04003f70
	movs	r0, r1	@04003f72
	lsls	r2, r2, #24	@04003f74
	bpl.n	L_04003f84	@04003f76
	ldr	r2, [r6, #8]	@04003f78
	bics	r2, r4	@04003f7a
	str	r2, [r6, #8]	@04003f7c
	.thumb_func
L_04003f7e:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04003f7e
	cmp	r1, #10	@04003f80
	bcc.n	L_04003f7e	@04003f82
	.thumb_func
L_04003f84:
	movs	r1, #195	@04003f84
	lsls	r1, r1, #2	@04003f86
	str	r1, [r6, #0]	@04003f88
	movs	r1, #0	@04003f8a
	.thumb_func
L_04003f8c:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04003f8c
	cmp	r1, #10	@04003f8e
	bcc.n	L_04003f8c	@04003f90
	ldr	r1, [r6, #12]	@04003f92
	orrs	r1, r7	@04003f94
	str	r1, [r6, #12]	@04003f96
	ldr	r1, [r6, #8]	@04003f98
	orrs	r1, r4	@04003f9a
	str	r1, [r6, #8]	@04003f9c
	b.n	L_04003fa6	@04003f9e
	.thumb_func
L_04003fa0:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04003fa0
	cmp	r0, r5	@04003fa2
	bhi.n	L_04003fac	@04003fa4
	.thumb_func
L_04003fa6:
	ldr	r1, [r6, #12]	@04003fa6
	lsls	r1, r1, #30	@04003fa8
	bpl.n	L_04003fa0	@04003faa
	.thumb_func
L_04003fac:
	ldr	r0, [r6, #12]	@04003fac
	orrs	r0, r7	@04003fae
	str	r0, [r6, #12]	@04003fb0
	ldr	r0, [r6, #8]	@04003fb2
	bics	r0, r4	@04003fb4
	str	r0, [r6, #8]	@04003fb6
	pop	{r3, r4, r5, r6, r7, pc}	@04003fb8
	.thumb_func
L_04003fba:
	movs	r0, r1	@04003fba
	bl	L_04003ef8	@04003fbc
	ldr	r2, [r6, #8]	@04003fc0
	movs	r1, #0	@04003fc2
	movs	r0, r1	@04003fc4
	lsls	r2, r2, #24	@04003fc6
	bpl.n	L_04003fd6	@04003fc8
	ldr	r2, [r6, #8]	@04003fca
	bics	r2, r4	@04003fcc
	str	r2, [r6, #8]	@04003fce
	.thumb_func
L_04003fd0:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04003fd0
	cmp	r1, #10	@04003fd2
	bcc.n	L_04003fd0	@04003fd4
	.thumb_func
L_04003fd6:
	movs	r1, #195	@04003fd6
	lsls	r1, r1, #2	@04003fd8
	str	r1, [r6, #0]	@04003fda
	movs	r1, #0	@04003fdc
	.thumb_func
L_04003fde:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04003fde
	cmp	r1, #10	@04003fe0
	bcc.n	L_04003fde	@04003fe2
	ldr	r1, [r6, #12]	@04003fe4
	orrs	r1, r7	@04003fe6
	str	r1, [r6, #12]	@04003fe8
	ldr	r1, [r6, #8]	@04003fea
	orrs	r1, r4	@04003fec
	str	r1, [r6, #8]	@04003fee
	b.n	L_04003ff8	@04003ff0
	.thumb_func
L_04003ff2:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04003ff2
	cmp	r0, r5	@04003ff4
	bhi.n	L_04003fac	@04003ff6
	.thumb_func
L_04003ff8:
	ldr	r1, [r6, #12]	@04003ff8
	lsls	r1, r1, #30	@04003ffa
	bpl.n	L_04003ff2	@04003ffc
	b.n	L_04003fac	@04003ffe
	.thumb_func
L_04004000:
	push	{r0, r4, r5, r6, r7, lr}	@04004000
	ldr	r0, [sp, #0]	@04004002
	ldr	r0, [r0, #0]	@04004004
	ldr	r5, [r0, #4]	@04004006
	bl	L_0400495c	@04004008
	movs	r7, #125	@0400400c
	movs	r4, r0	@0400400e
	lsls	r7, r7, #4	@04004010
	movs	r6, #1	@04004012
	.thumb_func
L_04004014:
	bl	L_0400495c	@04004014
	subs	r0, r0, r4	@04004018
	cmp	r0, r7	@0400401a
	bls.n	L_0400402e	@0400401c
	ldr	r0, [pc, #620]	@0400401e
	subs	r0, #13	@04004020
	str	r6, [r0, #40]	@04004022
	movs	r0, r5	@04004024
	bl	L_04003f50	@04004026
	blx	L_04004b7c	@0400402a
	.thumb_func
L_0400402e:
	ldr	r0, [sp, #0]	@0400402e
	bl	L_04003ea4	@04004030
	ldr	r1, [pc, #596]	@04004034
	subs	r1, #9	@04004036
	ldrb	r2, [r1, r5]	@04004038
	movs	r1, r6	@0400403a
	lsls	r1, r2	@0400403c
	tst	r1, r0	@0400403e
	bne.n	L_04004014	@04004040
	pop	{r3, r4, r5, r6, r7, pc}	@04004042
	.thumb_func
L_04004044:
	push	{r0, r4, r5, r6, r7, lr}	@04004044
	bl	L_0400495c	@04004046
	ldr	r7, [pc, #576]	@0400404a
	movs	r5, #125	@0400404c
	movs	r4, r0	@0400404e
	lsls	r5, r5, #4	@04004050
	movs	r6, #7	@04004052
	subs	r7, #13	@04004054
	.thumb_func
L_04004056:
	bl	L_0400495c	@04004056
	subs	r0, r0, r4	@0400405a
	cmp	r0, r5	@0400405c
	bls.n	L_0400406c	@0400405e
	str	r6, [r7, #40]	@04004060
	ldr	r0, [sp, #0]	@04004062
	bl	L_04003f50	@04004064
	blx	L_04004b7c	@04004068
	.thumb_func
L_0400406c:
	bl	L_040038bc	@0400406c
	lsls	r0, r0, #31	@04004070
	beq.n	L_04004056	@04004072
	pop	{r3, r4, r5, r6, r7, pc}	@04004074
	.thumb_func
L_04004076:
	push	{r2, r3, r4, r5, r6, lr}	@04004076
	ldr	r1, [pc, #528]	@04004078
	movs	r2, #0	@0400407a
	.inst.n 0x1e49	@ subs	r1, r1, #1	@0400407c
	ldrb	r1, [r1, r0]	@0400407e
	str	r2, [sp, #0]	@04004080
	lsls	r0, r0, #2	@04004082
	str	r1, [sp, #4]	@04004084
	ldr	r1, [pc, #516]	@04004086
	movs	r4, #1	@04004088
	adds	r1, #51	@0400408a
	ldr	r0, [r1, r0]	@0400408c
	movs	r2, r4	@0400408e
	movs	r3, #0	@04004090
	add	r1, sp, #4	@04004092
	bl	L_04000180	@04004094
	ldr	r3, [pc, #504]	@04004098
	movs	r1, #0	@0400409a
	ldr	r2, [r3, #8]	@0400409c
	movs	r0, r1	@0400409e
	lsls	r5, r2, #24	@040040a0
	movs	r2, #128	@040040a2
	cmp	r5, #0	@040040a4
	bge.n	L_040040b4	@040040a6
	ldr	r5, [r3, #8]	@040040a8
	bics	r5, r2	@040040aa
	str	r5, [r3, #8]	@040040ac
	.thumb_func
L_040040ae:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@040040ae
	cmp	r1, #10	@040040b0
	bcc.n	L_040040ae	@040040b2
	.thumb_func
L_040040b4:
	movs	r1, #195	@040040b4
	ldr	r5, [pc, #472]	@040040b6
	lsls	r1, r1, #2	@040040b8
	str	r1, [r3, #0]	@040040ba
	movs	r1, #0	@040040bc
	.thumb_func
L_040040be:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@040040be
	cmp	r1, #10	@040040c0
	bcc.n	L_040040be	@040040c2
	ldr	r6, [r3, #12]	@040040c4
	movs	r1, #8	@040040c6
	orrs	r6, r1	@040040c8
	str	r6, [r3, #12]	@040040ca
	ldr	r6, [r3, #8]	@040040cc
	orrs	r6, r2	@040040ce
	str	r6, [r3, #8]	@040040d0
	b.n	L_040040da	@040040d2
	.thumb_func
L_040040d4:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@040040d4
	cmp	r0, r5	@040040d6
	bhi.n	L_040040e0	@040040d8
	.thumb_func
L_040040da:
	ldr	r6, [r3, #12]	@040040da
	lsls	r6, r6, #30	@040040dc
	bpl.n	L_040040d4	@040040de
	.thumb_func
L_040040e0:
	ldr	r0, [r3, #12]	@040040e0
	orrs	r0, r1	@040040e2
	str	r0, [r3, #12]	@040040e4
	ldr	r0, [r3, #8]	@040040e6
	bics	r0, r2	@040040e8
	str	r0, [r3, #8]	@040040ea
	lsls	r0, r4, #24	@040040ec
	lsrs	r0, r0, #24	@040040ee
	pop	{r2, r3, r4, r5, r6, pc}	@040040f0
	.thumb_func
L_040040f2:
	push	{r1, r2, r3, r4, r5, r6, r7, lr}	@040040f2
	ldr	r1, [pc, #404]	@040040f4
	lsls	r5, r0, #2	@040040f6
	.inst.n 0x1e89	@ subs	r1, r1, #2	@040040f8
	ldrb	r1, [r1, r0]	@040040fa
	ldr	r0, [pc, #396]	@040040fc
	movs	r2, #0	@040040fe
	str	r2, [sp, #0]	@04004100
	str	r1, [sp, #4]	@04004102
	movs	r4, #1	@04004104
	adds	r0, #51	@04004106
	ldr	r0, [r0, r5]	@04004108
	movs	r2, r4	@0400410a
	movs	r3, #0	@0400410c
	add	r1, sp, #4	@0400410e
	bl	L_04000180	@04004110
	ldr	r2, [pc, #380]	@04004114
	movs	r1, #0	@04004116
	ldr	r3, [r2, #8]	@04004118
	movs	r0, r1	@0400411a
	lsls	r3, r3, #24	@0400411c
	movs	r6, #128	@0400411e
	cmp	r3, #0	@04004120
	bge.n	L_04004130	@04004122
	ldr	r3, [r2, #8]	@04004124
	bics	r3, r6	@04004126
	str	r3, [r2, #8]	@04004128
	.thumb_func
L_0400412a:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@0400412a
	cmp	r1, #10	@0400412c
	bcc.n	L_0400412a	@0400412e
	.thumb_func
L_04004130:
	movs	r1, #195	@04004130
	ldr	r7, [pc, #348]	@04004132
	lsls	r1, r1, #2	@04004134
	str	r1, [r2, #0]	@04004136
	movs	r1, #0	@04004138
	.thumb_func
L_0400413a:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@0400413a
	cmp	r1, #10	@0400413c
	bcc.n	L_0400413a	@0400413e
	ldr	r1, [r2, #12]	@04004140
	movs	r3, #8	@04004142
	orrs	r1, r3	@04004144
	str	r1, [r2, #12]	@04004146
	ldr	r1, [r2, #8]	@04004148
	orrs	r1, r6	@0400414a
	str	r1, [r2, #8]	@0400414c
	b.n	L_04004156	@0400414e
	.thumb_func
L_04004150:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04004150
	cmp	r0, r7	@04004152
	bhi.n	L_0400415c	@04004154
	.thumb_func
L_04004156:
	ldr	r1, [r2, #12]	@04004156
	lsls	r1, r1, #30	@04004158
	bpl.n	L_04004150	@0400415a
	.thumb_func
L_0400415c:
	ldr	r0, [r2, #12]	@0400415c
	orrs	r0, r3	@0400415e
	str	r0, [r2, #12]	@04004160
	ldr	r0, [r2, #8]	@04004162
	bics	r0, r6	@04004164
	str	r0, [r2, #8]	@04004166
	ldr	r0, [pc, #288]	@04004168
	adds	r0, #51	@0400416a
	ldr	r0, [r0, r5]	@0400416c
	bl	L_04004000	@0400416e
	lsls	r0, r4, #24	@04004172
	lsrs	r0, r0, #24	@04004174
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@04004176
	.thumb_func
L_04004178:
	push	{r0, r1, r4, r5, r6, r7, lr}	@04004178
	sub	sp, #20	@0400417a
	ldr	r0, [sp, #20]	@0400417c
	ldr	r1, [pc, #268]	@0400417e
	ldr	r2, [r0, #0]	@04004180
	movs	r0, #0	@04004182
	str	r0, [sp, #12]	@04004184
	ldr	r0, [r2, #4]	@04004186
	subs	r1, #13	@04004188
	str	r0, [sp, #16]	@0400418a
	ldrb	r1, [r1, r0]	@0400418c
	ldr	r0, [pc, #264]	@0400418e
	cmp	r1, #239	@04004190
	beq.n	L_0400419c	@04004192
	cmp	r1, #194	@04004194
	bne.n	L_0400419c	@04004196
	movs	r0, #125	@04004198
	lsls	r0, r0, #3	@0400419a
	.thumb_func
L_0400419c:
	lsrs	r6, r0, #5	@0400419c
	bl	L_0400495c	@0400419e
	movs	r4, r0	@040041a2
	ldr	r7, [pc, #244]	@040041a4
	movs	r5, #0	@040041a6
	str	r0, [sp, #4]	@040041a8
	b.n	L_04004272	@040041aa
	.thumb_func
L_040041ac:
	ldr	r0, [sp, #20]	@040041ac
	bl	L_04003ea4	@040041ae
	str	r0, [sp, #12]	@040041b2
	lsls	r0, r0, #31	@040041b4
	beq.n	L_04004286	@040041b6
	bl	L_0400495c	@040041b8
	movs	r4, r0	@040041bc
	ldr	r0, [pc, #204]	@040041be
	subs	r0, #13	@040041c0
	ldrb	r0, [r0, #14]	@040041c2
	cmp	r0, #0	@040041c4
	beq.n	L_04004272	@040041c6
	movs	r1, #1	@040041c8
	lsls	r1, r1, #31	@040041ca
	ldr	r0, [r1, #0]	@040041cc
	ldr	r1, [r1, #32]	@040041ce
	orrs	r0, r1	@040041d0
	beq.n	L_04004272	@040041d2
	ldr	r0, [pc, #196]	@040041d4
	cmp	r7, r0	@040041d6
	bne.n	L_040041de	@040041d8
	bl	L_0400496c	@040041da
	.thumb_func
L_040041de:
	bl	L_040049f0	@040041de
	subs	r1, r7, r0	@040041e2
	cmp	r1, r6	@040041e4
	bcs.n	L_040041f4	@040041e6
	cmp	r7, r0	@040041e8
	bcc.n	L_040041f4	@040041ea
	subs	r0, r6, r1	@040041ec
	lsls	r0, r0, #5	@040041ee
	bl	L_04004a02	@040041f0
	.thumb_func
L_040041f4:
	bl	L_0400495c	@040041f4
	str	r0, [sp, #8]	@040041f8
	ldr	r0, [sp, #16]	@040041fa
	bl	L_040040f2	@040041fc
	ldr	r4, [pc, #136]	@04004200
	ldr	r1, [pc, #156]	@04004202
	subs	r4, #13	@04004204
	ldr	r0, [r4, #56]	@04004206
	str	r1, [r0, #0]	@04004208
	ldr	r1, [pc, #152]	@0400420a
	str	r1, [r0, #4]	@0400420c
	ldr	r0, [sp, #16]	@0400420e
	bl	L_04003f50	@04004210
	movs	r1, #1	@04004214
	movs	r0, #0	@04004216
	blx	L_04004bcc	@04004218
	blx	L_04004bd4	@0400421c
	blx	L_04004bdc	@04004220
	ldr	r0, [r4, #60]	@04004224
	blx	L_04004be4	@04004226
	movs	r0, #0	@0400422a
	.thumb_func
L_0400422c:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@0400422c
	cmp	r0, #10	@0400422e
	bcc.n	L_0400422c	@04004230
	movs	r0, #192	@04004232
	blx	L_04004be4	@04004234
	str	r0, [r4, #60]	@04004238
	movs	r1, #1	@0400423a
	movs	r0, #0	@0400423c
	blx	L_04004bec	@0400423e
	blx	L_04004bf4	@04004242
	blx	L_04004bfc	@04004246
	ldr	r0, [sp, #16]	@0400424a
	bl	L_04004076	@0400424c
	ldr	r1, [pc, #76]	@04004250
	ldr	r0, [r4, #56]	@04004252
	subs	r1, #14	@04004254
	str	r1, [r0, #0]	@04004256
	ldr	r1, [pc, #72]	@04004258
	subs	r1, #18	@0400425a
	str	r1, [r0, #4]	@0400425c
	bl	L_0400495c	@0400425e
	movs	r4, r0	@04004262
	bl	L_040049f0	@04004264
	ldr	r1, [sp, #8]	@04004268
	movs	r7, r0	@0400426a
	subs	r0, r4, r1	@0400426c
	adds	r5, r0, r5	@0400426e
	.inst.n 0x1c6d	@ adds	r5, r5, #1	@04004270
	.thumb_func
L_04004272:
	ldr	r0, [sp, #4]	@04004272
	ldr	r1, [sp, #24]	@04004274
	subs	r0, r4, r0	@04004276
	adds	r1, r1, r5	@04004278
	cmp	r0, r1	@0400427a
	bcc.n	L_040041ac	@0400427c
	ldr	r1, [pc, #40]	@0400427e
	ldr	r0, [sp, #12]	@04004280
	cmp	r0, r1	@04004282
	bne.n	L_040042b2	@04004284
	.thumb_func
L_04004286:
	b.n	L_040042ac	@04004286
	.word 0x042d6650	@04004288
	.word 0x042ca51d	@0400428c
	.word 0x0000ffff	@04004290
	.word 0x81000040	@04004294
	.word 0x000009c4	@04004298
	.word 0x007fffff	@0400429c
	.word 0x464f5353	@040042a0
	.word 0x0b1c1c15	@040042a4
	.word 0x00005a5a	@040042a8
	.thumb_func
L_040042ac:
	movs	r0, #1	@040042ac
	.thumb_func
L_040042ae:
	add	sp, #28	@040042ae
	pop	{r4, r5, r6, r7, pc}	@040042b0
	.thumb_func
L_040042b2:
	movs	r0, #0	@040042b2
	b.n	L_040042ae	@040042b4
	.thumb_func
L_040042b6:
	push	{r0, r1, r2, r3, r4, lr}	@040042b6
	movs	r4, r0	@040042b8
	movs	r0, #0	@040042ba
	str	r0, [sp, #12]	@040042bc
	str	r0, [sp, #8]	@040042be
	ldr	r0, [pc, #992]	@040042c0
	ldrb	r0, [r0, r4]	@040042c2
	cmp	r0, #239	@040042c4
	bne.n	L_04004374	@040042c6
	movs	r0, r4	@040042c8
	bl	L_04003898	@040042ca
	movs	r0, r4	@040042ce
	bl	L_04003874	@040042d0
	movs	r2, #0	@040042d4
	movs	r1, r2	@040042d6
	movs	r0, r4	@040042d8
	movs	r3, r2	@040042da
	bl	L_04003830	@040042dc
	movs	r2, #75	@040042e0
	movs	r1, #0	@040042e2
	movs	r0, r4	@040042e4
	bl	L_040038d8	@040042e6
	movs	r2, #0	@040042ea
	movs	r1, r2	@040042ec
	movs	r0, r4	@040042ee
	movs	r3, r2	@040042f0
	str	r2, [sp, #0]	@040042f2
	str	r2, [sp, #4]	@040042f4
	bl	L_040039a4	@040042f6
	movs	r2, #0	@040042fa
	movs	r1, #1	@040042fc
	movs	r0, r4	@040042fe
	movs	r3, #3	@04004300
	str	r2, [sp, #0]	@04004302
	str	r2, [sp, #4]	@04004304
	bl	L_040039a4	@04004306
	movs	r1, #1	@0400430a
	movs	r2, #0	@0400430c
	str	r1, [sp, #0]	@0400430e
	movs	r1, #7	@04004310
	movs	r0, r4	@04004312
	movs	r3, #3	@04004314
	str	r2, [sp, #4]	@04004316
	bl	L_040039a4	@04004318
	movs	r1, #1	@0400431c
	movs	r2, #0	@0400431e
	str	r1, [sp, #0]	@04004320
	movs	r1, #8	@04004322
	movs	r0, r4	@04004324
	movs	r3, #3	@04004326
	str	r2, [sp, #4]	@04004328
	bl	L_040039a4	@0400432a
	movs	r0, r4	@0400432e
	bl	L_040038aa	@04004330
	bl	L_04003866	@04004334
	movs	r0, r4	@04004338
	bl	L_04004044	@0400433a
	movs	r0, r4	@0400433e
	bl	L_040038aa	@04004340
	movs	r1, #7	@04004344
	movs	r0, r4	@04004346
	bl	L_04003952	@04004348
	str	r0, [sp, #12]	@0400434c
	movs	r1, #8	@0400434e
	movs	r0, r4	@04004350
	bl	L_04003952	@04004352
	str	r0, [sp, #8]	@04004356
	movs	r0, r4	@04004358
	bl	L_04003ef8	@0400435a
	ldr	r0, [pc, #840]	@0400435e
	movs	r2, #4	@04004360
	add	r1, sp, #12	@04004362
	blx	L_04004c04	@04004364
	ldr	r0, [pc, #828]	@04004368
	movs	r2, #4	@0400436a
	.inst.n 0x1f00	@ subs	r0, r0, #4	@0400436c
	add	r1, sp, #8	@0400436e
	blx	L_04004c04	@04004370
	.thumb_func
L_04004374:
	movs	r0, #1	@04004374
	add	sp, #16	@04004376
	pop	{r4, pc}	@04004378
	ldr	r0, [pc, #808]	@0400437a
	ldrb	r0, [r0, #0]	@0400437c
	cmp	r0, #239	@0400437e
	bne.n	L_04004386	@04004380
	movs	r0, #1	@04004382
	bx	lr	@04004384
	.thumb_func
L_04004386:
	movs	r0, #0	@04004386
	bx	lr	@04004388
	.thumb_func
L_0400438a:
	push	{r1, r2, r3, r4, r5, r6, r7, lr}	@0400438a
	movs	r4, r0	@0400438c
	movs	r5, r1	@0400438e
	movs	r6, r2	@04004390
	movs	r7, r3	@04004392
	bl	L_040038d0	@04004394
	movs	r0, r4	@04004398
	bl	L_04003898	@0400439a
	movs	r0, r4	@0400439e
	bl	L_04003874	@040043a0
	movs	r2, #0	@040043a4
	movs	r1, r2	@040043a6
	movs	r0, r4	@040043a8
	movs	r3, r2	@040043aa
	bl	L_04003830	@040043ac
	movs	r2, #159	@040043b0
	movs	r1, #0	@040043b2
	movs	r0, r4	@040043b4
	bl	L_040038d8	@040043b6
	movs	r2, #0	@040043ba
	movs	r1, r2	@040043bc
	movs	r0, r4	@040043be
	movs	r3, r2	@040043c0
	str	r2, [sp, #0]	@040043c2
	str	r2, [sp, #4]	@040043c4
	bl	L_040039a4	@040043c6
	movs	r1, #1	@040043ca
	movs	r2, #0	@040043cc
	str	r1, [sp, #0]	@040043ce
	movs	r1, #7	@040043d0
	movs	r0, r4	@040043d2
	movs	r3, #2	@040043d4
	str	r2, [sp, #4]	@040043d6
	bl	L_040039a4	@040043d8
	movs	r0, r4	@040043dc
	bl	L_040038aa	@040043de
	bl	L_04003866	@040043e2
	movs	r0, r4	@040043e6
	bl	L_04004044	@040043e8
	movs	r0, r4	@040043ec
	bl	L_040038aa	@040043ee
	movs	r1, #7	@040043f2
	movs	r0, r4	@040043f4
	bl	L_04003952	@040043f6
	lsrs	r1, r0, #24	@040043fa
	strb	r1, [r5, #0]	@040043fc
	lsrs	r1, r0, #16	@040043fe
	lsrs	r0, r0, #8	@04004400
	strb	r1, [r6, #0]	@04004402
	strb	r0, [r7, #0]	@04004404
	movs	r0, r4	@04004406
	bl	L_04003ef8	@04004408
	movs	r0, #1	@0400440c
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@0400440e
	.thumb_func
L_04004410:
	push	{r1, r2, r3, r4, r5, r6, r7, lr}	@04004410
	ldr	r6, [pc, #656]	@04004412
	movs	r4, r0	@04004414
	movs	r0, #1	@04004416
	str	r0, [r6, #36]	@04004418
	movs	r0, #0	@0400441a
	.thumb_func
L_0400441c:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@0400441c
	lsls	r0, r0, #24	@0400441e
	lsrs	r0, r0, #24	@04004420
	cmp	r0, #100	@04004422
	bcc.n	L_0400441c	@04004424
	ldr	r0, [pc, #636]	@04004426
	adds	r0, #72	@04004428
	str	r0, [r6, #56]	@0400442a
	movs	r0, r4	@0400442c
	bl	L_040007cc	@0400442e
	ldr	r7, [pc, #624]	@04004432
	movs	r0, #0	@04004434
	adds	r7, #13	@04004436
	strb	r0, [r7, r4]	@04004438
	movs	r0, r4	@0400443a
	add	r2, sp, #4	@0400443c
	add	r1, sp, #8	@0400443e
	mov	r3, sp	@04004440
	bl	L_0400438a	@04004442
	cmp	r0, #1	@04004446
	bne.n	L_04004544	@04004448
	mov	r3, sp	@0400444a
	ldrb	r2, [r3, #0]	@0400444c
	ldrb	r1, [r3, #4]	@0400444e
	ldrb	r0, [r3, #8]	@04004450
	bl	L_04003e50	@04004452
	cmp	r0, #0	@04004456
	beq.n	L_04004544	@04004458
	ldrh	r1, [r0, #6]	@0400445a
	movs	r2, r7	@0400445c
	subs	r2, #10	@0400445e
	strb	r1, [r2, r4]	@04004460
	ldrh	r1, [r0, #8]	@04004462
	.inst.n 0x1c52	@ adds	r2, r2, #1	@04004464
	lsls	r5, r4, #2	@04004466
	strb	r1, [r2, r4]	@04004468
	ldrh	r1, [r0, #10]	@0400446a
	.inst.n 0x1c52	@ adds	r2, r2, #1	@0400446c
	strb	r1, [r2, r4]	@0400446e
	ldrh	r1, [r0, #12]	@04004470
	.inst.n 0x1c52	@ adds	r2, r2, #1	@04004472
	strb	r1, [r2, r4]	@04004474
	ldrh	r1, [r0, #14]	@04004476
	.inst.n 0x1c52	@ adds	r2, r2, #1	@04004478
	strb	r1, [r2, r4]	@0400447a
	ldrh	r1, [r0, #16]	@0400447c
	.inst.n 0x1c52	@ adds	r2, r2, #1	@0400447e
	adds	r3, r2, #1	@04004480
	strb	r1, [r2, r4]	@04004482
	ldrb	r1, [r0, #22]	@04004484
	.inst.n 0x1c92	@ adds	r2, r2, #2	@04004486
	strb	r1, [r3, r4]	@04004488
	ldrb	r1, [r0, #23]	@0400448a
	subs	r3, #9	@0400448c
	strb	r1, [r2, r4]	@0400448e
	ldrh	r1, [r0, #0]	@04004490
	subs	r2, #9	@04004492
	strb	r1, [r3, r4]	@04004494
	ldrh	r1, [r0, #2]	@04004496
	strb	r1, [r2, r4]	@04004498
	ldrh	r1, [r0, #4]	@0400449a
	.inst.n 0x1c52	@ adds	r2, r2, #1	@0400449c
	strb	r1, [r2, r4]	@0400449e
	ldrh	r1, [r0, #18]	@040044a0
	adds	r2, #9	@040044a2
	strb	r1, [r2, r4]	@040044a4
	ldrh	r1, [r0, #20]	@040044a6
	.inst.n 0x1c52	@ adds	r2, r2, #1	@040044a8
	strb	r1, [r2, r4]	@040044aa
	ldr	r1, [r0, #28]	@040044ac
	adds	r2, #20	@040044ae
	str	r1, [r2, r5]	@040044b0
	ldr	r1, [r0, #24]	@040044b2
	cmp	r4, #0	@040044b4
	ldr	r2, [r1, #12]	@040044b6
	str	r2, [r6, #48]	@040044b8
	ldr	r1, [r1, #24]	@040044ba
	str	r1, [r6, #44]	@040044bc
	bne.n	L_040044c8	@040044be
	ldr	r1, [r0, #28]	@040044c0
	ldr	r1, [r1, #4]	@040044c2
	str	r1, [r6, #20]	@040044c4
	b.n	L_040044d2	@040044c6
	.thumb_func
L_040044c8:
	cmp	r4, #1	@040044c8
	bne.n	L_040044d2	@040044ca
	ldr	r1, [r0, #28]	@040044cc
	ldr	r1, [r1, #4]	@040044ce
	str	r1, [r6, #24]	@040044d0
	.thumb_func
L_040044d2:
	ldr	r0, [r0, #28]	@040044d2
	cmp	r0, #0	@040044d4
	beq.n	L_04004508	@040044d6
	ldr	r0, [r0, #0]	@040044d8
	cmp	r0, #1	@040044da
	bne.n	L_04004508	@040044dc
	ldr	r0, [pc, #460]	@040044de
	ldr	r2, [r0, #44]	@040044e0
	movs	r1, #1	@040044e2
	lsls	r1, r1, #10	@040044e4
	orrs	r2, r1	@040044e6
	str	r2, [r0, #44]	@040044e8
	ldr	r2, [r0, #20]	@040044ea
	orrs	r2, r1	@040044ec
	str	r2, [r0, #20]	@040044ee
	ldr	r2, [r0, #28]	@040044f0
	orrs	r2, r1	@040044f2
	str	r2, [r0, #28]	@040044f4
	ldr	r2, [r0, #24]	@040044f6
	orrs	r2, r1	@040044f8
	str	r2, [r0, #24]	@040044fa
	ldr	r2, [r0, #36]	@040044fc
	orrs	r2, r1	@040044fe
	str	r2, [r0, #36]	@04004500
	ldr	r2, [r0, #32]	@04004502
	orrs	r2, r1	@04004504
	str	r2, [r0, #32]	@04004506
	.thumb_func
L_04004508:
	movs	r0, r4	@04004508
	bl	L_040042b6	@0400450a
	movs	r1, #15	@0400450e
	lsls	r1, r1, #7	@04004510
	movs	r0, r4	@04004512
	bl	L_040038c4	@04004514
	movs	r2, #0	@04004518
	movs	r1, r4	@0400451a
	movs	r0, r2	@0400451c
	movs	r3, r2	@0400451e
	bl	L_04000980	@04004520
	ldr	r6, [pc, #380]	@04004524
	adds	r6, #64	@04004526
	cmp	r0, #0	@04004528
	str	r0, [r6, r5]	@0400452a
	beq.n	L_04004544	@0400452c
	bl	L_0400091a	@0400452e
	ldr	r0, [r6, r5]	@04004532
	ldrb	r0, [r0, #24]	@04004534
	strb	r0, [r7, r4]	@04004536
	movs	r0, r4	@04004538
	bl	L_04003f50	@0400453a
	movs	r0, #1	@0400453e
	.thumb_func
L_04004540:
	pop	{r1, r2, r3, r4, r5, r6, r7, pc}	@04004540
	.byte 0xff	@04004542
	.byte 0xe7	@04004543
	.thumb_func
L_04004544:
	movs	r0, #0	@04004544
	b.n	L_04004540	@04004546
	ldr	r1, [pc, #344]	@04004548
	movs	r0, #0	@0400454a
	str	r0, [r1, #36]	@0400454c
	bx	lr	@0400454e
	bx	lr	@04004550
	push	{r4, lr}	@04004552
	ldr	r4, [pc, #332]	@04004554
	ldrb	r4, [r4, r0]	@04004556
	strb	r4, [r1, #0]	@04004558
	ldr	r1, [pc, #328]	@0400455a
	.inst.n 0x1c49	@ adds	r1, r1, #1	@0400455c
	ldrb	r1, [r1, r0]	@0400455e
	strb	r1, [r2, #0]	@04004560
	ldr	r1, [pc, #320]	@04004562
	.inst.n 0x1c89	@ adds	r1, r1, #2	@04004564
	ldrb	r0, [r1, r0]	@04004566
	strb	r0, [r3, #0]	@04004568
	movs	r0, #1	@0400456a
	pop	{r4, pc}	@0400456c
	.thumb_func
L_0400456e:
	push	{r1, r2, r3, r4, r5, r6, r7, lr}	@0400456e
	movs	r6, r0	@04004570
	movs	r0, #0	@04004572
	str	r0, [sp, #4]	@04004574
	movs	r5, r2	@04004576
	add	r0, sp, #4	@04004578
	blx	L_04004c0c	@0400457a
	movs	r3, r5	@0400457e
	movs	r1, r6	@04004580
	movs	r0, #0	@04004582
	add	r2, sp, #4	@04004584
	bl	L_04004a76	@04004586
	movs	r4, #0	@0400458a
	add	r7, sp, #4	@0400458c
	str	r0, [sp, #0]	@0400458e
	b.n	L_040045a6	@04004590
	.thumb_func
L_04004592:
	ldrb	r0, [r6, r4]	@04004592
	ldrb	r1, [r7, r4]	@04004594
	cmp	r1, r0	@04004596
	beq.n	L_040045a4	@04004598
	ldr	r1, [pc, #264]	@0400459a
	movs	r0, #5	@0400459c
	str	r0, [r1, #40]	@0400459e
	blx	L_04004b7c	@040045a0
	.thumb_func
L_040045a4:
	.inst.n 0x1c64	@ adds	r4, r4, #1	@040045a4
	.thumb_func
L_040045a6:
	cmp	r4, r5	@040045a6
	bcc.n	L_04004592	@040045a8
	ldr	r0, [sp, #0]	@040045aa
	b.n	L_04004540	@040045ac
	.thumb_func
L_040045ae:
	push	{r4, r5, r6, r7, lr}	@040045ae
	movs	r6, r0	@040045b0
	movs	r4, r1	@040045b2
	sub	sp, #44	@040045b4
	movs	r5, r2	@040045b6
	movs	r1, #40	@040045b8
	add	r0, sp, #4	@040045ba
	blx	L_04004c14	@040045bc
	movs	r2, r5	@040045c0
	movs	r1, r4	@040045c2
	add	r0, sp, #4	@040045c4
	blx	L_04004c0c	@040045c6
	movs	r3, r5	@040045ca
	movs	r1, r6	@040045cc
	movs	r0, #0	@040045ce
	add	r2, sp, #4	@040045d0
	bl	L_04004b14	@040045d2
	movs	r4, #0	@040045d6
	add	r7, sp, #4	@040045d8
	str	r0, [sp, #0]	@040045da
	b.n	L_040045f2	@040045dc
	.thumb_func
L_040045de:
	ldrb	r0, [r6, r4]	@040045de
	ldrb	r1, [r7, r4]	@040045e0
	cmp	r1, r0	@040045e2
	beq.n	L_040045f0	@040045e4
	ldr	r1, [pc, #188]	@040045e6
	movs	r0, #5	@040045e8
	str	r0, [r1, #40]	@040045ea
	blx	L_04004b7c	@040045ec
	.thumb_func
L_040045f0:
	.inst.n 0x1c64	@ adds	r4, r4, #1	@040045f0
	.thumb_func
L_040045f2:
	cmp	r4, r5	@040045f2
	bcc.n	L_040045de	@040045f4
	ldr	r0, [sp, #0]	@040045f6
	add	sp, #44	@040045f8
	pop	{r4, r5, r6, r7, pc}	@040045fa
	push	{r0, r1, r4, r5, r6, r7, lr}	@040045fc
	movs	r4, r0	@040045fe
	sub	sp, #4	@04004600
	movs	r0, #192	@04004602
	add	r6, sp, #8	@04004604
	blx	L_04004be4	@04004606
	ldr	r5, [pc, #152]	@0400460a
	movs	r1, #1	@0400460c
	str	r0, [r5, #60]	@0400460e
	movs	r0, #0	@04004610
	blx	L_04004bec	@04004612
	blx	L_04004bf4	@04004616
	blx	L_04004bfc	@0400461a
	ldrh	r7, [r4, #0]	@0400461e
	movs	r1, #1	@04004620
	movs	r0, #0	@04004622
	blx	L_04004bcc	@04004624
	blx	L_04004bd4	@04004628
	blx	L_04004bdc	@0400462c
	ldr	r0, [r5, #60]	@04004630
	blx	L_04004be4	@04004632
	mov	r3, sp	@04004636
	ldrh	r0, [r3, #8]	@04004638
	cmp	r7, r0	@0400463a
	beq.n	L_0400469e	@0400463c
	bics	r0, r7	@0400463e
	bne.n	L_040046b4	@04004640
	movs	r0, #192	@04004642
	blx	L_04004be4	@04004644
	str	r0, [r5, #60]	@04004648
	movs	r1, #1	@0400464a
	movs	r0, #0	@0400464c
	blx	L_04004bec	@0400464e
	blx	L_04004bf4	@04004652
	blx	L_04004bfc	@04004656
	movs	r0, #0	@0400465a
	strb	r0, [r5, #14]	@0400465c
	movs	r0, r5	@0400465e
	adds	r0, #64	@04004660
	ldr	r0, [r0, #0]	@04004662
	movs	r3, r6	@04004664
	ldr	r7, [r0, #36]	@04004666
	movs	r2, #2	@04004668
	movs	r1, r4	@0400466a
	blx	r7	@0400466c
	movs	r0, #0	@0400466e
	bl	L_04003f50	@04004670
	ldr	r0, [r5, #56]	@04004674
	movs	r1, #0	@04004676
	str	r1, [r0, #0]	@04004678
	ldr	r1, [pc, #52]	@0400467a
	str	r1, [r0, #4]	@0400467c
	movs	r1, #1	@0400467e
	movs	r0, #0	@04004680
	blx	L_04004bcc	@04004682
	blx	L_04004bd4	@04004686
	blx	L_04004bdc	@0400468a
	ldr	r0, [r5, #60]	@0400468e
	blx	L_04004be4	@04004690
	ldrh	r0, [r4, #0]	@04004694
	mov	r3, sp	@04004696
	ldrh	r1, [r3, #8]	@04004698
	cmp	r0, r1	@0400469a
	bne.n	L_040046b4	@0400469c
	.thumb_func
L_0400469e:
	movs	r0, #1	@0400469e
	b.n	L_04004540	@040046a0
	.byte 0x00	@040046a2
	.byte 0x00	@040046a3
	.word 0x042ca510	@040046a4
	.word 0x042d6648	@040046a8
	.word 0x8c000100	@040046ac
	.word 0x4d534f46	@040046b0
	.thumb_func
L_040046b4:
	movs	r0, #0	@040046b4
	b.n	L_04004540	@040046b6
	push	{r4, r5, r6, lr}	@040046b8
	ldr	r5, [pc, #1020]	@040046ba
	ldr	r2, [pc, #1020]	@040046bc
	ldr	r1, [r5, #56]	@040046be
	ldr	r4, [r5, #16]	@040046c0
	ldmia	r1, {r1, r3}	@040046c2
	movs	r0, #0	@040046c4
	eors	r3, r1	@040046c6
	cmp	r3, r2	@040046c8
	bne.n	L_040046ce	@040046ca
	movs	r0, r1	@040046cc
	.thumb_func
L_040046ce:
	ldr	r1, [pc, #1008]	@040046ce
	cmp	r0, r1	@040046d0
	beq.n	L_040046dc	@040046d2
	ldr	r1, [pc, #1000]	@040046d4
	subs	r1, #11	@040046d6
	cmp	r0, r1	@040046d8
	bne.n	L_040046f4	@040046da
	.thumb_func
L_040046dc:
	movs	r0, r4	@040046dc
	bl	L_040040f2	@040046de
	movs	r0, r4	@040046e2
	bl	L_04003f50	@040046e4
	ldr	r1, [pc, #980]	@040046e8
	ldr	r0, [r5, #56]	@040046ea
	.inst.n 0x1cc9	@ adds	r1, r1, #3	@040046ec
	str	r1, [r0, #0]	@040046ee
	ldr	r1, [pc, #976]	@040046f0
	str	r1, [r0, #4]	@040046f2
	.thumb_func
L_040046f4:
	pop	{r4, r5, r6, pc}	@040046f4
	push	{r4, r5, r6, lr}	@040046f6
	ldr	r4, [pc, #956]	@040046f8
	ldr	r6, [pc, #960]	@040046fa
	ldr	r0, [r4, #56]	@040046fc
	ldr	r5, [r4, #16]	@040046fe
	ldmia	r0, {r0, r1}	@04004700
	eors	r1, r0	@04004702
	cmp	r1, r6	@04004704
	bne.n	L_04004774	@04004706
	ldr	r1, [pc, #948]	@04004708
	.inst.n 0x1cc9	@ adds	r1, r1, #3	@0400470a
	cmp	r0, r1	@0400470c
	bne.n	L_04004774	@0400470e
	movs	r0, #192	@04004710
	blx	L_04004be4	@04004712
	str	r0, [r4, #60]	@04004716
	movs	r1, #1	@04004718
	movs	r0, #0	@0400471a
	blx	L_04004bec	@0400471c
	blx	L_04004bf4	@04004720
	blx	L_04004bfc	@04004724
	ldr	r0, [r4, #60]	@04004728
	movs	r1, #192	@0400472a
	eors	r0, r1	@0400472c
	strb	r0, [r4, #14]	@0400472e
	movs	r0, r5	@04004730
	bl	L_04004076	@04004732
	ldr	r1, [pc, #904]	@04004736
	ldr	r0, [r4, #56]	@04004738
	subs	r1, #11	@0400473a
	str	r1, [r0, #0]	@0400473c
	ldr	r1, [pc, #900]	@0400473e
	subs	r1, #18	@04004740
	str	r1, [r0, #4]	@04004742
	movs	r1, r4	@04004744
	lsls	r0, r5, #2	@04004746
	adds	r1, #64	@04004748
	ldr	r0, [r1, r0]	@0400474a
	ldr	r1, [pc, #888]	@0400474c
	bl	L_04004178	@0400474e
	movs	r0, r5	@04004752
	bl	L_04003f50	@04004754
	ldr	r0, [r4, #56]	@04004758
	movs	r1, #0	@0400475a
	stmia	r0!, {r1, r6}	@0400475c
	movs	r1, #1	@0400475e
	movs	r0, #0	@04004760
	blx	L_04004bcc	@04004762
	blx	L_04004bd4	@04004766
	blx	L_04004bdc	@0400476a
	ldr	r0, [r4, #60]	@0400476e
	blx	L_04004be4	@04004770
	.thumb_func
L_04004774:
	pop	{r4, r5, r6, pc}	@04004774
	push	{r3, r4, r5, r6, r7, lr}	@04004776
	movs	r4, r0	@04004778
	movs	r6, r1	@0400477a
	lsls	r0, r0, #30	@0400477c
	lsrs	r0, r0, #30	@0400477e
	movs	r1, #4	@04004780
	movs	r5, r2	@04004782
	subs	r7, r1, r0	@04004784
	cmp	r7, #4	@04004786
	beq.n	L_040047e2	@04004788
	cmp	r7, r5	@0400478a
	bcs.n	L_0400479a	@0400478c
	movs	r2, r7	@0400478e
	movs	r1, r6	@04004790
	movs	r0, r4	@04004792
	bl	L_0400456e	@04004794
	b.n	L_040047ca	@04004798
	.thumb_func
L_0400479a:
	movs	r2, r5	@0400479a
	movs	r1, r6	@0400479c
	movs	r0, r4	@0400479e
	bl	L_0400456e	@040047a0
	adds	r4, r4, r5	@040047a4
	adds	r6, r6, r5	@040047a6
	movs	r5, #0	@040047a8
	b.n	L_040047e6	@040047aa
	.thumb_func
L_040047ac:
	lsls	r1, r4, #24	@040047ac
	lsrs	r1, r1, #24	@040047ae
	movs	r0, #255	@040047b0
	adds	r1, #32	@040047b2
	adds	r0, #1	@040047b4
	cmp	r1, r0	@040047b6
	bls.n	L_040047d2	@040047b8
	subs	r0, r0, r4	@040047ba
	lsls	r7, r0, #24	@040047bc
	lsrs	r7, r7, #24	@040047be
	movs	r2, r7	@040047c0
	movs	r1, r6	@040047c2
	movs	r0, r4	@040047c4
	bl	L_040045ae	@040047c6
	.thumb_func
L_040047ca:
	adds	r4, r4, r7	@040047ca
	adds	r6, r6, r7	@040047cc
	subs	r5, r5, r7	@040047ce
	b.n	L_040047e2	@040047d0
	.thumb_func
L_040047d2:
	movs	r2, #32	@040047d2
	movs	r1, r6	@040047d4
	movs	r0, r4	@040047d6
	bl	L_040045ae	@040047d8
	adds	r4, #32	@040047dc
	adds	r6, #32	@040047de
	subs	r5, #32	@040047e0
	.thumb_func
L_040047e2:
	cmp	r5, #32	@040047e2
	bcs.n	L_040047ac	@040047e4
	.thumb_func
L_040047e6:
	lsrs	r0, r5, #2	@040047e6
	cmp	r0, #0	@040047e8
	ble.n	L_04004824	@040047ea
	lsls	r7, r0, #2	@040047ec
	lsls	r1, r4, #24	@040047ee
	lsrs	r1, r1, #24	@040047f0
	movs	r0, #255	@040047f2
	adds	r1, r1, r7	@040047f4
	adds	r0, #1	@040047f6
	cmp	r1, r0	@040047f8
	bls.n	L_04004812	@040047fa
	subs	r0, r0, r4	@040047fc
	lsls	r7, r0, #24	@040047fe
	lsrs	r7, r7, #24	@04004800
	movs	r2, r7	@04004802
	movs	r1, r6	@04004804
	movs	r0, r4	@04004806
	bl	L_040045ae	@04004808
	adds	r4, r4, r7	@0400480c
	adds	r6, r6, r7	@0400480e
	b.n	L_04004820	@04004810
	.thumb_func
L_04004812:
	movs	r2, r7	@04004812
	movs	r1, r6	@04004814
	movs	r0, r4	@04004816
	bl	L_040045ae	@04004818
	adds	r4, r7, r4	@0400481c
	adds	r6, r7, r6	@0400481e
	.thumb_func
L_04004820:
	subs	r5, r5, r7	@04004820
	b.n	L_040047e6	@04004822
	.thumb_func
L_04004824:
	cmp	r5, #0	@04004824
	beq.n	L_04004832	@04004826
	movs	r2, r5	@04004828
	movs	r1, r6	@0400482a
	movs	r0, r4	@0400482c
	bl	L_0400456e	@0400482e
	.thumb_func
L_04004832:
	movs	r0, #1	@04004832
	pop	{r3, r4, r5, r6, r7, pc}	@04004834
	ldr	r0, [pc, #640]	@04004836
	ldr	r1, [pc, #640]	@04004838
	ldr	r0, [r0, #56]	@0400483a
	ldmia	r0, {r0, r2}	@0400483c
	eors	r0, r2	@0400483e
	bx	lr	@04004840
	ldr	r0, [pc, #628]	@04004842
	ldr	r1, [pc, #628]	@04004844
	ldr	r0, [r0, #56]	@04004846
	ldmia	r0, {r0, r2}	@04004848
	eors	r0, r2	@0400484a
	bx	lr	@0400484c
	ldrh	r0, [r0, #0]	@0400484e
	bx	lr	@04004850
	push	{r4, lr}	@04004852
	movs	r3, #0	@04004854
	b.n	L_0400485e	@04004856
	.thumb_func
L_04004858:
	ldrb	r4, [r0, r3]	@04004858
	strb	r4, [r1, r3]	@0400485a
	.inst.n 0x1c5b	@ adds	r3, r3, #1	@0400485c
	.thumb_func
L_0400485e:
	cmp	r3, r2	@0400485e
	bcc.n	L_04004858	@04004860
	movs	r0, #1	@04004862
	pop	{r4, pc}	@04004864
	movs	r1, r0	@04004866
	ldr	r0, [pc, #588]	@04004868
	push	{r4, lr}	@0400486a
	adds	r0, #64	@0400486c
	ldr	r0, [r0, #0]	@0400486e
	movs	r4, #0	@04004870
	ldr	r3, [r0, #64]	@04004872
	movs	r2, r4	@04004874
	blx	r3	@04004876
	movs	r0, r4	@04004878
	bl	L_04003f50	@0400487a
	pop	{r4, pc}	@0400487e
	bx	lr	@04004880
	.thumb_func
L_04004882:
	push	{r4, r5, r6, lr}	@04004882
	subs	r4, r1, r0	@04004884
	movs	r5, r0	@04004886
	movs	r6, #0	@04004888
	.inst.n 0x1c64	@ adds	r4, r4, #1	@0400488a
	movs	r0, r6	@0400488c
	bl	L_04003f50	@0400488e
	ldr	r0, [pc, #548]	@04004892
	movs	r2, r4	@04004894
	adds	r0, #64	@04004896
	ldr	r0, [r0, #0]	@04004898
	movs	r1, r5	@0400489a
	ldr	r3, [r0, #60]	@0400489c
	blx	r3	@0400489e
	cmp	r0, #0	@040048a0
	beq.n	L_040048ae	@040048a2
	movs	r0, r6	@040048a4
	bl	L_04003f50	@040048a6
	blx	L_04004b7c	@040048aa
	.thumb_func
L_040048ae:
	movs	r0, r6	@040048ae
	bl	L_04003f50	@040048b0
	movs	r0, #1	@040048b4
	pop	{r4, r5, r6, pc}	@040048b6
	ldr	r1, [pc, #508]	@040048b8
	ldr	r2, [pc, #512]	@040048ba
	ldr	r1, [r1, #56]	@040048bc
	movs	r0, #0	@040048be
	ldmia	r1, {r1, r3}	@040048c0
	eors	r3, r1	@040048c2
	cmp	r3, r2	@040048c4
	bne.n	L_040048ca	@040048c6
	movs	r0, r1	@040048c8
	.thumb_func
L_040048ca:
	ldr	r1, [pc, #500]	@040048ca
	cmp	r0, r1	@040048cc
	beq.n	L_040048e0	@040048ce
	ldr	r1, [pc, #492]	@040048d0
	subs	r1, #11	@040048d2
	cmp	r0, r1	@040048d4
	beq.n	L_040048e0	@040048d6
	ldr	r1, [pc, #484]	@040048d8
	.inst.n 0x1cc9	@ adds	r1, r1, #3	@040048da
	cmp	r0, r1	@040048dc
	bne.n	L_040048e4	@040048de
	.thumb_func
L_040048e0:
	movs	r0, #0	@040048e0
	bx	lr	@040048e2
	.thumb_func
L_040048e4:
	movs	r0, #1	@040048e4
	bx	lr	@040048e6
	push	{r4, r5, r6, lr}	@040048e8
	movs	r5, r0	@040048ea
	movs	r0, #192	@040048ec
	blx	L_04004be4	@040048ee
	ldr	r4, [pc, #452]	@040048f2
	movs	r1, #1	@040048f4
	str	r0, [r4, #60]	@040048f6
	movs	r0, #0	@040048f8
	blx	L_04004bec	@040048fa
	blx	L_04004bf4	@040048fe
	blx	L_04004bfc	@04004902
	ldr	r0, [r4, #60]	@04004906
	movs	r1, #192	@04004908
	eors	r0, r1	@0400490a
	ldr	r1, [pc, #432]	@0400490c
	strb	r0, [r4, #14]	@0400490e
	ldr	r0, [r4, #56]	@04004910
	subs	r1, #11	@04004912
	str	r1, [r0, #0]	@04004914
	ldr	r1, [pc, #428]	@04004916
	movs	r6, #0	@04004918
	subs	r1, #18	@0400491a
	str	r1, [r0, #4]	@0400491c
	lsrs	r0, r5, #1	@0400491e
	lsls	r0, r0, #1	@04004920
	str	r0, [r4, #52]	@04004922
	movs	r0, r4	@04004924
	adds	r0, #64	@04004926
	ldr	r0, [r0, #0]	@04004928
	ldr	r2, [r4, #48]	@0400492a
	ldr	r3, [r0, #40]	@0400492c
	movs	r1, r5	@0400492e
	blx	r3	@04004930
	movs	r0, r6	@04004932
	bl	L_04003f50	@04004934
	ldr	r0, [r4, #56]	@04004938
	ldr	r1, [pc, #384]	@0400493a
	str	r6, [r0, #0]	@0400493c
	str	r1, [r0, #4]	@0400493e
	movs	r1, #1	@04004940
	movs	r0, #0	@04004942
	blx	L_04004bcc	@04004944
	blx	L_04004bd4	@04004948
	blx	L_04004bdc	@0400494c
	ldr	r0, [r4, #60]	@04004950
	blx	L_04004be4	@04004952
	movs	r0, #1	@04004956
	pop	{r4, r5, r6, pc}	@04004958
	bx	lr	@0400495a
	.thumb_func
L_0400495c:
	ldr	r2, [pc, #364]	@0400495c
	ldr	r0, [r2, #12]	@0400495e
	b.n	L_04004964	@04004960
	.thumb_func
L_04004962:
	movs	r0, r1	@04004962
	.thumb_func
L_04004964:
	ldr	r1, [r2, #12]	@04004964
	cmp	r0, r1	@04004966
	bne.n	L_04004962	@04004968
	bx	lr	@0400496a
	.thumb_func
L_0400496c:
	push	{r4, r5, r6, lr}	@0400496c
	movs	r0, #0	@0400496e
	movs	r2, #129	@04004970
	ldr	r3, [pc, #348]	@04004972
	lsls	r2, r2, #24	@04004974
	b.n	L_0400497e	@04004976
	.thumb_func
L_04004978:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04004978
	cmp	r0, r3	@0400497a
	bhi.n	L_04004984	@0400497c
	.thumb_func
L_0400497e:
	ldr	r1, [r2, #44]	@0400497e
	lsls	r1, r1, #27	@04004980
	bmi.n	L_04004978	@04004982
	.thumb_func
L_04004984:
	ldr	r0, [pc, #332]	@04004984
	str	r0, [r2, #32]	@04004986
	movs	r0, #0	@04004988
	b.n	L_04004992	@0400498a
	.thumb_func
L_0400498c:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@0400498c
	cmp	r0, r3	@0400498e
	bhi.n	L_04004998	@04004990
	.thumb_func
L_04004992:
	ldr	r1, [r2, #44]	@04004992
	lsls	r1, r1, #27	@04004994
	bmi.n	L_0400498c	@04004996
	.thumb_func
L_04004998:
	ldr	r4, [pc, #316]	@04004998
	movs	r1, #0	@0400499a
	ldr	r5, [r4, #8]	@0400499c
	movs	r0, r1	@0400499e
	movs	r6, #128	@040049a0
	lsls	r5, r5, #24	@040049a2
	bpl.n	L_040049b2	@040049a4
	ldr	r5, [r4, #8]	@040049a6
	bics	r5, r6	@040049a8
	str	r5, [r4, #8]	@040049aa
	.thumb_func
L_040049ac:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@040049ac
	cmp	r1, #10	@040049ae
	bcc.n	L_040049ac	@040049b0
	.thumb_func
L_040049b2:
	ldr	r1, [pc, #296]	@040049b2
	str	r1, [r4, #0]	@040049b4
	movs	r1, #0	@040049b6
	.thumb_func
L_040049b8:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@040049b8
	cmp	r1, #10	@040049ba
	bcc.n	L_040049b8	@040049bc
	ldr	r5, [r4, #12]	@040049be
	movs	r1, #8	@040049c0
	orrs	r5, r1	@040049c2
	str	r5, [r4, #12]	@040049c4
	ldr	r5, [r4, #8]	@040049c6
	orrs	r5, r6	@040049c8
	str	r5, [r4, #8]	@040049ca
	b.n	L_040049d4	@040049cc
	.thumb_func
L_040049ce:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@040049ce
	cmp	r0, r3	@040049d0
	bhi.n	L_040049da	@040049d2
	.thumb_func
L_040049d4:
	ldr	r5, [r4, #12]	@040049d4
	lsls	r5, r5, #30	@040049d6
	bpl.n	L_040049ce	@040049d8
	.thumb_func
L_040049da:
	ldr	r0, [r4, #12]	@040049da
	orrs	r0, r1	@040049dc
	str	r0, [r4, #12]	@040049de
	ldr	r0, [r4, #8]	@040049e0
	bics	r0, r6	@040049e2
	str	r0, [r4, #8]	@040049e4
	ldr	r0, [r2, #40]	@040049e6
	orrs	r0, r6	@040049e8
	str	r0, [r2, #40]	@040049ea
	movs	r0, #1	@040049ec
	pop	{r4, r5, r6, pc}	@040049ee
	.thumb_func
L_040049f0:
	movs	r2, #129	@040049f0
	lsls	r2, r2, #24	@040049f2
	ldr	r0, [r2, #36]	@040049f4
	b.n	L_040049fa	@040049f6
	.thumb_func
L_040049f8:
	movs	r0, r1	@040049f8
	.thumb_func
L_040049fa:
	ldr	r1, [r2, #36]	@040049fa
	cmp	r0, r1	@040049fc
	bne.n	L_040049f8	@040049fe
	bx	lr	@04004a00
	.thumb_func
L_04004a02:
	push	{r4, r5, r6, r7, lr}	@04004a02
	ldr	r7, [pc, #200]	@04004a04
	ldr	r4, [pc, #208]	@04004a06
	movs	r2, #0	@04004a08
	movs	r6, #128	@04004a0a
	movs	r5, #8	@04004a0c
	mov	ip, r0	@04004a0e
	.thumb_func
L_04004a10:
	ldr	r0, [r4, #8]	@04004a10
	movs	r3, #0	@04004a12
	movs	r1, r3	@04004a14
	lsls	r0, r0, #24	@04004a16
	bpl.n	L_04004a26	@04004a18
	ldr	r0, [r4, #8]	@04004a1a
	bics	r0, r6	@04004a1c
	str	r0, [r4, #8]	@04004a1e
	.thumb_func
L_04004a20:
	.inst.n 0x1c5b	@ adds	r3, r3, #1	@04004a20
	cmp	r3, #10	@04004a22
	bcc.n	L_04004a20	@04004a24
	.thumb_func
L_04004a26:
	ldr	r0, [pc, #184]	@04004a26
	str	r0, [r4, #0]	@04004a28
	movs	r0, #0	@04004a2a
	.thumb_func
L_04004a2c:
	.inst.n 0x1c40	@ adds	r0, r0, #1	@04004a2c
	cmp	r0, #10	@04004a2e
	bcc.n	L_04004a2c	@04004a30
	ldr	r3, [r4, #12]	@04004a32
	orrs	r3, r5	@04004a34
	str	r3, [r4, #12]	@04004a36
	ldr	r3, [r4, #8]	@04004a38
	orrs	r3, r6	@04004a3a
	str	r3, [r4, #8]	@04004a3c
	b.n	L_04004a46	@04004a3e
	.thumb_func
L_04004a40:
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04004a40
	cmp	r1, r7	@04004a42
	bhi.n	L_04004a4c	@04004a44
	.thumb_func
L_04004a46:
	ldr	r3, [r4, #12]	@04004a46
	lsls	r3, r3, #30	@04004a48
	bpl.n	L_04004a40	@04004a4a
	.thumb_func
L_04004a4c:
	ldr	r0, [r4, #12]	@04004a4c
	orrs	r0, r5	@04004a4e
	str	r0, [r4, #12]	@04004a50
	ldr	r0, [r4, #8]	@04004a52
	bics	r0, r6	@04004a54
	str	r0, [r4, #8]	@04004a56
	movs	r1, #1	@04004a58
	lsls	r1, r1, #31	@04004a5a
	ldr	r0, [r1, #0]	@04004a5c
	ldr	r1, [r1, #32]	@04004a5e
	orrs	r0, r1	@04004a60
	lsls	r0, r0, #10	@04004a62
	bmi.n	L_04004a72	@04004a64
	movs	r1, #100	@04004a66
	muls	r1, r2	@04004a68
	cmp	r1, ip	@04004a6a
	bhi.n	L_04004a72	@04004a6c
	.inst.n 0x1c52	@ adds	r2, r2, #1	@04004a6e
	b.n	L_04004a10	@04004a70
	.thumb_func
L_04004a72:
	movs	r0, #1	@04004a72
	pop	{r4, r5, r6, r7, pc}	@04004a74
	.thumb_func
L_04004a76:
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@04004a76
	movs	r5, r0	@04004a78
	sub	sp, #4	@04004a7a
	bl	L_040038d0	@04004a7c
	movs	r0, #192	@04004a80
	blx	L_04004be4	@04004a82
	ldr	r4, [pc, #48]	@04004a86
	movs	r1, #1	@04004a88
	str	r0, [r4, #60]	@04004a8a
	movs	r0, #0	@04004a8c
	blx	L_04004bec	@04004a8e
	blx	L_04004bf4	@04004a92
	blx	L_04004bfc	@04004a96
	movs	r7, #0	@04004a9a
	strb	r7, [r4, #14]	@04004a9c
	ldr	r1, [pc, #32]	@04004a9e
	ldr	r0, [r4, #56]	@04004aa0
	str	r1, [r0, #0]	@04004aa2
	ldr	r1, [pc, #28]	@04004aa4
	.inst.n 0x1c49	@ adds	r1, r1, #1	@04004aa6
	str	r1, [r0, #4]	@04004aa8
	lsls	r1, r5, #2	@04004aaa
	movs	r0, r4	@04004aac
	adds	r0, #64	@04004aae
	ldr	r0, [r0, r1]	@04004ab0
	ldr	r3, [sp, #12]	@04004ab2
	ldr	r6, [r0, #36]	@04004ab4
	b.n	L_04004ae4	@04004ab6
	.word 0x042ca510	@04004ab8
	.word 0x4d534f46	@04004abc
	.word 0x464f5350	@04004ac0
	.word 0x0b1c1c15	@04004ac4
	.word 0x00004e20	@04004ac8
	.word 0x81003000	@04004acc
	.word 0x0000ffff	@04004ad0
	.word 0x007fffff	@04004ad4
	.word 0x81000040	@04004ad8
	.word 0x00000514	@04004adc
	.word 0x00000a28	@04004ae0
	.thumb_func
L_04004ae4:
	ldr	r2, [sp, #16]	@04004ae4
	ldr	r1, [sp, #8]	@04004ae6
	blx	r6	@04004ae8
	movs	r0, r5	@04004aea
	bl	L_04003f50	@04004aec
	ldr	r0, [r4, #56]	@04004af0
	ldr	r1, [pc, #128]	@04004af2
	str	r7, [r0, #0]	@04004af4
	str	r1, [r0, #4]	@04004af6
	movs	r1, #1	@04004af8
	movs	r0, #0	@04004afa
	blx	L_04004bcc	@04004afc
	blx	L_04004bd4	@04004b00
	blx	L_04004bdc	@04004b04
	ldr	r0, [r4, #60]	@04004b08
	blx	L_04004be4	@04004b0a
	movs	r0, #1	@04004b0e
	.thumb_func
L_04004b10:
	add	sp, #20	@04004b10
	pop	{r4, r5, r6, r7, pc}	@04004b12
	.thumb_func
L_04004b14:
	push	{r0, r1, r2, r3, r4, r5, r6, r7, lr}	@04004b14
	movs	r5, r0	@04004b16
	movs	r0, #192	@04004b18
	sub	sp, #4	@04004b1a
	blx	L_04004be4	@04004b1c
	ldr	r4, [pc, #84]	@04004b20
	movs	r1, #1	@04004b22
	str	r0, [r4, #60]	@04004b24
	movs	r0, #0	@04004b26
	blx	L_04004bec	@04004b28
	blx	L_04004bf4	@04004b2c
	blx	L_04004bfc	@04004b30
	movs	r7, #0	@04004b34
	lsls	r1, r5, #2	@04004b36
	movs	r0, r4	@04004b38
	strb	r7, [r4, #14]	@04004b3a
	adds	r0, #64	@04004b3c
	ldr	r0, [r0, r1]	@04004b3e
	ldr	r3, [sp, #12]	@04004b40
	ldr	r6, [r0, #36]	@04004b42
	ldr	r2, [sp, #16]	@04004b44
	ldr	r1, [sp, #8]	@04004b46
	blx	r6	@04004b48
	movs	r0, r5	@04004b4a
	bl	L_04003f50	@04004b4c
	ldr	r0, [r4, #56]	@04004b50
	ldr	r1, [pc, #32]	@04004b52
	str	r7, [r0, #0]	@04004b54
	str	r1, [r0, #4]	@04004b56
	movs	r1, #1	@04004b58
	movs	r0, #0	@04004b5a
	blx	L_04004bcc	@04004b5c
	blx	L_04004bd4	@04004b60
	blx	L_04004bdc	@04004b64
	ldr	r0, [r4, #60]	@04004b68
	blx	L_04004be4	@04004b6a
	movs	r0, #1	@04004b6e
	b.n	L_04004b10	@04004b70
	.byte 0x00	@04004b72
	.byte 0x00	@04004b73
	.word 0x4d534f46	@04004b74
	.word 0x042ca510	@04004b78
L_04004b7c:
	.arm
	ldr	pc, [pc, #-4]	@04004b7c
	.word 0x00001c3d	@04004b80
L_04004b84:
	ldr	pc, [pc, #-4]	@04004b84
	.word 0x0008f014	@04004b88
L_04004b8c:
	ldr	pc, [pc, #-4]	@04004b8c
	.word 0x00086c7c	@04004b90
L_04004b94:
	ldr	pc, [pc, #-4]	@04004b94
	.word 0x0008d6b8	@04004b98
L_04004b9c:
	ldr	pc, [pc, #-4]	@04004b9c
	.word 0x000171dd	@04004ba0
L_04004ba4:
	ldr	pc, [pc, #-4]	@04004ba4
	.word 0x000173db	@04004ba8
L_04004bac:
	ldr	pc, [pc, #-4]	@04004bac
	.word 0x0001731b	@04004bb0
L_04004bb4:
	ldr	pc, [pc, #-4]	@04004bb4
	.word 0x000090d7	@04004bb8
L_04004bbc:
	ldr	pc, [pc, #-4]	@04004bbc
	.word 0x000051c5	@04004bc0
L_04004bc4:
	ldr	pc, [pc, #-4]	@04004bc4
	.word 0x0008f050	@04004bc8
L_04004bcc:
	ldr	pc, [pc, #-4]	@04004bcc
	.word 0x0000416c	@04004bd0
L_04004bd4:
	ldr	pc, [pc, #-4]	@04004bd4
	.word 0x000937d8	@04004bd8
L_04004bdc:
	ldr	pc, [pc, #-4]	@04004bdc
	.word 0x00093924	@04004be0
L_04004be4:
	ldr	pc, [pc, #-4]	@04004be4
	.word 0x00091265	@04004be8
L_04004bec:
	ldr	pc, [pc, #-4]	@04004bec
	.word 0x0000419c	@04004bf0
L_04004bf4:
	ldr	pc, [pc, #-4]	@04004bf4
	.word 0x00093804	@04004bf8
L_04004bfc:
	ldr	pc, [pc, #-4]	@04004bfc
	.word 0x00093934	@04004c00
L_04004c04:
	ldr	pc, [pc, #-4]	@04004c04
	.word 0x0008ee68	@04004c08
L_04004c0c:
	ldr	pc, [pc, #-4]	@04004c0c
	.word 0x00014035	@04004c10
L_04004c14:
	ldr	pc, [pc, #-4]	@04004c14
	.word 0x0008f134	@04004c18
	.word 0x00000001	@04004c1c
	.word 0x00000000	@04004c20
	.word 0x00001000	@04004c24
	.word 0x00000002	@04004c28
	.word 0x00000000	@04004c2c
	.word 0x00002000	@04004c30
	.word 0x00000003	@04004c34
	.word 0x00000000	@04004c38
	.word 0x00004000	@04004c3c
	.word 0x00000004	@04004c40
	.word 0x00000000	@04004c44
	.word 0x00008000	@04004c48
	.word 0x00000005	@04004c4c
	.word 0x00000000	@04004c50
	.word 0x00010000	@04004c54
	.word 0x00000006	@04004c58
	.word 0x00000000	@04004c5c
	.word 0x00020000	@04004c60
	.word 0x00000007	@04004c64
	.word 0x00000000	@04004c68
	.word 0x00040000	@04004c6c
	.word 0x00000008	@04004c70
	.word 0x00000000	@04004c74
	.word 0x00080000	@04004c78
	.word 0x00000009	@04004c7c
	.word 0x00000000	@04004c80
	.word 0x00100000	@04004c84
	.word 0x0000000a	@04004c88
	.word 0x00000000	@04004c8c
	.word 0x00200000	@04004c90
	.word 0x00000010	@04004c94
	.word 0x00000000	@04004c98
	.word 0x00400000	@04004c9c
	.word 0x00000017	@04004ca0
	.word 0x00000000	@04004ca4
	.word 0x00800000	@04004ca8
	.word 0x00000019	@04004cac
	.word 0x00000000	@04004cb0
	.word 0x01000000	@04004cb4
	.word 0x0000001a	@04004cb8
	.word 0x00000000	@04004cbc
	.word 0x02000000	@04004cc0
	.word 0x0000001b	@04004cc4
	.word 0x00000000	@04004cc8
	.word 0x04000000	@04004ccc
	.word 0x0000001c	@04004cd0
	.word 0x00000000	@04004cd4
	.word 0x08000000	@04004cd8
	.word 0x0000000b	@04004cdc
	.word 0x00000000	@04004ce0
	.word 0x00300000	@04004ce4
	.word 0x0000000c	@04004ce8
	.word 0x00000000	@04004cec
	.word 0x00380000	@04004cf0
	.word 0x0000000d	@04004cf4
	.word 0x00000000	@04004cf8
	.word 0x003c0000	@04004cfc
	.word 0x0000000e	@04004d00
	.word 0x00000000	@04004d04
	.word 0x003e0000	@04004d08
	.word 0x0000000f	@04004d0c
	.word 0x00000000	@04004d10
	.word 0x003f0000	@04004d14
	.word 0x00000011	@04004d18
	.word 0x00000000	@04004d1c
	.word 0x00600000	@04004d20
	.word 0x00000012	@04004d24
	.word 0x00000000	@04004d28
	.word 0x00700000	@04004d2c
	.word 0x00000013	@04004d30
	.word 0x00000000	@04004d34
	.word 0x00780000	@04004d38
	.word 0x00000014	@04004d3c
	.word 0x00000000	@04004d40
	.word 0x007c0000	@04004d44
	.word 0x00000015	@04004d48
	.word 0x00000000	@04004d4c
	.word 0x007e0000	@04004d50
	.word 0x00000016	@04004d54
	.word 0x00000000	@04004d58
	.word 0x007f0000	@04004d5c
	.word 0x00000018	@04004d60
	.word 0x00000000	@04004d64
	.word 0x00f00000	@04004d68
	.word 0x0000001d	@04004d6c
	.word 0x003ff000	@04004d70
	.word 0x00001000	@04004d74
	.word 0x0000001e	@04004d78
	.word 0x003fe000	@04004d7c
	.word 0x00002000	@04004d80
	.word 0x0000001f	@04004d84
	.word 0x003fc000	@04004d88
	.word 0x00004000	@04004d8c
	.word 0x00000020	@04004d90
	.word 0x003f8000	@04004d94
	.word 0x00008000	@04004d98
	.word 0x00000021	@04004d9c
	.word 0x003f0000	@04004da0
	.word 0x00010000	@04004da4
	.word 0x00000022	@04004da8
	.word 0x003e0000	@04004dac
	.word 0x00020000	@04004db0
	.word 0x00000023	@04004db4
	.word 0x003c0000	@04004db8
	.word 0x00040000	@04004dbc
	.word 0x00000024	@04004dc0
	.word 0x00380000	@04004dc4
	.word 0x00080000	@04004dc8
	.word 0x00000025	@04004dcc
	.word 0x00300000	@04004dd0
	.word 0x00100000	@04004dd4
	.word 0x00000026	@04004dd8
	.word 0x00200000	@04004ddc
	.word 0x00200000	@04004de0
	.word 0x00000027	@04004de4
	.word 0x00000000	@04004de8
	.word 0x00400000	@04004dec
	.word 0x00000028	@04004df0
	.word 0x007ff000	@04004df4
	.word 0x00001000	@04004df8
	.word 0x00000029	@04004dfc
	.word 0x007fe000	@04004e00
	.word 0x00002000	@04004e04
	.word 0x0000002a	@04004e08
	.word 0x007fc000	@04004e0c
	.word 0x00004000	@04004e10
	.word 0x0000002b	@04004e14
	.word 0x007f8000	@04004e18
	.word 0x00008000	@04004e1c
	.word 0x0000002c	@04004e20
	.word 0x007f0000	@04004e24
	.word 0x00010000	@04004e28
	.word 0x0000002d	@04004e2c
	.word 0x007e0000	@04004e30
	.word 0x00020000	@04004e34
	.word 0x0000002e	@04004e38
	.word 0x007c0000	@04004e3c
	.word 0x00040000	@04004e40
	.word 0x0000002f	@04004e44
	.word 0x00780000	@04004e48
	.word 0x00080000	@04004e4c
	.word 0x00000030	@04004e50
	.word 0x00700000	@04004e54
	.word 0x00100000	@04004e58
	.word 0x00000031	@04004e5c
	.word 0x00600000	@04004e60
	.word 0x00200000	@04004e64
	.word 0x00000032	@04004e68
	.word 0x00400000	@04004e6c
	.word 0x00400000	@04004e70
	.word 0x00000033	@04004e74
	.word 0x00000000	@04004e78
	.word 0x00800000	@04004e7c
	.word 0x00000034	@04004e80
	.word 0x00fff000	@04004e84
	.word 0x00001000	@04004e88
	.word 0x00000035	@04004e8c
	.word 0x00ffe000	@04004e90
	.word 0x00002000	@04004e94
	.word 0x00000036	@04004e98
	.word 0x00ffc000	@04004e9c
	.word 0x00004000	@04004ea0
	.word 0x00000037	@04004ea4
	.word 0x00ff8000	@04004ea8
	.word 0x00008000	@04004eac
	.word 0x00000038	@04004eb0
	.word 0x00ff0000	@04004eb4
	.word 0x00010000	@04004eb8
	.word 0x00000039	@04004ebc
	.word 0x00fe0000	@04004ec0
	.word 0x00020000	@04004ec4
	.word 0x0000003a	@04004ec8
	.word 0x00fc0000	@04004ecc
	.word 0x00040000	@04004ed0
	.word 0x0000003b	@04004ed4
	.word 0x00f80000	@04004ed8
	.word 0x00080000	@04004edc
	.word 0x0000003c	@04004ee0
	.word 0x00f00000	@04004ee4
	.word 0x00100000	@04004ee8
	.word 0x0000003d	@04004eec
	.word 0x00e00000	@04004ef0
	.word 0x00200000	@04004ef4
	.word 0x0000003e	@04004ef8
	.word 0x00c00000	@04004efc
	.word 0x00400000	@04004f00
	.word 0x0000003f	@04004f04
	.word 0x00800000	@04004f08
	.word 0x00800000	@04004f0c
	.word 0x00000040	@04004f10
	.word 0x00000000	@04004f14
	.word 0x01000000	@04004f18
	.word 0x00000041	@04004f1c
	.word 0x01fff000	@04004f20
	.word 0x00001000	@04004f24
	.word 0x00000042	@04004f28
	.word 0x01ffe000	@04004f2c
	.word 0x00002000	@04004f30
	.word 0x00000043	@04004f34
	.word 0x01ffc000	@04004f38
	.word 0x00004000	@04004f3c
	.word 0x00000044	@04004f40
	.word 0x01ff8000	@04004f44
	.word 0x00008000	@04004f48
	.word 0x00000045	@04004f4c
	.word 0x01ff0000	@04004f50
	.word 0x00010000	@04004f54
	.word 0x00000046	@04004f58
	.word 0x01fe0000	@04004f5c
	.word 0x00020000	@04004f60
	.word 0x00000047	@04004f64
	.word 0x01fc0000	@04004f68
	.word 0x00040000	@04004f6c
	.word 0x00000048	@04004f70
	.word 0x01f80000	@04004f74
	.word 0x00080000	@04004f78
	.word 0x00000049	@04004f7c
	.word 0x01f00000	@04004f80
	.word 0x00100000	@04004f84
	.word 0x0000004a	@04004f88
	.word 0x01e00000	@04004f8c
	.word 0x00200000	@04004f90
	.word 0x0000004b	@04004f94
	.word 0x01c00000	@04004f98
	.word 0x00400000	@04004f9c
	.word 0x0000004c	@04004fa0
	.word 0x01800000	@04004fa4
	.word 0x00800000	@04004fa8
	.word 0x0000004d	@04004fac
	.word 0x01000000	@04004fb0
	.word 0x01000000	@04004fb4
	.word 0x0000004e	@04004fb8
	.word 0x00000000	@04004fbc
	.word 0x02000000	@04004fc0
	.word 0x0000004f	@04004fc4
	.word 0x00000000	@04004fc8
	.word 0x02000000	@04004fcc
	.word 0x00000050	@04004fd0
	.word 0x00000000	@04004fd4
	.word 0x01ff0000	@04004fd8
	.word 0x00000051	@04004fdc
	.word 0x00000000	@04004fe0
	.word 0x01fe0000	@04004fe4
	.word 0x00000052	@04004fe8
	.word 0x00000000	@04004fec
	.word 0x01fc0000	@04004ff0
	.word 0x00000053	@04004ff4
	.word 0x00000000	@04004ff8
	.word 0x01f80000	@04004ffc
	.word 0x00000054	@04005000
	.word 0x00000000	@04005004
	.word 0x01f00000	@04005008
	.word 0x00000055	@0400500c
	.word 0x00000000	@04005010
	.word 0x01e00000	@04005014
	.word 0x00000056	@04005018
	.word 0x00000000	@0400501c
	.word 0x01c00000	@04005020
	.word 0x00000057	@04005024
	.word 0x00000000	@04005028
	.word 0x01800000	@0400502c
	.word 0x00000058	@04005030
	.word 0x00000000	@04005034
	.word 0x01000000	@04005038
	.word 0x00000059	@0400503c
	.word 0x00010000	@04005040
	.word 0x01ff0000	@04005044
	.word 0x0000005a	@04005048
	.word 0x00020000	@0400504c
	.word 0x01fe0000	@04005050
	.word 0x0000005b	@04005054
	.word 0x00040000	@04005058
	.word 0x01fc0000	@0400505c
	.word 0x0000005c	@04005060
	.word 0x00080000	@04005064
	.word 0x01f80000	@04005068
	.word 0x0000005d	@0400506c
	.word 0x00100000	@04005070
	.word 0x01f00000	@04005074
	.word 0x0000005e	@04005078
	.word 0x00200000	@0400507c
	.word 0x01e00000	@04005080
	.word 0x0000005f	@04005084
	.word 0x00400000	@04005088
	.word 0x01c00000	@0400508c
	.word 0x00000060	@04005090
	.word 0x00800000	@04005094
	.word 0x01800000	@04005098
	.word 0x00000061	@0400509c
	.word 0x01000000	@040050a0
	.word 0x01000000	@040050a4
	.word 0xff6204ff	@040050a8
	.word 0x0cff6308	@040050ac
	.word 0x6510ff64	@040050b0
	.word 0xff6614ff	@040050b4
	.word 0x28ff0524	@040050b8
	.word 0x072cff06	@040050bc
	.word 0xff0830ff	@040050c0
	.word 0x38ff0934	@040050c4
	.word 0x6744ff0a	@040050c8
	.word 0xff6848ff	@040050cc
	.word 0x50ff694c	@040050d0
	.word 0x0164ff6a	@040050d4
	.word 0xff0268ff	@040050d8
	.word 0x70ff036c	@040050dc
	.thumb
	.inst.w 0xff042104	@ vrhadd.u8	d2, d4, d4	@040050e0
	lsrs	r7, r7, #3	@040050e4
	.inst.w 0xff22230c	@ vcgt.u32	d2, d2, d12	@040050e6
	asrs	r7, r7, #3	@040050ea
	.inst.w 0xff242514	@ vqrshl.u32	d2, d4, d4	@040050ec
	adds	r7, r7, r3	@040050f0
	.inst.w 0xff260524	@ vrshl.u32	d0, d20, d6	@040050f2
	cmp	r0, #255	@040050f6
	.inst.w 0xff06072c	@ vabd.u8	d0, d6, d28	@040050f8
	adds	r0, #255	@040050fc
	.inst.w 0xff080934	@ vmul.p8	d0, d8, d20	@040050fe
	subs	r0, #255	@04005102
	.inst.w 0xff0a103c	@ vqadd.u8	d1, d10, d28	@04005104
	add	pc, pc	@04005108
	.byte 0x1d	@0400510a
	.byte 0xff	@0400510b
	.word 0x4cff1e48	@0400510c
	.word 0x2050ff1f	@04005110
	.word 0xff0164ff	@04005114
	.word 0x6cff0268	@04005118
	.word 0x0470ff03	@0400511c
	.word 0xff2d04ff	@04005120
	.word 0x0cff2e08	@04005124
	.word 0x3010ff2f	@04005128
	.word 0xff3114ff	@0400512c
	.word 0x24ff3218	@04005130
	.word 0x0728ff06	@04005134
	.word 0xff082cff	@04005138
	.word 0x34ff0930	@0400513c
	.word 0x1038ff0a	@04005140
	.word 0xff173cff	@04005144
	.word 0x48ff2844	@04005148
	.word 0x2a4cff29	@0400514c
	.word 0xff2b50ff	@04005150
	.word 0x68ff0164	@04005154
	.word 0x036cff02	@04005158
	.word 0xff0470ff	@0400515c
	.word 0x08ff3a04	@04005160
	.word 0x3c0cff3b	@04005164
	.word 0xff3d10ff	@04005168
	.word 0x18ff3e14	@0400516c
	.word 0x0724ff3f	@04005170
	.word 0xff0828ff	@04005174
	.word 0x30ff092c	@04005178
	.word 0x1034ff0a	@0400517c
	.word 0xff1738ff	@04005180
	.word 0x44ff193c	@04005184
	.word 0x3548ff34	@04005188
	.word 0xff364cff	@0400518c
	.word 0x64ff3750	@04005190
	.word 0x0268ff01	@04005194
	.word 0xff036cff	@04005198
	.word 0x04ff0470	@0400519c
	.word 0x4908ff48	@040051a0
	.word 0xff4a0cff	@040051a4
	.word 0x14ff4b10	@040051a8
	.word 0x4d18ff4c	@040051ac
	.word 0xff0824ff	@040051b0
	.word 0x2cff0928	@040051b4
	.word 0x1030ff0a	@040051b8
	.word 0xff1734ff	@040051bc
	.word 0x3cff1938	@040051c0
	.word 0x4144ff1a	@040051c4
	.word 0xff4248ff	@040051c8
	.word 0x50ff434c	@040051cc
	.word 0x4458ff44	@040051d0
	.word 0xff0164ff	@040051d4
	.word 0x6cff0268	@040051d8
	.word 0x0470ff03	@040051dc
	.word 0x000478ff	@040051e0
	.word 0x01006015	@040051e4
	.word 0x00100010	@040051e8
	.word 0x00000020	@040051ec
	.word 0x000a6712	@040051f0
	.word 0x00040101	@040051f4
	.word 0x01006016	@040051f8
	.word 0x00100010	@040051fc
	.word 0x00000040	@04005200
	.word 0x000a6719	@04005204
	.word 0x00060101	@04005208
	.word 0x01006017	@0400520c
	.word 0x00100010	@04005210
	.word 0x00000080	@04005214
	.word 0x000a6721	@04005218
	.word 0x00060101	@0400521c
	.word 0x01006018	@04005220
	.word 0x00100010	@04005224
	.word 0x00000100	@04005228
	.word 0x000a6729	@0400522c
	.word 0x00060101	@04005230
	.word 0x01006019	@04005234
	.word 0x00100010	@04005238
	.word 0x00000200	@0400523c
	.word 0x000a6731	@04005240
	.word 0x00060101	@04005244
	.word 0x01004017	@04005248
	.word 0x00100010	@0400524c
	.word 0x00000080	@04005250
	.word 0x000a6739	@04005254
	.word 0x00080100	@04005258
	.word 0x01004016	@0400525c
	.word 0x00100010	@04005260
	.word 0x00000040	@04005264
	.word 0x000a6740	@04005268
	.word 0x00080100	@0400526c
	.word 0xff2c04ff	@04005270
	.word 0x0cff2d08	@04005274
	.word 0x2f10ff2e	@04005278
	.word 0xff3014ff	@0400527c
	.word 0x1cff3118	@04005280
	.word 0x1020ff32	@04005284
	.word 0xff1124ff	@04005288
	.word 0x2cff1228	@0400528c
	.word 0x1430ff13	@04005290
	.word 0xff1534ff	@04005294
	.word 0x3cff1638	@04005298
	.word 0x38040017	@0400529c
	.word 0x00390800	@040052a0
	.word 0x10003a0c	@040052a4
	.word 0x3c14003b	@040052a8
	.word 0x003d1800	@040052ac
	.word 0x20003e1c	@040052b0
	.word 0x4024003f	@040052b4
	.word 0x08050408	@040052b8
	.word 0x0c080608	@040052bc
	.word 0x08100807	@040052c0
	.word 0x08091408	@040052c4
	.word 0x1c080a18	@040052c8
	.word 0x17200810	@040052cc
	.word 0x00192408	@040052d0
	.word 0x01002015	@040052d4
	.word 0x00100010	@040052d8
	.word 0x00000020	@040052dc
	.word 0x000a6747	@040052e0
	.word 0x00060101	@040052e4
	.word 0x01002016	@040052e8
	.word 0x00100010	@040052ec
	.word 0x00000040	@040052f0
	.word 0x000a6752	@040052f4
	.word 0x00060101	@040052f8
	.word 0x01002017	@040052fc
	.word 0x00100010	@04005300
	.word 0x00000080	@04005304
	.word 0x000a675d	@04005308
	.word 0x00060101	@0400530c
	.word 0x01002018	@04005310
	.word 0x00100010	@04005314
	.word 0x00000100	@04005318
	.word 0x000a6768	@0400531c
	.word 0x00060101	@04005320
	.word 0x01002618	@04005324
	.word 0x00100010	@04005328
	.word 0x00000100	@0400532c
	.word 0x000a6774	@04005330
	.word 0x00060101	@04005334
	.word 0x01002538	@04005338
	.word 0x00100010	@0400533c
	.word 0x00000100	@04005340
	.word 0x000a6780	@04005344
	.word 0x00060101	@04005348
	.word 0x01002537	@0400534c
	.word 0x00100010	@04005350
	.word 0x00000080	@04005354
	.word 0x000a678c	@04005358
	.word 0x00060101	@0400535c
	.word 0x01002536	@04005360
	.word 0x00100010	@04005364
	.word 0x00000040	@04005368
	.word 0x000a6797	@0400536c
	.word 0x00060101	@04005370
	.word 0xff2104ff	@04005374
	.word 0x0cff2208	@04005378
	.word 0x2410ff23	@0400537c
	.word 0xff2514ff	@04005380
	.word 0x24ff2618	@04005384
	.word 0x0628ff05	@04005388
	.word 0xff072cff	@0400538c
	.word 0x34ff0830	@04005390
	.word 0x0a38ff09	@04005394
	.word 0xff103cff	@04005398
	.word 0x48ff1d44	@0400539c
	.word 0x1f4cff1e	@040053a0
	.word 0xff2050ff	@040053a4
	.word 0x68ff0164	@040053a8
	.word 0x036cff02	@040053ac
	.word 0xff0470ff	@040053b0
	.word 0x08ff2d04	@040053b4
	.word 0x2f0cff2e	@040053b8
	.word 0xff3010ff	@040053bc
	.word 0x18ff3114	@040053c0
	.word 0x0624ff32	@040053c4
	.word 0xff0728ff	@040053c8
	.word 0x30ff082c	@040053cc
	.word 0x0a34ff09	@040053d0
	.word 0xff1038ff	@040053d4
	.word 0x44ff173c	@040053d8
	.word 0x2948ff28	@040053dc
	.word 0xff2a4cff	@040053e0
	.word 0x64ff2b50	@040053e4
	.word 0x0268ff01	@040053e8
	.word 0xff036cff	@040053ec
	.word 0x04ff0470	@040053f0
	.word 0x3b08ff3a	@040053f4
	.word 0xff3c0cff	@040053f8
	.word 0x14ff3d10	@040053fc
	.word 0x3f18ff3e	@04005400
	.word 0xff0724ff	@04005404
	.word 0x2cff0828	@04005408
	.word 0x0a30ff09	@0400540c
	.word 0xff1034ff	@04005410
	.word 0x3cff1738	@04005414
	.word 0x3444ff19	@04005418
	.word 0xff3548ff	@0400541c
	.word 0x50ff364c	@04005420
	.word 0x0164ff37	@04005424
	.word 0xff0268ff	@04005428
	.word 0x70ff036c	@0400542c
	movs	r4, r0	@04005430
	.inst.n 0x4504	@ cmp	r4, r0	@04005432
	lsrs	r0, r0, #32	@04005434
	lsls	r6, r0, #1	@04005436
	.inst.n 0x470c	@ bxns	r1	@04005438
	.byte 0x00	@0400543a
	.byte 0x10	@0400543b
	.word 0x49140048	@0400543c
	.word 0x004a1800	@04005440
	.word 0x20004b1c	@04005444
	.word 0x4d24004c	@04005448
	.word 0x00054400	@0400544c
	.word 0x4c000648	@04005450
	.word 0x08500007	@04005454
	.word 0x00095400	@04005458
	.word 0x5c000a58	@0400545c
	.word 0x17600010	@04005460
	.word 0x00196400	@04005464
	.word 0x00401a30	@04005468
	.word 0x5004404f	@0400546c
	.word 0x40510840	@04005470
	.word 0x1040520c	@04005474
	.word 0x54144053	@04005478
	.word 0x40551840	@0400547c
	.word 0x2040561c	@04005480
	.word 0x58244057	@04005484
	.word 0x40594440	@04005488
	.word 0x4c405a48	@0400548c
	.word 0x5c50405b	@04005490
	.word 0x405d5440	@04005494
	.word 0x5c405e58	@04005498
	.word 0x6060405f	@0400549c
	.word 0x00616440	@040054a0
	.word 0x00083015	@040054a4
	.word 0x00100010	@040054a8
	.word 0x00000020	@040054ac
	.word 0x000a67a2	@040054b0
	.word 0x00060101	@040054b4
	.word 0x00083016	@040054b8
	.word 0x00100010	@040054bc
	.word 0x00000040	@040054c0
	.word 0x000a67a9	@040054c4
	.word 0x00060101	@040054c8
	.word 0x00083017	@040054cc
	.word 0x00100010	@040054d0
	.word 0x00000080	@040054d4
	.word 0x000a67b0	@040054d8
	.word 0x00060101	@040054dc
	.word 0x00086016	@040054e0
	.word 0x00100010	@040054e4
	.word 0x00000040	@040054e8
	.word 0x000a67b7	@040054ec
	.word 0x00060101	@040054f0
	.word 0x00086017	@040054f4
	.word 0x00100010	@040054f8
	.word 0x00000080	@040054fc
	.word 0x000a67c0	@04005500
	.word 0x00060101	@04005504
	.word 0x00086018	@04005508
	.word 0x00100010	@0400550c
	.word 0x00000100	@04005510
	.word 0x000a67c9	@04005514
	.word 0x00060101	@04005518
	.word 0x00084015	@0400551c
	.word 0x00100010	@04005520
	.word 0x00000020	@04005524
	.word 0x000a67d3	@04005528
	.word 0x00060101	@0400552c
	.word 0x00084016	@04005530
	.word 0x00100010	@04005534
	.word 0x00000040	@04005538
	.word 0x000a67da	@0400553c
	.word 0x00060101	@04005540
	.word 0x00084017	@04005544
	.word 0x00100010	@04005548
	.word 0x00000080	@0400554c
	.word 0x000a67e3	@04005550
	.word 0x00060101	@04005554
	.word 0x00084018	@04005558
	.word 0x00100010	@0400555c
	.word 0x00000100	@04005560
	.word 0x000a67ec	@04005564
	.word 0x00060101	@04005568
	.word 0x00084019	@0400556c
	.word 0x00100010	@04005570
	.word 0x00000200	@04005574
	.word 0x000a67f6	@04005578
	.word 0x00060101	@0400557c
	.word 0xff2104ff	@04005580
	.word 0x0cff2208	@04005584
	.word 0x2410ff23	@04005588
	.word 0xff2514ff	@0400558c
	.word 0x24ff2618	@04005590
	.word 0x0628ff05	@04005594
	.word 0xff072cff	@04005598
	.word 0x34ff0830	@0400559c
	.word 0x0a38ff09	@040055a0
	.word 0xff103cff	@040055a4
	.word 0x48ff1d44	@040055a8
	.word 0x1f4cff1e	@040055ac
	.word 0xff2050ff	@040055b0
	.word 0x68ff0164	@040055b4
	.word 0x036cff02	@040055b8
	.word 0xff0470ff	@040055bc
	.word 0x08ff2d04	@040055c0
	.word 0x2f0cff2e	@040055c4
	.word 0xff3010ff	@040055c8
	.word 0x18ff3114	@040055cc
	.word 0x0624ff32	@040055d0
	.word 0xff0728ff	@040055d4
	.word 0x30ff082c	@040055d8
	.word 0x0a34ff09	@040055dc
	.word 0xff1038ff	@040055e0
	.word 0x44ff173c	@040055e4
	.word 0x2948ff28	@040055e8
	.word 0xff2a4cff	@040055ec
	.word 0x64ff2b50	@040055f0
	.word 0x0268ff01	@040055f4
	.word 0xff036cff	@040055f8
	.word 0x04ff0470	@040055fc
	.word 0x3b08ff3a	@04005600
	.word 0xff3c0cff	@04005604
	.word 0x14ff3d10	@04005608
	.word 0x3f18ff3e	@0400560c
	.word 0xff0724ff	@04005610
	.word 0x2cff0828	@04005614
	.word 0x0a30ff09	@04005618
	.word 0xff1034ff	@0400561c
	.word 0x3cff1738	@04005620
	.word 0x3444ff19	@04005624
	.word 0xff3548ff	@04005628
	.word 0x50ff364c	@0400562c
	.word 0x0164ff37	@04005630
	.word 0xff0268ff	@04005634
	.word 0x70ff036c	@04005638
	movs	r4, r0	@0400563c
	.inst.n 0x4504	@ cmp	r4, r0	@0400563e
	lsrs	r0, r0, #32	@04005640
	lsls	r6, r0, #1	@04005642
	.inst.n 0x470c	@ bxns	r1	@04005644
	.byte 0x00	@04005646
	.byte 0x10	@04005647
	.word 0x49140048	@04005648
	.word 0x004a1800	@0400564c
	.word 0x20004b1c	@04005650
	.word 0x4d24004c	@04005654
	.word 0x00054400	@04005658
	.word 0x4c000648	@0400565c
	.word 0x08500007	@04005660
	.word 0x00095400	@04005664
	.word 0x5c000a58	@04005668
	.word 0x17600010	@0400566c
	.word 0x00196400	@04005670
	.word 0x00401a30	@04005674
	.word 0x5004404f	@04005678
	.word 0x40510840	@0400567c
	.word 0x1040520c	@04005680
	.word 0x54144053	@04005684
	.word 0x40551840	@04005688
	.word 0x2040561c	@0400568c
	.word 0x58244057	@04005690
	.word 0x40594440	@04005694
	.word 0x4c405a48	@04005698
	.word 0x5c50405b	@0400569c
	.word 0x405d5440	@040056a0
	.word 0x5c405e58	@040056a4
	.word 0x6060405f	@040056a8
	.word 0x00616440	@040056ac
	.word 0x00083015	@040056b0
	.word 0x00100010	@040056b4
	.word 0x00000020	@040056b8
	.word 0x000a6800	@040056bc
	.word 0x00060101	@040056c0
	.word 0x00083016	@040056c4
	.word 0x00100010	@040056c8
	.word 0x00000040	@040056cc
	.word 0x000a6807	@040056d0
	.word 0x00060101	@040056d4
	.word 0x00083017	@040056d8
	.word 0x00100010	@040056dc
	.word 0x00000080	@040056e0
	.word 0x000a680e	@040056e4
	.word 0x00060101	@040056e8
	.word 0x00086016	@040056ec
	.word 0x00100010	@040056f0
	.word 0x00000040	@040056f4
	.word 0x000a6815	@040056f8
	.word 0x00060101	@040056fc
	.word 0x00086017	@04005700
	.word 0x00100010	@04005704
	.word 0x00000080	@04005708
	.word 0x000a681e	@0400570c
	.word 0x00060101	@04005710
	.word 0x00086018	@04005714
	.word 0x00100010	@04005718
	.word 0x00000100	@0400571c
	.word 0x000a6827	@04005720
	.word 0x00060101	@04005724
	.word 0x00084015	@04005728
	.word 0x00100010	@0400572c
	.word 0x00000020	@04005730
	.word 0x000a6831	@04005734
	.word 0x00060101	@04005738
	.word 0x00084016	@0400573c
	.word 0x00100010	@04005740
	.word 0x00000040	@04005744
	.word 0x000a6838	@04005748
	.word 0x00060101	@0400574c
	.word 0x00084017	@04005750
	.word 0x00100010	@04005754
	.word 0x00000080	@04005758
	.word 0x000a6841	@0400575c
	.word 0x00060101	@04005760
	.word 0x00084018	@04005764
	.word 0x00100010	@04005768
	.word 0x00000100	@0400576c
	.word 0x000a684a	@04005770
	.word 0x00060101	@04005774
	.word 0x00084019	@04005778
	.word 0x00100010	@0400577c
	.word 0x00000200	@04005780
	.word 0x000a6854	@04005784
	.word 0x00060101	@04005788
	.word 0xff2104ff	@0400578c
	.word 0x0cff2208	@04005790
	.word 0x2410ff23	@04005794
	.word 0xff2514ff	@04005798
	.word 0x24ff2618	@0400579c
	.word 0x0628ff05	@040057a0
	.word 0xff072cff	@040057a4
	.word 0x34ff0830	@040057a8
	.word 0x0a38ff09	@040057ac
	.word 0xff103cff	@040057b0
	.word 0x48ff1d44	@040057b4
	.word 0x1f4cff1e	@040057b8
	.word 0xff2050ff	@040057bc
	.word 0x68ff0164	@040057c0
	.word 0x036cff02	@040057c4
	.word 0x0f0470ff	@040057c8
	.word 0x080f2d04	@040057cc
	.word 0x2f0c0f2e	@040057d0
	.word 0x0f30100f	@040057d4
	.word 0x180f3114	@040057d8
	.word 0x06240f32	@040057dc
	.word 0x0f07280f	@040057e0
	.word 0x300f082c	@040057e4
	.word 0x0a340f09	@040057e8
	.word 0x0f10380f	@040057ec
	.word 0x440f173c	@040057f0
	.word 0x29480f28	@040057f4
	.word 0x0f2a4c0f	@040057f8
	.word 0x640f2b50	@040057fc
	.word 0x02680f01	@04005800
	.word 0x0f036c0f	@04005804
	.word 0x040f0470	@04005808
	.word 0x3b080f3a	@0400580c
	.word 0x0f3c0c0f	@04005810
	.word 0x140f3d10	@04005814
	.word 0x3f180f3e	@04005818
	.word 0x0f07240f	@0400581c
	.word 0x2c0f0828	@04005820
	.word 0x0a300f09	@04005824
	.word 0x0f10340f	@04005828
	.word 0x0c4f1738	@0400582c
	.word 0x193c0f18	@04005830
	.word 0x0f34440f	@04005834
	.word 0x4c0f3548	@04005838
	.word 0x37500f36	@0400583c
	.word 0x0f01640f	@04005840
	.word 0x6c0f0268	@04005844
	.word 0x04700f03	@04005848
	.word 0x00450400	@0400584c
	.word 0x0c004608	@04005850
	.word 0x48100047	@04005854
	.word 0x00491400	@04005858
	.word 0x1c004a18	@0400585c
	.word 0x4c20004b	@04005860
	.word 0x004d2400	@04005864
	.word 0x48000544	@04005868
	.word 0x074c0006	@0400586c
	.word 0x00085000	@04005870
	.word 0x58000954	@04005874
	.word 0x105c000a	@04005878
	.word 0x00176000	@0400587c
	.word 0x30001964	@04005880
	.word 0x4f00401a	@04005884
	.word 0x40500440	@04005888
	.word 0x0c405108	@0400588c
	.word 0x53104052	@04005890
	.word 0x40541440	@04005894
	.word 0x1c405518	@04005898
	.word 0x57204056	@0400589c
	.word 0x40582440	@040058a0
	.word 0x48405944	@040058a4
	.word 0x5b4c405a	@040058a8
	.word 0x405c5040	@040058ac
	.word 0x58405d54	@040058b0
	.word 0x5f5c405e	@040058b4
	.word 0x40606040	@040058b8
	.word 0x00006164	@040058bc
	.word 0x00084317	@040058c0
	.word 0x00100010	@040058c4
	.word 0x00000080	@040058c8
	.word 0x000a685e	@040058cc
	.word 0x00060101	@040058d0
	.word 0x00084218	@040058d4
	.word 0x00100010	@040058d8
	.word 0x00000100	@040058dc
	.word 0x000a6867	@040058e0
	.word 0x00060101	@040058e4
