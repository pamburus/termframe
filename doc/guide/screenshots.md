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

### Split font families

In a family or its fallback, mix ordinary paths or URLs with files restricted
to Unicode ranges. For example, to load a separate file for Greek letters:

```toml
[[fonts]]
family = "Example Mono"
files = [
    "latin.woff2",
    { source = "greek.woff2", unicode-range = "U+0370-03FF, U+1F00-1FFF" },
]
```

Use a comma-separated list of single code points (`U+41`) or inclusive
ranges with one to six hexadecimal digits per endpoint, up to `U+10FFFF`.
Wildcards are unsupported. Plain strings remain unrestricted.

Termframe skips restricted files unless their range intersects the text
for that family, including visible screenshot titles and all recording
frames. Overlapping files still need the actual glyph. For otherwise
equivalent faces the first matching file wins. SVG includes the declared
`unicode-range` on each used restricted face.

### Replacing PNG files

Use a private directory for sensitive screenshots. Allow file creation and replacement, and keep the directory and destination type stable during export.

* Regular files are replaced atomically. Open handles and other hard links retain the previous file.
* Unix mode bits carry over. Ownership and access control lists follow the rules for new files.
* On Windows, staged images inherit directory permissions. A read-only destination can prevent replacement.
* If a process is killed, remove any leftover `.termframe-*` staging directory only after the process exits.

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
