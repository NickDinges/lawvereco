# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""Core: finite categories, functors, natural transformations.

Objects and morphisms are integers (IDs). A finished category is stored in
a single contiguous buffer (``array('I')``):

    [src; m] [dst; m] [ident; n] [perm; m] [table; 3*cap]

Convention: ``compose(g, f)`` = g ∘ f ("first f, then g"), requires ``dst(f) == src(g)``.
"""

from __future__ import annotations

from array import array
from typing import Iterable, Optional, Sequence

EMPTY = 0xFFFFFFFF
_HASH_MUL = 0x9E3779B97F4A7C15
_MASK64 = (1 << 64) - 1


class CategoryError(Exception):
    """Violation of a law or invalid input. ``kind`` names the kind of error."""

    def __init__(self, kind: str, *ids: int):
        super().__init__(f"lawvereco: {kind}" + (f" {ids}" if ids else ""))
        self.kind = kind
        self.ids = ids


def _lower(perm, key, k, strict: bool) -> int:
    lo, hi = 0, len(perm)
    while lo < hi:
        mid = (lo + hi) >> 1
        v = key(perm[mid])
        if (v <= k) if strict else (v < k):
            lo = mid + 1
        else:
            hi = mid
    return lo


class Category:
    """Immutable finite category (created via :class:`Builder`)."""

    __slots__ = ("n", "m", "bits", "buf")

    @classmethod
    def _from_parts(cls, n: int, src: Sequence[int], dst: Sequence[int], ident: Sequence[int],
                    comps: Iterable[tuple[int, int, int]]) -> "Category":
        comps = list(comps)
        m = len(src)
        if len(dst) != m or len(ident) != n:
            raise CategoryError("mismatch")
        if any(o >= n for o in src) or any(o >= n for o in dst):
            raise CategoryError("out of range")
        for a, i in enumerate(ident):
            if i >= m or src[i] != a or dst[i] != a:
                raise CategoryError("bad identity", a)
        bits = max(1, (max(len(comps), 1) * 2 - 1).bit_length())
        cap = 1 << bits
        buf = array("I", src)
        buf.extend(dst)
        buf.extend(ident)
        perm = sorted(range(m), key=lambda x: (src[x], dst[x], x))
        buf.extend(perm)
        buf.extend(array("I", [EMPTY]) * (3 * cap))
        c = cls.__new__(cls)
        c.n, c.m, c.bits, c.buf = n, m, bits, buf
        for g, f, h in comps:
            c._insert(g, f, h)
        return c

    def _tbase(self) -> int:
        return 3 * self.m + self.n

    def _slot(self, g: int, f: int) -> int:
        return ((((g << 32) | f) * _HASH_MUL) & _MASK64) >> (64 - self.bits)

    def _insert(self, g: int, f: int, h: int) -> None:
        if g >= self.m or f >= self.m or h >= self.m:
            raise CategoryError("out of range")
        if self.dst(f) != self.src(g):
            raise CategoryError("not composable", g, f)
        if self.src(h) != self.src(f) or self.dst(h) != self.dst(g):
            raise CategoryError("bad composite", g, f, h)
        if self.is_id(f) or self.is_id(g):
            if h != (g if self.is_id(f) else f):
                raise CategoryError("conflict", g, f)
            return
        mask = (1 << self.bits) - 1
        t = self._tbase()
        i = self._slot(g, f)
        buf = self.buf
        while True:
            k = t + 3 * i
            if buf[k] == EMPTY:
                buf[k], buf[k + 1], buf[k + 2] = g, f, h
                return
            if buf[k] == g and buf[k + 1] == f:
                if buf[k + 2] != h:
                    raise CategoryError("conflict", g, f)
                return
            i = (i + 1) & mask

    # ── Queries ──
    def objects(self) -> int:
        return self.n

    def morphisms(self) -> int:
        return self.m

    def src(self, f: int) -> int:
        return self.buf[f]

    def dst(self, f: int) -> int:
        return self.buf[self.m + f]

    def id(self, a: int) -> int:
        """Identity morphism of object ``a``."""
        return self.buf[2 * self.m + a]

    def is_id(self, f: int) -> bool:
        return self.id(self.src(f)) == f

    def compose(self, g: int, f: int) -> Optional[int]:
        """g ∘ f, or ``None`` if not composable / not defined."""
        if self.dst(f) != self.src(g):
            return None
        if self.is_id(f):
            return g
        if self.is_id(g):
            return f
        mask = (1 << self.bits) - 1
        t = self._tbase()
        buf = self.buf
        i = self._slot(g, f)
        while True:
            k = t + 3 * i
            if buf[k] == g and buf[k + 1] == f:
                return buf[k + 2]
            if buf[k] == EMPTY:
                return None
            i = (i + 1) & mask

    def _perm(self) -> memoryview:
        s = 2 * self.m + self.n
        return memoryview(self.buf)[s:s + self.m]

    def hom(self, a: int, b: int) -> memoryview:
        """Hom(a, b) as a view into the buffer (no copy)."""
        p = self._perm()
        key = lambda x: (self.src(x) << 32) | self.dst(x)  # noqa: E731
        k = (a << 32) | b
        return p[_lower(p, key, k, False):_lower(p, key, k, True)]

    def out(self, a: int) -> memoryview:
        """All morphisms with source ``a``."""
        p = self._perm()
        return p[_lower(p, self.src, a, False):_lower(p, self.src, a, True)]

    def verify(self) -> None:
        """Checks completeness of composition and associativity (raises CategoryError)."""
        for f in range(self.m):
            for g in self.out(self.dst(f)):
                gf = self.compose(g, f)
                if gf is None:
                    raise CategoryError("missing composite", g, f)
                for h in self.out(self.dst(g)):
                    hg = self.compose(h, g)
                    if hg is None:
                        raise CategoryError("missing composite", h, g)
                    l, r = self.compose(hg, f), self.compose(h, gf)
                    if l is None or r is None:
                        raise CategoryError("missing composite", h, g, f)
                    if l != r:
                        raise CategoryError("not associative", h, g, f)

    def _composable_triples(self):
        for f in range(self.m):
            for g in self.out(self.dst(f)):
                h = self.compose(g, f)
                if h is not None:
                    yield g, f, h

    def _stored(self):
        b, t = self.buf, self._tbase()
        for k in range(t, len(b), 3):
            if b[k] != EMPTY:
                yield b[k], b[k + 1], b[k + 2]

    def op(self) -> "Category":
        """Opposite category (arrows reversed, same IDs)."""
        m, n, b = self.m, self.n, self.buf
        return Category._from_parts(n, b[m:2 * m], b[:m], b[2 * m:2 * m + n],
                                    [(f, g, h) for g, f, h in self._stored()])

    @staticmethod
    def product(c: "Category", d: "Category") -> "Category":
        """C × D. Object (a,b) = a·|Ob D| + b, morphism (f,g) = f·|Mor D| + g."""
        nd, md = d.n, d.m
        src = [c.src(f) * nd + d.src(g) for f in range(c.m) for g in range(md)]
        dst = [c.dst(f) * nd + d.dst(g) for f in range(c.m) for g in range(md)]
        ident = [c.id(a) * md + d.id(b) for a in range(c.n) for b in range(nd)]
        pc, pd = list(c._composable_triples()), list(d._composable_triples())
        comps = [(g1 * md + g2, f1 * md + f2, h1 * md + h2)
                 for g1, f1, h1 in pc for g2, f2, h2 in pd
                 if not (c.is_id(f1) and d.is_id(f2)) and not (c.is_id(g1) and d.is_id(g2))]
        return Category._from_parts(c.n * nd, src, dst, ident, comps)

    @staticmethod
    def chain(n: int) -> "Category":
        """Linear order [n] = 0 → 1 → … → n-1 (exactly one arrow a → b for a ≤ b)."""
        b = Builder()
        for _ in range(n):
            b.object()
        mor = [[0] * n for _ in range(n)]
        for a in range(n):
            mor[a][a] = b.id(a)
            for c in range(a + 1, n):
                mor[a][c] = b.morphism(a, c)
        for a in range(n):
            for x in range(a + 1, n):
                for y in range(x + 1, n):
                    b.compose(mor[x][y], mor[a][x], mor[a][y])
        return b.build()

    def heap_bytes(self) -> int:
        return self.buf.itemsize * len(self.buf)

    def __repr__(self) -> str:
        return f"Category(objects={self.n}, morphisms={self.m})"


class Builder:
    """Builds a category. Every object automatically gets its identity."""

    def __init__(self) -> None:
        self._n = 0
        self._src = array("I")
        self._dst = array("I")
        self._ident = array("I")
        self._comps: list[tuple[int, int, int]] = []

    def object(self) -> int:
        a = self._n
        self._n += 1
        self._ident.append(len(self._src))
        self._src.append(a)
        self._dst.append(a)
        return a

    def morphism(self, a: int, b: int) -> int:
        self._src.append(a)
        self._dst.append(b)
        return len(self._src) - 1

    def compose(self, g: int, f: int, h: int) -> "Builder":
        """Records g ∘ f = h."""
        self._comps.append((g, f, h))
        return self

    def id(self, a: int) -> int:
        return self._ident[a]

    def build(self) -> Category:
        return Category._from_parts(self._n, self._src, self._dst, self._ident, self._comps)


class Functor:
    """Functor F: C → D. Memory: one buffer [obj; |Ob C|][mor; |Mor C|]."""

    __slots__ = ("source", "target", "_map")

    def __init__(self, c: Category, d: Category, obj: Sequence[int], mor: Sequence[int], *, _check: bool = True):
        if len(obj) != c.n or len(mor) != c.m:
            raise CategoryError("mismatch")
        if any(o >= d.n for o in obj) or any(f >= d.m for f in mor):
            raise CategoryError("out of range")
        self.source, self.target = c, d
        self._map = array("I", obj)
        self._map.extend(mor)
        if _check:
            self.verify()

    @staticmethod
    def identity(c: Category) -> "Functor":
        return Functor(c, c, range(c.n), range(c.m), _check=False)

    @staticmethod
    def compose(g: "Functor", f: "Functor") -> "Functor":
        """G ∘ F."""
        if f.target is not g.source:
            raise CategoryError("mismatch")
        return Functor(f.source, g.target, [g.obj(f.obj(a)) for a in range(f.source.n)],
                       [g.mor(f.mor(x)) for x in range(f.source.m)], _check=False)

    def obj(self, a: int) -> int:
        return self._map[a]

    def mor(self, f: int) -> int:
        return self._map[self.source.n + f]

    def verify(self) -> None:
        c, d = self.source, self.target
        for f in range(c.m):
            ff = self.mor(f)
            if d.src(ff) != self.obj(c.src(f)) or d.dst(ff) != self.obj(c.dst(f)):
                raise CategoryError("functor type", f)
        for a in range(c.n):
            if self.mor(c.id(a)) != d.id(self.obj(a)):
                raise CategoryError("functor identity", a)
        for g, f, h in c._composable_triples():
            if d.compose(self.mor(g), self.mor(f)) != self.mor(h):
                raise CategoryError("functor composition", g, f)


class NatTrans:
    """Natural transformation α: F ⇒ G (F, G: C → D)."""

    __slots__ = ("source", "target", "_comp")

    def __init__(self, f: Functor, g: Functor, components: Sequence[int], *, _check: bool = True):
        if f.source is not g.source or f.target is not g.target or len(components) != f.source.n:
            raise CategoryError("mismatch")
        if any(x >= f.target.m for x in components):
            raise CategoryError("out of range")
        self.source, self.target = f, g
        self._comp = array("I", components)
        if _check:
            self.verify()

    @staticmethod
    def identity(f: Functor) -> "NatTrans":
        return NatTrans(f, f, [f.target.id(f.obj(a)) for a in range(f.source.n)], _check=False)

    @staticmethod
    def vertical(beta: "NatTrans", alpha: "NatTrans") -> "NatTrans":
        """β · α (α: F ⇒ G, β: G ⇒ H)."""
        if alpha.target is not beta.source:
            raise CategoryError("mismatch")
        d = alpha.source.target
        comp = []
        for a, b in zip(alpha._comp, beta._comp):
            h = d.compose(b, a)
            if h is None:
                raise CategoryError("missing composite", b, a)
            comp.append(h)
        return NatTrans(alpha.source, beta.target, comp, _check=False)

    def at(self, a: int) -> int:
        return self._comp[a]

    def verify(self) -> None:
        f, g = self.source, self.target
        c, d = f.source, f.target
        for a in range(c.n):
            x = self.at(a)
            if d.src(x) != f.obj(a) or d.dst(x) != g.obj(a):
                raise CategoryError("component type", a)
        for m in range(c.m):
            l = d.compose(g.mor(m), self.at(c.src(m)))
            r = d.compose(self.at(c.dst(m)), f.mor(m))
            if l is None or l != r:
                raise CategoryError("naturality", m)
