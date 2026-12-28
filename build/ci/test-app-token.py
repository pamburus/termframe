# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Replay app-token PR conditions locally with yq and act, without credentials."""

import json
import os
from pathlib import Path
import subprocess
import tempfile

WORKFLOW = Path(__file__).resolve().parents[2] / ".github/workflows/app-token.yml"


def main():
    workflow = json.loads(subprocess.check_output(["yq", "-o=json", ".", WORKFLOW]))
    trigger = workflow["on"]["pull_request"]
    assert set(trigger["types"]) == {"opened", "synchronize", "reopened", "edited"}
    assert trigger["branches"] == ["main", "release/**"] and "paths" not in trigger
    detect = workflow["jobs"]["detect"]
    token = workflow["jobs"]["app-token"]
    guard, generate, probe = token["steps"]
    assert generate["id"] == "generate-token"
    token["steps"] = [dict(guard, run="echo guarded\n" + guard["run"]),
                      {"run": "echo generated", "if": generate.get("if", "success()")}]
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
        env.update(XDG_CACHE_HOME=directory, NO_COLOR="1")
        subprocess.run(["git", "init", "-q"], cwd=root, env=env, check=True)
        subprocess.run(["git", "remote", "add", "origin", "https://github.com/test/repo.git"], cwd=root, env=env, check=True)
        fixture = root / "workflow.yml"
        event = root / "event.json"
        for case, output, expected in [
            ("retarget", "true", "generated"),
            ("unrelated", "false", "skip"),
            ("fork", "true", "skip"),
            ("failure", "error", "guarded"),
            ("missing", "", "guarded"),
        ]:
            repo = "fork/repo" if case == "fork" else "test/repo"
            event.write_text(json.dumps({
                "action": "edited" if case == "retarget" else "opened",
                "pull_request": {"base": {"ref": "main"}, "head": {"repo": {"full_name": repo}}},
            }))
            command = 'echo "changed=' + output + '" >> "$GITHUB_OUTPUT"' if output else ":"
            detect["steps"] = [{"id": "paths", "run": "exit 1" if output == "error" else command}]
            fixture.write_text(json.dumps(workflow))
            result = subprocess.run([
                "act", "pull_request", "-W", str(fixture), "-e", str(event),
                "--container-daemon-socket", "-", "--no-cache-server",
                "--platform", f"{token['runs-on']}=-self-hosted",
            ], cwd=root, env=env,
                capture_output=True, text=True, timeout=60)
            log = result.stdout + result.stderr
            markers = [name for name in ("generated", "guarded") if f"| {name}" in log]
            if markers != ([] if expected == "skip" else [expected]) or result.returncode != int(expected == "guarded"):
                raise AssertionError(f"{case}: {log}")
            print(case, expected)


if __name__ == "__main__":
    main()
