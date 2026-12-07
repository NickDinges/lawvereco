# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Stress test for the capacity planner on random instances (part of the conformance suite).

Run (in the python folder):  python3 examples/stress.py
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

from lawvereco import NO_RES, Planner  # noqa: E402


class Lcg:
    """Linear congruential generator, identical in all five languages."""

    def __init__(self, seed: int):
        self.s = seed

    def next(self, m: int) -> int:
        self.s = (self.s * 1103515245 + 12345) % 2147483648
        return self.s % m


def instance(n: int, rng: Lcg) -> Planner:
    p = Planner(200)
    res = [p.resource(0.5 + (i % 3) * 0.25) for i in range(12)]
    for o in range(n):
        order = p.order(0, 8 + o % 10, 100 + rng.next(900), 1e6)
        for _ in range(6):
            opt = p.option(order, 1000 + rng.next(5000))
            prev = []
            for _ in range(3):
                r = res[rng.next(12)]
                units = 1 + rng.next(30) / 10
                delay = rng.next(3)
                prev = [p.op(opt, r, units, delay, prev)]
            p.op(opt, NO_RES, 0, 1, prev)
    return p


def main() -> None:
    rng = Lcg(42)
    for n in (8, 16, 24):
        p = instance(n, rng)
        plan = p.solve(50)
        late = 0.0
        for o in range(n):
            late += plan.lateness(p, o)
        rejected = sum(1 for c in plan.choice if c is None)
        print(f"orders {n:2}: objective {plan.objective:.4f}, total lateness {late:.4f}, rejected {rejected}")


if __name__ == "__main__":
    main()
