# Workspace lint selection

The Rust workspace enables `clippy::dbg_macro` and
`clippy::allow_attributes_without_reason`. All three members inherit the
policy. The task runner is a separate workspace with its own CI invocation.
Use `just lint` to match CI's warnings-as-errors policy and include
`generate-schemas` and `tidy-themes`.

## Trial on Rust 1.100

The trial used the base at `ef979d64ffa36f5461142cf0d51d7827129ab45b` and
rechecked after removing stale allowances. Counts below deduplicate identical
source locations and diagnostic text across targets within each run. The
Windows and Linux numbers are from x86-64 MSVC and GNU cross-checks
on macOS.

| Rule | macOS | Windows | Linux | Decision |
| --- | ---: | ---: | ---: | --- |
| `dbg_macro` | 0 | 0 | 0 | Enable to catch leftover debugging output. |
| `allow_attributes_without_reason` | 22 before cleanup, 0 after | 0 after cleanup | 0 after cleanup | Enable. Remove obsolete exemptions after the crate hierarchy consolidation (#979). |
| `unused_result_ok` | 4 | 4 | 4 | Defer. All four are PTY reply writes or flushes (#984). |
| `let_underscore_must_use` | 48 | 35 | 48 | Defer. It groups unrelated policies. |
| `print_stdout` | 2 | 2 | 2 | Defer. The font-list CLI output and diagnostic test output are intentional. |
| `cast_possible_truncation` | 18 | 18 | 18 | Defer. Screenshot and terminal size conversions are candidates for separate fixes. The rule missed timing precision loss in the floating-point SVG percentage calculation. |
| `unwrap_used` | 926 | 692 | 913 | Defer. Check production and build-script invariants individually. Test fixture assertions are legitimate, and this lint misses panics from indexing, such as `frames[0]` in SVG assembly. |
| `redundant_clone` | 6 | 6 | 6 | Defer. The SVG glyph and CLI font-loading clones are candidates for a focused cleanup. The rule does not establish whether clones across ownership boundaries are necessary. |
| `unreachable_pub` | 50 | 42 | 50 | Defer. The glyph and tracing helpers are candidates for narrower visibility. The rule does not report every unused item in a public module. |

The discarded results in SVG animation formatting write to an in-memory
`String`. Live animation notifications, process cleanup and diagnostic stderr
writes are best effort. PTY responses have a separate terminal reply policy
(#984). Required document and file writes need to propagate failures (#982).
The trial leaves each sink's error handling intact.

## Warning parity (#939)

Create `examples/lint_probe.rs` in one package at a time. Run
`just lint -p PACKAGE --example lint_probe` with the failing example below,
then replace it with the passing control. Remove the example before moving
to the next package, since `just lint` always checks the workspace. Each
package reports both workspace lints as errors with the failing example.

```rust
#[allow(dead_code)]
fn unused() {}

fn main() {
    let _ = dbg!(1);
}
```

This control passes in each package.

```rust
#[expect(dead_code, reason = "intentional lint probe")]
fn unused() {}

fn main() {
    assert_eq!(2_i32.abs(), 2);
}
```

The root `dbg!` probe also fails with CI's `RUSTFLAGS=-Dwarnings` and
`CARGO_BUILD_WARNINGS=deny`, matching the local result.

## Process exit experiment (#997)

On macOS with Rust and Clippy 1.100, a fixture-local configuration for
`clippy::disallowed_methods` resolved all three tested spellings of
`std::process::exit` to the same function.

| Fixture case | Diagnostic |
| --- | --- |
| Qualified call | Error at `probes.rs:12:9` |
| Imported alias | Error at `probes.rs:16:9` |
| Call through a re-export | Error at `probes.rs:20:9` |
| Local function named `exit` | None |
| Binary entry point with a reasoned `expect` | None |

From the repository root, run this control in a scratch output directory:

```sh
(
  set -e
  out_dir=$(mktemp -d)
  trap 'rm -rf -- "$out_dir"' EXIT
  CLIPPY_CONF_DIR="$PWD/build/process-exit-lint" clippy-driver \
    --edition=2024 --emit=metadata -D warnings --out-dir "$out_dir" \
    build/process-exit-lint/probes.rs
)
```

Repeat with `--cfg probe` to get the three errors in the table. The control
also checks that the entry point's expectation is fulfilled. The current
product entry point calls `process::exit(1)` after reporting a CLI error.

The tested process-exit cases are covered by stock Clippy, so this
experiment stops before the conditional Dylint write-result probe. The
workspace lint policy stays advisory for this experiment. For final document
output, the injected writer in `src/app/tests.rs` exercises write and flush
errors independently, including a write failure that prevents flushing.
Those tests cover behavior that resolving a write method alone cannot prove.
