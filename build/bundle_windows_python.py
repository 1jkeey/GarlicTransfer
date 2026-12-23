"""Prepare the private Python of the Windows application, in build/windows-python."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bundle_macos_python import ROOT, verify_archive  # noqa: E402
from slim_python import slim_windows  # noqa: E402

VERSION = "3.12.10"  # the last 3.12 that python.org gives as an embeddable zip
CHECKSUM = "4acbed6dd1c744b0376e3b1cf57ce906f9dc9e95e68824584c8099a63025a3c3"


def bundle(output=ROOT / "build" / "windows-python"):
    with tempfile.TemporaryDirectory(prefix="garlic-windows-python-") as temporary:
        archive = Path(temporary) / "python.zip"
        url = f"https://www.python.org/ftp/python/{VERSION}/python-{VERSION}-embed-amd64.zip"
        print(f"Downloading Python {VERSION} for Windows", flush=True)
        with urllib.request.urlopen(url, timeout=120) as response, archive.open("wb") as target:
            shutil.copyfileobj(response, target)
        verify_archive(archive, CHECKSUM)
        folder = Path(temporary) / "python"
        with zipfile.ZipFile(archive) as source:
            source.extractall(folder)
        subprocess.run([
            sys.executable, "-m", "pip", "install", "--disable-pip-version-check", "--only-binary=:all:",
            "--implementation", "cp", "--python-version", "3.12", "--abi", "cp312", "--platform", "win_amd64",
            "--no-compile", "--target", str(folder), "-r", str(ROOT / "requirements.txt"),
        ], check=True)
        # Python reads only what this file names: ".." is the folder of poc.
        with (folder / "python312._pth").open("a", encoding="utf-8") as paths:
            paths.write("\n..\n")
        slim_windows(folder)
        output.mkdir(parents=True, exist_ok=True)
        for path in output.iterdir():
            if path.name != ".gitkeep":
                shutil.rmtree(path) if path.is_dir() else path.unlink()
        shutil.copytree(folder, output, dirs_exist_ok=True)
    print(f"Python for Windows ready: {output}")


if __name__ == "__main__":
    bundle()
