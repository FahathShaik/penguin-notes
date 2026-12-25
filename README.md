<p align="center">
  <img src="assets/penguin.svg" width="112" height="112" alt="">
</p>

<h1 align="center">Penguin Notes</h1>

<p align="center">
  A fast notes and tasks app for Linux, Windows and macOS.<br>
  Your notes live in a folder you choose, as plain Markdown files.
</p>

<p align="center">
  Built with <a href="https://www.rust-lang.org">Rust</a> and <a href="https://github.com/anomalyco/rune">Rune</a>, a native UI framework.
</p>

<p align="center">
  <a href="https://github.com/FahathShaik/penguin-notes/actions/workflows/ci.yml"><img src="https://github.com/FahathShaik/penguin-notes/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/FahathShaik/penguin-notes/releases/latest"><img src="https://img.shields.io/github/v/release/FahathShaik/penguin-notes" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

<p align="center">
  <a href="https://github.com/FahathShaik/penguin-notes/releases/latest"><strong>Download</strong></a> ·
  <a href="https://fahathshaik.github.io/penguin-notes/">Website</a> ·
  <a href="docs/guide.md">User guide</a> ·
  <a href="https://github.com/FahathShaik/penguin-notes/discussions">Discussions</a>
</p>

<p align="center">
  <a href="https://fahathshaik.github.io/penguin-notes/media/film.mp4">
    <img src="site/media/film.webp" width="100%" alt="Penguin Notes showing the calendar and scheduled tasks in dark mode"><br>
    <strong>▶ Watch the 32-second tour</strong>
  </a>
</p>

## Features

- **Today** gathers your open tasks and the notes you wrote last. Tasks with a date turn up on their day, and you choose the rest.
- **Calendar** shows your tasks and daily notes by month. A task with a time reminds you while the app is open.
- **Write** with formatting that appears as you type. Tables are edited in place, and `/` adds a list, heading, table or code block.
- **Find** a note from a few words in any order. Search shows the line that holds them and opens the note there.
- **Organise** with folders, tags, pins and separate workspaces.
- **Keep it** without an account or a connection. Version history, daily backups and a Trash are built in.

<p align="center">
  <img src="docs/penguin-notes.png" width="49%" alt="Today with the week ahead, timed reminders and recent notes">
  <img src="docs/page-dark.png" width="49%" alt="A trip plan with a checklist and a table, in the dark theme">
</p>

## Install

Download the file for your computer from the [latest release](https://github.com/FahathShaik/penguin-notes/releases/latest).

| System | File |
| --- | --- |
| Ubuntu 24.04 or newer | `.deb`: open it with your software installer |
| Other Linux (x86-64, glibc 2.39 or newer) | `.tar.gz`: extract it, then run `cp -r bin share ~/.local/` in its folder |
| Windows 10 or 11 (x64) | `setup.exe`, or the `.zip` to run it without installing |
| macOS 13 or newer (Apple and Intel) | `.dmg`: drag Penguin Notes to Applications |

**The Windows and macOS versions are new and not signed yet**, so the system warns you the first time:

- On Windows, choose **More info**, then **Run anyway**.
- On macOS, try to open the app once, then go to **System Settings → Privacy & Security** and choose **Open Anyway**.

You can check a download against `SHA256SUMS` in the release.

On Linux, Penguin Notes draws with Vulkan. Without a graphics driver for it, the app draws in software and uses more memory.

<details>
<summary>Build from source</summary>

Install [Rust](https://rustup.rs) and a C compiler. The first build fetches the pinned toolchain and takes several minutes.

```sh
cargo run --release
```

`./scripts/package.sh` builds the packages for your system into `dist/`.

</details>

## Get started

Choose a folder for your notes on first launch. Press **Ctrl+N** to write a note, or **Ctrl+K** to find notes and commands (**⌘** instead of Ctrl on a Mac). The first line becomes the title.

The [user guide](docs/guide.md) covers [shortcuts](docs/guide.md#shortcuts), [tasks](docs/guide.md#today-and-tasks) and [backups](docs/guide.md#backups-and-recovery).

## Contribute

Read the [contribution guide](https://github.com/FahathShaik/penguin-notes/blob/main/CONTRIBUTING.md) or pick an [open issue](https://github.com/FahathShaik/penguin-notes/issues). For security reports, follow the [security policy](https://github.com/FahathShaik/penguin-notes/blob/main/SECURITY.md).

[![Penguin Notes contributors](https://contrib.rocks/image?repo=FahathShaik/penguin-notes)](https://github.com/FahathShaik/penguin-notes/graphs/contributors)

[MIT license](LICENSE) · [Icon notices](assets/LICENSE)
