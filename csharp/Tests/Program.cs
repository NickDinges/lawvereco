// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Dependency-free tests + mini benchmark: dotnet run -c Release --project Tests
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using Lawvereco;

static void Check(bool ok, string what) { if (!ok) throw new Exception("FAIL: " + what); Console.WriteLine("ok  " + what); }
static bool Throws(Action a) { try { a(); return false; } catch (CategoryException) { return true; } }

static Category Cyclic(uint k)
{
    var b = new Category.Builder(1, (int)k, (int)(k * k));
    uint o = b.Object();
    var g = new uint[k]; g[0] = b.Id(o);
    for (uint i = 1; i < k; i++) g[i] = b.Morphism(o, o);
    for (uint i = 0; i < k; i++) for (uint j = 0; j < k; j++) b.Compose(g[i], g[j], g[(i + j) % k]);
    return b.Build();
}

var z5 = Cyclic(5);
z5.Verify(); z5.Op().Verify();
Check(z5.Compose(2, 3) == 0 && z5.Hom(0, 0).Length == 5, "category laws, op, hom");

var bb = new Category.Builder();
uint x = bb.Object(); uint f = bb.Morphism(x, x);
Check(Throws(() => bb.Build().Verify()), "missing composite detected");
bb.Compose(f, f, f).Compose(f, f, bb.Id(x));
Check(Throws(() => bb.Build()), "conflict detected");

Category z4 = Cyclic(4), z2 = Cyclic(2);
var red = new Functor(z4, z2, [0u], [0u, 1, 0, 1]);
Check(Throws(() => new Functor(z4, z2, [0u], [0u, 1, 1, 1])), "bad functor rejected");
Functor.Compose(Functor.Identity(z2), red).Verify();
var id4 = Functor.Identity(z4);
var a = new NatTrans(id4, id4, [1u]);
Check(NatTrans.Vertical(a, a)[0] == 2, "functor composition, nat trans, vertical");

var ab = new Category.Builder(); uint p = ab.Object(), q = ab.Object(); uint arr = ab.Morphism(p, q);
var A = ab.Build();
var P = Category.Product(A, A); P.Verify();
Check(P.Objects == 4 && P.Morphisms == 9 && P.Hom(0, 3).Length == 1 && P.Hom(0, 3)[0] == arr * A.Morphisms + arr, "product");
var ob = new Category.Builder(); ob.Object(); var one = ob.Build();
var fx = new Functor(one, A, [0u], [A.Id(0)]); var fy = new Functor(one, A, [1u], [A.Id(1)]);
_ = new NatTrans(fx, fy, [arr]);
Check(Throws(() => new NatTrans(fy, fx, [arr])), "naturality check");

// Solver
var chain = Category.Chain(3); chain.Verify();
var nb = new NetworkBuilder<Tropical>(chain, 1).Step(0, 2, 0, new(1), 0);
Check(Throws(() => nb.Step(2, 1, 0, new(1), 0)), "illegal step rejected");
var s1 = Category.Chain(1);
var kn = new NetworkBuilder<Kpi>(s1, 3).Transport(0, 0, 2, new(1, 100, .99, 10), 0)
    .Transport(0, 0, 1, new(2, 10, .99, 10), 1).Transport(0, 1, 2, new(2, 10, .99, 10), 2).Build();
var tn = new NetworkBuilder<Tropical>(s1, 3).Transport(0, 0, 2, new(1), 0)
    .Transport(0, 0, 1, new(2), 1).Transport(0, 1, 2, new(2), 2).Build();
var kf = Solve.ParetoSearch<Kpi>(kn, [(0u, Kpi.Unit)], _ => true, 16).At(2);
var tf = Solve.ParetoSearch<Tropical>(tn, [(0u, Tropical.Unit)], _ => true, 16).At(2);
Check(kf.Count == 2 && tf.Count == 1 && tf[0].Value.Value == 1, "pareto front vs shortest path");
var comb = Solve.Combine<Kpi, Kpi>(new List<IReadOnlyList<Kpi>> { new[] { new Kpi(1, 10, 1, 1), new Kpi(3, 5, 1, 1) }, new[] { new Kpi(2, 1, 1, 1) } },
    100, p => p[0].Par(p[1]));
Check(comb.Count == 2, "combine");
var tbld = new NetworkBuilder<Kpi>(Category.Chain(1), 2);
foreach (var (i, d, e) in new[] { (0u, 1.0, 30.0), (1u, 2.0, 20.0), (2u, 3.0, 10.0) }) tbld.Transport(0, 0, 1, new(d, e, 1, 1), i);
var tnet = tbld.Build();
var tfull = Solve.ParetoSearch<Kpi>(tnet, [(0u, Kpi.Unit)], _ => true, 16);
var tcut = Solve.ParetoSearch<Kpi>(tnet, [(0u, Kpi.Unit)], _ => true, 2);
Check(tfull.At(1).Count == 3 && tfull.Truncated == 0 && tcut.At(1).Count == 2 && tcut.Truncated == 1, "truncation is reported");

// Planner
static Planner Small()
{
    var p = new Planner(60);
    uint m1 = p.Resource(1), m2 = p.Resource(1);
    p.Reserve(m2, 0, 3, 1);
    foreach (var (dl, late) in new[] { (5.0, 1000.0), (6.0, 1000.0), (12.0, 100.0) })
    {
        uint o = p.Order(0, dl, late, 1e6);
        uint a = p.Option(o, 100); p.Op(a, m1, 4, 0);
        uint b = p.Option(o, 300); uint w = p.Op(b, Planner.NoRes, 0, 1); p.Op(b, m2, 4, 0, w);
    }
    return p;
}
var fp = new Planner(10); uint fr = fp.Resource(0.5); uint fo = fp.Order(0, 100, 0, 0); uint fopt = fp.Option(fo, 0); fp.Op(fopt, fr, 1, 0.5);
var fpl = fp.Evaluate([0u], new uint?[] { fopt });
Check(Math.Abs(fpl.Finish[0] - 2.5) < 1e-9 && Math.Abs(fpl.Used(fr, 0, 10) - 1) < 1e-9, "fluid capacity model");
var sp = Small();
var heur = sp.Solve(20); var exact = sp.SolveExact(1_000_000);
bool capOk = true;
for (uint r = 0; r < 2; r++) for (uint d = 0; d < 60; d++) capOk &= heur.Used(r, d, d + 1) <= 1 + 1e-9;
Check(Math.Abs(heur.Objective - exact.Objective) < 1e-6 && capOk, "planner heuristic = exact optimum, capacity respected");

var cp = new Planner(30); uint cm = cp.Resource(1);
uint cx = cp.Order(0, 4, 100, 99999); uint cox = cp.Option(cx, 1000); cp.Op(cox, cm, 4, 0);
uint cy = cp.Order(0, 5, 500, 99999); uint coy = cp.Option(cy, 800); cp.Op(coy, cm, 3, 0);
uint coe = cp.Option(cy, 1500); cp.Op(coe, Planner.NoRes, 0, 4);
Check(Math.Abs(cp.Solve(20).Objective - 2100) < 1e-9, "compound move (reorder + reassign)");
var bp = Small(); var btiny = bp.SolveWithBudget(50, 1); var bfull = bp.Solve(50);
Check(btiny.Objective >= bfull.Objective - 1e-9 && btiny.Choice.All(c => c != null), "budget still gives a valid plan");

// metric laws on random dyadic values (exact in floating point)
ulong lseed = 7;
ulong Nxt(ulong m) { lseed = (lseed * 1103515245 + 12345) % 2147483648; return lseed % m; }
Kpi Sample() { double d = Nxt(21) * 0.25, e = Nxt(101), p = 0.25 * (1 + Nxt(4)); double c = Nxt(5) == 0 ? double.PositiveInfinity : 1 + Nxt(10); return new(d, e, p, c); }
bool lawsOk = true;
for (int i = 0; i < 500; i++)
{
    Kpi ka = Sample(), kb = Sample(), kc = Sample(), kd = Sample();
    lawsOk &= Kpi.Unit.Seq(ka) == ka && ka.Seq(Kpi.Unit) == ka && ka.Seq(kb).Seq(kc) == ka.Seq(kb.Seq(kc))
        && ka.Par(kb).Par(kc) == ka.Par(kb.Par(kc)) && ka.Par(kb) == kb.Par(ka)
        && ka.Leq(ka) && (!(ka.Leq(kb) && kb.Leq(kc)) || ka.Leq(kc))
        && (!ka.Leq(kb) || (ka.Seq(kc).Leq(kb.Seq(kc)) && kc.Seq(ka).Leq(kc.Seq(kb)) && ka.Par(kc).Leq(kb.Par(kc))))
        && ka.Leq(ka.Seq(kb))
        && ka.Seq(kc).Par(kb.Seq(kd)).Leq(ka.Par(kb).Seq(kc.Par(kd)));
}
Check(lawsOk, "metric laws (monoids, preorder, monotonicity, lax interchange)");

var big = Cyclic(256);
long before = GC.GetAllocatedBytesForCurrentThread();
var sw = Stopwatch.StartNew(); uint s = 0; const int N = 100_000_000;
for (int i = 0; i < N; i++) s += big.Compose((uint)(i & 255), (uint)((i >> 8) & 255));
sw.Stop();
Console.WriteLine($"Compose: {sw.Elapsed.TotalNanoseconds / N:F2} ns/op, {GC.GetAllocatedBytesForCurrentThread() - before} B allocated in total for {N:N0} calls (chk {s}); use -c Release for representative timings");
