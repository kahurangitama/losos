"""Offline state model, not a NOR driver. Tests assume an authenticated image."""
from dataclasses import dataclass
import unittest

SECTOR = 4096
CAPACITY = 0xf0000
SLOTS = {"A": 0x110000, "B": 0x210000}
JOURNAL = (0x200000, 0x201000)


@dataclass(frozen=True)
class Record:
    generation: int
    phase: str
    stable: str
    trial: str = ""


class Device:
    def __init__(self, stable):
        self.journal = [Record(1, "stable", stable), None]
        self.valid = {stable}

    def current(self):
        return max((r for r in self.journal if r), key=lambda r: r.generation, default=None)

    def boot(self):
        rec = self.current()
        if not rec or rec.stable not in self.valid:
            return "recovery"
        if rec.phase == "pending" and rec.trial in self.valid:
            return "arm trial"
        return rec.stable

    def commit(self, rec):
        # Each yield is a point at which power can disappear. A torn body
        # or invalid marker is represented as None. Never erase newest.
        i = 1 - self.journal.index(self.current())
        self.journal[i] = None
        yield "spare erased"
        yield "body incomplete"
        yield "body verified but not committed"
        self.journal[i] = rec
        yield "committed"

    def update(self, stable, other):
        self.valid.discard(other)
        for _ in range(CAPACITY // SECTOR):
            yield "candidate sector erased"
            yield "candidate sector programmed"
        self.valid.add(other)
        yield "candidate verified"
        yield from self.commit(Record(2, "pending", stable, other))
        yield from self.commit(Record(3, "attempted", stable, other))
        # Only this uninterrupted execution may enter the trial.
        yield "trial running"
        yield "health checks passed"
        yield from self.commit(Record(4, "stable", other))


class UpdateTests(unittest.TestCase):
    def test_power_cuts(self):
        for stable, other in (("A", "B"), ("B", "A")):
            d = Device(stable)
            for step in d.update(stable, other):
                rec = d.current()
                self.assertIn(stable, d.valid)
                if rec.generation == 2:
                    self.assertEqual(d.boot(), "arm trial")
                    self.assertIn(other, d.valid)
                elif rec.generation == 4:
                    self.assertEqual(d.boot(), other)
                else:
                    self.assertEqual(d.boot(), stable)
                if step == "trial running":
                    self.assertEqual(d.boot(), stable)

    def test_invalid_image_and_lost_journal(self):
        d = Device("A")
        list(d.commit(Record(2, "pending", "A", "B")))
        self.assertEqual(d.boot(), "A")
        d.valid.clear()
        self.assertEqual(d.boot(), "recovery")
        d.journal = [None, None]
        self.assertEqual(d.boot(), "recovery")

    def test_disjoint_layout(self):
        regions = [(0x100000, 0x110000), (0x300000, 0x400000)]
        regions += [(addr, addr + CAPACITY) for addr in SLOTS.values()]
        regions += [(addr, addr + SECTOR) for addr in JOURNAL]
        regions.sort()
        for (_, end), (start, _) in zip(regions, regions[1:]):
            self.assertLessEqual(end, start)
            self.assertEqual(start % SECTOR, 0)
