#!/bin/sh
# Wraps an installed tree (make install DESTDIR=...) into a .deb.
# Usage: build.sh <staged-root> <version> <arch> <output-dir>
set -eu

staged_root=$1
version=$2
architecture=$3
output_dir=$4

package_root=$(mktemp -d)
trap 'rm -rf "$package_root"' EXIT

cp -a "$staged_root"/. "$package_root"/
mkdir -p "$package_root/DEBIAN"

installed_size=$(du -sk "$package_root" | cut -f1)
cat > "$package_root/DEBIAN/control" <<CONTROL
Package: apx-rs
Version: $version
Architecture: $architecture
Maintainer: apx-rs maintainers <noreply@users.noreply.github.com>
Installed-Size: $installed_size
Depends: libgtk-4-1 (>= 4.10), libadwaita-1-0 (>= 1.4), libvte-2.91-gtk4-0
Recommends: podman | docker.io
Replaces: apx, apx-gui
Section: utils
Priority: optional
Homepage: https://github.com/justsaft/apx-rs
Description: Rust rewrite of Vanilla OS apx and apx-gui
 Manage Distrobox-based subsystems with stacks and package managers,
 from the command line (apx) or a GTK4 / libadwaita app (apx-gui).
 Stacks, package managers and the bundled Distrobox under /usr/share/apx
 are provided by the system (Vanilla OS ships them with its apx).
CONTROL

mkdir -p "$output_dir"
dpkg-deb --root-owner-group --build "$package_root" "$output_dir/apx-rs_${version}_${architecture}.deb"
