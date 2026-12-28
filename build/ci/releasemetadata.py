# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Structural checks shared by PR prediction and release validation."""

from dataclasses import dataclass
from importlib import import_module
import re

APP = 234988995
RENOVATE = 29139614
notes = import_module("release-notes")
SUBJECT = re.compile(
    r"(feat|change|fix|perf|docs|refactor|test|ci|build|style|chore)"
    r"(?:\([A-Za-z0-9][A-Za-z0-9_./+-]*\))?(!)?: (\S[^\r\n]*)"
)
REFERENCE = re.compile(r"(Refs|Regressed-by|Release-with): #([1-9][0-9]*)")


def repository_actor(pr, repo):
    same = (pr["head"]["repo"] or {}).get("full_name") == repo
    return pr["user"]["id"] if same else None


def require(condition, field, value, example):
    if not condition:
        raise ValueError(f"{field}: got {str(value)[:160]!r}, expected {example}")


def subject(title):
    match = SUBJECT.fullmatch(title)
    require(match and len(title) < 70 and title == title.strip()
            and not title.endswith((".", "!", "?", "。", "！", "？"))
            and not re.search(r"\(#\d+\)|(?:^| )by @|^chore\(release\)", title),
            "subject", title, "one line under 70 characters, e.g. fix(cli): duplicate rows")
    return match[1], bool(match[2])


@dataclass(frozen=True)
class Metadata:
    kind: str
    refs: tuple
    causes: tuple
    target: str | None
    details: str | None
    migration: tuple


def parse(message, bot=False):
    title, _, rest = message.partition("\n")
    kind, breaking = subject(title)
    require(not rest or rest.startswith("\n"), "body separator", rest, "blank line after subject")
    lines, advice = notes.release_trailers(message)
    visible = [line for block in notes.paragraphs(message) for line, literal in block if not literal]
    fields = {"Refs": [], "Regressed-by": [], "Release-with": []}
    for line in visible[1:]:
        if re.match(r"\s*(?:refs?|regress[\w -]*|release[ -]with)\s*[:#=]", line, re.I):
            match = REFERENCE.fullmatch(line)
            require(match and line in lines and match[2] not in fields[match[1]],
                    "footer", line, "distinct final trailers, e.g. Refs: #42 or Regressed-by: #10")
            fields[match[1]].append(match[2])
        if re.match(r"\s*(?:end )?release notes\b", line, re.I):
            require(line in ("Release notes:", "End release notes"), "delimiter", line,
                    "Release notes: … End release notes on separate lines")
        require(not re.match(r"\s*(?:co-authored-by:|by @)", line, re.I) and line != title,
                "commit body", line, "omit attribution and repeated subject")
    markers = [s for s in visible if re.match(r"\s*breaking[ -]change:", s, re.I)]
    require(len(markers) == len(advice) == int(breaking)
            and all(s.startswith("BREAKING CHANGE: ") for s in markers) and all(s.strip() for s in advice),
            "migration", markers, "pair ! with one BREAKING CHANGE: Use --new instead")
    refs = tuple(fields["Refs"])
    require(refs or bot, "issue footer", refs, "Refs: #42")
    causes = notes.causes(message)
    target = notes.extension(lines, title)
    require(tuple(fields["Regressed-by"]) == causes and (not causes or kind == "fix"),
            "regression", fields, "Regressed-by: #10 on a fix only")
    require(not target or kind == "feat", "group", target, "Release-with: #10 on a feature")
    return Metadata(kind, refs, causes, target, notes.metadata(message), advice)


def assessment(body, baseline, metadata):
    visible = [line for block in notes.paragraphs(body) for line, literal in block if not literal]
    require(not any(re.match(r"\s*(Regressed-by|Release-with):", line, re.I) for line in visible),
            "PR trailer", body, "put trailers in the commit")
    if metadata.kind != "fix":
        return
    heading = "## Regression assessment"
    require(visible.count(heading) == 1, "assessment", visible.count(heading), heading)
    fields = {}
    for line in visible[visible.index(heading) + 1:]:
        if line.startswith("#"):
            break
        if match := re.fullmatch(r"- ([^:]+):\s*(.*)", line):
            fields.setdefault(match[1], []).append(match[2].strip())
    require(fields.get("Previous release") == [baseline], "baseline", fields.get("Previous release"),
            f"- Previous release: {baseline} (repeat the reproduction)")
    answer = "no" if metadata.causes else "yes"
    require(fields.get("Reproduces on previous release") == [answer], "reproduction", fields,
            f"- Reproduces on previous release: {answer}, use Regressed-by: #10 for unreleased defects")
    expected = sorted("#" + n for n in metadata.causes)
    require(sorted(fields.get("Introducing PR", [])) == expected, "Introducing PR", fields,
            f"one - Introducing PR: #N per cause {expected}")
    evidence = fields.get("Evidence", [])
    require(len(evidence) == 1 and evidence[0].lower() not in ("", "n/a", "none", "todo", "tbd", "-"),
            "evidence", evidence, "- Evidence: --help lacks --cast on the baseline, #10 skips frames")


def predict(pr, messages, settings, baseline, bot):
    title = pr["title"]
    subject(title)
    authored, _, body = messages[0].partition("\n")
    require(authored == title, "PR title", title, authored)
    metadata = parse(messages[0], bot)
    assessment(pr["body"] or "", baseline, metadata)
    mode = settings.get("squashMergeCommitTitle")
    content = settings.get("squashMergeCommitMessage")
    require(settings.get("squashMergeAllowed") and mode in ("COMMIT_OR_PR_TITLE", "PR_TITLE")
            and content in ("COMMIT_MESSAGES", "PR_BODY", "BLANK"), "squash settings", settings,
            "enable squash and check GraphQL access, e.g. PR_TITLE / COMMIT_MESSAGES")
    default = body.strip() if len(messages) == 1 else "\n\n".join("* " + m for m in messages)
    result = {"COMMIT_MESSAGES": default, "PR_BODY": pr["body"] or "", "BLANK": ""}[content]
    require(result.strip() == default, "squash body", content,
            "use COMMIT_MESSAGES to preserve commit details and trailers without the checklist")
    return metadata
