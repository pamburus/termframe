# Write a commit and PR title

Use the same Conventional Commit subject for the commit, PR title and
final squash. Start with what someone upgrading from the previous published
release experiences in the CLI, configuration, rendered output, installation
or distributed packages. These conventions guide new work. The
[advisory check](../release-note-check.md) and generator still use older
rules. Maintainers [adjust the published notes](release-notes.md#edit-the-published-notes)
to match the table.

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
