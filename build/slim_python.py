"""Removes from a bundled Python what the backend (poc/) never uses."""
import io
from pathlib import Path
import shutil
import struct
import zipfile

# Whole parts of the standard library: installers, windows, tests, servers.
# tests/python/test_slim_python.py checks that the backend needs none of them.
UNUSED = {
    "asyncio", "concurrent", "ctypes/test", "curses", "dbm", "distutils", "ensurepip", "html", "http", "idlelib",
    "lib2to3", "multiprocessing", "pydoc_data", "sqlite3/test", "test", "tkinter", "turtledemo", "unittest", "venv",
    "wsgiref", "xmlrpc",
    "__phello__", "antigravity", "cgi", "cgitb", "doctest", "ftplib", "imaplib", "mailbox", "mailcap", "nntplib",
    "pdb", "poplib", "pydoc", "smtplib", "sndhdr", "socketserver", "ssl", "telnetlib", "this", "turtle",
}
# The compiled parts that go with them.
UNUSED_LIBRARIES = {
    "_asyncio", "_dbm", "_elementtree", "_msi", "_multiprocessing", "_overlapped", "_ssl", "_tkinter", "_wmi", "libssl-3",
    "winsound",
}
# Of the packages: cffi only builds modules, cryptography needs just its _cffi_backend.
UNUSED_PACKAGES = ("pip", "setuptools", "cffi", "pycparser", "bin", "rust", "README.txt")


def unused(name):
    """`name`: a path in the standard library, such as "http/client.pyc"."""
    parts = Path(name).with_suffix("").parts
    return any("/".join(parts[:size]) in UNUSED for size in (1, 2)) or "__pycache__" in parts


def remove(path):
    if path.is_dir() and not path.is_symlink():
        shutil.rmtree(path)
    elif path.exists() or path.is_symlink():
        path.unlink()


def slim_packages(folder):
    for name in UNUSED_PACKAGES:
        remove(folder / name)
    for path in list(folder.iterdir()):
        # The licenses stay; the lists of files do not.
        if path.name.startswith(("pip-", "setuptools-", "pycparser-")):
            remove(path)
        elif path.name.endswith(".dist-info"):
            for part in list(path.iterdir()):
                if part.name not in ("METADATA", "licenses") and not part.name.upper().startswith(("LICENSE", "COPYING")):
                    remove(part)
    for path in list(folder.rglob("*")):
        if path.name == "__pycache__" or path.suffix in (".pyi", ".h", ".c") or path.name == "tests" and path.parent.name == "psutil":
            remove(path)


def slim_windows(folder):
    """The embeddable Python: one folder, its standard library in a zip."""
    library = folder / "python312.zip"
    with zipfile.ZipFile(library) as source:
        kept = [(name, source.read(name)) for name in source.namelist() if not name.endswith("/") and not unused(name)]
    # Stored: the setup and the portable exe compress better than this zip does.
    packed = io.BytesIO()
    with zipfile.ZipFile(packed, "w", zipfile.ZIP_STORED) as target:
        for name, data in kept:
            target.writestr(zipfile.ZipInfo(name), data)
    library.write_bytes(packed.getvalue())
    for path in list(folder.iterdir()):
        if path.stem in UNUSED_LIBRARIES or path.name in ("python.cat", "pythonw.exe"):
            remove(path)
    slim_packages(folder)


def thin(data, architecture):
    """One architecture of a universal macOS library ("arm64" or "x64")."""
    if data[:4] != b"\xca\xfe\xba\xbe":
        return data
    wanted = {"arm64": 0x0100000C, "x64": 0x01000007}[architecture]
    for index in range(struct.unpack_from(">I", data, 4)[0]):
        kind, _, start, size, _ = struct.unpack_from(">5I", data, 8 + index * 20)
        if kind == wanted:
            return data[start:start + size]
    raise ValueError(f"No {architecture} in this library")


def slim_macos(folder, architecture):
    """python-build-standalone: bin/python3 holds the whole interpreter."""
    executable = (folder / "bin/python3").resolve()
    data = executable.read_bytes()
    shutil.rmtree(folder / "bin")
    (folder / "bin").mkdir()
    (folder / "bin/python3").write_bytes(data)
    (folder / "bin/python3").chmod(0o755)
    for path in list(folder.iterdir()):
        if path.name not in ("bin", "lib"):
            remove(path)
    library = folder / "lib/python3.12"
    for path in list((folder / "lib").iterdir()):
        if path != library:
            remove(path)
    for path in list(library.rglob("*")):
        relative = path.relative_to(library)
        if relative.parts[0] in ("site-packages", "lib-dynload"):
            continue
        if unused(relative) or relative.parts[0].startswith("config-"):
            remove(path)
    for path in list((library / "lib-dynload").glob("*")):
        if path.name.split(".")[0] in UNUSED_LIBRARIES:
            remove(path)
    slim_packages(library / "site-packages")
    for path in library.rglob("*.so"):
        path.write_bytes(thin(path.read_bytes(), architecture))
