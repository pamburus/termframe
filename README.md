# ![termframe](doc/guide/banner.svg)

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
    <source media="(prefers-color-scheme: dark)" srcset="doc/guide/dusk-dark.svg" />
    <img width="742" alt="Terminal sample with a truecolor gradient, ANSI and xterm palettes and styled text" src="doc/guide/dusk-light.svg" />
  </picture>
</p>

[Install](#installation) · [Take a screenshot](#screenshots) · [Animate](#animated-recordings) · [Customize](#appearance) · [Guide](https://pamburus.github.io/termframe/) · [Theme gallery](https://pamburus.github.io/termframe/themes/)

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

[All installation options](https://pamburus.github.io/termframe/install.html) · [Linux ARM64](https://pamburus.github.io/termframe/install.html#arm64) · [Cargo](https://pamburus.github.io/termframe/install.html#build-from-source)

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

[Terminal sizing](https://pamburus.github.io/termframe/screenshots.html#terminal-size) · [PNG scale, DPI and stdout](https://pamburus.github.io/termframe/screenshots.html#png-export)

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

[Recreate the README animation with Python](https://pamburus.github.io/termframe/sample.html) · [Recording tips and limits](https://pamburus.github.io/termframe/recordings.html#recording-tips)

## Embed SVGs in HTML

Open a standalone SVG directly. It needs no wrapper. For ordinary HTML pages,
use an image for each screenshot or recording.

```html
<img src="terminal.svg" alt="Terminal showing the build results">
```

An SVG loaded as an image cannot fetch external resources. If the viewer
might lack a required font, generate the SVG with `--embed-fonts`. For a
custom font, set `family` and `files` in a `[[fonts]]` entry first. A family
name alone gives termframe no file to embed. Add `--subset-fonts` to
include only the glyphs you need.

For inline SVG, **give each image its own shadow root**. These two hosts
use Declarative Shadow DOM and require no JavaScript. Replace each sample
`<svg>…</svg>` with a complete termframe SVG, omitting any XML declaration.

```html
<div>
  <template shadowrootmode="open">
    <svg xmlns="http://www.w3.org/2000/svg" width="200" height="40">
      <rect width="200" height="40" fill="#282c34"/>
      <text x="12" y="25" fill="#dcdfe4" font-family="monospace">$ echo dark</text>
    </svg>
  </template>
</div>
<div>
  <template shadowrootmode="open">
    <svg xmlns="http://www.w3.org/2000/svg" width="200" height="40">
      <rect width="200" height="40" fill="#fafafa"/>
      <text x="12" y="25" fill="#383a42" font-family="monospace">$ echo light</text>
    </svg>
  </template>
</div>
```

Chromium and Firefox may ignore `@font-face` inside a shadow root and
display a fallback font. For reliable custom fonts, declare `@font-face`
in the page stylesheet or use `<img>` with embedded fonts.

If your page pastes multiple SVGs into the same DOM tree, move each into
a separate host as shown above or switch to `<img>` before regenerating
them. Sharing a tree is unsupported. SVGs reuse local IDs, classes and
keyframe names. A wrapping `<div>`, a nested `<svg>` or CSS `@scope` alone
cannot isolate fragment references and keyframes. Font family names stay
shared, so use the same font for a given family across the page.

## Appearance

[Browse themes](https://pamburus.github.io/termframe/themes/) or list them locally. Try a compact window with a custom title.

```sh
termframe --list-themes
termframe --theme one-double --mode dark --window-style compact \
  --title "Recent commits" -o history.svg -- git log --oneline -5
```

[Themes, fonts and windows](https://pamburus.github.io/termframe/appearance.html)

## Configuration

Save a preset as `docs.toml` and reuse it across commands.

```toml
mode = "light"

[terminal]
width = 96
height = "auto"
```

```sh
termframe --config docs.toml -o help.svg -- termframe --help
```

[Configuration files](https://pamburus.github.io/termframe/configuration.html)

## Command reference

[Find options, generate a manual page or set up shell completions](https://pamburus.github.io/termframe/commands.html)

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
