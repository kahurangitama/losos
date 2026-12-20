"""Run real ARM resident + trial in Unicorn with a synthetic USB, clock and ADI."""
import json
from pathlib import Path
import struct
import subprocess
import sys

from unicorn import Uc, UC_ARCH_ARM, UC_MODE_ARM, UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE
from unicorn.arm_const import UC_ARM_REG_PC, UC_ARM_REG_SP, UC_CPU_ARM_926

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "debug"))
import ram


def symbols(directory):
    rows = subprocess.check_output(["arm-none-eabi-nm", directory/"e281.elf"], text=True)
    return {r[2]: int(r[0], 16) for r in map(str.split, rows.splitlines()) if len(r) == 3}


def emulate(resident, trial, mode):
    os_syms, trial_syms = symbols(resident), symbols(trial)
    raw = (trial / "trial.ram").read_bytes()
    tag = json.loads((trial / "manifest.json").read_text())["build"]
    data, sig = raw[56:-64], raw[-64:]
    assert raw[:56] == ram.header(tag, data)
    if mode == "tamper":
        data = data[:-1] + bytes([data[-1] ^ 1])
    packets = list(ram.frames(tag, data, sig))
    if mode == "no-host":
        packets.clear()
    if mode == "interrupted":
        packets = packets[:3]
    u = Uc(UC_ARCH_ARM, UC_MODE_ARM)
    u.ctl_set_cpu_model(UC_CPU_ARM_926)
    u.mem_map(0x100000, 1 << 20)
    u.mem_write(0x100000, (resident / "firmware.bin").read_bytes())
    u.mem_map(0x04100000, 3 << 20)
    for base in (0x20500000, 0x81003000, 0x82000000, 0x8b000000, 0x8c000000, 0x90000000, 0x90080000):
        u.mem_map(base, 0x2000)
    ticks = index = pos = adi = 0
    ack = bytearray()
    statuses = []
    counter = 5000

    def read(cpu, access, addr, size, value, user):
        nonlocal ticks, pos, counter
        if addr == 0x8100300c:
            v = ticks // 2
            ticks += 1
        elif addr == 0x82000004:
            v = 1 << 21
        elif addr == 0x8200000c:
            if adi == 0x58:
                counter -= 64
                v = counter
            else:
                v = int.from_bytes(cpu.mem_read(0x82001000 + adi, 4), "little")
        elif addr == 0x90000018:
            v = 1 << 10 if index < len(packets) else 0
        elif addr in (0x90000054, 0x90000110):
            v = 1
        elif addr == 0x90000100:
            v = 64
        elif addr == 0x90000150:
            v = 1 << 9
        elif addr == 0x90080010:
            v = int.from_bytes(packets[index][pos:pos+4], "big")
            pos += 4
        else:
            return
        cpu.mem_write(addr, struct.pack("<I", v))

    def write(cpu, access, addr, size, value, user):
        nonlocal adi, pos, index
        if addr == 0x82000008:
            adi = value
        elif addr == 0x90080008:
            ack.extend(value.to_bytes(4, "big"))
            if len(ack) == 64:
                assert pos == 64 and ack[:8] == packets[index][:8]
                statuses.append(ack[8])
                ack.clear()
                index += 1
                pos = 0

    for lo, hi in ((0x81003000, 0x81003fff), (0x82000000, 0x82001fff), (0x90000000, 0x90080fff)):
        u.hook_add(UC_HOOK_MEM_READ, read, begin=lo, end=hi)
        u.hook_add(UC_HOOK_MEM_WRITE, write, begin=lo, end=hi)
    normal, candidate = os_syms["sc_mmu_on"], trial_syms["__main"]
    for addr in (normal, candidate):
        u.hook_add(UC_HOOK_CODE, lambda cpu, *args: cpu.emu_stop(), begin=addr, end=addr)
    try:
        u.emu_start(0x100000, 0, timeout=60000000)
    finally:
        pc = u.reg_read(UC_ARM_REG_PC)
        print(mode, hex(pc), "frames", index, "last status", statuses[-1:], flush=True)
    assert index == len(packets)
    if mode == "valid":
        assert pc == candidate and not any(statuses)
        assert u.reg_read(UC_ARM_REG_SP) == ram.BASE
        assert u.mem_read(ram.BASE, len(data)) == data
        assert u.mem_read(0x82001048, 4) == struct.pack("<I", 14)
    else:
        assert pc == normal
        if mode == "tamper":
            assert statuses[-1] == 5


if __name__ == "__main__":
    for scenario in ("no-host", "interrupted", "tamper", "valid"):
        emulate(Path(sys.argv[1]), Path(sys.argv[2]), scenario)
