#!/usr/bin/env python3
"""Cut the Bluetooth controller (Cortex-M4) blobs out of the unpacked stock user.bin into build/bt/ (local only, never committed).

Locators (user.bin, ARM9 VA = 0x08000000 + offset), found from the accessors at 0x08376cac / 0x08376cb4:
  blob A = 0x0824e518, 0x37d4 bytes   (stock copies it to ARM9 0x40002800: vector table + ROM-patch tables)
  blob B = 0x08251cec, 0x326c8 bytes  (stock copies it to PSRAM 0x04374000: M4 code)
Usage: bt_extract.py [path/to/user.bin]   (default ~/gigos/unpacked/user.bin)
"""
import hashlib, os, struct, sys

src = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/gigos/unpacked/user.bin")
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "build", "bt")
os.makedirs(out, exist_ok=True)
if not os.path.exists(src):
    print("no", src, "- writing empty blobs (BT start test will report 'no image')")
    for n in ("blob_a.bin", "blob_b.bin"):
        open(os.path.join(out, n), "wb").close()
    sys.exit(0)
d = open(src, "rb").read()
base = 0x08000000
# check the accessors still say what we think
def word(a): return struct.unpack("<I", d[a - base:a - base + 4])[0]
assert word(0x08376cbc) == 0x08251cec and word(0x08376cc0) == 0x326c8, "blob B accessor mismatch"
assert word(0x08376cc4) == 0x0824e518 and word(0x08376cc8) == 0x37d4, "blob A accessor mismatch"
for name, addr, size in (("blob_a.bin", 0x0824e518, 0x37d4), ("blob_b.bin", 0x08251cec, 0x326c8)):
    blob = d[addr - base:addr - base + size]
    open(os.path.join(out, name), "wb").write(blob)
    print(name, hex(addr), hex(size), hashlib.sha256(blob).hexdigest()[:16])
