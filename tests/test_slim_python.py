"""The Python bundled with the app (build/slim_python.py) keeps what the backend needs."""
import importlib.util
import io
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("slim_python", ROOT / "build" / "slim_python.py")
slim = importlib.util.module_from_spec(spec)
spec.loader.exec_module(slim)

BACKEND = """
import sys
class Removed:
    def find_spec(self, name, path=None, target=None):
        if name.replace(".", "/") in UNUSED or name.split(".")[0] in UNUSED | {"cffi", "pycparser", "pip"}:
            raise ModuleNotFoundError(f"{name} is not in the bundled Python", name=name)
sys.meta_path.insert(0, Removed())
import importlib, pathlib
for module in sorted(pathlib.Path("poc").glob("dt_*.py")):
    importlib.import_module(f"poc.{module.stem}")
import hashlib, sqlite3, uuid, zipfile, psutil
from cryptography.hazmat.primitives import cmac, hashes
from cryptography.hazmat.primitives.ciphers import algorithms
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
mac = cmac.CMAC(algorithms.AES(bytes(16))); mac.update(b"x"); mac.finalize()
AESGCM(bytes(16)).encrypt(bytes(12), b"x", None)
hashlib.sha256(b"x").hexdigest(); uuid.uuid4(); psutil.net_if_addrs()
sqlite3.connect(":memory:").execute("select 1").fetchone(); "é".encode("cp1252"); "中".encode("gbk"); "é.com".encode("idna")
"""


class SlimPythonTests(unittest.TestCase):
    def test_the_backend_imports_nothing_that_is_removed(self):
        code = f"UNUSED = {slim.UNUSED!r}\n{BACKEND}"
        done = subprocess.run([sys.executable, "-B", "-c", code], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_one_architecture_is_taken_out_of_a_universal_library(self):
        header = struct.pack(">II", 0xCAFEBABE, 2) + struct.pack(">5I", 0x01000007, 3, 64, 5, 0) + struct.pack(">5I", 0x0100000C, 0, 80, 3, 0)
        data = header.ljust(64, b"\0") + b"INTEL".ljust(16, b"\0") + b"ARM"
        self.assertEqual((slim.thin(data, "x64"), slim.thin(data, "arm64")), (b"INTEL", b"ARM"))
        self.assertEqual(slim.thin(b"plain", "arm64"), b"plain")

    def test_the_windows_library_loses_only_the_unused_parts(self):
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary)
            packed = io.BytesIO()
            with zipfile.ZipFile(packed, "w", zipfile.ZIP_DEFLATED) as library:
                for name in ("json/__init__.pyc", "http/client.pyc", "ssl.pyc", "sqlite3/dbapi2.pyc", "encodings/gbk.pyc"):
                    library.writestr(name, name)
            (folder / "python312.zip").write_bytes(packed.getvalue())
            for name in ("python.exe", "pythonw.exe", "_ssl.pyd", "_sqlite3.pyd", "libssl-3.dll"):
                (folder / name).write_bytes(b"x")
            (folder / "cffi").mkdir()
            slim.slim_windows(folder)
            self.assertEqual({path.name for path in folder.iterdir()}, {"python312.zip", "python.exe", "_sqlite3.pyd"})
            with zipfile.ZipFile(folder / "python312.zip") as library:
                self.assertEqual(library.namelist(), ["json/__init__.pyc", "sqlite3/dbapi2.pyc", "encodings/gbk.pyc"])
                self.assertEqual(library.read("json/__init__.pyc"), b"json/__init__.pyc")


if __name__ == "__main__":
    unittest.main()
