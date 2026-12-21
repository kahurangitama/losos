"""Run with python3 -B -m unittest discover -s tools/debug. No USB I/O."""
import json
from pathlib import Path
import struct
import tempfile
import importlib.util
import unittest
from unittest.mock import Mock, patch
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
        elif op == 10:
            assert arg < 1861
            struct.pack_into("<I", rep, 8, arg)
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
    def test_bt_hci_trace(self):
        # Captured E281 reset, including the unused byte 0x4b.
        reset = [0, 0, 4, 7, 0x01040e04, 0x4b000c03, 0, 0]
        self.assertEqual(e281.bt_capabilities(reset + [0]*8), {"reset": True})
        event = bytes.fromhex("04 0e 0b 01 05 10 00 fd 03 b4 05 00 09 00 09 53")
        trace = reset + [0, 0, 4, 14] + list(struct.unpack("<4I", event))
        self.assertEqual(e281.bt_capabilities(trace), {"reset": True, "acl_bytes": 1021, "acl_packets": 5})
        def reply(op, data):
            event = bytes([4, 14, 12, 1, op, 16, 0]) + data + bytes(1)
            return [0, 0, 4, 15] + list(struct.unpack("<4I", event))
        full = trace + reply(1, bytes([4, 0, 0, 4, 0, 0, 0, 0])) + reply(3, bytes.fromhex("0000000000000900"))
        for flag, status in enumerate(("unknown", "zero", "all-ones", "present")):
            caps = e281.bt_capabilities(full + [flag])
            self.assertTrue(caps["br_edr"] and caps["extended_inquiry"] and caps["ssp"])
            self.assertEqual(caps["address"], status)
        full[27] = 14
        self.assertNotIn("address", e281.bt_capabilities(full + [3]))
        trace[11] = 15
        self.assertEqual(e281.bt_capabilities(trace), {"reset": True})
        trace[5] |= 1 << 16
        self.assertEqual(e281.bt_capabilities(trace), {"reset": False})

    def test_scan_summary(self):
        e281.validate(["btscan"])
        with tempfile.TemporaryDirectory() as tmp, patch("builtins.print"):
            c = e281.Console(Device())
            c.request = Mock(side_effect=[struct.pack("<I", x) for x in (18, 3, 1, 0)])
            c.run(["btscan"], Path(tmp))
            row = json.loads((Path(tmp)/"results.json").read_text())["steps"][0]
            self.assertEqual(row["result"], "OPPO Enco Buds3 Pro")
            self.assertEqual(row["reports"], 3)
            self.assertEqual([call.args for call in c.request.call_args_list],
                             [(10, i) for i in range(1849, 1853)])

    def test_btstats(self):
        e281.validate(["btstats"])
        with tempfile.TemporaryDirectory() as tmp, patch("builtins.print"):
            c = e281.Console(Device())
            data = (17, 0, 0, 0, 2, 10240, 2, 2, 0, 0, 0, 0)
            c.request = Mock(side_effect=[struct.pack("<I", x) for x in data])
            c.run(["btstats"], Path(tmp))
            row = json.loads((Path(tmp)/"results.json").read_text())["steps"][0]
            self.assertEqual((row["mode"], row["ms"], row["frames"], row["result_events"]), (2,10240,2,0))

    def test_bt_snapshot_layout(self):
        steps = ["btsnap", "btlink"]
        e281.validate(steps)
        with tempfile.TemporaryDirectory() as tmp, patch("builtins.print"):
            path = Path(tmp)
            e281.Console(Device()).run(steps, path)
            self.assertEqual((path / "000-bt.bin").read_bytes(),
                             struct.pack("<512I", *range(512)))
            self.assertEqual((path / "001-link.bin").read_bytes(),
                             struct.pack("<1304I", *range(512, 1816)))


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

    def test_finalize_only_full_write_warning(self):
        link = loader.Loader.__new__(loader.Loader)
        link.cmd = Mock(BSL_FLASH_CFG_ERROR=0xa4)
        link.fdl = True
        def send(addr, code, n, at):
            link.exchange = Mock(side_effect=[None]*at + [loader.ReplyError(code, n)])
            link.send(addr, bytes(loader.SIZE), loader.SIZE)
        with patch("builtins.print"):
            send(0x10000000, 0xa4, 0, 2)
            for args in [(0x10000000, 0xa4, 0, 1), (0x14000000, 0xa4, 0, 2),
                         (0x10000000, 0xa4, 1, 2), (0x10000000, 0xa2, 0, 2)]:
                with self.assertRaises(loader.ReplyError):
                    send(*args)

    def test_hub_port_and_restore(self):
        with patch.object(loader.subprocess, "run") as run, patch.object(loader.time, "sleep") as sleep:
            with self.assertRaises(ValueError):
                loader.hub_cycle("1-2:all", Mock(), Mock())
            with self.assertRaises(RuntimeError):
                loader.hub_cycle("1-2:3", Mock(), lambda dev: (1, (1,)))
            run.assert_not_called()
            self.assertEqual(loader.hub_cycle("1-2:3", Mock(return_value=None), Mock()), (1, (2, 3)))
            self.assertEqual([c.args[0][-1] for c in run.call_args_list], ["off", "on"])
            sleep.side_effect = KeyboardInterrupt()
            with self.assertRaises(KeyboardInterrupt):
                loader.hub_cycle("1-2:3", Mock(return_value=None), Mock())
            self.assertEqual(run.call_args.args[0][-1], "on")

    @unittest.skipUnless(importlib.util.find_spec("usb"), "requires pyusb")
    def test_manual_timeout_reopens_read_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "build/debug/id"
            out.mkdir(parents=True)
            meta = {"build": "id"}
            for key, data in (("stock", self.stock), ("firmware", self.fw), ("template", self.template)):
                (out / (key + ".bin")).write_bytes(data)
                meta[key] = loader.sha(data)
            (out / "manifest.json").write_text(json.dumps(meta))
            link = Mock()
            link.dump.side_effect = [self.stock, OSError(60, "timeout"),
                                     loader.compose(self.stock, self.stock, self.template, self.fw)]
            dev = Mock()
            discover = Mock(side_effect=[None, dev, dev, dev, None, dev, dev])
            deps = (Mock(), [(1, b"a"), (2, b"b")])
            with patch.object(loader, "dependencies", return_value=deps), patch.object(
                    loader, "Loader", return_value=link), patch("usb.util.dispose_resources"), patch(
                    "time.sleep"):
                loader.deploy(out, out / "stock.bin", None, True, Mock(), discover,
                              lambda d: (1, (1,)), write=True)
            link.send.assert_called_once()
            link.exchange.assert_called_once_with(link.cmd.cmd_reset())
            self.assertEqual(link.dump.call_count, 3)

    @unittest.skipUnless(importlib.util.find_spec("usb"), "requires pyusb")
    def test_watchdog_backup(self):
        for restored_tag in ("test", "different"):
            with self.subTest(restored_tag=restored_tag), tempfile.TemporaryDirectory() as tmp:
                out = Path(tmp) / "build/debug/id"
                out.mkdir(parents=True)
                link = Mock()
                link.dump.return_value = bytes(self.stock)
                console = Mock(tag="test")
                connect = Mock(side_effect=[console, Mock(tag=restored_tag)])
                discover = Mock(side_effect=[None, Mock(), Mock()])
                deps = (Mock(), [(1, b"a"), (2, b"b")])
                port = (1, (1,))
                with patch.object(loader, "dependencies", return_value=deps), patch.object(
                        loader, "Loader", return_value=link), patch("usb.util.dispose_resources"), patch(
                        "time.sleep"):
                    args = (out, None, None, False, connect, discover, lambda d: port)
                    if restored_tag == "test":
                        self.assertEqual(loader.deploy(*args), port)
                    else:
                        with self.assertRaisesRegex(RuntimeError, "build ID changed"):
                            loader.deploy(*args)
                console.reboot.assert_called_once_with(wait_disconnect=True, prompt_call=True)
                connect.assert_called_with(60, port)
                link.send.assert_not_called()
                link.exchange.assert_called_once_with(deps[0].cmd_reset())
                self.assertEqual((Path(tmp) / "debug-backups/id/before.bin").read_bytes(), self.stock)

    def test_verify_only(self):
        link = Mock()
        link.dump.return_value = self.stock
        with self.assertRaises(RuntimeError):
            loader.verify_reset(link, self.template)
        link.exchange.assert_not_called()
        loader.verify_reset(link, self.stock)
        link.exchange.assert_called_once_with(link.cmd.cmd_reset())
        link.send.assert_not_called()

    @unittest.skipUnless(importlib.util.find_spec("usb"), "PyUSB absent")
    def test_inherited_console(self):
        from unittest.mock import MagicMock
        from types import SimpleNamespace
        dev = MagicMock()
        dev.idVendor, dev.idProduct = e281.ROM
        dev.bus, dev.port_numbers, dev.address = 1, (1,), 1
        iface = dev[0][(0, 0)]
        iface.bInterfaceClass, iface.bInterfaceSubClass, iface.bInterfaceProtocol = 255, 0, 0
        iface.__iter__.return_value = [SimpleNamespace(bEndpointAddress=a, bmAttributes=2) for a in (2, 131)]
        fake = Device()
        dev.read, dev.write = fake.read, fake.write
        with patch("usb.util.claim_interface"), patch.object(e281, "discover", side_effect=[None, dev]):
            console = e281.connect(5)
        self.assertEqual(console.tag, "test")
        dev.set_configuration.assert_not_called()
        with patch.object(console, "request"), patch("usb.util.dispose_resources"), patch.object(
                e281, "discover", side_effect=[dev, None]) as scan:
            console.reboot(wait_disconnect=True)
            self.assertEqual(scan.call_count, 2)
        fake.stale = True
        with patch("usb.util.claim_interface"), self.assertRaises(RuntimeError):
            e281.open_console(dev, True)

    def test_transfer_progress(self):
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
        self.assertEqual((self.out / "before.bin").read_bytes(), live)
        self.assertEqual((self.out / "image.bin").read_bytes(), expected)
        link.send.assert_called_once_with(0x10000000, expected, 4096)
        link.exchange.assert_called_once_with(link.cmd.cmd_reset())

    def hooked(self):
        hooked = bytearray(self.stock)
        hooked[loader.ADI_WRITE:loader.ADI_WRITE+10] = loader.ADI_DETOUR + bytes(2) + b"\xa1\x38\x3a\x00"
        hooked[loader.GAP[0]:loader.GAP[0]+4] = b"HOOK"
        return bytes(hooked)

    def test_stock_hook_keeps_tail_and_restores(self):
        hooked = self.hooked()
        live = self.template.copy()
        live[loader.TAIL] = 7  # calibration written on the handset
        live[0x390000] = 2      # our records: replaced by the stock bytes below TAIL
        image = loader.compose_hook(self.stock, live, hooked)
        self.assertEqual(image[:loader.TAIL], hooked[:loader.TAIL])
        self.assertEqual(image[loader.TAIL:], bytes(live[loader.TAIL:]))
        # back to our OS: detour and gap removed, the record sector dropped with the gap
        image = bytearray(image)
        image[0x3a7000:0x3a7004] = b"CAM1"
        restored = loader.compose(self.stock, bytes(image), self.template, self.fw)
        self.assertEqual(restored[loader.ADI_WRITE:loader.ADI_WRITE+10], bytes(self.stock[loader.ADI_WRITE:loader.ADI_WRITE+10]))
        self.assertEqual(restored[loader.GAP[0]:loader.GAP[1]], bytes(self.stock[loader.GAP[0]:loader.GAP[1]]))
        self.assertEqual(restored[loader.TAIL], 7)

    def test_stock_hook_rejects_other_changes(self):
        hooked = bytearray(self.hooked())
        hooked[0x200000] ^= 1
        with self.assertRaises(ValueError):
            loader.compose_hook(self.stock, self.stock, bytes(hooked))
        live = bytearray(self.stock)
        live[123] = 1
        with self.assertRaises(ValueError):
            loader.compose_hook(self.stock, bytes(live), self.hooked())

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
