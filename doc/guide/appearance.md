# Custom themes and windows

[Browse the gallery](https://pamburus.github.io/termframe/) or make your own theme.

Create these subfolders in your [user configuration folder](configuration.md). Copy an example, edit it and select it by name.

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

[Bundled themes](https://pamburus.github.io/termframe/) track [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes). Only the default `one-double` is guaranteed to remain available. For other themes, save a local copy of the [theme file](https://github.com/pamburus/termframe/tree/main/assets/themes).
