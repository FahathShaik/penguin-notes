#!/bin/sh
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
apps="$data/applications"
icons="$data/icons/hicolor/scalable/apps"
id=io.github.fahathshaik.penguin-notes
for old_id in io.penguinnotes.PenguinNotes io.github.FahathShaik.PenguinNotes; do
    rm -f "$apps/$old_id.desktop" "$icons/$old_id.svg"
done
# Use a distinct executable name for desktop process matching. The symlink
# follows system Python upgrades and does not require a second runtime.
bin="$data/penguin-notes/bin"
launcher="$bin/penguin-notes"
mkdir -p "$apps" "$icons" "$bin"
if [ -e "$launcher" ] && [ ! -L "$launcher" ]; then
    echo "Existing file at $launcher; refusing to overwrite it" >&2
    exit 1
fi
ln -sfn /usr/bin/python3 "$launcher"
install -m644 "$root/icons/penguin.svg" "$icons/$id.svg"
cat > "$apps/$id.desktop" <<DESKTOP
[Desktop Entry]
Name=Penguin Notes
Comment=Write and organize local Markdown notes
Exec="$launcher" "$root/penguin.py"
Icon=$id
Terminal=false
Type=Application
Categories=Utility;TextEditor;
Keywords=Notes;Markdown;Journal;
StartupNotify=true
DESKTOP
