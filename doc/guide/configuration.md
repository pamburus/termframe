# Configuration files

## Save a preset

Create `docs.toml` with just the settings you want to change.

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

## Configuration folders

[Browse the built-in settings](https://github.com/pamburus/termframe/blob/main/assets/config.toml)

If you copy the built-in TOML file outside the checkout, replace a relative
`#:schema` path with the URL for the [development schema](https://raw.githubusercontent.com/pamburus/termframe/main/schema/json/config.schema.json)
so your editor can validate the new settings.

Use TOML, YAML or JSON. For example, save `config.toml` in the user folder.

| Platform | System folder | User folder |
| --- | --- | --- |
| macOS and Linux | `/etc/termframe/` | `~/.config/termframe/` |
| Windows | `%PROGRAMDATA%\termframe\` | `%USERPROFILE%\AppData\Roaming\termframe\` |

Set `TERMFRAME_CONFIG_DIR` to an absolute path to replace the user folder
on any platform. Put `config.toml`, `themes/` and `window-styles/` directly
in that folder. Empty or relative values are ignored. To use only built-in
settings, themes and window styles, point it at an empty folder and pass
`--config -`.

Later files override only the settings they contain.

1. System configuration
2. User configuration
3. File named by `TERMFRAME_CONFIG` or, if supplied, files named by repeated `--config` options in order
4. Environment variables for individual settings
5. Command-line settings

A dash or empty configuration path clears all preceding locations, including the defaults.

```sh
# Built-in defaults only
termframe --config - -o default.svg -- ls

# Start with the built-ins and layer two files
termframe --config - --config base.toml --config docs.toml -o docs.svg -- ls
```
