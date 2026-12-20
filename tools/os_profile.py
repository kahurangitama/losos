#!/usr/bin/env python3
"""Share of CPU time per function from the `hot <pc> <count>` lines of the sc6531efm emulator (HOTN=100000), for an OS ELF.
Usage: os_profile.py hot.txt e281.elf [top N, default 25]"""
import subprocess, sys
hot, elf = sys.argv[1], sys.argv[2]
top = int(sys.argv[3]) if len(sys.argv) > 3 else 25
pcs, tot = {}, 0
for l in open(hot):
    if l.startswith('hot '):
        _, pc, c = l.split(); pcs[int(pc, 16)] = int(c); tot += int(c)
out = subprocess.run(['arm-none-eabi-addr2line', '-e', elf, '-f', '-C'], input='\n'.join(hex(a) for a in pcs), capture_output=True, text=True).stdout.split('\n')
funcs = {}
for i, c in enumerate(pcs.values()):
    fn = out[2 * i]
    funcs[fn] = funcs.get(fn, 0) + c
WAIT = ('hw::millis', 'hw::delay_ms', 'LcdcDisplay>::wait_done', 'wfi', 'idle')
busy = sum(c for k, c in funcs.items() if not any(w in k for w in WAIT))
print(f'instructions {tot}, of them busy (not waiting for time or the panel) {busy}')
for k, c in sorted(funcs.items(), key=lambda x: -x[1])[:top]:
    print(f'{c*100/tot:5.1f}% {k[:100]}')
