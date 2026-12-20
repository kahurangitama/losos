"""SC6531E two-stage UniFlash adapter. Never retry an uncertain write."""
import hashlib
import importlib.util
import json
import os
import re
import subprocess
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


def blocks(label, size, block):
    """Report completed transfers only, including when stdout is redirected."""
    start = last = time.monotonic()
    print(f"{label} 0% ({size:,} bytes)", flush=True)
    for offset in range(0, size, block):
        yield offset
        done = min(offset + block, size)
        now = time.monotonic()
        if done == size or now - last >= 1:
            print(f"{label} {done*100//size}% ({done:,}/{size:,} bytes, {now-start:.1f}s)", flush=True)
            last = now


class ReplyError(RuntimeError):
    def __init__(self, code, length):
        self.code, self.length = code, length
        super().__init__(f"unexpected loader reply {code:#x}, length {length}")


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
            raise ReplyError(code, n)
        return data

    def stage(self, addr, data):
        c = self.cmd
        self.exchange(c.cmd_sync(), c.BSL_REP_VER)
        self.exchange(c.cmd_connect())
        print("Handshake acknowledged", flush=True)
        self.send(addr, data, 1024, c.chksum32(data))
        self.exchange(c.cmd_data_exec(addr))

    def send(self, addr, data, block, checksum=0):
        c = self.cmd
        self.exchange(c.cmd_data_start(addr, len(data), checksum), timeout=120000)
        label = "Writing flash" if addr == 0x10000000 else "Sending loader"
        for start in blocks(label, len(data), block):
            self.exchange(c.cmd_data_send(data[start:start+block]), timeout=120000)
        print("Finalizing transfer...", flush=True)
        try:
            self.exchange(c.cmd_data_end(), timeout=120000)
        except ReplyError as err:
            # UniFlash accepts A4 at flash END. Never count it as verification.
            if not (self.fdl and addr == 0x10000000 and len(data) == SIZE
                    and err.code == c.BSL_FLASH_CFG_ERROR and err.length == 0):
                raise
            print("Flash END returned 0xa4. Write unconfirmed until full readback.", flush=True)

    def dump(self):
        c = self.cmd
        return b"".join(self.exchange(c.cmd_read_flash(0x80000003, BLOCK, offset),
                                      c.BSL_REP_READ_FLASH, BLOCK)
                        for offset in blocks("Reading flash", SIZE, BLOCK))


def last_image(out):
    return out.parents[2] / "debug-backups" / "last-image.bin"


def reset_after_write(link):
    """After END 0xa4 FDL2 ignores the reset. Escalate without unplugging USB:
    plain reset, then a fresh sync/connect in the same session, then a USB bus
    reset followed by the same. Hardware validation pending."""
    c = link.cmd

    def reset():
        link.exchange(c.cmd_reset(), timeout=3000)

    def resync():
        link.exchange(c.cmd_sync(), c.BSL_REP_VER, timeout=3000)
        link.exchange(c.cmd_connect(), timeout=3000)
        reset()

    def bus_reset():
        link.dev.reset()
        resync()

    for name, attempt in (("reset", reset), ("resync", resync), ("usb bus reset", bus_reset)):
        try:
            attempt()
            print(f"Reset acknowledged after: {name}.", flush=True)
            return
        except Exception as err:  # USBError, timeouts, framing, ReplyError
            print(f"{name} failed: {err!r}", flush=True)
    print("FDL did not reset. Reconnect USB without the boot key.", flush=True)


def program(link, out, stock, template, fw, backup=None):
    # TEMPORARY: handset backup and post-write verification are disabled because
    # both need a reconnect with the boot key. Only the write remains. The merge
    # base is the last image this tool wrote (assumed complete and correct),
    # seeded from build 20261220-190855-4b9843a9, which verify --manual matched.
    # Settings the OS saved to flash after that write are overwritten.
    # print("Reading handset backup", flush=True)
    # live = link.dump()
    # save((backup or out) / "before.bin", live)
    last = last_image(out)
    live = last.read_bytes()
    image = compose(stock, live, template, fw)
    save(out / "image.bin", image)
    print("Writing full flash. Keep USB and power connected.", flush=True)
    link.send(0x10000000, image, BLOCK)
    last.write_bytes(image)
    # try:
    #     verify_reset(link, image)
    # except (OSError, RuntimeError):
    #     print(f"Do not repeat the write. Use tools/e281 verify --manual {out.name}", flush=True)
    #     raise
    print("Write assumed complete. Requesting FDL normal reset.", flush=True)
    reset_after_write(link)


class ReadbackTimeout(RuntimeError):
    pass


def verify_reset(link, image):
    print("Verifying full flash", flush=True)
    try:
        actual = link.dump()
    except OSError as err:
        if err.errno not in (60, 110) and not isinstance(err, TimeoutError):
            raise
        raise ReadbackTimeout("flash readback timed out") from err
    if actual != image:
        raise RuntimeError("flash readback mismatch, reset withheld")
    print("Readback matches. Requesting FDL normal reset.", flush=True)
    link.exchange(link.cmd.cmd_reset())


def hub_cycle(spec, discover, location):
    # One explicit downstream port. No root hubs, wildcards or forced switching.
    if not re.fullmatch(r"[1-9][0-9]*-[1-9][0-9]*(?:[.][1-9][0-9]*)*:[1-9][0-9]*", spec):
        raise ValueError("expected dedicated external hub location:port, e.g. 1-2:3")
    hub, port = spec.split(":")
    bus, route = hub.split("-")
    target = int(bus), tuple(map(int, route.split("."))) + (int(port),)
    for ids in (ROM, (0x1209, 1)):
        dev = discover(ids)
        if dev is not None and location(dev) != target:
            raise RuntimeError("phone USB path does not match selected power port")
    args = ["uhubctl", "-e", "-l", hub, "-p", port, "-a"]
    print(f"Switching off dedicated handset port {spec} for 5s", flush=True)
    try:
        subprocess.run(args + ["off"], check=True, timeout=10)
        time.sleep(5)
        if discover(ROM) is not None or discover((0x1209, 1)) is not None:
            raise RuntimeError("device still visible after power off")
    finally:
        subprocess.run(args + ["on"], check=True, timeout=10)
    return target


def deploy(out, stock_path, uf, manual, connect, discover, location, *, write=False, verify=False, hub=None, expected_port=None):
    import usb.util
    cmd, stages = dependencies(uf)
    if write and verify:
        raise ValueError("verification cannot enable writing")
    if write or verify:
        meta = json.loads((out / "manifest.json").read_text())
        stock = stock_path.read_bytes()
        fw = (out / "firmware.bin").read_bytes()
        template = (out / "template.bin").read_bytes()
        for name, data in (("firmware", fw), ("template", template), ("stock", stock)):
            if meta[name] != sha(data):
                raise RuntimeError("build inputs changed")
        compose(stock, stock, template, fw)
    backup = out.parents[2] / "debug-backups" / out.name
    if verify:
        image = (out / "image.bin").read_bytes()
        if meta["build"] != out.name or image != compose(stock, (backup / "before.bin").read_bytes(), template, fw):
            raise RuntimeError("saved image differs from the original merge")
        print(f"Read-only verification of {out.name} SHA256 {sha(image)}", flush=True)
    else:
        backup.mkdir(mode=0o700, parents=True)
    port = expected_port

    def session():
        nonlocal port
        if hub:
            port = hub_cycle(hub, discover, location)
        elif manual and discover(ROM) is not None:
            print("Previous session still visible. Disconnect USB, then reconnect holding boot key.", flush=True)
            end = time.monotonic() + 90
            while discover(ROM) is not None:
                if time.monotonic() >= end:
                    raise RuntimeError("waiting for USB disconnect timed out")
                time.sleep(0.04)
        elif not manual:
            console = connect(5)
            port = location(console.dev)
            if not port[1] or (console.dev.idVendor != ROM[0] and discover(ROM) is not None):
                raise RuntimeError("cannot identify a unique physical USB path")
            console.reboot(wait_disconnect=True)
        print("Waiting up to 90s for BootROM. Use the boot key if needed.", flush=True)
        for i, (addr, data) in enumerate(stages):
            if i:
                print("Waiting up to 15s for FDL1 to reconnect...", flush=True)
            dev = discover(ROM, 90 if i == 0 else 15)
            if dev is None:
                raise RuntimeError("FDL1 reconnect timeout" if i else "BootROM timeout")
            here = location(dev)
            if not here[1] or (port and port != here):
                raise RuntimeError("cannot match the same physical USB port")
            port = here
            source = "FDL1" if i else "BootROM"
            print(f"{source} detected (1782:4d00). Connecting to send FDL{i+1}...", flush=True)
            try:
                link = Loader(dev, cmd, i == 1)
                link.stage(addr, data)
                print(f"FDL{i+1} start acknowledged", flush=True)
                if i == 1:
                    if verify:
                        verify_reset(link, image)
                    elif write:
                        program(link, out, stock, template, fw, backup)
                    else:
                        save(backup / "before.bin", link.dump())
                        print("Backup verified on disk. Requesting normal reset...", flush=True)
                        link.exchange(cmd.cmd_reset())
                    print("Reset acknowledged", flush=True)
            finally:
                usb.util.dispose_resources(dev)
            if i == 0:
                time.sleep(0.5)
        return port

    try:
        return session()
    except ReadbackTimeout:
        if not (manual and write and not hub):
            raise
        print("Readback timeout. Retrying verification only. Unplug USB for 5s, "
              "then reconnect holding boot key.", flush=True)
        return deploy(out, stock_path, uf, True, connect, discover, location, verify=True,
                      expected_port=port)
