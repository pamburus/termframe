# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Exercise the gallery workflow's source export with small local Git trees."""

import os
from pathlib import Path
import subprocess
import tempfile
import textwrap

if not __debug__:
    raise SystemExit("Run the Pages tests with Python assertions enabled.")

workflow = Path(__file__).resolve().parents[2] / ".github/workflows/theme-gallery.yml"


def workflow_script(name):
    step = workflow.read_text().split(f"      - name: {name}\n")[1]
    return textwrap.dedent(step.split("        run: |\n", 1)[1].split("\n      - ", 1)[0])


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}

    def git(*args):
        subprocess.run(["git", *args], cwd=root, env=env, check=True, capture_output=True)

    def export(tag):
        return subprocess.run(
            ["bash", "-e", "-o", "pipefail", "-c", workflow_script("Export the release from trusted history")],
            cwd=root, env=dict(env, RELEASE_REF="refs/tags/" + tag),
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

    chapter = root / "doc/guide/sample.md"
    chapter.parent.mkdir(parents=True)
    chapter.write_text("first guide")
    git("add", "doc")
    git("commit", "-m", "build site")
    git("tag", "guide-build")
    script = workflow_script("Check the guide is still current")

    def check_guide(source="guide-build", revision="guide-build"):
        return subprocess.run(
            ["bash", "-ec", script], cwd=root, capture_output=True,
            env=dict(env, GUIDE_SHA=source, WORKFLOW_SHA=revision),
        )

    (root / "sample").write_text("unrelated change")
    git("commit", "-am", "unrelated change")
    check_guide().check_returncode()
    definition = root / ".github/workflows/theme-gallery.yml"
    definition.parent.mkdir(parents=True)
    definition.write_text("new renderer")
    git("add", ".github")
    git("commit", "-m", "workflow change only")
    assert check_guide(source="HEAD").returncode != 0
    assert check_guide(revision="HEAD").returncode != 0
    for source in (chapter, root / "doc/ayu-light.css", root / "doc/theme/header.hbs"):
        check_guide("HEAD", "HEAD").check_returncode()
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_text("changed guide input")
        git("add", "doc")
        git("commit", "-m", f"update {source.name} without a new release")
        stale = check_guide("HEAD^", "HEAD")
        assert stale.returncode != 0, source
        assert b"gh workflow run theme-gallery.yml --ref main" in stale.stdout, stale.stdout

print("Release export rejects an unmerged tag and succeeds after merge-back")
print("Guide check accepts unrelated commits and rejects a stale deployment retry")
