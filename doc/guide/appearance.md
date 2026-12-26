# Themes and windows

[Browse themes](themes/) or list them locally. Try a compact window with a custom title.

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

## Offline SVG

Embed fonts for readers without network access. Subsetting includes only the glyphs used in the image.

```sh
termframe --embed-fonts --subset-fonts -o version.svg -- termframe --version
```

## Custom themes and windows

Create these subfolders in your [user configuration folder](configuration.md#configuration-folders). Copy an example, edit it and select it by name.

| Subfolder | Examples |
| --- | --- |
| `themes/` | [Dual mode](https://github.com/pamburus/termframe/blob/main/assets/themes/One%20Double.toml) · [Dark only](https://github.com/pamburus/termframe/blob/main/assets/themes/One%20Double%20Dark.toml) |
| `window-styles/` | [macOS](https://github.com/pamburus/termframe/blob/main/assets/window-styles/macos.toml) · [Sequoia](https://github.com/pamburus/termframe/blob/main/assets/window-styles/macos-sequoia.toml) · [Compact](https://github.com/pamburus/termframe/blob/main/assets/window-styles/compact.toml) |

Both accept TOML, YAML (.yaml or .yml) and JSON.

```sh
termframe --list-themes=dark
termframe --list-window-styles
termframe --list-fonts
termframe --list-syntax-themes
```

[Bundled themes](themes/) track [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes). Only the default `one-double` is guaranteed to remain available. For other themes, save a local copy of the [theme file](https://github.com/pamburus/termframe/tree/main/assets/themes).
