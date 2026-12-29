"""Runs the real reader.bin on an emulated ARM9 with the USB registers of the chip played by hand. Needs `unicorn`.
    python tools/installer/test/reader_emu.py flash.bin"""
import struct, sys
from pathlib import Path
from unicorn import Uc, UC_ARCH_ARM, UC_MODE_ARM, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE, UC_HOOK_MEM_INVALID
from unicorn.arm_const import UC_ARM_REG_CPSR, UC_CPU_ARM_926

root = Path(__file__).resolve().parents[3]
flash = (Path(sys.argv[1]).read_bytes())[:4 << 20]
rom = bytes(i * 7 & 255 for i in range(0x16000))
USB, ASK = 0x90000000, []
MAGIC = 0x3144524C
u = Uc(UC_ARCH_ARM, UC_MODE_ARM)
u.ctl_set_cpu_model(UC_CPU_ARM_926)  # its page tables are not those of later ones
u.mem_map(0x40000000, 0x10000)
u.mem_map(0, 0x16000 + 0xA000); u.mem_write(0, rom)
u.mem_map(0x10000000, 4 << 20); u.mem_write(0x10000000, flash)
for a in (0x80001000, 0x8B000000, USB, USB + 0x80000): u.mem_map(a, 0x1000)
# for our own start, the panel and the keys: plain memory in place of the registers, but for what has to answer
for a, n in ((0x20000000, 0x1000), (0x20500000, 0x3000), (0x20800000, 0x1000), (0x20A00000, 0x1000), (0x8D200000, 0x1000), (0x82000000, 0x2000), (0x81003000, 0x1000),
             (0x87000000, 0x1000), (0x00100000, 0x1000), (0x8C000000, 0x1000), (0x8A000000, 0x3000), (0x82003000, 0x1000), (0x60000000, 0x40000), (0x04000000, 4 << 20), (0x8B001000, 0x2000)): u.mem_map(a, n)
bus, ram, clock = [], dict(id=6, stuck=None), [0]
for a, v in ((0x8B00035C, 0x36320000), (0x8B000360, 0x53433635), (0x8B000364, 1)): u.mem_write(a, struct.pack("<I", v))
u.mem_write(0x40004000, (root / "build/installer/reader.bin").read_bytes())
u.mem_write(0x40009000 - 0x1800, b"\xa5" * 0x1800)  # the stack
sent, packets, writes = bytearray(), [], []
state = dict(fifo=b"", at=0, n=0)

def put(a, v): u.mem_write(a, struct.pack("<I", v))
def played(uc, kind, a, size, value, _):
    if a == 0x04000001 and not uc.mem_read(0x20000084, 1)[0] & 1: uc.mem_write(a, bytes([ram["id"]]))
    elif a == ram["stuck"]: put(a, int.from_bytes(uc.mem_read(a, 4), "little") | 0x100)
    elif a == 0x81003000 + 0xC: clock[0] += 1; put(a, clock[0] // 4)
    elif a == 0x82000004: put(a, 1 << 21)
    elif a == 0x8200000C:  # the analog die: what was written there; the codec's clocks and outputs are always ready
        r = 0x82000000 + (int.from_bytes(uc.mem_read(0x82000008, 4), "little") & 0xFFF | 0x1000)
        put(a, int.from_bytes(uc.mem_read(r, 4), "little") & 0xFFFF | (0x1418 if r == 0x820013D4 else 0))
    elif a == 0x20800000: put(a, 0)
    elif a == 0x60020000: put(a, 0x91)
def panel(uc, kind, a, size, value, _): bus.append((a >> 17 & 1, value & 0xFF))
def read(uc, kind, a, size, value, _):
    if a == 0x80001004: put(a, 1 << 5 if packets else 0)
    elif a == USB + 0x18: put(a, 1 << 10 if packets else 0)
    elif a == USB + 0x110:
        state.update(fifo=packets.pop(0), at=0); put(a, 1)
        put(USB + 0x100, len(state["fifo"]))
    elif a == USB + 0x80010:
        put(a, int.from_bytes(state["fifo"].ljust(64, b"\0")[state["at"]:state["at"] + 4], "big")); state["at"] += 4
    elif a == USB + 0x150: put(a, 1 << 9)
def write(uc, kind, a, size, value, _):
    if a == USB + 0x148: state["n"] = value & 0x1FFFF
    elif a == USB + 0x80008:
        d = (value & 0xFFFFFFFF).to_bytes(4, "big"); sent.extend(d[:min(4, state["n"])]); state["n"] -= min(4, state["n"])
    elif not (0x40000000 <= a < 0x40010000 or USB <= a < USB + 0x81000): writes.append((hex(a), value))
def lost(uc, kind, a, size, value, _):
    print(f"reached outside: {a:#x}"); return False
u.hook_add(UC_HOOK_MEM_READ, played, begin=0x04000000, end=0x043FFFFF) if ram['stuck'] else None
u.hook_add(UC_HOOK_MEM_READ, played, begin=0x04000000, end=0x04000003); u.hook_add(UC_HOOK_MEM_READ, played, begin=0x20800000, end=0x20800003)
u.hook_add(UC_HOOK_MEM_READ, played, begin=0x60000000, end=0x60040000); u.hook_add(UC_HOOK_MEM_READ, played, begin=0x81003000, end=0x82001FFF); u.hook_add(UC_HOOK_MEM_WRITE, panel, begin=0x60000000, end=0x60040000)
u.hook_add(UC_HOOK_MEM_READ, read); u.hook_add(UC_HOOK_MEM_WRITE, write); u.hook_add(UC_HOOK_MEM_INVALID, lost)
pc = [0x40004000]
from unicorn.arm_const import UC_ARM_REG_PC
def ask(what, at, n, before=b"", rounds=400):
    sent.clear(); state["last"] = -1; packets.append(before + struct.pack("<4I", MAGIC, what, at, n))
    for _ in range(rounds):
        u.emu_start(pc[0], 0xFFFFFFF0, count=20000 if rounds == 400 else 4000000)
        pc[0] = u.reg_read(UC_ARM_REG_PC) | (u.reg_read(UC_ARM_REG_CPSR) >> 5 & 1)
        if not packets and len(sent) >= 16 and len(sent) == state.get("last"): break
        state["last"] = len(sent)
    return struct.unpack("<4I", sent[:16]), bytes(sent[16:])
def total(d):
    a, b = 1, 0
    for w in struct.unpack(f"<{len(d) // 4}I", d): a = a + w & 0xFFFFFFFF; b = b + a & 0xFFFFFFFF
    return a ^ (b << 16 & 0xFFFFFFFF | b >> 16)

def words(d): return struct.unpack(f"<{len(d) // 4}I", d)
PARTS = ("read", "start", "sound", "image", "write")  # each starts from nothing: run them side by side, or all in one go without a name
if len(sys.argv) < 3:
    import subprocess
    sys.exit(max([p.wait() for p in [subprocess.Popen([sys.executable, *sys.argv[:2], n]) for n in PARTS]]))
part_ = sys.argv[2]; assert part_ in PARTS
if part_ == "read":
    h, d = ask(0, 0, 0); assert d == struct.pack("<3I", 0x36320000, 0x53433635, 1), d
    for at in (0, 0x90000, 0x3FF000):
        want = flash[at:at + 4096]; h, d = ask(1, 0x10000000 + at, 4096)
        assert d == want and h == (total(want), 1, 0x10000000 + at, 4096), (hex(at), h, len(d))
    h, d = ask(1, 0x100, 64, b"rubbish\x4c\x52"); assert d == rom[0x100:0x140], "after rubbish"
    h, d = ask(2, 0x10000000 + 0x10000, 0x10000); assert not d and h[0] == total(flash[0x10000:0x20000])
    for at, n in ((0x04000000, 64), (0x10000002, 64), (0x15FFC, 8), (0x8B000000, 4), (0x10FFFFFC, 8), (0x10000000, 4100)):
        h, d = ask(1, at, n); assert h[1] == 0xFFFFFFFF and not d, ("not refused", hex(at))
    assert not writes, writes

    print("the reader reads, sums, refuses what is not allowed, and wrote to nothing but its own RAM and the USB")
if part_ == "start":
    # ---- our own start and what follows; first nothing but the start is taken
    writes.clear()
    for w in (17, 18, 19, 20, 21, 22, 23, 24): assert ask(w, 0, 0)[0][1] == 0xFFFFFFFF, w
    h, d = ask(16, 0, 0, rounds=60); assert h[1] == 16 and words(d)[0] == 1 and words(d)[1] >> 8 == 6 and words(d)[2] == 0, (h, words(d))
    where = {int(a, 16) >> 12 for a, _ in writes if not 0x04000000 <= int(a, 16) < 0x04400000}
    assert (0x20A00 not in where) or {a for a, _ in writes if int(a, 16) >> 12 == 0x20A00} == {"0x20a00200"}, "the flash controller"
    u.hook_add(UC_HOOK_MEM_READ, played, begin=0x04012340, end=0x04012343); ram["stuck"] = 0x04012340
    h, d = ask(16, 0, 0, rounds=60); assert words(d)[0] == 1 and words(d)[2] >= 1 and words(d)[3] == 0x04012340, words(d)
    ram.update(stuck=None, id=9); h, d = ask(16, 0, 0, rounds=60); assert words(d)[0] == 0, words(d)
    ram["id"] = 6; ask(16, 0, 0, rounds=60)
    assert ask(17, 0x8C000144, 0x2035)[0][1] == 17 and u.mem_read(0x8C000144, 2) == b"\x35\x20"
    for a in (0x20A00000, 0x8C000400, 0x04000000, 0x40004000): assert ask(17, a, 0)[0][1] == 0xFFFFFFFF, hex(a)
    writes.clear(); bus.clear(); h, d = ask(18, 0, 0, rounds=60); assert h[1] == 18 and words(d) == (0x91919191, 0x91919191, 0x919191), words(d)
    assert [v & 1 for w, v in writes if w == '0x8b000224'] == [1, 0, 1], 'the panel was not reset'
    assert [b for b in bus if b[0] == 0] == [(0, c) for c in (0x04, 0xD3, 0xDA, 0xDB, 0xDC)], bus
    bus.clear(); ask(19, 0, 0x36); ask(19, 1, 0xC8); assert bus == [(0, 0x36), (1, 0xC8)], bus
    bus.clear(); h, _ = ask(20, 128 << 16 | 160, 0, rounds=60); assert h[1] == 20
    at = [i for i, b in enumerate(bus) if b == (0, 0x2C)][0]; px = bytes(v for k, v in bus[at + 1:])
    assert bus[1:5] == [(1, 0), (1, 0), (1, 0), (1, 127)] and len(px) == 128 * 160 * 2
    assert px[:2] == b"\xff\xff" and px[(10 * 128 + 10) * 2:][:2] == b"\0\0" and px[(10 * 128 + 100) * 2:][:2] == b"\xf8\0" and px[(90 * 128 + 60) * 2:][:2] == b"\0\x1f"
    assert ask(20, 9000 << 16 | 160, 0)[0][1] == 0xFFFFFFFF
    writes.clear(); assert ask(21, 100, 0)[0][1] == 21 and ('0x8200153c', 0x1E) in writes; ask(21, 1008, 0); assert ('0x8200153c', 8) in writes
    h, d = ask(24, 0x8200153C, 0); assert h[1] == 24 and len(d) == 4; assert ask(24, 0x20A00000, 0)[0][1] == 0xFFFFFFFF
    ask(23, 22, 1); ask(23, 28, 0); v = struct.unpack('<3I', u.mem_read(0x8A000080, 12)); assert v[0] & 0x1040 == 0x40 and v[1] & 0x1040 == v[2] & 0x1040 == 0x1040, [hex(x) for x in v]
    assert ask(23, 64, 0)[0][1] == 0xFFFFFFFF
    h, d = ask(22, 0x1F1F, 0); assert words(d)[:2] == (0, 0)
    put(0x87000008, 1); put(0x8700002C, 0x21); h, d = ask(22, 0x1F1F, 0); assert words(d)[0] == 1 * 5 + 2 + 1, words(d)
    assert not any(a >> 12 == 0x20A00 and a != 0x20A00200 for a in (int(a, 16) for a, _ in writes)), "the flash controller"
    print("our start, a bad RAM and an unknown one, pins, panel, picture, light and keys: as they should; the flash controller got no command")
if part_ == "sound":
    ask(16, 0, 0, rounds=60)
    # ---- sound: silent at first, only the amplifier that is meant, never louder than allowed
    writes.clear(); loud = lambda: [v if v < 0x8000 else v - 0x10000 for a, v in writes if int(a, 16) in (0x82003000, 0x82003004) for v in [v & 0xFFFF]]
    assert ask(25, 11, 1)[0][1] == 0xFFFFFFFF or not any(loud()), "a tone before one was asked for"
    last_ = lambda r: next((v for w, v in reversed(writes) if int(w, 16) == r), 0)
    h, d = ask(25, 1, 0, rounds=200); assert h[1] == 25 and words(d)[0] == 1 and not any(loud()), (h, words(d))
    h, d = ask(25, 11, 1, rounds=60); assert h[1] == 25 and not any(loud()) and last_(0x820013A0) & 0x823 == 0x821 and not last_(0x82001380) & 0x580, hex(last_(0x820013A0))
    h, d = ask(25, 1, 60, rounds=60); assert h[1] == 25 and max(loud()) == 60 == -min(loud()), (max(loud()), min(loud()))
    writes.clear(); h, d = ask(25, 1, 1000, rounds=60); assert max(loud()) == 1000 == -min(loud())
    for bad in ((1, 1001), (1, 12000), (2, 0), (8, 0xA0A0), (10, 2), (11, 2), (0x1000001, 0)): assert ask(25, *bad)[0][1] == 0xFFFFFFFF, bad
    writes.clear(); h, d = ask(25, 11, 0, rounds=60); assert not any(loud()) and last_(0x820013A0) & 0x823 == 0x822 and last_(0x82001380) & 0x580 == 0x580, hex(last_(0x820013A0))
    h, d = ask(25, 9, 0, rounds=60); assert h[1] == 25 and len(d) == 32
    writes.clear(); h, d = ask(25, 0, 0, rounds=200); assert h[1] == 25 and words(d)[0] == 0 and not any(loud()) and not last_(0x820013A0) & 0x823 and not last_(0x82001380) & 0x580
    h, d = ask(26, 0, 0, rounds=60); assert h[1] == 26 and len(d) == 12
    assert not any(a >> 12 == 0x20A00 and a != 0x20A00200 for a in (int(a, 16) for a, _ in writes)), "the flash controller"
    print("sound: silent until asked, one amplifier at a time, no louder than 1000, off at the end")
if part_ == "image":
    ask(16, 0, 0, rounds=60)
    # ---- our system from RAM: an image with a page more than what stays, sent through the USB
    image = bytearray((i * 37 ^ i >> 9) & 255 for i in range(5 * 4096 - 100)); image[:4] = b"\xfe\xff\xff\xea"; image[0x24:0x28] = b"BOOT"; stays = 2 * 4096 - 50
    def part(at, d):
        sent.clear(); state["last"] = -1; m = struct.pack("<4I", MAGIC, 33, at, len(d)) + d
        packets.extend(m[i:i + 64] for i in range(0, len(m), 64))
        for _ in range(60):
            u.emu_start(pc[0], 0xFFFFFFF0, count=200000); pc[0] = u.reg_read(UC_ARM_REG_PC) | (u.reg_read(UC_ARM_REG_CPSR) >> 5 & 1)
            if not packets and len(sent) >= 16 and len(sent) == state["last"]: break
            state["last"] = len(sent)
        return struct.unpack("<4I", sent[:16])
    assert part(0, bytes(64))[1] == 0xFFFFFFFF, "a part before the image is told"
    assert ask(34, 0, 0)[0][1] == 0xFFFFFFFF and ask(32, 100, 200)[0][1] == 0xFFFFFFFF
    assert ask(32, len(image), stays)[0][1] == 32
    padded = bytes(image) + bytes(-len(image) % 4)
    assert part(8192, padded[8192:12288])[1] == 0xFFFFFFFF, "out of order"
    for at in range(0, len(padded), 4096):
        assert ask(34, 0, 0)[0][1] == 0xFFFFFFFF, "not whole yet"
        assert part(at, padded[at:at + 4096])[:2] == (total(padded[at:at + 4096]), 33)
    sent.clear(); packets.append(struct.pack("<4I", MAGIC, 34, 0, 0))
    for _ in range(200):
        u.emu_start(pc[0], 0xFFFFFFF0, count=200000); pc[0] = u.reg_read(UC_ARM_REG_PC) | (u.reg_read(UC_ARM_REG_CPSR) >> 5 & 1)
        if u.reg_read(UC_ARM_REG_PC) < 0x40000000: break
    word = lambda a: struct.unpack("<I", u.mem_read(a, 4))[0]
    first = word(0x04004000 + 4); assert first & 0x3FF == 0x11, hex(first)
    seen = b"".join(bytes(u.mem_read(word((first & ~0x3FF) + i * 4) & ~0xFFF, 4096)) for i in range(5))
    assert seen[:len(image)] == image, "the pages show another image"
    assert word((first & ~0x3FF) + 5 * 4) == 0x00105000 | 0xFFA and word(0x04004000 + 0x400 * 4) >> 20 == 0x400
    assert u.reg_read(UC_ARM_REG_PC) == 0x00100000 and not u.mem_read(USB, 1)[0] & 1, hex(u.reg_read(UC_ARM_REG_PC))
    print("an image sent in parts lies where the pages show it, and it is started")
if part_ == "write":
    # the flash chip behind the controller, as in emu/sc6531/src/sfc.rs; what is mapped at 0 is its content
    ask(16, 0, 0, rounds=60)
    u.mem_unmap(0, 0x20000); u.mem_unmap(0x100000, 0x1000); u.mem_map(0, 4 << 20); u.mem_write(0, flash)
    SFC, chip = 0x20A00000, dict(wel=False, volatile=False, stiff=False, status=0, id=b"\xef\x40\x16", dead=False, did=[], busy=0)
    reg = lambda o: int.from_bytes(u.mem_read(SFC + o, 4), "little")
    def run_chip():
        tx, rx = b"", []
        for i in range(12):
            t = u.mem_read(SFC + 0x70 + i, 1)[0]
            if not t & 1: continue
            k = (t >> 3 & 3) + 1; w = bytes(u.mem_read(SFC + 0x40 + i * 4, 4))
            if t >> 5 & 3 == 0: tx += w[:k][::-1] if t & 0x80 else w[:k]
            else: rx.append((i, k, t & 0x80))
        c, a = tx[0], int.from_bytes(tx[1:4], "big")
        if rx:
            total_ = sum(k for _, k, _ in rx); chip["busy"] = max(0, chip["busy"] - 1)
            d = {0x9F: chip["id"], 0x05: bytes([chip["status"] | chip["wel"] << 1 | (chip["busy"] > 0)]) * 4, 0x03: bytes(u.mem_read(a, total_)) if c == 3 else b""}[c]
            for i, k, first in rx:
                b, d = d[:k], d[k:]; put(SFC + 0x40 + i * 4, int.from_bytes(b.ljust(4, b"\0"), "little" if first else "big"))
        elif c == 0x06: chip["wel"] = True
        elif c == 0x50: chip["volatile"] = True
        elif c == 0x01:
            assert chip["volatile"] and not chip["wel"] and len(tx) == 2, "the lasting protection would change"
            chip["volatile"] = False
            if not chip["stiff"]: chip["status"] = tx[1]
        elif c in (0x20, 0x02):
            assert chip["wel"] and not chip["busy"], "written while busy or not enabled"
            assert c != 0x20 or a % 4096 == 0
            chip["did"].append((c, a)); chip.update(wel=False, busy=3)
            if chip["dead"] or chip["status"] & 0x7C and a < 2 << 20: return
            if c == 0x20: u.mem_write(a, b"\xff" * 4096)
            else:
                assert a >> 8 == a + len(tx) - 5 >> 8, "over a page"
                u.mem_write(a, bytes(x & y for x, y in zip(u.mem_read(a, len(tx) - 4), tx[4:])))
        else: raise SystemExit(f"command {c:#x}")
    def sfc(uc, kind, a, size, value, _):
        if a == SFC + 4 and value & 1: chip["go"] = True; put(SFC + 0x10, 0); run_chip()
        elif a == SFC + 8: [put(SFC + 0x70 + i * 4, 0) for i in range(3)]
    def sfc_read(uc, kind, a, size, value, _): put(a, 1)
    u.hook_add(UC_HOOK_MEM_WRITE, sfc, begin=SFC, end=SFC + 0x1FF); u.hook_add(UC_HOOK_MEM_READ, sfc_read, begin=SFC + 0x10, end=SFC + 0x13)
    def with_data(what, at, d):
        sent.clear(); state["last"] = -1; m = struct.pack("<4I", MAGIC, what, at, len(d)) + d
        packets.extend(m[i:i + 64] for i in range(0, len(m), 64))
        for _ in range(200):
            u.emu_start(pc[0], 0xFFFFFFF0, count=400000); pc[0] = u.reg_read(UC_ARM_REG_PC) | (u.reg_read(UC_ARM_REG_CPSR) >> 5 & 1)
            if not packets and len(sent) >= 16 and len(sent) == state["last"]: break
            state["last"] = len(sent)
        return struct.unpack("<4I", sent[:16]), words(bytes(sent[16:]))
    writer = (root / "build/installer/writer.bin").read_bytes(); assert len(writer) == 16384
    assert all(ask(w, 0x3C0000, 4096)[0][1] == 0xFFFFFFFF for w in (48, 49, 51)) and with_data(50, 0x100000, bytes(4096))[0][1] == 0xFFFFFFFF, "a writer nobody has sent"
    ask(32, 16384, 16384)
    for at in range(0, 16384, 4096): assert with_data(33, at, writer[at:at + 4096])[0][1] == 33
    assert with_data(50, 0x100000, bytes(4096))[0][1] == 0xFFFFFFFF, "before the line is told"
    line = next(a for a in range(0x300000, 4 << 20, 4096) if flash[a + 4:a + 12] == flash[0x3C0004:0x3C000C] or flash[a + 4:a + 8] == struct.pack("<2H", 439, 4))
    tell = lambda at: words(ask(48, at, 4 << 20, rounds=60)[1])
    assert tell(line + 4096)[0] == 1 == tell(line - 4096)[0] and with_data(50, 0x100000, bytes(4096))[0][1] == 0xFFFFFFFF, "a wrong line"
    chip["status"] = 0xB8; assert tell(line)[0] == 3; chip["status"] = 0x38  # what the vendor leaves: the lower half is protected
    chip["id"] = b"\0\0\0"; assert tell(line)[0] == 2; chip["id"] = b"\xef\x40\x16"
    assert not chip["did"], "asking has written"
    a = tell(line); assert a[0] == 0 and a[2] == 0x38 == chip["status"], [hex(x) for x in a]  # told, and not touched by asking
    print("chip, status, battery:", [hex(x) for x in a])
    chip["stiff"] = True; assert with_data(50, 0x100000, bytes(4096))[1][0] == 3 and not chip["did"]; chip["stiff"] = False
    fresh = lambda k: bytes((i * k ^ i >> 8) & 255 for i in range(4096)); now = bytearray(flash)
    for at, d in ((0x100000, fresh(7)), (line - 4096, fresh(11)), (0x200000, b"\xff" * 4096), (0, fresh(3)[:0x20] + b"\x32\x36\x35\x36" + fresh(5)[0x24:])):
        chip["did"].clear(); h, r = with_data(50, at, d); assert h[0] == total(d) and r == (0, 1), (hex(at), h, r); now[at:at + 4096] = d
        assert {a >> 12 for _, a in chip["did"]} == {at >> 12} and [c for c, _ in chip["did"]].count(0x20) == 1
        chip["did"].clear(); h, r = with_data(50, at, d); assert r == (0, 0) and not chip["did"], "again, though it was right"
    assert bytes(u.mem_read(0, 4 << 20)) == bytes(now), "something else has changed"
    assert with_data(50, 0, bytes(4096))[1][0] != 0, "a start that the boot ROM would not take"
    for at in (line, 0x3FF000, 0x100004, 4 << 20): assert with_data(50, at, fresh(7))[1][0] == 9, hex(at)
    h, d = ask(49, 0x100000, 4096); assert d == now[0x100000:0x101000]
    h, d = ask(51, 0x100000, 0x4000, rounds=60); assert words(d)[0] == total(now[0x100000:0x104000])
    assert chip["status"] == 0
    chip["dead"] = True; assert with_data(50, 0x101000, fresh(9))[1][0] == 10; chip["dead"] = False
    assert bytes(u.mem_read(0, 4 << 20)) == bytes(now)
    print("the writer writes what it is told, only below the line, and only where something is different; a wrong line, a protected or a dead chip are told")
deep = next(i for i in range(0, 0x3000, 4) if u.mem_read(0x40009000 - 0x1800 + i, 4) != b"\xa5" * 4)
print(f"the stack: at most {0x1800 - deep} of {0x1800} bytes used"); assert deep > 0x400 or part_ in ("image", "write")
