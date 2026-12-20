"""Compare read-only snapshots after watchdog and manual cold boot, same port."""
import datetime
import json
import os
import struct
import sys
import time

from capture import ROOT, e281, loader

DIGEST = "1116637886e45259a5178da37233280224cb9651c59215b613d029ad8c29463f"
REGS = (0x8b00035c, 0x8b000360, 0x8b000364, 0x205000e0, 0x8b000228,
        0x8c000004, 0x8c000008, 0x8c00013c, 0x8c000148, 0x8c00019c,
        0x8c0001a0, 0x8c0001b4, 0x8c0001b8, 0x8c0001bc)


def snapshot(dev):
    frames = []
    for _ in range(2):
        if dev.write(2, b"P", 2000) != 1:
            raise RuntimeError("short command")
        frames.append(bytes(dev.read(0x83, 64, 3000)))
    if frames[0] != frames[1] or len(frames[0]) != 60 or frames[0][:4] != b"PAD1":
        raise RuntimeError("bad snapshot response")
    values = struct.unpack("<14I", frames[0][4:])
    if values[:3] != (0x36320000, 0x53433635, 1):
        raise RuntimeError("unexpected chip revision")
    return {hex(k): hex(v) for k, v in zip(REGS, values)}


def main():
    import usb.util
    os.umask(0o077)
    root = ROOT / "build/bootrom"
    probe = (root / "pads.bin").read_bytes()
    if loader.sha(probe) != DIGEST:
        raise RuntimeError("unreviewed pads.bin")
    cmd, _ = loader.dependencies(e281.UF)
    console = e281.connect(5)
    port = e281.location(console.dev)
    if not port[1] or e281.discover(loader.ROM) is not None:
        raise RuntimeError("ambiguous port")
    out = root / time.strftime("pads-%Y%m%d-%H%M%S")
    out.mkdir(mode=0o700)
    console.reboot(wait_disconnect=True, prompt_call=True)
    for mode in ("watchdog", "cold"):
        if mode == "cold":
            print("Waiting for disconnect. Reconnect with CALL.", flush=True)
            deadline = time.monotonic() + 120
            while e281.discover(loader.ROM) is not None:
                if time.monotonic() >= deadline:
                    raise RuntimeError("disconnect timeout")
                time.sleep(.1)
        dev = e281.discover(loader.ROM, 90)
        if dev is None or e281.location(dev) != port:
            raise RuntimeError("missing handset on original port")
        try:
            loader.Loader(dev, cmd, False).stage(0x40004000, probe)
            time.sleep(.5)
            values = snapshot(dev)
        finally:
            usb.util.dispose_resources(dev)
        record = dict(mode=mode, prior=console.tag, reader=DIGEST, registers=values,
                      utc=datetime.datetime.now(datetime.timezone.utc).isoformat())
        (out / (mode + ".json")).write_text(json.dumps(record, indent=2) + "\n")
        print(out, mode, values, flush=True)


if __name__ == "__main__":
    if sys.argv[1:] != ["--compare"]:
        raise SystemExit("Coordinate CALL first, then use --compare")
    main()
