# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["git-cliff==2.14.2", "laya==0.6.0", "torch==2.9.1", "transformers==5.27.1"]
# ///
"""Replay frozen release examples with the advisory model on CPU."""

from collections import Counter, defaultdict
from importlib import import_module
import json
from pathlib import Path
from time import monotonic

from releaseadvice import decide, inputs
from releasemetadata import assessment, notes, parse, subject as validate_subject

check = import_module("release-note-check")


def examples():
    inventory = Path(__file__).with_name("release-examples.jsonl")
    rows = [json.loads(line) for line in inventory.read_text(encoding="utf-8").splitlines()]
    assert len({r["pr"] for r in rows}) == len(rows) == 100
    assert sum(r["baseline"] == "v0.11.2" for r in rows) == 96
    history = notes.git("log", "--reverse", "--format=%s", "v0.11.2..v0.12.0").splitlines()
    assert [s for s in history if notes.number(s)] == [r["subject"] for r in rows[:96]]
    features = defaultdict(list)
    for row in rows:
        subject = row["subject"]
        base = row["baseline"]
        if "body" not in row:
            assert not inputs(subject, row["section"], row, "", base, [])
            continue
        message = notes.git("log", "--fixed-strings", "--grep=" + subject, "-1", "--format=%B",
                            base + "..v0.13.0").strip()
        assert message.splitlines()[0] == subject
        # Historical structural failures are independent of semantic labels.
        try:
            metadata = parse(subject.rsplit(" (#", 1)[0] + message[len(subject):])
            assessment(row["body"], base, metadata)
        except ValueError as error:
            print(row["pr"], "structural", str(error).split(":")[0])
        else:
            print(row["pr"], "structural pass")
        group = check.section(Path("cliff.toml"), subject)
        yield row, group, inputs(subject, group, row, message, base, features[base])
        if row["wording"] not in (None, "?"):
            kind = {"Added": "feat", "Changed": "change", "Fixed": "fix"}[row["section"]]
            title = f"{kind}: {row['wording']}"
            variants = [("edited", title)]
            if kind == "feat":
                variants.append(("misfiled", "change: " + row["wording"]))
            for variant, title in variants:
                validate_subject(title)
                changed = dict(row, title=title, variant=variant, detail=False)
                edited = f"{title} (#{row['pr']})"
                predicted = check.section(Path("cliff.toml"), edited)
                yield changed, predicted, inputs(edited, predicted, changed,
                                                message.replace(subject, edited), base, features[base])
        if group == "Added":
            features[base].append(subject)


def labels(row):
    section = row["section"]
    original = "variant" not in row
    return {
        "visibility": not row["visible"] if row["visible"] is not None else None,
        "new": section == "Added" if section != "?" else None,
        "change": section == "Changed" if section != "?" else None,
        "defect": not row["symptom"] if "symptom" in row else None,
        "cycle": {"cycle": True, "shipped": False}.get(row["defect"]),
        "Added": original and row["form"] != "capability",
        "Fixed": original and row["form"] != "symptom", "Changed": row.get("variant") == "misfiled",
        "detail": row["detail"],
    }


def controls(agent):
    data = json.loads(Path(__file__).with_name("release-controls.json").read_text(encoding="utf-8"))
    for row in data["capabilities"]:
        old = check.classify(agent, row)[0]
        trial = check.classify(agent, row, retry=True)[0]
        print("control", row["pr"], row["new"], old, trial)
    for title in data["headlines"]:
        print("control headline", decide(agent, "Added", [title]), title)


def main():
    from laya import Agent

    start = monotonic()
    agent = Agent(check.MODEL, revision=check.REVISION, device="cpu")
    print("load seconds", round(monotonic() - start, 2))
    counts = defaultdict(Counter)
    windows = Counter()
    for row, group, questions in examples():
        old = check.classify(agent, row)[0] if group == "Changed" else None
        for key, passages in questions.items():
            truth = labels(row)[key]
            answer = check.experiment(agent, key, passages, group)
            windows[len(passages), answer] += 1
            print(row["pr"], row.get("variant", "landed"), key, truth, answer, old)
            if truth is None:
                continue
            for method, prediction in (
                ("old", old == "new" if key == "new" and old in ("new", "change") else None),
                ("structural", None),
                ("combined", None if answer == "abstain" else answer == "problem"),
            ):
                count = counts[row["split"], key, method]
                count["n"] += 1
                count["abstain"] += prediction is None
                count["positive"] += truth
                count["tp" if truth else "fp"] += prediction is True
    for key, count in sorted(counts.items()):
        tp, fp, positives = count["tp"], count["fp"], count["positive"]
        print(*key, dict(count), "precision", f"{tp}/{tp+fp}", "recall", f"{tp}/{positives}",
              "missed", positives - tp, "coverage", f"{count['n']-count['abstain']}/{count['n']}")
    print("passages", windows)
    controls(agent)
    print("total seconds", round(monotonic() - start, 2))


if __name__ == "__main__":
    main()
