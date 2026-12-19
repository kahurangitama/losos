#!/usr/bin/env python3
"""Synthetic, deterministic offline regression suite for the four utilities."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import binary_inspector
import entropy_map
import binary_diff
import memory_budget

SCRIPTS = Path(__file__).resolve().parent

class ToolsTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def file(self, name, data):
        p = self.root / name
        p.write_bytes(data)
        return p

    def cli(self, script, *args):
        return subprocess.run([sys.executable, str(SCRIPTS/script), *map(str,args)],
                              capture_output=True, text=True, check=False)

    def test_inspect_empty(self):
        p = self.file("empty.bin", b"")
        r = binary_inspector.inspect(p)
        self.assertEqual(r["size_bytes"], 0)
        self.assertEqual(r["sha256"], hashlib.sha256(b"").hexdigest())
        self.assertEqual(r["entropy_bits_per_byte"], 0)
        self.assertEqual(r["signature_candidates"], {})

    def test_inspect_boundary_signature(self):
        data = b"\x00"*(binary_inspector.BLOCK-3)+b"\x89PNG\r\n\x1a\nID3\xff"
        p = self.file("image.bin", data)
        r = binary_inspector.inspect(p, 4)
        self.assertEqual(r["size_bytes"], len(data))
        self.assertEqual(r["signature_candidates"]["png"]["offsets"], [binary_inspector.BLOCK-3])
        self.assertEqual(r["signature_candidates"]["id3_marker"]["count"], 1)
        self.assertEqual(r["sha256"], hashlib.sha256(data).hexdigest())
        self.assertEqual(r["tail_hex"], "49 44 33 ff")
        self.assertEqual(sum(r["byte_histogram"].values()), len(data))
        self.assertEqual(p.read_bytes(), data)

    def test_inspect_limit_counts(self):
        p = self.file("hits", b"ID3"*5)
        r = binary_inspector.inspect(p, 0, 2)
        self.assertEqual(r["signature_candidates"]["id3_marker"], {"count":5,"offsets":[0,3]})
        self.assertEqual(r["head_hex"], "")
        self.assertEqual(r["tail_hex"], "")

    def test_inspect_cli(self):
        p = self.file("x", b"\xff\x00")
        r = self.cli("binary_inspector.py", p, "--sample", "1")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["ff_bytes"], 1)
        self.assertEqual(self.cli("binary_inspector.py", p, "--sample", "-1").returncode, 2)

    def test_entropy_exact_and_partial(self):
        p = self.file("data", b"\x00"*256+bytes(range(256))+b"\xff"*3)
        r = entropy_map.window_map(p,256,256)
        self.assertEqual([x["entropy_bits_per_byte"] for x in r["windows"]],[0,8,0])
        self.assertEqual(r["windows"][-1]["length"],3)
        self.assertTrue(r["windows"][-1]["partial"])
        self.assertEqual(r["windows"][-1]["ff_fraction"],1)

    def test_entropy_bounds_and_limit(self):
        p = self.file("data", b"012345")
        r = entropy_map.window_map(p,4,2,0,1)
        self.assertEqual(r["total_windows"],3)
        self.assertEqual(r["omitted_windows"],2)
        self.assertEqual(entropy_map.window_map(p,4,4,6)["windows"],[])
        with self.assertRaises(ValueError):
            entropy_map.window_map(p,4,4,7)
        self.assertEqual(self.cli("entropy_map.py",p,"--window","0").returncode,2)
        c = self.cli("entropy_map.py",p,"--window","4")
        self.assertEqual(c.returncode,0,c.stderr)
        self.assertEqual(json.loads(c.stdout)["step"],4)

    def test_diff_ranges_and_tail(self):
        a,b=self.file("a",b"abcd123"),self.file("b",b"aXXd12345")
        r=binary_diff.diff(a,b)
        self.assertEqual(r["changed_bytes_same_offset"],4)
        self.assertEqual([(x["start"],x["end_exclusive"]) for x in r["ranges"]],[(1,3),(7,9)])
        self.assertEqual(r["range_count"],2)
        self.assertEqual(binary_diff.diff(a,b,1)["omitted_ranges"],1)
        self.assertEqual(binary_diff.diff(b,a)["changed_bytes_same_offset"],4)
        self.assertEqual(a.read_bytes(),b"abcd123")

    def test_diff_range_crosses_chunk(self):
        n=binary_diff.BLOCK
        a=self.file("a",b"a"*(n+4))
        b=self.file("b",b"a"*(n-2)+b"BBBB"+b"aa")
        r=binary_diff.diff(a,b)
        self.assertEqual(r["range_count"],1)
        self.assertEqual(r["ranges"][0],{"start":n-2,"end_exclusive":n+2,"length":4})

    def test_diff_identical_and_empty(self):
        a=self.file("a",b"")
        b=self.file("b",b"123")
        self.assertTrue(binary_diff.diff(a,a)["identical"])
        self.assertEqual(binary_diff.diff(a,b)["range_count"],1)
        c=self.cli("binary_diff.py",a,b,"--limit","0")
        self.assertEqual(c.returncode,0,c.stderr)
        self.assertEqual(json.loads(c.stdout)["omitted_ranges"],1)

    def test_budget_alignment_reserve(self):
        model={"pools":[{"name":"RAM","capacity":100,"reserve":8,
                         "items":[{"name":"tile","bytes":13,"align":8,"count":3}]}]}
        r=memory_budget.calculate(model)
        self.assertTrue(r["fits"])
        self.assertEqual(r["pools"][0]["remaining_bytes"],44)
        self.assertEqual(r["pools"][0]["items"][0]["padding_bytes"],9)
        model["pools"][0]["capacity"]=55
        self.assertFalse(memory_budget.calculate(model)["fits"])

    def test_budget_reject_invalid(self):
        for value in (True,-1,3.5,"4"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                memory_budget.calculate({"pools":[{"name":"RAM","capacity":value,"items":[]}]})
        with self.assertRaises(ValueError):
            memory_budget.calculate({"pools":[{"name":"x","capacity":4,"items":[{"name":"y","bytes":1,"align":3}]}]})
        with self.assertRaises(ValueError):
            memory_budget.calculate({"pools":[{"name":"x","capacity":4,"items":[],"resreve":2}]})

    def test_budget_cli_status(self):
        p=self.file("budget.json",b'{"pools":[{"name":"RAM","capacity":1,"items":[{"name":"x","bytes":2}]}]}')
        r=self.cli("memory_budget.py",p)
        self.assertEqual(r.returncode,1,r.stderr)
        self.assertFalse(json.loads(r.stdout)["fits"])
        p=self.file("bad.json",b'{"pools":[],"pools":[]}')
        self.assertEqual(self.cli("memory_budget.py",p).returncode,2)
        p=self.file("fit.json",b'{"pools":[{"name":"RAM","capacity":2,"items":[{"name":"x","bytes":2}]}]}')
        self.assertEqual(self.cli("memory_budget.py",p).returncode,0)

if __name__ == "__main__":
    unittest.main(verbosity=2)
