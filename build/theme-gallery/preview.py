# /// script
# requires-python = ">=3.12"
# dependencies = ["filelock==4.7.0"]
# ///
"""Serve a private copy of the guide with the worktree gallery."""

from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory

from filelock import FileLock

from generate import generate, terminate


def main(task):
    root = Path("target/task-tools/mdbook-0.5.4")
    book = root / "bin" / ("mdbook.exe" if os.name == "nt" else "mdbook")
    if not book.is_file():
        subprocess.run(["cargo", "install", "mdbook", "--locked", "--version", "0.5.4", "--root", root], check=True)
    if task == "preview":
        serve(book)
    elif task == "test-guide":
        env = os.environ.copy()
        env["PATH"] = os.pathsep.join((str(book.parent.resolve()), env["PATH"]))
        subprocess.run([sys.executable, Path(__file__).with_name("test-guide.py")], env=env, check=True)
    else:
        subprocess.run([book, "serve" if task == "guide" else "build", "doc"], check=True)


def build_binary(target):
    output = subprocess.check_output([
        "cargo", "build", "--locked", "--bin", "termframe", "--target-dir", target, "--message-format=json-render-diagnostics",
    ])
    for line in output.splitlines():
        message = json.loads(line)
        if (message["reason"] == "compiler-artifact" and message.get("executable")
                and message["target"]["name"] == "termframe" and "bin" in message["target"]["kind"]):
            return Path(message["executable"])
    raise RuntimeError("Cargo reported no termframe executable")


def serve(book):
    with TemporaryDirectory() as directory, TemporaryDirectory() as config:
        site = Path(directory).resolve() / "termframe"
        # Isolate the build from other checkouts and serialize previews through the copy.
        target = Path("target/task-tools/preview").resolve()
        target.mkdir(parents=True, exist_ok=True)
        with TemporaryDirectory(dir=target) as staging:
            with FileLock(target / "build.lock"):
                binary = build_binary(target)
                snapshot = Path(staging) / binary.name
                shutil.copy(binary, snapshot)
            subprocess.run([book, "build", "doc", "--dest-dir", site], check=True)
            if not (site / "themes/index.html").stat().st_size:
                raise ValueError("empty gallery chapter")
            generate(snapshot, site, Path(config))
        handler = partial(SimpleHTTPRequestHandler, directory=directory)
        with ThreadingHTTPServer(("127.0.0.1", 8000), handler) as server:
            print("Serving http://127.0.0.1:8000/termframe/", flush=True)
            try:
                server.serve_forever()
            except KeyboardInterrupt:
                pass


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, terminate)
    main(sys.argv[1])
