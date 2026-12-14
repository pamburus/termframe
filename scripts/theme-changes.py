#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Lists the bundled themes that a change adds, updates or deletes.

`level` prints the level of the change for `just bump`: `minor` when themes are deleted, otherwise `patch`. Themes
follow no compatibility guarantees, see CONTRIBUTING.md, but a deleted theme still leads to a new minor version.

`summary` prints a Markdown pull request body with a list of themes for each kind of change, each linked to its file:
added and updated themes at the head revision, deleted ones at the base revision.
"""

import argparse
import subprocess
from dataclasses import dataclass, field
from pathlib import PurePosixPath
from urllib.parse import quote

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
    return subprocess.run(["git", *args], check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout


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


def level(changes: Changes) -> str:
    """Return the level of the change for `just bump`."""
    return "minor" if changes.deleted else "patch"


def theme_url(repo: str, revision: str, name: str) -> str:
    """Return the URL of a theme file at a revision."""
    return f"https://github.com/{repo}/blob/{revision}/{quote(f'{THEMES_DIR}/{name}.toml')}"


def render(changes: Changes, repo: str | None, base: str, head: str, limit: int | None) -> str:
    """Render the pull request body.

    With `repo`, each theme links to its file: added and updated ones at head, deleted ones at base. With `limit`, each
    list shows at most that many themes.
    """
    lines = [f"Updates the bundled themes to the latest versions from [iTerm2-Color-Schemes]({UPSTREAM})."]
    if level(changes) == "minor":
        lines += ["", "Some themes were deleted upstream, so this update bumps the minor version."]
    for title, names, revision in [
        ("Added", changes.added, head),
        ("Updated", changes.updated, head),
        ("Deleted", changes.deleted, base),
    ]:
        lines += ["", f"### {title} ({len(names)})", ""]
        shown = names if limit is None else names[:limit]
        for name in shown:
            lines.append(f"* [{name}]({theme_url(repo, revision, name)})" if repo else f"* {name}")
        if len(shown) < len(names):
            lines.append(f"* … and {len(names) - len(shown)} more")
        if not names:
            lines.append("None.")
    return "\n".join(lines) + "\n"


def summary(changes: Changes, repo: str, base: str, head: str) -> str:
    """Render the pull request body, dropping links and then shortening the lists until it fits GitHub's limit."""
    body = render(changes, repo, base, head, None)
    if len(body) <= BODY_LIMIT:
        return body
    longest = max(len(changes.added), len(changes.updated), len(changes.deleted))
    for limit in [None, *range(longest - 1, -1, -1)]:
        body = render(changes, None, base, head, limit)
        if len(body) <= BODY_LIMIT:
            return body
    return body


def main() -> None:
    """Print the level of the change or the pull request body."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    level_parser = commands.add_parser("level", help="print the level of the change for `just bump`")
    level_parser.add_argument("--base", required=True, help="revision to compare the working tree with")
    summary_parser = commands.add_parser("summary", help="print the pull request body")
    summary_parser.add_argument("--base", required=True, help="revision before the change")
    summary_parser.add_argument("--head", required=True, help="revision after the change")
    summary_parser.add_argument("--repo", required=True, help="GitHub repository as OWNER/NAME")
    args = parser.parse_args()

    if args.command == "level":
        print(level(theme_changes(args.base)))
    else:
        base = git("rev-parse", "--verify", f"{args.base}^{{commit}}").strip()
        head = git("rev-parse", "--verify", f"{args.head}^{{commit}}").strip()
        print(summary(theme_changes(base, head), args.repo, base, head), end="")


if __name__ == "__main__":
    main()
