# Installation

## macOS

Install with Homebrew.

```sh
brew install termframe
```

## Linux

Download the [latest release][release] for x86-64 or ARM64. Choose the archive for your CPU.

### x86-64

```sh
url=https://github.com/pamburus/termframe/releases/latest/download
curl -fsSL "$url/termframe-linux-x86_64-musl.tar.gz" | tar xz termframe
sudo install -m 755 termframe /usr/local/bin/
```

### ARM64

```sh
url=https://github.com/pamburus/termframe/releases/latest/download
curl -fsSL "$url/termframe-linux-arm64-musl.tar.gz" | tar xz termframe
sudo install -m 755 termframe /usr/local/bin/
```

## Windows

Install with Scoop.

```powershell
scoop bucket add pamburus https://github.com/pamburus/scoop-bucket.git
scoop install termframe
```

## Cargo Binstall

[Cargo Binstall](https://github.com/cargo-bins/cargo-binstall) picks a prebuilt binary for Linux, macOS or Windows (x86-64 and ARM64).

<!-- if not published -->

Set `VERSION` to the [release number][release] without the leading `v`.

<!-- endif -->

```sh
cargo binstall --git https://github.com/pamburus/termframe.git \
  --version ${VERSION} --strategies crate-meta-data termframe
```

## Build from source

```sh
cargo install --locked --git https://github.com/pamburus/termframe.git
```

## Check the installation

```sh
termframe --version
```

[Capture a command](screenshots.md) or [record a session](recordings.md).

[release]: https://github.com/pamburus/termframe/releases/latest
