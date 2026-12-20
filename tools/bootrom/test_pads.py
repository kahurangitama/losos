import struct
import unittest
from unittest.mock import Mock

import pads


class PadSnapshot(unittest.TestCase):
    def setUp(self):
        self.dev = Mock()
        self.dev.write.return_value = 1
        self.frame = struct.pack("<4s14I", b"PAD1", 0x36320000, 0x53433635, 1, *range(11))

    def test_order(self):
        self.dev.read.return_value = self.frame
        data = pads.snapshot(self.dev)
        self.assertEqual(list(data)[3:], list(pads.e281.GROUPS["bootpads"]))
        self.assertEqual(data["0x8c0001b8"], "0x9")

    def test_bad_reply(self):
        for a, b in [(self.frame, self.frame[:-1]), (self.frame, bytes(60)),
                     (b"PAD1" + bytes(56),) * 2, (bytes(60),) * 2]:
            self.dev.read.side_effect = [a, b]
            with self.assertRaises(RuntimeError):
                pads.snapshot(self.dev)
