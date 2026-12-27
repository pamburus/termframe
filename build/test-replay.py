# /// script
# requires-python = ">=3.12"
# dependencies = ["filelock==4.7.0"]
# ///
"""Check the replay executable cache without downloading or running act."""

from contextlib import chdir
import hashlib
import io
import os
from pathlib import Path
import tarfile
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import zipfile

import replay


def archive(name):
    data = io.BytesIO()
    if os.name == "nt":
        with zipfile.ZipFile(data, "w") as bundle:
            bundle.writestr(name, b"fixture")
    else:
        with tarfile.open(fileobj=data, mode="w:gz") as bundle:
            item = tarfile.TarInfo(name)
            item.size = len(b"fixture")
            bundle.addfile(item, io.BytesIO(b"fixture"))
    return data.getvalue()


class Provision(unittest.TestCase):
    def test_digest_and_cache(self):
        name = "act.exe" if os.name == "nt" else "act"
        data = archive(name)
        host = "Windows_x86_64" if os.name == "nt" else "Linux_x86_64"
        with (
            TemporaryDirectory() as root,
            chdir(root),
            patch.object(replay.platform, "system", return_value=host.split("_")[0]),
            patch.object(replay.platform, "machine", return_value="amd64"),
            patch.object(replay, "urlopen", side_effect=lambda *a, **kw: io.BytesIO(data)) as download,
        ):
            with self.assertRaisesRegex(ValueError, "Invalid digest"):
                replay.provision()
            self.assertFalse(list(Path(root).rglob(name)))
            with patch.dict(replay.DIGESTS, {host: hashlib.sha256(data).hexdigest()}):
                binary = replay.provision()
                self.assertTrue(binary.is_absolute())
                self.assertEqual(binary.read_bytes(), b"fixture")
                self.assertEqual(replay.provision(), binary)
                if os.name != "nt":
                    binary.chmod(0o600)
                    sentinel = Path(root) / name
                    sentinel.touch(mode=0o755)
                    with patch.dict(os.environ, PATH=root), self.assertRaisesRegex(PermissionError, "not executable"):
                        replay.provision()
                self.assertEqual(download.call_count, 2)


if __name__ == "__main__":
    unittest.main()
