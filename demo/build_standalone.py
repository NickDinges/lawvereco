# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Builds a single-file version of the demo with all Python sources embedded.

Usage (repository root):  python3 demo/build_standalone.py OUTPUT.html
The result runs from any static host without access to the repository files.
"""

import json
import os
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
FILES = ["python/lawvereco/__init__.py", "python/lawvereco/category.py", "python/lawvereco/solve.py",
         "python/lawvereco/plan.py", "python/examples/bike.py", "demo/demo.py"]

html = open(os.path.join(ROOT, "demo", "index.html"), encoding="utf-8").read()
sources = {f: open(os.path.join(ROOT, f), encoding="utf-8").read() for f in FILES}
blob = json.dumps(sources).replace("</", "<\\/")
html = html.replace("<script src=\"https://cdn.jsdelivr.net/pyodide/",
                    f"<script>window.LAWVERECO_SOURCES = {blob};</script>\n<script src=\"https://cdn.jsdelivr.net/pyodide/", 1)
if len(sys.argv) > 2 and sys.argv[2] == "--claude-meta":
    html = html.replace("<title>lawvereco – live demo</title>",
                        '<title>lawvereco – live demo</title>\n<meta name="claude:search" content="Interactive demo of a supply-chain '
                        'optimisation library. Sliders change a due date, partner utilisation and an EU-only rule; the page '
                        'recomputes a Pareto front chart of delivery time versus cost and compares a naive and a planned '
                        'production schedule. Runs Python in the browser.">', 1)
open(sys.argv[1], "w", encoding="utf-8").write(html)
print("wrote", sys.argv[1], len(html), "bytes")
