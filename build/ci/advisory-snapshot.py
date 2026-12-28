# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Capture release context with read-only credentials before loading the model."""

import json
from pathlib import Path
import subprocess
import sys

from releasemetadata import APP, RENOVATE, notes, predict, repository_actor, require


def complete_snapshot(data, repo):
    """Read experimental metadata only after the ordinary check has run."""
    pr = data["pr"]
    settings = data["settings"]
    if not settings["allow_squash_merge"] or pr["commits"] != 1:
        return
    if not data["commits"]:
        path = f"repos/{repo}/pulls/{pr['number']}/commits?per_page=2"
        commits = json.loads(subprocess.check_output(["gh", "api", path]))
        require(len(commits) == 1 and commits[0]["sha"] == pr["head"]["sha"],
                "head", pr["head"]["sha"], "current PR commit")
        data["commits"] = commits
    owner, name = repo.split("/")
    query = """query($owner: String!, $name: String!) {
        repository(owner: $owner, name: $name) {
            squashMergeAllowed squashMergeCommitTitle squashMergeCommitMessage
        }
    }"""
    current = json.loads(subprocess.check_output([
        "gh", "api", "graphql", "-f", "query=" + query, "-f", "owner=" + owner, "-f", "name=" + name,
    ]))["data"]["repository"]
    require(current["squashMergeAllowed"] and current["squashMergeCommitTitle"] == settings["squash_merge_commit_title"],
            "settings", current, "unchanged squash settings")
    settings["squash_merge_commit_message"] = current["squashMergeCommitMessage"]


def prepare(data, repo):
    pr = data["pr"]
    if not data["settings"]["allow_squash_merge"] or pr["commits"] != 1:
        return None
    message = data["commits"][0]["commit"]["message"].rstrip()
    if not message.startswith(("feat", "fix", "change", "perf")):
        return None
    base = pr["base"]["sha"]
    baseline = notes.published_baseline(repo, base)
    require(baseline, "baseline", baseline, "published release on base")
    settings = data["settings"]
    metadata = predict(pr, [message], {
        "squashMergeAllowed": True,
        "squashMergeCommitTitle": settings["squash_merge_commit_title"],
        "squashMergeCommitMessage": settings["squash_merge_commit_message"],
    }, baseline, repository_actor(pr, repo) in (APP, RENOVATE))
    subjects = notes.git("log", "--reverse", "--format=%s", f"{notes.tag_commit(baseline)}..{base}").splitlines()
    links = metadata.causes or ((metadata.target,) if metadata.target else ())
    linked = [s for s in subjects if notes.number(s) in links]
    require(len(linked) == len(links), "linked PRs", links, "merged since baseline")
    features = [s for s in subjects if s.startswith(("feat:", "feat(", "feat!"))]
    return dict(baseline=baseline, linked=linked, features=features, message=message)


if __name__ == "__main__":
    path = Path(sys.argv[1])
    data = json.loads(path.read_text(encoding="utf-8"))
    try:
        complete_snapshot(data, sys.argv[2])
        data["context"] = prepare(data, sys.argv[2])
    except ValueError:
        print("Skipping semantic advice. Check the release metadata job.")
        data["context"] = None
    path.write_text(json.dumps(data), encoding="utf-8")
