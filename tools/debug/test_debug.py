"""Run with python3 -B -m unittest discover -s tools/debug. No USB I/O."""
import json
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import Mock
import zlib

import e281
import loader


class Device:
    def __init__(self):
        self.keys = []
        self.stale = False

    def write(self, ep, wire, timeout):
        assert ep == 2 and len(wire) == 16
        magic, op, reserved, seq, arg, ms = struct.unpack("<4sBBHII", wire)
        assert magic == b"EDB1" and reserved == 0
        rep = bytearray(64)
        rep[:8] = wire[:8]
        if self.stale:
            rep[6] ^= 1
        if op == 1:
            struct.pack_into("<IHH4s", rep, 8, 1000, 240, 320, b"test")
        elif op == 2:
            self.keys.append((arg, ms))
        elif op == 3:
            if arg not in (0x8b00004c, 0x90000000, 0x90000004, 0x90000054):
                rep[5] = 1
            else:
                struct.pack_into("<I", rep, 8, 0x1234)
        elif op == 4:
            struct.pack_into("<I", rep, 8, 153600)
        else:
            raise AssertionError(op)
        self.reply = rep
        return len(wire)

    def read(self, ep, size, timeout):
        assert ep == 0x83
        return self.reply if size == 64 else b"\x00\xf8" * 76800


class Tests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.out = Path(temp.name)
        self.stock = bytearray(loader.SIZE)
        h = loader.HOOK
        self.stock[h:h+4] = bytes.fromhex("52befdea")
        self.fw = b"test firmware"
        self.template = self.stock.copy()
        self.template[h:h+4] = struct.pack("<I", 0xea000000 | ((loader.START-h-8)//4))
        self.template[loader.START:loader.START+len(self.fw)] = self.fw

    def test_transfer_progress(self):
        from unittest.mock import patch
        with patch("builtins.print") as log, patch.object(loader.time, "monotonic", side_effect=[0, 0.1, 1.1, 1.2]):
            self.assertEqual(list(loader.blocks("Read", 10, 4)), [0, 4, 8])
        self.assertEqual([c.args[0].split()[1] for c in log.call_args_list], ["0%", "80%", "100%"])
        self.assertTrue(all(c.kwargs["flush"] for c in log.call_args_list))

    def test_steps(self):
        dev = Device()
        c = e281.Console(dev)
        steps = ["key:ok:30", "reg:clock:0x1234", "shot", "regs:usb"]
        e281.validate(steps)
        c.run(steps, self.out)
        self.assertEqual(dev.keys, [(5, 30)])
        log = json.loads((self.out / "results.json").read_text())
        self.assertEqual(log["steps"][-1]["values"]["usb"], 0x1234)
        self.assertEqual(json.loads((self.out / "results.json").read_text())["build"], "test")
        png = (self.out / "002.png").read_bytes()
        self.assertEqual(struct.unpack_from(">II", png, 16), (240, 320))
        self.assertEqual(zlib.decompress(png[41:-16]), (b"\0" + b"\xff\0\0"*240)*320)

    def test_errors(self):
        dev = Device()
        c = e281.Console(dev)
        with self.assertRaises(RuntimeError):
            c.register("0x0")
        with self.assertRaises(RuntimeError):
            c.run(["reg:clock:1"], self.out)
        dev.stale = True
        with self.assertRaises(RuntimeError):
            c.register("clock")
        for bad in ["key:fake", "key:ok:0", "wait:-1", "shot:x", "reg:clock:bad", "write"]:
            with self.assertRaises(ValueError):
                e281.validate([bad])
        with self.assertRaises(ValueError):
            e281.png565(b"", 240, 320)

    def test_preserve_live(self):
        live = self.template.copy()
        live[0x390000] = 2
        live[-1] = 3
        live[loader.START] = 4
        expected = self.template.copy()
        expected[0x390000] = 2
        expected[-1] = 3
        link = Mock()
        link.dump.side_effect = [live, expected]
        loader.program(link, self.out, self.stock, self.template, self.fw)
        self.assertEqual((self.out/"before.bin").read_bytes(), live)
        link.send.assert_called_once_with(0x10000000, expected, 4096)
        link.exchange.assert_called_once_with(link.cmd.cmd_reset())

    def test_mismatch_no_reset(self):
        link = Mock()
        link.dump.return_value = self.stock
        with self.assertRaises(RuntimeError):
            loader.program(link, self.out, self.stock, self.template, self.fw)
        link.exchange.assert_not_called()

    def test_foreign_or_short(self):
        live = self.stock.copy()
        live[123] = 1
        for data in [live, live[:-1]]:
            with self.assertRaises(ValueError):
                loader.compose(self.stock, data, self.template, self.fw)
        self.template[-1] ^= 1
        with self.assertRaises(ValueError):
            loader.compose(self.stock, self.stock, self.template, self.fw)

    def test_no_overwrite(self):
        path = self.out / "saved"
        path.write_bytes(b"old")
        with self.assertRaises(FileExistsError):
            loader.save(path, b"new")
        self.assertEqual(path.read_bytes(), b"old")

    @unittest.skipUnless((e281.UF/"unicmd.py").exists(), "local UniFlash absent")
    def test_fragmented_loader(self):
        cmd, _ = loader.dependencies(e281.UF)
        link = loader.Loader.__new__(loader.Loader)
        link.cmd, link.fdl = cmd, True
        link.tx = Mock()
        link.tx.write.side_effect = lambda packet, timeout: len(packet)
        link.rx = Mock(wMaxPacketSize=64)
        data = bytes(range(256))*16
        encoded = cmd.hdlc_encode(struct.pack(">HH", 0x93, len(data)) + data, True)
        link.rx.read.side_effect = [encoded[i:i+64] for i in range(0, len(encoded), 64)]
        self.assertEqual(link.exchange(b"read", 0x93, 4096), data)
        link.rx.read.side_effect = [encoded[:3] + b"\x00" + encoded[4:]]
        with self.assertRaises(RuntimeError):
            link.exchange(b"read", 0x93, 4096)
