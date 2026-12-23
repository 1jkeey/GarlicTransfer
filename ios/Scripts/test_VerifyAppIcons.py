import struct
import tempfile
import unittest
from pathlib import Path

from VerifyAppIcons import PNG, PREFIXES, SIZES, install_standard_pngs, prepare, verify


class AppIconTests(unittest.TestCase):
    def setUp(self):
        self.info = prepare({"CFBundleIcons": {"CFBundlePrimaryIcon": {"CFBundleIconName": "AppIcon"}}})
        self.files = {
            prefix + suffix + ".png": PNG + struct.pack(">I4sIIBBBBB", 13, b"IHDR", size, size, 8, 2, 0, 0, 0) + b"\x00" * 4
            for prefix in PREFIXES for suffix, size in SIZES.items()
        }

    def test_both_platforms_and_icons(self):
        verify(self.info, self.files.__getitem__)
        self.assertEqual(prepare(self.info), self.info)

    def test_christmas_is_primary_and_angel_remains_selectable(self):
        for key in ("CFBundleIcons", "CFBundleIcons~ipad"):
            icons = self.info[key]
            self.assertEqual(icons["CFBundlePrimaryIcon"]["CFBundleIconName"], "AppIcon")
            self.assertEqual(icons["CFBundlePrimaryIcon"]["CFBundleIconFiles"][0], "GarlicChristmas60")
            self.assertEqual(icons["CFBundleAlternateIcons"]["AngelIcon"]["CFBundleIconFiles"][0], "GarlicAngel60")
            self.assertEqual(set(icons["CFBundleAlternateIcons"]), {"AngelIcon", "EnhancedIcon"})

    def test_removed_classic_is_not_packaged(self):
        for key in ("CFBundleIcons", "CFBundleIcons~ipad"):
            self.info[key]["CFBundleAlternateIcons"]["ClassicIcon"] = {}
        with self.assertRaisesRegex(ValueError, "Unexpected alternate icons"):
            verify(self.info, self.files.__getitem__)
        prepare(self.info)
        verify(self.info, self.files.__getitem__)
        self.assertFalse(any(name.startswith("GarlicClassic") for name in self.files))

    def test_reject_missing_christmas_file(self):
        del self.files["GarlicChristmas60@3x.png"]
        with self.assertRaises(KeyError):
            verify(self.info, self.files.__getitem__)

    def test_reject_missing_angel_alternate(self):
        del self.info["CFBundleIcons~ipad"]["CFBundleAlternateIcons"]["AngelIcon"]
        with self.assertRaises(KeyError):
            verify(self.info, self.files.__getitem__)

    def test_restore_standard_pngs_after_xcode_compression(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, app = Path(tmp) / "source", Path(tmp) / "app"
            source.mkdir()
            app.mkdir()
            for name, data in self.files.items():
                (source / name).write_bytes(data)
                (app / name).write_bytes(PNG + b"\x00\x00\x00\x04CgBI" + b"\x00" * 25)
            install_standard_pngs(app, source, self.info)
            for name, data in self.files.items():
                self.assertEqual((app / name).read_bytes(), data)

    def test_invalid_source_never_replaces_bundled_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, app = Path(tmp) / "source", Path(tmp) / "app"
            source.mkdir()
            app.mkdir()
            for name, data in self.files.items():
                (source / name).write_bytes(data)
                (app / name).write_bytes(b"original")
            (source / "GarlicAngel60@3x.png").write_bytes(b"invalid")
            with self.assertRaisesRegex(ValueError, "Missing or invalid PNG"):
                install_standard_pngs(app, source, self.info)
            for name in self.files:
                self.assertEqual((app / name).read_bytes(), b"original")

    def test_reject_missing_alternate_file(self):
        del self.files["GarlicAngel60@3x.png"]
        with self.assertRaises(KeyError):
            verify(self.info, self.files.__getitem__)

    def test_reject_missing_enhanced_file(self):
        del self.files["GarlicEnhanced60@3x.png"]
        with self.assertRaises(KeyError):
            verify(self.info, self.files.__getitem__)

    def test_reject_missing_enhanced_ipad_declaration(self):
        del self.info["CFBundleIcons~ipad"]["CFBundleAlternateIcons"]["EnhancedIcon"]
        with self.assertRaises(KeyError):
            verify(self.info, self.files.__getitem__)

    def test_reject_wrong_size(self):
        self.files["GarlicAngel60@3x.png"] = self.files["GarlicAngel60@2x.png"]
        with self.assertRaisesRegex(ValueError, "Wrong dimensions"):
            verify(self.info, self.files.__getitem__)

    def test_reject_missing_ipad_declaration(self):
        self.info["CFBundleIcons~ipad"]["CFBundleAlternateIcons"].clear()
        with self.assertRaises(KeyError):
            verify(self.info, self.files.__getitem__)


if __name__ == "__main__":
    unittest.main()
