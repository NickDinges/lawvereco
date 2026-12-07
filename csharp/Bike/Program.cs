// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Example: bike frame assembly (pilot scenario). All partners, prices and times are FICTITIOUS.
//
// Bill of materials (20 assemblies): tube 20× (CFRP or Al), dropout 40× (Al), bonding jig 1×
// → assembly at an ISO 9001 partner → shipped to the customer.
//
// Pipeline: 1 find candidates, 2 availability (cache), 3 hand-overs, 4 zones,
// 5 pricing (set-up costs), 6 combining (combined-shipping bundling),
// 7 capacity planning across multiple orders.
//
// Run: dotnet run -c Release --project Bike

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Lawvereco;

CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;

const uint RAW = 0, MACHINED = 1, FINISHED = 2, INSPECTED = 3;
const byte EU = 1, NATO = 2;
const uint MARKET = 0, CUSTOMER = 8;
const int TUBE = 0, DROPOUT = 1, JIG = 2;

Partner[] partners =
[
    new("Material market",     "--", EU | NATO, true,  true,  0.0),
    new("Alpha Milling",      "DE", EU | NATO, true,  true,  0.5),
    new("Beta Composites",    "DE", EU | NATO, true,  true,  0.3),
    new("Gamma Machining",  "PL", EU | NATO, true,  true,  0.3),
    new("Delta Finishing", "DE", EU | NATO, true,  true,  0.4),
    new("Epsilon Precision",       "CH", 0,         true,  true,  0.2),
    new("Zeta Print", "DE", EU | NATO, false, true,  0.3),
    new("Eta Works",   "DE", EU | NATO, true,  false, 0.1),
    new("Customer (pilot)", "DE", EU | NATO, true,  true,  0.0),
];

Part[] parts =
[
    new("Tube",             1, INSPECTED,  true,  true),
    new("Dropout",         2, INSPECTED,  true,  true),
    new("Bonding jig", 0, MACHINED, false, false),
];

static uint Bit(int i) => 1u << i;

(double days, double eur, double p) Leg(uint a, uint b)
{
    string la = partners[a].Country, lb = partners[b].Country;
    if (a == b) return (0, 0, 1);
    if (la == "CH" || lb == "CH") return (3, 320, 0.98);
    if (la == lb || la == "--") return (1, 120, 0.995);
    return (2, 220, 0.99);
}

var steps = new List<Step>();
void Mat(uint at, string name, uint ps, double unit) =>
    steps.Add(new(Kind.Material, "Material " + name, MARKET, at, RAW, RAW, ps, unit, 0, 2, 0.995, double.PositiveInfinity));
void Pr(uint at, string name, uint from, uint to, uint ps, double unit, double setup, double days, double p, double cap) =>
    steps.Add(new(Kind.Process, name, at, at, from, to, ps, unit, setup, days, p, cap));

Mat(1, "Al 7075", Bit(TUBE) | Bit(DROPOUT), 25);
Mat(3, "Al 7075", Bit(TUBE) | Bit(DROPOUT) | Bit(JIG), 25);
Mat(5, "Al 7075", Bit(TUBE) | Bit(DROPOUT), 25);
Mat(2, "CFRP prepreg", Bit(TUBE), 60);
Mat(6, "PA12 powder", Bit(JIG), 30);
Pr(1, "Milling Al tube",      RAW, MACHINED, Bit(TUBE), 85, 600, 3, 0.97, 40);
Pr(3, "Milling Al tube",      RAW, MACHINED, Bit(TUBE), 60, 400, 4, 0.95, 30);
Pr(5, "Milling Al tube",      RAW, MACHINED, Bit(TUBE), 70, 500, 2, 0.99, 60);
Pr(2, "Laminating CFRP tube",  RAW, FINISHED, Bit(TUBE), 140, 900, 3, 0.995, 40);
Pr(1, "Milling dropout",      RAW, MACHINED, Bit(DROPOUT), 22, 350, 2, 0.98, 120);
Pr(3, "Milling dropout",      RAW, MACHINED, Bit(DROPOUT), 15, 300, 3, 0.96, 80);
Pr(5, "Milling dropout",      RAW, MACHINED, Bit(DROPOUT), 18, 250, 1, 0.99, 200);
uint hb = Bit(TUBE) | Bit(DROPOUT);
Pr(3, "Anodising",            MACHINED, FINISHED, hb, 12, 150, 2, 0.99, 200);
Pr(4, "Anodising",            MACHINED, FINISHED, hb, 15, 120, 1, 0.995, 300);
Pr(4, "Inspection (CT + dimensional)",    FINISHED, INSPECTED, hb, 8, 200, 1, 0.99, 500);
Pr(5, "Inspection (CT + dimensional)",    FINISHED, INSPECTED, hb, 6, 150, 1, 0.995, 500);
Pr(6, "Inspection (visual)",       FINISHED, INSPECTED, hb, 4, 80, 1, 0.98, 500);
Pr(7, "Inspection (CT + dimensional)",    FINISHED, INSPECTED, hb, 5, 100, 1, 0.99, 500);
Pr(6, "Printing jig (3D)", RAW, MACHINED, Bit(JIG), 240, 50, 1, 0.99, 10);
Pr(3, "Milling jig",   RAW, MACHINED, Bit(JIG), 400, 200, 4, 0.99, 5);
foreach (var s in new[] { MACHINED, FINISHED, INSPECTED })
    for (uint a = 1; a < CUSTOMER; a++)
        for (uint b = 1; b < CUSTOMER; b++)
        {
            if (a == b) continue;
            var (d, e, p) = Leg(a, b);
            steps.Add(new(Kind.Transport, "Shipping", a, b, s, s, uint.MaxValue, e, 0, d, p, double.PositiveInfinity));
        }

double Qty(int pi, double assemblies) => parts[pi].PerAssembly > 0 ? parts[pi].PerAssembly * assemblies : 1;

// Step 2: convert availability from the cache into metrics
Kpi ToKpi(Step s, double q, double assemblies)
{
    switch (s.Kind)
    {
        case Kind.Material: return new(s.Days, s.Unit * q, s.P, s.Cap);
        case Kind.Transport: return new(s.Days, s.Unit, s.P, s.Cap);
    }
    double load = partners[s.A].Load;
    double queue = 10 * load * load * load, prod = 7 * q / s.Cap;
    return new(s.Days + prod + queue, s.Unit * q, s.P * (1 - 0.15 * load * load), s.Cap / (q / assemblies));
}

// Steps 3 + 4: constraints
Reject Check(Step s, int pi)
{
    var part = parts[pi];
    if ((s.Parts & Bit(pi)) == 0) return Reject.Capability;
    Partner pa = partners[s.A], pb = partners[s.B];
    if (part.EUOnly && ((pa.Zone & EU) == 0 || (pb.Zone & EU) == 0)) return Reject.Zone; // simplified
    if (s.Kind == Kind.Process && part.Iso9001 && !pa.Iso9001) return Reject.Certificate;
    if (s.Kind == Kind.Transport && s.A != s.B && !(pa.Nda && pb.Nda)) return Reject.Handover;
    return Reject.Ok;
}

Network<M> BuildNet<M>(Category states, Func<Step, M> f) where M : struct, IMetric<M>
{
    var b = new NetworkBuilder<M>(states, (uint)partners.Length);
    for (int i = 0; i < steps!.Count; i++)
    {
        var s = steps[i];
        if (s.Kind == Kind.Process) b.Step(s.From, s.To, s.A, f(s), (uint)i);
        else b.Transport(s.From, s.A, s.B, f(s), (uint)i);
    }
    return b.Build();
}

double Savings(IEnumerable<Priced> pick)
{
    var legs = pick.SelectMany(c => c.Steps).Select(t => steps[(int)t]).Where(s => s.Kind == Kind.Transport)
                   .Select(s => (s.A, s.B)).OrderBy(x => x.A).ThenBy(x => x.B).ToList();
    double sum = 0;
    for (int i = 1; i < legs.Count; i++) if (legs[i] == legs[i - 1]) sum += Leg(legs[i].A, legs[i].B).eur;
    return sum;
}

uint[] assemblySites = [1, 4, 7];
const double ASSEMBLY_CAP = 50; // assemblies per week
Kpi AssemblyKpi(double assemblies) => new(2 + 7 * assemblies / ASSEMBLY_CAP, 30 * assemblies + 300, 0.99, ASSEMBLY_CAP);

// Steps 1–6 for the given number of assemblies; Pareto front sorted by days
List<Offer> Offers(Category states, double assemblies, bool log)
{
    var fronts = new List<List<Priced>>[parts.Length]; // [part][assembly site]
    int labels = 0;
    for (int pi = 0; pi < parts.Length; pi++)
    {
        var part = parts[pi]; int pidx = pi; double q = Qty(pi, assemblies);
        var net = BuildNet<Kpi>(states, s => ToKpi(s, q, assemblies));
        var fr = Solve.ParetoSearch<Kpi>(net, [(net.Node(RAW, MARKET), Kpi.Unit)], e => Check(steps[(int)e.Tag], pidx) == Reject.Ok, 64);
        labels += fr.LabelsCreated;
        fronts[pi] = new();
        foreach (var m in assemblySites)
        {
            var priced = new List<(Kpi Value, uint[] Item)>();
            foreach (var c in fr.At(net.Node(part.Target, m)))
            {
                var tags = c.Path.Select(e => net.Edges[(int)e].Tag).ToArray();
                var v = tags.Aggregate(c.Value, (acc, t) => acc.Seq(Kpi.Cost(steps[(int)t].Setup))); // set-up costs
                Solve.ParetoInsert(priced, v, tags);
            }
            fronts[pi].Add(priced.Select(x => new Priced(x.Value, x.Item)).ToList());
        }
    }
    if (log)
    {
        Console.WriteLine($"\nSearch: {labels} labels created");
        double q = Qty(TUBE, assemblies);
        var net = BuildNet<Tropical>(states, s => new Tropical(ToKpi(s, q, assemblies).Days));
        var t = Solve.ParetoSearch<Tropical>(net, [(net.Node(RAW, MARKET), Tropical.Unit)], e => Check(steps[(int)e.Tag], TUBE) == Reject.Ok, 64)
                     .At(net.Node(INSPECTED, 4));
        var kf = fronts[TUBE][1];
        Console.WriteLine($"Tube → Delta Finishing: shortest path (Tropical) = {t[0].Value.Value:F1} days, 1 solution; Kpi Pareto front = {kf.Count} solutions, fastest {kf.Min(c => c.Value.Days):F1} days");
    }

    var front = new List<(Kpi Value, Offer Item)>();
    for (int mi = 0; mi < assemblySites.Length; mi++)
    {
        uint m = assemblySites[mi];
        var pm = partners[m];
        if (!pm.Iso9001 || !pm.Nda) { if (log) Console.WriteLine($"Assembly site {pm.Name,-18} rejected (ISO 9001/NDA missing)"); continue; }
        var opts = parts.Select((_, pi) => (IReadOnlyList<Priced>)fronts[pi][mi]).ToList();
        var (d, e, p) = Leg(m, CUSTOMER);
        var shipping = new Kpi(d, e, p, double.PositiveInfinity);
        var res = Solve.Combine<Kpi, Priced>(opts, 1_000_000, pick =>
        {
            var v = pick[0].Value;
            foreach (var c in pick.Skip(1)) v = v.Par(c.Value);
            return v.Seq(Kpi.Cost(-Savings(pick))).Seq(AssemblyKpi(assemblies)).Seq(shipping);
        });
        foreach (var (v, ch) in res)
            Solve.ParetoInsert(front, v, new Offer(v, m, ch.Select((ci, pi) => opts[pi][ci]).ToArray()));
    }
    return front.Select(x => x.Item).OrderBy(a => a.Value.Days).ToList();
}

string Describe(Priced c) => string.Join(" → ", c.Steps.Select(t => steps[(int)t]).Where(s => s.Kind == Kind.Process)
                                                      .Select(s => $"{s.Name} @ {partners[s.A].Name}"));
string Brief(Priced c)
{
    var s = c.Steps.Select(t => steps[(int)t]).First(s => s.Kind == Kind.Process);
    return $"{(s.Name.Contains("CFRP") ? "CFRP" : "Al")} @ {partners[s.A].Name}";
}
string Fmt(Kpi k) => $"{k.Days,5:F1} days | {k.Eur,6:F0} € | reliability {100 * k.POk,4:F1} % | bottleneck {k.Cap,3:F0} asm/week";

// ── Step 7: capacity planning ──
Order[] orders =
[
    new("A1 Pilot batch", 20, 26, 800),
    new("A2 City bikes",        30, 30, 500),
    new("A3 Rush order",        10, 20, 2000),
    new("A4 Series",             40, 42, 300),
    new("A5 Spare parts",      15, 28, 600),
];
const double REJECT_PENALTY = 100_000;
const uint HORIZON = 120;

static string Family(string name) => name.Split(' ')[0];

(Dictionary<(uint, string), uint> ids, List<string> names) Resources(Planner p)
{
    var ids = new Dictionary<(uint, string), uint>();
    var names = new List<string>();
    var keys = steps.Where(s => s.Kind == Kind.Process).Select(s => (s.A, Family(s.Name)))
                    .Concat(assemblySites.Select(m => (m, "Assembly")));
    foreach (var k in keys)
        if (!ids.ContainsKey(k))
        {
            ids[k] = p.Resource(1 - partners[k.Item1].Load);
            names.Add($"{partners[k.Item1].Name} / {k.Item2}");
        }
    return (ids, names);
}

// Offer → planning option (DAG of operations)
void AsOption(Planner p, Dictionary<(uint, string), uint> ids, uint order, double assemblies, Offer a)
{
    uint opt = p.Option(order, a.Value.Eur);
    var ends = new List<uint>();
    for (int pi = 0; pi < a.Parts.Length; pi++)
    {
        double q = Qty(pi, assemblies), delay = 0;
        uint[] prev = [];
        foreach (var t in a.Parts[pi].Steps)
        {
            var s = steps[(int)t];
            if (s.Kind == Kind.Process)
            {
                prev = [p.Op(opt, ids[(s.A, Family(s.Name))], 7 * q / s.Cap, delay + s.Days, prev)];
                delay = 0;
            }
            else delay += s.Days;
        }
        ends.Add(delay > 0 ? p.Op(opt, Planner.NoRes, 0, delay, prev) : prev[0]);
    }
    uint mo = p.Op(opt, ids[(a.Site, "Assembly")], 7 * assemblies / ASSEMBLY_CAP, 2, ends.ToArray());
    p.Op(opt, Planner.NoRes, 0, Leg(a.Site, CUSTOMER).days, mo);
}

void Report(string title, Planner p, Lawvereco.Plan plan, List<List<Offer>> catalog)
{
    Console.WriteLine($"\n{title}");
    Console.WriteLine("  Order                Asm    Due  | Tube                    | Assembly site     | finish   late       cost");
    double cost = 0, lateness = 0, penalty = 0;
    for (int o = 0; o < orders.Length; o++)
    {
        var a = orders[o];
        if (plan.Choice[o] is not uint x) { Console.WriteLine($"  {a.Name,-20} {a.Assemblies,3} {a.Due,6:F0}  | rejected"); continue; }
        int k = p.OptionsOf((uint)o).ToList().IndexOf(x);
        var offs = catalog[o][k];
        double late = plan.Lateness(p, (uint)o), c = p.OptionCost(x);
        cost += c; lateness += late; penalty += late * a.Penalty;
        Console.WriteLine($"  {a.Name,-20} {a.Assemblies,3} {a.Due,6:F0}  | {Brief(offs.Parts[TUBE]),-23} | {partners[offs.Site].Name,-17} | {plan.Finish[o],5:F1} {late,6:F1} d {c,9:F0} €");
    }
    Console.WriteLine($"  Total: cost {cost:F0} €, lateness {lateness:F1} days, penalties {penalty:F0} €, objective {plan.Objective:F0} €");
}

// ───────── Main ─────────
var states = Category.Chain(4); // raw → machined → surface-finished → inspected
states.Verify();

try { new NetworkBuilder<Kpi>(states, 1).Step(INSPECTED, FINISHED, 0, Kpi.Unit, 0); }
catch (CategoryException e) { Console.WriteLine($"Type check 'anodising after inspection' (inspected → surface-finished): {e.Message}\n"); }

Console.WriteLine("== Constraints (steps 3 + 4) ==");
for (int pi = 0; pi < parts.Length; pi++)
{
    var c = new int[5];
    foreach (var s in steps) c[(int)Check(s, pi)]++;
    Console.WriteLine($"{parts[pi].Name,-17} excluded: {c[1],3} capability, {c[2],3} certificate, {c[3],3} hand-over (NDA), {c[4],3} zone");
}

double asmCount = 20;
var front = Offers(states, asmCount, true);
Console.WriteLine($"\n== Pareto front: {front.Count} offers for {asmCount} bike frames ==");
Console.WriteLine(" #  Days      EUR  Rel.  | Tube                    | Dropout                 | Assembly site");
for (int i = 0; i < front.Count; i++)
{
    var a = front[i]; var v = a.Value;
    Console.WriteLine($"{i + 1,2} {v.Days,5:F1} {v.Eur,8:F0} {100 * v.POk,4:F1}% | {Brief(a.Parts[TUBE]),-23} | {Brief(a.Parts[DROPOUT]),-23} | {partners[a.Site].Name}");
}
int Best(Func<Kpi, double> key) => Enumerable.Range(0, front.Count).MinBy(i => key(front[i].Value));
foreach (var (title, i) in new[] { ("Fastest", Best(k => k.Days)), ("Cheapest", Best(k => k.Eur)), ("Most reliable", Best(k => -k.POk)) })
{
    var a = front[i];
    Console.WriteLine($"\n{title} (No. {i + 1}): {Fmt(a.Value)}");
    for (int pi = 0; pi < a.Parts.Length; pi++) Console.WriteLine($"  {parts[pi].Name,-17} {Describe(a.Parts[pi])}");
    Console.WriteLine($"  {"Assembly",-17} Bonding @ {partners[a.Site].Name} → shipped to {partners[CUSTOMER].Name}");
    double ers = Savings(a.Parts);
    if (ers > 0) Console.WriteLine($"  {"Bundling",-17} {ers:F0} € saved by combined shipping");
}

// Step 7: several orders compete for the same capacities
Console.WriteLine($"\n\n== Step 7: capacity planning across {orders.Length} orders ==");
var planner = new Planner(HORIZON);
var (rids, rnames) = Resources(planner);
uint autoclave = rids[(2u, "Laminating")]; // availability cache: maintenance
planner.Reserve(autoclave, 3, 10, 1);
Console.WriteLine($"{rnames.Count} machine groups, maintenance: {rnames[(int)autoclave]} blocked on days 3–10");

var catalog = new List<List<Offer>>();
foreach (var a in orders)
{
    uint o = planner.Order(0, a.Due, a.Penalty, REJECT_PENALTY);
    var offs = Offers(states, a.Assemblies, false);
    foreach (var x in offs) AsOption(planner, rids, o, a.Assemblies, x);
    Console.WriteLine($"  {a.Name,-20} {a.Assemblies,3} asm, due day {a.Due,2}, {a.Penalty,4:F0} €/day late: {offs.Count} offers");
    catalog.Add(offs);
}

var seq = Enumerable.Range(0, orders.Length).Select(i => (uint)i).OrderBy(i => orders[i].Due).ToArray();
var naiveChoice = Enumerable.Range(0, orders.Length).Select(o => (uint?)planner.OptionsOf((uint)o)[0]).ToArray();
var naive = planner.Evaluate(seq, naiveChoice);
Report("Naive (every order picks its fastest offer as if it were alone):", planner, naive, catalog);

var plan = planner.Solve(50);
Report("Planned (multi-start heuristic + local search, shared capacities):", planner, plan, catalog);
Console.WriteLine($"  Savings vs. naive: {naive.Objective - plan.Objective:F0} €");

Console.WriteLine("\nMachine-group utilisation on days 0–30 (planned):");
var util = Enumerable.Range(0, rnames.Count)
    .Select(r => { double c = planner.Capacity((uint)r, 0, 30); return (u: c > 0 ? plan.Used((uint)r, 0, 30) / c : 0, r); })
    .Where(x => x.u > 0).OrderByDescending(x => x.u).Take(6);
foreach (var (u, r) in util) Console.WriteLine($"  {rnames[r],-38} {100 * u,5:F1} %");

record Partner(string Name, string Country, byte Zone, bool Iso9001, bool Nda, double Load);
record Part(string Name, double PerAssembly, uint Target, bool Iso9001, bool EUOnly);
enum Kind { Material, Process, Transport }
enum Reject { Ok, Capability, Certificate, Handover, Zone }
record Step(Kind Kind, string Name, uint A, uint B, uint From, uint To, uint Parts,
            double Unit, double Setup, double Days, double P, double Cap);
record Priced(Kpi Value, uint[] Steps);
record Offer(Kpi Value, uint Site, Priced[] Parts);
record Order(string Name, double Assemblies, double Due, double Penalty);
