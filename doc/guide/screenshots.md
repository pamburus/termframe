# Screenshots

Capture a command with its prompt and syntax highlighting, or pipe in styled text. The filename selects the format.

```sh
termframe --show-command -o files.svg -- ls -la
printf '\033[1;32mBuild passed\033[0m\n' | termframe -W auto -H auto -o build.png
```

Use `--command-prompt` for a custom prompt and `--syntax-theme` to color the command.

```sh
termframe --show-command --command-prompt '$ ' --syntax-theme rosepine-moon \
  -o version.svg -- termframe --version
```

## Terminal size

| Goal | Command options | TOML width example |
| --- | --- | --- |
| Fix the grid | `-W 80 -H 24` | `width = 80` |
| Fit the content | `-W auto -H auto` | `width = "auto"` |
| Set bounds | `-W 80..120 -H auto` | `width = { min = 80, max = 120 }` |
| Give the command a starting size | `-W @120 -H @40` | `width = { initial = 120 }` |

For programs that lay out text based on terminal size, start at 120 × 40 and fit the result in steps of four columns.

```sh
termframe -W 80..200:4@120 -H @40 -o help.svg -- termframe --help
```

The same settings work for height. The initial size also serves as a fallback, subject to the bounds.

```toml
[terminal]
width = { min = 80, max = 200, step = 4, initial = 120 }
height = { initial = 40 }
```

## PNG export

A .png filename selects PNG. Other filenames and stdout default to SVG. Use the format flag to override either.

```sh
printf 'Ready\n' | termframe -f png > ready.png
printf 'Ready\n' | termframe --scale 3 --base-dpi 72 -o large.png
```

* **Scale** multiplies pixel dimensions and resolution. The default 2× at 72 DPI produces 144 DPI.
* **Base DPI** changes resolution metadata alone.
* **Rendering** runs in process with the same artwork as SVG. No browser is required.

### Font coverage

Set the family order in `font.family` for terminal text and `window.title.font.family` in the window style for titles.

* Add a `fallback` with its own family and files to a `[[fonts]]` entry. It follows its parent unless explicitly placed elsewhere in the stack.
* Include a generic family such as monospace or sans-serif to let PNG use installed color and outline fonts for missing glyphs.

### Replacing PNG files

Use a private directory for sensitive screenshots. Allow file creation and replacement, and keep the directory and destination type stable during export.

* Regular files are replaced atomically. Open handles and other hard links retain the previous file.
* Unix mode bits carry over. Ownership and access control lists follow the rules for new files.
* On Windows, staged images inherit directory permissions. A read-only destination can prevent replacement.
* If a process is killed, remove any leftover `.termframe-*` staging directory only after the process exits.
