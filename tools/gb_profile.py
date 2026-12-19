#!/usr/bin/env python3
"""Summarise the `hot <pc> <count>` lines of the sc6531efm emulator (run with HOTN=100000) for the gb app: share per source
file and per function. Usage: gb_profile.py hot.txt gb.elf [arena_start (hex, default from the e281 ELF)]"""
import re, subprocess, sys, bisect
hot, elf = sys.argv[1], sys.argv[2]
base = int(sys.argv[3], 16) if len(sys.argv) > 3 else 0x041e78a8
pcs, tot = {}, 0
for l in open(hot):
    if l.startswith('hot'):
        _, pc, c = l.split(); pc = int(pc, 16); tot += int(c)
        if base <= pc < base + 0x40000: pcs[pc - base] = int(c)
inp = '\n'.join(hex(a) for a in pcs)
out = subprocess.run(['arm-none-eabi-addr2line', '-e', elf, '-f', '-C'], input=inp, capture_output=True, text=True).stdout.split('\n')
files, funcs = {}, {}
for i, (a, c) in enumerate(pcs.items()):
    fn, loc = out[2 * i], out[2 * i + 1].rsplit(':', 1)[0]
    loc = re.sub(r'.*/(apps/gb/[^ ]*)', r'\1', loc); loc = re.sub(r'.*/library/', 'std/', loc)
    files[loc] = files.get(loc, 0) + c
    funcs[fn] = funcs.get(fn, 0) + c
print('samples', tot, ' in app', sum(pcs.values()) * 100 // tot, '%')
for k, c in sorted(files.items(), key=lambda x: -x[1])[:12]: print(f'{c*100/tot:5.1f}% {k}')
print()
for k, c in sorted(funcs.items(), key=lambda x: -x[1])[:12]: print(f'{c*100/tot:5.1f}% {k[:90]}')
