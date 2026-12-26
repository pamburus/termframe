"""Exercise the gallery workflow's source export with small local Git trees."""

import os
from pathlib import Path
import subprocess
import tempfile
import textwrap

workflow = Path(__file__).resolve().parents[2] / ".github/workflows/theme-gallery.yml"
step = workflow.read_text().split("      - name: Export the release from trusted history\n")[1]
script = textwrap.dedent(step.split("        run: |\n", 1)[1].split("      - name:", 1)[0])

with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)

    def git(*args):
        subprocess.run(["git", *args], cwd=root, check=True, capture_output=True)

    def export(tag):
        return subprocess.run(
            ["bash", "-e", "-o", "pipefail", "-c", script],
            cwd=root, env=dict(os.environ, RELEASE_REF="refs/tags/" + tag),
            capture_output=True,
        )

    git("init", "--initial-branch=main")
    git("config", "commit.gpgsign", "false")
    git("config", "user.name", "Fixture")
    git("config", "user.email", "fixture@example.test")
    (root / "sample").write_text("first release")
    git("add", "sample")
    git("commit", "-m", "first release")
    git("tag", "v1.0.0")
    git("checkout", "-b", "release-merge/v1.1.0")
    (root / "sample").write_text("second release")
    git("commit", "-am", "second release")
    git("tag", "v1.1.0")
    git("checkout", "main")

    output = root / "release-source"
    assert export("v1.1.0").returncode != 0
    assert not output.exists()
    git("merge", "--no-ff", "--no-edit", "release-merge/v1.1.0")
    (root / "sample").write_text("unreleased default branch")
    git("commit", "-am", "advance default branch")
    export("v1.1.0").check_returncode()
    assert (output / "sample").read_text() == "second release"

print("Release export rejects an unmerged tag and succeeds after merge-back")
