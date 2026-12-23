#!/bin/sh
# Builds the packages for this system into dist/: a .deb and a .tar.gz on Linux, a .dmg on macOS,
# an installer and a .zip on Windows (from Git Bash). The version is the one in Cargo.toml.
set -eu
cd "$(dirname "$0")/.."
name=penguin-notes
id=io.github.fahathshaik.penguin-notes
version=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
echo "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p dist
rm -f dist/$name* dist/LICENSES.txt
cat LICENSE assets/LICENSE > "$stage/copyright"
cargo run --quiet --profile quick --locked -p penguin-core --example notices >> "$stage/copyright"

linux() {
    cargo build --release --locked
    arch=$(dpkg --print-architecture)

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
    # What Ubuntu says when it asks for the password for an update.
    install -Dm644 packaging/$id.policy "$deb/usr/share/polkit-1/actions/$id.policy"
    mkdir -p "$deb/DEBIAN"
    cat > "$deb/DEBIAN/control" <<CONTROL
Package: $name
Version: $version
Architecture: $arch
Section: utils
Priority: optional
Maintainer: FahathShaik <129723395+FahathShaik@users.noreply.github.com>
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= 2.39), libgcc-s1, libfontconfig1, libvulkan1, libwayland-client0, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libssl3t64 | libssl3
Recommends: ca-certificates, mesa-vulkan-drivers, pkexec, xdg-desktop-portal, xdg-utils
Homepage: https://github.com/FahathShaik/penguin-notes
Description: Local Markdown notes and tasks for Linux
 Write notes, tables and tasks in plain Markdown files that stay in a folder
 you choose.
CONTROL
    dpkg-deb --root-owner-group --build "$deb" "dist/${name}_${version}_$arch.deb"
}

# One program for Apple and Intel processors. It is signed by nobody: that needs a paid Apple account.
mac() {
    rustup target add aarch64-apple-darwin x86_64-apple-darwin
    # Both at once, so that neither waits while the other links.
    MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin
    app="$stage/disk/Penguin Notes.app/Contents"
    mkdir -p "$app/MacOS" "$app/Resources"
    lipo -create -output "$app/MacOS/$name" target/*-apple-darwin/release/$name
    sed "s/VERSION/$version/" packaging/Info.plist > "$app/Info.plist"
    cp assets/penguin.icns "$app/Resources/"
    cp "$stage/copyright" "$app/Resources/LICENSES.txt"
    codesign --force --sign - "$stage/disk/Penguin Notes.app"
    ln -s /Applications "$stage/disk/Applications"
    # With room to spare: the size macOS works out for itself can be too small.
    size=$(($(du -sm "$stage/disk" | cut -f1) + 50))
    hdiutil create -volname "Penguin Notes" -srcfolder "$stage/disk" -fs HFS+ -size ${size}m -format UDZO "dist/$name-$version-macos.dmg"
}

windows() {
    # Without the C library of Visual Studio, which many computers lack.
    RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked
    cp "$stage/copyright" dist/LICENSES.txt
    "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" -Qp "-DVersion=$version" packaging/windows.iss
    cp target/release/$name.exe "dist/$name.exe"
    (cd dist && 7z a -bso0 "$name-$version-windows-x64.zip" "$name.exe" LICENSES.txt && rm "$name.exe" LICENSES.txt)
}

case $(uname -s) in
    Linux) linux ;;
    Darwin) mac ;;
    *) windows ;;
esac
