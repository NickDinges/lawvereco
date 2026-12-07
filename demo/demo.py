# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Back end of the browser demo: runs the bike example with user parameters.

Works in Pyodide (browser) and in CPython:  python3 demo/demo.py
"""

import dataclasses
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PY = os.path.join(HERE, "..", "python")
if os.path.isdir(PY):
    sys.path.insert(0, PY)
BIKE = os.path.join(PY, "examples", "bike.py") if os.path.isdir(PY) else "bike.py"

spec = importlib.util.spec_from_file_location("bike", BIKE)
bike = importlib.util.module_from_spec(spec)
sys.modules["bike"] = bike
spec.loader.exec_module(bike)

from lawvereco import Category  # noqa: E402

PARTNERS0 = list(bike.PARTNERS)
PARTS0 = list(bike.PARTS)
ORDERS0 = list(bike.ORDERS)
STATES = Category.chain(4)


def run(rush_due: float = 20, beta_load: float = 0.3, gamma_load: float = 0.3, eu_only: bool = True) -> dict:
    """Runs steps 1–7 of the bike example with the given parameters and returns plain data."""
    bike.PARTNERS[:] = PARTNERS0
    bike.PARTNERS[2] = dataclasses.replace(PARTNERS0[2], load=beta_load)    # Beta Composites
    bike.PARTNERS[3] = dataclasses.replace(PARTNERS0[3], load=gamma_load)   # Gamma Machining
    bike.PARTS[:] = [dataclasses.replace(p, eu_only=p.eu_only and eu_only) for p in PARTS0]
    bike.ORDERS[:] = ORDERS0
    bike.ORDERS[2] = dataclasses.replace(ORDERS0[2], due=float(rush_due))   # A3 Rush order

    front = bike.offers(STATES, 20.0, False)
    offers = [{
        "days": o.value.days, "eur": o.value.eur, "reliability": o.value.p_ok,
        "tube": bike.brief(o.parts[bike.TUBE]), "dropout": bike.brief(o.parts[bike.DROPOUT]),
        "site": bike.PARTNERS[o.site].name,
    } for o in front]

    p = bike.Planner(bike.HORIZON)
    ids, names = bike.resources(p)
    p.reserve(ids[(2, "Laminating")], 3, 10, 1.0)
    catalog = []
    for a in bike.ORDERS:
        o = p.order(0, a.due, a.penalty, bike.REJECT_PENALTY)
        offs = bike.offers(STATES, a.assemblies, False)
        for x in offs:
            bike.as_option(p, ids, o, a.assemblies, x)
        catalog.append(offs)
    seq = sorted(range(len(bike.ORDERS)), key=lambda o: bike.ORDERS[o].due)
    naive = p.evaluate(seq, [p.options_of(o)[0] if p.options_of(o) else None for o in range(len(bike.ORDERS))])
    planned = p.solve(50)

    def describe(plan):
        rows = []
        for o, a in enumerate(bike.ORDERS):
            x = plan.choice[o]
            if x is None:
                rows.append({"order": a.name, "due": a.due, "rejected": True})
                continue
            off = catalog[o][p.options_of(o).index(x)]
            rows.append({"order": a.name, "due": a.due, "finish": plan.finish[o], "late": plan.lateness(p, o),
                         "cost": p.option_cost(x), "tube": bike.brief(off.parts[bike.TUBE]), "rejected": False})
        return {"objective": plan.objective, "rows": rows}

    return {"offers": offers, "naive": describe(naive), "planned": describe(planned)}


if __name__ == "__main__":
    print(json.dumps(run(), indent=1)[:1500])
