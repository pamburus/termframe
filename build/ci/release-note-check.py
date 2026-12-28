# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["laya==0.6.0", "torch==2.9.1+cpu", "transformers==5.27.1"]
# [[tool.uv.index]]
# url = "https://download.pytorch.org/whl/cpu"
# ///
"""Predict the release-note section for a pull request's default squash subject."""

import argparse
import json
import os
import subprocess
import tempfile
from pathlib import Path

MODEL = "convaiinnovations/laya"
REVISION = "ed6524f5ce8961e6b8dbd25004fa9b8ac8e80ec5"
MIN_CONFIDENCE = 0.6
QUESTIONS = {
    "release_note": {
        "type": "choice",
        "instructions": "Classify the user-facing change described by this pull request.",
        "criteria": {
            "new": "Introduces a distinct capability users did not have before.",
            "change": "Improves, fixes, or adjusts an existing capability.",
            "unclear": "Insufficient evidence or internal maintenance only.",
        },
    }
}


def squash_subject(pr, settings, commits):
    title = pr["title"]
    if settings == "PR_TITLE":
        pass
    elif settings == "COMMIT_OR_PR_TITLE":
        if pr["commits"] == 1:
            message = commits[0]["commit"]["message"]
            subject_lines = []
            for line in message.strip().splitlines():
                line = line.strip()
                if not line:
                    break
                subject_lines.append(line)
            title = " ".join(subject_lines)
        elif pr["commits"] < 1:
            raise ValueError("Pull request has no commits")
    else:
        raise ValueError("Unsupported squash title setting")
    return f"{title} (#{pr['number']})"


def section(config, subject):
    # Use real commits so cliff applies the same preprocessors and parsers as release CI.
    local_vars = subprocess.check_output(["git", "rev-parse", "--local-env-vars"], text=True)
    env = os.environ.copy()
    for name in local_vars.splitlines():
        env.pop(name, None)
    with tempfile.TemporaryDirectory() as repo:
        subprocess.run(["git", "init", "--quiet", repo], env=env, check=True)
        subprocess.run(
            ["git", "-C", repo, "-c", "user.name=Release Notes",
             "-c", "user.email=release-notes@example.invalid",
             "-c", "core.hooksPath=/dev/null", "commit", "--quiet",
             "--no-gpg-sign", "--allow-empty", "--cleanup=verbatim", "-F", "-"],
            input=subject, text=True, env=env, check=True,
        )
        context = subprocess.check_output(
            ["git-cliff", "--repository", repo, "--config", str(config.resolve()),
             "--offline", "--unreleased", "--context"],
            text=True,
            env=env,
        )
    groups = [commit["group"] for release in json.loads(context) for commit in release["commits"]]
    if not groups:
        return None
    group = groups[0]
    if group.startswith("<!-- ") and " -->" in group:
        group = group.split(" -->", 1)[1]
    return group.strip()


def classify(agent, pr):
    body = pr["body"] or ""
    result = agent.predict_long(f"{pr['title']}\n\n{body}", QUESTIONS)
    answer = result["answers"]["release_note"]
    confidence = answer["answer_confidence"]
    if (answer.get("abstain") or result["usage"]["truncated"]
            or not MIN_CONFIDENCE <= confidence <= 1):
        return "abstain", confidence
    return answer["choice"], confidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("metadata", type=Path)
    args = parser.parse_args()
    data = json.loads(args.metadata.read_text())
    pr = data["pr"]
    if not data["settings"]["allow_squash_merge"]:
        print("Squash merging is disabled.")
        return
    subject = squash_subject(pr, data["settings"]["squash_merge_commit_title"], data["commits"])
    group = section(Path("cliff.toml"), subject)
    print(f"Default squash release-note section: {group or 'omitted'}", flush=True)
    if group != "Changed":
        return

    from laya import Agent

    decision, confidence = classify(Agent(MODEL, revision=REVISION, device="cpu"), pr)
    print(f"Laya classification: {decision} ({confidence:.4f})")
    if decision == "new":
        # Escape GitHub workflow-command data before including PR metadata.
        snapshot = f"{subject} at {pr['head']['sha']} (PR updated {pr['updated_at']})"
        snapshot = snapshot.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
        print(f"::warning::Laya identified a new capability under Changed for {snapshot}. "
              "Use a squash subject beginning with feat(scope): or feat: to put "
              "it under Added. Update the PR title or sole commit according to the repository's "
              "squash settings, or edit the subject when merging.")


if __name__ == "__main__":
    main()
