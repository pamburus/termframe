# Assess a fix against the previous release

For every fix, add a regression assessment to the [PR checklist](../../CONTRIBUTING.md#submit-a-change).

Use the most recently published GitHub release with a version tag reachable
from the target branch, including published prereleases. Ignore drafts,
unpublished tags and releases on other histories. Check the release list
if the local preview picks a different tag. Resolve lookup failures first.

These answers are illustrative. Run the reproduction on the stated
baseline and record your own results.

## If the defect shipped

```markdown
## Regression assessment

- Previous release: v0.11.2
- Reproduces on previous release: yes
- Evidence: `printf 'abcdefghijklm\n' | termframe --config - --mode dark --window=false -W '5..10@5' -H auto` shows two klm rows. With `-W 10` it shows one.
```

Keep that fix in Fixed with only the normal `Refs: #42` issue trailer.

## If the defect only affects unreleased work

For an unreleased defect, compare builds or bisect to identify the cause
before claiming a regression. When the old version lacks the feature,
show its absence and demonstrate the failure on the introducing revision.

A hypothetical timing repair would use this assessment and commit.

```markdown
## Regression assessment

- Previous release: v0.11.2
- Reproduces on previous release: no
- Introducing PR: #10
- Evidence: v0.11.2 help lacks --cast. On #10, replaying a recording with a ten-second gap advances the next frame immediately.
```

```text
fix(cast): incorrect timing after long pauses

Regressed-by: #10
Refs: #42
```

Repeat the introducing PR field and `Regressed-by: #N` trailer once per
cause. Name the immediate cause even when it was itself a repair. Keep
trailers together after a blank line. Split unrelated work and independently
shipped defects. The [generator](release-notes.md) folds fixes only when all causes
resolve within the release range. If a release appears before merge, repeat the assessment, update
the PR and remove stale trailers for newly shipped defects. Folding changes
presentation only. Apply the usual product bump to the repair.

To troubleshoot a suspected trailer typo, run `just validate-regressions`.
It checks regression trailer values on commits since `origin/main` and
prints nothing on success. Release generation warns
about malformed historical trailers and keeps the affected entries visible.
