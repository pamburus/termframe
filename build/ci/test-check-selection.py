# /// script
# requires-python = ">=3.12"
# dependencies = ["ruamel.yaml==0.18.16"]
# ///
"""Replay CI conditions locally with act, replacing all runner actions."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from ruamel.yaml import YAML


if not __debug__:
    raise SystemExit("Run the CI replay with Python assertions enabled.")

WORKFLOW = Path(__file__).resolve().parents[2] / ".github/workflows/ci.yml"
WITNESSES = {
    "test": {"Run Clippy": "platform:${{ matrix.platform }}", "Lint Markdown": "markdown"},
    "cross-build": {"Build": "cross"},
    "target-build": {"Build": "target"},
    "test-nix": {"Run nix build": "nix"},
    "release-dry-run": {"Prepare release": "release"},
    "coverage": {"Generate code coverage": "coverage"},
}
PLATFORMS = ("linux", "macos", "windows")
PLATFORM_MARKER = WITNESSES["test"]["Run Clippy"]
PLATFORM_CHECKS = {f"platform:{platform}" for platform in PLATFORMS}
FULL = {marker for job in WITNESSES.values() for marker in job.values()} - {PLATFORM_MARKER} | PLATFORM_CHECKS
CASES = {
    "documentation": ("pull_request", ["documentation"], 0, 0, False, {"coverage", "markdown"}),
    "maintenance": ("pull_request", ["release-and-security-tooling"], 0, 0, False, FULL - {"nix"}),
    "mixed": ("pull_request", ["documentation", "rust"], 0, 0, False, FULL),
    "unknown": ("pull_request", ["documentation", "other"], 0, 0, False, FULL),
    "checkout-failure": ("pull_request", None, 1, 0, False, FULL),
    "classifier-run-failure": ("pull_request", None, 0, 1, False, FULL),
    "output-then-failure": ("pull_request", ["documentation"], 0, 1, False, FULL),
    "pin-output-then-failure": ("pull_request", ["action-pins"], 0, 1, False, FULL),
    "selected-check-failure": ("pull_request", ["rust"], 0, 0, True, FULL),
    "classifier-pin-setup-failure": ("pull_request", ["action-pins"], 0, 0, False, FULL),
    "classifier-pin-initialization-failure": ("pull_request", ["action-pins"], 0, 0, False, FULL),
    "classifier-job-timeout": ("pull_request", None, 0, 0, False, FULL),
    "pin-test": ("pull_request", ["action-pins"], 0, 0, False, PLATFORM_CHECKS | {"markdown", "coverage"}),
    "pin-shared": ("pull_request", ["action-pins"], 0, 0, False, {"cross", "target", "release", "markdown", "coverage"}),
    "pin-nix": ("pull_request", ["action-pins"], 0, 0, False, {"nix", "markdown", "coverage"}),
    "pin-unrelated": ("pull_request", ["action-pins"], 0, 0, False, {"markdown", "coverage"}),
    "pin-classifier": ("pull_request", ["action-pins"], 0, 0, False, FULL),
    "pin-missing-output": ("pull_request", ["action-pins"], 0, 0, False, FULL),
    "push": ("push", None, 0, 0, False, FULL),
}

PREREQUISITE_FAILURES = {
    "checkout-failure", "classifier-pin-setup-failure",
    "classifier-pin-initialization-failure", "classifier-job-timeout",
}
PIN_JOBS = {
    "pin-output-then-failure": ["test"],
    "pin-shared": ["cross-build", "release-dry-run", "target-build"],
    "pin-nix": ["test-nix"],
    "pin-unrelated": [],
    "pin-classifier": ["classify"],
}


def instrument(workflow):
    workflow["defaults"]["run"]["shell"] = 'python "{0}"'
    for name, job in workflow["jobs"].items():
        for step in job["steps"]:
            label = WITNESSES.get(name, {}).get(step.get("name"))
            for key in ("env", "shell", "uses", "with"):
                step.pop(key, None)
            if step.get("name") == "Check classifier setup":
                assert step["run"] == "exit 1"
                step["run"] = "print('PREREQUISITE-FAILURE:${{ matrix.platform }}')\nraise SystemExit(1)"
            else:
                step["run"] = f"print('POLICY:{label}')" if label else "pass"
            if label == "nix":
                step["run"] += '\nimport os\nif os.environ["FAIL_NIX"] == "true": raise SystemExit(1)'
    platform_test = workflow["jobs"]["test"]
    platform_test["steps"].append({
        "name": "Record matrix completion",
        "if": "!cancelled()",
        "env": {"REPLAY_FAIL_FAST": platform_test["strategy"].get("fail-fast", True)},
        "run": 'import os; print("MATRIX:${{ matrix.platform }}:" + os.environ["REPLAY_FAIL_FAST"])',
    })
    steps = workflow["jobs"]["classify"]["steps"]
    checkout, setup, classify = steps
    steps.insert(0, {
        "name": "Simulate classifier initialization failure",
        "if": "env.FAIL_INITIALIZATION == 'true'",
        "run": "raise SystemExit(1)",
    })
    checkout["run"] = 'import os; raise SystemExit(int(os.environ["CHECKOUT_STATUS"]))'
    setup["run"] = 'import os; raise SystemExit(int(os.environ["SETUP_STATUS"]))'
    classify["run"] = """
import os
with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
    for key in ("KINDS", "PIN_JOBS"):
        if value := os.environ[key]:
            print(key.lower(), value, sep="=", file=output)
raise SystemExit(int(os.environ["CLASSIFIER_STATUS"]))
"""


def pin_event(root):
    def git(*args):
        return subprocess.check_output(
            ["git", "-c", "user.name=CI fixture", "-c", "user.email=ci@example.invalid",
             "-c", "commit.gpgsign=false", *args], cwd=root, text=True,
        ).strip()

    scripts = root / "build/ci"
    scripts.mkdir(parents=True)
    for name in ("classify-pr.py", "pins.py"):
        shutil.copy2(Path(__file__).with_name(name), scripts / name)
    workflow = root / ".github/workflows/ci.yml"
    workflow.parent.mkdir(parents=True)
    workflow.write_text(f"jobs: {{test: {{steps: [{{uses: actions/cache@{'a' * 40}}}]}}}}\n")
    git("add", ".")
    git("commit", "-qm", "Base")
    base = git("rev-parse", "HEAD")
    workflow.write_text(workflow.read_text().replace("a" * 40, "b" * 40))
    git("commit", "-qam", "Update action pin")
    head = git("rev-parse", "HEAD")
    tree = git("rev-parse", "HEAD^{tree}")
    merge = git("commit-tree", tree, "-p", base, "-p", head, "-m", "Synthetic PR merge")
    git("checkout", "--detach", "-q", merge)
    event = root / "event.json"
    event.write_text(json.dumps({
        "pull_request": {
            "base": {"sha": base, "ref": "main"},
            "head": {"sha": head, "ref": "pin-fixture"},
            "merge_commit_sha": merge,
        },
    }))
    return event


def main():
    # Protect direct fixture invocations as well as the public replay recipe.
    for key in list(os.environ):
        if key.startswith("GIT_"):
            del os.environ[key]
    workflow = YAML(typ="safe").load(WORKFLOW)
    real_classifier = dict(workflow["jobs"]["classify"]["steps"][-1])
    instrument(workflow)
    steps = workflow["jobs"]["classify"]["steps"]
    mock_classifier = steps[-1]
    checkout_step = steps[1]
    mock_checkout = checkout_step["run"]
    real_checkout = """
import os, subprocess
for args in (["init", "-q"], ["fetch", "-q", "--no-tags", os.environ["FIXTURE_ROOT"], "HEAD"],
             ["checkout", "-q", "--detach", "FETCH_HEAD"]):
    subprocess.run(["git", *args], check=True)
"""
    assert real_classifier["run"].strip() == 'uv run --script build/ci/classify-pr.py "$BASE" "$HEAD" "$MERGE" >> "$GITHUB_OUTPUT"'
    real_classifier["run"] = """
import os, subprocess
with open(os.environ["GITHUB_OUTPUT"], "ab") as output:
    subprocess.run(["uv", "run", "--script", "build/ci/classify-pr.py",
                    *(os.environ[key] for key in ("BASE", "HEAD", "MERGE"))], stdout=output, check=True)
"""
    platforms = ("ubuntu-26.04", "macos-26", "windows-2025")
    with tempfile.TemporaryDirectory() as directory:
        subprocess.run(["git", "init", "-q", directory], check=True)
        root = Path(directory)
        fixture = root / "witness.yml"
        event_path = pin_event(root)
        for name, (event, kinds, checkout, classifier, fail_nix, expected) in CASES.items():
            use_real_classifier = name == "pin-test"
            steps[-1] = real_classifier if use_real_classifier else mock_classifier
            checkout_step["run"] = real_checkout if use_real_classifier else mock_checkout
            workflow["env"].update(
                FIXTURE_ROOT=str(root),
                CHECKOUT_STATUS=str(checkout),
                CLASSIFIER_STATUS=str(classifier),
                SETUP_STATUS="1" if name == "classifier-pin-setup-failure" else "0",
                FAIL_INITIALIZATION="true" if name == "classifier-pin-initialization-failure" else "false",
                PIN_JOBS=json.dumps(PIN_JOBS[name]) if name in PIN_JOBS else "",
                FAIL_NIX="true" if fail_nix else "false",
                KINDS="" if kinds is None else json.dumps(kinds, separators=(",", ":")),
            )
            replay = json.dumps(workflow)
            if name == "classifier-job-timeout":
                # Supply the job result GitHub exposes after a timeout while
                # leaving the rest of the workflow running.
                replay = replay.replace("needs.classify.result", "'cancelled'")
            fixture.write_text(replay, encoding="utf-8")
            result = subprocess.run(
                [
                    os.environ.get("TERMFRAME_ACT", "act"), event, "--workflows", str(fixture),
                    "--container-daemon-socket", "-", "--no-cache-server",
                    "--action-cache-path", str(root / "cache"),
                    *(["--eventpath", str(event_path)] if use_real_classifier else []),
                    *[f"--platform={platform}=-self-hosted" for platform in platforms],
                ],
                cwd=root,
                env={**os.environ, "XDG_CACHE_HOME": str(root / "cache"), "NO_COLOR": "1"},
                capture_output=True,
                text=True,
                timeout=60,
            )
            output = result.stdout + result.stderr
            observed = {
                line.split("| POLICY:", 1)[1].strip()
                for line in output.splitlines()
                if "| POLICY:" in line
            }
            failed_prerequisites = {
                line.split("| PREREQUISITE-FAILURE:", 1)[1].strip()
                for line in output.splitlines()
                if "| PREREQUISITE-FAILURE:" in line
            }
            expected_prerequisites = {"linux"} if name in PREREQUISITE_FAILURES else set()
            fail_fast = "false" if expected_prerequisites else "true"
            completed = {
                line.split("| MATRIX:", 1)[1].strip()
                for line in output.splitlines()
                if "| MATRIX:" in line
            }
            expected_completion = {f"{platform}:{fail_fast}" for platform in PLATFORMS}
            expected_failure = fail_nix or bool(expected_prerequisites)
            if (
                observed != expected
                or failed_prerequisites != expected_prerequisites
                or completed != expected_completion
                or (result.returncode != 0) != expected_failure
            ):
                raise SystemExit(
                    f"{name}: expected {sorted(expected)}, observed {sorted(observed)}\n"
                    f"Expected prerequisite failures on {sorted(expected_prerequisites)}, "
                    f"observed {sorted(failed_prerequisites)}\n"
                    f"Expected matrix results {sorted(expected_completion)}, "
                    f"observed {sorted(completed)}\n{output}"
                )
            verdict = 'failure' if expected_failure else 'success'
            print(f"{name}: {', '.join(sorted(observed))} ({verdict})")


if __name__ == "__main__":
    main()
