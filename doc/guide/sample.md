# Animate a wave with Python

Recreate the four-second color wave from the [termframe README](https://github.com/pamburus/termframe#readme). Python generates the terminal recording. Termframe renders it as a looping SVG.

## Generate the recording

Run the [sample script](https://github.com/pamburus/termframe/blob/main/scripts/readme-demo.py) from the repository root. It writes 40 frames of colored block characters in asciicast format.

```sh
python3 scripts/readme-demo.py > dusk.cast
```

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
