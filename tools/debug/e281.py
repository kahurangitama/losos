#!/usr/bin/env python3
"""E281 lab console. Only cycle --write can program flash."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import struct
import subprocess
import sys
import time
import zlib

ROOT = Path(__file__).resolve().parents[2]
UF = Path(os.environ.get("UNIFLASH_DIR", Path.home() / "Downloads/uniflash-master")).resolve()
STOCK = Path(os.environ.get("STOCK_FLASH", Path.home() / "gigos/flash.bin")).resolve()
KEYS = dict(zip("up down left right ok soft_l soft_r call end star pound ext_a ext_b".split(), range(1, 14)))
KEYS.update({str(i): i + 16 for i in range(10)})
REGS = dict(clock=0x8b00004c, apb=0x8b0000a8, ahb=0x20500080,
            mclk=0x8d200038, usb=0x90000004, lcd=0x20d00004,
            keypad=0x8700002c, dcam=0x20200000, irq=0x20200020)
GROUPS = {
    "clock": ("clock", "apb", "ahb", "mclk", "0x8b000040", "0x8b0001c4", "0x8d200040", "0x20500160"),
    "pads": tuple(hex(a) for a in range(0x8c000100, 0x8c00013c, 4)),
    "bootpads": ("0x205000e0", "0x8b000228", "0x8c000004", "0x8c000008",
                 "0x8c00013c", "0x8c000148", "0x8c00019c", "0x8c0001a0",
                 "0x8c0001b4", "0x8c0001b8", "0x8c0001bc"),
    "reset": tuple(hex(a) for a in range(0x82001568, 0x82001580, 4)),
    "usb": ("0x90000000", "usb", "0x90000054"),
    "ui": ("lcd", "0x20d00000", "keypad", "0x87000008"),
    "dcam": ("dcam", "0x20200004", "0x2020000c", "irq", "0x20200064"),
}
DEBUG = (0x1209, 1)
ROM = (0x1782, 0x4d00)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def build(out, tag):
    env = os.environ.copy()
    nightly = Path.home() / ".rustup/toolchains/nightly-aarch64-apple-darwin/bin"
    if nightly.is_dir():
        env["PATH"] = str(nightly) + os.pathsep + env["PATH"]
    env.update(OS_TAG="dbg", E281_DEBUG_ID=tag, STOCK_FLASH=str(STOCK))

    def run(*cmd):
        subprocess.run(cmd, cwd=ROOT, env=env, check=True)

    run("make", "pinmap")
    run("make", "fw-debug")  # bumps the build number, builds with usb-debug in its own target dir
    elf = ROOT / "build/target/debug-console/thumbv5te-none-eabi/release/e281"
    fw = out / "firmware.bin"
    run("arm-none-eabi-objcopy", "-O", "binary", elf, fw)
    run("cargo", "run", "-q", "-p", "mkapp", "--", "flash", "--orig", STOCK,
        "--fw", fw, "--at", "0x100000", "-o", out / "template.bin")
    if tag.encode() not in fw.read_bytes():
        raise RuntimeError("build ID missing from firmware")
    manifest = dict(build=tag, stock=sha(STOCK.read_bytes()), firmware=sha(fw.read_bytes()),
                    template=sha((out / "template.bin").read_bytes()))
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2))
    print(out, manifest, flush=True)


def discover(ids, seconds=0):
    import usb.core
    start = time.monotonic()
    until = start + seconds
    notice = start + 5
    while True:
        devices = list(usb.core.find(find_all=True, idVendor=ids[0], idProduct=ids[1]))
        if len(devices) > 1:
            raise RuntimeError("multiple matching devices, disconnect other handsets")
        if devices:
            return devices[0]
        now = time.monotonic()
        if now >= until:
            return None
        if now >= notice:
            print(f"Waiting for USB {ids[0]:04x}:{ids[1]:04x} ({now-start:.0f}/{seconds}s)", flush=True)
            notice = now + 5
        time.sleep(0.04)


def location(dev):
    return dev.bus, tuple(dev.port_numbers or ())


def connect(seconds=0, port=None):
    import usb.util
    import usb.core
    # FDL normal reset may leave macOS with the loader's cached descriptors.
    # Only the framed EDB1 info exchange identifies a running console.
    start = time.monotonic()
    error = None
    while True:
        dev = discover(DEBUG)
        inherited = dev is None
        if inherited:
            dev = discover(ROM)
        if dev is not None and (not inherited or not port or time.monotonic() - start >= 4):
            if port and location(dev) != port:
                raise RuntimeError("USB port changed")
            try:
                return open_console(dev, inherited)
            except (usb.core.USBError, RuntimeError) as exc:
                usb.util.dispose_resources(dev)
                error = exc
                if not port:
                    raise
        if time.monotonic() - start >= seconds:
            raise RuntimeError(f"debug OS not responding ({error or 'interface absent'})")
        time.sleep(0.5 if dev is not None else 0.1)


def claim_debug(dev, inherited):
    import usb.util
    interface = dev[0][(0, 0)]
    signature = (interface.bInterfaceClass, interface.bInterfaceSubClass, interface.bInterfaceProtocol)
    if signature != ((255, 0, 0) if inherited else (255, 101, 1)):
        raise RuntimeError("not the E281 lab interface")
    if {e.bEndpointAddress for e in interface if e.bmAttributes & 3 == 2} != {2, 0x83}:
        raise RuntimeError("unexpected endpoints")
    if not inherited:
        dev.set_configuration()
    usb.util.claim_interface(dev, 0)


def open_console(dev, inherited):
    claim_debug(dev, inherited)
    return Console(dev)


def png565(data, w, h):
    if len(data) != w*h*2:
        raise ValueError("short frame")

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    rows = bytearray()
    for i, (p,) in enumerate(struct.iter_unpack("<H", data)):
        if i % w == 0:
            rows.append(0)
        rows.extend(((p >> 11)*255//31, ((p >> 5) & 63)*255//63, (p & 31)*255//31))
    header = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def bt_capabilities(words):
    """Decode captured H4 command-complete events. Ignore word padding."""
    if len(words) not in (16, 33):
        raise ValueError("truncated Bluetooth trace")
    def event(start, opcode, size):
        length = words[start + 3]
        data = struct.pack("<4I", *words[start+4:start+8])[:length]
        if (length != size + 7 or data[:3] != bytes((4, 14, size + 4))
                or not data[3] or data[4:7] != struct.pack("<HB", opcode, 0)):
            return None
        return data[7:]

    reset = event(0, 0x0c03, 0) is not None
    result = {"reset": reset}
    params = event(8, 0x1005, 7)
    if reset and params is not None:
        acl_len, _, acl_count, _ = struct.unpack("<HBHH", params)
        result.update(acl_bytes=acl_len, acl_packets=acl_count)
    if len(words) == 33 and "acl_bytes" in result:
        version = event(16, 0x1001, 8)
        features = event(24, 0x1003, 8)
        if version is not None:
            result.update(hci_version=version[0], lmp_version=version[3])
        if version is not None and features is not None:
            result.update(features=features.hex(), ssp=bool(features[6] & 8),
                          extended_inquiry=bool(features[6] & 1),
                          br_edr=not bool(features[4] & 32),
                          address={1: "zero", 2: "all-ones", 3: "present"}.get(words[32], "unknown"))
    return result


class Console:
    def __init__(self, dev):
        self.dev = dev
        self.seq = secrets.randbits(16)
        info = self.request(1)
        uptime, self.w, self.h = struct.unpack_from("<IHH", info)
        self.tag = info[8:].rstrip(b"\0").decode("ascii")
        if (self.w, self.h) != (240, 320):
            raise RuntimeError("unexpected display size")
        print(f"E281 {self.tag} uptime {uptime} ms")

    def request(self, op, arg=0, duration=0):
        self.seq = (self.seq + 1) & 65535
        req = struct.pack("<4sBBHII", b"EDB1", op, 0, self.seq, arg, duration)
        if self.dev.write(2, req, 3000) != len(req):
            raise RuntimeError("short command")
        rep = bytes(self.dev.read(0x83, 64, 10000))
        if len(rep) != 64 or rep[:5] != req[:5] or rep[6:8] != req[6:8]:
            raise RuntimeError("invalid or stale response")
        if rep[5]:
            raise RuntimeError(f"device error {rep[5]} (1 unsupported, 2 busy, 3 watchdog)")
        return rep[8:]

    def shot(self, path):
        size, = struct.unpack_from("<I", self.request(4))
        if size != self.w*self.h*2:
            raise RuntimeError("unexpected frame size")
        data = bytes(self.dev.read(0x83, size, 7000))
        path.write_bytes(png565(data, self.w, self.h))
        print(path)

    def register(self, name):
        addr = REGS[name] if name in REGS else int(name, 0)
        value, = struct.unpack_from("<I", self.request(3, addr))
        print(f"{name} [0x{addr:08x}] = 0x{value:08x}")
        return value

    def run(self, steps, out):
        log = []
        for i, step in enumerate(steps):
            op, *args = step.split(":")
            row = dict(step=step, time=time.time())
            if op == "key":
                ms = int(args[1]) if len(args) > 1 else 120
                self.request(2, KEYS[args[0]], ms)
                time.sleep(ms/1000 + 0.12)
            elif op == "wait":
                time.sleep(int(args[0])/1000)
            elif op == "shot":
                path = out / f"{i:03}.png"
                self.shot(path)
                row["png"] = path.name
                row["sha256"] = sha(path.read_bytes())
            elif op == "rtc":
                # Write HWRST_RTC (analog 0x17c) and show the read-back.
                value, = struct.unpack_from("<I", self.request(6, 0x52544300 | int(args[0], 0)))
                print(f"HWRST_RTC write 0x{int(args[0], 0):02x} read-back 0x{value:04x}")
                row["value"] = value
            elif op == "snap":
                # Camera frame register snapshot taken at the DCAM start (opcode 8).
                snap, i, total = {}, 0, 1
                while i < total:
                    v, a, total = struct.unpack_from("<III", self.request(8, i))
                    snap[f"0x{a:08x}"] = v
                    i += 1
                path = out / "snap.json"
                path.write_text(json.dumps(snap, indent=1))
                print(path, len(snap), "words")
                row["file"] = path.name
            elif op in ("bthci", "btinfo"):
                row["words"] = [struct.unpack_from("<I", self.request(10, j))[0]
                                for j in range(1816, 1849 if op == "btinfo" else 1832)]
                for start in (0, 8):
                    print("HCI", *(f"{v:08x}" for v in row["words"][start:start+8]))
                row["controller"] = bt_capabilities(row["words"])
                print(row["controller"])
            elif op in ("btscan", "btstats"):
                status, reports, named, code = [struct.unpack_from("<I", self.request(10, j))[0]
                                                for j in range(1849, 1853)]
                result = {0x11: "no match", 0x12: "OPPO Enco Buds3 Pro",
                          0x13: "multiple matches", 0xe6: "preflight failed",
                          0xe7: "event mask failed", 0xe8: "inquiry mode failed",
                          0xe9: "mailbox busy", 0xea: "inquiry failed",
                          0xeb: "inquiry timeout"}.get(status, "unknown")
                row.update(status=status, reports=reports, named=named, hci_status=code, result=result)
                if op == "btstats":
                    keys = ("mode", "ms", "chunks", "frames", "result_events", "ignored", "stray", "partial")
                    row.update(zip(keys, (struct.unpack_from("<I", self.request(10,j))[0]
                                          for j in range(1853,1861))))
                print(row)
            elif op == "btrf":
                phases = ("before_m4", "after_m4", "after_hci", "inquiry")
                for j, phase in enumerate(phases, 1861):
                    value, = struct.unpack_from("<I", self.request(10, j))
                    pd = value & 3
                    row[phase] = dict(btpa_power_down=pd if pd < 2 else None,
                                      glb_2c8_bit_11=None if value == 0xffffffff else (value >> 2) & 1)
                print(row)
            elif op == "btpair":
                for key, span in (("events", range(1865, 1897)), ("opp", range(1897, 1921))):
                    row[key] = [f"{word:08x}" for j in span
                                if (word := struct.unpack_from("<I", self.request(10, j))[0])]
                keys = ("tx_taken", "tx_timeout", "tx_flag_left", "tx_wait_ms",
                        "rx_flag", "rx_no_flag", "rx_flag_left", "unused")
                row["mail"] = dict(zip(keys, (struct.unpack_from("<I", self.request(10, j))[0]
                                              for j in range(1921, 1929))))
                row["start"] = [f"{struct.unpack_from('<I', self.request(10, j))[0]:x}" for j in range(1929, 1933)]
                row["sound"] = [struct.unpack_from('<I', self.request(10, j))[0] for j in range(1933, 1937)]
                print(row)
            elif op == "btlink":
                data = b"".join(self.request(10, j)[:4] for j in range(512, 1816))
                path = out / f"{i:03}-link.bin"
                path.write_bytes(data)
                row.update(file=path.name, sha256=sha(data))
                print(path, row["sha256"])
                for j in range(3):
                    print("UART2", j, *(f"{v:08x}" for v in struct.unpack_from("<8I", data, j * 32)))
                print("Nonzero bytes in candidate buffer:", sum(v != 0 for v in data[96:]))
            elif op == "btsnap":
                data = b"".join(self.request(10, i)[:4] for i in range(512))
                path = out / f"{i:03}-bt.bin"
                path.write_bytes(data)
                row.update(file=path.name, sha256=sha(data))
                print(path, row["sha256"])
                for j in range(0, 1024, 4):
                    a, = struct.unpack_from("<I", data, j)
                    b, = struct.unpack_from("<I", data, j + 1024)
                    if a != b or j >= 0x3d4:
                        print(f"+{j:03x} {a:08x} {b:08x}")
            elif op == "msclog":
                # Last USB storage session (opcode 9): tag, value pairs.
                names = {1: "CBW", 2: "IN timeout", 3: "blocks", 4: "bus reset", 5: "setup", 6: "read0", 7: "sd diag0", 8: "sd diag1", 9: "read1", 10: "csd0", 11: "csd1", 12: "csd2", 13: "csd3", 14: "csd blocks", 15: "part start", 16: "part size"}
                i, total, rows = 0, 1, []
                while i < total:
                    try:
                        v, tag, total = struct.unpack_from("<III", self.request(9, i))
                    except Exception:
                        break
                    rows.append((names.get(tag, tag), v))
                    print(f"{names.get(tag, tag):>10} {v:#010x}" + (f"  op {v >> 24:#04x} len {v & 0xffffff}" if tag == 1 else ""))
                    i += 1
                row["log"] = rows
            elif op == "regs":
                row["values"] = {name: self.register(name) for name in GROUPS[args[0]]}
            elif op == "reg":
                row["value"] = self.register(args[0])
            else:
                raise ValueError(step)
            log.append(row)
            (out / "results.json").write_text(json.dumps(dict(build=self.tag, steps=log), indent=2))
            if op == "reg" and len(args) > 1 and row["value"] != int(args[1], 0):
                raise RuntimeError("register assertion failed")

    def reboot(self, wait_disconnect=False, *, prompt_call=False):
        import usb.util
        ids = self.dev.idVendor, self.dev.idProduct
        addr = self.dev.address
        port = location(self.dev)
        if wait_disconnect and not port[1]:
            raise RuntimeError("missing USB port path")
        self.request(5, 0x52535432)  # old images must reject reset
        usb.util.dispose_resources(self.dev)
        print("Watchdog requested.", flush=True)
        if prompt_call:
            print("Hold green CALL now through watchdog reset (~20s). Keep USB connected.", flush=True)
        if wait_disconnect:
            # Never interpret the still-active inherited console as a new BootROM.
            deadline = time.monotonic() + 28
            while time.monotonic() < deadline:
                current = discover(ids)
                if current is None or current.address != addr or location(current) != port:
                    print("USB session changed", flush=True)
                    return
                time.sleep(0.03)
            raise RuntimeError("no USB transition after watchdog, refusing loader traffic")


def validate(steps):
    for step in steps:
        op, *a = step.split(":")
        if op == "regs" and len(a) == 1 and a[0] in GROUPS:
            continue
        if op in ("shot", "snap", "msclog", "btsnap", "btlink", "bthci", "btinfo", "btscan", "btstats", "btrf", "btpair") and not a:
            continue
        if op == "key" and len(a) in (1, 2) and a[0] in KEYS and (len(a) == 1 or 20 <= int(a[1]) <= 5000):
            continue
        if op == "rtc" and len(a) == 1 and 0 <= int(a[0], 0) <= 255:
            continue
        if op == "wait" and len(a) == 1 and 0 <= int(a[0]) <= 600000:
            continue
        if op == "reg" and len(a) in (1, 2) and (a[0] in REGS or 0 <= int(a[0], 0) <= 0xffffffff):
            if len(a) == 1 or 0 <= int(a[1], 0) <= 0xffffffff:
                continue
        raise ValueError("invalid step: " + step)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="op", required=True)
    for cmd in ("build", "ram-resident", "ram-build", "ram-cycle", "info", "reboot", "probe-rom", "run", "backup", "cycle", "verify", "hook-write"):
        q = sub.add_parser(cmd)
        if cmd == "hook-write":
            q.add_argument("--manual", action="store_true", help="wait for manual BootROM entry instead of a watchdog reset")
            q.add_argument("--image", required=True, help="stock-hook image from make flash-camhook")
            continue
        if cmd == "cycle":
            q.add_argument("--write", action="store_true", required=True)
            q.add_argument("--build-id", help="use an unused local build instead of compiling")
        if cmd == "verify":
            q.add_argument("build_id", help="saved cycle ID to compare without writing")
        if cmd in ("backup", "cycle", "verify"):
            entry = q.add_mutually_exclusive_group()
            entry.add_argument("--manual", action="store_true", help="wait for manual BootROM entry")
            entry.add_argument("--hub", metavar="LOCATION:PORT", help="power-cycle dedicated uhubctl port")
        if cmd in ("run", "cycle", "ram-cycle"):
            q.add_argument("steps", nargs="*", help="key:ok[:ms] wait:500 shot reg:clock[:expected] regs:usb")
    args = p.parse_args()
    if args.op in ("info", "reboot", "probe-rom"):
        c = connect(5)
        if args.op != "info":
            port = location(c.dev)
            c.reboot(wait_disconnect=args.op == "probe-rom")
            if args.op == "probe-rom":
                dev = discover(ROM, 35)
                if dev is None or location(dev) != port:
                    raise RuntimeError("no matching ROM observed within 35s")
                print("Observed 1782:4d00 on the same USB port. No loader sent.")
        return

    steps = getattr(args, "steps", []) or ["shot"]
    validate(steps)
    tag = time.strftime("%Y%m%d-%H%M%S-") + secrets.token_hex(4)
    out = ROOT / "build/debug" / tag
    out.mkdir(parents=True, mode=0o700)
    if args.op == "hook-write":
        # Stock firmware plus a capture hook. Backup and full readback as for cycle; no debug OS afterwards.
        hooked = Path(args.image).read_bytes()
        (out / "hooked.bin").write_bytes(hooked)
        (out / "manifest.json").write_text(json.dumps(dict(build=tag, kind="stock-hook", hooked=sha(hooked),
                                                           stock=sha(STOCK.read_bytes())), indent=2))
        from loader import deploy
        deploy(out, STOCK, UF, args.manual, connect, discover, location, write=True, hooked=hooked)
        print(f"Stock firmware with hook written ({tag}). Reconnect without CALL; the phone boots the stock firmware.")
        return
    if args.op.startswith("ram-"):
        import ram
        if args.op == "ram-cycle":
            ram.cycle(sys.modules[__name__], out, tag, steps)
        else:
            ram.build(sys.modules[__name__], out, tag, args.op == "ram-resident")
        return
    if args.op == "build" or (args.op == "cycle" and args.build_id is None):
        build(out, tag)
    if args.op in ("backup", "cycle", "verify"):
        source = out
        if args.op == "verify" or (args.op == "cycle" and args.build_id is not None):
            if not re.fullmatch(r"[0-9]{8}-[0-9]{6}-[0-9a-f]{8}", args.build_id):
                p.error("invalid build ID")
            tag = args.build_id
            source = out.parent / tag
            if args.op == "cycle":
                meta = json.loads((source / "manifest.json").read_text())
                if meta.get("build") != tag or tag.encode() not in (source / "firmware.bin").read_bytes():
                    p.error("saved firmware ID mismatch")
                if (source / "image.bin").exists() or (ROOT / "debug-backups" / tag).exists():
                    p.error("build already used, use verify --manual instead")
        from loader import deploy
        hook_file = source / "hooked.bin"
        hooked = hook_file.read_bytes() if args.op == "verify" and hook_file.exists() else None
        port = deploy(source, STOCK, UF, args.manual, connect, discover, location,
                      write=args.op == "cycle", verify=args.op == "verify", hub=args.hub, hooked=hooked)
        if hooked is not None:
            print("Stock-hook image verified. The phone boots the stock firmware (no debug console).")
            return
        if args.op == "backup":
            if args.manual or args.hub:
                print("Backup complete. Check that the handset boots.")
            return
        print("Waiting up to 60s for the debug OS...", flush=True)
        c = connect(60, port)
        if c.tag != tag:
            raise RuntimeError("wrong build after reset")
    elif args.op == "run":
        c = connect(5)
    else:
        return
    c.run(steps, out)
    print("PASS", out)


if __name__ == "__main__":
    os.umask(0o077)
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as err:
        sys.exit(str(err))
