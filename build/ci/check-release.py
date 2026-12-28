# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Validate a live PR or audit the range about to be published."""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from urllib.parse import urlencode
import tomllib

from releasemetadata import notes, predict, require

git = notes.git
APP = 234988995
RENOVATE = 29139614
BUMP = "build(deps): bump version for dependency update"
REPO = "pamburus/termframe"


def api(path):
    return json.loads(subprocess.check_output(["gh", "api", f"repos/{REPO}/{path}"]))


def pages(path, *, collection=None, **params):
    # GitHub uses cursor links for activity and page numbers for pulls and runs.
    endpoint = f"repos/{REPO}/{path}?" + urlencode(dict(params, per_page=100))
    for page in json.loads(subprocess.check_output(["gh", "api", "--paginate", "--slurp", endpoint])):
        yield from page[collection] if collection else page


def settings():
    query = """{repository(owner:"pamburus",name:"termframe"){
        squashMergeAllowed squashMergeCommitTitle squashMergeCommitMessage}}"""
    return json.loads(subprocess.check_output(["gh", "api", "graphql", "-f", "query=" + query]))["data"]["repository"]


def ancestor(sha, tip):
    result = subprocess.run(["git", "merge-base", "--is-ancestor", sha, tip])
    require(result.returncode in (0, 1), "ancestry", sha, "fetch full history and tags")
    return result.returncode == 0


def parents(sha):
    return git("show", "-s", "--format=%P", sha).split()


def pushed(branch, actor, head, before=None):
    login = {APP: "missionis[bot]", RENOVATE: "renovate[bot]", 41898282: "github-actions[bot]"}[actor]
    return any(row["actor"]["id"] == actor and row["after"] == head
               and (before is None or row["before"] == before)
               for row in pages("activity", actor=login, ref="refs/heads/" + branch))


def verify_bump(branch, base, first, head):
    match = re.fullmatch(r"renovate/cargo-(patch|minor)-.+", branch)
    require(match and parents(head) == [first] and parents(first) == [base]
            and pushed(branch, APP, head, first) and pushed(branch, RENOVATE, first),
            "Renovate ancestry", head, "Renovate update on current base followed by missionis push")
    paths = git("diff", "--no-renames", "--name-only", base, first).splitlines()
    require(paths and all(re.fullmatch(r"Cargo\.(lock|toml)|tools/[^/]+/Cargo.toml|tools/tasks/Cargo.lock", p)
                          for p in paths), "Renovate files", paths, "only Cargo inputs")
    changed = git("diff", "--no-renames", "--name-only", first, head).splitlines()
    require(changed == ["Cargo.lock", "Cargo.toml"], "bump files", changed, "Cargo.lock and Cargo.toml")
    old = tomllib.loads(git("show", base + ":Cargo.toml"))["package"]["version"]
    new = subprocess.check_output(["scripts/bump-version.py", "--from", old, match[1], "--dry-run"],
                                  text=True).strip()
    for path in changed:
        for sha in (first, head):
            require(git("ls-tree", sha, path).startswith("100644 blob "), "mode", path, "ordinary file")
        original = git("show", first + ":" + path)
        fragment = f'name = "termframe"\nversion = "{old}"'
        require(original.count(fragment) == 1 and original.replace(fragment, fragment.replace(old, new))
                == git("show", head + ":" + path), "bump", path, f"only termframe {old} → {new}")


def verify_release(pr, base):
    branch = pr["head"]["ref"]
    target = pr["base"]["ref"]
    tag = branch.removeprefix("release-merge/")
    require(re.fullmatch(r"v\d+\.\d+\.\d+(?:-[\w.-]+)?", tag)
            and pr["title"] == f"chore(release): merge {tag} into {target}", "release", branch,
            "generated release-merge/vX.Y.Z with original title")
    tip = published_tag(tag, target, base)
    require(pushed(branch, APP, tip), "release provenance", branch, "missionis branch at published tag")
    integrations(pr["head"]["sha"], tip, base)
    return f"Merge {tag} into {target} with a merge commit"


def published_tag(tag, target, base):
    release = api("releases/tags/" + tag)
    tip = notes.tag_commit(tag)
    require(release["published_at"] and not release["draft"] and release["author"]["id"] == APP
            and release["tag_name"] == tag, "release provenance", tag, "published missionis release and branch")
    runs = pages("actions/workflows/release.yml/runs", branch=target, event="workflow_dispatch",
                 collection="workflow_runs")
    require(any(ancestor(run["head_sha"], base) and ancestor(run["head_sha"], tip)
                and (pushed(f"release-prep-{run['id']}", APP, tip)
                     or pushed(f"release-prep-{run['id']}", 41898282, tip))
                for run in runs),
            "release run", target, "tag produced by release.yml on target")
    return tip


def integrations(current, tip, base):
    merges = set()
    while current != tip:
        pair = parents(current)
        require(len(pair) == 2 and ancestor(pair[1], base), "merge-back", current,
                "merge target updates onto published tag without extra commits")
        merges.add(current)
        current = pair[0]
    return merges


def verified_merges(rows, baseline, target):
    """A release may be merged directly, or via a PR containing target sync merges."""
    verified = set()
    tag = notes.tag_commit(baseline)
    for sha, (lineage, _) in rows.items():  # git log visits the outer merge first
        if len(lineage) != 2 or sha in verified:
            continue
        base, side = lineage
        if not ancestor(tag, side) or ancestor(tag, base):
            continue
        if side == tag and pushed(target, APP, sha, base):
            published_tag(baseline, target, base)
        else:
            candidates = [p for p in api(f"commits/{sha}/pulls")
                          if p["merged_at"] and p["merge_commit_sha"] == sha and p["base"]["ref"] == target
                          and p["head"]["sha"] == side and p["head"]["ref"] == "release-merge/" + baseline
                          and p["user"]["id"] == APP and (p["head"]["repo"] or {}).get("full_name") == REPO]
            require(len(candidates) == 1, "release merge", sha, "verified release recovery PR")
            verify_release(candidates[0], base)
            verified.update(integrations(side, tag, base))
        verified.add(sha)
    return verified


def validate_links(metadata, number, base, baseline):
    for ref in metadata.refs:
        require("pull_request" not in api("issues/" + ref), "Refs", ref, "repository issue, e.g. Refs: #42")
    for ref in (*metadata.causes, *((metadata.target,) if metadata.target else ())):
        other = api("pulls/" + ref)
        sha = other["merge_commit_sha"]
        require(ref != str(number) and other["merged"] and ancestor(sha, base)
                and not ancestor(sha, notes.tag_commit(baseline)), "linked PR", ref,
                f"merged on target after {baseline}, repeat assessment for shipped causes")
        raw = git("show", "-s", "--format=%B", sha)
        require(notes.number(raw.splitlines()[0]) == ref, "landing", sha, f"squash ending (#{ref})")
        if metadata.target:
            require(re.match(r"feat(?:\(|!?\:)", raw) and not notes.extension(notes.release_trailers(raw)[0], sha),
                    "Release-with", ref, "standalone feature in current range")


def verify_render(items, markdown, expected, *, historical=()):
    items.sort(key=lambda item: item.order)
    links = notes.combine_features(items, notes.associations(items))
    groups = list(notes.folded_commits(items, links))
    headlines = []
    for number, source in expected.items():
        matches = [item for item in items if item.pr == number]
        require(len(matches) == 1 and matches[0].author, "release attribution", number,
                "exactly one entry with a GitHub author")
        item = matches[0]
        require((item.causes, item.target) == (source.causes, source.target),
                "rendered associations", number, "preserve Regressed-by and Release-with from the PR commit")
        require(item.migrations == source.migration, "rendered migration", number,
                "preserve the authored BREAKING CHANGE advice")
        roots = {items[i].pr for i, indices in links.items() if items.index(item) in indices}
        # A release built concurrently can ship an earlier cause or grouping
        # target before this already-landed change enters the next range.
        references = item.causes or ((item.target,) if item.target else ())
        outside = number in historical and any(ref not in {i.pr for i in items} for ref in references)
        require(roots and (not references or outside or number not in roots),
                "fold", number, "credit on introducing line")
        for root in roots:
            group, = [g for g in groups if root in g["extra"]["prs"]]
            extra = group["extra"]
            section = group["group"].split("-->")[-1].strip()
            block = markdown.partition("## " + section + "\n")[2].split("\n## ")[0]
            lines = [line for line in block.splitlines() if line.startswith("- " + extra["title"] + " by ")
                     and root in re.findall(r"#(\d+)", line)]
            require(any(number in re.findall(r"#(\d+)", line) and item.author in re.findall(r"@([\w-]+)", line)
                        and line + extra["details"] in block for line in lines),
                    "rendered credits", number, f"under {section} on #{root} with @{item.author}")
            headlines.extend(lines)
    return headlines


def credit_preview(commits, base, sha, login):
    """Resolve existing authors from GitHub without querying the synthetic commit."""
    pending = {c["id"]: c for c in commits}
    require(sha in pending, "preview", sha, "release entry for the proposed squash")
    require(login, "preview author", login, "GitHub login for the proposed squash")
    pending.pop(sha)["github"]["username"] = login
    page = 1
    while pending:
        rows = api("commits?" + urlencode(dict(sha=base, per_page=100, page=page)))
        for row in rows:
            commit = pending.pop(row["sha"], None)
            if commit and len(row["parents"]) <= 1:
                # Match release rendering for unlinked historical contributors.
                commit["github"]["username"] = (row["author"] or {}).get("login")
        require(not pending or len(rows) == 100, "release commits", list(pending), "complete GitHub history")
        page += 1


def check_tags(baseline, draft=None):
    # Do not force-fetch over a contributor's tags. A missing or moved remote
    # version tag means the local --merged query may have missed a release.
    remote = git("ls-remote", "--refs", "--tags", "https://github.com/" + REPO + ".git", "refs/tags/v*.*.*")
    local = git("for-each-ref", "--format=%(objectname)%09%(refname)", "refs/tags/v*.*.*")
    advertised = set(remote.splitlines())
    required = {f"refs/tags/{name}" for name in (baseline, draft) if name}
    absent = required - {row.split("\t")[1] for row in advertised}
    require(not absent, "release tags", sorted(absent), "baseline and any draft tag still on origin")
    missing = advertised - set(local.splitlines())
    require(remote and not missing, "release tags", sorted(missing), "fetch current version tags and rerun")


def preview(pr, base, baseline, message, metadata):
    sha = subprocess.check_output([
        "git", "-c", "user.name=Preview", "-c", "user.email=preview@example.invalid",
        "commit-tree", git("rev-parse", base + "^{tree}").strip(), "-p", base,
    ], text=True, input=message).strip()
    revision = f"{baseline}..{sha}"
    context, = json.loads(subprocess.check_output([
        "git-cliff", "--offline", "--context", "--tag-pattern", "^" + re.escape(baseline) + "$",
        "--tag", "v0.0.0-preview", revision,
    ]))
    credit_preview(context["commits"], base, sha, pr["user"]["login"])
    items = list(notes.entries(context, revision, sha))
    markdown = notes.render(context, items, REPO, baseline, "preview")
    return "\n".join(verify_render(items, markdown, {str(pr["number"]): metadata}))


def check(pr, base, baseline, landed=None):
    number = pr["number"]
    head = pr["head"]["sha"]
    same = (pr["head"]["repo"] or {}).get("full_name") == REPO
    actor = pr["user"]["id"] if same else None
    branch = pr["head"]["ref"]
    if actor == APP and branch.startswith("release-merge/"):
        return verify_release(pr, base)
    count = pr["commits"]
    require(count == 1 or (count == 2 and actor == RENOVATE), "commit count", count, "one commit")
    commits = api(f"pulls/{number}/commits?per_page=3")
    require(len(commits) == count and commits[-1]["sha"] == head, "head", head, "current PR commits, rerun")
    require(all(len(c["parents"]) == 1 for c in commits), "parents", head, "linear squash input")
    messages = [c["commit"]["message"].rstrip() for c in commits]
    if count == 2:
        # Deleted branches disappear from a fresh release checkout.
        if subprocess.run(["git", "cat-file", "-e", head]).returncode:
            subprocess.run(["git", "fetch", "--no-tags", "https://github.com/" + REPO + ".git",
                            f"refs/pull/{number}/head"], check=True)
        require(messages[1] == BUMP, "bump subject", messages[1], BUMP)
        verify_bump(branch, base, commits[0]["sha"], head)
    metadata = predict(pr, messages, settings(), baseline, actor in (APP, RENOVATE))
    validate_links(metadata, number, base, baseline)
    title = f"{pr['title']} (#{number})"
    squash = notes.single_squash(messages[0], number)
    if landed is not None:
        expected = squash if count == 1 else title + "\n\n" + "\n\n".join("* " + m for m in messages)
        actual, credits = notes.squash_credits(landed.rstrip())
        if credits:
            authors = [c["commit"]["author"] for c in commits]
            allowed = {f"Co-authored-by: {a['name']} <{a['email']}>" for a in authors}
            for line in credits:
                require(line in allowed, "squash credit", line, "one attribution per PR commit author")
                allowed.remove(line)
            if actual != expected:
                actual = notes.association_body(actual, credits)
        require(actual == expected, "landed message", actual,
                f"{title} with complete commit body and trailers")
        return metadata
    return preview(pr, base, baseline, squash, metadata)


def target_branch(explicit):
    target = explicit or os.getenv("GITHUB_REF_NAME") or git("branch", "--show-current").strip()
    require(target, "target branch", target, "pass --target main or --target release/1.x for a detached checkout")
    return target


def audit(tip, baseline, staged, target):
    expected = {}
    start = notes.rollout(tip)
    require(start, "rollout", tip, "full history including metadata checker")
    tag = notes.tag_commit(baseline)
    historical = set()
    rows = notes.history(f"{tag}..{tip}")
    current = {sha: row for sha, row in rows.items() if sha != start and ancestor(start, sha)}
    merged = verified_merges(current, baseline, target)
    for sha, (lineage, message) in current.items():
        if sha in merged:
            continue
        require(len(lineage) == 1, "unexpected merge", sha, "squash ordinary PRs")
        number = notes.number(message.splitlines()[0])
        require(number, "landed subject", sha, "squash with (#N)")
        pr = api("pulls/" + number)
        require(pr["merged"] and pr["merge_commit_sha"] == sha, "landed PR", number, sha)
        landing_baseline = baseline
        if not ancestor(tag, lineage[0]):
            landing_baseline = notes.published_baseline(REPO, lineage[0])
            require(landing_baseline, "landing baseline", sha, "published release reachable at landing")
            historical.add(number)
        expected[number] = check(pr, lineage[0], landing_baseline, message)
        print(message.splitlines()[0])
    if staged:
        revision = f"{baseline}..{tip}"
        tag = "v" + os.environ["VERSION"]
        context, = json.loads(subprocess.check_output([
            "git-cliff", "--context", "--tag-pattern", "^" + re.escape(baseline) + "$", "--tag", tag, revision,
        ]))
        items = list(notes.entries(context, revision, tip, repo=REPO))
        markdown = notes.render(context, items, REPO, baseline, tag)
        require(staged.read_text().removesuffix("\n") == markdown, "staged notes", staged,
                f"regenerate from {baseline} to {tip} before publishing")
        verify_render(items, markdown, expected, historical=historical)


def unique_head(head, number):
    numbers = [p["number"] for p in pages("pulls", state="open") if p["head"]["sha"] == head]
    require(numbers == [number], "PRs sharing head", numbers,
            "use a distinct commit for each open PR and rerun")


def audit_tip(revision):
    return git("rev-parse", "--verify", "--end-of-options", revision + "^{commit}").strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("number", type=int, nargs="?")
    parser.add_argument("--tip", default="HEAD")
    parser.add_argument("--target", help="audit target branch (defaults to Actions ref or current branch)")
    parser.add_argument("--notes", type=Path)
    parser.add_argument("--draft", action="store_true", help="require the staged tag on origin")
    args = parser.parse_args()
    require(git("rev-parse", "--is-shallow-repository").strip() == "false", "history", "shallow", "fetch full history and tags")
    if args.number:
        path = f"pulls/{args.number}"
        pr = api(path)
        base = pr["base"]["sha"]
        print(f"Head {pr['head']['sha']} updated {pr['updated_at']}", flush=True)
        require(pr["state"] == "open" and pr["head"]["sha"] == os.getenv("EXPECTED_HEAD", pr["head"]["sha"]),
                "head", pr["head"]["sha"], "rerun on current open PR")
    else:
        base = audit_tip(args.tip)
    baseline = notes.published_baseline(REPO, base)
    require(baseline, "published baseline", baseline, "fetch reachable published release tags")
    print(f"Baseline {baseline}", flush=True)
    if args.number:
        unique_head(pr["head"]["sha"], args.number)
        result = check(pr, base, baseline)
        unique_head(pr["head"]["sha"], args.number)
        latest = api(path)
        for side in ("base", "head"):
            for key in ("ref", "sha"):
                require(pr[side][key] == latest[side][key], side, "changed", "rerun on current refs")
        for field in ("updated_at", "title", "body", "state"):
            require(latest[field] == pr[field], field, "changed", "rerun with fresh PR data")
        print(result)
    else:
        audit(base, baseline, args.notes, target_branch(args.target))
    require(notes.published_baseline(REPO, base) == baseline, "baseline", baseline, "release changed, repeat assessment")
    check_tags(baseline, "v" + os.environ["VERSION"] if args.draft else None)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, subprocess.CalledProcessError) as error:
        sys.exit(f"Release metadata: {error}. Check read access, squash settings and full history.")
