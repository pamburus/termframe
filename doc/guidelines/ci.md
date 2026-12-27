# Select pull request checks

[The PR classifier](../../build/ci/classify-pr.py) reports the kinds of changed
paths as a sorted JSON array. A rename contributes both paths. Exact file
mappings take precedence over directories, so generated screenshots under
`doc/` are assets and nested manifests are Cargo inputs. Unrecognized paths
are reported as `other`. An empty diff emits an empty array. Missing Git
history or an ambiguous merge base leaves the output unset.

[The CI workflow](../../.github/workflows/ci.yml) selects checks from that array.
It compares against complete sets of known kinds so a new kind or a mix
with an unknown path uses full validation. Pushes, scheduled scans, and
theme update branches run full checks.

| Jobs | Changes eligible for reduced checks | Other inputs |
| --- | --- | --- |
| Platform tests, cross builds, and extra target builds | Documentation. Linux still runs Markdown lint. | Rust sources, templates, embedded assets, generated schemas and screenshots, tests, Cargo manifests and lockfiles, toolchain and cross configuration, task runner, scripts, lint configuration, workflows, and local actions. |
| Nix | Documentation and release or security maintenance tools. | Flake inputs and lockfile, Nix package expressions, Rust package and build inputs, embedded assets, and CI setup. |
| Release rehearsal | Documentation. | Cargo version inputs, release tooling and fixtures, workflows, and local actions. |

When a PR changes only literal action SHAs in workflow or composite-action
YAML, the classifier reports `action-pins` and the CI job IDs that reach the
changed pins. It follows local actions and reusable workflows in the PR
merge tree. CI runs each affected job in full and keeps Markdown lint and
coverage. Classifier pin updates, mixed edits, unresolved local calls, and
unrecognized pin formats use full validation. Full validation also runs if
the classifier cannot run, including when uv cannot download a dependency.
The required Linux check reports a failed or cancelled classifier job when
the workflow continues. Tool versions in `with`, `env`, or shell commands
are regular workflow changes.

The platform matrices retain their existing check names. CodeQL continues
to produce all categories required by merge protection. Coverage uploads to
Codecov for its required statuses.

When adding a path mapping, add a fixture to
[the classifier tests](../../build/ci/test-classify-pr.py) and run
`just test-classifier`. The fixtures check reported kinds in temporary
repositories. Review the workflow commands, shared scripts and actions
when changing job selection.

Run `just replay-ci` when changing job conditions. It checks workflow
expressions against marker steps and reports selected jobs for each case.
The recipe succeeds when job selection and failure status match every
fixture, including docs, action pins, mixed changes, classifier fallback
and selected-check failure.
