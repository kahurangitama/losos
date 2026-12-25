# Differential CPU test: Unicorn trace vs our Rust trace (TRACE=1)
import sys
from unicorn import *
from unicorn.arm_const import *
flash=open(sys.argv[1],'rb').read()
N=int(sys.argv[2])
mu=Uc(UC_ARCH_ARM,UC_MODE_ARM); mu.ctl_set_cpu_model(UC_CPU_ARM_926)
mu.mem_map(0,0x400000); mu.mem_write(0,flash[:0x400000])
for a,s in [(0x4000000,0x400000),(0x40000000,0x100000),(0x30000000,0x100000),(0x20000000,0x1000000),(0x50000000,0x100000),(0x60000000,0x1000000),(0x80000000,0x10000000)]:
    mu.mem_map(a,s)
mu.reg_write(UC_ARM_REG_CPSR,0xd3)
regs=[UC_ARM_REG_R0+i for i in range(12)]+[UC_ARM_REG_SP,UC_ARM_REG_LR]
out=open(sys.argv[3],'w')
cnt=[0]
def hook(uc,addr,size,ud):
    cnt[0]+=1
    if cnt[0]>N: uc.emu_stop(); return
    op=int.from_bytes(uc.mem_read(addr,size),'little')
    cp=uc.reg_read(UC_ARM_REG_CPSR)
    vals=[uc.reg_read(r) for r in regs]
    t=cp&0x20
    out.write("%08x: %0*x r0=%s sp=%08x lr=%08x cpsr=%08x\n"%(addr,4 if t else 8,op," ".join("%08x"%v for v in vals[:12]),vals[12],vals[13],cp))
mu.hook_add(UC_HOOK_CODE,hook)
def invalid(uc,ud):
    pc=uc.reg_read(UC_ARM_REG_PC); op=int.from_bytes(uc.mem_read(pc,4),'little')
    cp=uc.reg_read(UC_ARM_REG_CPSR)
    if (op&0x0f000010)==0x0e000010:
        uc.reg_write(UC_ARM_REG_CPSR,cp|0x40000000)
    uc.reg_write(UC_ARM_REG_PC,pc+4); return True
mu.hook_add(UC_HOOK_INSN_INVALID,invalid)
try: mu.emu_start(0,0xffffffff,count=N+10)
except UcError as e: print('stop',e)
