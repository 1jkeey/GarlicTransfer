import json
import os
import struct
import tempfile
import time
import unittest
from pathlib import Path

from poc.dt_console_upload import HEADER_TIMES, external_group, file_header, stamp_header
from poc.dt_metadata import create_external_save


def times(header_hex):
    header = bytes.fromhex(header_hex)
    return {name: struct.unpack_from("<Q", header, offset)[0] for name, offset in HEADER_TIMES.items()}


class HeaderTimeTests(unittest.TestCase):
    """GarlicTransfer Enhanced 0.5.5: without file times the PS5 dated an
    external save 1/1/1970 00:00."""

    def test_file_record_carries_the_save_times(self):
        stamp = times(file_header(0x10000, "/user/home/11223344/savedata_prospero/PPSA12345/sdimg_x", 8, 1765000000))
        self.assertEqual((stamp["modified"], stamp["created"]), (1765000000, 1765000000))
        self.assertGreaterEqual(stamp["accessed"], int(time.time()) - 5)
        self.assertEqual(stamp["accessed"], stamp["changed"])

    def test_a_missing_or_future_time_becomes_now(self):
        for modified in (None, 0, int(time.time()) + 10 * 86400):
            stamp = times(stamp_header(bytearray(1304), modified, now=1765000000).hex())
            self.assertEqual(set(stamp.values()), {1765000000})

    def test_size_mode_and_path_are_untouched(self):
        header = bytes.fromhex(file_header(7, "/user/home/11223344/savedata/CUSA00001/SAVEDATA00.bin", 96, 1765000000))
        self.assertEqual(struct.unpack_from("<Q", header, 0x20)[0], 96)
        self.assertEqual(struct.unpack_from("<Q", header, 0xF0)[0], 96)
        self.assertEqual(struct.unpack_from("<H", header, 0x110)[0], 0x8180)
        self.assertTrue(header[276:].startswith(b"/user/home/11223344/savedata/CUSA00001/SAVEDATA00.bin\0"))

    def test_external_save_records_are_dated_and_ps4_goes_to_savedata(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            images = root / "CUSA12345"
            images.mkdir()
            (images / "SAVEDATA00").write_bytes(b"image")
            (images / "SAVEDATA00.bin").write_bytes(b"key")
            for item in images.iterdir():
                os.utime(item, (1765000000, 1765000000))
            manifest = root / "upload.json"
            create_external_save(root / "metadata.db", "11223344", "CUSA12345", images, root / "cache", manifest_output=manifest)
            files = json.loads(manifest.read_text())[str(0x10000)]["files"]
            self.assertEqual([item["path"] for item in files],
                             ["/user/home/11223344/savedata/CUSA12345/SAVEDATA00", "/user/home/11223344/savedata/CUSA12345/SAVEDATA00.bin"])
            self.assertTrue(all(times(item["header"])["modified"] == 1765000000 for item in files))

    def test_console_group_keeps_a_ps4_save_with_its_key(self):
        with tempfile.TemporaryDirectory() as folder:
            images = Path(folder)
            (images / "SAVEDATA00").write_bytes(b"image")
            (images / "SAVEDATA00.bin").write_bytes(b"key")
            group = external_group(images, "cusa12345", None)
            self.assertEqual(group["saveType"], "savedata")
            self.assertEqual([suffix for _, suffix in group["files"]], ["SAVEDATA00", "SAVEDATA00.bin"])


if __name__ == "__main__":
    unittest.main()
