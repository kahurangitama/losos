"""Replay the normal channel selector of the captured E281 ROM, offline only."""
import hashlib
from pathlib import Path
import struct
import sys

from unicorn import Uc, UC_ARCH_ARM, UC_MODE_THUMB, UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE, UC_MEM_READ
from unicorn.arm_const import UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_SP

ROM_SHA = "6b0b520002dd9bda5d9c10b2efa582c0bee3ef9dc4ca7006be611dc481f1b3e8"


def replay(rom, strap=2, raw=0, status=0x77777777, serial=b"", base=0x84000000,
           *, rtc=0, marker=0, retained=0, trace=None):
    uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB)
    uc.mem_map(0, len(rom))
    uc.mem_write(0, rom)
    for addr in (0x10000000, 0x20500000, 0x40000000, 0x81003000,
                 0x82000000, 0x83000000, 0x84000000, 0x87000000, 0x8a000000, 0x8b000000, 0x8c000000):
        uc.mem_map(addr, 0x4000)

    def word(addr, value):
        uc.mem_write(addr, struct.pack("<I", value))

    word(0x10000020, 0x36353632)  # normal E281 NOR header
    word(0x8200157c, rtc)
    word(0x8b000228, marker)
    word(0x40002000, retained)
    word(0x205000e0, strap)
    word(0x87000008, raw)
    word(0x8700002c, status)
    word(0x8b0000a8, 0x80040)
    uc.reg_write(UC_ARM_REG_SP, 0x40001d24)
    uc.reg_write(UC_ARM_REG_LR, 0x1e79)
    pending = bytearray(serial)
    reads = []

    def read(cpu, access, addr, size, value, user):
        if addr == 0x81003004:
            # Two equal reads for each simulated 1 ms tick.
            word(addr, len(reads) // 2)
            reads.append(addr)
        elif addr == base + 12:
            word(addr, len(pending))
        elif addr == base + 4 and pending:
            word(addr, pending.pop(0))

    exits = {0x1e78: "NOR path", 0x16ec: "USB", 0x1db0: "UART"}

    def stop(cpu, addr, size, user):
        if addr in exits:
            cpu.emu_stop()

    if trace is not None:
        def record(cpu, access, addr, size, value, user):
            if addr >= 0x10000000 and not 0x40000000 <= addr < 0x40002000:
                trace.add(("R" if access == UC_MEM_READ else "W", addr))

        uc.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, record)
    uc.hook_add(UC_HOOK_MEM_READ, read)
    uc.hook_add(UC_HOOK_CODE, stop)
    uc.emu_start(0x1e0d, 0x16000, count=50000)
    return exits[uc.reg_read(UC_ARM_REG_PC)], int.from_bytes(uc.mem_read(0x8b000228, 4), "little")


if __name__ == "__main__":
    image = Path(sys.argv[1]).read_bytes()
    if hashlib.sha256(image).hexdigest() != ROM_SHA:
        raise SystemExit("unexpected ROM revision")
    cases = [
        ("idle", {}, ("NOR path", 0)),
        ("low strap", dict(strap=0), ("USB", 0x5a00)),
        ("CALL", dict(raw=1, status=0x77777700), ("USB", 0x5a00)),
        ("row 1", dict(raw=1, status=0x10), ("NOR path", 0)),
        ("column 1", dict(raw=1, status=1), ("NOR path", 0)),
        ("slot 1 only", dict(raw=2, status=0), ("NOR path", 0)),
        ("two sync", dict(serial=b"~~"), ("NOR path", 0)),
        ("UART1 first", dict(serial=b"~x~~", raw=1, status=0), ("UART", 0x6a00)),
        ("UART0", dict(serial=b"~~~", base=0x83000000), ("UART", 0x7a00)),
    ]
    for name, inputs, expected in cases:
        observed = replay(image, **inputs)
        print(name, observed[0], hex(observed[1]))
        if observed != expected:
            raise SystemExit(f"unexpected result for {name}")

    # Deliberately preload stale values. A marker left intact is not a USB exit.
    for rtc in (0, 0x0100, 0xa500, 0xfe00, 0xff00):
        for marker in (0, 0x5a00):
            for retained in (0, 0xff525354):
                trace = set()
                result = replay(image, rtc=rtc, marker=marker, retained=retained, trace=trace)
                required = {0x205000e0, 0x87000008, 0x8700002c, 0x40002000}
                accessed = {addr for op, addr in trace if op == "R"}
                if (result != ("NOR path", marker) or not required <= accessed
                        or (0x10000020 in accessed) != (retained == 0)
                        or 0x8b000228 in accessed
                        or any(addr >> 16 in (0x8200, 0x8a00, 0x8c00) for addr in accessed)):
                    raise SystemExit(f"unexpected idle trace: {result} {sorted(trace)}")
    print("20 idle state combinations returned to NOR path")
    print("Retained-record trace:", " ".join(f"{op}:{addr:#x}" for op, addr in sorted(trace)))
