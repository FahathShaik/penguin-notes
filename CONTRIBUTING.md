# Contributing to Penguin Notes

Use a temporary library for development. Never attach real notes or backups to an issue. Discuss large changes in an issue first.

Install the dependencies in the [README](README.md). On Ubuntu also install `xvfb`, `xauth` and `desktop-file-utils` for headless tests and packaging.

```sh
XDG_CONFIG_HOME="$(mktemp -d)" ./penguin.py
GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run -a /usr/bin/python3 -m unittest discover -s tests -v
```

Keep changes focused. Add regression tests for parsing, editing or storage. Check both themes for visual changes. For performance work, run `python3 benchmark.py` in a graphical session.

## Releases

Run `desktop-file-validate packaging/*.desktop`, then `./scripts/package.sh 0.1.0` with the intended version. Verify the artifacts with `sha256sum -c SHA256SUMS` from the dist directory. Test both packages with an empty library. Tag the tested commit with the version prefixed by v and publish both packages and the checksum file.
