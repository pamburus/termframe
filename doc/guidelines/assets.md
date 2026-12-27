# Update schemas, documentation and screenshots

## Configuration schemas

The JSON schemas in `schema/json` are generated from the Rust deserialization types.
After changing a configuration field or constraint, run
`cargo run --locked -p generate-schemas` and commit the refreshed schemas.
CI checks that the published schemas match the generated ones.

## User guide

Run `python3 build/theme-gallery/test-publishing.py` with `act` and `yq`
to replay the Pages triggers locally without deploying.

GitHub Pages publishes after a successful Release run on the default branch
or after its release merge-back PR merges. For a documentation fix between
releases, run the workflow from main and leave the tag blank to use the
latest published release for the gallery.

```sh
gh workflow run theme-gallery.yml --ref main
```

Edit the Markdown chapters in [doc/guide](../guide/SUMMARY.md). With
[mdBook 0.5.4](https://github.com/rust-lang/mdBook/releases/tag/v0.5.4),
run `mdbook serve doc` for a live preview or `mdbook build doc` to write
the static site to `target/guide`. The GitHub Pages workflow publishes
the guide from main at `/termframe/` and the release gallery at
`/termframe/themes/`. Keep redirects for existing chapter URLs in `doc/book.toml`.

The live preview includes just the book. To follow gallery links locally,
build the book first, then run these commands on Unix with termframe on
your path. The generator requires a new output directory.

```sh
(
  set -e
  mdbook build doc
  preview=$(mktemp -d)
  trap 'rm -rf -- "$preview"' EXIT
  python3 build/theme-gallery/generate.py "$(command -v termframe)" "$preview/termframe" --guide target/guide
  python3 -m http.server 8000 --bind 127.0.0.1 --directory "$preview"
)
```

Open [the combined preview](http://127.0.0.1:8000/termframe/).

## Help screenshots

The README shows the output of `termframe --help` as screenshots in `doc/help-dark.svg` and `doc/help-light.svg`. A change that affects the help output, such as adding, removing or renaming a command-line option or changing its help text, must regenerate them with `just help` and commit the updated files in the same pull request.
