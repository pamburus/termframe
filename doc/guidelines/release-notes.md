# Write release details

Write details and trailers in the commit now so maintainers can use them
when [editing the published notes](#edit-the-published-notes). The examples
show the intended final format with illustrative PR numbers.

## Group a feature extension

For an extension such as playback defaults for a new recording feature,
keep its own feature subject and add one `Release-with: #10` trailer
alongside `Refs:`. Target a previously merged feature in this release
range directly. Share its headline and retain both credits and PRs.
If the target has since shipped, the extension appears separately.
The PR release rehearsal rejects indirect targets and reports the offending commit.
Reserve `Regressed-by:` for repairs. Keep independent changes separate
even if they share an issue or scope.

## Add usage or migration advice

Optionally include one nonempty Markdown block in the commit body.
Put the literal delimiters below on their own unindented lines outside
code fences. Close the block before technical discussion and trailers.
Keep paragraphs short and inline code sparse.

````text
feat(cast): animated SVG export for asciicast recordings

Release notes:
Convert a recording to an animation.

```sh
termframe --cast demo.cast -o demo.svg
```

- Tune playback.
  - Adjust the frame rate and pauses.
End release notes

The renderer reuses the existing SVG pipeline.

Refs: #42
````

For breaking changes mark the subject with `!` and put migration advice
once in the final `BREAKING CHANGE:` trailer. Put technical discussion
before that trailer. All following paragraphs until the next trailer
are migration text. For a new default frame, use the following trailer.

```text
BREAKING CHANGE: Use `--window-style macos-sequoia` to keep the previous look.
```

## Preview the release notes

Run `just changes` to preview the Markdown for the next release.
Use `just changes v0.12.0` to start from a specific tag. To replay a
historical release with the current rules, run `just changes v0.12.0..v0.13.0`.
Both tags must exist locally. The preview excludes commits reachable
from the first tag and stops at the second, without changing your checkout.

Both the preview and release workflow use `git-cliff --context` to classify commits
and collect GitHub metadata. The [Python script](../../build/ci/release-notes.py)
groups related changes and passes their titles, authors and PR numbers
to `git-cliff --offline --from-context -` over standard input. The
[template](../../cliff.toml) uses these extra fields to render Markdown.

## Edit the published notes

Preview and rehearsal select the most recently published reachable GitHub
release, including prereleases. Drafts and unpublished tags do not count.
The rehearsal job summary shows the Markdown and comparison link.
The [release workflow](../../.github/workflows/release.yml) uses the same
staged file for draft and final publication, overwriting draft edits.

Check the generated groups and credits before release. Routine maintenance
shares a headline by purpose and author. Ecosystem groups such as GitHub
Actions omit individual versions. Outside those groups, repeated
`bump NAME from VERSION to VERSION` entries for the same dependency and
scope show the first and last versions in landing order, including
downgrades. If the versions match, the range is omitted. Historical source
switches to published crates and Nix flake updates use subject fallbacks.
Unknown subjects go to Other. Repairs with multiple causes can appear under
several headings. Unresolved causes keep the repair visible too.
Make any final editorial adjustments after publication.

## Release Markdown example

Strip the conventional prefix, capitalize the first word while preserving
identifiers, then append distinct contributors and PRs in first appearance
order. Strip bot suffixes, join two names with “and” and use commas and
a final “and” for longer lists. Indent details by two spaces under the
entry. Omit empty sections. This abbreviated target output illustrates
the order and attribution.

````markdown
## Added

- Animated SVG export for asciicast recordings by @alice and @bob in #10, #11, #12

  Convert a recording to an animation.

  ```sh
  termframe --cast demo.cast -o demo.svg
  ```

  - Tune playback.
    - Adjust the frame rate and pauses.

## Changed

- Update the default frame to match macOS 27 by @bob in #13

  Use `--window-style macos-sequoia` to keep the previous look.

## Fixed

- Duplicate lines after widening the terminal by @bob in #14

## Other

- Refactor SVG rendering by @bob in #15, #16

## Dependencies

- Update GitHub Actions by @renovate in #17, #18

## New Contributors

- @alice made their first contribution in #10

**Full Changelog**: https://github.com/pamburus/termframe/compare/v0.11.2...v0.12.0
````
