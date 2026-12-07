// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Stress test for the capacity planner on random instances (part of the conformance suite).
// Run: dotnet run -c Release --project Stress

using System;
using System.Globalization;
using System.Linq;
using Lawvereco;

CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;

var rng = new Lcg(42);
foreach (int n in new[] { 8, 16, 24 })
{
    var p = Instance(n, rng);
    var plan = p.Solve(50);
    double late = 0;
    for (uint o = 0; o < n; o++) late += plan.Lateness(p, o);
    int rejected = plan.Choice.Count(c => c == null);
    Console.WriteLine($"orders {n,2}: objective {plan.Objective:F4}, total lateness {late:F4}, rejected {rejected}");
}

static Planner Instance(int n, Lcg rng)
{
    var p = new Planner(200);
    var res = Enumerable.Range(0, 12).Select(i => p.Resource(0.5 + (i % 3) * 0.25)).ToArray();
    for (int o = 0; o < n; o++)
    {
        uint order = p.Order(0, 8 + o % 10, 100 + rng.Next(900), 1e6);
        for (int k = 0; k < 6; k++)
        {
            uint opt = p.Option(order, 1000 + rng.Next(5000));
            uint[] prev = [];
            for (int j = 0; j < 3; j++)
            {
                uint r = res[rng.Next(12)];
                double units = 1 + rng.Next(30) / 10.0;
                double delay = rng.Next(3);
                prev = [p.Op(opt, r, units, delay, prev)];
            }
            p.Op(opt, Planner.NoRes, 0, 1, prev);
        }
    }
    return p;
}

/// <summary>Linear congruential generator, identical in all five languages.</summary>
sealed class Lcg(ulong seed)
{
    ulong s = seed;
    public ulong Next(ulong m) { s = (s * 1103515245 + 12345) % 2147483648; return s % m; }
}
