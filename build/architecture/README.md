# Rust module dependencies

These checks enforce the ownership decisions in #978 under #993. Run
`cargo install arch-lint-cli --version 0.13.1 --locked` and then
`just check-architecture`. The Linux CI test job runs the same check. It
parses Rust source independently of target configuration, including Windows
branches and test modules. The local run takes less than one second on macOS
once the tool is installed.

## Active import and scope rules

| Activation | Source | Forbidden destination | Permitted example |
| --- | --- | --- | --- |
| #986, #987, #990, #1033 | `src/render/artwork/screen.rs` and `src/render/artwork/screen/` (including #1039) | Playback, animated composition, cast, workflows and configuration parsing (including full Settings) | `render/svg/animation.rs` consumes `CapturedPlayback` and calls the shared compositor |
| #1072 | Shared artwork, SVG exporter, PNG exporter | Artwork depending on either exporter, or one exporter depending on the other | Both exporters consume `render::artwork` |
| #992, #1037 | Capture, cast decoding and still/cast workflows | Process stdin selection | `main.rs` supplies stdin; `app::input` opens selected files; the live recorder owns terminal I/O |
| #986 | `src/animation.rs` and `src/animation/` | `crate::render`, including SVG and CSS | `render/svg/animation.rs` imports `CapturedPlayback` |
| #980, #1008 | `src/app/screenshot.rs` and `src/app/screenshot/` | Animation workflow (`app::animate` and the root compatibility path) | Animation uses the neutral `appearance::Appearance`, as does screenshot |
| #980, #1008 | `src/app/animate.rs` and `src/app/animate/` | Screenshot workflow (`app::screenshot`) | Screenshot uses `term::ScreenRef`; animation playback can use the same type |

Playback owns timing. The renderer consumes timed screens. The two workflows
share neutral inputs and the executable dispatches to both. The
`animate::Appearance` compatibility re-export stays valid.

The check points to the source location and names the intended owner. The
stdin source scope excludes the live recorder and its workflow adapter. A missing source anchor fails the check. When
moving a module, update its file scope and fixtures with the move.

## Contracts to carry forward

| Activation | Check | Ownership and migration |
| --- | --- | --- |
| #979, #974, #1011 | Visibility and behavioral tests | `main.rs:30` owns the binary-private termination module. Keep signal and logging setup, exit status and reporting in the executable. Keep caller cancellation, returned errors and live status notices available. |
| #992, #980, #983 | Signature and behavioral tests | The application opens readers and retains source identity and recovery context. Cast consumes a reader. Test file and stdin acquisition and recovery independently. |
| #984 | Visibility and import rule | PTY creation now lives in `src/term/session.rs:28`. Terminal's legacy `CommandBuilder` dependency at `src/term.rs:10` belongs to terminal/session ownership until the compatibility run method can delegate without a PTY-specific argument. Recorder and session can manage PTYs. |
| #981, #985, #987 | Signature restriction | Screen painters take prepared fonts and visual state. Rendering owns the legacy `Rc<Settings>` field at `src/render.rs:51` until compatibility callers use focused painter options. Font preparation and shared artwork may inspect the complete capture. |
| #986, #989, #990 | Signature and behavioral tests | Composition takes timed screens and prepared layers. SVG owns CSS and shared resources. Window rendering owns geometry. Animation owns FPS and transitions. |
| #1007 | Signature and behavioral tests | Request dimensions govern initial and fitted sizing. Shared dimensions may live in neutral values. |
| #1009 | Behavioral tests | Recorder and execution consume structured argv. Titles and prompts may use the same data for display. |
| #1010 | Signature and behavioral tests | Reusable parsing accepts invocation defaults. Exercise two invocations in both orders. |

## Tool comparison

On the playback fixture examples in `check.py`, arch-lint 0.13.1 and
ast-grep 0.51.4 with `playback.yml` found direct imports, grouped imports,
renamed imports, re-exports and qualified calls, including nested and
cfg-gated code. Both allowed the unrelated `crate::other::render` import and
the permitted reverse direction. Both missed a root alias in a subsequent
import and a path emitted by a macro. The sibling fixture rejected
`use super::animate::Options;` under screenshot with arch-lint, while the
compatibility re-export passed. The ast-grep prototype only targets the
playback destination.

Arch-lint supplies file scoping and import-tree handling from a declarative
configuration. Ast-grep needs Rust tree patterns for each import form. Try
the prototype with `ast-grep scan -r build/architecture/playback.yml --stdin`
and a playback fixture as stdin. The gate uses arch-lint.

Glob resolution, indirect re-exports, external module files, low-level
input wrappers and macro expansion need semantic checking.
Carry those cases into the Dylint evaluation in #997. Keep sizing, output
recovery and timing semantics in behavioral tests.
