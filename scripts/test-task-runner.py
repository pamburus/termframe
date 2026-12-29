# /// script
# requires-python = ">=3.12"
# dependencies = ["packaging==26.4"]
# ///
"""Exercise recipe subprocess boundaries with tools provided by a fixture."""

import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tomllib

from packaging.requirements import Requirement
from packaging.specifiers import SpecifierSet
from tempfile import TemporaryDirectory


if not __debug__:
    raise SystemExit("Run the task tests with Python assertions enabled.")


def check_python_lint(runner, root):
    # Keep Git writes in the fixture and ignore user-wide exclusion rules.
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", XDG_CONFIG_HOME=str(root))
    subprocess.run(["git", "init", "-q"], cwd=root, env=env, check=True)

    def lint(diagnostic=None):
        result = subprocess.run(
            [runner, "lint-python"], cwd=root, env=env, capture_output=True, text=True
        )
        output = result.stdout + result.stderr
        if diagnostic is None:
            assert result.returncode == 0, output
        else:
            assert result.returncode != 0 and diagnostic in output, output
        return output

    lint("no Python scripts")
    script = root / "build/ci/sample script.py"
    script.parent.mkdir(parents=True)
    invalid = b"import os\nprint(missing_name)\n"
    script.write_bytes(invalid)
    lint("F821")
    assert script.read_bytes() == invalid
    script.write_text("print('ok')")
    other = root / "scripts/sample.py"
    other.parent.mkdir()
    other.write_text("print(missing_name)")
    subprocess.run(["git", "add", "scripts", "build"], cwd=root, env=env, check=True)
    assert "scripts/sample.py" in lint("F821")
    other.write_text("print('ok')")
    (root / ".gitignore").write_text("ignored.py\n")
    (root / "scripts/ignored.py").write_bytes(invalid)
    lint()
    assert not (root / ".ruff_cache").exists()
    script.unlink()
    lint("E902")


def open_script(name, flags):
    # A script can be replaced between enumeration and open. Never wait
    # for a pipe writer or follow a final symlink on POSIX.
    return os.open(name, flags | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_NOFOLLOW", 0))


def check_script_metadata():
    files = subprocess.check_output([
        "git", "ls-files", "-z", "--cached", "--others", "--exclude-standard",
        "--", "*.py", "scripts/sample",
    ]).split(b"\0")
    for name in filter(None, files):
        path = Path(os.fsdecode(name))
        try:
            if not stat.S_ISREG(path.lstat().st_mode):
                raise ValueError(f"{path}: expected a regular script file")
            with open(path, encoding="utf-8", opener=open_script) as script:
                if not stat.S_ISREG(os.fstat(script.fileno()).st_mode):
                    raise ValueError(f"{path}: expected a regular script file")
                lines = script.read().splitlines()
        except FileNotFoundError:
            # The index still names files removed or renamed before staging.
            continue
        starts = [i for i, line in enumerate(lines) if line == "# /// script"]
        assert len(starts) == 1, f"{path}: expected one PEP 723 script block"
        start = starts[0] + 1
        assert "# ///" in lines[start:], f"{path}: unclosed script block"
        end = lines.index("# ///", start)
        block = lines[start:end]
        assert all(line == "#" or line.startswith("# ") for line in block), path
        metadata = tomllib.loads("\n".join(line[2:] for line in block))
        assert isinstance(metadata.get("requires-python"), str) and metadata["requires-python"], path
        assert isinstance(metadata.get("dependencies"), list), path
        try:
            SpecifierSet(metadata["requires-python"])
            for dependency in metadata["dependencies"]:
                assert isinstance(dependency, str), path
                Requirement(dependency)
        except ValueError as error:
            raise AssertionError(f"{path}: invalid script metadata: {error}") from error


def test_script_metadata(root):
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    script = root / "original.py"
    script.write_text('# /// script\n# requires-python = ">=3.12"\n# dependencies = []\n# ///\n')
    subprocess.run(["git", "add", script.name], cwd=root, check=True)
    script = script.rename(root / "renamed.py")

    def scan(error=None):
        result = subprocess.run(
            ["uv", "run", "--script", Path(__file__).resolve(), "--metadata-only"],
            cwd=root, timeout=10, capture_output=True, text=True,
        )
        if error is None:
            assert result.returncode == 0, result.stderr
        else:
            assert result.returncode != 0 and error in result.stderr, result.stderr

    scan()
    valid = script.read_text()
    for invalid in (valid.replace(">=3.12", "3.12"), valid.replace("[]", '["bad => 1"]')):
        script.write_text(invalid)
        scan("renamed.py: invalid script metadata")
    script.write_text("pass\n")
    scan("renamed.py: expected one PEP 723 script block")
    if hasattr(os, "mkfifo"):
        script.unlink()
        os.mkfifo(root / "pipe")
        script.symlink_to("pipe")
        scan("renamed.py: expected a regular script file")


def main(runner):
    check_script_metadata()
    if runner == "--metadata-only":
        return
    with TemporaryDirectory() as directory:
        test_script_metadata(Path(directory))
    public = set(subprocess.check_output(["just", "--summary"], text=True).split())
    recipes = json.loads(subprocess.check_output(["just", "--dump", "--dump-format", "json"]))["recipes"]
    private = {name for name, recipe in recipes.items() if recipe["private"]}
    private_guides = {}
    for guide in (Path("CONTRIBUTING.md"), *Path("doc/guidelines").glob("*.md")):
        documented = set(re.findall(r"`just ([a-z][a-z-]*)", guide.read_text(encoding="utf-8")))
        for name in documented - public:
            assert guide != Path("CONTRIBUTING.md") and name in private, (guide, name)
            assert name not in private_guides, (name, private_guides[name], guide)
            private_guides[name] = guide
    assert private_guides.get("validate-regressions") == Path("doc/guidelines/fixes.md")

    # CI runs this fixture on Linux. Windows uses the native recipe smoke check.
    if os.name == "nt":
        return

    with TemporaryDirectory() as directory:
        check_python_lint(runner, Path(directory))

    with TemporaryDirectory() as directory:
        root = Path(directory)
        tools = {
            "rustup": """case "$*" in
  show) echo 'Default host: fixture-host' ;;
  'toolchain list') printf '%s\n' "$TOOLCHAINS" ;;
  'toolchain install nightly --component rustfmt') echo install >> "$LOG" ;;
  'which --toolchain '*)
    [ "${MISSING_RUSTFMT:-}" != "$3" ] ;;
  'component add --toolchain '*) echo "component:$4" >> "$LOG" ;;
  *) exit 99 ;;
esac
""",
            "cargo": """printf '%s\n' "$*" >> "$LOG.args"
printf '%s\n' "$1" >> "$LOG"
printf '%s\\0' "$@" > "$ARGV"
""",
            "arch-lint": """[ "${ARCH_LINT_ON_PATH:-}" = yes ] || exit 1
if [ "${1:-}" = --version ]; then
  echo 'arch-lint 0.13.1'
else
  echo 'arch-lint on PATH' >> "$LOG"
fi
""",
            "uv": """if [ -n "${ARCH_LINT:-}" ]; then exec "$ARCH_LINT"; fi
echo 'provisioning interpreter' >&2
printf '%s' "$PYTHON"
echo uv >> "$LOG"
""",
        }
        toml_tool = """if [ "${0##*/}" = taplo ]; then test "$RUST_LOG" = info; fi
printf '%s\\0' "$@" >> "$ARGV"
printf '\\0' >> "$ARGV"
"""
        toml_tool += """if [ "${SCAN_MODE:-}" = empty ]; then exit 0; fi
if [ "${0##*/}" = taplo ]; then
  if [ "${SCAN_MODE:-}" = fallback ]; then
    echo ' WARN taplo:load_config: invalid configuration file' >&2
  fi
  echo ' INFO taplo:lint_files:collect_files: found files total=1 excluded=0 files=["sample.toml"]' >&2
else
  echo '1 file linted successfully' >&2
fi
if [ "${SCAN_MODE:-}" = failed ]; then exit 2; fi
"""
        tools.update(tombi=toml_tool, taplo=toml_tool)
        tools["node"] = "exit 1"
        tools["npm"] = """
printf '%s\\0' "$@" > "$ARGV"
if [ "${SCAN_MODE:-}" = empty ]; then
  echo 'Linting: 0 files'
else
  echo 'Linting: 1 file'
fi
if [ "${SCAN_MODE:-}" = failed ]; then exit 2; fi
"""
        for name, body in tools.items():
            tool = root / name
            tool.write_text("#!/bin/sh\nset -eu\n" + body)
            tool.chmod(0o755)

        log = root / "calls"
        argv = root / "argv"
        python = str(root / "Pythön With Spaces")
        env = os.environ | {
            "PATH": os.pathsep.join([str(root), os.environ["PATH"]]),
            "LOG": str(log),
            "ARGV": str(argv),
            "PYTHON": python,
        }

        # Only the fixture Cargo is visible. Bootstrap binstall before Nextest.
        subprocess.run([runner, "test", "test"], env=env | {"PATH": str(root)}, check=True)
        assert (root / "calls.args").read_text().splitlines() == [
            "install cargo-binstall --locked",
            "binstall cargo-nextest --no-confirm",
            "nextest run --workspace --all-targets --all-features",
        ]

        for toolchains, expected in (
            (
                "nightly-2026-12-01-fixture-host\nnightly-2026-12-12-fixture-host\n"
                "nightly-2026-12-19-foreign-host",
                ["+nightly-2026-12-12-fixture-host"] * 2,
            ),
            (
                "nightly-fixture-host\nnightly-2026-12-12-fixture-host",
                ["+nightly-fixture-host"] * 2,
            ),
            ("nightly-foreign-host", ["install", "+nightly-fixture-host", "+nightly-fixture-host"]),
        ):
            log.write_text("")
            subprocess.run(
                [runner, "fmt-check-rust", "fmt-check-rust"],
                env=env | {"TOOLCHAINS": toolchains},
                check=True,
            )
            assert log.read_text().splitlines() == expected

        log.write_text("")
        subprocess.run(
            [runner, "fmt-check-rust", "fmt-check-rust"],
            env=env | {
                "TOOLCHAINS": "nightly-2026-12-12-fixture-host",
                "MISSING_RUSTFMT": "nightly-2026-12-12-fixture-host",
            },
            check=True,
        )
        assert log.read_text().splitlines() == [
            "component:nightly-2026-12-12-fixture-host",
            "+nightly-2026-12-12-fixture-host",
            "+nightly-2026-12-12-fixture-host",
        ]

        log.write_text("")
        subprocess.run(
            [runner, "fmt-check-rust", "fmt-check-rust"],
            env=env | {
                "TOOLCHAINS": "nightly-2026-12-01-fixture-host\nnightly-2026-12-12-fixture-host",
                "MISSING_RUSTFMT": "nightly-2026-12-12-fixture-host",
            },
            check=True,
        )
        assert log.read_text().splitlines() == ["+nightly-2026-12-01-fixture-host"] * 2

        cached = root / "target/task-tools/arch-lint-0.13.1/bin/arch-lint"
        cached.parent.mkdir(parents=True)
        cached.write_text('#!/bin/sh\necho "cached arch-lint" >> "$LOG"\n')
        cached.chmod(0o755)
        log.write_text("")
        subprocess.run(
            [runner, "check-architecture", "check-architecture"],
            cwd=root,
            env=env | {"ARCH_LINT_VERSION": "0.13.1"},
            check=True,
        )
        assert log.read_text().splitlines() == ["cached arch-lint"]

        log.write_text("")
        subprocess.run(
            [runner, "check-architecture", "check-architecture"],
            cwd=root,
            env=env | {
                "ARCH_LINT_VERSION": "0.13.1",
                "ARCH_LINT_ON_PATH": "yes",
                "ARCH_LINT": str(root / "stale-arch-lint"),
            },
            check=True,
        )
        assert log.read_text().splitlines() == ["arch-lint on PATH"]

        log.write_text("")
        subprocess.run([runner, "color-table", "color-table", "One Double", "Dark"], env=env, check=True)
        assert log.read_text().splitlines() == ["uv", "run"]
        forwarded = argv.read_bytes().decode().rstrip("\0").split("\0")
        assert forwarded[-3:] == ["--", python, "scripts/color-table.py"]
        for option, expected in (
            ("--mode", "dark"),
            ("--theme", "one-double"),
            ("--title", "One Double (Dark)"),
            ("--output", "doc/color-table-one-double-dark.svg"),
        ):
            assert forwarded[forwarded.index(option) + 1] == expected

        # Record each screenshot invocation even though the renderer clears its environment.
        exe = root / "target/debug/termframe"
        exe.parent.mkdir(parents=True)
        exe.write_text('#!/bin/sh\nprintf "%s\\0" "$@" >> "$0.args"\nprintf "\\0" >> "$0.args"\nprintf svg\n')
        exe.chmod(0o755)
        screenshot_env = env | {"CARGO_TARGET_DIR": str(root / "target")}
        (root / "doc/guide").mkdir(parents=True)
        for task, args in (("help-for", ["dark"]), ("sample-for", ["dark"]), ("dusk", [])):
            subprocess.run([runner, task, task, *args], cwd=root, env=screenshot_env, check=True)
        calls = Path(f"{exe}.args").read_bytes().decode().split("\0\0")
        assert len(calls) == 5 and not calls[-1]
        for call, output in zip(calls, ("doc/help-dark.svg", "doc/sample-dark.svg",
                                       "doc/guide/dusk-dark.svg", "doc/guide/dusk-light.svg")):
            args = call.split("\0")
            assert (root / output).read_text() == "svg"
            for option in ("--embed-fonts", "--subset-fonts"):
                assert args[args.index(option) + 1] == "true"
            if "sample" in output:
                assert args[-4:] == ["--", python, "scripts/sample", "dark"]
            if "dusk" in output:
                assert not Path(args[args.index("--cast") + 1]).exists()

        sample = root / "doc/sample-dark.svg"
        sample.write_text("local edit")
        generate = [runner, "sample-for", "sample-for", "dark"]
        renderer = exe.read_text()
        exe.write_text("#!/bin/sh\nprintf partial\nexit 1\n")
        result = subprocess.run(generate, cwd=root, env=screenshot_env, capture_output=True)
        assert result.returncode != 0 and sample.read_text() == "local edit"
        exe.write_text(renderer)
        target = sample.rename(root / "unrelated")
        sample.symlink_to(target)
        result = subprocess.run(generate, cwd=root, env=screenshot_env, capture_output=True)
        assert result.returncode != 0 and sample.is_symlink() and target.read_text() == "local edit"

        theme_checkout = root / "theme-checkout"
        themes = theme_checkout / "assets/themes"
        themes.mkdir(parents=True)
        (themes / "One Double.toml").write_text("original")
        (themes / "upstream.toml").write_text("old upstream")
        theme_bin = theme_checkout / "bin"
        theme_bin.mkdir()
        for name, body in {
            "git": "exit 0",
            "rsync": """if [ "$2" = --delete ]; then
    printf %s 'new upstream' > "$4/upstream.toml"
    printf %s 'new theme' > "$4/added.toml"
else
    cp -R "$2." "$3"
fi
""",
            "cargo": """test "$1" = tidy-themes
if [ "${EDIT_THEMES:-}" = yes ]; then
    printf %s 'local edit' > 'assets/themes/One Double.toml'
    printf %s 'new local file' > assets/themes/local.toml
fi
""",
        }.items():
            tool = theme_bin / name
            tool.write_text("#!/bin/sh\nset -eu\n" + body)
            tool.chmod(0o755)
        theme_env = env | {"PATH": os.pathsep.join([str(theme_bin), env["PATH"]])}
        update = [runner, "update-themes", "update-themes"]
        result = subprocess.run(
            update, cwd=theme_checkout, env=theme_env | {"EDIT_THEMES": "yes"},
            capture_output=True,
        )
        assert result.returncode != 0 and b"theme files changed during staging" in result.stderr
        assert (themes / "One Double.toml").read_text() == "local edit"
        assert (themes / "local.toml").read_text() == "new local file"
        assert (themes / "upstream.toml").read_text() == "old upstream"
        assert not (themes / "added.toml").exists()
        subprocess.run(update, cwd=theme_checkout, env=theme_env, check=True)
        assert (themes / "upstream.toml").read_text() == "new upstream"
        assert (themes / "added.toml").read_text() == "new theme"
        assert (themes / "One Double.toml").read_text() == "local edit"

        nix = root / "nix"
        log.write_text("")
        nix_env = env | {"PATH": str(root)}
        nix_check = [runner, "fmt-check-nix", "fmt-check-nix"]
        nix.mkdir()
        nix.chmod(0o755)
        subprocess.run(nix_check, env=nix_env, check=True)
        assert log.read_text() == ""
        nix.rmdir()
        nix.write_text('#!/bin/sh\nprintf "%s" "$*" > "$LOG"\n')
        # A privileged process can execute a file with any execute bit set.
        for mode in (0o644, 0o601) if os.geteuid() != 0 else (0o644,):
            nix.chmod(mode)
            subprocess.run(nix_check, env=nix_env, check=True)
            assert log.read_text() == ""
        nix.chmod(0o755)
        subprocess.run(nix_check, env=nix_env, check=True)
        assert log.read_text() == "fmt --check"

        asset_checkout = root / "asset-checkout"
        asset_checkout.mkdir()
        subprocess.run(["git", "init", "-q", asset_checkout], check=True)
        assets = asset_checkout / "assets"
        assets.mkdir()
        asset = assets / "fixture"
        asset.write_text("committed")
        screenshots = [
            asset_checkout / f"doc/{stem}-{mode}.svg"
            for stem in ("help", "sample", "guide/dusk")
            for mode in ("dark", "light")
        ]
        for path in screenshots:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("svg")
        subprocess.run(["git", "add", "assets", "doc"], cwd=asset_checkout, check=True)
        subprocess.run(
            ["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.com",
             "-c", "commit.gpgsign=false", "commit", "-qm", "Fixture"],
            cwd=asset_checkout,
            check=True,
        )
        check_screenshots = [runner, "check-screenshots", "check-screenshots"]
        calls_log = Path(f"{exe}.args")
        calls_log.write_bytes(b"")
        subprocess.run(check_screenshots, cwd=asset_checkout, env=screenshot_env, check=True)
        rendered = []
        for call in calls_log.read_bytes().decode().split("\0\0"):
            if call:
                args = call.split("\0")
                kind = "guide/dusk" if "--cast" in args else "sample" if "scripts/sample" in args else "help"
                rendered.append(f"{kind}-{args[args.index('--mode') + 1]}.svg")
        assert sorted(rendered) == sorted(path.relative_to(asset_checkout / "doc").as_posix() for path in screenshots)
        for path in screenshots:
            path.write_text("local edit")
            result = subprocess.run(check_screenshots, cwd=asset_checkout, env=screenshot_env, capture_output=True)
            assert result.returncode != 0 and path.name.encode() in result.stderr
            assert path.read_text() == "local edit"
            path.write_text("svg")
        exe.write_text("#!/bin/sh\nprintf changed\n")
        result = subprocess.run(check_screenshots, cwd=asset_checkout, env=screenshot_env, capture_output=True)
        assert result.returncode != 0 and b"help-dark.svg is out of date" in result.stderr
        assert all(path.read_text() == "svg" for path in screenshots)

        # Correctly regenerated outputs can be checked before or after staging.
        for path in screenshots:
            path.write_text("changed")
        subprocess.run(check_screenshots, cwd=asset_checkout, env=screenshot_env, check=True)
        subprocess.run(["git", "add", "doc"], cwd=asset_checkout, check=True)
        subprocess.run(check_screenshots, cwd=asset_checkout, env=screenshot_env, check=True)

        check_assets = [runner, "check-assets", "check-assets"]
        subprocess.run(check_assets, cwd=asset_checkout, env=env, check=True)
        asset.write_text("changed")
        for staged in (False, True):
            if staged:
                subprocess.run(["git", "add", "assets"], cwd=asset_checkout, check=True)
            result = subprocess.run(check_assets, cwd=asset_checkout, env=env, capture_output=True)
            assert result.returncode != 0 and b"assets/fixture" in result.stdout
            assert b"the build changed the assets" in result.stderr

        asset.write_text("committed")
        result = subprocess.run(check_assets, cwd=asset_checkout, env=env, capture_output=True)
        assert result.returncode != 0 and b"assets/fixture" in result.stdout
        subprocess.run(["git", "add", "assets"], cwd=asset_checkout, check=True)
        (assets / "new file").write_text("generated")
        result = subprocess.run(check_assets, cwd=asset_checkout, env=env, capture_output=True)
        assert result.returncode != 0 and b"Untracked generated path: assets/new file" in result.stderr

        checkout = root / "checkout"
        checkout.mkdir()
        (checkout / "tombi.toml").write_text(
            'toml-version = "v1.0.0"\n[[schemas]]\npath = "local schema.json"\ninclude = ["forced.toml"]\n'
        )
        fallback = checkout / "tools/tasks/anything.json"
        fallback.parent.mkdir(parents=True)
        fallback.write_text("{}")
        schema = checkout / "local schema.json"
        schema.write_text('{"type":"object","properties":{"key":{"type":"boolean"}}}')
        (checkout / ".taplo.toml").touch()
        (checkout / ".markdownlint.json").write_text("{}\n")
        subprocess.run(["git", "init", "-q", checkout], check=True)
        global_ignore = root / "global-ignore"
        global_ignore.write_text(".codex/\n")
        subprocess.run(
            ["git", "config", "core.excludesFile", global_ignore], cwd=checkout, check=True
        )
        (checkout / ".gitignore").write_text("local.toml\nforced.toml\n")
        (checkout / ".codex").mkdir()
        for name in (
            ".codex/config.toml", "local.toml", "forced.toml", "file [one].toml", "deleted.toml",
        ):
            (checkout / name).write_text("key = true\n")
        subprocess.run(["git", "add", "-f", "--", "forced.toml", "deleted.toml"], cwd=checkout, check=True)
        (checkout / "deleted.toml").unlink()
        for task, operation in (("check-tombi", "lint"), ("check-taplo", "check"), ("fmt-toml", "format")):
            argv.write_bytes(b"")
            subprocess.run([runner, task, task], cwd=checkout, env=env, check=True)
            forwarded = argv.read_bytes().decode().rstrip("\0").split("\0")
            prefix = [operation, "--offline", "--"]
            if task == "check-taplo":
                prefix = [operation, "--config", ".taplo.toml", "--colors", "never", "--schema"]
                split = forwarded.index("")
                mapped, others = forwarded[:split], forwarded[split + 1:]
                assert mapped == [*prefix, schema.resolve().as_uri(), "--", str(checkout.resolve() / "forced.toml")]
                assert others[:len(prefix)] == prefix
                assert others[len(prefix)] == fallback.resolve().as_uri()
                assert others[len(prefix) + 1] == "--"
                assert {Path(path).name for path in others[len(prefix) + 2:]} == {
                    "file [[]one[]].toml", "tombi.toml", ".taplo.toml",
                }
                continue
            assert forwarded[:len(prefix)] == prefix
            assert {Path(path).name for path in forwarded[len(prefix):]} == {
                "file [[]one[]].toml", "forced.toml", "tombi.toml", ".taplo.toml",
            }

        # Exercise the fallback even where CI has preinstalled Tombi.
        restricted = root / "without-tombi"
        restricted.mkdir()
        (restricted / "git").symlink_to(shutil.which("git"))
        uv = restricted / "uv"
        uv.write_text("""#!/bin/sh
set -eu
test "$1 $2 $3 $4 $5 $6" = "tool run --isolated --from tombi==1.12.8 tombi"
shift 6
exec "$SCANNER" "$@"
""")
        uv.chmod(0o755)
        argv.write_bytes(b"")
        subprocess.run(
            [runner, "check-tombi", "check-tombi"], cwd=checkout, check=True,
            env=env | {"PATH": str(restricted), "SCANNER": str(root / "tombi")},
        )
        assert argv.read_bytes().startswith(b"lint\0--offline\0--\0")

        with (checkout / "tombi.toml").open("a") as config:
            config.write('[[schemas]]\npath = "theme.json"\ninclude = ["themes/*.toml"]\n')
        theme_schema = checkout / "theme.json"
        theme_schema.write_text('{"type":"object"}')
        (checkout / "themes").mkdir()
        themes = [checkout / "themes" / name for name in ("one.toml", "two.toml")]
        for theme in themes:
            theme.write_text("key = true\n")
        argv.write_bytes(b"")
        subprocess.run([runner, "check-taplo", "check-taplo"], cwd=checkout, env=env, check=True)
        batches = argv.read_bytes().decode().rstrip("\0").split("\0\0")
        by_schema = {}
        for record in batches:
            args = record.split("\0")
            by_schema[args[args.index("--schema") + 1]] = set(args[args.index("--") + 1:])
        paths = {str(theme.resolve()) for theme in themes}
        assert by_schema[theme_schema.resolve().as_uri()] == paths
        assert paths.isdisjoint(by_schema[fallback.resolve().as_uri()])

        markdown = [runner, "lint-markdown", "lint-markdown"]
        scan_env = env | {"MARKDOWNLINT_VERSION": "0.24.2"}
        subprocess.run(markdown, cwd=checkout, env=scan_env, check=True)
        forwarded = argv.read_bytes().decode().rstrip("\0").split("\0")
        assert "*.{md,markdown}" in forwarded
        assert "doc/guidelines/*.md" in forwarded
        for task in ("check-tombi", "check-taplo", "lint-markdown"):
            for mode, diagnostic in (
                ("empty", b"did not report scanning any files"),
                ("failed", b"exited with exit status: 2"),
            ):
                result = subprocess.run(
                    [runner, task, task], cwd=checkout,
                    env=scan_env | {"SCAN_MODE": mode}, capture_output=True,
                )
                assert result.returncode != 0 and diagnostic in result.stderr, result
        result = subprocess.run(
            [runner, "check-taplo", "check-taplo"], cwd=checkout,
            env=env | {"SCAN_MODE": "fallback"}, capture_output=True,
        )
        assert result.returncode != 0 and b"taplo rejected its configuration" in result.stderr

        for executable, task in (("tombi", "check-tombi"), ("taplo", "check-taplo")):
            if shutil.which(executable):
                (checkout / "local.toml").write_text("broken = [\n")
                (checkout / ".codex/config.toml").write_text("broken = [\n")
                subprocess.run([runner, task, task], cwd=checkout, check=True, capture_output=True)
                visible = checkout / "file [one].toml"
                visible.write_text("broken = [\n")
                result = subprocess.run([runner, task, task], cwd=checkout, capture_output=True)
                assert result.returncode != 0 and b"file [one].toml" in result.stderr
                visible.write_text("key = true\n")

        if shutil.which("taplo"):
            mapped_file = checkout / "forced.toml"
            remote = "#:schema https://example.invalid/editor.json\n"
            visible.write_text(remote + "key = 1\n")
            command = [runner, "check-taplo", "check-taplo"]
            mapped_file.write_text(remote + "key = true\n")
            subprocess.run(command, cwd=checkout, check=True, capture_output=True)
            mapped_file.write_text(remote + "key = 1\n")
            result = subprocess.run(command, cwd=checkout, capture_output=True)
            assert result.returncode and b"boolean" in result.stderr, result.stderr
            mapped_file.write_text(remote + "key = true\n")
            schema.write_text('{"type":"bogus"}')
            result = subprocess.run(command, cwd=checkout, capture_output=True)
            assert result.returncode and b"invalid schema" in result.stderr
            schema.unlink()
            result = subprocess.run(command, cwd=checkout, capture_output=True)
            assert result.returncode and b"missing schema" in result.stderr

        extra = [f"{index:03d}-{'x' * 150}.toml" for index in range(400)]
        for name in extra:
            (checkout / name).write_text("key = true\n")
        argv.write_bytes(b"")
        subprocess.run(
            [runner, "check-tombi", "check-tombi"], cwd=checkout, env=env, check=True
        )
        batches = [
            record.decode().split("\0")
            for record in argv.read_bytes().rstrip(b"\0").split(b"\0\0")
        ]
        assert len(batches) > 1
        for batch in batches:
            assert batch[:3] == ["lint", "--offline", "--"]
            assert sum(len(path.encode("utf-16-le")) // 2 + 3 for path in batch[3:]) <= 64_000
        received = [Path(path).name for batch in batches for path in batch[3:]]
        assert sorted(received) == sorted([*extra, "one.toml", "two.toml", "file [[]one[]].toml", "forced.toml", "tombi.toml", ".taplo.toml"])


if __name__ == "__main__":
    for key in list(os.environ):
        if key.startswith("GIT_"):
            del os.environ[key]
    main(sys.argv[1])
