"""Generate candidate instruction listings, preserving the original capture."""
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys

if __name__ == "__main__":
    src = Path(sys.argv[1]).resolve()
    data = src.read_bytes()
    meta = json.loads(src.with_name("capture.json").read_text())
    if (len(data) != 0x16000 or meta["passes"] != 2 or
            hashlib.sha256(data).hexdigest() != meta["sha256"]):
        raise SystemExit("capture integrity check failed")
    for mode in ("arm", "thumb"):
        cmd = ["arm-none-eabi-objdump", "-D", "-b", "binary", "-marm", "-EL"]
        if mode == "thumb":
            cmd += ["-Mforce-thumb"]
        with src.with_suffix("." + mode + ".txt").open("w") as f:
            subprocess.run(cmd + [str(src)], check=True, stdout=f)
    for off in range(0, len(data), 4):
        word, = struct.unpack_from("<I", data, off)
        if off < 32 or word >> 16 in (0x8700, 0x8a00, 0x8b00, 0x8c00, 0x8200, 0x9000):
            print(f"{off:05x}  {word:08x}")
