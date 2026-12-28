# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Offline v0.12.0 acceptance replay. Run from the repository root with both tags."""

from collections import Counter
from importlib import import_module
import json
import re
import subprocess

release = import_module("release-notes")
baseline, tag = "v0.11.2", "v0.12.0"
revision = f"{baseline}..{tag}"
tip = release.tag_commit(tag)
context, = json.loads(subprocess.check_output([
    "git-cliff", "--offline", "--context", "--tag-pattern", "^v0[.]11[.]2$", "--tag", tag, revision,
]))
# GitHub identities checked against the online context. No first-time contributors.
for commit in context["commits"]:
    name = commit["author"]["name"]
    commit["github"]["username"] = "pamburus" if name == "Pavel Ivanov" else name

items = list(release.entries(context, revision, tip))
expected = Counter(re.findall(r"\(#(\d+)\)$", release.git("log", "--format=%s", revision), re.M))
assert len(expected) == 96


def replay():
    markdown = release.render(context, items, "pamburus/termframe", baseline, tag)
    # No multi-cause repairs or split headlines in this fixture.
    actual = Counter(n for line in markdown.splitlines() if line.startswith("- ")
                     for n in re.findall(r"#(\d+)", line))
    assert actual == expected, (expected - actual, actual - expected)
    print(markdown)


replay()
# Curated metadata illustrates the new conventions without editing historical commits.
by_pr = {item.pr: item for item in items}
by_pr["878"].commit["message"] = "animated SVG export for asciicast recordings"
by_pr["969"].target = "878"
by_pr["973"].causes = ("878",)
by_pr["974"].causes = ("878",)
by_pr["953"].commit["message"] = "48 new bundled themes"
by_pr["937"].commit.update(group="<!-- 1 -->Changed", message="update the default frame to match macOS 27")
by_pr["1048"].commit["message"] = "duplicate lines after widening the terminal"
for number in ("1012", "1013"):
    by_pr[number].commit.update(group="<!-- 5 -->Other")
    by_pr[number].kind = "refactor"
replay()
