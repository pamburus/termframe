# Animate a wave with Python

Generate a four-second loop with [uv](https://docs.astral.sh/uv/) and [termframe](install.md). Each of the 40 frames draws a colored wave above an ANSI palette and text samples.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="dusk-dark.svg" />
  <img src="dusk-light.svg" alt="A colorful wave above terminal palettes and text styles" />
</picture>

## Generate the recording

[Download wave.py](wave.py) or copy the source below. Run it in the folder where you saved it.

```sh
uv run --script wave.py > dusk.cast
```

<details>
<summary>Python source</summary>

```python
{{#include wave.py}}
```

</details>

## Render the animation

With termframe on your path, render both light and dark versions at 10 frames per second.

```sh
(
  for mode in dark light; do
    termframe --config - --cast dusk.cast --title 'pacific dusk' \
      --mode "$mode" --embed-fonts --subset-fonts \
      --font-size 16 --fps 10 --max-idle 0.1 \
      -o "dusk-$mode.svg" || exit 1
  done
)
```

Open **dusk-dark.svg** or **dusk-light.svg** in a browser to watch the loop.

To change the colors, edit the RGB stops in the script’s `gradient` function and run both steps again.
