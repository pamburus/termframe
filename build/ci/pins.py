# /// script
# requires-python = ">=3.12"
# dependencies = ["PyYAML==6.0.3"]
# ///
"""Identify literal SHA updates and their callers in the CI workflow."""

from pathlib import PurePosixPath
import re

from yaml import BaseLoader, YAMLError, compose
from yaml.nodes import MappingNode, ScalarNode, SequenceNode

CI_WORKFLOW = ".github/workflows/ci.yml"
WORKFLOW = re.compile(r"\.github/workflows/[^/]+\.ya?ml")
ACTION = re.compile(r"\.github/actions/(?:[^/]+/)+action\.ya?ml")
PIN = re.compile(r"([\w.-]+/[\w.-]+(?:/[\w.-]+)*)@([0-9a-f]{40})", re.ASCII)
VERSION_COMMENT = re.compile(r"[ \t]+#[ \t]+v?\d+(?:\.\d+)*(?:[-+][\w.+-]+)?[ \t]*")


def mapping(node):
    if not isinstance(node, MappingNode):
        raise ValueError("Expected a YAML mapping")
    entries = {}
    for key, value in node.value:
        if not isinstance(key, ScalarNode) or key.value in entries:
            raise ValueError("Unsupported YAML mapping key")
        entries[key.value] = value
    return entries


def calls(document, path):
    """Yield (job ID, uses scalar) at Actions-defined positions."""
    root = mapping(document)
    if WORKFLOW.fullmatch(path):
        jobs = mapping(root["jobs"]).items()
    elif ACTION.fullmatch(path):
        runs = mapping(root["runs"])
        if runs["using"].value != "composite":
            return
        jobs = [(None, root["runs"])]
    else:
        raise ValueError("Unsupported workflow or action path")
    for job_id, job in jobs:
        fields = mapping(job)
        if "uses" in fields:
            yield job_id, fields["uses"]
        if "steps" in fields:
            steps = fields["steps"]
            if not isinstance(steps, SequenceNode):
                raise ValueError("Expected a YAML sequence of steps")
            for step in steps.value:
                use = mapping(step).get("uses")
                if use is not None:
                    yield job_id, use


def aliased_nodes(document):
    seen = set()
    shared = set()

    def children(node):
        if isinstance(node, MappingNode):
            return [child for pair in node.value for child in pair]
        if isinstance(node, SequenceNode):
            return node.value
        return ()

    def visit(node, visited, duplicates):
        if node in visited:
            duplicates.add(node)
            return
        visited.add(node)
        for child in children(node):
            visit(child, visited, duplicates)

    visit(document, seen, shared)
    aliased = set()
    for node in shared:
        visit(node, aliased, set())
    return aliased


def normalized(source, path):
    document = compose(source, Loader=BaseLoader)
    aliased = aliased_nodes(document)
    pins = {}
    for job, node in calls(document, path):
        if not isinstance(node, ScalarNode):
            raise ValueError("Expected a literal uses value")
        match = PIN.fullmatch(node.value)
        if not match or node in aliased:
            continue
        start, end = node.start_mark.index, node.end_mark.index
        literal = source[start:end]
        if literal == node.value:
            offset = 0
        elif literal in (f"'{node.value}'", f'"{node.value}"'):
            offset = 1
        else:
            continue
        line_end = source.find("\n", end)
        line_end = len(source) if line_end == -1 else line_end
        annotation = source[end:line_end]
        if VERSION_COMMENT.fullmatch(annotation):
            annotation_end = line_end
        else:
            annotation = ""
            annotation_end = end
        pins[start + offset + match.start(2)] = (end - offset, end, annotation_end, job, match[2], annotation)
    # YAML rejects literal NULs, so an unrecognized ref cannot match this slot.
    parts = []
    cursor = 0
    for start, (sha_end, literal_end, annotation_end, _, _, _) in sorted(pins.items()):
        parts.extend((source[cursor:start], "\0", source[sha_end:literal_end]))
        cursor = annotation_end
    parts.append(source[cursor:])
    return "".join(parts), [(job, sha, comment) for _, _, _, job, sha, comment in sorted(pins.values())]


def pin_changes(paths, before, after, action_paths):
    """Return CI job IDs reaching changed pins, or None for other YAML edits."""
    changes = {}
    try:
        for path in paths:
            old_text, old_pins = normalized(before(path), path)
            new_text, new_pins = normalized(after(path), path)
            if old_text != new_text or len(old_pins) != len(new_pins):
                return None
            changed = set()
            for (job, old_sha, old_comment), (new_job, new_sha, new_comment) in zip(old_pins, new_pins):
                if job != new_job or (old_sha == new_sha and old_comment != new_comment):
                    return None
                if old_sha != new_sha:
                    changed.add(job)
            if not changed:
                return None
            changes[path] = changed

        def callers(path, ancestry):
            if path in ancestry:
                raise ValueError("Cyclic local action or workflow call")
            affected = set(changes.get(path, ()))
            for job, node in calls(compose(after(path), Loader=BaseLoader), path):
                if not isinstance(node, ScalarNode):
                    raise ValueError("Expected a literal uses value")
                ref = node.value
                if not ref.startswith("./"):
                    continue
                target = ref[2:]
                if str(PurePosixPath(target)) != target or ".." in target.split("/"):
                    raise ValueError("Unsupported local path")
                if not WORKFLOW.fullmatch(target):
                    matches = [
                        candidate for suffix in ("yml", "yaml")
                        if (candidate := f"{target}/action.{suffix}") in action_paths
                    ]
                    if len(matches) != 1:
                        raise ValueError("Missing or ambiguous local action metadata")
                    target = matches[0]
                if callers(target, (*ancestry, path)):
                    affected.add(job)
            return affected

        return sorted(callers(CI_WORKFLOW, ()))
    except (KeyError, ValueError, RecursionError, YAMLError):
        return None
