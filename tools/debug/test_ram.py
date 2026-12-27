import hashlib
import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

import ram


class RamTests(unittest.TestCase):
    tag = "unit-test"
    data = bytes.fromhex("060000ea") + tag.encode() + bytes(63)

    def test_wire(self):
        frames = list(ram.frames(self.tag, self.data, bytes(64)))
        self.assertEqual([struct.unpack_from("<I", f, 4)[0] for f in frames],
                         [ram.BEGIN, 0, 56, ram.BEGIN+1, ram.BEGIN+2])
        self.assertTrue(all(len(f) == 64 for f in frames))
        self.assertEqual(b"".join(f[8:] for f in frames[1:-2])[:len(self.data)], self.data)
        dev = Mock()
        dev.write.return_value = 64
        dev.read.side_effect = [f[:8] + bytes(56) for f in frames]
        ram.upload(dev, self.tag, self.data, bytes(64))
        self.assertEqual(dev.write.call_count, len(frames))
        self.assertEqual([call.args[2] for call in dev.read.call_args_list],
                         [15000] * (len(frames) - 1) + [45000])

    def test_fail_closed(self):
        for ack in [b"", bytes(64), struct.pack("<4sIB55x", b"RAM1", ram.BEGIN, 5)]:
            dev = Mock()
            dev.write.return_value = 64
            dev.read.return_value = ack
            with self.assertRaises(RuntimeError):
                ram.upload(dev, self.tag, self.data, bytes(64))
            self.assertEqual(dev.write.call_count, 1)

    def test_no_restart_for_wrong_key(self):
        api = Mock()
        api.location.return_value = (1, (2,))
        c = api.connect.return_value
        c.request.return_value = b"RAM2\1" + bytes(51)
        with patch.object(ram, "build", return_value=(b"x"*32, self.data, bytes(64))):
            with self.assertRaisesRegex(RuntimeError, "public key"):
                ram.cycle(api, None, self.tag, [])
        c.reboot.assert_not_called()

    def test_saved_image(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "firmware.bin").write_bytes(self.data)
            (folder / "ram.pub").write_bytes(b"p" * 32)
            (folder / "trial.ram").write_bytes(ram.header(self.tag, self.data) + self.data + b"s" * 64)
            meta = dict(build=self.tag, firmware=hashlib.sha256(self.data).hexdigest())
            (folder / "manifest.json").write_text(json.dumps(meta))
            self.assertEqual(ram.saved(folder, self.tag), (b"p" * 32, self.data, b"s" * 64))
            (folder / "firmware.bin").write_bytes(self.data[:-4] + b"evil")
            with self.assertRaisesRegex(RuntimeError, "not the one"):
                ram.saved(folder, self.tag)

    def test_old_loader(self):
        console = Mock()
        console.request.return_value = b"RAM1\1" + bytes(51)
        with self.assertRaisesRegex(RuntimeError, "older"):
            ram.capability(console, bytes(32))

    def test_key_not_replaced(self):
        with tempfile.TemporaryDirectory() as tmp:
            key = Path(tmp) / "key"
            with self.assertRaises(RuntimeError):
                ram.public_key(key)
            pub = ram.public_key(key, create=True)
            self.assertEqual(pub, ram.public_key(key, create=True))
            self.assertEqual(len(ram.sign(Path(tmp), self.tag, self.data, key)), 64)
            key.chmod(0o644)
            with self.assertRaises(RuntimeError):
                ram.public_key(key)
