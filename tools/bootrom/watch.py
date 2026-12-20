"""Explicit watchdog test. Query the new ROM session's version only."""
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "debug"))
import e281
import loader


def check():
    cmd, _ = loader.dependencies(e281.UF)
    c = e281.connect(5)
    port = e281.location(c.dev)
    if e281.discover(loader.ROM) is not None:
        raise RuntimeError("ambiguous initial USB session")
    start = time.monotonic()
    c.reboot(wait_disconnect=True)
    print(f"USB changed at {time.monotonic()-start:.2f}s", flush=True)
    dev = e281.discover(loader.ROM, 35)
    if dev is None:
        print("No ROM ID within 35 s. Checking OS.")
        e281.connect(10, port)
        return
    if e281.location(dev) != port:
        raise RuntimeError("different USB port")
    version = loader.Loader(dev, cmd, False).exchange(cmd.cmd_sync(), cmd.BSL_REP_VER)
    print(f"Version reply at {time.monotonic()-start:.2f}s: {version!r}", flush=True)


if __name__ == "__main__":
    if sys.argv[1:] != ["--watchdog"]:
        raise SystemExit("Explicit --watchdog required. Coordinate key timing first.")
    check()
