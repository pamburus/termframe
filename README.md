# 📸 termframe [![Build Status][ci-img]][ci] [![Coverage Status][cov-img]][cov] [![Release][release-img]][release]

SVG and PNG screenshots and animated SVGs for your terminal.

termframe renders command output as SVG or PNG screenshots and replays asciicast v2 or v3 recordings as animated SVGs. On Unix, it can also capture a live terminal session using asciinema 3 and export it as an animated SVG.

## Key features

* Comprehensive ANSI style support:
  * Bold, dimmed (faint), italic, underlined, and strikethrough text.
  * Text with reversed background/foreground colors.
  * Full range of colors: basic 16 palette, 256 xterm palette, and 24-bit truecolor.
* Optional font embedding for enhanced customization.
* Dark and light mode compatibility.
* Extensive theme collection from [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes), see [bundled themes](#bundled-themes).
* Support for custom themes, refer to [custom themes](#custom-themes).
* Flexible configuration system, see [configuration files](#configuration-files).
* Customizable [window styles](assets/window-styles/macos.toml), see [custom window styles](#custom-window-styles).

## Sample

<p align="center">
    <picture>
    <source media="(prefers-color-scheme: dark)" srcset="doc/sample-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="doc/sample-light.svg" />
    <img alt="screenshot" src="doc/sample-dark.svg" />
    </picture>
</p>

## Installation

### Cargo Binstall

Install a prebuilt binary from [GitHub Releases](https://github.com/pamburus/termframe/releases) using [Cargo Binstall](https://github.com/cargo-bins/cargo-binstall). Set `VERSION` to the release number without the leading `v`.

```sh
cargo binstall --git https://github.com/pamburus/termframe.git --version VERSION --strategies crate-meta-data termframe
```

Prebuilt binaries are available for x86-64 and ARM64 on Linux (GNU and musl), macOS, and Windows. Cargo Binstall detects your target automatically. Use `--targets` to select a specific build, such as `x86_64-unknown-linux-musl`.

### macOS

* Install using [homebrew](https://brew.sh) on macOS

  ```sh
  brew install termframe
  ```

### Linux

* Download and extract using `curl` and `tar` on Linux (x86_64)

    ```sh
    curl -sSfL -o /usr/local/bin/termframe https://github.com/pamburus/termframe/releases/latest/download/termframe-linux-x86_64-musl.tar.gz | tar xz
    ```

* Download and extract using `curl` and `tar` on Linux (arm64)

    ```sh
    curl -sSfL -o /usr/local/bin/termframe https://github.com/pamburus/termframe/releases/latest/download/termframe-linux-arm64-musl.tar.gz | tar xz
    ```

* Install using [cargo](https://www.rust-lang.org/tools/install)

    ```sh
    cargo install --locked --git https://github.com/pamburus/termframe.git
    ```

### Windows

* Install using [scoop](https://scoop.sh)

    ```sh
    scoop bucket add pamburus https://github.com/pamburus/scoop-bucket.git
    scoop install termframe
    ```

* Download latest release from [download page](https://github.com/pamburus/termframe/releases/latest)

## Usage

* Run a command and save the output to an SVG file

    ```sh
    termframe -o hello.svg -- echo "Hello, World"
    ```

* Redirect output of a command to termframe

    ```sh
    echo "Hello, World" | termframe -o hello.svg
    ```

* Save a still terminal screen as a PNG

    ```sh
    printf 'Hello, World\n' | termframe -o hello.png
    ```

    A `.png` extension selects PNG. Other filenames and standard output default
    to SVG. Use `-f` or `--format` to override the filename or pipe a PNG to
    another program. Animations require SVG.

    ```sh
    printf 'Hello, World\n' | termframe -f png > hello.png
    ```

    `--scale` multiplies pixel width, height and resolution. The defaults
    `--scale 2` and `--base-dpi 72` produce a 144 DPI PNG. Changing only
    `--base-dpi` affects the resolution metadata and leaves the pixels unchanged.

    PNG exports replace regular output files atomically and require permission to
    create and replace entries in the destination directory. Keep that directory
    and the destination entry's type stable until the export finishes.
    A replacement carries forward the existing Unix mode bits. On Windows, exporting
    over a read-only destination can fail and leave the existing file in place.
    Ownership and access control lists follow the rules for newly created files.
    On Windows, staged images also inherit directory permissions. Use a private
    destination directory for sensitive screenshots.
    Open handles and other hard links continue to refer to the previous file.
    A process killed during publication can leave a `.termframe-*` staging directory.
    Once the export process has exited, that directory can be removed.

    PNG and SVG output use the same terminal artwork and configured fonts.
    PNG export runs in-process and requires no browser runtime.
    For consistent glyph coverage, set the preferred family order in
    `font.family` for terminal text and in the window style's
    `window.title.font.family` for the title. A `[[fonts]]` entry can
    declare a `fallback` with its own `family` and `files`. Termframe
    inserts that family after its parent unless it already has an
    explicit position in the stack. When the stack includes a generic family
    such as `monospace` or `sans-serif`, PNG export can also use installed
    color and outline fonts for glyphs the stack could not render.

* Use auto-sizing to determine optimal dimensions based on command output

    ```sh
    # Auto-detect both width and height
    termframe --width auto --height auto -o output.svg -- command

    # Width between 80 and 120 columns, height auto-detected
    termframe -W 80..120 -H auto -o output.svg -- command

    # Width between 80 and 200 columns, step of 4, initial 120
    # Height auto-detected, initial 40
    termframe -W 80..200:4@120 -H @40 -o output.svg -- command
    ```

* Render an asciicast recording as an animated SVG

    ```sh
    termframe --cast recording.cast -o demo.svg
    ```

## Animated recordings

`--cast` replays an [asciicast v2](https://docs.asciinema.org/manual/asciicast/v2/)
or [v3](https://docs.asciinema.org/manual/asciicast/v3/)
recording (asciinema, termsvg) instead of running a command. The recording is
replayed into an internal terminal and each captured screen is rendered with the
configured font, theme and window style, then combined into one SVG that
contains all frames and the animation. The result needs no JavaScript and its
text stays selectable. URL-backed fonts remain external unless `--embed-fonts`
is enabled.

The terminal size comes from the recording header; `--width`, `--height` and a
command are rejected together with `--cast`, as are `--timeout`,
`--show-command` and `--command-prompt`. Use `--cast -` to read from stdin.
For a file, the window title defaults to its name. Set either input's title
with `--title`.

On Unix, `--record` starts an interactive asciinema 3 session and writes the SVG
when the session ends. It streams the recording through a private pipe. Add
`-- COMMAND [ARGS...]` to record a specific command. Without one, asciinema runs
its default command, which is your shell unless its configuration sets another.
In a shell, press Ctrl+D or type `exit` to end the session. If the SVG cannot be
rendered or written after the session ends, the recording is saved to a file in
the temporary directory and its path is shown, so it can be rendered again with
`--cast`.

```sh
termframe --record --fps 10 --crossfade 1 -o demo.svg
```

The following playback options work with `--cast` and `--record`. Run `termframe --help=long` for their defaults and limits.

| Option | Description |
| ------ | ----------- |
| `--fps <FPS>` | Sample the terminal at this many frames per second. Identical consecutive samples share a frame. |
| `--crossfade <FRACTION>` | Blend consecutive terminal screens over a fraction of the sampling interval. Range: `0` (off) to `1`. |
| `--max-idle <SECONDS>` | Cap playback pauses, and hold the final screen this long before the animation loops. |
| `--start-at <SECONDS>` | Start playback at this recording timestamp. Earlier output establishes the starting screen. |

The defaults of `--fps`, `--crossfade` and `--max-idle` come from the `[animation]` section of the [configuration file](#configuration-files), as `fps`, `crossfade` and `max-idle`.

Crossfades blend terminal content and any recorded changes to the default
background color. A constant background is drawn once, and the window and
shadow stay fixed. Viewers who prefer reduced motion see the final screen.

Limitations:

* Only output events affect the rendered screen, so
  the recorded terminal size is fixed for the whole animation.
* The terminal grid size is limited. A recording with a larger terminal is
  rejected with the limit in the error message; record it again in a smaller
  terminal.
* The total size of the captured screens is limited. If a recording reaches
  this limit, lower `--fps`, use `--start-at` to skip earlier playback, or
  record a smaller terminal.
* Frames share unchanged text rows and window artwork. Recordings with many
  distinct screens can still produce large files. Lower `--fps` to capture fewer
  frames.
* Terminal features that the SVG renderer does not support, such as inline
  images, are not rendered. Replay supports alternate-screen switching via
  DEC mode 1049.
* Fonts loaded from URLs are referenced rather than embedded by default, so an
  offline viewer may substitute them. Use `--embed-fonts` for offline font
  fidelity.

> [!NOTE]
> It is recommended to set proper initial values for commands that may use
> terminal capabilities to scale their output or interface depending on the terminal size.

## Configuration

### Configuration files

* Configuration files are automatically loaded if found in predefined platform-specific locations.

    | OS      | System-Wide Location                            | User Profile Location                                           |
    | ------- | ----------------------------------------------- |  -------------------------------------------------------------- |
    | macOS   | /etc/termframe/config.{yaml,toml,json}          | ~/.config/termframe/config.{yaml,toml,json}                     |
    | Linux   | /etc/termframe/config.{yaml,toml,json}          | ~/.config/termframe/config.{yaml,toml,json}                     |
    | Windows | %PROGRAMDATA%\termframe\config.{yaml,toml,json} | %USERPROFILE%\AppData\Roaming\termframe\config.{yaml,toml,json} |

* The path to the configuration file can be overridden using the `TERMFRAME_CONFIG` environment variable or the `--config` command-line option.

  The order in which the configuration files are searched and loaded is as follows:
  * The system-wide location.
  * The user profile location.
  * The location specified by the `TERMFRAME_CONFIG` environment variable (unless the `--config` option is used).
  * The locations specified by the `--config` option (can be specified multiple times).

  If a configuration file is found in multiple locations, the file in each subsequent location overrides only the parameters it contains.

  If `TERMFRAME_CONFIG` or `--config` specifies `-` or an empty string, all default locations and any locations specified by previous `--config` options are discarded. The search for the configuration file locations starts over.

  To disable loading of configuration files and use the built-in defaults, `--config -` can be used.

* All parameters in the configuration file are optional and can be omitted. In such cases, default values will be used.

#### Default configuration file

* [config.toml](assets/config.toml)

#### Terminal Configuration

The `[terminal]` section supports flexible dimension configuration with auto-sizing capabilities:

```toml
[terminal]
# Simple fixed dimensions
width = 80
height = 24

# Auto-detection
width = "auto"
height = "auto"

# Range constraints with auto-detection
width = { min = 80, max = 200 }
height = { min = 24, max = 60 }

# Step alignment (round to nearest multiple)
width = { min = 80, max = 200, step = 10 }

# Initial values (preferred size with fallback to auto-detection)
width = { initial = 120 }
height = { initial = 30 }

# Full specification with all options
width = { min = 80, max = 240, step = 4, initial = 180 }
height = { min = 24, max = 60, initial = 48 }
```

The `initial` value in dimension configuration:

* Serves as the initial/preferred size when no CLI override is provided
* Acts as a fallback when auto-detection fails or produces unreasonable results
* Gets clamped to `min`/`max` constraints if they are also specified
* Enables consistent sizing across different commands and environments
  if the commands scale their output based on terminal size

### Bundled Themes

Browse the [bundled theme gallery](https://pamburus.github.io/termframe/) to preview and compare themes.

Run `termframe --list-themes` to see the bundled themes. They come from [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes) and are kept in sync with it, so any release can add, change, rename or remove a bundled theme. Only the default theme, `one-double`, is guaranteed to stay available. To keep using a theme that may go away, copy its file from [`assets/themes`](assets/themes) into your themes folder as a [custom theme](#custom-themes).

### Custom Themes

You can create custom themes by placing theme files in the `themes` subfolder of your configuration directory.

#### Theme file locations

Create a `themes` folder in your configuration directory:

| OS      | Theme Directory Location                                          |
| ------- | ----------------------------------------------------------------- |
| macOS   | `~/.config/termframe/themes/`                                     |
| Linux   | `~/.config/termframe/themes/`                                     |
| Windows | `%USERPROFILE%\AppData\Roaming\termframe\themes\`                 |

#### Theme file formats

Theme files can be in TOML, YAML, or JSON format. Use the appropriate file extension (`.toml`, `.yaml`, `.yml`, or `.json`).

#### Theme examples

* **Dual mode theme** (supports both dark and light modes): [`assets/themes/One Double.toml`](assets/themes/One%20Double.toml)
* **Single mode theme** (dark mode only): [`assets/themes/One Double Dark.toml`](assets/themes/One%20Double%20Dark.toml)

### Custom Window Styles

You can create custom window styles by placing window style files in the `window-styles` subfolder of your configuration directory.

#### Window style file locations

Create a `window-styles` folder in your configuration directory:

| OS      | Window Styles Directory Location                                  |
| ------- | ----------------------------------------------------------------- |
| macOS   | `~/.config/termframe/window-styles/`                              |
| Linux   | `~/.config/termframe/window-styles/`                              |
| Windows | `%USERPROFILE%\AppData\Roaming\termframe\window-styles\`          |

#### Window style file formats

Window style files can be in TOML, YAML, or JSON format. Use the appropriate file extension (`.toml`, `.yaml`, `.yml`, or `.json`).

#### Window style examples

* **macOS style**, the default, which looks like a macOS 27 Terminal window: [`assets/window-styles/macos.toml`](assets/window-styles/macos.toml)
* **macOS Sequoia style**, which looks like a window from macOS 11 Big Sur through macOS 15 Sequoia and was the default before termframe 0.12: [`assets/window-styles/macos-sequoia.toml`](assets/window-styles/macos-sequoia.toml)
* **Compact style**: [`assets/window-styles/compact.toml`](assets/window-styles/compact.toml)

### Environment variables

* Many parameters that are defined in command-line arguments and configuration files can also be specified by environment variables.

#### Precedence of configuration sources (from lowest priority to highest priority)

* Configuration file
* Environment variables
* Command-line arguments

## Complete set of options and flags

<p align="center">
    <picture>
    <source media="(prefers-color-scheme: dark)" srcset="doc/help-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="doc/help-light.svg" />
    <img alt="screenshot" src="doc/help-dark.svg" />
    </picture>
</p>

[ci-img]: https://github.com/pamburus/termframe/actions/workflows/ci.yml/badge.svg
[ci]: https://github.com/pamburus/termframe/actions/workflows/ci.yml
[cov-img]: https://codecov.io/gh/pamburus/termframe/graph/badge.svg?token=HI21W7NJEE
[cov]: https://codecov.io/gh/pamburus/termframe
[release-img]: https://img.shields.io/github/v/release/pamburus/termframe?sort=semver
[release]: https://github.com/pamburus/termframe/releases/latest
