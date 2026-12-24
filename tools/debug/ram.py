"""E281 lab-only signed PSRAM trials. Does not use FDL or write NOR."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import time

BASE = 0x04300000
CAPACITY = 1 << 20
FLASH_CAPACITY = 0x200000  # 0x100000..0x300000, the end of COLD in vendor/ergo/e281/memory.x
BEGIN = 0xfffffff0
OPENSSL = os.environ.get("E281_OPENSSL") or shutil.which("openssl", path="/opt/homebrew/opt/openssl/bin") or "openssl"
KEY = Path(os.environ.get("E281_RAM_KEY", Path.home() / ".config/e281/ram-v1.pem"))


def crypto(*args):
    return subprocess.check_output([OPENSSL, *args], stdin=subprocess.DEVNULL)


def public_key(path, create=False):
    if not path.exists() and create:
        path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        # Exclusive creation: never replace a key already pinned in a phone.
        pem = crypto("genpkey", "-algorithm", "ED25519")
        with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as f:
            f.write(pem)
        print(f"Created private lab key {path}. Keep a secure local backup.")
    if not path.is_file() or path.is_symlink() or path.stat().st_mode & 0o077:
        raise RuntimeError(f"need private Ed25519 key (mode 0600): {path}")
    der = crypto("pkey", "-in", path, "-pubout", "-outform", "DER")
    if len(der) != 44 or der[:-32] != bytes.fromhex("302a300506032b6570032100"):
        raise RuntimeError("expected Ed25519 public key")
    return der[-32:]


def header(tag, image):
    ident = tag.encode("ascii")
    if not (1 <= len(ident) <= 40 and ident in image and 32 <= len(image) <= CAPACITY
            and len(image) % 4 == 0 and image[:4] == bytes.fromhex("060000ea")):
        raise ValueError("invalid E281 RAM image")
    return struct.pack("<8sII40s", b"E281RAM1", len(image), BASE, ident)


def sign(out, tag, image, key):
    hdr = header(tag, image)
    digest = out / "trial.sha256"
    digest.write_bytes(hashlib.sha256(hdr + image).digest())
    sig = crypto("pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", digest)
    if len(sig) != 64:
        raise RuntimeError("unexpected signature size")
    (out / "trial.ram").write_bytes(hdr + image + sig)
    return sig


def build(api, out, tag, resident):
    pub = public_key(KEY, create=resident)
    pubfile = out / "ram.pub"
    pubfile.write_bytes(pub)
    feature = "ram-resident" if resident else "ram-trial"
    env = dict(os.environ, E281_RAM_PUBLIC=str(pubfile), OS_TAG=feature,
               E281_DEBUG_ID=tag, STOCK_FLASH=str(api.STOCK))
    nightly = Path.home() / ".rustup/toolchains/nightly-aarch64-apple-darwin/bin"
    env["PATH"] = str(nightly) + os.pathsep + env["PATH"]

    def run(*args):
        subprocess.run(args, check=True, env=env, cwd=api.ROOT)

    target = api.ROOT / "build/target" / feature
    features = ",".join(filter(None, (feature, os.getenv("E281_FEATURES"))))
    run("make", "pinmap", "bundled")
    run("./tools/next_build.sh")
    # crates built for size, to make room for a test that needs it: timings of what they do are not those of a release
    small = os.getenv("E281_RAM_SMALL", "").split(",") if not resident else []
    small = [a for p in small if p for a in ("--config", f"profile.release.package.{p}.opt-level='z'")]
    run("cargo", "build", *small, "--locked", "--offline", "-p", "dev-e281", "--bin", "e281",
        "--features", features, "--release", "--target", "thumbv5te-none-eabi",
        "-Z", "build-std=core", "-Z", "build-std-features=compiler-builtins-mem",
        "--target-dir", target)
    elf = out / "e281.elf"
    shutil.copyfile(target / "thumbv5te-none-eabi/release/e281", elf)
    fw = out / ("firmware.bin" if resident else "trial.bin")
    run("arm-none-eabi-objcopy", "-O", "binary", elf, fw)
    data = fw.read_bytes()
    symbols = subprocess.check_output(["arm-none-eabi-nm", elf], text=True, env=env)
    addr = 0x100000 if resident else BASE
    if (f"{addr:08x} T _start" not in symbols or pub not in data or tag.encode() not in data
            or not 32 <= len(data) <= (FLASH_CAPACITY if resident else CAPACITY)):
        raise RuntimeError("unexpected RAM build layout, key or tag")
    meta = dict(build=tag, kind=feature, firmware=api.sha(data), public_sha256=api.sha(pub))
    sig = None
    if resident:
        template = out / "template.bin"
        run("cargo", "run", "--locked", "--offline", "-q", "-p", "mkapp", "--", "flash",
            "--orig", api.STOCK, "--fw", fw, "--at", "0x100000", "-o", template)
        meta.update(stock=api.sha(api.STOCK.read_bytes()), template=api.sha(template.read_bytes()))
    else:
        sig = sign(out, tag, data, KEY)
    (out / "manifest.json").write_text(json.dumps(meta, indent=2))
    print(out, meta, flush=True)
    return pub, data, sig


def capability(console, pub):
    try:
        response = console.request(7)
    except RuntimeError as e:
        raise RuntimeError("RAM v1 unavailable. Install the resident build first.") from e
    if response[:4] != b"RAM1" or response[4] not in (1, 2) or response[8:40] != pub:
        raise RuntimeError("wrong RAM loader version, role or public key")
    return response[4]


def frames(tag, data, sig):
    if len(sig) != 64:
        raise ValueError("bad signature length")
    def packet(offset, payload):
        return struct.pack("<4sI56s", b"RAM1", offset, payload)
    yield packet(BEGIN, header(tag, data))
    for offset in range(0, len(data), 56):
        yield packet(offset, data[offset:offset+56])
    yield packet(BEGIN+1, sig[:32])
    yield packet(BEGIN+2, sig[32:])


def upload(dev, tag, data, sig):
    start = time.monotonic()
    for i, frame in enumerate(frames(tag, data, sig)):
        if time.monotonic()-start >= 90:
            raise RuntimeError("RAM transfer deadline exceeded")
        if dev.write(2, frame, 2000) != 64:
            raise RuntimeError("short RAM transfer")
        # The final frame verifies up to 1 MiB on the ARM9 before acknowledging.
        final = struct.unpack_from("<I", frame, 4)[0] == BEGIN + 2
        if final:
            print("Waiting for device signature verification", flush=True)
        try:
            ack = bytes(dev.read(0x83, 64, 45000 if final else 15000))
        except OSError as exc:
            raise RuntimeError(f"RAM acknowledgement failed at frame {i}: {exc}") from exc
        if len(ack) != 64 or ack[:8] != frame[:8]:
            raise RuntimeError("missing or stale RAM acknowledgement")
        if ack[8]:
            raise RuntimeError(f"RAM loader refused frame {i}, error {ack[8]}")
        if i % 1024 == 0:
            print(f"RAM {min(i*56,len(data)):,}/{len(data):,} bytes", flush=True)
    print(f"Signed image accepted in {time.monotonic()-start:.1f}s", flush=True)


def cycle(api, out, tag, steps):
    import usb.util
    pub, data, sig = build(api, out, tag, False)
    console = api.connect(5)
    port = api.location(console.dev)
    if not port[1]:
        raise RuntimeError("missing physical USB path")
    capability(console, pub)
    console.reboot(wait_disconnect=True)
    print("Waiting for the RAM window. Leave CALL released.", flush=True)
    dev = api.discover(api.DEBUG, 28)
    if dev is None or api.location(dev) != port:
        raise RuntimeError("RAM device missing from original port")
    try:
        api.claim_debug(dev, False)
        upload(dev, tag, data, sig)
    finally:
        usb.util.dispose_resources(dev)
    time.sleep(1)
    trial = api.connect(45, port)
    if trial.tag != tag or capability(trial, pub) != 2:
        raise RuntimeError(f"RAM trial not confirmed. Current build: {trial.tag}")
    trial.run(steps, out)
    print("PASS", out)
