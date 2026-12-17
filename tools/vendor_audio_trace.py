#!/usr/bin/env python3
"""Run vendor audio routines from a stock Ergo E281 flash dump in Unicorn and log every register write.

No phone needed. The vendor firmware cannot boot in an emulator, so this loads the flash and the RAM-init
segments, stubs the ADI read/write helpers (ps.bin 0xa4b2 / 0xa532) and the RTOS delay, and calls one routine.

  venv/bin/python tools/vendor_audio_trace.py FLASH.bin UNPACKED_DIR [func_hex[:arg] ...]
e.g. ... 0x33c96:1   (vendor "codec on")
"""
import struct, sys, os
from unicorn import *
from unicorn.arm_const import *

flash = open(sys.argv[1], 'rb').read()
unp = sys.argv[2]
calls = sys.argv[3:] or ['0x33c96:1']

mu = Uc(UC_ARCH_ARM, UC_MODE_ARM)
mu.ctl_set_cpu_model(UC_CPU_ARM_926)
mu.mem_map(0, 0x400000); mu.mem_write(0, flash[:0x400000])
mu.mem_map(0x04000000, 0x00800000)          # PSRAM (+ slack)
mu.mem_map(0x03c00000, 0x00400000)          # stack region
mu.mem_map(0x30000000, 0x00100000)
mu.mem_map(0x40000000, 0x00100000)
MM = [(0x20000000, 0x1000000), (0x80000000, 0x10000000), (0x50000000, 0x100000), (0x60000000, 0x1000000),
      (0x10000000, 0x1000000), (0x8b000000, 0x1000), ]
mapped = []
def mm(a, s):
    for (x, y) in mapped:
        if a < x + y and x < a + s: return
    mu.mem_map(a, s); mapped.append((a, s))
for a, s in MM: mm(a, s)
# RAM-init segments the C runtime would copy (statics start with their link-time values)
for name, base in (('init_04000000.bin', 0x04000000), ('init_042ca4e8.bin', 0x042ca4e8),
                   ('init_40000000.bin', 0x40000000), ('init_40002000.bin', 0x40002000)):
    p = os.path.join(unp, name)
    if os.path.exists(p): mu.mem_write(base, open(p, 'rb').read())

# the vendor codec state struct (0x042ce818): [0] analog base, [4] digital base, [8] mode flags
mu.mem_write(0x042ce818, struct.pack('<III', 0x82001380, 0x82001280, 0))

# 0x042ce808 holds the base of the AUD digital codec block (0x8a002000). It comes from init_042ca4e8.bin above;
# do not override it (an earlier version forced it to the VBC base and mislabelled every AUD write as a VBC write).
assert struct.unpack('<I', bytes(mu.mem_read(0x042ce808, 4)))[0] == 0x8a002000, 'RAM-init segments missing or wrong'
ADI = {}
WRITES = []
cur = {'fn': None}

def rd32(a): return struct.unpack('<I', bytes(mu.mem_read(a, 4)))[0]

def is_audio_addr(a):
    return (0x82001000 <= a < 0x82002000) or (0x82003000 <= a < 0x82004000) or (0x8b000000 <= a < 0x8b001000) \
        or (0x30000000 <= a < 0x30001000) or (0x40014000 <= a < 0x4001c000) or (0x8b001000 <= a < 0x8b003000) \
        or (0x8d200000 <= a < 0x8d200100) or (0x8a002000 <= a < 0x8a003000) \
        or (0x20100000 <= a < 0x20104000) or (0x20500000 <= a < 0x20500400)

def on_mmio(uc, access, addr, size, val, ud):
    pc = uc.reg_read(UC_ARM_REG_PC)
    if access == UC_MEM_WRITE:
        WRITES.append(('W', addr, val & 0xffffffff, pc))
    else:
        WRITES.append(('R', addr, None, pc))
for a, s in mapped:
    if a >= 0x80000000 or a == 0x20000000: mu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, on_mmio, begin=a, end=a + s - 1)
mu.hook_add(UC_HOOK_MEM_WRITE, on_mmio, begin=0x30000000, end=0x300fffff)
mu.hook_add(UC_HOOK_MEM_WRITE, on_mmio, begin=0x40014000, end=0x4001bfff)

RET = 0x03fff000
def ret_lr(uc):
    lr = uc.reg_read(UC_ARM_REG_LR)
    uc.reg_write(UC_ARM_REG_PC, lr & ~1)
    cpsr = uc.reg_read(UC_ARM_REG_CPSR)
    uc.reg_write(UC_ARM_REG_CPSR, (cpsr | 0x20) if lr & 1 else (cpsr & ~0x20))

STUB_RET0 = {0x15dd2, 0x15e42, 0x15e6a, 0x15e0c, 0x16948, 0x178fe, 0x15014, 0xf4e4}   # RTOS mutex/time/delay
def code(uc, addr, size, ud):
    a = addr & ~1
    if a == 0xa4b2:                     # ADI read(r0=addr) -> value
        r0 = uc.reg_read(UC_ARM_REG_R0)
        v = ADI.get(r0 & 0xfff, 0)
        if r0 & 0xfff == 0x3d4:             # analog clock block: hardware raises the ready bits
            if v & 0x8000: v |= 0x1400
            if v & 0x200: v |= 0x18
        uc.reg_write(UC_ARM_REG_R0, v)
        WRITES.append(('AR', r0, v, uc.reg_read(UC_ARM_REG_LR)))
        ret_lr(uc)
    elif a == 0xa532:                   # ADI write(r0=addr, r1=val)
        r0, r1 = uc.reg_read(UC_ARM_REG_R0), uc.reg_read(UC_ARM_REG_R1)
        ADI[r0 & 0xfff] = r1 & 0xffff
        WRITES.append(('AW', r0, r1 & 0xffff, uc.reg_read(UC_ARM_REG_LR)))
        ret_lr(uc)
    elif a in STUB_RET0:
        if a in (0x16948, 0xf4e4): WRITES.append(('DELAY', uc.reg_read(UC_ARM_REG_R0), None, uc.reg_read(UC_ARM_REG_LR)))
        uc.reg_write(UC_ARM_REG_R0, 0); ret_lr(uc)
    elif a == RET:
        uc.emu_stop()
mu.hook_add(UC_HOOK_CODE, code, begin=0, end=0x3fffff)
mu.hook_add(UC_HOOK_CODE, code, begin=RET, end=RET + 4)

def unm(uc, access, addr, size, val, ud):
    pc = uc.reg_read(UC_ARM_REG_PC)
    base = addr & ~0xfffff
    if addr >= 0x01000000 and addr < 0xf0000000:
        print('AUTOMAP', hex(base), 'pc', hex(pc)); mm(base, 0x100000); return True
    print('UNMAPPED', access, hex(addr), 'pc', hex(pc)); return False
mu.hook_add(UC_HOOK_MEM_UNMAPPED, unm)

for c in calls:
    fn, _, arg = c.partition(':')
    fn = int(fn, 16); args = [int(x, 0) for x in arg.split(',')] if arg else []
    WRITES.append(('CALL', fn, args, 0))
    for i, v in enumerate(args[:4]): mu.reg_write(UC_ARM_REG_R0 + i, v)
    mu.reg_write(UC_ARM_REG_SP, 0x03ff0000)
    mu.reg_write(UC_ARM_REG_LR, RET | 1)
    mu.reg_write(UC_ARM_REG_CPSR, 0xd3 | (0x20 if fn & 1 else 0))
    try:
        mu.emu_start(fn | 1, RET, count=2000000)
    except UcError as e:
        print('STOP', c, e, 'pc', hex(mu.reg_read(UC_ARM_REG_PC)))

out = []
for k, a, v, pc in WRITES:
    if k == 'CALL': out.append(f'==== call {a:#x} args {v}')
    elif k == 'AW': out.append(f'ADI  W {a:#010x} <- {v:#06x}   (from {pc:#x})')
    elif k == 'AR': pass
    elif k == 'DELAY':
        if not (out and out[-1].startswith('     delay')): out.append(f'     delay {a} ms ...')
        continue
    elif k == 'W' and is_audio_addr(a): out.append(f'MMIO W {a:#010x} <- {v:#010x}   (pc {pc:#x})')

print('\n'.join(out))
