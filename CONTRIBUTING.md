# Contributing to Penguin Notes

Use a temporary library for development. Never attach real notes or backups to an issue. Discuss large changes in [Discussions](https://github.com/FahathShaik/penguin-notes/discussions) first.

## Your first pull request

1. Browse [good first issues](https://github.com/FahathShaik/penguin-notes/contribute). Comment on an issue to coordinate with others.
2. Fork Penguin Notes, clone your fork and create a branch with `git switch -c my-change`.
3. Make your changes and run the relevant checks below.
4. Push your branch to your fork and open a pull request against `FahathShaik/penguin-notes:main`. Link the issue and describe what you tested.
5. Respond to review feedback on the same branch. GitHub requests a maintainer review when your pull request is ready. The Linux check must pass on an up-to-date branch and review conversations must be resolved before merging.

## Local checks

Install the dependencies in the [README](README.md). On Ubuntu also install `xvfb`, `xauth` and `desktop-file-utils` for headless tests and packaging.

```sh
XDG_CONFIG_HOME="$(mktemp -d)" ./penguin.py
GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run -a /usr/bin/python3 -m unittest discover -s tests -v
```

Keep changes focused. Add regression tests for parsing, editing or storage. Check both themes for visual changes. In a graphical session, you can also run `python3 -m unittest discover -s tests -v`. Tests use temporary folders.

## Performance check

Run `python3 benchmark.py` in a graphical session. It opens a temporary library of 200 notes and reports median handler times after two warm-ups. The typing case inserts characters near the start of a 500-item formatted checklist. The save case includes the file write and filesystem sync. These timings exclude deferred painting and the intentional autosave delay. The benchmark does not use your notes or change your configured folder.

## Releases

Only repository admins can create, update or delete version tags. To prepare a release, push a new `vMAJOR.MINOR.PATCH` tag on the tested commit from main. Merging a pull request alone does not create a release.

CI runs the tests, builds the versioned Debian package and portable archive, and verifies the checksums. It then creates a draft GitHub release with both packages, SHA256SUMS and generated release notes. An existing release is left unchanged.

Before publishing manually, review the draft, download all three files into one directory, run `sha256sum -c SHA256SUMS` there and test both packages with an empty library.

Use the bug, enhancement and documentation labels on pull requests to group the notes. Use skip-changelog for changes that should stay out of the release notes.
