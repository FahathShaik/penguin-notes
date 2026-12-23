#!/bin/sh
# Writes latest.json for the release in FOLDER: what installed apps read to find an update, signed with
# the secret in UPDATE_SIGNING_KEY. Usage: scripts/manifest.sh FOLDER
set -eu
folder=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
version=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
rev=$(sed -n 's/^rune = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml)
signer=$(sed -n '/^const SIGNER/,/^};/s/^ *None => "\(.*\)",$/\1/p' src/update.rs)

# The apps accept only what the other half of this pair signed.
if [ "$(scripts/signer.sh)" != "$signer" ]; then
    echo "The signing secret does not belong to the signer in src/update.rs" >&2
    exit 1
fi

tool=target/release-tools
cargo install --quiet --git https://github.com/anomalyco/rune --rev "$rev" rune-update --no-default-features \
    --features manifest-sign --bin rune-update-sign --locked --root $tool
from="https://github.com/FahathShaik/penguin-notes/releases/download/v$version"
target() { echo "--target=$1=$folder/$2@$from/$2"; }
$tool/bin/rune-update-sign manifest --app penguin-notes --artifact app --channel stable --version "$version" \
    --sequence "$(echo "$version" | awk -F. '{ print $1 * 1000000 + $2 * 1000 + $3 }')" --key-env UPDATE_SIGNING_KEY \
    "$(target linux-x86_64-deb "penguin-notes_${version}_amd64.deb")" \
    "$(target linux-x86_64-tar "penguin-notes-$version-linux-x86_64.tar.gz")" \
    "$(target windows-x86_64-setup "penguin-notes-$version-windows-x64-setup.exe")" \
    "$(target macos-universal-dmg "penguin-notes-$version-macos.dmg")" \
    --out "$folder/latest.json"
