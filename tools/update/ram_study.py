"""Offline E281 feasibility test. No USB, NOR writes or installable output."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from unicorn import Uc, UC_ARCH_ARM, UC_MODE_ARM
from unicorn.arm_const import UC_ARM_REG_PC, UC_ARM_REG_SP, UC_ARM_REG_CPSR

ROOT = Path(__file__).resolve().parents[2]
RAM = 0x04100000
IMAGE = 0x04300000
LIMIT = 0x04400000
BT_START = 0x04374000
BT_END = BT_START + 0x3c000
TARGET = "thumbv5te-none-eabi"


def build(work):
    # Build the real trial variant with a non-deployed public-key placeholder.
    experimental = work / "study.pub"
    experimental.write_bytes(bytes(32))
    env = dict(os.environ, OS_TAG="ram-study", E281_DEBUG_ID="offline-ram-study",
               E281_RAM_PUBLIC=str(experimental.resolve()))
    subprocess.run(["cargo", "build", "--locked", "--offline", "--release",
                    "-p", "dev-e281", "--bin", "e281", "--features", "ram-trial",
                    "--target", TARGET, "-Z", "build-std=core", "-Z",
                    "build-std-features=compiler-builtins-mem", "--target-dir", str(work/"target")],
                   check=True, cwd=ROOT, env=env)
    elf = work/"target"/TARGET/"release/e281"
    binary = work/"ram.bin"
    subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", elf, binary], check=True)
    listing = subprocess.check_output(["arm-none-eabi-nm", elf], text=True)
    syms = {}
    for line in listing.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[0].isalnum():
            syms[parts[2]] = int(parts[0], 16)
    return binary.read_bytes(), syms


def check_layout(data, s):
    end = IMAGE + len(data)
    if not data or end > LIMIT or s["_start"] != IMAGE or not IMAGE < s["__main"] < end:
        raise ValueError("bad entry or payload size")
    if not (RAM == s["_sdata"] <= s["_edata"] <= s["_sbss"] <= s["_ebss"]
            <= s["_arena_start"] < s["_arena_end"] <= IMAGE - 65536
            and s["_stack_top"] == IMAGE):
        raise ValueError("invalid data, arena or stack layout")
    if not (IMAGE <= s["_sidata"] <= end and s["_sidata"] + s["_edata"] - RAM == end):
        raise ValueError("missing or truncated data initializer")


def run(data, s):
    check_layout(data, s)
    cpu = Uc(UC_ARCH_ARM, UC_MODE_ARM)
    cpu.mem_map(RAM, LIMIT - RAM)
    cpu.mem_write(RAM, b"\xa5" * (IMAGE - RAM))
    cpu.mem_write(IMAGE, data)
    cpu.emu_start(IMAGE, s["__main"] & ~1, count=2000000)
    if (cpu.reg_read(UC_ARM_REG_PC) != s["__main"] & ~1 or
            cpu.reg_read(UC_ARM_REG_SP) != IMAGE or
            cpu.reg_read(UC_ARM_REG_CPSR) & 0xdf != 0xd3):
        raise RuntimeError("startup failed to reach Rust in masked SVC mode")
    if cpu.mem_read(RAM, s["_edata"] - RAM) != data[s["_sidata"] - IMAGE:]:
        raise RuntimeError("data mismatch")
    if any(cpu.mem_read(s["_sbss"], s["_ebss"] - s["_sbss"])):
        raise RuntimeError("bss not cleared")
    if cpu.mem_read(IMAGE, len(data)) != data:
        raise RuntimeError("image modified during startup")
    return dict(image_bytes=len(data), sha256=hashlib.sha256(data).hexdigest(),
                entry=hex(IMAGE), rust_entry=hex(s["__main"]), free_image_bytes=LIMIT-IMAGE-len(data),
                stack_margin_bytes=IMAGE-s["_arena_end"]-65536,
                bt_overlap_bytes=max(0, min(IMAGE+len(data), BT_END)-BT_START),
                bss_bytes=s["_ebss"]-s["_sbss"], data_bytes=s["_edata"]-RAM)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="e281-ram-") as tmp:
        image, symbols = build(Path(tmp))
        report = run(image, symbols)
        for invalid in (image[:-1], b"", bytes(LIMIT - IMAGE + 1)):
            try:
                check_layout(invalid, symbols)
            except ValueError:
                continue
            raise RuntimeError("invalid image accepted")
        print(json.dumps(report, indent=2))
