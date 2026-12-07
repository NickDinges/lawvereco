# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

import math
import unittest

from lawvereco import (NO_RES, Builder, Category, CategoryError, Functor, Kpi, NatTrans,
                     NetworkBuilder, Planner, Tropical, combine, pareto_search)


def cyclic(k):
    b = Builder()
    o = b.object()
    g = [b.id(o)] + [b.morphism(o, o) for _ in range(1, k)]
    for i in range(k):
        for j in range(k):
            b.compose(g[i], g[j], g[(i + j) % k])
    return b.build()


def arrow():
    b = Builder()
    x, y = b.object(), b.object()
    f = b.morphism(x, y)
    return b.build(), f


class CategoryTests(unittest.TestCase):
    def test_laws(self):
        c = cyclic(5)
        c.verify()
        self.assertEqual(c.compose(2, 3), 0)
        self.assertEqual(c.compose(2, 4), 1)
        self.assertEqual(len(c.hom(0, 0)), 5)
        c.op().verify()

    def test_errors(self):
        b = Builder()
        x = b.object()
        f = b.morphism(x, x)
        with self.assertRaises(CategoryError):
            b.build().verify()
        b.compose(f, f, f).compose(f, f, b.id(x))
        with self.assertRaises(CategoryError):
            b.build()

    def test_functor_nat(self):
        z4, z2 = cyclic(4), cyclic(2)
        red = Functor(z4, z2, [0], [0, 1, 0, 1])
        with self.assertRaises(CategoryError):
            Functor(z4, z2, [0], [0, 1, 1, 1])
        Functor.compose(Functor.identity(z2), red).verify()
        id4 = Functor.identity(z4)
        a = NatTrans(id4, id4, [1])
        self.assertEqual(NatTrans.vertical(a, a).at(0), 2)

    def test_product(self):
        a, f = arrow()
        p = Category.product(a, a)
        self.assertEqual((p.objects(), p.morphisms()), (4, 9))
        p.verify()
        self.assertEqual(list(p.hom(0, 3)), [f * a.morphisms() + f])
        b = Builder()
        b.object()
        one = b.build()
        fx = Functor(one, a, [0], [a.id(0)])
        fy = Functor(one, a, [1], [a.id(1)])
        NatTrans(fx, fy, [f])
        with self.assertRaises(CategoryError):
            NatTrans(fy, fx, [f])


def sample(rng):
    """Random metric values on a dyadic grid (exact in floating point)."""
    def nxt(m):
        rng[0] = (rng[0] * 1103515245 + 12345) % 2147483648
        return rng[0] % m
    cap = math.inf if nxt(5) == 0 else 1 + nxt(10)
    return Kpi(nxt(21) * 0.25, float(nxt(101)), 0.25 * (1 + nxt(4)), cap)


class LawTests(unittest.TestCase):
    def test_metric_laws(self):
        rng = [7]
        for _ in range(500):
            a, b, c, d = sample(rng), sample(rng), sample(rng), sample(rng)
            self.assertEqual(Kpi.unit().seq(a), a)
            self.assertEqual(a.seq(Kpi.unit()), a)
            self.assertEqual(a.seq(b).seq(c), a.seq(b.seq(c)))
            self.assertEqual(a.par(b).par(c), a.par(b.par(c)))
            self.assertEqual(a.par(b), b.par(a))
            self.assertTrue(a.leq(a))
            if a.leq(b) and b.leq(c):
                self.assertTrue(a.leq(c))
            if a.leq(b):
                self.assertTrue(a.seq(c).leq(b.seq(c)) and c.seq(a).leq(c.seq(b)) and a.par(c).leq(b.par(c)))
            self.assertTrue(a.leq(a.seq(b)))
            self.assertTrue(a.seq(c).par(b.seq(d)).leq(a.par(b).seq(c.par(d))))  # lax interchange
            x, y, z = Tropical(a.days), Tropical(b.days), Tropical(c.days)
            self.assertEqual(x.seq(y).seq(z), x.seq(y.seq(z)))


class SolveTests(unittest.TestCase):
    def test_illegal_step(self):
        s = Category.chain(3)
        s.verify()
        b = NetworkBuilder(s, 1)
        b.step(0, 2, 0, Tropical(1), 0)
        with self.assertRaises(CategoryError):
            b.step(2, 1, 0, Tropical(1), 0)

    def test_front_vs_shortest_path(self):
        s = Category.chain(1)
        kn = (NetworkBuilder(s, 3).transport(0, 0, 2, Kpi(1, 100, .99, 10), 0)
              .transport(0, 0, 1, Kpi(2, 10, .99, 10), 1).transport(0, 1, 2, Kpi(2, 10, .99, 10), 2).build())
        self.assertEqual(len(pareto_search(kn, [(0, Kpi.unit())], lambda e: True, 16).at(2)), 2)
        tn = (NetworkBuilder(s, 3).transport(0, 0, 2, Tropical(1), 0)
              .transport(0, 0, 1, Tropical(2), 1).transport(0, 1, 2, Tropical(2), 2).build())
        r = pareto_search(tn, [(0, Tropical(0))], lambda e: True, 16).at(2)
        self.assertEqual([c.value for c in r], [Tropical(1)])

    def test_truncation_is_reported(self):
        b = NetworkBuilder(Category.chain(1), 2)
        for i, (d, e) in enumerate([(1, 30), (2, 20), (3, 10)]):
            b.transport(0, 0, 1, Kpi(d, e, 1, 1), i)
        net = b.build()
        full = pareto_search(net, [(0, Kpi.unit())], lambda e: True, 16)
        cut = pareto_search(net, [(0, Kpi.unit())], lambda e: True, 2)
        self.assertEqual((len(full.at(1)), full.truncated()), (3, 0))
        self.assertEqual((len(cut.at(1)), cut.truncated()), (2, 1))

    def test_combine(self):
        a = [Kpi(1, 10, 1, 1), Kpi(3, 5, 1, 1)]
        b = [Kpi(2, 1, 1, 1)]
        self.assertEqual(len(combine([a, b], 100, lambda p: p[0].par(p[1]))), 2)
        with self.assertRaises(CategoryError):
            combine([[1] * 10, [1] * 10], 50, lambda p: Tropical(0))


class PlanTests(unittest.TestCase):
    def test_fluid(self):
        p = Planner(10)
        r = p.resource(0.5)
        o = p.order(0, 100, 0, 0)
        x = p.option(o, 0)
        p.op(x, r, 1, 0.5)
        plan = p.evaluate([0], [x])
        self.assertAlmostEqual(plan.finish[0], 2.5)
        self.assertAlmostEqual(plan.used(r, 0, 10), 1.0)

    def test_heuristic_matches_exact(self):
        p = Planner(60)
        m1, m2 = p.resource(1), p.resource(1)
        p.reserve(m2, 0, 3, 1)
        for dl, late in [(5, 1000), (6, 1000), (12, 100)]:
            o = p.order(0, dl, late, 1e6)
            a = p.option(o, 100)
            p.op(a, m1, 4, 0)
            b = p.option(o, 300)
            w = p.op(b, NO_RES, 0, 1)
            p.op(b, m2, 4, 0, [w])
        h, e = p.solve(20), p.solve_exact(1_000_000)
        self.assertTrue(math.isclose(h.objective, e.objective, abs_tol=1e-6))
        for r in range(2):
            for d in range(60):
                self.assertLessEqual(h.used(r, d, d + 1), 1 + 1e-9)

    def test_budget_still_gives_valid_plan(self):
        p = Planner(60)
        m1, m2 = p.resource(1), p.resource(1)
        p.reserve(m2, 0, 3, 1)
        for dl, late in [(5, 1000), (6, 1000), (12, 100)]:
            o = p.order(0, dl, late, 1e6)
            p.op(p.option(o, 100), m1, 4, 0)
            b = p.option(o, 300)
            w = p.op(b, NO_RES, 0, 1)
            p.op(b, m2, 4, 0, [w])
        tiny, full = p.solve_with_budget(50, 1), p.solve(50)
        self.assertGreaterEqual(tiny.objective, full.objective - 1e-9)
        self.assertTrue(all(c is not None for c in tiny.choice))

    def test_compound_move(self):
        p = Planner(30)
        m = p.resource(1)
        x = p.order(0, 4, 100, 99999)
        p.op(p.option(x, 1000), m, 4, 0)
        y = p.order(0, 5, 500, 99999)
        p.op(p.option(y, 800), m, 3, 0)
        p.op(p.option(y, 1500), NO_RES, 0, 4)
        self.assertAlmostEqual(p.solve(20).objective, 2100)


if __name__ == "__main__":
    unittest.main()
