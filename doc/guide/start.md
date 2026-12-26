<!-- markdownlint-disable MD041 -->
![termframe](banner.svg)

# Getting started

Turn a command into an SVG or PNG screenshot. Record a terminal session as a looping SVG.

[Install termframe](install.md) · [Browse themes](themes/) · [Command reference](commands.md)

## Take your first screenshot

Capture the installed version and the command that printed it.

```sh
termframe --show-command -W auto -H auto -o version.svg -- termframe --version
```

Open **version.svg** in a browser. Change the extension to **.png** for a raster image.

[Capture styled text, size the window or adjust PNG resolution →](screenshots.md)

## Animate a session

Export a recording from asciinema or termsvg.

```sh
termframe --cast session.cast -o demo.svg
```

[Record live](recordings.md#record-live) · [Adjust playback](recordings.md#adjust-playback) · [Try a Python animation](sample.md)

## Make it yours

Pick a [theme and window style](appearance.md), then [save a preset](configuration.md) to reuse across commands.
