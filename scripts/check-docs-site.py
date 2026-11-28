#!/usr/bin/env python3
"""Check the combined site's local navigation, assets, and static anchors offline."""

import re
from functools import cache
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit

SITE = Path(__file__).resolve().parents[1] / "docs/_build/html"


class Page(HTMLParser):
    def __init__(self, path: Path):
        super().__init__(convert_charrefs=True)
        self.ids: set[str] = set()
        self.links: list[str] = []
        self.feed(path.read_text(encoding="utf-8"))

    def handle_starttag(self, tag, attributes):
        attrs = dict(attributes)
        if attrs.get("id"):
            self.ids.add(attrs["id"])
        key = "href" if tag in ("a", "link") else "src"
        if tag in ("a", "link", "img", "script") and attrs.get(key):
            self.links.append(attrs[key])


@cache
def read_page(path: Path) -> Page:
    return Page(path)


def main() -> int:
    root = SITE.resolve()
    errors = []
    for required in ["index.html", ".nojekyll", "rust/index.html"] + [
        f"rust/{crate}/index.html"
        for crate in (
            "uie_core",
            "uie_iv",
            "uie_embeddings",
            "uie_ipc",
            "uie_telemetry",
            "uie_stub_models",
        )
    ]:
        if not (root / required).is_file():
            errors.append(f"missing required site file: {required}")
    pages = list(root.rglob("*.html"))
    for path in pages:
        for href in read_page(path).links:
            url = urlsplit(href)
            if url.scheme or url.netloc:
                continue
            target = (path.parent / unquote(url.path)).resolve() if url.path else path
            if not target.is_relative_to(root):
                errors.append(f"{path.relative_to(root)}: link escapes site: {href}")
                continue
            if target.is_dir():
                target /= "index.html"
            if not target.is_file():
                errors.append(f"{path.relative_to(root)}: missing local file: {href}")
                continue
            if not url.fragment or target.suffix != ".html":
                continue
            ids = read_page(target).ids
            if url.fragment in ids or unquote(url.fragment) in ids:
                continue
            # Rustdoc's JS interprets source line-range fragments, e.g. #12-24.
            if (
                target.is_relative_to(root / "rust/src")
                and re.fullmatch(r"\d+-\d+", url.fragment)
                and set(url.fragment.split("-")) <= ids
            ):
                continue
            errors.append(f"{path.relative_to(root)}: missing anchor: {href}")
    if errors:
        print("\n".join(errors))
        return 1
    print(f"Documentation site: {len(pages)} HTML pages; local links/assets/anchors passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
