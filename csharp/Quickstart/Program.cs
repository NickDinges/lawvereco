// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Quick start: the three building blocks of the library in three small examples.
// Run: dotnet run --project Quickstart

using System;
using System.Globalization;
using System.Linq;
using Lawvereco;

CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
double inf = double.PositiveInfinity;

// ── Part A: a category – the "4-hour clock" ──
var b = new Category.Builder();
uint o = b.Object();                                   // a single object
var g = new uint[4]; g[0] = b.Id(o);
for (int k = 1; k < 4; k++) g[k] = b.Morphism(o, o);   // g[k] = "turn forward k hours"
for (int i = 0; i < 4; i++)
    for (int j = 0; j < 4; j++) b.Compose(g[i], g[j], g[(i + j) % 4]);
var clock = b.Build();
clock.Verify();                                          // checks associativity and completeness
Console.WriteLine($"A) 3 hours, then 1 hour = {clock.Compose(g[1], g[3])} hours (12 o'clock = 0)");

var b2 = new Category.Builder();
uint o2 = b2.Object();
uint[] h = [b2.Id(o2), b2.Morphism(o2, o2)];
for (int i = 0; i < 2; i++)
    for (int j = 0; j < 2; j++) b2.Compose(h[i], h[j], h[(i + j) % 2]);
var parity = b2.Build();
var F = new Functor(clock, parity, [0u], [0u, 1, 0, 1]);   // checked on creation
Console.WriteLine($"A) Functor ok: 3 hours is {(F.Mor(g[3]) == 1 ? "odd" : "even")}");

// ── Part B: finding trade-offs (Pareto front) ──
const uint raw = 0, done = 1, warehouse = 0, north = 1, south = 2;
var states = Category.Chain(2);                     // raw → done
var net = new NetworkBuilder<Kpi>(states, 3)
    .Transport(raw, warehouse, north, new(1, 50, 1, inf), 0)
    .Transport(raw, warehouse, south, new(2, 30, 1, inf), 1)
    .Step(raw, done, north, new(3, 400, 1, inf), 2)   // fast, expensive
    .Step(raw, done, south, new(5, 250, 1, inf), 3)   // slow, cheap
    .Transport(done, north, warehouse, new(1, 50, 1, inf), 4)
    .Transport(done, south, warehouse, new(2, 30, 1, inf), 5)
    .Build();
var offers = Solve.ParetoSearch<Kpi>(net, [(net.Node(raw, warehouse), Kpi.Unit)], _ => true, 16).At(net.Node(done, warehouse));
foreach (var c in offers.OrderBy(c => c.Value.Days))
    Console.WriteLine($"B) Offer: {c.Value.Days:F0} days, {c.Value.Eur:F0} €");

// same search, different calculation rule: only days = classic shortest path
var nt = new NetworkBuilder<Tropical>(states, 3);
foreach (var e in net.Edges.ToArray())
{
    uint s1 = net.State(e.Src), s2 = net.State(e.Dst), l1 = net.Loc(e.Src), l2 = net.Loc(e.Dst);
    if (s1 == s2) nt.Transport(s1, l1, l2, new(e.Value.Days), e.Tag); else nt.Step(s1, s2, l1, new(e.Value.Days), e.Tag);
}
var sp = nt.Build();
var t = Solve.ParetoSearch<Tropical>(sp, [(sp.Node(raw, warehouse), Tropical.Unit)], _ => true, 16).At(sp.Node(done, warehouse));
Console.WriteLine($"B) Shortest path: {t[0].Value.Value:F0} days");

// ── Part C: two orders, one machine ──
var p = new Planner(30);                               // planning horizon: 30 days
uint mill = p.Resource(1.0);                         // 1 machine-day per day
uint x = p.Order(0, 4, 100, 99999);                 // due day 4, €100 per day late
uint ox = p.Option(x, 1000); p.Op(ox, mill, 4, 0);         // 4 machine-days
uint y = p.Order(0, 5, 500, 99999);
uint oy = p.Option(y, 800); p.Op(oy, mill, 3, 0);          // own mill
uint oyExt = p.Option(y, 1500); p.Op(oyExt, Planner.NoRes, 0, 4); // external, no machine
var plan = p.Solve(20);
foreach (var (id, name) in new[] { (x, "X"), (y, "Y") })
{
    string choice = plan.Choice[id] == oyExt ? "external" : "own mill";
    Console.WriteLine($"C) Order {name}: {choice}, finished on day {plan.Finish[id]:F0}, late by {plan.Lateness(p, id):F0} days");
}
Console.WriteLine($"C) Total cost incl. penalties: {plan.Objective:F0} €");
