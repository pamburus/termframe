# /// script
# requires-python = ">=3.12"
# dependencies = ["ruamel.yaml==0.18.16"]
# ///
"""Replay the Pages build condition locally with act, without deploying."""

import json
import os
from pathlib import Path
import subprocess
import tempfile

from ruamel.yaml import YAML

if not __debug__:
    raise SystemExit("Run the Pages tests with Python assertions enabled.")

workflow = Path(__file__).resolve().parents[2] / ".github/workflows/theme-gallery.yml"
pages = YAML(typ="safe").load(workflow)
events = pages["on"]
assert set(events) == {"workflow_dispatch", "workflow_run", "pull_request"}
assert events["workflow_run"] == {"workflows": ["Release"], "types": ["completed"]}
assert events["pull_request"]["types"] == ["closed"]
tag = events["workflow_dispatch"]["inputs"]["tag"]
assert not tag.get("required", False) and tag.get("default", "") == ""
assert pages["jobs"]["deploy"]["needs"] == "build"

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    # A caller's Git environment must never redirect fixture writes to their repository.
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update(XDG_CACHE_HOME=str(root / "cache"), NO_COLOR="1", ACT_DISABLE_VERSION_CHECK="1")
    subprocess.run(["git", "init", "-q"], cwd=root, env=env, check=True)
    subprocess.run(["git", "remote", "add", "origin", "https://github.com/pamburus/termframe.git"], cwd=root, env=env, check=True)
    fixture = root / "pages.yml"
    fixture.write_text(json.dumps({
        "on": events,
        "jobs": {"build": {
            "if": pages["jobs"]["build"]["if"],
            "runs-on": "local",
            "steps": [{"shell": 'python "{0}"', "run": "print('PAGES-BUILD')"}],
        }},
    }))

    def check(event, expected, **payload):
        path = root / "event.json"
        path.write_text(json.dumps({"repository": {"default_branch": "main"}, **payload}))
        command = [
            os.environ.get("TERMFRAME_ACT", "act"), event, "--workflows", str(fixture), "--eventpath", str(path),
            "--platform=local=-self-hosted", "--container-daemon-socket", "-", "--no-cache-server",
            "--action-cache-path", str(root / "cache"),
        ]
        result = subprocess.run(
            command, cwd=root, text=True, capture_output=True, timeout=60,
            env=env,
        )
        log = result.stdout + result.stderr
        assert result.returncode == 0 and ("| PAGES-BUILD" in log) == expected, (event, payload, log)

    check("workflow_dispatch", True)
    for branch, status, expected in [
        ("main", "success", True), ("main", "failure", False),
        ("main", "cancelled", False), ("other", "success", False),
    ]:
        check("workflow_run", expected, action="completed",
              workflow_run={"head_branch": branch, "conclusion": status})

    def closed(expected, *, merged=True, branch="release-merge/v1.0.0", base="main", repo="pamburus/termframe"):
        check("pull_request", expected, action="closed", pull_request={
            "merged": merged, "base": {"ref": base}, "head": {"ref": branch, "repo": {"full_name": repo}},
        })

    closed(True)
    closed(False, merged=False)
    closed(False, branch="docs")
    closed(False, base="other")
    closed(False, repo="fork/termframe")

print("Pages accepts manual runs, successful releases and merged release PRs only.")
