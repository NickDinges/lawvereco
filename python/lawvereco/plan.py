# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Capacity planning across multiple orders (assignment + scheduling).

Model:
* Resource: machine group with a capacity per day; subtract booked load via ``reserve``.
* Order: release, due date, lateness penalty (per day), rejection penalty.
* Option: delivery alternative with a cost and a DAG of operations.
* Operation: waits for its predecessors, then ``delay`` days, then ``units`` of work on a
  resource (fluid model: uses the free capacity of each day).

Objective: Σ cost + penalty · lateness (rejected: rejection penalty). The problem is NP-hard.
``solve`` = multi-start (regret, EDD-greedy, EDD-cheapest, EDD-fastest) + local search.
``solve_exact`` = full enumeration for small instances.
"""

from __future__ import annotations

import math
from array import array
from typing import Optional, Sequence

from .category import CategoryError

NO_RES = 0xFFFFFFFF
EPS = 1e-9
# Swap and relocate moves only consider positions within this distance (large-instance
# speed-up; instances with up to WINDOW + 1 orders are searched exhaustively).
WINDOW = 10


class Plan:
    """Result of a planning run."""

    def __init__(self, horizon: int):
        self.objective = 0.0
        self.sequence: list[int] = []
        self.choice: list[Optional[int]] = []   # chosen option per order, None = rejected
        self.finish: list[float] = []           # NaN if rejected
        self.op_start: list[float] = []
        self.op_finish: list[float] = []
        self._used = array("d")
        self._horizon = horizon

    def used(self, r: int, frm: int, to: int) -> float:
        """Units of resource r used on days [frm, to)."""
        b = r * self._horizon
        return sum(self._used[b + frm:b + min(to, self._horizon)])

    def lateness(self, p: "Planner", order: int) -> float:
        f = self.finish[order]
        return 0.0 if math.isnan(f) else max(f - p.deadline(order), 0.0)


class _Scratch:
    __slots__ = ("free", "log", "fin", "evals", "budget")

    def __init__(self, cap: array):
        self.free = array("d", cap)
        self.log: list[tuple[int, float]] = []
        self.fin: list[float] = []
        self.evals = 0
        self.budget = math.inf


class _Base:
    """Baseline of the current solution for incremental evaluation: snapshots of the free
    capacity every ``stride`` positions and running score sums (``prefix[k]`` = Σ scores before k).
    A move that changes the plan from position p on only re-simulates from the nearest snapshot
    at or before p; the results are bit-identical to a full evaluation."""
    __slots__ = ("stride", "snaps", "prefix")

    def __init__(self, stride: int):
        self.stride = stride
        self.snaps: list = []
        self.prefix: list[float] = []


class Planner:
    """Planning problem (builder) and solver."""

    def __init__(self, horizon_days: int):
        self.horizon = horizon_days
        self.cap = array("d")
        self.nres = 0
        # orders
        self._release: list[float] = []
        self._deadline: list[float] = []
        self._late: list[float] = []
        self._reject: list[float] = []
        self._options: list[list[int]] = []
        # options
        self._opt_order = array("I")
        self._opt_cost = array("d")
        self._opt_lo = array("I")
        self._opt_hi = array("I")
        # operations
        self._op_res = array("I")
        self._op_units = array("d")
        self._op_delay = array("d")
        self._op_plo = array("I")
        self._op_phi = array("I")
        self._preds = array("I")

    # ── Construction ──
    def resource(self, per_day: float) -> int:
        self.cap.extend(array("d", [max(per_day, 0.0)]) * self.horizon)
        self.nres += 1
        return self.nres - 1

    def reserve(self, r: int, frm: int, to: int, units_per_day: float) -> None:
        if r >= self.nres:
            raise CategoryError("out of range")
        b = r * self.horizon
        for d in range(frm, min(to, self.horizon)):
            self.cap[b + d] = max(self.cap[b + d] - units_per_day, 0.0)

    def capacity(self, r: int, frm: int, to: int) -> float:
        b = r * self.horizon
        return sum(self.cap[b + frm:b + min(to, self.horizon)])

    def order(self, release: float, deadline: float, late_per_day: float, reject_penalty: float) -> int:
        self._release.append(release)
        self._deadline.append(deadline)
        self._late.append(late_per_day)
        self._reject.append(reject_penalty)
        self._options.append([])
        return len(self._release) - 1

    def option(self, order: int, cost: float) -> int:
        """New option; its operations must follow immediately."""
        if order >= len(self._release):
            raise CategoryError("out of range")
        oid = len(self._opt_cost)
        self._options[order].append(oid)
        n = len(self._op_res)
        self._opt_order.append(order)
        self._opt_cost.append(cost)
        self._opt_lo.append(n)
        self._opt_hi.append(n)
        return oid

    def op(self, option: int, res: int, units: float, delay: float, after: Sequence[int] = ()) -> int:
        """Operation of the most recently created option; ``after`` = predecessors in the same option."""
        if option + 1 != len(self._opt_cost):
            raise CategoryError("mismatch")
        if res != NO_RES and res >= self.nres:
            raise CategoryError("out of range")
        oid = len(self._op_res)
        lo = self._opt_lo[option]
        if any(p < lo or p >= oid for p in after):
            raise CategoryError("mismatch")
        self._op_plo.append(len(self._preds))
        self._preds.extend(after)
        self._op_phi.append(len(self._preds))
        self._op_res.append(res)
        self._op_units.append(max(units, 0.0))
        self._op_delay.append(max(delay, 0.0))
        self._opt_hi[option] = oid + 1
        return oid

    def orders(self) -> int:
        return len(self._release)

    def options_of(self, order: int) -> list[int]:
        return self._options[order]

    def option_cost(self, option: int) -> float:
        return self._opt_cost[option]

    def deadline(self, order: int) -> float:
        return self._deadline[order]

    # ── Simulation ──
    def _reset(self, s: _Scratch) -> None:
        s.free[:] = self.cap
        s.log.clear()

    def _consume(self, s: _Scratch, r: int, t: float, units: float) -> Optional[float]:
        if units <= EPS:
            return t
        b = r * self.horizon
        rem = units
        d = math.floor(t)
        free, cap, log = s.free, self.cap, s.log
        while d < self.horizon:
            frac = min(d + 1.0 - t, 1.0)
            avail = min(free[b + d], cap[b + d] * frac)
            if avail > EPS:
                if rem <= avail + EPS:
                    free[b + d] -= rem
                    log.append((b + d, rem))
                    return t + frac * min(rem / avail, 1.0)
                free[b + d] -= avail
                log.append((b + d, avail))
                rem -= avail
            d += 1
            t = float(d)
        return None

    @staticmethod
    def _undo(s: _Scratch, mark: int) -> None:
        while len(s.log) > mark:
            i, a = s.log.pop()
            s.free[i] += a

    def _run(self, s: _Scratch, opt: int, st=None, fi=None) -> Optional[float]:
        lo, hi = self._opt_lo[opt], self._opt_hi[opt]
        release = self._release[self._opt_order[opt]]
        s.fin.clear()
        end = release
        for k in range(lo, hi):
            ready = release
            for j in range(self._op_plo[k], self._op_phi[k]):
                ready = max(ready, s.fin[self._preds[j] - lo])
            start = ready + self._op_delay[k]
            res = self._op_res[k]
            if res == NO_RES:
                f = start
            else:
                f = self._consume(s, res, start, self._op_units[k])
                if f is None:
                    return None
            if st is not None:
                st[k], fi[k] = start, f
            s.fin.append(f)
            end = max(end, f)
        return end

    def _score(self, order: int, opt: Optional[int], finish: Optional[float]) -> float:
        if opt is None or finish is None:
            return self._reject[order]
        return self._opt_cost[opt] + self._late[order] * max(finish - self._deadline[order], 0.0)

    def evaluate(self, sequence: Sequence[int], choice: Sequence[Optional[int]]) -> Plan:
        """Evaluates an assignment (sequence + option per order, None = reject)."""
        s = _Scratch(self.cap)
        plan = Plan(self.horizon)
        plan.sequence, plan.choice = list(sequence), list(choice)
        nops = len(self._op_res)
        plan.finish = [math.nan] * len(self._release)
        plan.op_start, plan.op_finish = [math.nan] * nops, [math.nan] * nops
        for o in sequence:
            c = choice[o]
            mark = len(s.log)
            f = self._run(s, c, plan.op_start, plan.op_finish) if c is not None else None
            if f is None:
                self._undo(s, mark)
                if c is not None:
                    for k in range(self._opt_lo[c], self._opt_hi[c]):
                        plan.op_start[k] = plan.op_finish[k] = math.nan
                plan.choice[o] = None
            else:
                plan.finish[o] = f
            plan.objective += self._score(o, plan.choice[o], f)
        plan._used = array("d", (c - f for c, f in zip(self.cap, s.free)))
        return plan

    def _order_score(self, s: _Scratch, o: int, choice) -> float:
        """Schedules one order on top of the current state and returns its score."""
        c = choice[o]
        mark = len(s.log)
        f = self._run(s, c) if c is not None else None
        if f is None:
            self._undo(s, mark)
        return self._score(o, c, f)

    def _objective(self, s: _Scratch, sequence, choice) -> float:
        self._reset(s)
        total = 0.0
        for o in sequence:
            total += self._order_score(s, o, choice)
        return total

    def _rebuild(self, s: _Scratch, seq, choice, b: _Base) -> float:
        """Simulates the full solution and records snapshots and prefix sums."""
        self._reset(s)
        b.snaps.clear()
        b.prefix.clear()
        acc = 0.0
        for k, o in enumerate(seq):
            if k % b.stride == 0:
                b.snaps.append(array("d", s.free))
            b.prefix.append(acc)
            acc += self._order_score(s, o, choice)
        b.prefix.append(acc)
        return acc

    def _eval_from(self, s: _Scratch, trial, choice, p: int, b: _Base) -> float:
        """Objective of ``trial``, which agrees with the baseline before position ``p``."""
        s.evals += 1
        k0 = p // b.stride * b.stride
        s.free[:] = b.snaps[k0 // b.stride]
        s.log.clear()
        acc = b.prefix[k0]
        for k in range(k0, len(trial)):
            acc += self._order_score(s, trial[k], choice)
        return acc

    # ── Solver ──
    def solve(self, max_rounds: int) -> Plan:
        """Four starting solutions, each improved by local search; the best one wins."""
        return self.solve_with_budget(max_rounds, math.inf)

    def solve_with_budget(self, max_rounds: int, max_evaluations) -> Plan:
        """Like :meth:`solve`, but stops improving once ``max_evaluations`` trial plans have been
        evaluated (summed over all four starts). Bounds the running time; the result is always
        a valid plan."""
        s = _Scratch(self.cap)
        s.budget = max_evaluations
        starts = [self._construct_regret(s)] + [self._construct_edd(s, r) for r in ("greedy", "cheapest", "fastest")]
        best = None
        for seq, ch in starts:
            v = self._local_search(s, seq, ch, max_rounds)
            if best is None or v < best[0] - EPS:
                best = (v, seq, ch)
        return self.evaluate(best[1], best[2])

    def _best_two(self, s: _Scratch, o: int):
        b1, b2, bo = self._reject[o], math.inf, None
        for x in self._options[o]:
            mark = len(s.log)
            f = self._run(s, x)
            self._undo(s, mark)
            sc = self._score(o, x, f)
            if sc < b1 - EPS:
                b2, b1, bo = b1, sc, x
            elif sc < b2:
                b2 = sc
        return b1, b2, bo

    def _commit(self, s: _Scratch, x: Optional[int]) -> Optional[int]:
        if x is None:
            return None
        mark = len(s.log)
        if self._run(s, x) is None:
            self._undo(s, mark)
            return None
        return x

    def _construct_regret(self, s: _Scratch):
        n = len(self._release)
        self._reset(s)
        choice: list[Optional[int]] = [None] * n
        seq: list[int] = []
        open_ = list(range(n))
        while open_:
            pi, po, pr = 0, None, -math.inf
            for i, o in enumerate(open_):
                b1, b2, bo = self._best_two(s, o)
                regret = b2 - b1
                if regret > pr + EPS or (abs(regret - pr) <= EPS and self.deadline(o) < self.deadline(open_[pi])):
                    pi, po, pr = i, bo, regret
            o = open_.pop(pi)
            choice[o] = self._commit(s, po)
            seq.append(o)
        return seq, choice

    def _construct_edd(self, s: _Scratch, rule: str):
        n = len(self._release)
        seq = sorted(range(n), key=lambda o: self._deadline[o])
        choice: list[Optional[int]] = [None] * n
        self._reset(s)
        for o in seq:
            opts = self._options[o]
            x = None
            if rule == "greedy":
                x = self._best_two(s, o)[2]
            elif rule == "cheapest":
                for y in opts:
                    if x is None or self._opt_cost[y] < self._opt_cost[x]:
                        x = y
            else:
                alone = _Scratch(self.cap)
                bf = math.inf
                for y in opts:
                    f = self._run(alone, y)
                    self._undo(alone, 0)
                    f = math.inf if f is None else f
                    if x is None or f < bf:
                        bf, x = f, y
            choice[o] = self._commit(s, x)
        return seq, choice

    def _local_search(self, s: _Scratch, seq: list, choice: list, max_rounds: int) -> float:
        """Simple moves until no improvement, then the compound move (relocate + option).
        Trial plans are evaluated incrementally."""
        b = _Base(max(len(self._release) // 16, 1))
        best = [self._rebuild(s, seq, choice, b)]
        for _ in range(max_rounds):
            if s.evals >= s.budget:
                break
            if self._simple_moves(s, seq, choice, best, b):
                continue
            if not self._compound_moves(s, seq, choice, best, b):
                break
        return best[0]

    def _simple_moves(self, s, seq, choice, best, b) -> bool:
        n = len(self._release)
        improved = False
        for o in range(n):
            pos = seq.index(o)
            for c in [None] + self._options[o]:
                if s.evals >= s.budget:
                    return improved
                if c == choice[o]:
                    continue
                old = choice[o]
                choice[o] = c
                v = self._eval_from(s, seq, choice, pos, b)
                if v < best[0] - EPS:
                    best[0], improved = self._rebuild(s, seq, choice, b), True
                else:
                    choice[o] = old
        for i in range(n):
            for j in range(i + 1, min(n, i + 1 + WINDOW)):
                if s.evals >= s.budget:
                    return improved
                seq[i], seq[j] = seq[j], seq[i]
                v = self._eval_from(s, seq, choice, i, b)
                if v < best[0] - EPS:
                    best[0], improved = self._rebuild(s, seq, choice, b), True
                else:
                    seq[i], seq[j] = seq[j], seq[i]
        return improved

    def _compound_moves(self, s, seq, choice, best, b) -> bool:
        n = len(self._release)
        improved = False
        for o in range(n):
            pos = seq.index(o)
            done = False
            for c in [None] + self._options[o]:
                for np in range(max(pos - WINDOW, 0), min(n, pos + WINDOW + 1)):
                    if s.evals >= s.budget:
                        return improved
                    if c == choice[o] and np == pos:
                        continue
                    trial = [x for x in seq if x != o]
                    trial.insert(np, o)
                    old = choice[o]
                    choice[o] = c
                    v = self._eval_from(s, trial, choice, min(pos, np), b)
                    if v < best[0] - EPS:
                        seq[:] = trial
                        best[0], improved = self._rebuild(s, seq, choice, b), True
                        done = True
                        break
                    choice[o] = old
                if done:
                    break
        return improved

    def solve_exact(self, limit: int) -> Plan:
        """Full enumeration (sequences × options incl. rejection); error above ``limit``."""
        from itertools import permutations, product
        n = len(self._release)
        total = math.factorial(n)
        for o in self._options:
            total *= len(o) + 1
        if total > limit:
            raise CategoryError("combination too large")
        s = _Scratch(self.cap)
        best = (math.inf, None, None)
        # same enumeration order as the other languages: the option of order 0 varies fastest
        for idx in product(*[range(len(o) + 1) for o in reversed(self._options)]):
            idx = idx[::-1]
            choice = [None if idx[o] == 0 else self._options[o][idx[o] - 1] for o in range(n)]
            for seq in permutations(range(n)):
                v = self._objective(s, seq, choice)
                if v < best[0] - EPS:
                    best = (v, list(seq), list(choice))
        return self.evaluate(best[1], best[2])
