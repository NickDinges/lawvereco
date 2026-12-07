# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Renders docs/assets/pareto.svg from the real output of the bike example.

Run from the repository root:  python3 docs/assets/make_pareto_svg.py
"""

import importlib.util
import os
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "python"))
spec = importlib.util.spec_from_file_location("bike", os.path.join(ROOT, "python", "examples", "bike.py"))
bike = importlib.util.module_from_spec(spec)
sys.modules["bike"] = bike
spec.loader.exec_module(bike)

from lawvereco import Category  # noqa: E402

offers = bike.offers(Category.chain(4), 20.0, False)
pts = [(o.value.days, o.value.eur, o.value.p_ok, bike.brief(o.parts[bike.TUBE]).startswith("CFRP")) for o in offers]

W, H, L, R, T, B = 720, 420, 80, 30, 50, 60
x0, x1 = 18.5, 24.0
y0, y1 = 7000, 11000
sx = lambda d: L + (d - x0) / (x1 - x0) * (W - L - R)          # noqa: E731
sy = lambda e: H - B - (e - y0) / (y1 - y0) * (H - T - B)       # noqa: E731

out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" font-family="system-ui, sans-serif" font-size="13">',
       '<style>.t{fill:#1f2937}.m{fill:#6b7280}.g{stroke:#e5e7eb}</style>',
       f'<rect width="{W}" height="{H}" fill="#ffffff"/>',
       f'<text x="{L}" y="28" class="t" font-size="16" font-weight="600">Pareto front: 20 bike frames, 8 non-dominated offers</text>']
for d in range(19, 25):
    out.append(f'<line x1="{sx(d):.1f}" y1="{T}" x2="{sx(d):.1f}" y2="{H - B}" class="g"/>')
    out.append(f'<text x="{sx(d):.1f}" y="{H - B + 20}" text-anchor="middle" class="m">{d}</text>')
for e in range(7000, 11001, 1000):
    out.append(f'<line x1="{L}" y1="{sy(e):.1f}" x2="{W - R}" y2="{sy(e):.1f}" class="g"/>')
    out.append(f'<text x="{L - 10}" y="{sy(e) + 4:.1f}" text-anchor="end" class="m">€{e:,}</text>')
out.append(f'<text x="{(L + W - R) / 2}" y="{H - 14}" text-anchor="middle" class="t">delivery time (days) → faster is left</text>')
out.append(f'<text transform="translate(18,{(T + H - B) / 2}) rotate(-90)" text-anchor="middle" class="t">cost → cheaper is lower</text>')
for d, e, p, cfrp in pts:
    col = "#2563eb" if cfrp else "#f59e0b"
    r = 5 + (p - 0.72) * 60
    out.append(f'<circle cx="{sx(d):.1f}" cy="{sy(e):.1f}" r="{r:.1f}" fill="{col}" fill-opacity="0.85" stroke="#fff"/>')
lx = W - R - 200
out.append(f'<circle cx="{lx}" cy="{T + 12}" r="6" fill="#2563eb"/><text x="{lx + 12}" y="{T + 16}" class="t">carbon-fibre tube</text>')
out.append(f'<circle cx="{lx}" cy="{T + 32}" r="6" fill="#f59e0b"/><text x="{lx + 12}" y="{T + 36}" class="t">aluminium tube</text>')
out.append(f'<text x="{lx - 6}" y="{T + 56}" class="m">circle size = reliability</text>')
out.append('</svg>')
with open(os.path.join(ROOT, "docs", "assets", "pareto.svg"), "w", encoding="utf-8") as f:
    f.write("\n".join(out) + "\n")
print("wrote docs/assets/pareto.svg with", len(pts), "points")
