# Animated recordings

## Convert a recording

Use an asciicast v2 or v3 file from asciinema or termsvg. Conversion works without installing a recorder.

```sh
termframe --cast session.cast -o demo.svg
```

Open **demo.svg** directly in a browser to select text. Playback loops without JavaScript. The reduced-motion rule shows the last frame in supporting viewers. Embedded images may behave differently.

No recording handy? [Generate a wave with Python](sample.md).

## Record live

On Unix, install asciinema 3 and start a session. Type `exit` or press Ctrl+D to save the animation.

```sh
termframe --record -o demo.svg
```

## Adjust playback

Skip the first five seconds and shorten long pauses. The earlier output still sets up the first visible screen.

```sh
termframe --cast session.cast --start-at 5 --max-idle 1 \
  --fps 10 --crossfade 0.5 -o demo.svg
```

| Option | Effect |
| --- | --- |
| `--start-at` | Start at this timestamp in seconds. |
| `--max-idle` | Cap pauses and set how long the final frame stays visible. |
| `--fps` | Sample the screen this many times per second. |
| `--crossfade` | Blend over a fraction of the frame interval, from 0 to 1. |

## Recording tips

**Read from stdin** and set a title. File inputs default to the filename.

```sh
termframe --cast - --title "Build" -o build.svg < build.cast
```

**Record one command** on Unix with asciinema 3.

```sh
termframe --record -o history.svg -- git log --oneline -10
```

Without a command, asciinema runs its configured default, usually your shell. If export fails after recording, use the temporary recording path printed by termframe to retry with `--cast`.

| Symptom | What to do |
| --- | --- |
| Grid too large | Record in a smaller terminal. The header fixes the grid for the entire replay. |
| Too many captured screens | Reduce the frame rate, skip an introduction or record a smaller grid. |
| Large SVG | Lower the frame rate. Unchanged rows and identical consecutive screens already share artwork. |
| Missing fonts offline | Embed and subset URL fonts with `--embed-fonts --subset-fonts`. |
| Conflicting options | Omit the command, width, height, timeout, prompt and show-command options when converting a cast. |

Replay uses output events from asciicast [v2](https://docs.asciinema.org/manual/asciicast/v2/) or [v3](https://docs.asciinema.org/manual/asciicast/v3/). It supports alternate-screen switching (DEC 1049). Resize events and inline images are ignored.

Crossfades blend screen content and recorded background changes. The window and shadow stay fixed. Set playback defaults in your configuration file.

```toml
[animation]
fps = 10
crossfade = 0.5
max-idle = 2
max-capture-size = "256m"
```

`max-capture-size` limits the estimated memory used by retained animation
frames. The default is 256 MiB. Write the size as a string. Units are
case-insensitive and use powers of 1024. For example, `"512k"`, `"256 MiB"`
and `"1.5g"` specify 512 KiB, 256 MiB and 1.5 GiB. A string of digits
counts bytes. The size must round to at least one byte.

Replay counts reserved frame slots and each retained screen’s rows, cells,
attributes and text.
Consecutive identical samples share a frame. The estimate excludes allocator
overhead, the input recording and rendering memory, so the process can use
more than this amount. The separate limits of 2 million cells per screen
and 8 million cells across captured screens still apply.
