# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Check navigation in the assembled Pages site from its root directory."""

from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urljoin


class Page(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.ids = set()
        self.gallery_ids = set()
        self.gallery_hidden = False
        self.gallery_depth = 0
        self.links = []
        self.assets = []
        self.redirect = None
        self.feed(Path(path).read_text(encoding="utf-8"))
        self.close()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if attrs.get("id") == "theme-gallery":
            self.gallery_hidden = "hidden" in attrs
        if tag == "div" and (self.gallery_depth or attrs.get("id") == "theme-gallery"):
            self.gallery_depth += 1
        if self.gallery_depth and "id" in attrs:
            self.gallery_ids.add(attrs["id"])
        if "id" in attrs:
            self.ids.add(attrs["id"])
        if tag == "script" and "src" in attrs:
            self.assets.append(attrs["src"])
        if tag == "link" and attrs.get("rel") == "stylesheet":
            self.assets.append(attrs["href"])
        if tag == "a":
            self.links.append(attrs["href"])
        if tag == "meta" and attrs.get("http-equiv") == "refresh":
            self.redirect = attrs["content"].partition("URL=")[2]

    def handle_endtag(self, tag):
        if tag == "div" and self.gallery_depth:
            self.gallery_depth -= 1


legacy = {
    "start": "getting-started take-your-first-screenshot animate-a-session make-it-yours",
    "screenshots": "screenshots terminal-size png-export font-coverage replacing-png-files",
    "recordings": "animated-recordings record-live adjust-playback recording-tips",
    "sample": "animate-a-wave-with-python generate-the-recording render-the-animation",
    "configuration": "configuration-files",
    "appearance": "custom-themes-and-windows",
}
for name in [*legacy, "index", "print"]:
    path = f"guide/{name}.html"
    target = "" if name == "index" else f"{name}.html"
    assert urljoin("/termframe/" + path, Page(path).redirect) == "/termframe/" + target, path
    page = Page(f"{name}.html")
    if name == "print" and "theme-gallery" in page.ids:
        assert page.gallery_hidden, "Interactive gallery visible in print edition"
    chapters = legacy if name == "print" else {name: legacy.get(name, legacy["start"])}
    for headings in chapters.values():
        for anchor in headings.split():
            assert anchor in page.ids, f"{name}.html#{anchor}"

gallery = Page("themes/index.html")
assert {"theme-gallery", "mdbook-theme-toggle", "mdbook-sidebar"} <= gallery.ids
controls = {
    "version", "search", "mode", "status", "grid", "comparison", "selected",
    "pages", "previous", "page", "next", "preview", "preview-title",
    "close-preview", "preview-image", "preview-status", "argument", "copy", "copy-status",
}
assert controls <= gallery.gallery_ids, controls - gallery.gallery_ids
assert "themes/index.html" in Page("toc.html").links
assert "../appearance.html" in gallery.links and "../commands.html" in gallery.links
for extension in ("css", "js"):
    asset, = [url for url in gallery.assets if Path(url).match(f"gallery-*.{extension}")]
    assert Path(urljoin("themes/index.html", asset)).stat().st_size, asset
print("Legacy redirects, chapter anchors and gallery navigation passed")
