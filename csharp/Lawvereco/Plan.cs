// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Capacity planning across multiple orders (assignment + scheduling).
//
// Model:
//  * Resource: machine group with a capacity per day; subtract load already booked via Reserve.
//  * Order: release, due date, lateness penalty (per day), rejection penalty.
//  * Option: delivery alternative (e.g. a Pareto offer) with a cost and a DAG of operations.
//  * Operation: waits for its predecessors, then Delay days, then Units of work on a resource
//    (fluid model: uses the free capacity of each day).
//
// Objective: Σ cost + penalty · lateness (rejected: rejection penalty). NP-hard.
// Solve = multi-start (regret, EDD-greedy, EDD-cheapest, EDD-fastest) + local search.
// SolveExact = full enumeration for small instances.

using System;
using System.Collections.Generic;

namespace Lawvereco;

/// <summary>Result of a planning run.</summary>
public sealed class Plan
{
    public double Objective { get; internal set; }
    public uint[] Sequence { get; internal set; } = [];
    /// <summary>Chosen option per order (null = rejected).</summary>
    public uint?[] Choice { get; internal set; } = [];
    /// <summary>Finish time per order (NaN if rejected).</summary>
    public double[] Finish { get; internal set; } = [];
    public double[] OpStart { get; internal set; } = [];
    public double[] OpFinish { get; internal set; } = [];
    internal double[] used = [];
    internal int horizon;

    /// <summary>Units of resource r used on days [from, to).</summary>
    public double Used(uint r, uint from, uint to)
    {
        int b = (int)r * horizon; double s = 0;
        for (int d = (int)from; d < Math.Min((int)to, horizon); d++) s += used[b + d];
        return s;
    }

    /// <summary>Lateness of an order in days.</summary>
    public double Lateness(Planner p, uint order) =>
        double.IsNaN(Finish[order]) ? 0 : Math.Max(Finish[order] - p.Deadline(order), 0);
}

/// <summary>Planning problem and solver.</summary>
public sealed class Planner(uint horizonDays)
{
    /// <summary>Operation without a resource (pure waiting time / transport).</summary>
    public const uint NoRes = uint.MaxValue;
    const double Eps = 1e-9;
    /// <summary>Swap and relocate moves only consider positions within this distance
    /// (large-instance speed-up; instances with up to Window + 1 orders are searched exhaustively).</summary>
    const int Window = 10;

    struct OpRec { public uint Res; public double Units, Delay; public uint PredLo, PredHi; }
    struct OptRec { public uint Order; public double Cost; public uint OpLo, OpHi; }
    sealed class OrderRec { public double Release, Deadline, Late, Reject; public List<uint> Options = new(); }

    sealed class Scratch
    {
        public double[] Free = [];
        public List<(int i, double a)> Log = new();
        public List<double> Fin = new();
        public long Evals, Budget = long.MaxValue;
    }

    /// <summary>Baseline of the current solution for incremental evaluation: snapshots of the free
    /// capacity every Stride positions and running score sums (Prefix[k] = Σ scores before k).
    /// A move that changes the plan from position p on only re-simulates from the nearest snapshot
    /// at or before p; the results are bit-identical to a full evaluation.</summary>
    sealed class Base
    {
        public int Stride;
        public List<double> Snaps = new();
        public List<double> Prefix = new();
    }

    readonly int horizon = (int)horizonDays;
    readonly List<double> cap = new();
    uint nres;
    readonly List<OrderRec> orders = new();
    readonly List<OptRec> opts = new();
    readonly List<OpRec> ops = new();
    readonly List<uint> preds = new();

    public uint Horizon => (uint)horizon;

    /// <summary>Resource with perDay units of capacity per day.</summary>
    public uint Resource(double perDay)
    {
        for (int i = 0; i < horizon; i++) cap.Add(Math.Max(perDay, 0));
        return nres++;
    }

    /// <summary>Subtracts booked capacity (unitsPerDay on days [from, to)).</summary>
    public void Reserve(uint r, uint from, uint to, double unitsPerDay)
    {
        if (r >= nres) throw new CategoryException("resource out of range");
        int b = (int)r * horizon;
        for (int d = (int)from; d < Math.Min((int)to, horizon); d++) cap[b + d] = Math.Max(cap[b + d] - unitsPerDay, 0);
    }

    /// <summary>Available capacity of resource r on days [from, to).</summary>
    public double Capacity(uint r, uint from, uint to)
    {
        int b = (int)r * horizon; double s = 0;
        for (int d = (int)from; d < Math.Min((int)to, horizon); d++) s += cap[b + d];
        return s;
    }

    public uint Order(double release, double deadline, double latePerDay, double rejectPenalty)
    {
        orders.Add(new OrderRec { Release = release, Deadline = deadline, Late = latePerDay, Reject = rejectPenalty });
        return (uint)orders.Count - 1;
    }

    /// <summary>New option; its operations must follow immediately.</summary>
    public uint Option(uint order, double cost)
    {
        if (order >= orders.Count) throw new CategoryException("order out of range");
        uint id = (uint)opts.Count;
        orders[(int)order].Options.Add(id);
        uint n = (uint)ops.Count;
        opts.Add(new OptRec { Order = order, Cost = cost, OpLo = n, OpHi = n });
        return id;
    }

    /// <summary>Operation of the most recently created option. after = predecessors in the same option.</summary>
    public uint Op(uint option, uint res, double units, double delay, params uint[] after)
    {
        if (option + 1 != opts.Count) throw new CategoryException("operations must follow their option");
        if (res != NoRes && res >= nres) throw new CategoryException("resource out of range");
        uint id = (uint)ops.Count, lo = opts[(int)option].OpLo;
        foreach (var x in after) if (x < lo || x >= id) throw new CategoryException("predecessor must be an earlier op of the same option");
        uint pl = (uint)preds.Count;
        preds.AddRange(after);
        ops.Add(new OpRec { Res = res, Units = Math.Max(units, 0), Delay = Math.Max(delay, 0), PredLo = pl, PredHi = (uint)preds.Count });
        var o = opts[(int)option]; o.OpHi = id + 1; opts[(int)option] = o;
        return id;
    }

    public uint Orders => (uint)orders.Count;
    public IReadOnlyList<uint> OptionsOf(uint order) => orders[(int)order].Options;
    public double OptionCost(uint option) => opts[(int)option].Cost;
    public double Deadline(uint order) => orders[(int)order].Deadline;

    // ───────── Simulation ─────────

    Scratch NewScratch() => new() { Free = cap.ToArray() };

    void Reset(Scratch s) { cap.CopyTo(s.Free); s.Log.Clear(); }

    bool Consume(Scratch s, uint r, double t, double units, out double finish)
    {
        finish = t;
        if (units <= Eps) return true;
        int b = (int)r * horizon;
        double rem = units;
        int d = (int)Math.Floor(t);
        while (d < horizon)
        {
            double frac = Math.Min(d + 1.0 - t, 1.0);
            double avail = Math.Min(s.Free[b + d], cap[b + d] * frac);
            if (avail > Eps)
            {
                if (rem <= avail + Eps)
                {
                    s.Free[b + d] -= rem; s.Log.Add((b + d, rem));
                    finish = t + frac * Math.Min(rem / avail, 1.0);
                    return true;
                }
                s.Free[b + d] -= avail; s.Log.Add((b + d, avail));
                rem -= avail;
            }
            d++; t = d;
        }
        return false;
    }

    static void Undo(Scratch s, int mark)
    {
        while (s.Log.Count > mark)
        {
            var (i, a) = s.Log[^1];
            s.Log.RemoveAt(s.Log.Count - 1);
            s.Free[i] += a;
        }
    }

    bool Run(Scratch s, uint opt, double[]? st, double[]? fi, out double end)
    {
        var o = opts[(int)opt];
        double release = orders[(int)o.Order].Release;
        s.Fin.Clear();
        end = release;
        for (uint k = o.OpLo; k < o.OpHi; k++)
        {
            var op = ops[(int)k];
            double ready = release;
            for (uint j = op.PredLo; j < op.PredHi; j++) ready = Math.Max(ready, s.Fin[(int)(preds[(int)j] - o.OpLo)]);
            double start = ready + op.Delay, f = start;
            if (op.Res != NoRes && !Consume(s, op.Res, start, op.Units, out f)) return false;
            if (st != null) { st[k] = start; fi![k] = f; }
            s.Fin.Add(f);
            end = Math.Max(end, f);
        }
        return true;
    }

    double Score(uint order, uint? opt, bool ok, double finish)
    {
        var o = orders[(int)order];
        return opt is uint x && ok ? opts[(int)x].Cost + o.Late * Math.Max(finish - o.Deadline, 0) : o.Reject;
    }

    /// <summary>Evaluates an assignment (sequence + option per order, null = reject).</summary>
    public Plan Evaluate(uint[] sequence, uint?[] choice)
    {
        var s = NewScratch();
        var plan = new Plan
        {
            Sequence = (uint[])sequence.Clone(), Choice = (uint?[])choice.Clone(),
            Finish = Nan(orders.Count), OpStart = Nan(ops.Count), OpFinish = Nan(ops.Count), horizon = horizon,
        };
        foreach (var o in sequence)
        {
            var c = choice[o];
            int mark = s.Log.Count;
            double f = 0;
            bool ok = c is uint x && Run(s, x, plan.OpStart, plan.OpFinish, out f);
            if (!ok)
            {
                Undo(s, mark);
                if (c is uint y)
                    for (uint k = opts[(int)y].OpLo; k < opts[(int)y].OpHi; k++) { plan.OpStart[k] = double.NaN; plan.OpFinish[k] = double.NaN; }
                plan.Choice[o] = null;
            }
            else plan.Finish[o] = f;
            plan.Objective += Score(o, plan.Choice[o], ok, f);
        }
        plan.used = new double[cap.Count];
        for (int i = 0; i < cap.Count; i++) plan.used[i] = cap[i] - s.Free[i];
        return plan;
    }

    static double[] Nan(int n) { var v = new double[n]; Array.Fill(v, double.NaN); return v; }

    /// <summary>Schedules one order on top of the current state and returns its score.</summary>
    double OrderScore(Scratch s, uint o, uint?[] choice)
    {
        var c = choice[o];
        int mark = s.Log.Count;
        double f = 0;
        bool ok = c is uint x && Run(s, x, null, null, out f);
        if (!ok) Undo(s, mark);
        return Score(o, c, ok, f);
    }

    double Objective(Scratch s, uint[] sequence, uint?[] choice)
    {
        Reset(s);
        double sum = 0;
        foreach (var o in sequence) sum += OrderScore(s, o, choice);
        return sum;
    }

    /// <summary>Simulates the full solution and records snapshots and prefix sums.</summary>
    double Rebuild(Scratch s, uint[] seq, uint?[] choice, Base b)
    {
        Reset(s);
        b.Snaps.Clear();
        b.Prefix.Clear();
        double acc = 0;
        for (int k = 0; k < seq.Length; k++)
        {
            if (k % b.Stride == 0) b.Snaps.AddRange(s.Free);
            b.Prefix.Add(acc);
            acc += OrderScore(s, seq[k], choice);
        }
        b.Prefix.Add(acc);
        return acc;
    }

    /// <summary>Objective of trial, which agrees with the baseline before position p.</summary>
    double EvalFrom(Scratch s, uint[] trial, uint?[] choice, int p, Base b)
    {
        s.Evals++;
        int k0 = p / b.Stride * b.Stride, n = cap.Count, si = k0 / b.Stride;
        b.Snaps.CopyTo(si * n, s.Free, 0, n);
        s.Log.Clear();
        double acc = b.Prefix[k0];
        for (int k = k0; k < trial.Length; k++) acc += OrderScore(s, trial[k], choice);
        return acc;
    }

    // ───────── Solver ─────────

    enum Rule { Greedy, Cheapest, Fastest }

    /// <summary>Four starting solutions, each improved by local search (max. maxRounds rounds); the best one wins.</summary>
    public Plan Solve(int maxRounds) => SolveWithBudget(maxRounds, long.MaxValue);

    /// <summary>Like Solve, but stops improving once maxEvaluations trial plans have been evaluated
    /// (summed over all four starts). Bounds the running time on large instances; the result is
    /// always a valid plan.</summary>
    public Plan SolveWithBudget(int maxRounds, long maxEvaluations)
    {
        var s = NewScratch();
        s.Budget = maxEvaluations;
        var starts = new List<(uint[] seq, uint?[] ch)> { ConstructRegret(s), ConstructEdd(s, Rule.Greedy), ConstructEdd(s, Rule.Cheapest), ConstructEdd(s, Rule.Fastest) };
        double bestV = double.PositiveInfinity;
        (uint[] seq, uint?[] ch) best = starts[0];
        foreach (var st in starts)
        {
            double v = LocalSearch(s, st.seq, st.ch, maxRounds);
            if (v < bestV - Eps) { bestV = v; best = st; }
        }
        return Evaluate(best.seq, best.ch);
    }

    (double b1, double b2, uint? bo) BestTwo(Scratch s, uint o)
    {
        double b1 = orders[(int)o].Reject, b2 = double.PositiveInfinity;
        uint? bo = null;
        foreach (var x in orders[(int)o].Options)
        {
            int mark = s.Log.Count;
            bool ok = Run(s, x, null, null, out double f);
            Undo(s, mark);
            double sc = Score(o, x, ok, f);
            if (sc < b1 - Eps) { b2 = b1; b1 = sc; bo = x; }
            else if (sc < b2) b2 = sc;
        }
        return (b1, b2, bo);
    }

    uint? Commit(Scratch s, uint? x)
    {
        if (x is not uint y) return null;
        int mark = s.Log.Count;
        if (!Run(s, y, null, null, out _)) { Undo(s, mark); return null; }
        return y;
    }

    (uint[], uint?[]) ConstructRegret(Scratch s)
    {
        int n = orders.Count;
        Reset(s);
        var choice = new uint?[n];
        var seq = new List<uint>();
        var open = new List<uint>();
        for (uint i = 0; i < n; i++) open.Add(i);
        while (open.Count > 0)
        {
            int pi = 0; uint? po = null; double pr = double.NegativeInfinity;
            for (int i = 0; i < open.Count; i++)
            {
                uint o = open[i];
                var (b1, b2, bo) = BestTwo(s, o);
                double regret = b2 - b1;
                if (regret > pr + Eps || (Math.Abs(regret - pr) <= Eps && Deadline(o) < Deadline(open[pi]))) { pi = i; po = bo; pr = regret; }
            }
            uint sel = open[pi];
            open.RemoveAt(pi);
            choice[sel] = Commit(s, po);
            seq.Add(sel);
        }
        return (seq.ToArray(), choice);
    }

    (uint[], uint?[]) ConstructEdd(Scratch s, Rule rule)
    {
        int n = orders.Count;
        var seq = new uint[n];
        for (uint i = 0; i < n; i++) seq[i] = i;
        var sorted = new List<uint>(seq);
        // stable by due date
        sorted.Sort((a, b) => Deadline(a) != Deadline(b) ? Deadline(a).CompareTo(Deadline(b)) : a.CompareTo(b));
        seq = sorted.ToArray();
        var choice = new uint?[n];
        Reset(s);
        foreach (var o in seq)
        {
            var os = orders[(int)o].Options;
            uint? x = null;
            switch (rule)
            {
                case Rule.Greedy: x = BestTwo(s, o).bo; break;
                case Rule.Cheapest:
                    foreach (var y in os) if (x is null || OptionCost(y) < OptionCost(x.Value)) x = y;
                    break;
                case Rule.Fastest:
                    var alone = NewScratch();
                    double bf = double.PositiveInfinity;
                    foreach (var y in os)
                    {
                        bool ok = Run(alone, y, null, null, out double f);
                        Undo(alone, 0);
                        if (!ok) f = double.PositiveInfinity;
                        if (x is null || f < bf) { bf = f; x = y; }
                    }
                    break;
            }
            choice[o] = Commit(s, x);
        }
        return (seq, choice);
    }

    // First simple moves (switch option, swap two orders) until no improvement, then the
    // compound move (relocate the order AND switch its option). Trial plans are evaluated incrementally.
    double LocalSearch(Scratch s, uint[] seq, uint?[] choice, int maxRounds)
    {
        var b = new Base { Stride = Math.Max(orders.Count / 16, 1) };
        double best = Rebuild(s, seq, choice, b);
        for (int round = 0; round < maxRounds; round++)
        {
            if (s.Evals >= s.Budget) break;
            if (SimpleMoves(s, seq, choice, ref best, b)) continue;
            if (!CompoundMoves(s, seq, choice, ref best, b)) break;
        }
        return best;
    }

    bool SimpleMoves(Scratch s, uint[] seq, uint?[] choice, ref double best, Base b)
    {
        int n = orders.Count;
        bool improved = false;
        var pos = new int[n];
        for (int o = 0; o < n; o++)
        {
            for (int k = 0; k < n; k++) pos[seq[k]] = k;
            for (int k = 0; k <= orders[o].Options.Count; k++)
            {
                if (s.Evals >= s.Budget) return improved;
                uint? c = k == 0 ? null : orders[o].Options[k - 1];
                if (c == choice[o]) continue;
                var old = choice[o];
                choice[o] = c;
                double v = EvalFrom(s, seq, choice, pos[o], b);
                if (v < best - Eps) { best = Rebuild(s, seq, choice, b); improved = true; } else choice[o] = old;
            }
        }
        for (int i = 0; i < n; i++)
            for (int j = i + 1; j < Math.Min(n, i + 1 + Window); j++)
            {
                if (s.Evals >= s.Budget) return improved;
                (seq[i], seq[j]) = (seq[j], seq[i]);
                double v = EvalFrom(s, seq, choice, i, b);
                if (v < best - Eps) { best = Rebuild(s, seq, choice, b); improved = true; } else (seq[i], seq[j]) = (seq[j], seq[i]);
            }
        return improved;
    }

    bool CompoundMoves(Scratch s, uint[] seq, uint?[] choice, ref double best, Base b)
    {
        int n = orders.Count;
        bool improved = false;
        var trial = new uint[n];
        for (uint o = 0; o < n; o++)
        {
            int pos = Array.IndexOf(seq, o);
            bool done = false;
            for (int k = 0; k <= orders[(int)o].Options.Count && !done; k++)
            {
                uint? c = k == 0 ? null : orders[(int)o].Options[k - 1];
                for (int np = Math.Max(pos - Window, 0); np < Math.Min(n, pos + Window + 1); np++)
                {
                    if (s.Evals >= s.Budget) return improved;
                    if (c == choice[o] && np == pos) continue;
                    int t = 0;
                    for (int q = 0; q < n; q++)
                    {
                        if (t == np) trial[t++] = o;
                        if (seq[q] != o) trial[t++] = seq[q];
                    }
                    if (t == np) trial[t] = o;
                    var old = choice[o];
                    choice[o] = c;
                    double v = EvalFrom(s, trial, choice, Math.Min(pos, np), b);
                    if (v < best - Eps) { trial.CopyTo(seq, 0); best = Rebuild(s, seq, choice, b); improved = true; done = true; break; }
                    choice[o] = old;
                }
            }
        }
        return improved;
    }

    /// <summary>Full enumeration (sequences × options incl. rejection); throws above limit.</summary>
    public Plan SolveExact(long limit)
    {
        int n = orders.Count;
        long total = 1;
        for (int i = 2; i <= n; i++) total = checked(total * i);
        foreach (var o in orders) { total = checked(total * (o.Options.Count + 1)); if (total > limit) throw new CategoryException("combination too large"); }
        var s = NewScratch();
        var seq = new uint[n];
        var idx = new int[n];
        var choice = new uint?[n];
        double bestV = double.PositiveInfinity;
        uint[] bestSeq = []; uint?[] bestCh = [];
        while (true)
        {
            for (int o = 0; o < n; o++) choice[o] = idx[o] == 0 ? null : orders[o].Options[idx[o] - 1];
            for (uint i = 0; i < n; i++) seq[i] = i;
            do
            {
                double v = Objective(s, seq, choice);
                if (v < bestV - Eps) { bestV = v; bestSeq = (uint[])seq.Clone(); bestCh = (uint?[])choice.Clone(); }
            } while (NextPermutation(seq));
            int d = 0;
            while (true)
            {
                if (d == n) return Evaluate(bestSeq, bestCh);
                if (++idx[d] <= orders[d].Options.Count) break;
                idx[d++] = 0;
            }
        }
    }

    static bool NextPermutation(uint[] v)
    {
        int i = v.Length - 1;
        while (i > 0 && v[i - 1] >= v[i]) i--;
        if (i <= 0) return false;
        int j = v.Length - 1;
        while (v[j] <= v[i - 1]) j--;
        (v[i - 1], v[j]) = (v[j], v[i - 1]);
        Array.Reverse(v, i, v.Length - i);
        return true;
    }
}
