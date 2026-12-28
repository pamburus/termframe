# Advisory release-note classification

Follow the [contributor conventions](guidelines/commits.md)
for new subjects and regression evidence. The advisory prediction uses
the same type mapping as release generation. The required metadata
job handles structural errors. Semantic results never block a merge.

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

By default only Changed entries run inference. The original three-way
question uses the PR title and complete description. Laya's
[long-input API](https://nandhakishorm.github.io/laya/reference/agent/)
uses overlapping token windows. The selected window's confidence describes
that window alone. A new capability at 0.60 or above produces an advisory
warning. Abstention, truncation and uncertainty produce no warning.

## Optional experiment

Set the repository variable `RELEASE_NOTE_EXPERIMENT` to `true` to log
additional judgments after the normal check. Leave it unset to avoid
the extra checkout history, validation and model work. The experiment
cannot emit additional workflow annotations. It loads the model separately
and uses the same pinned cache. Each inference call asks one question.

The experimental snapshot uses the shared metadata validator and resolves
the latest published ancestor, feature subjects and declared links. Missing
links and malformed assessments belong to the metadata job. A folded fix
or extension has no separate headline to grade. Routine maintenance and
all multi-commit PRs skip the experiment. The model sees no API credentials.

For a standalone feature, change, fix or performance entry, Laya evaluates
visibility separately from wording. It checks for new capabilities under
Changed or Fixed, deliberate changes under Added or Fixed, and symptom
evidence for fixes. A range containing new features prompts a separate
regression question. Only reproduction can establish baseline behavior.
Headline questions see the rendered title alone. No verb blacklist is used.

Two experiments use Laya's [binary question type](https://nandhakishorm.github.io/laya/questions-and-answers/).

* Under Changed, repeat the original token-aware prediction. Only if the
  model chose new or change below 0.60, ask separately whether this adds
  a feature. A yes score of at least 0.90 adds an experimental finding.
  Preserve confident decisions, explicit abstentions, unclear answers
  and truncation. This threshold is exploratory. Long inputs give the
  model more opportunities to find a high-scoring window.
* For Added and Fixed headlines, ask whether the text is an instruction.
  A score of at least 0.75 flags the headline, at most 0.25 passes this
  narrow test, and intermediate scores abstain. This checks one common
  wording problem. It cannot establish whether a symptom actually occurred.

For the remaining questions, the capability threshold is 0.60, implementation
detail and regression use 0.80, and the others use 0.75. Contextual
questions other than the Changed capability check repeat the
squash subject, title and commit details across 900-character description slices with
100 characters of overlap. They omit fenced examples and checklist lines.
Each of these passages has a 2,048-character limit. If repeating commit
details or the feature list would exceed it, the check repeats only the
subject and PR title, splitting the remaining evidence into overlapping
windows. It abstains if all evidence cannot fit into three windows.
More than three passages, a truncated prediction, disagreement, an unclear
answer or a low score causes that question to abstain. This avoids selecting
a single confident passage over contradictory evidence.

Install, API, download and inference failures remain visible in the advisory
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

## Original six examples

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

The table records historical predictions. Both #878 subjects now map to **Added**.
CI repeats the classification tests without downloading the model.

## Replay the release

Run `just evaluate-release` before changing prompts, thresholds or model
versions. Use a full checkout including tags through v0.13.0. The recipe
uses uv to provision git-cliff 2.14.2, Laya, PyTorch and Transformers.
It uses the same CPU checkpoint revision as CI. A successful run prints
both splits, the additional controls and total runtime.

After the first run, set `UV_OFFLINE=1`, `HF_HUB_OFFLINE=1` and
`CARGO_NET_OFFLINE=true` in the environment to repeat the recipe offline.
Ordinary tests use mocked predictions and never load the checkpoint.

[The inventory](../build/ci/release-examples.jsonl) records the landed
subjects of all 96 distinct PRs in v0.11.2..v0.12.0 in Git order.
The 74 maintenance, documentation and refactoring subjects, including
PR #1037, need no PR prose for routing. For the other 22 we froze GitHub titles
and up to 1,400 characters before the verification section on 2026-12-28.
Original event payloads and merge-time descriptions are unavailable.
The same selection adds all four feature and fix subjects across the next
three releases through v0.13.0 to exercise sparse classes.

Labels are editorial judgments. The `visible` field records user impact
independently of section. For fixes, `symptom` records whether the description
identifies an observed problem. Documentation is outside the product
questions, and `?` means unresolved.
Standalone is the default grouping. #969 extends #878. The configuration
repair #973 traces to #969, and #974 repairs the recording API from #878.
Both group under #878. The latter affects library callers only. Compare
the introduction of src/config/animation.rs in c72fafc7 and the recorder
in 846aa6c2 with 3699082b and 618cb3f4. Shipped labels are assessments,
not fresh reproductions. #972, #1044 and #1123 mix concerns, and #1049
lacks clear baseline evidence. Unknown answers are excluded per question.
The historical commits lack modern trailers. Structural checks run separately
so missing assessment text cannot count as a correct semantic warning.

The calibration split covers opacity, cursor colors, element IDs, screenshot
contracts and output handling, reflow and dependency switches. The remaining
families form the evaluation split. Each authored action headline stays
with its editorial wording and any deliberately misfiled capability under
Changed. These variants are correlated. The evaluation informed prompt
and routing choices, so the results are exploratory, not blind validation.

### CPU results

The replay scores every entry and variant as standalone. The inventory's
grouping labels keep related examples together. They do not add trailers
to historical commits. This includes Added form for #969 and Fixed form
and in-cycle judgments for #973 and #974. With links declared, live checks
in the experiment would ask only about visibility for #969 and visibility and symptom evidence
for #973 and #974. In particular, all three positive in-cycle labels below come
from #973, its edited variant and #974.

The evaluation split below counts labeled questions under that standalone
assumption. Coverage counts determinate answers. Misses include abstentions.
A dash means no positive predictions. The table includes log-only findings.

| Question | Precision | Recall | False positives | Missed | Abstentions | Coverage |
| --- | --- | --- | --- | --- | --- | --- |
| Visibility | — | 0/1 | 0 | 1 | 25 | 10/35 |
| New capability | 3/3 | 3/5 | 0 | 2 | 3 | 17/20 |
| Intentional change | — | 0/2 | 0 | 2 | 21 | 4/25 |
| Symptom evidence | — | 0/3 | 0 | 3 | 15 | 0/15 |
| In-cycle repair | — | 0/3 | 0 | 3 | 7 | 0/7 |
| Added form | 6/6 | 6/8 | 0 | 2 | 4 | 9/13 |
| Changed form | — | 0/5 | 0 | 5 | 3 | 4/7 |
| Fixed form | 3/3 | 3/9 | 0 | 6 | 6 | 9/15 |
| Implementation detail | — | 0/2 | 0 | 2 | 35 | 0/35 |

For the new capability row, the 20 labeled cases include 13 Fixed
entries and seven Changed entries. Only the latter are eligible for the
default classifier. The original Changed-only classifier caught the misfiled #953 variant
(precision 1/1, recall 1/5, zero false positives, four misses, 18 abstentions,
coverage 2/20). The experiment retained #953 and
also detected #1078 and #1113. Both detected the
misfiled #920 calibration variant (1/1 precision and recall). The original
has zero coverage for every other question. Deterministic validation has
zero semantic coverage throughout. In those cells all examples abstain,
precision is undefined, false positives are zero and misses equal the recall
denominators above. The script prints both splits and the separate structural
diagnostics. The semantic replay bypasses structural rejection to measure
the model on historical examples even when the live check would skip them.

### Additional controls

[The controls](../build/ci/release-controls.json) test how the results
transfer. We rewrote each PR title prefix to `change:` and kept up to
1,400 characters of the public description. We selected the latest 20
feature and fix commits from v0.6.0..v0.11.2 excluding themes, CI, release
and changelog scopes, plus #1155 and #1166. We labeled eight primarily
new capabilities and 14 other changes. This is an editorial distinction.
For example, #818 changes glyph rendering and #815 adds a diagnostic.
The original classifier found one of eight (#1155). The experiment
found two (#1155 and #499). Neither flagged any of the 14 negatives.
The original abstained five times and the experiment four times.
The examples are synthetic Changed cases. Full PR descriptions can
produce different decisions.

On 20 additional acceptable headlines, the binary instruction test
incorrectly flagged “Record playback”, “Save dialog” and “Duplicate
rows after widening the terminal”. Six others received no decision.
The historical results alone would have missed this failure mode.
Keep the experiment off by default. Before requiring any inference,
review error rates on independent releases, operating costs and an
explicit false-positive budget for each question.

For example, the edited #937 headline produces `Laya Changed: acceptable`
in the experiment. For the deliberately misfiled #920 variant, the
default job reports the following (snapshot abbreviated).

```text
Laya classification: new (0.6442)
::warning::Laya identified a new capability under Changed for change: Default background opacity option (#920) at …
```

Across both splits including unresolved answers, 39 of 48 two-passage
decisions abstained, compared with 145 of 218 single-passage decisions.
These counts refer to input passages before Laya's internal token windows.
Mocked contradictory passage votes abstain regardless of confidence order.
The CPU replay including controls took 75.37 seconds with a 4.23-second cached load on
Apple silicon. Cold checkpoint retrieval took 6.8 and 7.3 seconds on
[one Ubuntu run](https://github.com/pamburus/termframe/actions/runs/52155301661)
and [another](https://github.com/pamburus/termframe/actions/runs/52155523060).
The cold and warm measurements used different hosts.
