# Contributing to Penguin Notes

Use a temporary library for development. Never attach real notes or backups to an issue. Discuss large changes in [Discussions](https://github.com/FahathShaik/penguin-notes/discussions) first.

## Your first pull request

1. Browse the [open issues](https://github.com/FahathShaik/penguin-notes/issues). Comment on an issue to coordinate with others.
2. Fork Penguin Notes, clone your fork and create a branch with `git switch -c my-change`.
3. Make your changes and run the relevant checks below.
4. Push your branch to your fork and open a pull request against `FahathShaik/penguin-notes:main`. Link the issue and describe what you tested.
5. Respond to review feedback on the same branch. GitHub requests a maintainer review when your pull request is ready. The checks must pass on an up-to-date branch and review conversations must be resolved before merging.

## Local checks

Install [Rust](https://rustup.rs). The toolchain version is pinned in `rust-toolchain.toml`. These are the checks CI runs:

```sh
cargo fmt --all --check
cargo clippy --profile quick --workspace --all-targets -- -D warnings
cargo test --profile quick --workspace
```

Try your changes on the made-up notes in `sample-notes`, with settings of their own:

```sh
XDG_CONFIG_HOME="$(mktemp -d)" cargo run --profile quick -- sample-notes
```

Only one Penguin Notes runs at a time, so close the installed app first. Keep changes focused. Add a test for logic that can break, such as parsing, editing or storage. Check both themes for visual changes. Tests open no windows and use temporary folders.

## Where things are

- `core/` holds files, Markdown, search and settings. It does not know about windows.
- `src/` holds the window, drawn with [Rune](https://github.com/anomalyco/rune). Only this part may use Rune's interface. Rune is young, so every Rune crate stays on the same pinned commit.
- `packaging/` and `scripts/package.sh` make the release files. The script builds those of the system it runs on. For a release, CI runs it on Linux, Windows and macOS, then opens the app on Windows and macOS and keeps a picture of it with the run.

## Website

`site/` holds the [website](https://fahathshaik.github.io/penguin-notes/). `python3 site/build.py` builds it into `target/site/`, with `docs/guide.md` as its second page and links to the newest release. It needs a signed-in `gh`. To look at it, run `python3 -m http.server -d target/site`. GitHub publishes it after a merge to main and after each release.

## Performance check

Measure on made-up notes when a change touches typing, search or loading:

```sh
cargo run --profile quick -p penguin-core --example measure
cargo test --profile quick -- --ignored --nocapture --test-threads 1 timing
```

Typing in a note of 5,000 lines should stay under 16 ms.

To take a picture without opening a window, build with `--features tooling` and pass a folder, `--snap picture.png` and a scene from `src/main.rs`, such as `--scene page`.

## Releases

Only repository admins can create, update or delete version tags. To prepare a release, set the version in `Cargo.toml` and the metainfo file, merge it, then push a matching `vMAJOR.MINOR.PATCH` tag on the tested commit from main. Merging a pull request alone does not create a release.

When the interface changes, check the screenshots in `docs/` and the film, posters, light and dark clips, colour previews and social card in `site/media/` against the release build before tagging. The README and website share the same film and poster.

A pull request runs the checks only, or nothing when just text or the website changed. It also builds the packages when `packaging/`, `scripts/`, `build.rs`, the toolchain or CI changed. To build them at any time, start the CI workflow by hand on a branch.

For a version tag, CI runs the checks, then builds and installs the packages for Linux, Windows and macOS. It then creates a draft GitHub release with them, SHA256SUMS and generated release notes. An existing release is left unchanged.

The draft also holds `latest.json`, which installed apps read to find an update. `scripts/manifest.sh` signs it with a secret that only version tags can use; `src/update.rs` has the public half. Installed apps offer the release as soon as the draft is published.

Before publishing manually, review the draft, download the files into one directory, run `sha256sum -c SHA256SUMS` there and test the packages with an empty folder.

Use the bug, enhancement and documentation labels on pull requests to group the notes. Use skip-changelog for changes that should stay out of the release notes.
