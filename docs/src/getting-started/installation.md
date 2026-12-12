# Installation

## Requirements

- **Latest stable Rust** (only required to build from source; install via [rustup](https://rustup.rs) and run `rustup default stable`).
- **macOS**, **Linux**, or **Windows**.

## From source

Install directly from GitHub `main` (recommended):

```sh
cargo install --git https://github.com/muhammad-fiaz/portless --branch main
```

The binary lands in `~/.cargo/bin/portless` (or `%USERPROFILE%\.cargo\bin\portless.exe` on Windows).

To install from a local checkout:

```sh
cargo install --path .
```

## Verify

```sh
portless --version
# -> portless 0.0.0
```

## Trust the local CA

```sh
portless trust
```

This adds the locally generated certificate authority to your OS trust store so
that browsers accept `https://*.localhost` certificates without warnings. You
will be prompted for your password (sudo / UAC) on first run.

## Uninstall

```sh
# Stop the proxy and remove CA trust
portless clean

# Remove the binary
cargo uninstall portless    # or `rm /usr/local/bin/portless`
```

## Next

- [Quick Start](./quick-start.md)
- [Why Portless](./why-portless.md)
