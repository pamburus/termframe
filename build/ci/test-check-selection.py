"""Replay CI conditions locally with yq and act, replacing all runner actions."""

import json
import os
from pathlib import Path
import subprocess
import tempfile


WORKFLOW = Path(__file__).resolve().parents[2] / ".github/workflows/ci.yml"
WITNESSES = {
    "test": {"Run Clippy": "platform", "Lint Markdown": "markdown"},
    "cross-build": {"Build": "cross"},
    "target-build": {"Build": "target"},
    "test-nix": {"Run nix build": "nix"},
    "release-dry-run": {"Prepare release": "release"},
    "coverage": {"Generate code coverage": "coverage"},
}
FULL = {marker for job in WITNESSES.values() for marker in job.values()}
CASES = {
    "documentation": ("pull_request", ["documentation"], 0, 0, False, {"coverage", "markdown"}),
    "maintenance": ("pull_request", ["release-and-security-tooling"], 0, 0, False, FULL - {"nix"}),
    "mixed": ("pull_request", ["documentation", "rust"], 0, 0, False, FULL),
    "unknown": ("pull_request", ["documentation", "other"], 0, 0, False, FULL),
    "checkout-failure": ("pull_request", None, 1, 0, False, FULL),
    "output-then-failure": ("pull_request", ["documentation"], 0, 1, False, FULL),
    "selected-check-failure": ("pull_request", ["rust"], 0, 0, True, FULL),
    "push": ("push", None, 0, 0, False, FULL),
}


def instrument(workflow):
    for name, job in workflow["jobs"].items():
        for step in job["steps"]:
            label = WITNESSES.get(name, {}).get(step.get("name"))
            for key in ("env", "shell", "uses", "with"):
                step.pop(key, None)
            step["run"] = f"echo POLICY:{label}" if label else ":"
            if label == "nix":
                step["run"] += '\nif [ "$FAIL_NIX" = true ]; then exit 1; fi'
    checkout, classify = workflow["jobs"]["classify"]["steps"]
    checkout["run"] = 'exit "$CHECKOUT_STATUS"'
    classify["run"] = (
        'if [ -n "$KINDS" ]; then printf "kinds=%s\\n" "$KINDS" >> "$GITHUB_OUTPUT"; fi\n'
        'exit "$CLASSIFIER_STATUS"'
    )


def main():
    workflow = json.loads(subprocess.check_output(["yq", "-o=json", "explode(.)", WORKFLOW]))
    instrument(workflow)
    platforms = ("ubuntu-26.04", "macos-26", "windows-2025")
    with tempfile.TemporaryDirectory() as directory:
        subprocess.run(["git", "init", "-q", directory], check=True)
        root = Path(directory)
        fixture = root / "witness.yml"
        for name, (event, kinds, checkout, classifier, fail_nix, expected) in CASES.items():
            workflow["env"].update(
                CHECKOUT_STATUS=str(checkout),
                CLASSIFIER_STATUS=str(classifier),
                FAIL_NIX="true" if fail_nix else "false",
                KINDS="" if kinds is None else json.dumps(kinds, separators=(",", ":")),
            )
            fixture.write_text(json.dumps(workflow), encoding="utf-8")
            result = subprocess.run(
                [
                    "act", event, "--workflows", str(fixture),
                    "--container-daemon-socket", "-", "--no-cache-server",
                    "--action-cache-path", str(root / "cache"),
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
            if observed != expected or (result.returncode != 0) != fail_nix:
                raise SystemExit(
                    f"{name}: expected {sorted(expected)}, observed {sorted(observed)}\n{output}"
                )
            print(f"{name}: {', '.join(sorted(observed))}")


if __name__ == "__main__":
    main()
