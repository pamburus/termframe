# Update schemas, documentation and screenshots

## Configuration schemas

The JSON schemas in `schema/json` are generated from the Rust deserialization types.
After changing a configuration field or constraint, run
`just generate-schemas` and commit the refreshed schemas.
CI checks that the published schemas match the generated ones.

## User guide

Edit the Markdown chapters in [doc/guide](../guide/SUMMARY.md).
Keep redirects for existing chapter URLs in `doc/book.toml`.

- Run `just test-guide` to check the installation page and search index.
  Pages renders `install.md` with Jinja in a temporary copy. It sets
  `${VERSION}` from the release tag and omits text between
  `<!-- if not published -->` and `<!-- endif -->`. Local previews
  use the Markdown directly.
- Run `just guide` for live reload while editing the book.
- Run `just guide-build` to write the static book to `target/guide`.
- Run `just preview` to build the book and worktree binary, render all
  themes and serve [the combined preview](http://127.0.0.1:8000/termframe/).
  Wait for the serving message. Stop with Ctrl+C to remove the temporary
  site. Restart to pick up changes.

Before changing publication triggers, run `just replay-pages`. It checks
which events start the build and prints the accepted cases without deploying.

### Pages maintenance

GitHub Pages publishes the guide at `/termframe/` and the release gallery
at `/termframe/themes/` after Release succeeds on the default branch or
the release merge-back PR merges. For a documentation fix between releases,
dispatch the theme gallery workflow from main with a blank tag.

## README screenshots

Run `just screenshots` after changing the renderer, fonts, CLI help or sample scripts.
Commit the updated SVGs with the change. Both `just ci` and Linux CI run
`just check-screenshots` to compare fresh renders with all six files in the checkout without overwriting local edits.
Each screenshot embeds only the font subsets it needs.

| Recipe | Input | Light and dark outputs |
| --- | --- | --- |
| `just help` | The current build’s `--help` | `doc/help-*.svg` |
| `just sample` | `scripts/sample` | `doc/sample-*.svg` for reduced motion |
| `just dusk` | `doc/guide/wave.py` | `doc/guide/dusk-*.svg` animations |

## Offline integration fonts

Run `just generate-integration-fonts` when changing the font sources or the characters
used by the golden screenshots. This recipe downloads pinned revisions and
writes renamed WOFF2 and TrueType subsets and their licenses to `assets/test/input/fonts`.
FixtureText uses JetBrains Mono, FixtureBraille uses Cascadia Mono and the
FixtureIcons files use Symbols Nerd Font Mono. TestColor and TestBitmap use
Noto Color Emoji from Google Fonts and the Noto Emoji project, respectively.
Keep the synthetic fonts from
`just generate-fonts` for tests of font internals.

Run the recipe twice and check that the second run leaves the diff unchanged.
Review all eight SVGs under `assets/test/output` after refreshing the goldens.
The integration tests use the committed subsets without downloading fonts.
