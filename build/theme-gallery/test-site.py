"""Check navigation in the assembled Pages site from its root directory."""

from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urljoin


class Page(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.ids = set()
        self.links = []
        self.base = None
        self.redirect = None
        self.feed(Path(path).read_text(encoding="utf-8"))
        self.close()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            self.ids.add(attrs["id"])
        if tag == "base" and self.base is None:
            self.base = attrs["href"]
        if tag == "a":
            self.links.append(attrs["href"])
        if tag == "meta" and attrs.get("http-equiv") == "refresh":
            self.redirect = attrs["content"].partition("URL=")[2]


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
    chapters = legacy if name == "print" else {name: legacy.get(name, legacy["start"])}
    for headings in chapters.values():
        for anchor in headings.split():
            assert anchor in page.ids, f"{name}.html#{anchor}"

gallery = Page("themes/index.html")
base = urljoin("/termframe/themes/", gallery.base)
assert base == "/termframe/", base
assert any(urljoin(base, link) == "/termframe/" for link in gallery.links), gallery.links
print("Legacy redirects, chapter anchors and gallery navigation passed")
