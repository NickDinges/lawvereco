# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Example: bike frame assembly (pilot scenario). All partners, prices and times are FICTITIOUS.

Bill of materials per assembly: 1 tube (CFRP or Al), 2 dropouts (Al), plus 1 bonding jig
→ assembly at an ISO 9001 partner → shipped to the customer.

Pipeline: 1 find candidates, 2 availability (cache), 3 hand-overs, 4 zones,
5 pricing (set-up costs), 6 combining (combined shipping), 7 capacity planning across multiple orders.

Run (in the python folder):  python3 examples/bike.py
"""

from __future__ import annotations

import math
import os
import sys
from dataclasses import dataclass

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

from lawvereco import (NO_RES, Category, CategoryError, Kpi, NetworkBuilder, Planner, Tropical,  # noqa: E402
                     combine, pareto_insert, pareto_search)

RAW, MACHINED, FINISHED, INSPECTED = 0, 1, 2, 3   # manufacturing states
EU, NATO = 1, 2                        # zones
MARKET, CUSTOMER = 0, 8
TUBE, DROPOUT, JIG = 0, 1, 2


@dataclass(frozen=True)
class Partner:
    name: str
    country: str
    zone: int
    iso9001: bool
    nda: bool
    load: float  # utilisation from the availability cache


PARTNERS = [
    Partner("Material market", "--", EU | NATO, True, True, 0.0),
    Partner("Alpha Milling", "DE", EU | NATO, True, True, 0.5),
    Partner("Beta Composites", "DE", EU | NATO, True, True, 0.3),
    Partner("Gamma Machining", "PL", EU | NATO, True, True, 0.3),
    Partner("Delta Finishing", "DE", EU | NATO, True, True, 0.4),
    Partner("Epsilon Precision", "CH", 0, True, True, 0.2),
    Partner("Zeta Print", "DE", EU | NATO, False, True, 0.3),
    Partner("Eta Works", "DE", EU | NATO, True, False, 0.1),
    Partner("Customer (pilot)", "DE", EU | NATO, True, True, 0.0),
]


@dataclass(frozen=True)
class Part:
    name: str
    per_assembly: float   # pieces per assembly (0 = one piece once)
    target: int
    iso9001: bool
    eu_only: bool


PARTS = [
    Part("Tube", 1, INSPECTED, True, True),
    Part("Dropout", 2, INSPECTED, True, True),
    Part("Bonding jig", 0, MACHINED, False, False),
]

MATERIAL, PROCESS, TRANSPORT = 0, 1, 2


@dataclass(frozen=True)
class Step:
    kind: int
    name: str
    a: int        # location (process) or start (transport)
    b: int        # Ziel (Transport)
    frm: int
    to: int
    parts: int    # bit mask: which parts
    unit: float   # € per piece (transport: € per shipment)
    setup: float  # set-up costs
    days: float
    p: float
    cap: float    # pieces/week


def bit(i: int) -> int:
    return 1 << i


def leg(a: int, b: int):
    """Transport between two locations: (days, € per shipment, reliability)."""
    la, lb = PARTNERS[a].country, PARTNERS[b].country
    if a == b:
        return 0.0, 0.0, 1.0
    if la == "CH" or lb == "CH":
        return 3.0, 320.0, 0.98
    if la == lb or la == "--":
        return 1.0, 120.0, 0.995
    return 2.0, 220.0, 0.99


def make_steps() -> list[Step]:
    v: list[Step] = []
    inf = math.inf

    def mat(at, name, ps, unit):
        v.append(Step(MATERIAL, "Material " + name, MARKET, at, RAW, RAW, ps, unit, 0, 2, 0.995, inf))

    def pr(at, name, frm, to, ps, unit, setup, days, p, cap):
        v.append(Step(PROCESS, name, at, at, frm, to, ps, unit, setup, days, p, cap))

    mat(1, "Al 7075", bit(TUBE) | bit(DROPOUT), 25)
    mat(3, "Al 7075", bit(TUBE) | bit(DROPOUT) | bit(JIG), 25)
    mat(5, "Al 7075", bit(TUBE) | bit(DROPOUT), 25)
    mat(2, "CFRP prepreg", bit(TUBE), 60)
    mat(6, "PA12 powder", bit(JIG), 30)
    pr(1, "Milling Al tube", RAW, MACHINED, bit(TUBE), 85, 600, 3, 0.97, 40)
    pr(3, "Milling Al tube", RAW, MACHINED, bit(TUBE), 60, 400, 4, 0.95, 30)
    pr(5, "Milling Al tube", RAW, MACHINED, bit(TUBE), 70, 500, 2, 0.99, 60)
    pr(2, "Laminating CFRP tube", RAW, FINISHED, bit(TUBE), 140, 900, 3, 0.995, 40)
    pr(1, "Milling dropout", RAW, MACHINED, bit(DROPOUT), 22, 350, 2, 0.98, 120)
    pr(3, "Milling dropout", RAW, MACHINED, bit(DROPOUT), 15, 300, 3, 0.96, 80)
    pr(5, "Milling dropout", RAW, MACHINED, bit(DROPOUT), 18, 250, 1, 0.99, 200)
    hb = bit(TUBE) | bit(DROPOUT)
    pr(3, "Anodising", MACHINED, FINISHED, hb, 12, 150, 2, 0.99, 200)
    pr(4, "Anodising", MACHINED, FINISHED, hb, 15, 120, 1, 0.995, 300)
    pr(4, "Inspection (CT + dimensional)", FINISHED, INSPECTED, hb, 8, 200, 1, 0.99, 500)
    pr(5, "Inspection (CT + dimensional)", FINISHED, INSPECTED, hb, 6, 150, 1, 0.995, 500)
    pr(6, "Inspection (visual)", FINISHED, INSPECTED, hb, 4, 80, 1, 0.98, 500)
    pr(7, "Inspection (CT + dimensional)", FINISHED, INSPECTED, hb, 5, 100, 1, 0.99, 500)
    pr(6, "Printing jig (3D)", RAW, MACHINED, bit(JIG), 240, 50, 1, 0.99, 10)
    pr(3, "Milling jig", RAW, MACHINED, bit(JIG), 400, 200, 4, 0.99, 5)
    for s in (MACHINED, FINISHED, INSPECTED):
        for a in range(1, CUSTOMER):
            for b in range(1, CUSTOMER):
                if a != b:
                    d, e, p = leg(a, b)
                    v.append(Step(TRANSPORT, "Shipping", a, b, s, s, 0xFFFFFFFF, e, 0, d, p, inf))
    return v


STEPS = make_steps()


def qty(pi: int, assemblies: float) -> float:
    return PARTS[pi].per_assembly * assemblies if PARTS[pi].per_assembly > 0 else 1.0


def kpi(s: Step, q: float, assemblies: float) -> Kpi:
    """Step 2: convert availability from the cache into metrics."""
    if s.kind == MATERIAL:
        return Kpi(s.days, s.unit * q, s.p, s.cap)
    if s.kind == TRANSPORT:
        return Kpi(s.days, s.unit, s.p, s.cap)
    load = PARTNERS[s.a].load
    queue = 10 * load * load * load
    prod = 7 * q / s.cap
    return Kpi(s.days + prod + queue, s.unit * q, s.p * (1 - 0.15 * load * load), s.cap / (q / assemblies))


OK, CAPABILITY, CERTIFICATE, HANDOVER, ZONE = range(5)


def check(s: Step, pi: int) -> int:
    """Steps 3 + 4: constraints. 0 = allowed, otherwise the reason."""
    part = PARTS[pi]
    if s.parts & bit(pi) == 0:
        return CAPABILITY
    pa, pb = PARTNERS[s.a], PARTNERS[s.b]
    if part.eu_only and (pa.zone & EU == 0 or pb.zone & EU == 0):  # EU-only sourcing rule
        return ZONE
    if s.kind == PROCESS and part.iso9001 and not pa.iso9001:
        return CERTIFICATE
    if s.kind == TRANSPORT and s.a != s.b and not (pa.nda and pb.nda):
        return HANDOVER
    return OK


def build_net(states, f):
    b = NetworkBuilder(states, len(PARTNERS))
    for i, s in enumerate(STEPS):
        if s.kind == PROCESS:
            b.step(s.frm, s.to, s.a, f(s), i)
        else:
            b.transport(s.frm, s.a, s.b, f(s), i)
    return b.build()


@dataclass
class Priced:
    value: Kpi
    steps: list[int]


@dataclass
class Offer:
    value: Kpi
    site: int
    parts: list[Priced]


def savings(pick) -> float:
    """Bundling: the same shipment (start → destination) for several parts is paid only once."""
    legs = sorted((STEPS[t].a, STEPS[t].b) for c in pick for t in c.steps if STEPS[t].kind == TRANSPORT)
    return sum(leg(*legs[i])[1] for i in range(1, len(legs)) if legs[i] == legs[i - 1])


ASSEMBLY_SITES = [1, 4, 7]
ASSEMBLY_CAP = 50.0


def assembly_kpi(assemblies: float) -> Kpi:
    return Kpi(2 + 7 * assemblies / ASSEMBLY_CAP, 30 * assemblies + 300, 0.99, ASSEMBLY_CAP)


def offers(states, assemblies: float, log: bool) -> list[Offer]:
    """Steps 1–6 for ``assemblies`` assemblies; Pareto front sorted by days."""
    fronts = [[] for _ in PARTS]  # [part][assembly site]
    labels = 0
    for pi, part in enumerate(PARTS):
        q = qty(pi, assemblies)
        net = build_net(states, lambda s: kpi(s, q, assemblies))
        fr = pareto_search(net, [(net.node(RAW, MARKET), Kpi.unit())],
                           lambda e: check(STEPS[e.tag], pi) == OK, 64)
        labels += fr.labels_created()
        for m in ASSEMBLY_SITES:
            priced: list = []
            for c in fr.at(net.node(part.target, m)):
                tags = [net.edges[e].tag for e in c.path]
                v = c.value
                for t in tags:
                    v = v.seq(Kpi.cost(STEPS[t].setup))  # set-up costs
                pareto_insert(priced, v, tags)
            fronts[pi].append([Priced(v, t) for v, t in priced])
    if log:
        print(f"\nSearch: {labels} labels created")
        q = qty(TUBE, assemblies)
        net = build_net(states, lambda s: Tropical(kpi(s, q, assemblies).days))
        t = pareto_search(net, [(net.node(RAW, MARKET), Tropical(0.0))],
                          lambda e: check(STEPS[e.tag], TUBE) == OK, 64).at(net.node(INSPECTED, 4))
        kf = fronts[TUBE][1]
        print(f"Tube → Delta Finishing: shortest path (Tropical) = {t[0].value.value:.1f} days, 1 solution; "
              f"Kpi Pareto front = {len(kf)} solutions, fastest {min(c.value.days for c in kf):.1f} days")

    front: list = []
    for mi, m in enumerate(ASSEMBLY_SITES):
        pm = PARTNERS[m]
        if not pm.iso9001 or not pm.nda:
            if log:
                print(f"Assembly site {pm.name:<18} rejected (ISO 9001/NDA missing)")
            continue
        opts = [fronts[pi][mi] for pi in range(len(PARTS))]
        d, e, p = leg(m, CUSTOMER)
        shipping = Kpi(d, e, p, math.inf)

        def evaluate(pick):
            v = pick[0].value
            for c in pick[1:]:
                v = v.par(c.value)
            return v.seq(Kpi.cost(-savings(pick))).seq(assembly_kpi(assemblies)).seq(shipping)

        for v, ch in combine(opts, 1_000_000, evaluate):
            pareto_insert(front, v, Offer(v, m, [opts[pi][ci] for pi, ci in enumerate(ch)]))
    return sorted((a for _, a in front), key=lambda a: a.value.days)


def describe(c: Priced) -> str:
    return " → ".join(f"{STEPS[t].name} @ {PARTNERS[STEPS[t].a].name}" for t in c.steps if STEPS[t].kind == PROCESS)


def brief(c: Priced) -> str:
    s = next(STEPS[t] for t in c.steps if STEPS[t].kind == PROCESS)
    return f"{'CFRP' if 'CFRP' in s.name else 'Al'} @ {PARTNERS[s.a].name}"


def fmt(k: Kpi) -> str:
    return f"{k.days:5.1f} days | {k.eur:6.0f} € | reliability {100 * k.p_ok:4.1f} % | bottleneck {k.cap:3.0f} asm/week"


# ── Step 7: capacity planning ──

@dataclass(frozen=True)
class Order:
    name: str
    assemblies: float
    due: float
    penalty: float  # € per day late


ORDERS = [
    Order("A1 Pilot batch", 20, 26, 800),
    Order("A2 City bikes", 30, 30, 500),
    Order("A3 Rush order", 10, 20, 2000),
    Order("A4 Series", 40, 42, 300),
    Order("A5 Spare parts", 15, 28, 600),
]
REJECT_PENALTY = 100_000.0
HORIZON = 120


def family(name: str) -> str:
    return name.split(" ")[0]


def resources(p: Planner):
    """Machine group = (partner, process family); capacity 1 machine-day per day minus base load."""
    ids, names = {}, []
    keys = [(s.a, family(s.name)) for s in STEPS if s.kind == PROCESS] + [(m, "Assembly") for m in ASSEMBLY_SITES]
    for k in keys:
        if k not in ids:
            ids[k] = p.resource(1 - PARTNERS[k[0]].load)
            names.append(f"{PARTNERS[k[0]].name} / {k[1]}")
    return ids, names


def as_option(p: Planner, ids, order: int, assemblies: float, a: Offer) -> None:
    """Offer → planning option (DAG of operations)."""
    opt = p.option(order, a.value.eur)
    ends = []
    for pi, c in enumerate(a.parts):
        q, delay, prev = qty(pi, assemblies), 0.0, []
        for t in c.steps:
            s = STEPS[t]
            if s.kind == PROCESS:
                prev = [p.op(opt, ids[(s.a, family(s.name))], 7 * q / s.cap, delay + s.days, prev)]
                delay = 0.0
            else:
                delay += s.days
        ends.append(p.op(opt, NO_RES, 0, delay, prev) if delay > 0 else prev[0])
    mo = p.op(opt, ids[(a.site, "Assembly")], 7 * assemblies / ASSEMBLY_CAP, 2, ends)
    p.op(opt, NO_RES, 0, leg(a.site, CUSTOMER)[0], [mo])


def report(title: str, p: Planner, plan, catalog) -> None:
    print(f"\n{title}")
    print("  Order                Asm    Due  | Tube                    | Assembly site     | finish   late       cost")
    cost = lateness = penalty = 0.0
    for o, a in enumerate(ORDERS):
        x = plan.choice[o]
        if x is None:
            print(f"  {a.name:<20} {a.assemblies:>3g} {a.due:6.0f}  | rejected")
            continue
        offs = catalog[o][p.options_of(o).index(x)]
        late, c = plan.lateness(p, o), p.option_cost(x)
        cost += c
        lateness += late
        penalty += late * a.penalty
        print(f"  {a.name:<20} {a.assemblies:>3g} {a.due:6.0f}  | {brief(offs.parts[TUBE]):<23} | "
              f"{PARTNERS[offs.site].name:<17} | {plan.finish[o]:5.1f} {late:6.1f} d {c:9.0f} €")
    print(f"  Total: cost {cost:.0f} €, lateness {lateness:.1f} days, penalties {penalty:.0f} €, "
          f"objective {plan.objective:.0f} €")


def main() -> None:
    states = Category.chain(4)  # raw → machined → surface-finished → inspected
    states.verify()

    try:
        NetworkBuilder(states, 1).step(INSPECTED, FINISHED, 0, Kpi.unit(), 0)
    except CategoryError as e:
        print(f"Type check 'anodising after inspection' (inspected → surface-finished): {e}\n")

    print("== Constraints (steps 3 + 4) ==")
    for pi, part in enumerate(PARTS):
        c = [0] * 5
        for s in STEPS:
            c[check(s, pi)] += 1
        print(f"{part.name:<17} excluded: {c[1]:3} capability, {c[2]:3} certificate, "
              f"{c[3]:3} hand-over (NDA), {c[4]:3} zone")

    assemblies = 20.0
    front = offers(states, assemblies, True)
    print(f"\n== Pareto front: {len(front)} offers for {assemblies:g} bike frames ==")
    print(" #  Days      EUR  Rel.  | Tube                    | Dropout                 | Assembly site")
    for i, a in enumerate(front):
        v = a.value
        print(f"{i + 1:2} {v.days:5.1f} {v.eur:8.0f} {100 * v.p_ok:4.1f}% | {brief(a.parts[TUBE]):<23} | "
              f"{brief(a.parts[DROPOUT]):<23} | {PARTNERS[a.site].name}")

    def best(key):
        return min(range(len(front)), key=lambda i: key(front[i].value))

    for title, i in [("Fastest", best(lambda k: k.days)), ("Cheapest", best(lambda k: k.eur)),
                     ("Most reliable", best(lambda k: -k.p_ok))]:
        a = front[i]
        print(f"\n{title} (No. {i + 1}): {fmt(a.value)}")
        for pi, c in enumerate(a.parts):
            print(f"  {PARTS[pi].name:<17} {describe(c)}")
        print(f"  {'Assembly':<17} Bonding @ {PARTNERS[a.site].name} → shipped to {PARTNERS[CUSTOMER].name}")
        e = savings(a.parts)
        if e > 0:
            print(f"  {'Bundling':<17} {e:.0f} € saved by combined shipping")

    # Step 7: several orders compete for the same capacities
    print(f"\n\n== Step 7: capacity planning across {len(ORDERS)} orders ==")
    p = Planner(HORIZON)
    ids, names = resources(p)
    autoclave = ids[(2, "Laminating")]  # availability cache: maintenance
    p.reserve(autoclave, 3, 10, 1.0)
    print(f"{len(names)} machine groups, maintenance: {names[autoclave]} blocked on days 3–10")

    catalog = []
    for a in ORDERS:
        o = p.order(0, a.due, a.penalty, REJECT_PENALTY)
        offs = offers(states, a.assemblies, False)
        for x in offs:
            as_option(p, ids, o, a.assemblies, x)
        print(f"  {a.name:<20} {a.assemblies:>3g} asm, due day {a.due:>2g}, {a.penalty:4.0f} €/day late: {len(offs)} offers")
        catalog.append(offs)

    seq = sorted(range(len(ORDERS)), key=lambda o: ORDERS[o].due)
    naive = p.evaluate(seq, [p.options_of(o)[0] for o in range(len(ORDERS))])
    report("Naive (every order picks its fastest offer as if it were alone):", p, naive, catalog)

    plan = p.solve(50)
    report("Planned (multi-start heuristic + local search, shared capacities):", p, plan, catalog)
    print(f"  Savings vs. naive: {naive.objective - plan.objective:.0f} €")

    print("\nMachine-group utilisation on days 0–30 (planned):")
    util = []
    for r in range(len(names)):
        c = p.capacity(r, 0, 30)
        u = plan.used(r, 0, 30) / c if c > 0 else 0.0
        if u > 0:
            util.append((u, r))
    util.sort(key=lambda x: (-x[0], x[1]))
    for u, r in util[:6]:
        print(f"  {names[r]:<38} {100 * u:5.1f} %")


if __name__ == "__main__":
    main()
