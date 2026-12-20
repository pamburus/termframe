# Rust API compatibility for the animation workflow

The published baseline is v0.11.2. Its release shipped the CLI and predates
the animation, cast, and output library modules. The pre-refactor source
baseline is 7290de4 (0.12.0-alpha.9), and the post-#980 recorder baseline is
0b368d1 (0.12.0-alpha.13). Both alpha versions were available from Git
commits between releases. The next release keeps the published SVG writer
interface and adopts the explicit animation workflow introduced through #1037.
Source-pinned alpha callers should migrate before moving their dependency.

| Previous API | Affected versions | Decision and replacement |
| --- | --- | --- |
| `animate::Source`, `animate::Input`, `animate::Request { source, output, title, start_at }` | alpha.9 and alpha.13 | Retire the source enums and `source` field. Construct `Request { output, title, start_at }` and select the operation at the call site. The request remains independent of reader and recorder acquisition. |
| `cli::Opt::animation()` returning an animation request | alpha.9 and alpha.13 | Use the returned source/request pair if integrating with the CLI parser. Library callers can construct the request directly. |
| `animate::Appearance { settings, theme, window, mode }` | alpha.9 and alpha.13 | Keep the path as a re-export of `appearance::Appearance`. Replace `settings` with `drawing: DrawingOptions::from(settings.as_ref())` for an `Rc<Settings>`, and pass `&settings.env` and `settings.animation` separately in `animate::Options`. Preserve the resolved theme, window and mode. |
| `animate::run` with `Input::File` | alpha.9 and alpha.13 | Use `run_file_cast`. It checks destination identity before decoding the input and defaults the title to the file name. |
| `animate::run` with `Input::Stdin` | alpha.9 and alpha.13 | Use `run_redirected_cast`. The caller supplies the reader factory and input identity. An implicit stdin adapter would restore process input acquisition to the workflow and hide information needed for destination preflight. |
| `animate::run` with `Source::Record` | alpha.9 and alpha.13 | Use `record` with the optional command and explicit `Notices`. The command remains the default title when supplied. |
| `animate::run_with_recorder` | alpha.13 | Use `record_with` and `LiveRecorder::new(callback, notices)`; apply `with_backend(name)` when a name is available. The callback still receives the command and the start notification callback. This call records and renders in one operation. Callers that used the old dispatcher for casts should use the appropriate file or redirected playback function. |
| Animation font callback | alpha.9 and alpha.13 | Keep `FnOnce(&str) -> termframe::error::Result<FontOptions>`. It receives the characters used by playback. |
| `cast::parse_file` | alpha.9 and alpha.13 | Retire the file wrapper. Pass a `BufReader<File>` to `cast::parse` for decoding, or use `run_file_cast` to render with destination preflight and path-aware errors. |
| `cast::{parse, record, Recorded}`, `cast::record_with_cancellation` | alpha.9 and alpha.13 (cancellation by alpha.13) | Keep the existing paths and reader or recorder contracts. |
| `render::Options`, `render::svg::Options`, `SvgRenderer::new`, `SvgRenderer::render`, `render::Render` | v0.11.2, alpha.9 and alpha.13 | Keep the legacy options literal and both writer call forms. The screen-aware methods from #1038 coexist with those calls. |

The animation operations are available through both `termframe::animate`
and `termframe::app::animate`. For a redirected regular file, supply the
identity of the actual open input when available. Preflight compares this
handle with the named output, including hard links, before invoking the
reader factory. Preserve explicit titles in `Request::title`. A redirected
reader has no inferred file title. Use `None` for input with no file identity,
such as an in-memory reader.

To retain recording progress on stderr, pass a caller-owned stderr sink to
`Notices::write` as shown in the migration fixture. Use `Notices::Ignore`
for intentionally silent recording. Notice delivery is best effort and
can occur on worker threads.

The [migration fixture](../tests/integration/api/migration.rs) shows file
playback, deferred redirected playback from a caller-owned file, direct
buffered parsing, live recording, and recorder injection. A failed live
render may return a recovery error with the path of a saved cast. The
[legacy SVG fixture](../tests/integration/api/legacy_svg.rs) exercises
the published options literal and both writer forms.

For #998, use the legacy SVG fixture as the compatibility regression input.
Use the migration fixture to pin the supported workflow names, options
literals, callbacks and public paths. The retired alpha interfaces in the
table should be recorded as intentional changes when comparing either
historical alpha baseline.
