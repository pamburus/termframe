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

## SVG palette

Termframe writes colors directly by default. Keep this default for viewers
that cannot resolve CSS variables.

Use `--var-palette` to put the palette in the terminal element's `style`
attribute. Each animation frame carries its own colors. To enable this in
your [configuration file](configuration.md), set the following option.

```toml
[rendering.svg]
var-palette = "inline"
```

| Command line | Configuration | Output |
| --- | --- | --- |
| `--var-palette=off` or `--var-palette=false` | `"off"` or `false` | Direct colors |
| `--var-palette=inline`, `--var-palette=true` or `--var-palette` | `"inline"` or `true` | CSS variables on each terminal |
| `--var-palette=stylesheet` | `"stylesheet"` | CSS variables in a `<style>` block |

Choose `stylesheet` if you edit the CSS rules produced by earlier versions.
For any mode, [isolate each SVG](screenshots.md) when embedding it in HTML.

## Offline SVG

Embed fonts for readers without network access. Subsetting includes only the glyphs used in the image.

```sh
termframe --embed-fonts --subset-fonts -o version.svg -- termframe --version
```

Subsetting keeps color layers and palettes (COLR/CPAL), PNG bitmap strikes
(CBDT/CBLC with index formats 1 and 3 and image formats 17–19) and the
substitutions that form emoji sequences. The SVG viewer must support the embedded color format. For color
fonts with other bitmap formats, SVG or sbix glyphs, CFF outlines, AAT substitutions
or variable axes, termframe embeds the complete face, which can increase the file size.

When embedded fonts cover the terminal text, termframe can omit unused font
families from the SVG. It keeps the configured `monospace` fallback. If your
viewer blocks embedded fonts, keep the full fallback list in its original
order with this setting in your [configuration file](configuration.md).
It applies to still and animated SVGs without embedding extra font files.

```toml
[rendering.svg]
trim-font-families = false
```

## Custom themes and windows

Create these subfolders in your [user configuration folder](configuration.md#configuration-folders). Copy an example, edit it and select it by name.

| Subfolder | Examples |
| --- | --- |
| `themes/` | [Dual mode](https://github.com/pamburus/termframe/blob/main/assets/themes/One%20Double.toml) · [Dark only](https://github.com/pamburus/termframe/blob/main/assets/themes/One%20Double%20Dark.toml) |
| `window-styles/` | [macOS](https://github.com/pamburus/termframe/blob/main/assets/window-styles/macos.toml) · [Sequoia](https://github.com/pamburus/termframe/blob/main/assets/window-styles/macos-sequoia.toml) · [Compact](https://github.com/pamburus/termframe/blob/main/assets/window-styles/compact.toml) |

Both accept TOML, YAML (.yaml or .yml) and JSON.

For editor validation and completion outside the checkout, add the matching
directive at the top of the copied TOML file or replace the existing directive.

**Themes**

```toml
#:schema https://raw.githubusercontent.com/pamburus/termframe/main/schema/json/theme.schema.json
```

**Window styles**

```toml
#:schema https://raw.githubusercontent.com/pamburus/termframe/main/schema/json/window-style.schema.json
```

```sh
termframe --list-themes=dark
termframe --list-window-styles
termframe --list-fonts
termframe --list-syntax-themes
```

[Bundled themes](themes/) track [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes). Only the default `one-double` is guaranteed to remain available. For other themes, save a local copy of the [theme file](https://github.com/pamburus/termframe/tree/main/assets/themes).

## Button overlays

Each button draws its overlay ellipses in array order. Use an array even for
a single ellipse. For example, this button uses the same overlay in both modes.

```toml
[[window.buttons.items]]
offset = 10
overlay = [{ ellipse = { rx = 5, ry = 5 }, color = "red", blur = 1 }]
```

For separate modes, replace the `overlay` line with an inline table containing
both arrays. An empty array draws no ellipses in that mode.

```toml
overlay = { light = [], dark = [{ ellipse = { rx = 5, ry = 5 }, color = "red", blur = 1 }] }
```

To migrate an older style, keep the ellipse fields, including any blur.

- For a single inline ellipse, put brackets around its table as shown above.
- For a mode pair, keep the outer table. Wrap each single ellipse under
  `light` or `dark` separately. Leave existing arrays unchanged.
- For a single ellipse written as a TOML table, double the brackets around
  its header, for example `[[window.buttons.items.overlay.dark]]`. Keep
  single brackets on a header that groups the two modes.
