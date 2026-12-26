# ![termframe](doc/banner.svg)

<!-- markdownlint-disable MD033 -->
<p align="center">
  <a href="https://github.com/pamburus/termframe/actions/workflows/ci.yml"><img alt="Build status" src="https://github.com/pamburus/termframe/actions/workflows/ci.yml/badge.svg" /></a>
  <a href="https://codecov.io/gh/pamburus/termframe"><img alt="Coverage" src="https://codecov.io/gh/pamburus/termframe/graph/badge.svg?token=HI21W7NJEE" /></a>
  <a href="https://github.com/pamburus/termframe/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/pamburus/termframe?sort=semver" /></a>
</p>
<!-- markdownlint-enable MD033 -->

<!-- markdownlint-disable-next-line MD033 -->
<h3 align="center">Terminal Screenshots in SVG and PNG · Animated SVG Recordings</h3>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="doc/sample-dark.svg" />
    <source media="(prefers-reduced-motion: reduce)" srcset="doc/sample-light.svg" />
    <source media="(prefers-color-scheme: dark)" srcset="doc/dusk-dark.svg" />
    <img width="742" alt="Terminal sample with a truecolor gradient, ANSI and xterm palettes and styled text" src="doc/dusk-light.svg" />
  </picture>
</p>

[Install](#installation) · [Take a screenshot](#screenshots) · [Animate](#animated-recordings) · [Customize](#appearance) · [Guide](https://pamburus.github.io/termframe/guide/) · [Theme gallery](https://pamburus.github.io/termframe/)

## Installation

**macOS** · Homebrew

```sh
brew install termframe
```

**Linux** · Download the [latest release][release] for x86-64 or ARM64. The commands below target x86-64.

```sh
url=https://github.com/pamburus/termframe/releases/latest/download
curl -fsSL "$url/termframe-linux-x86_64-musl.tar.gz" | tar xz termframe
sudo install -m 755 termframe /usr/local/bin/
```

**Windows** · Scoop

```powershell
scoop bucket add pamburus https://github.com/pamburus/scoop-bucket.git
scoop install termframe
```

<details>
<summary>More options · Linux ARM64, Cargo Binstall and source builds</summary>

**Linux ARM64** · Prebuilt binary

```sh
url=https://github.com/pamburus/termframe/releases/latest/download
curl -fsSL "$url/termframe-linux-arm64-musl.tar.gz" | tar xz termframe
sudo install -m 755 termframe /usr/local/bin/
```

**[Cargo Binstall](https://github.com/cargo-bins/cargo-binstall)** picks a prebuilt binary for Linux, macOS or Windows (x86-64 and ARM64). Replace VERSION with the [release number][release] without the leading v.

```sh
cargo binstall --git https://github.com/pamburus/termframe.git \
  --version VERSION --strategies crate-meta-data termframe
```

**Build from source** · Cargo

```sh
cargo install --locked --git https://github.com/pamburus/termframe.git
```

</details>

## Screenshots

**Run a command** and include the prompt and syntax-highlighted command in the image.

```sh
termframe --show-command -o status.svg -- git status --short
```

**Pipe text** into termframe. The filename selects the format.

```sh
printf '\033[1;32mBuild passed\033[0m\n' | termframe -W auto -H auto -o build.png
```

**Fit the output** or keep a consistent width across screenshots.

```sh
termframe -W auto -H auto -o files.svg -- ls -la
termframe -W 80..120 -H auto -o log.png -- git log --oneline -10
```

[Terminal sizing](https://pamburus.github.io/termframe/guide/screenshots.html#terminal-size) · [PNG scale, DPI and stdout](https://pamburus.github.io/termframe/guide/screenshots.html#png-export)

## Animated recordings

**Convert a recording** from asciinema or termsvg. Both asciicast v2 and v3 work.

```sh
termframe --cast session.cast -o demo.svg
```

**Record live** on Unix with asciinema 3. Type `exit` or press Ctrl+D to save the SVG.

```sh
termframe --record -o demo.svg
```

**Edit the playback** by skipping the first five seconds, shortening pauses and blending frames.

```sh
termframe --cast session.cast --start-at 5 --max-idle 1 \
  --fps 10 --crossfade 0.5 -o demo.svg
```

| Control | Effect |
| --- | --- |
| `--start-at` | Start at this second with the screen already populated. |
| `--max-idle` | Limit pauses and hold the last frame for this many seconds. |
| `--fps` | Sample this many times per second. Lower it for smaller files. |
| `--crossfade` | Blend for part of each frame interval, from 0 (off) to 1 (full). |

The SVG loops without JavaScript. Text stays selectable when opened directly. The SVG includes a reduced-motion rule that shows the last frame. Support varies when embedded.

[Recreate the README animation with Python](https://pamburus.github.io/termframe/guide/sample.html) · [Recording tips and limits](https://pamburus.github.io/termframe/guide/recordings.html#recording-tips)

## Appearance

[Browse themes](https://pamburus.github.io/termframe/) or list them locally. Try a compact window with a custom title.

```sh
termframe --list-themes
termframe --theme one-double --mode dark --window-style compact \
  --title "Recent commits" -o history.svg -- git log --oneline -5
```

| To change | Try |
| --- | --- |
| Window | `--window false` or `--window-style macos-sequoia` |
| Spacing | `--padding 1 --line-height 1.4` |
| Type | `--font-family "JetBrains Mono" --font-size 16` |
| Offline SVG fonts | `--embed-fonts --subset-fonts` |

ANSI styles include **bold**, faint, *italic*, underline, ~~strikethrough~~ and reverse video. Colors range from the 16 ANSI colors through the xterm 256 palette to 24-bit RGB.

## Configuration

**Save a preset** as `docs.toml`. Only include the settings you want to change.

```toml
mode = "light"

[terminal]
width = 96
height = "auto"

[animation]
fps = 10
max-idle = 2
```

```sh
termframe --config docs.toml -o help.svg -- termframe --help
```

[Config locations and precedence](https://pamburus.github.io/termframe/guide/configuration.html) · [Built-in defaults](assets/config.toml) · [Custom themes and windows](https://pamburus.github.io/termframe/guide/appearance.html)

## Command reference

```sh
termframe --help=long
termframe --man-page
termframe --shell-completions zsh
```

<details>
<summary>View the full help screenshot</summary>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="doc/help-dark.svg" />
    <img alt="termframe --help" src="doc/help-light.svg" />
  </picture>
</p>

</details>

[release]: https://github.com/pamburus/termframe/releases/latest
