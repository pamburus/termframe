# Write Rust code

## Rust type imports

Prefer the shortest name that clearly identifies a type in the current scope.
Import types directly for type references and associated calls, including a
single call such as `Duration::from_secs(1)` after `use std::time::Duration;`.

When two types share a name, give the type most relevant to the module the
short name. Import the other type's parent, as in `time::Duration`, or use a
higher-level parent when it makes the origin clearer. Use the full path when a
shorter parent name is taken or misleading. Use an alias such as `StdDuration`
when it improves clarity, especially for repeated conflicts. Keep familiar
qualifications such as `io::Result` when they identify the error type.

This convention covers type references and associated calls. Free functions,
imports, re-exports and explicit trait disambiguation are outside its scope.

See [advisory import checks](lint.md#check-rust-imports) for diagnostics and fixtures.

## Platform-specific implementations

When shared Rust code needs different implementations by platform, put them in
platform-specific submodules such as `unix` and `windows`. Gate the module
declarations and imports with `#[cfg(...)]`, and import the selected submodule
as `imp`.

Give each implementation the same interface for the operations the parent
uses. Match names and signatures, and uphold the same caller-facing contract
for behavior, errors, and resource ownership. Keep platform checks and
platform-specific types inside the implementation modules so shared code can
call `imp` directly.

See [the terminal session module](../../src/term/session.rs) for an example.

Run `just check-platform-implementations` to lint platform conditionals and
direct references to `unix` and `windows` in the shared modules listed in that
recipe. Add new shared modules that use `imp` to the list. Builds for each
supported target check that the selected implementation satisfies the shared
call sites. Tests and review check the behavioral contract.

## Tests

* Unit tests live in a separate `tests.rs` file in the directory of the module they test: `src/foo.rs` declares `#[cfg(test)] mod tests;`, and the tests go into `src/foo/tests.rs`. Do not write inline `mod tests { ... }` blocks.
* Files named `tests.rs` are excluded from coverage, so test code never affects coverage numbers.
* `src/main.rs` has no module directory of its own. Put logic that needs testing into a library module and test it there.
* Integration tests that run the `termframe` binary live in `tests/integration/`, with a module per area. Run the binary through [`Termframe::new`](../../tests/integration/support/termframe.rs), which overlays the bundled configuration with [local synthetic fonts](../../assets/test/input/fonts/offline.toml) and removes inherited `TERMFRAME_*` variables except `TERMFRAME_DEBUG_LOG*`.
  The helper sets `TERMFRAME_CONFIG_DIR` to a nonexistent directory on all platforms so the user's themes and window styles can't override the bundled ones.
  To test custom themes or window styles, set `TERMFRAME_CONFIG_DIR` to a temporary configuration directory as in [the theme tests](../../tests/integration/themes.rs).
  Like `tests.rs` files, integration tests are excluded from coverage.
* Golden tests render the inputs in `assets/test/input/*.ansi` and compare the result in dark and light mode with `assets/test/output/dark/*.svg` and `assets/test/output/light/*.svg`. They embed the local fonts so that checkout paths cannot affect the SVG. Regenerate the fixtures with `uv run --script assets/test/input/fonts/generate.py` after changing the generator or the icons in `lsd.ansi`.

If golden tests fail because SVG styles contain carriage returns, run
`git ls-files --eol templates` from the repository root. Older Windows
checkouts can show `w/crlf` even with `attr/text eol=lf` because pulling
the LF rule leaves unchanged templates on disk.

Move the `templates` directory outside the checkout as a backup, then run
`git restore --worktree -- templates` to recreate it from the index.
Check that each template now shows `w/lf`, reapply any local edits from
the backup with LF endings, and rerun `just test`.
