<p align="center">
  <img src="icons/penguin.svg" width="112" height="112" alt="">
</p>

<h1 align="center">Penguin Notes</h1>

<p align="center">
  A native GTK 4 notes app for Linux.<br>
  Your notes live in a folder you choose, as plain Markdown files.
</p>

<p align="center">
  <a href="https://github.com/FahathShaik/penguin-notes/actions/workflows/ci.yml"><img src="https://github.com/FahathShaik/penguin-notes/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/FahathShaik/penguin-notes/releases/latest"><img src="https://img.shields.io/github/v/release/FahathShaik/penguin-notes" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

<p align="center">
  <a href="https://github.com/FahathShaik/penguin-notes/releases/latest"><strong>Download</strong></a> ·
  <a href="docs/guide.md">User guide</a> ·
  <a href="https://github.com/FahathShaik/penguin-notes/discussions">Discussions</a>
</p>

![Penguin Notes showing a trip plan with a checklist and an editable table](docs/penguin-notes.png)

## Features

- Capture ideas from any app, open today's note, or start from a template.
- Write with formatting, images, and editable tables. Switch to Markdown source with **Ctrl+M**.
- Link notes with `[[Title]]`, organize them with tags, and see tasks across notes in one place.
- Work offline without an account. Recover edits with version history and local backups.

## Install

**Ubuntu 24.04 or newer** — Download the `.deb` from the [latest release](https://github.com/FahathShaik/penguin-notes/releases/latest). Open it with your software installer, then launch **Penguin Notes** from the app menu.

**Other Linux distributions** — Extract the portable `.tar.gz` from the same release. Install Python 3.12+, PyGObject, GTK 4.12+, and SVG support with your package manager. Run `./penguin.py` from the extracted folder.

<details>
<summary>Run from source on Ubuntu</summary>

From the repository folder, run

```sh
sudo apt install python3 python3-gi gir1.2-gtk-4.0 librsvg2-common
./penguin.py
```

Run `./install-launcher.sh` for an optional desktop shortcut. Run it again if you move the folder.

</details>

## Get started

Choose a dedicated notes folder on first launch. Press **Ctrl+N** to create a note or **Ctrl+K** to find notes and commands. The first line becomes the title.

See the [user guide](docs/guide.md) for [shortcuts](docs/guide.md#writing-and-shortcuts), [daily workflows](docs/guide.md#daily-workflows), and [backups and recovery](docs/guide.md#backups-and-recovery).

## Contribute

Read the [contribution guide](https://github.com/FahathShaik/penguin-notes/blob/main/CONTRIBUTING.md) or pick a [good first issue](https://github.com/FahathShaik/penguin-notes/contribute). For security reports, follow the [security policy](https://github.com/FahathShaik/penguin-notes/blob/main/SECURITY.md).

[![Penguin Notes contributors](https://contrib.rocks/image?repo=FahathShaik/penguin-notes)](https://github.com/FahathShaik/penguin-notes/graphs/contributors)

[MIT license](LICENSE) · [Lucide and Feather icon notices](icons/LICENSE)
