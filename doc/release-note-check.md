# Advisory release-note classification

Follow the [contributor conventions](guidelines/commits.md)
for new subjects and regression evidence. This advisory prediction uses
the historical `add` prefix rule. A capability noun phrase can still
trigger a warning. The section predictor ignores the commit body and trailers.
Laya uses the PR description when evaluating Changed entries.

On PR open, reopen, edit, and synchronization, the workflow reads current PR
metadata and the repository's squash title setting. It checks out the target
repository's trusted workflow commit with read-only permissions. Fork PR metadata goes
to the classifier as text. The workflow uses scripts and
`cliff.toml` from the same commit as its dependency pins and keeps the API token
in the metadata step. New events cancel older runs for
the same PR. Mismatch annotations identify the evaluated subject, head SHA, and PR update time.

The metadata step reads squash settings through GitHub GraphQL with the
workflow token. Because the workflow runs on `pull_request_target`, a PR
changing this lookup still runs the repository's default-branch workflow.
The new lookup runs on subsequent PR events after it reaches the default branch.

For `COMMIT_OR_PR_TITLE`, GitHub defaults to the sole commit subject for a
one-commit PR and the PR title otherwise. `PR_TITLE` always uses the PR title.
The check appends GitHub's PR number suffix and runs git-cliff 2.14.2 on a
temporary commit to determine the section. A maintainer can still edit the
subject when merging.

For **Changed** entries, Laya classifies the PR title and description as
provided by GitHub. Its long-input API scores overlapping windows and
selects the most confident window. Only a new capability with a reported
confidence of at least 0.6 produces an annotation. The threshold is an
initial heuristic, particularly for multi-window descriptions. Unclear
answers, abstentions and truncated windows produce no mismatch annotation.
Install, API, download and inference failures are visible in the advisory
job, which has a 15-minute timeout and allows failure.

The runner downloads git-cliff from its release and verifies its SHA-256.
To upgrade it, update the version and corresponding Linux x86-64 GNU archive
digest together in `.github/actions/install-git-cliff/action.yml`, then check
the release dry-run and both historical subject tests.
uv installs Laya 0.6.0 with PyTorch 2.9.1 CPU wheels and Transformers 5.27.1.
On its first inference, Laya retrieves the tokenizer, encoder configuration,
model configuration, and roughly 843 MB of safetensors from the public
`convaiinnovations/laya` checkpoint at
`ed6524f5ce8961e6b8dbd25004fa9b8ac8e80ec5`. A GitHub Actions cache keyed by
the workflow and classifier contents restores those files for later runs.
Eviction triggers a new download. No Hugging Face token is needed.

## Historical evaluation

Ran Laya 0.6.0 on CPU with the pinned checkpoint and the title and description
returned by GitHub for each merged PR. Git-cliff received the title with
the PR number suffix, which matches the squash subject for these examples.
For this evaluation we also ran inference for the **Added** example.

| PR | Human label | Laya label (confidence) | git-cliff | Warning |
| --- | --- | --- | --- | --- |
| [#878](https://github.com/pamburus/termframe/pull/878) Animated SVG export | New | New (0.6412) | Changed | Yes |
| [#920](https://github.com/pamburus/termframe/pull/920) Background opacity option | New | New (0.7477) | Added | No |
| [#969](https://github.com/pamburus/termframe/pull/969) Configurable animation defaults | New | New (0.6498) | Changed | Yes |
| [#971](https://github.com/pamburus/termframe/pull/971) Recording completion notices | Change | Change (0.8112) | Changed | No |
| [#1013](https://github.com/pamburus/termframe/pull/1013) Expose screenshot workflow internally | Unclear | Change (0.7522) | Changed | No |
| [#1037](https://github.com/pamburus/termframe/pull/1037) Wire playback stdin in main | Unclear | Change (0.8484) | Changed | No |

The sample had zero false positive mismatch warnings and zero false negative
mismatch warnings. Laya classified both unclear internal changes as
improvements. The small sample includes the motivating case and should be
expanded with independently labeled examples before making the check required.

Git-cliff classified the original #878 subject under **Changed** and
`feat(cast): add animated SVG export (#878)` under **Added**. Run
`python3 build/ci/test-release-note-check.py` with git-cliff on PATH to
repeat those checks without downloading the model.
