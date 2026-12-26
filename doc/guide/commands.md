# Command line

Use `--` to separate termframe options from a command and its arguments.

```sh
termframe --show-command -o help.svg -- termframe --help
```

## Choose an input

| Input | Example |
| --- | --- |
| Command | `termframe -o files.svg -- ls -la` |
| Standard input | `printf 'Ready\n' \| termframe -o ready.png` |
| Recording | `termframe --cast session.cast -o demo.svg` |
| Live session on Unix | `termframe --record -o demo.svg` |

## Find an option

| Task | Options |
| --- | --- |
| [Size the terminal](screenshots.md#terminal-size) | `-W`, `-H` |
| [Choose the output](screenshots.md#png-export) | `-o`, `--format`, `--scale`, `--base-dpi` |
| [Adjust playback](recordings.md#adjust-playback) | `--start-at`, `--max-idle`, `--fps`, `--crossfade` |
| [Style a window](appearance.md) | `--theme`, `--mode`, `--window-style`, `--title` |
| [Package fonts](appearance.md#offline-svg) | `--embed-fonts`, `--subset-fonts` |
| [Load settings](configuration.md) | `--config` |

## Help and manual

Show the options supported by your installed version or save the manual page.

```sh
termframe --help
termframe --help=long
termframe --man-page > termframe.1
```

## Shell completions

Choose Bash, Elvish, Fish, PowerShell or Zsh. For example, write a Zsh completion file to a directory on your completion path.

```sh
termframe --shell-completions zsh > _termframe
```
