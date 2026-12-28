# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Question routing shared by advisory CI and historical replay."""

from dataclasses import dataclass
import re

from releasemetadata import notes


@dataclass(frozen=True)
class Question:
    threshold: float
    advice: str


@dataclass(frozen=True)
class Choice(Question):
    prompt: str
    problem: str
    acceptable: str

    def spec(self):
        return {"type": "choice", "instructions": self.prompt, "criteria": {
            "problem": self.problem, "acceptable": self.acceptable,
            "unclear": "Mixed, uncertain or inapplicable.",
        }}


LEGACY = {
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


QUESTIONS = {
    "visibility": Choice(.75, "Check whether this belongs under Other (refactor) or Dependencies.",
        "Who experiences the change?",
        "Internal contract or maintenance only.", "Users of shipped builds."),
    "new": Question(.60, "Consider feat for a new capability under Added."),
    "change": Choice(.75, "Consider change for Changed and explain migration below the headline.",
        "Is this a deliberate behavior change?",
        "Intentional change to existing behavior.", "New feature, bug repair or maintenance."),
    "defect": Choice(.75, "Document the observed problem or reconsider fix.",
        "Does this fix describe a user problem?",
        "Only implementation or maintenance is described.", "A problem experienced by users is described."),
    "cycle": Choice(.80, "Check reproduction on the baseline and identify the introducing PR if unreleased.",
        "Could this repair concern only a feature introduced since the baseline?",
        "Only a new feature in the supplied range is affected.", "The defect affects a shipped feature."),
    "Added": Question(.75, "Name the capability under Added, e.g. animated SVG export."),
    "Fixed": Question(.75, "Name the observed symptom under Fixed."),
    "Changed": Choice(.75, "Use one imperative clause under Changed and move instructions below it.",
        "Is this a concise imperative action?",
        "Multiple actions, migration instructions or no action.", "One concise imperative clause."),
    "detail": Choice(.80, "Describe the user effect and move implementation details below the headline.",
        "Is the user effect obscured?",
        "Only implementation machinery is named.", "A user effect is clear."),
}


def prose(body):
    lines = [line for block in notes.paragraphs(body) for line, literal in block
             if not literal and not re.match(r"\s*(?:- \[[ xX]\]|https?://|Closes #|Refs:)", line)]
    return "\n".join(lines).strip()


MAX_PASSAGE = 2048
MAX_PASSAGES = 3


def windows(prefix, details, body, suffix=""):
    """Repeat context when it fits. Otherwise window the complete evidence."""
    context = prefix + details
    if len(context) + len(suffix) + min(len(body), 900) + 1 <= MAX_PASSAGE:
        if len(body) > 800 * MAX_PASSAGES + 100:
            return []
        return [context + "\n" + body[i:i + 900] + suffix
                for i in range(0, min(len(body), 800 * MAX_PASSAGES), 800)] or [context + suffix]

    evidence = details + "\n" + body + suffix
    width = MAX_PASSAGE - len(prefix)
    stride = width - 100
    if stride <= 0 or len(evidence) > width + (MAX_PASSAGES - 1) * stride:
        return []
    passages = []
    for start in range(0, len(evidence), stride):
        passages.append(prefix + evidence[start:start + width])
        if start + width >= len(evidence):
            break
    return passages


def inputs(subject, group, pr, message, baseline, features, folded=False):
    kind = subject.split(":", 1)[0].split("(")[0].rstrip("!")
    if kind not in {"feat", "change", "fix", "perf"}:
        return {}
    details = prose(message.partition("\n")[2])
    prefix = f"{subject}\nPR: {pr['title']}\n"
    body = prose(pr["body"] or "")
    # Keep the subject in each passage. Never select a winner between conflicting passages.
    passages = windows(prefix, details, body)
    result = {"visibility": passages}
    if group in ("Changed", "Fixed") and not folded:
        result["new"] = passages if group == "Fixed" else [pr["title"] + "\n\n" + (pr["body"] or "")]
    if group in ("Added", "Fixed") and not folded:
        result["change"] = passages
    if kind == "fix":
        result["defect"] = passages
        if features and not folded:
            result["cycle"] = windows(prefix, details, body, f"\nSince {baseline}: {features}")
    if not folded and group in ("Added", "Fixed", "Changed", "Performance"):
        title = notes.headline(subject.split(": ", 1)[1].rsplit(" (#", 1)[0])
        result["detail"] = [title]
        if group != "Performance":
            result[group] = [title]
    return result


def decide(agent, key, passages):
    question = QUESTIONS[key]
    if not passages or len(passages) > MAX_PASSAGES or any(len(p) > MAX_PASSAGE for p in passages):
        return "abstain"
    if key in ("Added", "Fixed"):
        headline, = passages
        result = agent.predict(headline, {
            "instruction": {"type": "noul", "instructions": "Is this an instruction to perform an action?"}
        })
        vote = result["answers"]["instruction"]
        if vote.get("abstain") or result["usage"]["truncated"]:
            return "abstain"
        if question.threshold <= vote["noul"] <= 1:
            return "problem"
        if 0 <= vote["noul"] <= 1 - question.threshold:
            return "acceptable"
        return "abstain"
    if key == "new":
        choices = {"new": "problem", "change": "acceptable"}
        key = "release_note"
        spec = LEGACY[key]
    else:
        choices = {"problem": "problem", "acceptable": "acceptable"}
        spec = question.spec()
    votes = set()
    for passage in passages:
        result = agent.predict(passage, {key: spec})
        answer = result["answers"][key]
        if (answer.get("abstain") or result["usage"]["truncated"]
                or not question.threshold <= answer["answer_confidence"] <= 1
                or answer["choice"] not in choices):
            return "abstain"
        votes.add(choices[answer["choice"]])
    return votes.pop() if len(votes) == 1 else "abstain"
