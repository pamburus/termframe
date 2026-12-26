# Getting started

Turn a command into a screenshot or a terminal session into a looping SVG.

[Install termframe](https://github.com/pamburus/termframe#installation) · [Browse the theme gallery](https://pamburus.github.io/termframe/)

## Take your first screenshot

Run this in a Git repository. Open **history.svg** to see the command and its output.

```sh
termframe --show-command -W auto -H auto -o history.svg -- git log --oneline -5
```

Change the extension to **.png** for a raster image. [Choose a size and resolution →](screenshots.md)

## Animate a session

Export a recording from asciinema or termsvg.

```sh
termframe --cast session.cast -o demo.svg
```

[Record live or adjust playback →](recordings.md)

## Make it yours

Pick a [theme and window style](appearance.md), then [save your settings](configuration.md) to reuse them across commands.
