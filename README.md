<p align="center">
  <img src="assets/penguin.svg" width="112" height="112" alt="">
</p>

<h1 align="center">Penguin Notes</h1>

<p align="center">
  A fast notes and tasks app for Linux.<br>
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

![The Today page with chosen tasks, later tasks and recent notes](docs/penguin-notes.png)

## Features

- **Today** gathers your open tasks and the notes you wrote last. Choose the tasks for the day and tick them off.
- **Write** with formatting that appears as you type. Tables are edited in place, and `/` adds a list, heading, table or code block.
- **Find** a note from a few words in any order. Search shows the line that holds them and opens the note there.
- **Organise** with folders, tags, pins and separate workspaces.
- **Keep it** without an account or a connection. Version history, daily backups and Recently Deleted are built in.

![A trip plan with a checklist and a table, in the dark theme](docs/page-dark.png)

## Install

**Ubuntu 24.04 or newer**: download the `.deb` from the [latest release](https://github.com/FahathShaik/penguin-notes/releases/latest) and open it with your software installer.

**Other Linux distributions** (x86-64, glibc 2.39 or newer): extract the `.tar.gz` from the same release, then copy its `bin` and `share` folders into `~/.local`:

```sh
cp -r bin share ~/.local/
```

Penguin Notes draws with Vulkan. Without a graphics driver for it, the app draws in software and uses more memory.

<details>
<summary>Build from source</summary>

Install [Rust](https://rustup.rs) and a C compiler. The first build fetches the pinned toolchain and takes several minutes.

```sh
cargo run --release
```

`./scripts/package.sh` builds the `.deb` and `.tar.gz` into `dist/`.

</details>

### Coming from version 0.2

Version 0.3 is a new app, written in Rust in place of Python and GTK. It opens the same notes, pins, history, backups and settings. Nothing is converted.

A few things have not moved over yet: showing and adding images, `[[note links]]`, find and replace, the Markdown source view, sorting, dragging notes to folders, and capture from other apps. Your images and links stay in the files as they are. See the [guide](docs/guide.md#coming-from-version-02) for the full list and for removing an old launcher.

## Get started

Choose a folder for your notes on first launch. Press **Ctrl+N** to write a note, or **Ctrl+K** to find notes and commands. The first line becomes the title.

The [user guide](docs/guide.md) covers [shortcuts](docs/guide.md#shortcuts), [tasks](docs/guide.md#today-and-tasks) and [backups](docs/guide.md#backups-and-recovery).

## Contribute

Read the [contribution guide](https://github.com/FahathShaik/penguin-notes/blob/main/CONTRIBUTING.md) or pick a [good first issue](https://github.com/FahathShaik/penguin-notes/contribute). For security reports, follow the [security policy](https://github.com/FahathShaik/penguin-notes/blob/main/SECURITY.md).

[![Penguin Notes contributors](https://contrib.rocks/image?repo=FahathShaik/penguin-notes)](https://github.com/FahathShaik/penguin-notes/graphs/contributors)

[MIT license](LICENSE) · [Icon notices](assets/LICENSE)
