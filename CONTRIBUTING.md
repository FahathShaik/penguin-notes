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

Keep changes focused. Add regression tests for parsing, editing or storage. Check both themes for visual changes. For performance work, run `python3 benchmark.py` in a graphical session.

## Releases

Run `desktop-file-validate packaging/*.desktop`, then `./scripts/package.sh 0.1.0` with the intended version. Verify the artifacts with `sha256sum -c SHA256SUMS` from the dist directory. Test both packages with an empty library. Tag the tested commit with the version prefixed by v. Push the tag to create a draft release with notes and contributor credits from merged pull requests. Review the draft, attach both packages and the checksum file, then publish it manually.

Use the bug, enhancement and documentation labels on pull requests to group the notes. Use skip-changelog for changes that should stay out of the release notes.
