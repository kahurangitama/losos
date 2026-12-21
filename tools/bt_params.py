"""Reproduce E281 parameter packing offline. No writes to hardware or files.

Run in the existing Unicorn environment. Never print or export NV identity.
"""
import hashlib
from pathlib import Path
import struct
from unicorn import Uc, UC_ARCH_ARM, UC_MODE_THUMB
from unicorn.arm_const import UC_ARM_REG_PC, UC_ARM_REG_SP

PS_HASH = "4b9af0b58b84bb8b0321b67a6a39c0c212ca8d48536991a815a8de099d41d3dd"
STOCK_HASH = "e6950e4838447f0956fc3747367ccc6e8540f892d1628c7f8cf1cc67831a96e0"
INIT_HASH = "28f35aae50073e3817a99c55deb6ee493a28c1f11fd335f9a8b1d6163c91c744"


def pack(ps, params, identity, variant, startup=0):
    """Run only stock copy loops, with explicit inputs to the conditional tail."""
    if hashlib.sha256(ps).hexdigest() != PS_HASH or len(params) != 268 or len(identity) != 8:
        raise ValueError("unexpected PS or NV record")
    cpu = Uc(UC_ARCH_ARM, UC_MODE_THUMB)
    cpu.mem_map(0, 0xb0000)
    cpu.mem_write(0, ps)
    sp = 0x04100000
    cpu.mem_map(sp, 4096)
    cpu.mem_map(0x042ce000, 4096)
    cpu.mem_write(0x042ce05c, struct.pack("<H", startup))
    cpu.reg_write(UC_ARM_REG_SP, sp)
    cpu.mem_write(sp + 288, params)
    cpu.mem_write(sp + 556, identity)
    # Start after clearing the 272-byte output. Skip runtime chip/board
    # checks at 0x3c14c. Keep NV word 244 and set 248 from the caller.
    for start, stop in [(0x3bdc0, 0x3c14c), (0x3c17a, 0x3c1c0)]:
        if start == 0x3c17a:
            cpu.mem_write(sp + 536, struct.pack("<I", variant))
        cpu.emu_start(start | 1, stop, timeout=500000, count=5000)
        if cpu.reg_read(UC_ARM_REG_PC) != stop:
            raise RuntimeError("unexpected stock control flow")
    return bytes(cpu.mem_read(sp + 4, 272))


def records(image, key, size):
    header = struct.pack("<HH", key, size)
    i = image.find(header)
    while i >= 0:
        if i + 4 + size <= len(image):
            yield i, image[i+4:i+4+size]
        i = image.find(header, i+1)


def main():
    root = Path.home() / "gigos"
    ps = (root / "unpacked/ps.bin").read_bytes()
    image = (root / "flash.bin").read_bytes()
    if hashlib.sha256(image).hexdigest() != STOCK_HASH:
        raise ValueError("unexpected stock image")
    for key, size in [(0x191, 8), (0x1ba, 268)]:
        rows = list(records(image, key, size))
        print(hex(key), "candidate offsets", [hex(i) for i, _ in rows],
              "distinct payloads", len({d for _, d in rows}))
    # Validate every source position against the driver's copy ranges.
    for shift in (0, 8):
        nv = bytes(((x + 1) >> shift) & 255 for x in range(268))
        ident = bytes(range(1, 9))
        expected = bytearray(272)
        expected[:244] = nv[:244]
        expected[76:82] = ident[:6]
        expected[248:252] = nv[244:248]
        expected[256:270] = nv[252:266]
        if pack(ps, nv, ident, 0) != expected:
            raise ValueError("stock mapping differs from E281 driver")
    # Use synthetic bytes to locate the six address bytes without exposing them.
    zero = pack(ps, bytes(268), bytes(8), 0)
    test = pack(ps, bytes(268), bytes(range(1, 9)), 0)
    print("identity byte mapping", [(i, v-1) for i, v in enumerate(test) if v != zero[i]])
    print("variant byte offsets", [i for i,v in enumerate(pack(ps, bytes(268), bytes(8), 1)) if v != zero[i]])
    init = (root / "unpacked/init_042ca4e8.bin").read_bytes()
    if hashlib.sha256(init).hexdigest() != INIT_HASH:
        raise ValueError("unexpected init image")
    startup, = struct.unpack_from("<H", init, 0x042ce05c - 0x042ca4e8)
    first = pack(ps, bytes(268), bytes(8), 0, startup=startup)
    if [(i, v) for i, v in enumerate(first) if v != zero[i]] != [(244, 1)]:
        raise ValueError("unexpected startup flag mapping")
    print("first startup sets byte 244 to 1")


if __name__ == "__main__":
    main()
