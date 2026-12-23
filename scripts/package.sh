#!/bin/sh
# Builds dist/: a .deb, a portable .tar.gz and their checksums. The version is the one in Cargo.toml.
set -eu
cd "$(dirname "$0")/.."
name=penguin-notes
id=io.github.fahathshaik.penguin-notes
arch=$(dpkg --print-architecture)

cargo build --release --locked
version=$(./target/release/$name --version | cut -d' ' -f3)
echo "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cat LICENSE assets/LICENSE > "$stage/copyright"
python3 scripts/notices.py >> "$stage/copyright"
mkdir -p dist
rm -f dist/$name* dist/SHA256SUMS

# bin/ and share/, laid out to be copied into /usr or ~/.local.
tree() {
    install -Dm755 target/release/$name "$1/bin/$name"
    install -Dm644 assets/penguin.svg "$1/share/icons/hicolor/scalable/apps/$id.svg"
    install -Dm644 packaging/$id.desktop "$1/share/applications/$id.desktop"
    install -Dm644 packaging/$id.metainfo.xml "$1/share/metainfo/$id.metainfo.xml"
    install -Dm644 "$stage/copyright" "$1/share/doc/$name/copyright"
}

portable="$name-$version-linux-$(uname -m)"
tree "$stage/$portable"
install -m644 README.md "$stage/$portable/"
tar -C "$stage" --owner=0 --group=0 -czf "dist/$portable.tar.gz" "$portable"

deb="$stage/deb"
tree "$deb/usr"
mkdir -p "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" <<CONTROL
Package: $name
Version: $version
Architecture: $arch
Section: utils
Priority: optional
Maintainer: FahathShaik <129723395+FahathShaik@users.noreply.github.com>
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= 2.39), libgcc-s1, libfontconfig1, libvulkan1, libwayland-client0, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0
Recommends: mesa-vulkan-drivers, xdg-desktop-portal, xdg-utils
Homepage: https://github.com/FahathShaik/penguin-notes
Description: Local Markdown notes and tasks for Linux
 Write notes, tables and tasks in plain Markdown files that stay in a folder
 you choose.
CONTROL
dpkg-deb --root-owner-group --build "$deb" "dist/${name}_${version}_$arch.deb"

cd dist
sha256sum $name* > SHA256SUMS
