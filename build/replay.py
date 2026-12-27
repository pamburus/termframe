# /// script
# requires-python = ">=3.12"
# dependencies = ["ruamel.yaml==0.18.16", "filelock==4.7.0"]
# ///
"""Run the workflow fixtures with a verified local act and Python steps."""

import hashlib
import io
import os
from pathlib import Path
import platform
import runpy
import sys
import tarfile
from tempfile import TemporaryDirectory
from urllib.request import urlopen
import zipfile

from filelock import FileLock

VERSION = "0.2.99"
DIGESTS = {
    "Darwin_arm64": "53e650238211e6af86458c252e896dac30497eb16fecf08dd7fef4d9ce6eec5b",
    "Darwin_x86_64": "67129cc527906cad2cbfe90fbae73d0fc9c077d481c8fea2da874c94e0500203",
    "Linux_arm64": "e7544abd0d74a06fd63a158a45c0f935c54a3f8759bf4c615034b1eb66d3a950",
    "Linux_x86_64": "244abf6b011257ae959be907d618a8243863991020190c9107e151b545e32cdd",
    "Windows_arm64": "61da54b51aa3bbb4597665d3b42b814ee3b7dce2b3c5462e261a8f62592d709c",
    "Windows_x86_64": "f65de87205f8a45bf73d8fc63819cab65f60195f1e815a4c472e944af723d6a6",
}


def provision():
    machine = platform.machine().lower()
    arch = {"amd64": "x86_64", "aarch64": "arm64"}.get(machine, machine)
    host = f"{platform.system()}_{arch}"
    digest = DIGESTS[host]
    directory = Path("target/task-tools").resolve() / f"act-{VERSION}-{host}"
    binary = directory / ("act.exe" if os.name == "nt" else "act")
    directory.mkdir(parents=True, exist_ok=True)
    # A second cold start must not replace a running act.exe on Windows.
    with FileLock(directory / "install.lock"):
        if binary.is_file():
            if not os.access(binary, os.X_OK):
                raise PermissionError(f"Cached act is not executable. Remove {binary} and retry.")
            return binary
        extension = "zip" if os.name == "nt" else "tar.gz"
        url = f"https://github.com/nektos/act/releases/download/v{VERSION}/act_{host}.{extension}"
        with urlopen(url, timeout=60) as response:
            data = response.read()
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"Invalid digest for {url}")
        if os.name == "nt":
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                contents = archive.read(binary.name)
        else:
            with tarfile.open(fileobj=io.BytesIO(data)) as archive:
                contents = archive.extractfile(binary.name).read()
        with TemporaryDirectory(dir=directory) as tmp:
            staged = Path(tmp) / binary.name
            staged.write_bytes(contents)
            staged.chmod(0o755)
            staged.replace(binary)
    return binary


if __name__ == "__main__":
    os.environ["TERMFRAME_ACT"] = str(provision())
    os.environ["ACT_DISABLE_VERSION_CHECK"] = "1"
    scripts = {"ci": "ci/test-check-selection.py", "pages": "theme-gallery/test-publishing.py"}
    runpy.run_path(str(Path(__file__).parent / scripts[sys.argv[1]]), run_name="__main__")
