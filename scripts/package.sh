#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
version=${1:?Pass the release version without v}
echo "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || exit 2
name=penguin-notes
id=io.github.fahathshaik.penguin-notes
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/$name-$version"
deb="$stage/package"
mkdir -p "$app/icons" dist
install -m755 penguin.py install-launcher.sh "$app/"
install -m644 daily.py editor.py library.py widgets.py workspace.py style.css LICENSE README.md "$app/"
install -m644 icons/*.svg icons/LICENSE "$app/icons/"
install -Dm644 docs/penguin-notes.png "$app/docs/penguin-notes.png"
install -m644 docs/guide.md "$app/docs/"
tar -C "$stage" --owner=0 --group=0 -czf "dist/$name-$version.tar.gz" "$name-$version"

mkdir -p "$deb/DEBIAN" "$deb/usr/share/$name" "$deb/usr/bin" "$deb/usr/share/doc/$name"
cp -r "$app/"*.py "$app/style.css" "$app/icons" "$deb/usr/share/$name/"
ln -s "../share/$name/penguin.py" "$deb/usr/bin/$name"
install -Dm644 icons/penguin.svg "$deb/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 packaging/$id.desktop "$deb/usr/share/applications/$id.desktop"
install -Dm644 packaging/$id.metainfo.xml "$deb/usr/share/metainfo/$id.metainfo.xml"
cat LICENSE icons/LICENSE > "$deb/usr/share/doc/$name/copyright"
cat > "$deb/DEBIAN/control" <<CONTROL
Package: $name
Version: $version
Architecture: all
Section: utils
Priority: optional
Maintainer: FahathShaik <129723395+FahathShaik@users.noreply.github.com>
Depends: python3 (>= 3.12), python3-gi, gir1.2-gtk-4.0 (>= 4.12), librsvg2-common
Homepage: https://github.com/FahathShaik/penguin-notes
Description: Local Markdown notes and tasks for Linux
 Organize Markdown files, edit tables, capture images and track tasks in GTK 4.
CONTROL
dpkg-deb --root-owner-group --build "$deb" "dist/${name}_${version}_all.deb"
cd dist
sha256sum "$name-$version.tar.gz" "${name}_${version}_all.deb" > SHA256SUMS
