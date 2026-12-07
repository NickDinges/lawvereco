# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Multi-criteria path search over typed, enriched networks (co-design core).

* A *metric* is a calculation rule: ``seq`` (in sequence), ``par`` (side by side),
  ``leq`` ("at least as good as").
* Process steps are checked against a state category: a → b only if Hom(a, b) ≠ ∅.
* The result is a Pareto front. With :class:`Tropical` this is exactly the shortest path.
"""

from __future__ import annotations

import math
from array import array
from collections import deque
from dataclasses import dataclass
from typing import Callable, Generic, Optional, Sequence, TypeVar

from .category import Category, CategoryError

NONE = 0xFFFFFFFF


@dataclass(frozen=True, slots=True)
class Tropical:
    """A single number; seq = +, par = max, smaller is better."""
    value: float

    @staticmethod
    def unit() -> "Tropical":
        return Tropical(0.0)

    def seq(self, n: "Tropical") -> "Tropical":
        return Tropical(self.value + n.value)

    def par(self, o: "Tropical") -> "Tropical":
        return Tropical(max(self.value, o.value))

    def leq(self, o: "Tropical") -> bool:
        return self.value <= o.value


@dataclass(frozen=True, slots=True)
class Kpi:
    """Days (+ / max), euros (+ / +), reliability (× / ×), capacity (min / min)."""
    days: float
    eur: float
    p_ok: float
    cap: float

    @staticmethod
    def unit() -> "Kpi":
        return Kpi(0.0, 0.0, 1.0, math.inf)

    @staticmethod
    def cost(eur: float) -> "Kpi":
        return Kpi(0.0, eur, 1.0, math.inf)

    def seq(self, n: "Kpi") -> "Kpi":
        return Kpi(self.days + n.days, self.eur + n.eur, self.p_ok * n.p_ok, min(self.cap, n.cap))

    def par(self, o: "Kpi") -> "Kpi":
        return Kpi(max(self.days, o.days), self.eur + o.eur, self.p_ok * o.p_ok, min(self.cap, o.cap))

    def leq(self, o: "Kpi") -> bool:
        return self.days <= o.days and self.eur <= o.eur and self.p_ok >= o.p_ok and self.cap >= o.cap


M = TypeVar("M")
T = TypeVar("T")


@dataclass(frozen=True, slots=True)
class Edge(Generic[M]):
    src: int
    dst: int
    value: M
    tag: int


class Network(Generic[M]):
    """Immutable network over nodes (state, location), CSR layout."""

    __slots__ = ("locs", "nodes", "off", "edges")

    def __init__(self, locs: int, nodes: int, off: array, edges: list):
        self.locs, self.nodes, self.off, self.edges = locs, nodes, off, edges

    def node(self, state: int, loc: int) -> int:
        return state * self.locs + loc

    def state(self, n: int) -> int:
        return n // self.locs

    def loc(self, n: int) -> int:
        return n % self.locs

    def out(self, n: int) -> list:
        return self.edges[self.off[n]:self.off[n + 1]]


class NetworkBuilder(Generic[M]):
    """Builds a network; process steps are checked against the state category."""

    def __init__(self, states: Category, locations: int):
        self.states, self.locs = states, locations
        self._edges: list[Edge] = []

    def step(self, frm: int, to: int, loc: int, value: M, tag: int) -> "NetworkBuilder[M]":
        """Process step at location ``loc``: state frm → to. Error if Hom(frm, to) is empty."""
        if frm >= self.states.objects() or to >= self.states.objects() or loc >= self.locs:
            raise CategoryError("out of range")
        if len(self.states.hom(frm, to)) == 0:
            raise CategoryError(f"illegal step {frm} → {to}")
        self._edges.append(Edge(frm * self.locs + loc, to * self.locs + loc, value, tag))
        return self

    def transport(self, state: int, a: int, b: int, value: M, tag: int) -> "NetworkBuilder[M]":
        """Hand-over in state ``state`` from location a to location b."""
        if state >= self.states.objects() or a >= self.locs or b >= self.locs:
            raise CategoryError("out of range")
        self._edges.append(Edge(state * self.locs + a, state * self.locs + b, value, tag))
        return self

    def build(self) -> Network[M]:
        nodes = self.states.objects() * self.locs
        edges = sorted(self._edges, key=lambda e: e.src)  # stable
        off = array("I", [0]) * (nodes + 1)
        for e in edges:
            off[e.src + 1] += 1
        for i in range(nodes):
            off[i + 1] += off[i]
        return Network(self.locs, nodes, off, edges)


@dataclass(slots=True)
class Candidate(Generic[M]):
    value: M
    path: list[int]  # edge indices into Network.edges


class Fronts(Generic[M]):
    """Pareto fronts at all nodes. Labels are stored in parallel flat arrays."""

    def __init__(self, nodes: int):
        self.values: list = []
        self.pred = array("I")
        self.edge = array("I")
        self.next = array("I")
        self.alive = bytearray()
        self.head = array("I", [NONE]) * nodes
        self._truncated = 0

    def _insert(self, node: int, v, pred: int, edge: int, mx: int) -> Optional[int]:
        alive = 0
        i = self.head[node]
        while i != NONE:
            if self.alive[i]:
                lv = self.values[i]
                if lv.leq(v):
                    return None
                if v.leq(lv):
                    self.alive[i] = 0
                else:
                    alive += 1
            i = self.next[i]
        if alive >= mx:
            self._truncated += 1
            return None
        lid = len(self.values)
        self.values.append(v)
        self.pred.append(pred)
        self.edge.append(edge)
        self.next.append(self.head[node])
        self.alive.append(1)
        self.head[node] = lid
        return lid

    def at(self, n: int) -> list[Candidate]:
        """Pareto front at node n with reconstructed paths."""
        out = []
        i = self.head[n]
        while i != NONE:
            if self.alive[i]:
                path, j = [], i
                while self.edge[j] != NONE:
                    path.append(self.edge[j])
                    j = self.pred[j]
                path.reverse()
                out.append(Candidate(self.values[i], path))
            i = self.next[i]
        return out

    def labels_created(self) -> int:
        return len(self.values)

    def truncated(self) -> int:
        """Non-dominated labels dropped because a front reached ``max_per_node`` (0 = complete)."""
        return self._truncated


def pareto_search(net: Network, sources: Sequence[tuple[int, object]],
                  allow: Callable[[Edge], bool], max_per_node: int) -> Fronts:
    """Multi-criteria path search (label-correcting, Martins)."""
    f = Fronts(net.nodes)
    q: deque = deque()
    for n, v in sources:
        lid = f._insert(n, v, NONE, NONE, max_per_node)
        if lid is not None:
            q.append((lid, n))
    edges, off = net.edges, net.off
    while q:
        lid, n = q.popleft()
        if not f.alive[lid]:
            continue
        v = f.values[lid]
        for ei in range(off[n], off[n + 1]):
            e = edges[ei]
            if not allow(e):
                continue
            nid = f._insert(e.dst, v.seq(e.value), lid, ei, max_per_node)
            if nid is not None:
                q.append((nid, e.dst))
    return f


def pareto_insert(front: list, value, item) -> bool:
    """Inserts (value, item) into a Pareto front (list of tuples); False if dominated."""
    if any(v.leq(value) for v, _ in front):
        return False
    front[:] = [x for x in front if not value.leq(x[0])]
    front.append((value, item))
    return True


def combine(options: Sequence[Sequence[T]], limit: int,
            evaluate: Callable[[list[T]], Optional[object]]) -> list[tuple[object, list[int]]]:
    """Pick one option per part; Pareto front of the combinations (value, indices)."""
    total = 1
    for o in options:
        total *= len(o)
    if total == 0:
        return []
    if total > limit:
        raise CategoryError("combination too large")
    k = len(options)
    idx = [0] * k
    out: list = []
    while True:
        v = evaluate([options[d][idx[d]] for d in range(k)])
        if v is not None:
            pareto_insert(out, v, list(idx))
        d = 0
        while True:
            if d == k:
                return out
            idx[d] += 1
            if idx[d] < len(options[d]):
                break
            idx[d] = 0
            d += 1
