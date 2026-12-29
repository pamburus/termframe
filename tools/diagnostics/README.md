# Window style diagnostic experiment (#1193)

Decision before migration: dispatch by input shape at the two shared
boundaries (mode keys versus uniform input, sequence versus single map).
Track the selected Serde path, retain derived structs and enforce domain
rules in the value types before rendering. Use TOML's existing source
tree only on error. Keep native JSON and YAML causes and available positions.
This also covers adaptive fill and stroke without color-specific recovery.

## Reproduce

Copy this directory into `tools/` in a clean archive of 64062449 (#1192).
Copy the archive's root `Cargo.lock` into the copied directory. From
`tools/diagnostics` in that archive, run the following in Bash or Zsh.
Each run uses a fresh target directory in the archive and builds for
the host. The subshell stops on any failed build, measurement or probe.
Discard the archive and its build artifacts after the experiment.

```bash
(
    set -eo pipefail
    host=$(rustc -vV | sed -n 's/^host: //p')
    out=$(mktemp -d ./target.XXXXXXXX)
    probe="$out/$host/release/diagnostics"
    for features in "" garde jsonschema; do
        printf 'Features %s\n' "${features:-baseline}"
        cargo build --target "$host" --target-dir "$out" --release --features "$features"
        wc -c "$probe"
        cargo tree --target "$host" -e normal --features "$features" --prefix none | sort -u | grep -v ' (\*)' | wc -l
        "$probe"
    done
)
```

Rust 1.100.1, macOS, TOML 1.2.3, serde_path_to_error 0.1.20,
garde 0.23 and jsonschema 0.67 without default features.
Build times in the table are one rebuild per variant with dependencies
cached. For comparison, the first experiment (before refining schema
branch selection) took 50.10 s to prepare the common dependencies with an
empty driver, then 1.12, 1.46 and 15.45 s respectively in a shared target
directory including feature-specific dependencies. Timings are indicative.
One process each, first failing call includes initialization, then mean
of 1000 calls per input in driver order, including error string formatting.

| Loader | stripped bytes | normal packages delta | build s | first zero µs | zero µs | string µs | valid µs | bad fill µs |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| #1192 | 1400464 | 0 | 1.57 | 161 | 3.06 | 2.91 | 2.09 | 1.02 |
| garde subset | 634400 | +6 | 0.67 | 88 | 3.47 | 3.48 | 2.36 | 1.10 |
| #1192 + schema | 6121248 | +24 | 1.15 | 2513 | 13.15 | 13.49 | 2.15 | 10.86 |

Sizes are for the loader drivers. The garde subset uses a simplified
model instead of linking termframe, so its smaller binary cannot predict
CLI savings. Package counts measure the Cargo normal dependency graph
(405 baseline packages including path tracking), before dead code removal.
The schema probe adds 4,720,784 bytes over the identical baseline driver.

| Input | #1192 | garde | schema paths and byte spans |
|---|---|---|---|
| zero | overlay.dark layer 2: the radii of an ellipse must be positive (2:1) | overlay.dark[0][1].ellipse.rx: lower than … | /overlay/dark/1/ellipse/rx 117..118 |
| 'oops' | overlay.dark layer 2: expected a finite number (2:1) | overlay: data did not match any variant of untagged enum Mode | /overlay/dark/1/ellipse/rx 117..123 (two leaves) |
| numeric dark fill | untagged enum Value | fill: untagged enum Mode | /fill/dark 32..34 (15 leaves) |

The derived model needs dive annotations at each level, custom traversal
to remove tuple indices and separate checks for ordering and finite floats.
It still loses malformed input before validation. A schema can reuse editor
constraints. At each anyOf the probe prefers branches that entered an
actual child over ones rejecting the container, then falls back on
competing paths. This heuristic cannot prove branch intent. Even one
path can have many contradictory explanations. Neither schema validation
nor JSON normalization reliably represents non-finite TOML or gradient
ordering. Never use schema disagreement to veto a successful load.

The approach borrows [Cargo's shape dispatch](https://github.com/rust-lang/cargo/blob/master/crates/cargo-util-schemas/src/manifest/mod.rs)
and separates source lookup from checks as in [cargo-deny](https://github.com/EmbarkStudios/cargo-deny/blob/main/src/bans/cfg.rs).
Keep [Taplo-style schema validation](https://taplo.tamasfe.dev/cli/usage/validation.html)
for editors and CI. Test paired schema and loader bounds to detect drift.
Only the focused loader handles complete files. The probes compare button
fragments. Renaming the generated definition breaks external JSON pointers
ending in /definitions/BlurredEllipse. Update them to /definitions/EllipseOverlay.
No repository consumer outside the generated file uses that pointer.

## Implementation check

The shared loader uses serde_path_to_error and leaves source formatting
to each native parser. No second pass or schema compilation is needed.
The ticket fixture reports `overlay.dark[1].ellipse.rx` at line 6, column
24 for both values. The causes are `must be positive, got 0` and
`expected a finite number`. The same decoder handles uniform and adaptive colors throughout window
styles. `CssColor` owns string validation and editor completions for every
theme and window style, including optional colors and palette entries.
`PositiveNumber`, `NonNegativeNumber` and `Percentage` own their bounds.
`GradientStops` checks ordering across pairs. Theme schema references to `#/definitions/HexColor`
now use `#/definitions/CssColor`. The final model uses
`Selective<Vec<EllipseOverlay>>`. Objects always select a strict mode pair.
A uniform value must be a scalar or an array. This removes key inspection,
replay of the first field and the single-layer alternative from the probe.
The former `#/definitions/Layers` schema is now an inline array of
`#/definitions/EllipseOverlay`. See the [migration example](../../doc/guide/appearance.md#button-overlays).

The asset loader preserves scalar types for every field. YAML numbers
reach Serde before any narrowing or conversion to strings. TOML runs each
seed inside the parser callback so errors keep the scalar span. JSON uses
its native typed decoder, including for string-encoded map keys. Use
`Load::from_buf` for these guarantees. Calling a parser directly bypasses
the loader. The separate layered settings loader is unchanged.

Cross-stop ordering needs a seed to
check each offset while TOML still has its scalar span. This is extra
code for the cross-field rule, shared by all modes and layer shapes.

## Cost of adding a model

The [chart fixture](../../src/config/tests/composition.rs) declares two
ordinary structs. Their fields combine optional color lists, mode selection, bounded numbers and ordered pairs. Both structs derive
Deserialize and JsonSchema. Neither needs field adapters, validation code
or a loader change. Return to the root of the checkout containing this
refactor (the chart fixture is absent from the #1192 archive). Run
`cargo test --lib config::tests::composition` there to check all three
input formats. A decrease in the second coordinate of the
second point reports `tracks.dark[0].points[1][1]` at TOML line 8, column 23.

Use `Ordered<T>` for ascending values with ties, or
`Ordered<[T; 2], ByIndex<1>>` to check the second component of each pair.
The schema describes the items. Comparing adjacent values remains a loader
check. Numeric bounds use integer endpoints and values convertible to f64.
