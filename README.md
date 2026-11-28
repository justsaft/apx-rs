# apx-rs

A Rust rewrite of Vanilla OS's [apx](https://github.com/Vanilla-OS/apx) (CLI) and
[apx-gui](https://github.com/Vanilla-OS/apx-gui) (GTK4 / libadwaita), for Vanilla OS only.
Distrobox stays the engine; nothing of it is reimplemented.

```
crates/apx-core   container, stack and package-manager logic (serde, serde_json, serde_yaml_ng)
crates/apx-cli    the `apx` binary, 35 locales embedded at build time
crates/apx-gui    the `apx-gui` binary (gtk4, libadwaita, vte4)
packaging/        CI workflow for vos-ci-building and Vib module for vanilla-cherry
```

See [docs/DIFFERENCES.md](docs/DIFFERENCES.md) for the rough edges fixed along the way.

## Build and install

Build dependencies (Ubuntu/Debian): `build-essential pkg-config gettext libglib2.0-dev-bin libgtk-4-dev libadwaita-1-dev libvte-2.91-gtk4-dev` and Rust ≥ 1.80.

```
make test
make install PREFIX=/usr DESTDIR=/tmp/stage
```

Runtime: `libgtk-4-1 libadwaita-1-0 libvte-2.91-gtk4-0`, plus the existing `/usr/share/apx` (stacks, package managers, Distrobox).

## Configuration

`/etc/apx/apx.json`, then `~/.config/apx/apx.json`; `APX_CONFIG` overrides the path.
`APX_ALLOW_ROOT=1` disables the refusal to run as root (testing only).

## Release flow

1. Tag this repo (`v0.1.0`).
2. Run **Build apx-rs** in vos-ci-building; it tests, builds amd64/arm64 and publishes `apx-rs-v0.1.0-<arch>.tar.gz` and `SHA256SUMS`.
3. Paste the checksums into `modules/630-apx-rs.yml` in vanilla-cherry.
