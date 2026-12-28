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
from textwrap import indent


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


def paragraphs(message):
    """Keep fenced examples in their enclosing paragraph, including blank lines."""
    fence = None
    block = []
    for line in message.rstrip().splitlines():
        literal = bool(fence)
        if fence:
            if re.fullmatch(r" {0,3}" + fence[0] + "{" + str(len(fence)) + r",}\s*", line):
                fence = None
        elif match := re.match(r" {0,3}(`{3,}|~{3,})", line):
            fence = match[1]
            literal = True
        elif not line.strip():
            if block:
                yield block
                block = []
            continue
        block.append((line, literal))
    if block:
        yield block


def single_squash(message, pr):
    title, _, rest = message.partition("\n")
    return f"{title} (#{pr})\n\n{rest.strip()}".rstrip()


def rollout(tip):
    additions = git("log", "--first-parent", "--diff-filter=A", "--format=%H", tip, "--",
                    "build/ci/check-release.py").splitlines()
    return additions[-1] if additions else None


def squash_credits(message):
    """Separate GitHub's final credit lines from the authored trailers."""
    lines = message.rstrip().split("\n")
    end = len(lines)
    while end > 1 and re.fullmatch(r"Co-authored-by: .+", lines[end - 1]):
        end -= 1
    if end == len(lines):
        return message, []
    body = "\n".join(lines[:end]).rstrip()
    return body, lines[end:]


def association_body(body, credits):
    """A GitHub separator can follow the last association trailer."""
    return body.removesuffix("\n---------").rstrip() if credits else body


def trailers(message):
    """Regression edges require a strict final trailer paragraph."""
    blocks = list(paragraphs(association_body(*squash_credits(message))))
    if len(blocks) < 2:
        return ()
    lines = []
    for line, literal in blocks[-1]:
        if literal or not (re.match(r"regressed-by\s*[:#]", line, re.I)
                           or re.match(r"^(?:[\w-]+|BREAKING CHANGE):", line)
                           or (lines and line[0].isspace())):
            return ()
        lines.append(line)
    return lines


def causes(message):
    lines = trailers(message)
    result = {}
    for index, line in enumerate(lines):
        if re.match(r"regressed-by\s*[:#]", line, re.I):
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
    kind: str
    details: str | None
    target: str | None
    migrations: tuple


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


def entries(context, revision, tip, *, repo=None):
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
        if not author or not owners[sha][0]:
            print(f"{sha}: missing release author or PR number", file=sys.stderr)
        lines, migrations = release_trailers(raw)
        pr = number(raw.split("\n", 1)[0])
        if repo and pr and migrations and migrations[-1].endswith("\n---------"):
            migrations = source_migrations(repo, pr, sha, tip, raw, migrations)
        yield Entry(commit, *owners[sha], author, bool(re.match(r"fix(?:\([^)]*\))?!?:", raw)), links, order[sha],
                    re.split(r"[(!:]", raw, maxsplit=1)[0], metadata(raw), extension(lines, sha), migrations)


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


def metadata(raw):
    block = None
    details = None
    fence = None
    lines = raw.splitlines()[1:]
    for line in lines:
        if fence:
            if re.fullmatch(r" {0,3}" + fence[0] + "{" + str(len(fence)) + r",}\s*", line):
                fence = None
        elif match := re.match(r" {0,3}(`{3,}|~{3,})", line):
            fence = match[1]
        elif line == "Release notes:":
            if block is not None or details is not None:
                raise ValueError("duplicate Release notes: block")
            block = []
            continue
        elif line == "End release notes":
            if block is None or not any(x.strip() for x in block):
                raise ValueError("unexpected End release notes")
            details = "\n".join(block).strip("\n")
            block = None
            continue
        if block is not None:
            block.append(line)
    if block is not None:
        raise ValueError("missing End release notes")
    return details


def release_trailers(raw):
    body, credits = squash_credits(raw)
    normalized = association_body(body, credits)
    lines, advice = parse_trailers(normalized)
    if advice and normalized != body:
        # A final horizontal rule can be authored migration text. Without
        # the source commit, preserve it rather than guessing its origin.
        _, advice = parse_trailers(body)
    return lines, advice


def source_migrations(repo, pr, sha, tip, raw, fallback):
    """Resolve a possible GitHub rule only with a matching, single-commit squash."""
    body, credits = squash_credits(raw)
    normalized = association_body(body, credits)
    if normalized == body:
        return fallback
    # Preserve pre-rollout history without relying on live API data. For
    # audited entries a failed lookup must stop preparation before upload.
    start = rollout(tip)
    if not start or start == sha:
        return fallback
    ancestry = subprocess.run(["git", "merge-base", "--is-ancestor", start, sha])
    if ancestry.returncode == 1:
        return fallback
    ancestry.check_returncode()
    path = f"repos/{repo}/pulls/{pr}"
    pull = json.loads(subprocess.check_output(["gh", "api", path]))
    if not pull["merged"] or pull["merge_commit_sha"] != sha or pull["commits"] != 1:
        return fallback
    commit, = json.loads(subprocess.check_output(["gh", "api", path + "/commits"]))
    source = commit["commit"]["message"].rstrip()
    if normalized == single_squash(source, pr):
        return parse_trailers(source)[1]
    return fallback


def parse_trailers(raw):
    """Breaking values can span paragraphs. Only another trailer ends a value."""
    lines = []
    advice = []
    current = None
    details = False
    for block in list(paragraphs(raw))[1:]:
        if current is not None:
            current.append("")
        else:
            lines = []
        trailer_block = True
        for line, literal in block:
            if not literal and line in ("Release notes:", "End release notes"):
                lines = []
                details = line == "Release notes:"
                current = None
                trailer_block = False
            elif details:
                continue
            elif not literal and (re.match(r"^(?:[\w-]+|BREAKING CHANGE):(?:\s|$)", line)
                                  or re.match(r"release-with\s*[:#]", line, re.I)):
                if trailer_block:
                    lines.append(line)
                current = None
                if trailer_block and (match := re.match(r"BREAKING[ -]CHANGE: (.+)", line)):
                    current = [match[1]]
                    advice.append(current)
            elif current is not None:
                current.append(line)
            elif lines and not literal and line.startswith((" ", "\t")):
                lines.append(line)
            else:
                lines = []
                trailer_block = False
    return lines, tuple("\n".join(lines).rstrip("\n") for lines in advice)


def extension(lines, sha):
    target = None
    for index, line in enumerate(lines):
        if re.match(r"release-with\s*[:#]", line, re.I):
            match = re.fullmatch(r"Release-with: #([1-9][0-9]*)", line)
            if target or not match or (index + 1 < len(lines) and lines[index + 1][0].isspace()):
                raise ValueError(f"{sha}: expected one Release-with: #N")
            target = match[1]
    return target


def combine_features(items, links):
    sources = {item.pr for item in items}
    features = defaultdict(list)
    for i in list(links):
        item = items[i]
        added = item.commit["group"].endswith("Added")
        target = item.target
        if target:
            if added and target not in sources:
                print(f"{item.commit['id']}: Release-with target #{target} outside range, keeping standalone",
                      file=sys.stderr)
                if item.pr:
                    features[item.pr].append(i)
                continue
            if not added or item.pr == target or len(features[target]) != 1:
                raise ValueError(f"{item.commit['id']}: Release-with requires an earlier standalone feature #{target}")
            root = features[target][0]
            links[root] = sorted(set(links[root] + links.pop(i)))
        elif added and item.pr:
            features[item.pr].append(i)
    return links


def routine(item, title):
    group = item.commit["group"]
    scope = item.commit["scope"]
    if group.endswith("Dependencies"):
        if re.match(r"(update|bump) .* action (to|from) |update .*rust-toolchain digest", title):
            return "Update GitHub Actions"
        if re.match(r"update (rust crate |hl crates |patch-updates\b)", title):
            return "Update Rust dependencies"
        if re.match(r"update (nix )?flake\b", title, re.I):
            return "Update Nix flake dependencies"
        if title.startswith(("update dependency ", "update nixos/nix docker ")):
            return "Update build tools"
    if group.endswith("Documentation") and scope == "contributing":
        return "Update contributor documentation"
    if group.endswith("Other"):
        if item.kind == "test" or scope == "coverage":
            return "Update tests and coverage"
        if item.kind == "refactor":
            return "Refactor SVG rendering" if scope in {"svg", "render"} else "Refactor application code"
        if item.kind == "ci":
            return "Update CI workflows"
        if item.kind == "build":
            return "Update build tooling"
    return None


def headline(title):
    first = title.split()[0]
    if first.isalpha() and first.islower() and first not in {"termframe", "macOS", "iTerm2"}:
        return title[0].upper() + title[1:]
    return title


def folded_commits(items, links):
    buckets = defaultdict(list)
    for i in links:
        item = items[i]
        group = item.commit["group"]
        title = item.commit["message"].splitlines()[0].strip().removesuffix(".")
        bump = re.fullmatch(r"bump (.+) from (\S+) to (\S+)", title)
        label = routine(item, title)
        if group.endswith("Dependencies") and bump and not label:
            key = (group, "bump", bump[1], item.commit["scope"])
        elif label and item.pr and not item.commit.get("breaking", False) and not item.details:
            key = (group, "routine", label, item.author)
        else:
            key = (group, "single", title, i)
        buckets[key].append((i, bump))

    for (_, kind, title, _), roots in buckets.items():
        if kind == "routine" and len(roots) == 1:
            title = items[roots[0][0]].commit["message"].splitlines()[0].strip().removesuffix(".")
        if kind == "bump":
            start, end = roots[0][1][2], roots[-1][1][3]
            title = "Bump " + title + (f" from {start} to {end}" if start != end else "")
        credits = [items[j] for j in dict.fromkeys(j for i, _ in roots for j in links[i])]
        paragraphs = {}
        for item in credits:
            for text in (item.details, *item.migrations):
                if text:
                    paragraphs[text] = None
        yield {
            **items[roots[0][0]].commit,
            "extra": {
                "title": headline(title),
                "authors": list(dict.fromkeys(item.author for item in credits if item.author)),
                "prs": list(dict.fromkeys(item.pr for item in credits if item.pr)),
                "details": "".join("\n\n" + indent(text, "  ") for text in paragraphs),
            },
        }


def render(context, items, repo, baseline, tag):
    items = sorted(items, key=lambda item: item.order)
    contributors = {}
    for contributor in context["github"]["contributors"]:
        name = (contributor["username"] or "").removesuffix("[bot]")
        if name and contributor["is_first_time"]:
            contributors.setdefault(name, contributor)
    folded = {
        **context,
        "github": {**context["github"], "contributors": [contributors[name] for name in sorted(contributors)]},
        "version": tag,
        "extra": {"repo": repo, "baseline": baseline},
        "commits": list(folded_commits(items, combine_features(items, associations(items)))),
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
    repo = os.environ["GITHUB_REPO"]
    markdown = render(context, list(entries(context, revision, tip, repo=repo)), repo, baseline, tag)
    sys.stdout.buffer.write((markdown + "\n").encode("utf-8"))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--preview"]:
        # Match prepare-release's cargo set-version --bump patch.
        version, separator, _ = sys.argv[3].partition("-")
        prefix, patch = version.rsplit(".", 1)
        main(sys.argv[2], version if separator else f"{prefix}.{int(patch) + 1}")
    elif sys.argv[1:2] == ["--validate"]:
        rows = history(sys.argv[2])
        for sha, (_, message) in rows.items():
            try:
                causes(message)
            except ValueError as error:
                sys.exit(f"{sha}: {error}")
    else:
        main(*sys.argv[1:])
