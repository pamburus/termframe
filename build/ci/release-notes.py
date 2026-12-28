# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Fold repairs into the git-cliff context, retaining Git identities until grouping."""

from __future__ import annotations

from collections import defaultdict
from dataclasses import dataclass
import json
import os
import re
import subprocess
import sys


def git(*args):
    return subprocess.check_output(["git", *args], encoding="utf-8")


def number(subject):
    match = re.search(r" \(#([0-9]+)\)$", subject)
    return match[1] if match else None


def history(revision):
    rows = {}
    for record in git("log", "--encoding=UTF-8", "--no-show-signature", "-z", "--format=%H%n%P%n%B", revision).split("\0"):
        if record:
            sha, parents, message = record.split("\n", 2)
            rows[sha] = (parents.split(), message.rstrip())
    return rows


def ownership(rows, tip):
    # Visit side branches in landing order. Reserve the first-parent spine
    # first so a sync merge cannot claim commits already on the target.
    owners = {}
    pending = [(tip, (None, None))]
    while pending:
        sha, enclosing = pending.pop()
        while sha in rows and sha not in owners:
            parents, message = rows[sha]
            subject = message.split("\n", 1)[0]
            pr = number(subject)
            if len(parents) > 1:
                merge = re.match(r"Merge pull request #([0-9]+)\b", subject)
                pr = merge[1] if merge else pr
            # Several commits can share one landing. Separate landings
            # claiming the same number are ambiguous historical metadata.
            owner = (pr, sha) if pr and pr != enclosing[0] else enclosing
            pending.extend((side, owner) for side in parents[1:])
            owners[sha] = owner
            if not parents:
                break
            sha = parents[0]
    return owners


def causes(message):
    """Only the final unquoted trailer paragraph can declare edges."""
    blocks = re.split(r"\n(?:[ \t]*\n)+", message.rstrip())
    if len(blocks) < 2:
        return ()
    fence = None
    for line in "\n".join(blocks[:-1]).splitlines():
        if fence and re.fullmatch(r" {0,3}" + fence[0] + "{" + str(len(fence)) + r",}\s*", line):
            fence = None
        elif not fence and (match := re.match(r" {0,3}(`{3,}|~{3,})", line)):
            fence = match[1]
    if fence:
        return ()
    lines = blocks[-1].splitlines()
    if not lines or not lines[0] or lines[0][0].isspace():
        return ()
    regression = re.compile(r"regressed-by\s*[:#]", re.IGNORECASE)
    if not all(regression.match(line) or re.match(r"^(?:[\w-]+|BREAKING CHANGE):|^[ \t]", line)
               for line in lines):
        return ()
    result = {}
    for index, line in enumerate(lines):
        if regression.match(line):
            match = re.fullmatch(r"Regressed-by: #([1-9][0-9]*)", line)
            if not match or (index + 1 < len(lines) and lines[index + 1][0].isspace()):
                raise ValueError(f"invalid trailer {line!r}")
            result[match[1]] = None
    return tuple(result)


@dataclass
class Entry:
    commit: dict
    pr: str | None
    landing: str | None
    author: str
    fix: bool
    causes: tuple
    order: int


def landing_order(rows, tip):
    """Visit the target history before each incoming branch, including nested merges."""
    pending = [(tip, False)]
    order = {}
    while pending:
        sha, expanded = pending.pop()
        if sha not in rows or sha in order:
            continue
        if expanded:
            order[sha] = len(order)
        else:
            pending.append((sha, True))
            parents, _ = rows[sha]
            pending.extend((parent, False) for parent in reversed(parents))
    return order


def entries(context, revision, tip):
    rows = history(revision)
    owners = ownership(rows, tip)
    order = landing_order(rows, tip)
    for commit in context["commits"]:
        sha = commit["id"]
        parents, raw = rows[sha]
        try:
            links = causes(raw)
        except ValueError as error:
            print(f"{sha}: {error}", file=sys.stderr)
            links = ()
        if len(parents) > 1:
            if links:
                print(f"{sha}: ignored Regressed-by on merge, put trailers on individual repairs", file=sys.stderr)
            continue
        author = (commit["github"]["username"] or "").removesuffix("[bot]")
        yield Entry(commit, *owners[sha], author, bool(re.match(r"fix(?:\([^)]*\))?!?:", raw)), links, order[sha])


def associations(items):
    """Return visible entry indices and their transitive repair credits."""
    sources = defaultdict(list)
    for i, item in enumerate(items):
        if item.pr:
            sources[item.pr].append(i)
    repairs = defaultdict(list)
    visible = set()
    for i, item in enumerate(items):
        if item.causes and not item.pr:
            print(f"{item.commit['id']}: repair has no PR number", file=sys.stderr)
        if not item.fix or not item.causes or not item.pr:
            visible.add(i)
        for cause in item.causes:
            origins = sources[cause]
            if cause == item.pr or len({items[j].landing for j in origins}) != 1:
                print(f"{item.commit['id']}: outside range, missing, ambiguous or self reference #{cause}",
                      file=sys.stderr)
                visible.add(i)
            elif item.pr:
                for origin in origins:
                    repairs[origin].append(i)

    for siblings in repairs.values():
        siblings.sort(key=lambda index: items[index].order)

    def reachable(root):
        seen = {root}
        queue = [root]
        for index in queue:
            for repair in repairs.get(index, ()):
                if repair not in seen:
                    seen.add(repair)
                    queue.append(repair)
        return queue

    for i in repairs:
        if any(i in reachable(child) for child in repairs[i]):
            print(f"cyclic regression involving #{items[i].pr}", file=sys.stderr)
            visible.add(i)
    return {i: reachable(i) for i in sorted(visible)}


def folded_commits(items, links):
    groups = defaultdict(list)
    for i in links:
        groups[items[i].commit["group"]].append(i)
    for group in sorted(groups):
        buckets = defaultdict(list)
        for i in groups[group]:
            commit = items[i].commit
            title = commit["message"].split("\n")[0].strip()
            bump = re.fullmatch(r"bump (.+) from (.+) to (.+)", title)
            if bump and group.endswith("Dependencies"):
                key = ("bump", bump[1])
            else:
                key = ("title", title, "" if commit["scope"] and items[i].pr else commit["id"])
            buckets[key].append((i, bump))

        def bucket_order(key):
            first = items[buckets[key][0][0]]
            return (0, key[1]) if first.commit["scope"] else (1, first.order)

        for key in sorted(buckets, key=bucket_order):
            roots = buckets[key]
            title = key[1]
            if key[0] == "bump":
                roots.sort(key=lambda pair: items[pair[0]].order)
                start, end = roots[0][1][2], roots[-1][1][3]
                title = "bump " + title + (f" from {start} to {end}" if start != end else "")
            title = re.sub(r"\.z(\d{8})", lambda m: "." + str(int(m[1])), title)
            credits = [items[j] for i, _ in roots for j in links[i]]
            yield {
                **items[roots[0][0]].commit,
                "extra": {
                    "title": title,
                    "authors": list(dict.fromkeys(item.author for item in credits if item.author)),
                    "prs": list(dict.fromkeys(item.pr for item in credits if item.pr)),
                },
            }


def render(context, items, repo, baseline, tag):
    contributors = [c for c in context["github"]["contributors"] if c["username"]]
    folded = {
        **context,
        "github": {**context["github"], "contributors": contributors},
        "version": tag,
        "extra": {"repo": repo, "baseline": baseline},
        "commits": list(folded_commits(items, associations(items))),
    }
    return subprocess.check_output(
        ["git-cliff", "--offline", "--from-context", "-"],
        input=json.dumps([folded]).encode(),
    ).decode().strip()


def published_baseline(repo, tip):
    merged = set(git("tag", "-l", "v*.*.*", "--merged", tip).splitlines())
    pages = json.loads(subprocess.check_output([
        "gh", "api", "--paginate", "--slurp", f"repos/{repo}/releases?per_page=100",
    ]))
    if not pages:
        raise ValueError("Missing release list")
    eligible = (release for page in pages for release in page
                if not release["draft"] and release["published_at"] and release["tag_name"] in merged)
    latest = max(eligible, key=lambda release: release["published_at"], default=None)
    return latest["tag_name"] if latest else ""


def tag_commit(name):
    ref = f"refs/tags/{name}"
    try:
        git("check-ref-format", ref)
        return git("rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}").strip()
    except subprocess.CalledProcessError:
        sys.exit(f"Expected two existing tags in FROM..TO, invalid tag {name!r}")


def main(baseline, tag):
    if ".." in baseline:
        baseline, tag = baseline.split("..", 1)
        start = tag_commit(baseline)
        tip = tag_commit(tag)
        revision = f"{start}..{tip}"
    else:
        tip = git("rev-parse", "HEAD").strip()
        if baseline == "auto":
            baseline = published_baseline(os.environ["GITHUB_REPO"], tip)
        revision = f"{baseline}..{tip}" if baseline else tip
    pattern = "^" + re.escape(baseline) + "$"
    command = ["git-cliff", "--context", "--tag-pattern", pattern, "--tag", tag, revision]
    contexts = json.loads(subprocess.check_output(command))
    if not contexts:
        # --from-context expects a complete release even for an empty range.
        providers = ("github", "gitlab", "gitea", "bitbucket", "azure_devops")
        contexts = [{
            "commits": [], "submodule_commits": {}, "timestamp": 0,
            **{provider: {"contributors": []} for provider in providers},
        }]
    context, = contexts
    markdown = render(context, list(entries(context, revision, tip)), os.environ["GITHUB_REPO"], baseline, tag)
    sys.stdout.buffer.write((markdown + "\n").encode("utf-8"))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--validate"]:
        rows = history(sys.argv[2])
        for sha, (_, message) in rows.items():
            try:
                causes(message)
            except ValueError as error:
                sys.exit(f"{sha}: {error}")
    else:
        main(*sys.argv[1:])
