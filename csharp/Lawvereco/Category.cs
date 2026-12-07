// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Lawvereco – a minimal, high-performance library for finite categories.
//
// Design principles:
//  * Objects and morphisms are uint IDs (no object per arrow → no GC pressure).
//  * A finished Category occupies exactly ONE array (struct of arrays), as do Functor/NatTrans.
//  * Composition: open addressing, linear probing, O(1), allocation-free.
//  * Hom-sets are returned as ReadOnlySpan<uint> (no allocation).
//  * Identities are handled implicitly and never stored.
//
// Convention: Compose(g, f) = g ∘ f ("first f, then g"), requires Dst(f) == Src(g).

using System;
using System.Collections.Generic;
using System.Numerics;
using System.Runtime.CompilerServices;

namespace Lawvereco;

public sealed class CategoryException(string message) : Exception(message);

// ───────────────────────────── Category ─────────────────────────────

/// <summary>Immutable finite category.
/// Layout of buf: [src; m][dst; m][ident; n][perm; m][table; 3·cap]</summary>
public sealed class Category
{
    const uint Empty = uint.MaxValue;
    const ulong HashMul = 0x9E3779B97F4A7C15UL;

    readonly uint n, m, mask, tbase;
    readonly int shift;
    readonly uint[] buf;

    public uint Objects => n;
    public uint Morphisms => m;
    public long HeapBytes => buf.LongLength * 4;

    Category(uint n, ReadOnlySpan<uint> src, ReadOnlySpan<uint> dst, ReadOnlySpan<uint> ident,
             ReadOnlySpan<(uint g, uint f, uint h)> comps)
    {
        m = (uint)src.Length;
        this.n = n;
        if (dst.Length != m || ident.Length != n || m >= Empty)
            throw new CategoryException("length mismatch");
        for (int i = 0; i < m; i++)
            if (src[i] >= n || dst[i] >= n) throw new CategoryException("object id out of range");
        for (int a = 0; a < n; a++)
        {
            uint i = ident[a];
            if (i >= m || src[(int)i] != a || dst[(int)i] != a)
                throw new CategoryException($"bad identity for object {a}");
        }
        int bits = Math.Max(1, BitOperations.Log2(BitOperations.RoundUpToPowerOf2((uint)Math.Max(comps.Length, 1) * 2)));
        uint cap = 1u << bits;
        shift = 64 - bits;
        mask = cap - 1;
        tbase = 3 * m + n;
        buf = GC.AllocateUninitializedArray<uint>((int)(tbase + 3 * cap));
        src.CopyTo(buf);
        dst.CopyTo(buf.AsSpan((int)m));
        ident.CopyTo(buf.AsSpan((int)(2 * m)));
        var perm = buf.AsSpan((int)(2 * m + n), (int)m);
        for (int i = 0; i < perm.Length; i++) perm[i] = (uint)i;
        var s = buf; uint mm = m;
        perm.Sort((x, y) =>
        {
            int c = s[x].CompareTo(s[y]);
            if (c != 0) return c;
            c = s[mm + x].CompareTo(s[mm + y]);
            return c != 0 ? c : x.CompareTo(y);
        });
        buf.AsSpan((int)tbase).Fill(Empty);
        foreach (var (g, f, h) in comps) Insert(g, f, h);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    uint Slot(uint g, uint f) => (uint)((((ulong)g << 32) | f) * HashMul >> shift);

    void Insert(uint g, uint f, uint h)
    {
        if (g >= m || f >= m || h >= m) throw new CategoryException("morphism id out of range");
        if (Dst(f) != Src(g)) throw new CategoryException($"not composable: {g} ∘ {f}");
        if (Src(h) != Src(f) || Dst(h) != Dst(g)) throw new CategoryException($"bad composite type: {g} ∘ {f} = {h}");
        if (IsId(f) || IsId(g))
        {
            if (h != (IsId(f) ? g : f)) throw new CategoryException($"conflict: {g} ∘ {f}");
            return;
        }
        var t = buf.AsSpan((int)tbase);
        for (uint i = Slot(g, f); ; i = (i + 1) & mask)
        {
            int k = (int)(3 * i);
            if (t[k] == Empty) { t[k] = g; t[k + 1] = f; t[k + 2] = h; return; }
            if (t[k] == g && t[k + 1] == f)
            {
                if (t[k + 2] != h) throw new CategoryException($"conflict: {g} ∘ {f}");
                return;
            }
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)] public uint Src(uint f) => buf[f];
    [MethodImpl(MethodImplOptions.AggressiveInlining)] public uint Dst(uint f) => buf[m + f];
    [MethodImpl(MethodImplOptions.AggressiveInlining)] public uint Id(uint a) => buf[2 * m + a];
    [MethodImpl(MethodImplOptions.AggressiveInlining)] public bool IsId(uint f) => Id(Src(f)) == f;
    ReadOnlySpan<uint> Perm => buf.AsSpan((int)(2 * m + n), (int)m);

    /// <summary>g ∘ f; false if not composable or not defined.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public bool TryCompose(uint g, uint f, out uint h)
    {
        h = 0;
        if (Dst(f) != Src(g)) return false;
        if (IsId(f)) { h = g; return true; }
        if (IsId(g)) { h = f; return true; }
        var t = buf;
        for (uint i = Slot(g, f); ; i = (i + 1) & mask)
        {
            uint k = tbase + 3 * i;
            if (t[k] == g && t[k + 1] == f) { h = t[k + 2]; return true; }
            if (t[k] == Empty) return false;
        }
    }

    /// <summary>g ∘ f; throws if undefined.</summary>
    public uint Compose(uint g, uint f) =>
        TryCompose(g, f, out var h) ? h : throw new CategoryException($"undefined: {g} ∘ {f}");

    /// <summary>Hom(a, b) as a span – no allocation.</summary>
    public ReadOnlySpan<uint> Hom(uint a, uint b)
    {
        var p = Perm;
        ulong k = ((ulong)a << 32) | b;
        int lo = Lower(p, k, false), hi = Lower(p, k, true);
        return p[lo..hi];
    }

    /// <summary>All morphisms with source a.</summary>
    public ReadOnlySpan<uint> Out(uint a)
    {
        var p = Perm;
        int lo = Lower(p, (ulong)a << 32, false), hi = Lower(p, ((ulong)a << 32) | uint.MaxValue, true);
        return p[lo..hi];
    }

    // first index with key(p[i]) >= k  (or > k if strict)
    int Lower(ReadOnlySpan<uint> p, ulong k, bool strict)
    {
        int lo = 0, hi = p.Length;
        while (lo < hi)
        {
            int mid = (lo + hi) >>> 1;
            ulong key = ((ulong)Src(p[mid]) << 32) | Dst(p[mid]);
            if (strict ? key <= k : key < k) lo = mid + 1; else hi = mid;
        }
        return lo;
    }

    /// <summary>Checks completeness of composition and associativity.</summary>
    public void Verify()
    {
        for (uint f = 0; f < m; f++)
            foreach (uint g in Out(Dst(f)))
            {
                uint gf = Compose(g, f);
                foreach (uint h in Out(Dst(g)))
                    if (Compose(Compose(h, g), f) != Compose(h, gf))
                        throw new CategoryException($"not associative: {h}, {g}, {f}");
            }
    }

    List<(uint, uint, uint)> ComposableTriples()
    {
        var v = new List<(uint, uint, uint)>();
        for (uint f = 0; f < m; f++)
            foreach (uint g in Out(Dst(f)))
                if (TryCompose(g, f, out var h)) v.Add((g, f, h));
        return v;
    }

    /// <summary>Opposite category Cᵒᵖ (same IDs, arrows reversed).</summary>
    public Category Op()
    {
        var comps = new List<(uint, uint, uint)>();
        for (uint k = tbase; k < buf.Length; k += 3)
            if (buf[k] != Empty) comps.Add((buf[k + 1], buf[k], buf[k + 2]));
        var b = buf.AsSpan();
        return new Category(n, b.Slice((int)m, (int)m), b[..(int)m], b.Slice((int)(2 * m), (int)n),
                            System.Runtime.InteropServices.CollectionsMarshal.AsSpan(comps));
    }

    /// <summary>Product C × D. Object (a,b) = a·|Ob D| + b, morphism (f,g) = f·|Mor D| + g.</summary>
    public static Category Product(Category c, Category d)
    {
        uint nd = d.n, md = d.m;
        uint n = checked(c.n * nd), m = checked(c.m * md);
        var src = new uint[m]; var dst = new uint[m]; var ident = new uint[n];
        for (uint f = 0; f < c.m; f++)
            for (uint g = 0; g < md; g++)
            {
                src[f * md + g] = c.Src(f) * nd + d.Src(g);
                dst[f * md + g] = c.Dst(f) * nd + d.Dst(g);
            }
        for (uint a = 0; a < c.n; a++)
            for (uint b = 0; b < nd; b++) ident[a * nd + b] = c.Id(a) * md + d.Id(b);
        var pc = c.ComposableTriples(); var pd = d.ComposableTriples();
        var comps = new List<(uint, uint, uint)>(pc.Count * pd.Count);
        foreach (var (g1, f1, h1) in pc)
            foreach (var (g2, f2, h2) in pd)
            {
                if ((c.IsId(f1) && d.IsId(f2)) || (c.IsId(g1) && d.IsId(g2))) continue;
                comps.Add((g1 * md + g2, f1 * md + f2, h1 * md + h2));
            }
        return new Category(n, src, dst, ident, System.Runtime.InteropServices.CollectionsMarshal.AsSpan(comps));
    }

    /// <summary>Linear order [n] = 0 → 1 → … → n-1 (exactly one arrow a → b for a ≤ b).</summary>
    public static Category Chain(uint n)
    {
        var b = new Builder((int)n, (int)(n * n));
        for (uint i = 0; i < n; i++) b.Object();
        var mor = new uint[n * n];
        for (uint a = 0; a < n; a++)
        {
            mor[a * n + a] = b.Id(a);
            for (uint c = a + 1; c < n; c++) mor[a * n + c] = b.Morphism(a, c);
        }
        for (uint a = 0; a < n; a++)
            for (uint x = a + 1; x < n; x++)
                for (uint y = x + 1; y < n; y++)
                    b.Compose(mor[x * n + y], mor[a * n + x], mor[a * n + y]);
        return b.Build();
    }

    // ─────────────── Builder ───────────────

    /// <summary>Builds a Category. Every object automatically gets its identity.</summary>
    public sealed class Builder(int objects = 0, int morphisms = 0, int compositions = 0)
    {
        uint n;
        readonly List<uint> src = new(objects + morphisms), dst = new(objects + morphisms), ident = new(objects);
        readonly List<(uint, uint, uint)> comps = new(compositions);

        public uint Object()
        {
            uint a = n++;
            ident.Add((uint)src.Count);
            src.Add(a); dst.Add(a);
            return a;
        }

        public uint Morphism(uint a, uint b) { src.Add(a); dst.Add(b); return (uint)src.Count - 1; }

        /// <summary>Records g ∘ f = h.</summary>
        public Builder Compose(uint g, uint f, uint h) { comps.Add((g, f, h)); return this; }

        public uint Id(uint a) => ident[(int)a];

        public Category Build()
        {
            static ReadOnlySpan<T> S<T>(List<T> l) => System.Runtime.InteropServices.CollectionsMarshal.AsSpan(l);
            return new Category(n, S(src), S(dst), S(ident), S(comps));
        }
    }
}

// ───────────────────────────── Functor ─────────────────────────────

/// <summary>Functor F: C → D. Memory: one array [obj; |Ob C|][mor; |Mor C|].</summary>
public sealed class Functor
{
    readonly uint[] map;
    public Category Source { get; }
    public Category Target { get; }

    Functor(Category c, Category d, uint[] map) { Source = c; Target = d; this.map = map; }

    /// <summary>Creates and verifies a functor.</summary>
    public Functor(Category c, Category d, ReadOnlySpan<uint> obj, ReadOnlySpan<uint> mor)
    {
        if (obj.Length != c.Objects || mor.Length != c.Morphisms) throw new CategoryException("length mismatch");
        foreach (var o in obj) if (o >= d.Objects) throw new CategoryException("object id out of range");
        foreach (var f in mor) if (f >= d.Morphisms) throw new CategoryException("morphism id out of range");
        Source = c; Target = d;
        map = new uint[obj.Length + mor.Length];
        obj.CopyTo(map); mor.CopyTo(map.AsSpan(obj.Length));
        Verify();
    }

    public static Functor Identity(Category c)
    {
        var map = new uint[c.Objects + c.Morphisms];
        for (uint i = 0; i < c.Objects; i++) map[i] = i;
        for (uint i = 0; i < c.Morphisms; i++) map[c.Objects + i] = i;
        return new Functor(c, c, map);
    }

    /// <summary>G ∘ F.</summary>
    public static Functor Compose(Functor G, Functor F)
    {
        if (!ReferenceEquals(F.Target, G.Source)) throw new CategoryException("functors not composable");
        uint n = F.Source.Objects;
        var map = new uint[F.map.Length];
        for (uint i = 0; i < map.Length; i++) map[i] = i < n ? G.Obj(F.map[i]) : G.Mor(F.map[i]);
        return new Functor(F.Source, G.Target, map);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)] public uint Obj(uint a) => map[a];
    [MethodImpl(MethodImplOptions.AggressiveInlining)] public uint Mor(uint f) => map[Source.Objects + f];

    public void Verify()
    {
        Category c = Source, d = Target;
        for (uint f = 0; f < c.Morphisms; f++)
        {
            uint ff = Mor(f);
            if (d.Src(ff) != Obj(c.Src(f)) || d.Dst(ff) != Obj(c.Dst(f)))
                throw new CategoryException($"functor does not preserve type of {f}");
        }
        for (uint a = 0; a < c.Objects; a++)
            if (Mor(c.Id(a)) != d.Id(Obj(a))) throw new CategoryException($"functor does not preserve id of {a}");
        for (uint f = 0; f < c.Morphisms; f++)
            foreach (uint g in c.Out(c.Dst(f)))
                if (c.TryCompose(g, f, out var h) && (!d.TryCompose(Mor(g), Mor(f), out var r) || r != Mor(h)))
                    throw new CategoryException($"functor does not preserve {g} ∘ {f}");
    }
}

// ───────────────────────── Natural transformation ─────────────────────────

/// <summary>Natural transformation α: F ⇒ G (F, G: C → D).</summary>
public sealed class NatTrans
{
    readonly uint[] comp;
    public Functor Source { get; }
    public Functor Target { get; }

    NatTrans(Functor f, Functor g, uint[] comp) { Source = f; Target = g; this.comp = comp; }

    /// <summary>Creates and verifies α with components α_a.</summary>
    public NatTrans(Functor F, Functor G, ReadOnlySpan<uint> components)
    {
        if (!ReferenceEquals(F.Source, G.Source) || !ReferenceEquals(F.Target, G.Target) || components.Length != F.Source.Objects)
            throw new CategoryException("mismatch");
        foreach (var x in components) if (x >= F.Target.Morphisms) throw new CategoryException("morphism id out of range");
        Source = F; Target = G; comp = components.ToArray();
        Verify();
    }

    public static NatTrans Identity(Functor F)
    {
        var c = new uint[F.Source.Objects];
        for (uint a = 0; a < c.Length; a++) c[a] = F.Target.Id(F.Obj(a));
        return new NatTrans(F, F, c);
    }

    /// <summary>Vertical composition β · α (α: F ⇒ G, β: G ⇒ H).</summary>
    public static NatTrans Vertical(NatTrans beta, NatTrans alpha)
    {
        if (!ReferenceEquals(alpha.Target, beta.Source)) throw new CategoryException("not composable");
        var d = alpha.Source.Target;
        var c = new uint[alpha.comp.Length];
        for (int i = 0; i < c.Length; i++) c[i] = d.Compose(beta.comp[i], alpha.comp[i]);
        return new NatTrans(alpha.Source, beta.Target, c);
    }

    public uint this[uint a] => comp[a];

    public void Verify()
    {
        Functor F = Source, G = Target;
        Category c = F.Source, d = F.Target;
        for (uint a = 0; a < c.Objects; a++)
            if (d.Src(comp[a]) != F.Obj(a) || d.Dst(comp[a]) != G.Obj(a))
                throw new CategoryException($"component {a} has wrong type");
        for (uint f = 0; f < c.Morphisms; f++)
            if (!d.TryCompose(G.Mor(f), comp[c.Src(f)], out var l) ||
                !d.TryCompose(comp[c.Dst(f)], F.Mor(f), out var r) || l != r)
                throw new CategoryException($"naturality fails at {f}");
    }
}
