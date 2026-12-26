"""Checks a firmware laid out by vendor/ergo/e281/map.x: ramgaps.py ELF. Fails if more than LIMIT bytes of the PSRAM are left out, or if
the start uses something that is not in RAM yet."""
import re
import subprocess
import sys

LIMIT = 1024
WINDOW = 0x04374000, 0x043b0000  # the Bluetooth controller's
TOP = 0x04400000


def layout(nm):
    s = {m[2]: int(m[1], 16) for m in re.finditer(r"^([0-9a-f]{8}) \w (_\w+)$", nm, re.M)}
    return [
        ("stack", 0x04000000, s["_stack_top"]),
        (".bss", s["_sbss"], s["_ebss"]),
        (".data", s["_sdata"], s["_edata"]),
        ("code, .low", s["_low_start"], s["_low_end"]),
        ("arena", s["_arena_start"], s["_arena_end"]),
        ("Bluetooth", *WINDOW),
        ("code, .high", s["_high_start"], s["_high_end"]),
        ("end", TOP, TOP),
    ]


def gaps(parts):
    out = []
    for (a, _, end), (b, start, _) in zip(parts, parts[1:]):
        if start < end:
            raise ValueError(f"{b} overlaps {a}")
        if start > end:
            out.append((end, start, a))
    return out


def early_uses(dump, main):
    """Addresses of code that is copied later (0x4b0000..0x800000), in the disassembly of .boot; only the jump to `main` is right."""
    found = re.findall(r"\t(?:\.word\t0x|blx?\t|b\w{0,2}\t)([0-9a-f]+)\b", dump)
    return sorted({hex(a) for a in (int(x, 16) for x in found) if 0x4b0000 <= a < 0x800000 and a & ~1 != main & ~1})


def main(elf):
    nm = subprocess.check_output(["arm-none-eabi-nm", elf], text=True)
    parts = layout(nm)
    for name, a, b in parts[:-1]:
        print(f"{a:#010x} {b:#010x} {b - a:9,}  {name}")
    lost = gaps(parts)
    for a, b, after in lost:
        print(f"gap of {b - a} bytes after {after}")
    total = sum(b - a for a, b, _ in lost)
    print(f"{total} of {TOP - 0x04000000:,} bytes left out")
    dump = subprocess.check_output(["arm-none-eabi-objdump", "-d", "-j", ".boot", elf], text=True)
    early = early_uses(dump, int(re.search(r"^([0-9a-f]{8}) \w __main$", nm, re.M)[1], 16))
    if early:
        print("the start uses what is not copied yet:", *early)
    return total > LIMIT or bool(early)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
