"""SC6531E two-stage UniFlash adapter. Never retry an uncertain write."""
import hashlib
import importlib.util
import json
import os
import struct
import time

ROM = (0x1782, 0x4d00)
SIZE = 4 << 20
HOOK = 0x90c14
START = 0x100000
END = 0x300000
BLOCK = 4096
FDLS = (
    (0x40004000, "79af942ab0db2608b8f1efd59752b42e4e0f2bfe83b009a0d2021c81bfddc20c"),
    (0x14000000, "a9cf26abc322bde43674c7849657f0eef912ef936a55678495980acd25d078e8"),
)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def dependencies(root):
    path = root / "unicmd.py"
    if sha(path.read_bytes()) != "3b88d1f23451a2e4fba7b19c012762c9e4426d1cb91096b08a7869549e70c97d":
        raise RuntimeError("unrecognized UniFlash protocol version")
    spec = importlib.util.spec_from_file_location("unicmd", path)
    cmd = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(cmd)
    stages = []
    for i, (addr, digest) in enumerate(FDLS, 1):
        data = (root / "fdls" / f"sc6531efm_generic_{addr:#x}_fdl{i}.bin").read_bytes()
        if sha(data) != digest:
            raise RuntimeError(f"unexpected FDL{i}")
        stages.append((addr, data))
    return cmd, stages


def compose(stock, live, template, fw):
    if not (len(stock) == len(live) == len(template) == SIZE and 0 < len(fw) <= END-START):
        raise ValueError("invalid E281 image length")
    if stock[HOOK:HOOK+4] != bytes.fromhex("52befdea"):
        raise ValueError("wrong stock hook")
    jump = struct.pack("<I", 0xea000000 | ((START-HOOK-8)//4))

    def patch(data):
        result = bytearray(data)
        result[HOOK:HOOK+4] = jump
        result[START:START+len(fw)] = fw
        return bytes(result)

    if template != patch(stock):
        raise ValueError("mkapp layout mismatch")
    if (live[:HOOK] != stock[:HOOK] or live[HOOK+4:START] != stock[HOOK+4:START]
            or live[HOOK:HOOK+4] not in (stock[HOOK:HOOK+4], jump)):
        raise ValueError("live boot region differs from this E281 backup")
    return patch(live)


def save(path, data):
    with path.open("xb") as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())
    if path.read_bytes() != data:
        raise RuntimeError("local file verification failed")
    print(path, sha(data), flush=True)


class Loader:
    def __init__(self, dev, cmd, fdl):
        self.dev, self.cmd, self.fdl = dev, cmd, fdl
        dev.set_configuration()
        interface = dev.get_active_configuration()[(0, 0)]
        self.rx, = [e for e in interface if e.bEndpointAddress & 128 and e.bmAttributes & 3 == 2]
        self.tx, = [e for e in interface if not e.bEndpointAddress & 128 and e.bmAttributes & 3 == 2]

    def exchange(self, packet, expected=None, length=None, timeout=5000):
        c = self.cmd
        wire = c.hdlc_encode(packet, self.fdl)
        if self.tx.write(wire, timeout) != len(wire):
            raise RuntimeError("short loader write")
        reply = bytearray()
        deadline = time.monotonic() + timeout/1000
        while len(reply) < 2*(BLOCK+6)+2 and time.monotonic() < deadline:
            reply.extend(self.rx.read(self.rx.wMaxPacketSize, timeout))
            if len(reply) > 1 and reply[-1] == 0x7e:
                break
        if len(reply) < 8 or reply[0] != 0x7e or reply[-1] != 0x7e:
            raise RuntimeError("incomplete loader frame")
        code, n, data = c.resp_decode(bytes(reply), self.fdl, True)
        if expected is None:
            expected = c.BSL_REP_ACK
        if code != expected or data is None or n != len(data) or (length is not None and n != length):
            raise RuntimeError(f"unexpected loader reply {code:#x}, length {n}")
        return data

    def stage(self, addr, data):
        c = self.cmd
        self.exchange(c.cmd_sync(), c.BSL_REP_VER)
        self.exchange(c.cmd_connect())
        self.send(addr, data, 1024, c.chksum32(data))
        self.exchange(c.cmd_data_exec(addr))

    def send(self, addr, data, block, checksum=0):
        c = self.cmd
        self.exchange(c.cmd_data_start(addr, len(data), checksum), timeout=120000)
        for start in range(0, len(data), block):
            self.exchange(c.cmd_data_send(data[start:start+block]), timeout=120000)
        self.exchange(c.cmd_data_end(), timeout=120000)

    def dump(self):
        c = self.cmd
        return b"".join(self.exchange(c.cmd_read_flash(0x80000003, BLOCK, offset),
                                      c.BSL_REP_READ_FLASH, BLOCK)
                        for offset in range(0, SIZE, BLOCK))


def program(link, out, stock, template, fw, backup=None):
    print("Reading handset backup", flush=True)
    live = link.dump()
    save((backup or out) / "before.bin", live)
    image = compose(stock, live, template, fw)
    save(out / "image.bin", image)
    print("Writing full flash. Keep USB and power connected.", flush=True)
    link.send(0x10000000, image, BLOCK)
    print("Verifying full flash", flush=True)
    if link.dump() != image:
        raise RuntimeError("flash readback mismatch, reset withheld")
    print("Readback matches. Requesting FDL normal reset.", flush=True)
    link.exchange(link.cmd.cmd_reset())


def deploy(out, stock_path, uf, manual, connect, discover, location, *, write=False):
    import usb.util
    cmd, stages = dependencies(uf)
    if write:
        meta = json.loads((out / "manifest.json").read_text())
        stock = stock_path.read_bytes()
        fw = (out / "firmware.bin").read_bytes()
        template = (out / "template.bin").read_bytes()
        for name, data in (("firmware", fw), ("template", template), ("stock", stock)):
            if meta[name] != sha(data):
                raise RuntimeError("build inputs changed")
        compose(stock, stock, template, fw)
    backup = out.parents[2] / "debug-backups" / out.name
    backup.mkdir(mode=0o700, parents=True)
    port = None
    if not manual:
        console = connect(5)
        port = location(console.dev)
        if not port[1] or discover(ROM) is not None:
            raise RuntimeError("cannot identify a unique physical USB path")
        console.reboot()
    print("Waiting up to 90s for BootROM. Use the boot key if needed.", flush=True)
    for i, (addr, data) in enumerate(stages):
        dev = discover(ROM, 90 if i == 0 else 15)
        if dev is None:
            raise RuntimeError("BootROM/loader timeout")
        here = location(dev)
        if not here[1] or (port and port != here):
            raise RuntimeError("cannot match the same physical USB port")
        port = here
        try:
            link = Loader(dev, cmd, i == 1)
            link.stage(addr, data)
            if i == 1:
                if write:
                    program(link, out, stock, template, fw, backup)
                else:
                    save(backup / "before.bin", link.dump())
                    link.exchange(cmd.cmd_reset())
        finally:
            usb.util.dispose_resources(dev)
        if i == 0:
            time.sleep(0.5)
    return port
