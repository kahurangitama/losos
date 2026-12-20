import contextlib
import io
import struct
import unittest
import capture


class Fake:
    def __init__(self, bad=None):
        self.bad = bad
        self.reads = 0

    def write(self, endpoint, data, timeout):
        self.index, = struct.unpack("<xHx", data)
        return len(data)

    def read(self, endpoint, count, timeout):
        if self.index == 65535:
            return struct.pack("<4s6I", b"ROM1", 0x36320000, 0x53433635, 1, 0, 0, 0)
        self.reads += 1
        page = self.index + int(self.bad == "stale")
        offset = self.index * 32 + int(self.bad == "changed" and self.reads > 2816)
        body = bytes((offset + i) % 256 for i in range(32))
        if self.bad == "blank":
            body = bytes(32)
        return struct.pack("<I", page) + body


class Reader(unittest.TestCase):
    def test_two_passes(self):
        dev = Fake()
        with contextlib.redirect_stdout(io.StringIO()):
            _, data = capture.capture(dev)
        self.assertEqual(data, bytes(range(256)) * 352)
        self.assertEqual(dev.reads, 5632)

    def test_reject(self):
        for fault in ("stale", "changed", "blank"):
            with self.subTest(fault=fault), self.assertRaises(RuntimeError), contextlib.redirect_stdout(io.StringIO()):
                capture.capture(Fake(fault))
