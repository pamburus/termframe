#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Lists the bundled themes that a change adds, updates or deletes.

`level` prints the level of the change for `just bump`: `minor` when themes are deleted, otherwise `patch`. Themes
follow no compatibility guarantees, see CONTRIBUTING.md, but a deleted theme still leads to a new minor version.

`summary` prints a Markdown pull request body with a list of themes for each kind of change, each linked to its file
in the pull request diff.
"""

import argparse
import subprocess
from dataclasses import dataclass, field
from hashlib import sha256
from pathlib import PurePosixPath

THEMES_DIR = "assets/themes"
UPSTREAM = "https://github.com/mbadolato/iTerm2-Color-Schemes"
# GitHub refuses pull request bodies longer than 65536 characters; keep some room for other tools' additions.
BODY_LIMIT = 60000


@dataclass
class Changes:
    """Theme names by kind of change, each list sorted."""

    added: list[str] = field(default_factory=list)
    updated: list[str] = field(default_factory=list)
    deleted: list[str] = field(default_factory=list)


def git(*args: str) -> str:
    """Run git and return its output."""
    return subprocess.run(["git", *args], check=True, stdout=subprocess.PIPE).stdout.decode("utf-8")


def theme_changes(*revisions: str) -> Changes:
    """Return the themes changed between two revisions, or between a revision and the working tree."""
    # `-z` keeps non-ASCII file names unquoted.
    fields = git("diff", "-z", "--name-status", "--no-renames", *revisions, "--", THEMES_DIR).split("\0")
    changes = Changes()
    groups = {"A": changes.added, "M": changes.updated, "D": changes.deleted}
    for status, path in zip(fields[0::2], fields[1::2], strict=False):
        path = PurePosixPath(path)
        if path.parent == PurePosixPath(THEMES_DIR) and path.suffix == ".toml" and status in groups:
            groups[status].append(path.stem)
    for group in groups.values():
        group.sort(key=str.casefold)
    return changes


def subject(changes: Changes) -> str:
    """Describe the same sets as the PR summary."""
    parts = []
    for label, names in (("new", changes.added), ("updated", changes.updated), ("removed", changes.deleted)):
        if names:
            parts.append(f"{len(names)} {label}")
    if not parts:
        return "change(themes): update bundled theme aliases"
    if changes.added:
        noun = "theme" if sum(map(len, (changes.added, changes.updated, changes.deleted))) == 1 else "themes"
        return f"feat(themes): {', '.join(parts)} {noun}"
    actions = [f"{verb} {len(names)}" for verb, names in (("update", changes.updated), ("remove", changes.deleted)) if names]
    noun = "theme" if len(changes.updated) + len(changes.deleted) == 1 else "themes"
    return f"change(themes): {' and '.join(actions)} {noun}"


def level(changes: Changes) -> str:
    """Return the level of the change for `just bump`."""
    return "minor" if changes.deleted else "patch"


def theme_url(diff_url: str, name: str) -> str:
    """Return the URL of a theme file in the pull request diff."""
    path = f"{THEMES_DIR}/{name}.toml"
    return f"{diff_url}#diff-{sha256(path.encode('utf-8')).hexdigest()}"


def render(changes: Changes, diff_url: str, limit: int) -> str:
    """Render the pull request body, limiting the themes in each list."""
    lines = [
        f"Updates the bundled themes to the latest versions from [iTerm2-Color-Schemes]({UPSTREAM}).",
        "",
        f"[View the full pull request diff]({diff_url}).",
    ]
    if level(changes) == "minor":
        lines += ["", "Some themes were deleted upstream, so this update bumps the minor version."]
    for title, names in [
        ("Added", changes.added),
        ("Updated", changes.updated),
        ("Deleted", changes.deleted),
    ]:
        lines += ["", f"### {title} ({len(names)})", ""]
        shown = names[:limit]
        for name in shown:
            lines.append(f"* [{name}]({theme_url(diff_url, name)})")
        if len(shown) < len(names):
            lines.append(f"* … and {len(names) - len(shown)} more")
        if not names:
            lines.append("None.")
    return "\n".join(lines) + "\n"


def summary(changes: Changes, repo: str, pr_number: int) -> str:
    """Render the largest per-group list limit that fits the pull request body."""
    diff_url = f"https://github.com/{repo}/pull/{pr_number}/changes"
    longest = max(len(changes.added), len(changes.updated), len(changes.deleted))
    body = render(changes, diff_url, longest)
    if len(body) <= BODY_LIMIT:
        return body

    # Each additional entry costs more than it can save in the omission notice.
    low, high = 0, longest - 1
    while low < high:
        middle = (low + high + 1) // 2
        if len(render(changes, diff_url, middle)) <= BODY_LIMIT:
            low = middle
        else:
            high = middle - 1
    return render(changes, diff_url, low)


def main() -> None:
    """Print the level of the change or the pull request body."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    level_parser = commands.add_parser("level", help="print the level of the change for `just bump`")
    level_parser.add_argument("--base", required=True, help="revision to compare the working tree with")
    commands.add_parser("subject").add_argument("--base", required=True)
    summary_parser = commands.add_parser("summary", help="print the pull request body")
    summary_parser.add_argument("--base", required=True, help="revision before the change")
    summary_parser.add_argument("--head", required=True, help="revision after the change")
    summary_parser.add_argument("--repo", required=True, help="GitHub repository as OWNER/NAME")
    summary_parser.add_argument("--pr-number", required=True, type=int, help="GitHub pull request number")
    args = parser.parse_args()

    if args.command == "subject":
        print(subject(theme_changes(args.base)))
    elif args.command == "level":
        print(level(theme_changes(args.base)))
    else:
        base = git("rev-parse", "--verify", f"{args.base}^{{commit}}").strip()
        head = git("rev-parse", "--verify", f"{args.head}^{{commit}}").strip()
        print(summary(theme_changes(base, head), args.repo, args.pr_number), end="")


if __name__ == "__main__":
    main()
