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

from releaseadvice import LEGACY as QUESTIONS, QUESTIONS as ADVICE, decide, inputs

MODEL = "convaiinnovations/laya"
REVISION = "ed6524f5ce8961e6b8dbd25004fa9b8ac8e80ec5"
MIN_CONFIDENCE = 0.6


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
    local_vars = subprocess.check_output(["git", "rev-parse", "--local-env-vars"], encoding="utf-8")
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
            input=subject, encoding="utf-8", env=env, check=True,
        )
        context = subprocess.check_output(
            ["git-cliff", "--repository", repo, "--config", str(config.resolve()),
             "--offline", "--unreleased", "--context"],
            encoding="utf-8",
            env=env,
        )
    groups = [commit["group"] for release in json.loads(context) for commit in release["commits"]]
    if not groups:
        return None
    group = groups[0]
    if group.startswith("<!-- ") and " -->" in group:
        group = group.split(" -->", 1)[1]
    return group.strip()


def classify(agent, pr, *, retry=False):
    return classify_text(agent, pr["title"] + "\n\n" + (pr["body"] or ""), retry=retry)


def classify_text(agent, text, *, retry):
    result = agent.predict_long(text, QUESTIONS)
    answer = result["answers"]["release_note"]
    confidence = answer["answer_confidence"]
    if answer.get("abstain") or result["usage"]["truncated"] or not 0 <= confidence <= 1:
        return "abstain", confidence
    if confidence < MIN_CONFIDENCE:
        if retry and answer["choice"] in ("new", "change"):
            # Only the opt-in comparison can ask a second, binary question.
            followup = agent.predict_long(text, {
                "new": {"type": "noul", "instructions": "Does this add a new feature rather than modify existing behavior?"}
            })
            vote = followup["answers"]["new"]
            if not vote.get("abstain") and not followup["usage"]["truncated"] and .90 <= vote["noul"] <= 1:
                return "new", vote["noul"]
        return "abstain", confidence
    return answer["choice"], confidence


def experiment(agent, key, passages, group):
    if key == "new" and group == "Changed":
        text, = passages
        choice, _ = classify_text(agent, text, retry=True)
        return {"new": "problem", "change": "acceptable"}.get(choice, "abstain")
    return decide(agent, key, passages)


def snapshot_label(pr, subject, context=None):
    label = f"{subject} at {pr['head']['sha']} (PR updated {pr['updated_at']})"
    if context:
        label += f" against {context['baseline']} at {pr['base']['sha']}"
    # Actions also recognizes legacy commands embedded anywhere in a log line.
    return label.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A").replace("##[", "%23%23[")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("metadata", type=Path)
    parser.add_argument("--experiment", action="store_true", help="Print experimental decisions without annotations")
    args = parser.parse_args()
    data = json.loads(args.metadata.read_text(encoding="utf-8"))
    pr = data["pr"]
    if not data["settings"]["allow_squash_merge"]:
        print("Squash merging is disabled.")
        return
    subject = squash_subject(pr, data["settings"]["squash_merge_commit_title"], data["commits"])
    group = section(Path("cliff.toml"), subject)
    print(f"Default squash release-note section: {group or 'omitted'}", flush=True)
    if not args.experiment:
        if group == "Changed":
            warn_if_new(pr, subject)
        return

    context = data["context"]
    if not context:
        return
    linked = context["linked"]
    questions = inputs(subject, group, pr, context["message"] + "\n" + "\n".join(linked),
                       context["baseline"], context["features"], bool(linked))
    if not questions:
        return

    from laya import Agent

    agent = Agent(MODEL, revision=REVISION, device="cpu")
    snapshot = snapshot_label(pr, subject, context)
    for key, passages in questions.items():
        decision = experiment(agent, key, passages, group)
        print(f"Laya {key}: {decision}")
        if decision == "problem":
            print(f"Evaluation only: {ADVICE[key].advice} Evaluated {snapshot}")


def warn_if_new(pr, subject):
    from laya import Agent

    decision, confidence = classify(Agent(MODEL, revision=REVISION, device="cpu"), pr)
    print(f"Laya classification: {decision} ({confidence:.4f})")
    if decision == "new":
        snapshot = snapshot_label(pr, subject)
        print(f"::warning::Laya identified a new capability under Changed for {snapshot}. "
              "Use a squash subject beginning with feat(scope): or feat: to put "
              "it under Added. Update the PR title or sole commit according to the repository's "
              "squash settings, or edit the subject when merging.")


if __name__ == "__main__":
    main()
