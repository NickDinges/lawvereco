# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Quick start: the three building blocks of the library in three small examples.

Run (in the python folder):  python3 examples/quickstart.py
"""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

from lawvereco import NO_RES, Builder, Functor, Kpi, NetworkBuilder, Planner, Tropical, Category, pareto_search  # noqa: E402

# ── Part A: a category – the "4-hour clock" ──────────────────────
b = Builder()
o = b.object()                                   # a single object
g = [b.id(o)] + [b.morphism(o, o) for _ in range(3)]   # g[k] = "turn forward k hours"
for i in range(4):
    for j in range(4):
        b.compose(g[i], g[j], g[(i + j) % 4])    # i hours after j hours = (i+j) mod 4
clock = b.build()
clock.verify()                                     # checks associativity and completeness
print("A) 3 hours, then 1 hour =", clock.compose(g[1], g[3]), "hours (12 o'clock = 0)")

# second clock with 2 hours and the functor "even/odd"
b2 = Builder()
o2 = b2.object()
h = [b2.id(o2), b2.morphism(o2, o2)]
for i in range(2):
    for j in range(2):
        b2.compose(h[i], h[j], h[(i + j) % 2])
parity = b2.build()
F = Functor(clock, parity, [0], [0, 1, 0, 1])    # checked on creation
print("A) Functor ok: 3 hours is", "odd" if F.mor(g[3]) == 1 else "even")

# ── Part B: finding trade-offs (Pareto front) ─────────────────────────────
RAW, DONE = 0, 1
WAREHOUSE, NORTH, SOUTH = 0, 1, 2
states = Category.chain(2)                    # raw → done (forward only)
nb = NetworkBuilder(states, 3)
nb.transport(RAW, WAREHOUSE, NORTH, Kpi(1, 50, 1, math.inf), 0)
nb.transport(RAW, WAREHOUSE, SOUTH, Kpi(2, 30, 1, math.inf), 1)
nb.step(RAW, DONE, NORTH, Kpi(3, 400, 1, math.inf), 2)   # milling North: fast, expensive
nb.step(RAW, DONE, SOUTH, Kpi(5, 250, 1, math.inf), 3)   # milling South: slow, cheap
nb.transport(DONE, NORTH, WAREHOUSE, Kpi(1, 50, 1, math.inf), 4)
nb.transport(DONE, SOUTH, WAREHOUSE, Kpi(2, 30, 1, math.inf), 5)
net = nb.build()
front = pareto_search(net, [(net.node(RAW, WAREHOUSE), Kpi.unit())], lambda e: True, 16)
for c in sorted(front.at(net.node(DONE, WAREHOUSE)), key=lambda c: c.value.days):
    print(f"B) Offer: {c.value.days:.0f} days, {c.value.eur:.0f} €")

# same search, different calculation rule: count only days = classic shortest path
nt = NetworkBuilder(states, 3)
for e in net.edges:                             # same edges, value is now only "days"
    if net.state(e.src) == net.state(e.dst):
        nt.transport(net.state(e.src), net.loc(e.src), net.loc(e.dst), Tropical(e.value.days), e.tag)
    else:
        nt.step(net.state(e.src), net.state(e.dst), net.loc(e.src), Tropical(e.value.days), e.tag)
sp = nt.build()
t = pareto_search(sp, [(sp.node(RAW, WAREHOUSE), Tropical.unit())], lambda e: True, 16).at(sp.node(DONE, WAREHOUSE))
print(f"B) Shortest path: {t[0].value.value:.0f} days")

# ── Part C: two orders, one machine ──────────────────────────────────
p = Planner(30)                                  # planning horizon: 30 days
mill = p.resource(1.0)                         # 1 machine-day per day
x = p.order(0, 4, 100, 99999)                    # order X: due day 4, €100 per day late
ox = p.option(x, 1000)
p.op(ox, mill, 4, 0)                           # 4 machine-days
y = p.order(0, 5, 500, 99999)                    # order Y: due day 5, €500 per day late
oy = p.option(y, 800)
p.op(oy, mill, 3, 0)                           # 3 machine-days on the own mill
oy_ext = p.option(y, 1500)
p.op(oy_ext, NO_RES, 0, 4)                       # or external: 4 days, no machine
plan = p.solve(20)
for order, name in [(x, "X"), (y, "Y")]:
    choice = "external" if plan.choice[order] == oy_ext else "own mill"
    print(f"C) Order {name}: {choice}, finished on day {plan.finish[order]:.0f}, "
          f"late by {plan.lateness(p, order):.0f} days")
print(f"C) Total cost incl. penalties: {plan.objective:.0f} €")
