// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Multi-criteria path search over typed, enriched networks (co-design core).
//
//  * IMetric is a "calculation rule": Seq (in sequence, ∘), Par (side by side, ⊗),
//    Leq ("at least as good as", partial order).
//  * Process steps are checked against a state category (e.g. Category.Chain):
//    a → b is only allowed if Hom(a, b) ≠ ∅.
//  * The result is a Pareto front. With Tropical this is exactly the shortest path.
//
// Memory: network as CSR (two arrays), search labels as a struct array with intrusive lists.

using System;
using System.Collections.Generic;

namespace Lawvereco;

/// <summary>Calculation rule. Seq must never improve a value (otherwise no termination on cycles).</summary>
public interface IMetric<T> where T : struct, IMetric<T>
{
    static abstract T Unit { get; }
    T Seq(T next);
    T Par(T other);
    bool Leq(T other);
}

/// <summary>A single number; Seq = +, Par = max, smaller is better.</summary>
public readonly record struct Tropical(double Value) : IMetric<Tropical>
{
    public static Tropical Unit => new(0);
    public Tropical Seq(Tropical n) => new(Value + n.Value);
    public Tropical Par(Tropical o) => new(Math.Max(Value, o.Value));
    public bool Leq(Tropical o) => Value <= o.Value;
}

/// <summary>Days (+ / max), euros (+ / +), reliability (× / ×), capacity (min / min).</summary>
public readonly record struct Kpi(double Days, double Eur, double POk, double Cap) : IMetric<Kpi>
{
    public static Kpi Unit => new(0, 0, 1, double.PositiveInfinity);
    public static Kpi Cost(double eur) => new(0, eur, 1, double.PositiveInfinity);
    public Kpi Seq(Kpi n) => new(Days + n.Days, Eur + n.Eur, POk * n.POk, Math.Min(Cap, n.Cap));
    public Kpi Par(Kpi o) => new(Math.Max(Days, o.Days), Eur + o.Eur, POk * o.POk, Math.Min(Cap, o.Cap));
    public bool Leq(Kpi o) => Days <= o.Days && Eur <= o.Eur && POk >= o.POk && Cap >= o.Cap;
}

/// <summary>Edge; Tag refers to the caller's domain data.</summary>
public readonly record struct Edge<M>(uint Src, uint Dst, M Value, uint Tag);

/// <summary>Immutable network over nodes (state, location), CSR layout.</summary>
public sealed class Network<M> where M : struct, IMetric<M>
{
    internal readonly uint locs, nodes;
    internal readonly uint[] off;
    internal readonly Edge<M>[] edges;

    internal Network(uint locs, uint nodes, uint[] off, Edge<M>[] edges) { this.locs = locs; this.nodes = nodes; this.off = off; this.edges = edges; }

    public uint Node(uint state, uint loc) => state * locs + loc;
    public uint State(uint n) => n / locs;
    public uint Loc(uint n) => n % locs;
    public uint Nodes => nodes;
    public ReadOnlySpan<Edge<M>> Edges => edges;
    public ReadOnlySpan<Edge<M>> Out(uint n) => edges.AsSpan((int)off[n], (int)(off[n + 1] - off[n]));
}

/// <summary>Builds a Network; process steps are checked against the state category.</summary>
public sealed class NetworkBuilder<M>(Category states, uint locations) where M : struct, IMetric<M>
{
    readonly List<Edge<M>> edges = new();

    /// <summary>Process step at location loc: state from → to. Throws if Hom(from, to) is empty.</summary>
    public NetworkBuilder<M> Step(uint from, uint to, uint loc, M value, uint tag)
    {
        if (from >= states.Objects || to >= states.Objects || loc >= locations) throw new CategoryException("id out of range");
        if (states.Hom(from, to).IsEmpty) throw new CategoryException($"illegal step {from} → {to} (empty hom-set in state category)");
        edges.Add(new(from * locations + loc, to * locations + loc, value, tag));
        return this;
    }

    /// <summary>Hand-over in state "state" from location a to location b.</summary>
    public NetworkBuilder<M> Transport(uint state, uint a, uint b, M value, uint tag)
    {
        if (state >= states.Objects || a >= locations || b >= locations) throw new CategoryException("id out of range");
        edges.Add(new(state * locations + a, state * locations + b, value, tag));
        return this;
    }

    public Network<M> Build()
    {
        uint nodes = states.Objects * locations;
        var e = edges.ToArray();
        var keys = new uint[e.Length];
        for (int i = 0; i < e.Length; i++) keys[i] = e[i].Src;
        // stable sort: (Src, original index)
        var idx = new int[e.Length];
        for (int i = 0; i < idx.Length; i++) idx[i] = i;
        Array.Sort(idx, (x, y) => keys[x] != keys[y] ? keys[x].CompareTo(keys[y]) : x.CompareTo(y));
        var sorted = new Edge<M>[e.Length];
        for (int i = 0; i < idx.Length; i++) sorted[i] = e[idx[i]];
        var off = new uint[nodes + 1];
        foreach (var x in sorted) off[x.Src + 1]++;
        for (uint i = 0; i < nodes; i++) off[i + 1] += off[i];
        return new Network<M>(locations, nodes, off, sorted);
    }
}

/// <summary>A Pareto-optimal path; Path = edge indices into Network.Edges.</summary>
public readonly record struct Candidate<M>(M Value, uint[] Path);

/// <summary>Pareto fronts at all nodes (result of Solve.ParetoSearch).</summary>
public sealed class Fronts<M> where M : struct, IMetric<M>
{
    internal struct Label { public M Value; public uint Pred, Edge, Next; public bool Alive; }
    const uint None = uint.MaxValue;

    internal Label[] labels;
    internal int count;
    internal readonly uint[] head;
    int truncated;

    internal Fronts(uint nodes)
    {
        labels = new Label[Math.Max(16, nodes * 2)];
        head = new uint[nodes];
        Array.Fill(head, None);
    }

    internal bool Insert(uint node, M v, uint pred, uint edge, int max, out uint id)
    {
        id = 0;
        int alive = 0;
        for (uint i = head[node]; i != None; i = labels[i].Next)
        {
            ref var l = ref labels[i];
            if (!l.Alive) continue;
            if (l.Value.Leq(v)) return false;
            if (v.Leq(l.Value)) l.Alive = false; else alive++;
        }
        if (alive >= max) { truncated++; return false; }
        if (count == labels.Length) Array.Resize(ref labels, labels.Length * 2);
        id = (uint)count++;
        labels[id] = new Label { Value = v, Pred = pred, Edge = edge, Next = head[node], Alive = true };
        head[node] = id;
        return true;
    }

    /// <summary>Pareto front at node n with reconstructed paths.</summary>
    public List<Candidate<M>> At(uint n)
    {
        var res = new List<Candidate<M>>();
        for (uint i = head[n]; i != None; i = labels[i].Next)
        {
            if (!labels[i].Alive) continue;
            var path = new List<uint>();
            for (uint j = i; labels[j].Edge != None; j = labels[j].Pred) path.Add(labels[j].Edge);
            path.Reverse();
            res.Add(new(labels[i].Value, path.ToArray()));
        }
        return res;
    }

    public int LabelsCreated => count;

    /// <summary>Number of non-dominated labels dropped because a front reached maxPerNode.
    /// 0 means every front is complete; otherwise raise maxPerNode.</summary>
    public int Truncated => truncated;
}

public static class Solve
{
    /// <summary>Multi-criteria path search (label-correcting, Martins).
    /// allow = constraint filter per edge, maxPerNode limits the front size.</summary>
    public static Fronts<M> ParetoSearch<M>(Network<M> net, ReadOnlySpan<(uint Node, M Value)> sources,
                                            Func<Edge<M>, bool> allow, int maxPerNode) where M : struct, IMetric<M>
    {
        var f = new Fronts<M>(net.nodes);
        var q = new Queue<(uint id, uint node)>();
        foreach (var (n, v) in sources)
            if (f.Insert(n, v, uint.MaxValue, uint.MaxValue, maxPerNode, out var id)) q.Enqueue((id, n));
        while (q.TryDequeue(out var cur))
        {
            var l = f.labels[cur.id];
            if (!l.Alive) continue;
            for (uint ei = net.off[cur.node]; ei < net.off[cur.node + 1]; ei++)
            {
                var e = net.edges[ei];
                if (!allow(e)) continue;
                if (f.Insert(e.Dst, l.Value.Seq(e.Value), cur.id, ei, maxPerNode, out var nid)) q.Enqueue((nid, e.Dst));
            }
        }
        return f;
    }

    /// <summary>Inserts (v, item) into a Pareto front; false if dominated.</summary>
    public static bool ParetoInsert<M, T>(List<(M Value, T Item)> front, M v, T item) where M : struct, IMetric<M>
    {
        foreach (var x in front) if (x.Value.Leq(v)) return false;
        front.RemoveAll(x => v.Leq(x.Value));
        front.Add((v, item));
        return true;
    }

    /// <summary>Picks one option per part; returns the Pareto front of the combinations.
    /// eval evaluates a selection or discards it (null). Item = chosen index per part.</summary>
    public static List<(M Value, int[] Item)> Combine<M, T>(IReadOnlyList<IReadOnlyList<T>> options, long limit,
                                                           Func<T[], M?> eval) where M : struct, IMetric<M>
    {
        long total = 1;
        foreach (var o in options)
        {
            if (o.Count == 0) return new();
            total = checked(total * o.Count);
            if (total > limit) throw new CategoryException("combination too large");
        }
        int k = options.Count;
        var idx = new int[k];
        var pick = new T[k];
        var res = new List<(M, int[])>();
        while (true)
        {
            for (int d = 0; d < k; d++) pick[d] = options[d][idx[d]];
            if (eval(pick) is M v) ParetoInsert(res, v, (int[])idx.Clone());
            int i = 0;
            while (true)
            {
                if (i == k) return res;
                if (++idx[i] < options[i].Count) break;
                idx[i++] = 0;
            }
        }
    }
}
