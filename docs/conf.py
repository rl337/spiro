"""Sphinx configuration for the Spiro / UIE documentation."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

project = "Spiro · UIE"
author = "Spiro contributors"
extensions = [
    "myst_parser",
    "sphinx.ext.autodoc",
    "sphinx.ext.napoleon",
    "sphinx.ext.viewcode",
    "sphinx.ext.githubpages",
    "sphinxcontrib.mermaid",
]
root_doc = "index"
exclude_patterns = ["_build", "stories/_template.md"]
myst_heading_anchors = 6
myst_fence_as_directive = ["mermaid"]
autodoc_member_order = "bysource"
autodoc_typehints = "description"
# These standard-library references are linked explicitly in api.md. Keep
# builds offline instead of fetching an intersphinx inventory for three names.
nitpick_ignore = [
    ("py:class", "pathlib.Path"),
    ("py:exc", "json.JSONDecodeError"),
    ("py:exc", "struct.error"),
]

html_theme = "furo"
html_title = "Spiro · Universal Inference Engine"
html_logo = "_static/spiro-mark.svg"
html_favicon = "_static/spiro-mark.svg"
html_static_path = ["_static"]
html_baseurl = "https://rl337.github.io/spiro/"
html_theme_options = {
    "source_repository": "https://github.com/rl337/spiro/",
    "source_branch": "main",
    "source_directory": "docs/",
    "light_css_variables": {"color-brand-primary": "#087f8c", "color-brand-content": "#087f8c"},
    "dark_css_variables": {"color-brand-primary": "#5eead4", "color-brand-content": "#5eead4"},
}
