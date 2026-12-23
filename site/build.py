#!/usr/bin/env python3
"""Builds the website into target/site: the front page, and docs/guide.md as a second page.
Needs only Python and a signed-in gh, which gives the newest release and turns Markdown into HTML."""
import html, json, re, shutil, subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
OUT = ROOT / "target/site"
REPO = "FahathShaik/penguin-notes"
URL = "https://fahathshaik.github.io/penguin-notes/"
LINK = f"https://github.com/{REPO}"

HEAD = """<meta name="theme-color" content="#f4f4f6" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#131416" media="(prefers-color-scheme: dark)">
<link rel="icon" href="{up}media/icon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="{up}media/icon-180.png">
<link rel="preload" href="{up}fonts/inter.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="{up}style.css">
<script>try{{var d=document.documentElement,s=localStorage;if(s.theme)d.dataset.theme=s.theme;if(s.accent)d.dataset.accent=s.accent}}catch(e){{}}</script>
<script src="{up}script.js" defer></script>"""

FOOTER = f"""<footer class="wrap">
  <p>Built with <a href="https://www.rust-lang.org">Rust</a> and <a href="https://github.com/anomalyco/rune">Rune</a>, a native UI framework.</p>
  <ul>
    <li><a href="{LINK}">Source code</a></li>
    <li><a href="{LINK}/discussions">Discussions</a></li>
    <li><a href="{LINK}/issues">Report a problem</a></li>
    <li><a href="{LINK}/releases">All releases</a></li>
    <li><a href="{LINK}/blob/main/LICENSE">MIT license</a></li>
  </ul>
</footer>"""


def gh(*args):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


def clip(match):
    name, alt = match[1], html.escape(match[2])
    return f"""<div class="clip {name}">
    <picture data-pic="{name}"><source srcset="media/{name}-dark.webp" media="(prefers-color-scheme: dark)"><img src="media/{name}-light.webp" width="1416" height="918" loading="lazy" alt="{alt}"></picture>
    <video data-clip="{name}" muted loop playsinline preload="none" width="1416" height="918" aria-hidden="true" tabindex="-1"></video>
    <button type="button" hidden aria-label="Play this clip"></button>
  </div>"""


def release():
    """The newest release's version, and a link and size for each kind of file."""
    found = json.loads(gh("release", "view", "--repo", REPO, "--json", "tagName,assets"))
    kinds = {"deb": ".deb", "tar": ".tar.gz", "setup": "setup.exe", "zip": ".zip", "dmg": ".dmg", "sums": "SHA256SUMS"}
    words = {"version": found["tagName"].removeprefix("v")}
    for kind, end in kinds.items():
        [file] = [a for a in found["assets"] if a["name"].endswith(end)]
        words[kind] = file["url"]
        words[kind + "_size"] = f"{file['size'] / 1e6:.0f} MB"
    return words


def guide():
    """The guide's text with an anchor on each heading, and the list of its headings."""
    text = (ROOT / "docs/guide.md").read_text()
    text = re.sub(r"\A# .*\n\n\[Back to the README\].*\n", "", text)
    page = gh("api", "markdown", "-f", "mode=gfm", "-f", f"text={text}")
    heads = []

    def anchor(match):
        name = re.sub(r"<[^>]+>", "", match[1])
        slug = re.sub(r"[^\w -]", "", html.unescape(name).lower()).replace(" ", "-")
        heads.append((slug, name))
        return f'<h2 id="{slug}">{match[1]}</h2>'

    page = re.sub(r"<h2[^>]*>(.*?)</h2>", anchor, page)
    assert heads and 'href="../' not in page, "docs/guide.md has a link that only works on GitHub"
    toc = "<ul>" + "".join(f'<li><a href="#{slug}">{name}</a></li>' for slug, name in heads) + "</ul>"
    return page, toc


def fill(name, words):
    page = re.sub(r"\{\{clip:(\w+)\|(.*?)\}\}", clip, (HERE / name).read_text())
    page = re.sub(r"\{\{(\w+)\}\}", lambda m: words[m[1]], page)
    return page


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    shutil.copytree(HERE, OUT, ignore=shutil.ignore_patterns("*.html", "build.py"))
    note = (ROOT / "sample-notes/Work/Trips/Lisbon long weekend.md").read_text()
    page, toc = guide()
    words = {**release(), "url": URL, "repo": LINK, "footer": FOOTER, "guide": page, "toc": toc,
             "note": html.escape(note.split("\n- Past")[0].strip())}
    (OUT / "index.html").write_text(fill("index.html", {**words, "head": HEAD.format(up="")}))
    (OUT / "guide").mkdir()
    (OUT / "guide/index.html").write_text(fill("guide.html", {**words, "head": HEAD.format(up="../")}))
    (OUT / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">'
        f"<url><loc>{URL}</loc></url><url><loc>{URL}guide/</loc></url></urlset>\n")
    print("Built", OUT, "for version", words["version"])


if __name__ == "__main__":
    main()
