# Write a commit and PR title

Use the same Conventional Commit subject for the commit, PR title and
final squash. Start with what someone upgrading from the previous published
release experiences in the CLI, configuration, rendered output, installation
or distributed packages. These conventions guide new work. The
[advisory check](../release-note-check.md) and generator share the
[section mapping](../../cliff.toml).

| Purpose | Example subject | Intended section |
| --- | --- | --- |
| New capability | `feat(cast): animated SVG export for asciicast recordings` | Added |
| Intentional behavior change | `change(window)!: update the default frame to match macOS 27` | Changed |
| Shipped defect | `fix(term): duplicate lines after widening the terminal` | Fixed |
| [Unreleased regression](fixes.md) with trailer | `fix(cast): incorrect timing after long pauses` | Introducing entry |
| Measured improvement users can observe | `perf(svg): reduce memory use for large screenshots` | Performance |
| Manuals, examples or contributor guidance | `docs: describe terminal animations` | Documentation |
| Equivalent behavior, including internal contract repairs | `refactor(screenshot): initialize from request dimensions` | Other |
| Standalone tests or coverage | `test(fonts): cover missing font files` | Other |
| Hosted checks or workflow orchestration | `ci: check generated assets` | Other |
| Tooling, packaging or release machinery | `build: share lint checks` | Other |
| Formatting or miscellaneous maintenance | `style: format renderer tests` or `chore: refresh fixtures` | Other |
| Updates, pins, lockfiles or source switches | `build(deps): use published svgkit` or `chore(deps): update flake inputs` | Dependencies |

A broken distributed download warrants a fix even when repaired in a
workflow. Repairing the workflow itself belongs under CI or build.
Changes limited to the unpublished Rust API are internal.

Keep the authored subject on one line under 70 characters including
type, scope if useful and optional breaking `!`. Exclude GitHub's automatic `(#123)`
suffix. Omit final sentence punctuation, credits and
PR references. Avoid vague claims, multiple sentences and implementation
details in user entries.

* Added names the capability with a noun phrase. Replace `export animated SVGs` with `animated SVG export`.
* Fixed names the symptom. Replace `remove duplicate rows` with `duplicate rows after resizing`.
* Changed uses one concise imperative clause. Use the imperative for Performance, Documentation, Other and Dependencies too.

Apply the same wording to bots. Keep dependency automation under
`build(deps)` or `chore(deps)`. Derive theme subjects from the diff,
such as `feat(themes): 48 new themes` or
`change(themes): update two themes and remove one`. List actual additions,
changes and removals in the body. Keep the [theme bump rules](versioning.md#bundled-themes).
Keep generated `chore(release)` version and merge-back messages intact
and exclude them from release entries.

## Check the squash message

Before squashing, check the actual title and body. GitHub can use the
sole commit subject or PR title, and uses the PR title for multiple
commits. Reduce multiple commits to one first. A commit list, PR
description or empty default body can lose details and trailers.
Copy the final commit body and all trailers intact, keeping PR checklists
and assessment text out of the commit.

## Required release metadata

After opening or editing a PR, check the `release-metadata` status on
its latest commit. Open the job summary to see the evaluated revision,
baseline and predicted entry. When changing the checker, run
`just test-release-metadata` locally. The suite should finish with `OK`.
Use distinct head commits for open PRs. A shared head fails
until only one PR uses it. Repeat the assessment when a release ships. Reviewers still check
the evidence, the immediate causes and whether a repair includes unrelated
work. Use one `Refs: #N` per issue in the final commit paragraph.

Use squash with commit messages enabled. Both squash title modes work
when the titles agree. An empty body or a PR description works only
when it preserves the expected body exactly. Before merging, compare the
actual message with the commit, including all trailers. The release job
checks the original source range and regenerates the staged Markdown
before publishing a draft, including on retries.

Same-repository Renovate and missionis updates need no issue footer.
Renovate can have a second commit only when repository activity shows
Renovate pushed the dependency change onto the current base and missionis
pushed the exact next version on top. Only the two root Cargo version
fields may change. The required Linux job independently checks the built
dependency graph. Regenerate stale updates instead of editing the bump.

The release workflow's recovery PR uses a merge commit to preserve the
published tag. It must come from missionis in this repository and match
the published release, preparation run, target and branch creation.
Start at that tag. Merge target updates into it, resolving conflicts in
those merges. Extra commits fail. Normal CI and review still apply.

### Rollout and recovery

Once the workflow lands, dispatch Release metadata on main to check all
open PRs. After confirming the status on each PR head, add
`release-metadata` from GitHub Actions to required checks on main and
release branches. Verify a deliberately invalid title blocks merging
and restoring it passes. The separate advisory classifier remains optional.
The first commit adding the checker and earlier commits retain historical
rendering. New ordinary PRs must squash. Release publication and pushes to
protected branches refresh open PRs.

For a stale assessment correct the PR description and rerun validation.
For a damaged landed commit stop publication. Preserve published history.
Revert and reapply the change with the right metadata through review,
then review a targeted historical correction in the generator and audit
before retrying the release. Never move a published tag.
