// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! lawvereco – a minimal, high-performance library for finite categories.
//!
//! Design principles
//! * Objects and morphisms are plain `u32` IDs (no boxes, no pointers).
//! * A finished [`Category`] occupies **exactly one** heap allocation
//!   (struct of arrays in one `Box<[u32]>`), as do [`Functor`] and [`NatTrans`].
//! * Composition: open addressing with linear probing in a flat
//!   table – O(1), cache-friendly, no allocation per lookup.
//! * Identities are handled implicitly and never stored in the table.
//!
//! Convention: `compose(g, f)` = g ∘ f ("first f, then g"), requires `dst(f) == src(g)`.

use std::fmt;

pub mod plan;
pub mod solve;

pub type Obj = u32;
pub type Mor = u32;

const EMPTY: u32 = u32::MAX;
const HASH_MUL: u64 = 0x9E37_79B9_7F4A_7C15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    OutOfRange,
    BadIdentity(Obj),
    NotComposable {
        g: Mor,
        f: Mor,
    },
    BadComposite {
        g: Mor,
        f: Mor,
        h: Mor,
    },
    Conflict {
        g: Mor,
        f: Mor,
    },
    Missing {
        g: Mor,
        f: Mor,
    },
    NotAssociative {
        h: Mor,
        g: Mor,
        f: Mor,
    },
    FunctorType(Mor),
    FunctorIdentity(Obj),
    FunctorComposition {
        g: Mor,
        f: Mor,
    },
    ComponentType(Obj),
    Naturality(Mor),
    Mismatch,
    /// Process step without a morphism in the state category (invalid order of steps).
    IllegalStep {
        from: Obj,
        to: Obj,
    },
    /// Combination too large (limit exceeded).
    TooLarge,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Error::OutOfRange => write!(f, "id out of range"),
            Error::BadIdentity(a) => write!(f, "bad identity for object {a}"),
            Error::NotComposable { g, f: x } => write!(f, "not composable: {g} ∘ {x}"),
            Error::BadComposite { g, f: x, h } => write!(f, "bad composite type: {g} ∘ {x} = {h}"),
            Error::Conflict { g, f: x } => write!(f, "conflicting composites for {g} ∘ {x}"),
            Error::Missing { g, f: x } => write!(f, "missing composite: {g} ∘ {x}"),
            Error::NotAssociative { h, g, f: x } => write!(f, "not associative: {h}, {g}, {x}"),
            Error::FunctorType(m) => {
                write!(f, "functor does not preserve the type of morphism {m}")
            }
            Error::FunctorIdentity(a) => {
                write!(f, "functor does not preserve the identity of object {a}")
            }
            Error::FunctorComposition { g, f: x } => {
                write!(f, "functor does not preserve {g} ∘ {x}")
            }
            Error::ComponentType(a) => write!(f, "component {a} has the wrong type"),
            Error::Naturality(m) => write!(f, "naturality fails at morphism {m}"),
            Error::Mismatch => write!(f, "mismatched categories, functors or lengths"),
            Error::IllegalStep { from, to } => write!(
                f,
                "illegal step {from} → {to} (empty hom-set in the state category)"
            ),
            Error::TooLarge => write!(f, "combination too large"),
        }
    }
}
impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

// ───────────────────────────── Category ─────────────────────────────

/// Immutable finite category.
///
/// Memory layout of `buf` (all `u32`):
/// `[src; m] [dst; m] [ident; n] [perm; m] [table; 3·cap]`
/// – `perm`: morphisms sorted by (src, dst) → hom-sets are sub-slices.
/// – `table`: triples (g, f, g∘f), empty = `u32::MAX`.
#[derive(Clone)]
pub struct Category {
    n: u32,
    m: u32,
    bits: u32,
    buf: Box<[u32]>,
}

impl Category {
    fn from_parts(
        n: u32,
        src: &[u32],
        dst: &[u32],
        ident: &[u32],
        comps: &[[u32; 3]],
    ) -> Result<Self> {
        let m = src.len();
        let nu = n as usize;
        if dst.len() != m || ident.len() != nu || m >= EMPTY as usize {
            return Err(Error::Mismatch);
        }
        if src.iter().chain(dst).any(|&o| o >= n) {
            return Err(Error::OutOfRange);
        }
        for (a, &i) in ident.iter().enumerate() {
            let iu = i as usize;
            if iu >= m || src[iu] != a as u32 || dst[iu] != a as u32 {
                return Err(Error::BadIdentity(a as Obj));
            }
        }
        let bits = (comps.len().max(1) * 2)
            .next_power_of_two()
            .trailing_zeros()
            .max(1);
        let cap = 1usize << bits;
        let tbase = 3 * m + nu;
        let mut buf = vec![EMPTY; tbase + 3 * cap].into_boxed_slice();
        buf[..m].copy_from_slice(src);
        buf[m..2 * m].copy_from_slice(dst);
        buf[2 * m..2 * m + nu].copy_from_slice(ident);
        {
            let (head, rest) = buf.split_at_mut(2 * m + nu);
            let perm = &mut rest[..m];
            for (i, p) in perm.iter_mut().enumerate() {
                *p = i as u32;
            }
            perm.sort_unstable_by_key(|&x| (head[x as usize], head[m + x as usize], x));
        }
        let mut c = Category {
            n,
            m: m as u32,
            bits,
            buf,
        };
        for &[g, f, h] in comps {
            c.insert(g, f, h)?;
        }
        Ok(c)
    }

    fn insert(&mut self, g: Mor, f: Mor, h: Mor) -> Result<()> {
        if g >= self.m || f >= self.m || h >= self.m {
            return Err(Error::OutOfRange);
        }
        if self.dst(f) != self.src(g) {
            return Err(Error::NotComposable { g, f });
        }
        if self.src(h) != self.src(f) || self.dst(h) != self.dst(g) {
            return Err(Error::BadComposite { g, f, h });
        }
        if self.is_id(f) || self.is_id(g) {
            let expect = if self.is_id(f) { g } else { f };
            return if h == expect {
                Ok(())
            } else {
                Err(Error::Conflict { g, f })
            };
        }
        let mask = (1usize << self.bits) - 1;
        let tbase = self.tbase();
        let mut i = self.slot(g, f);
        loop {
            let e = &mut self.buf[tbase + 3 * i..tbase + 3 * i + 3];
            if e[0] == EMPTY {
                e.copy_from_slice(&[g, f, h]);
                return Ok(());
            }
            if e[0] == g && e[1] == f {
                return if e[2] == h {
                    Ok(())
                } else {
                    Err(Error::Conflict { g, f })
                };
            }
            i = (i + 1) & mask;
        }
    }

    #[inline]
    fn tbase(&self) -> usize {
        3 * self.m as usize + self.n as usize
    }
    #[inline]
    fn slot(&self, g: Mor, f: Mor) -> usize {
        let k = ((g as u64) << 32) | f as u64;
        (k.wrapping_mul(HASH_MUL) >> (64 - self.bits)) as usize
    }
    #[inline]
    fn perm(&self) -> &[Mor] {
        let s = 2 * self.m as usize + self.n as usize;
        &self.buf[s..s + self.m as usize]
    }

    /// Number of objects.
    #[inline]
    pub fn objects(&self) -> u32 {
        self.n
    }
    /// Number of morphisms (incl. identities).
    #[inline]
    pub fn morphisms(&self) -> u32 {
        self.m
    }
    #[inline]
    pub fn src(&self, f: Mor) -> Obj {
        self.buf[f as usize]
    }
    #[inline]
    pub fn dst(&self, f: Mor) -> Obj {
        self.buf[(self.m + f) as usize]
    }
    /// Identity morphism of `a`.
    #[inline]
    pub fn id(&self, a: Obj) -> Mor {
        self.buf[(2 * self.m + a) as usize]
    }
    #[inline]
    pub fn is_id(&self, f: Mor) -> bool {
        self.id(self.src(f)) == f
    }

    /// g ∘ f. `None` if not composable or not defined.
    #[inline]
    pub fn compose(&self, g: Mor, f: Mor) -> Option<Mor> {
        if self.dst(f) != self.src(g) {
            return None;
        }
        if self.is_id(f) {
            return Some(g);
        }
        if self.is_id(g) {
            return Some(f);
        }
        let mask = (1usize << self.bits) - 1;
        let t = &self.buf[self.tbase()..];
        let mut i = self.slot(g, f);
        loop {
            let e = &t[3 * i..3 * i + 3];
            if e[0] == g && e[1] == f {
                return Some(e[2]);
            }
            if e[0] == EMPTY {
                return None;
            }
            i = (i + 1) & mask;
        }
    }

    /// Hom(a, b) as a slice – no allocation.
    pub fn hom(&self, a: Obj, b: Obj) -> &[Mor] {
        let p = self.perm();
        let lo = p.partition_point(|&x| (self.src(x), self.dst(x)) < (a, b));
        let hi = p.partition_point(|&x| (self.src(x), self.dst(x)) <= (a, b));
        &p[lo..hi]
    }

    /// All morphisms with source `a`.
    pub fn out(&self, a: Obj) -> &[Mor] {
        let p = self.perm();
        let lo = p.partition_point(|&x| self.src(x) < a);
        let hi = p.partition_point(|&x| self.src(x) <= a);
        &p[lo..hi]
    }

    /// Checks completeness of composition and associativity.
    pub fn verify(&self) -> Result<()> {
        for f in 0..self.m {
            for &g in self.out(self.dst(f)) {
                let gf = self.compose(g, f).ok_or(Error::Missing { g, f })?;
                for &h in self.out(self.dst(g)) {
                    let hg = self.compose(h, g).ok_or(Error::Missing { g: h, f: g })?;
                    let l = self.compose(hg, f).ok_or(Error::Missing { g: hg, f })?;
                    let r = self.compose(h, gf).ok_or(Error::Missing { g: h, f: gf })?;
                    if l != r {
                        return Err(Error::NotAssociative { h, g, f });
                    }
                }
            }
        }
        Ok(())
    }

    fn composable_triples(&self) -> Vec<[u32; 3]> {
        let mut v = Vec::new();
        for f in 0..self.m {
            for &g in self.out(self.dst(f)) {
                if let Some(h) = self.compose(g, f) {
                    v.push([g, f, h]);
                }
            }
        }
        v
    }

    // `as_chunks` would need Rust 1.88; the crate supports 1.85.
    #[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
    fn stored_triples(&self) -> impl Iterator<Item = [u32; 3]> + '_ {
        self.buf[self.tbase()..]
            .chunks_exact(3)
            .filter(|e| e[0] != EMPTY)
            .map(|e| [e[0], e[1], e[2]])
    }

    /// Opposite category Cᵒᵖ (same IDs, arrows reversed).
    pub fn op(&self) -> Category {
        let m = self.m as usize;
        let comps: Vec<[u32; 3]> = self.stored_triples().map(|[g, f, h]| [f, g, h]).collect();
        let (src, dst) = (&self.buf[..m], &self.buf[m..2 * m]);
        let ident = &self.buf[2 * m..2 * m + self.n as usize];
        Category::from_parts(self.n, dst, src, ident, &comps).expect("op of valid category")
    }

    /// Product category C × D.
    /// Encoding: object (a,b) = a·|Ob D| + b, morphism (f,g) = f·|Mor D| + g.
    pub fn product(c: &Category, d: &Category) -> Category {
        let (nd, md) = (d.n, d.m);
        let n = c.n.checked_mul(nd).expect("product too large");
        let m = c.m.checked_mul(md).expect("product too large");
        let mut src = Vec::with_capacity(m as usize);
        let mut dst = Vec::with_capacity(m as usize);
        for f in 0..c.m {
            for g in 0..md {
                src.push(c.src(f) * nd + d.src(g));
                dst.push(c.dst(f) * nd + d.dst(g));
            }
        }
        let ident: Vec<u32> = (0..c.n)
            .flat_map(|a| (0..nd).map(move |b| (a, b)))
            .map(|(a, b)| c.id(a) * md + d.id(b))
            .collect();
        let (pc, pd) = (c.composable_triples(), d.composable_triples());
        let mut comps = Vec::with_capacity(pc.len() * pd.len());
        for &[g1, f1, h1] in &pc {
            for &[g2, f2, h2] in &pd {
                let both_id = |x: u32, y: u32| c.is_id(x) && d.is_id(y);
                if both_id(f1, f2) || both_id(g1, g2) {
                    continue;
                }
                comps.push([g1 * md + g2, f1 * md + f2, h1 * md + h2]);
            }
        }
        Category::from_parts(n, &src, &dst, &ident, &comps).expect("product of valid categories")
    }

    /// Linear order [n] = 0 → 1 → … → n-1 as a category (exactly one arrow a → b for a ≤ b).
    /// Typical use: manufacturing states in which work may only move "forward".
    pub fn chain(n: u32) -> Category {
        let mut b = Builder::with_capacity(n as usize, (n * n) as usize, 0);
        for _ in 0..n {
            b.object();
        }
        let nu = n as usize;
        let mut mor = vec![0u32; nu * nu];
        for a in 0..n {
            mor[(a * n + a) as usize] = b.id(a);
            for c in a + 1..n {
                mor[(a * n + c) as usize] = b.morphism(a, c);
            }
        }
        for a in 0..nu {
            for x in a + 1..nu {
                for y in x + 1..nu {
                    b.compose(mor[x * nu + y], mor[a * nu + x], mor[a * nu + y]);
                }
            }
        }
        b.build().expect("chain category")
    }

    /// Bytes on the heap (one allocation).
    pub fn heap_bytes(&self) -> usize {
        self.buf.len() * 4
    }
}

impl fmt::Debug for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Category {{ objects: {}, morphisms: {} }}",
            self.n, self.m
        )
    }
}

// ───────────────────────────── Builder ─────────────────────────────

/// Builds a [`Category`]. Every object automatically gets its identity.
#[derive(Default, Clone)]
pub struct Builder {
    n: u32,
    src: Vec<u32>,
    dst: Vec<u32>,
    ident: Vec<u32>,
    comps: Vec<[u32; 3]>,
}

impl Builder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_capacity(objects: usize, morphisms: usize, compositions: usize) -> Self {
        Builder {
            n: 0,
            src: Vec::with_capacity(objects + morphisms),
            dst: Vec::with_capacity(objects + morphisms),
            ident: Vec::with_capacity(objects),
            comps: Vec::with_capacity(compositions),
        }
    }
    pub fn object(&mut self) -> Obj {
        let a = self.n;
        self.n += 1;
        self.ident.push(self.src.len() as u32);
        self.src.push(a);
        self.dst.push(a);
        a
    }
    pub fn morphism(&mut self, a: Obj, b: Obj) -> Mor {
        self.src.push(a);
        self.dst.push(b);
        (self.src.len() - 1) as Mor
    }
    /// Records g ∘ f = h.
    pub fn compose(&mut self, g: Mor, f: Mor, h: Mor) -> &mut Self {
        self.comps.push([g, f, h]);
        self
    }
    pub fn id(&self, a: Obj) -> Mor {
        self.ident[a as usize]
    }
    pub fn build(&self) -> Result<Category> {
        Category::from_parts(self.n, &self.src, &self.dst, &self.ident, &self.comps)
    }
}

// ───────────────────────────── Functor ─────────────────────────────

/// Functor F: C → D. Memory: one allocation `[obj; |Ob C|][mor; |Mor C|]`.
#[derive(Clone)]
pub struct Functor<'a> {
    src: &'a Category,
    dst: &'a Category,
    map: Box<[u32]>,
}

impl<'a> Functor<'a> {
    /// Creates and verifies a functor (types, identities, composition).
    pub fn new(src: &'a Category, dst: &'a Category, obj: &[Obj], mor: &[Mor]) -> Result<Self> {
        if obj.len() != src.n as usize || mor.len() != src.m as usize {
            return Err(Error::Mismatch);
        }
        if obj.iter().any(|&o| o >= dst.n) || mor.iter().any(|&f| f >= dst.m) {
            return Err(Error::OutOfRange);
        }
        let map: Box<[u32]> = obj.iter().chain(mor).copied().collect();
        let fun = Functor { src, dst, map };
        fun.verify()?;
        Ok(fun)
    }

    pub fn identity(c: &'a Category) -> Self {
        let map = (0..c.n).chain(0..c.m).collect();
        Functor {
            src: c,
            dst: c,
            map,
        }
    }

    /// G ∘ F.
    pub fn compose(g: &Functor<'a>, f: &Functor<'a>) -> Result<Self> {
        if !std::ptr::eq(f.dst, g.src) {
            return Err(Error::Mismatch);
        }
        let n = f.src.n as usize;
        let map = f.map[..n]
            .iter()
            .map(|&a| g.obj(a))
            .chain(f.map[n..].iter().map(|&x| g.mor(x)))
            .collect();
        Ok(Functor {
            src: f.src,
            dst: g.dst,
            map,
        })
    }

    #[inline]
    pub fn obj(&self, a: Obj) -> Obj {
        self.map[a as usize]
    }
    #[inline]
    pub fn mor(&self, f: Mor) -> Mor {
        self.map[(self.src.n + f) as usize]
    }
    pub fn source(&self) -> &'a Category {
        self.src
    }
    pub fn target(&self) -> &'a Category {
        self.dst
    }

    pub fn verify(&self) -> Result<()> {
        let (c, d) = (self.src, self.dst);
        for f in 0..c.m {
            let ff = self.mor(f);
            if d.src(ff) != self.obj(c.src(f)) || d.dst(ff) != self.obj(c.dst(f)) {
                return Err(Error::FunctorType(f));
            }
        }
        for a in 0..c.n {
            if self.mor(c.id(a)) != d.id(self.obj(a)) {
                return Err(Error::FunctorIdentity(a));
            }
        }
        for f in 0..c.m {
            for &g in c.out(c.dst(f)) {
                if let Some(h) = c.compose(g, f)
                    && d.compose(self.mor(g), self.mor(f)) != Some(self.mor(h))
                {
                    return Err(Error::FunctorComposition { g, f });
                }
            }
        }
        Ok(())
    }
}

// ───────────────────────── Natural transformation ─────────────────────────

/// Natural transformation α: F ⇒ G (F, G: C → D).
#[derive(Clone)]
pub struct NatTrans<'a> {
    from: &'a Functor<'a>,
    to: &'a Functor<'a>,
    comp: Box<[Mor]>,
}

impl<'a> NatTrans<'a> {
    /// Creates and verifies α with components α_a for every object a of C.
    pub fn new(from: &'a Functor<'a>, to: &'a Functor<'a>, components: &[Mor]) -> Result<Self> {
        if !std::ptr::eq(from.src, to.src) || !std::ptr::eq(from.dst, to.dst) {
            return Err(Error::Mismatch);
        }
        if components.len() != from.src.n as usize {
            return Err(Error::Mismatch);
        }
        if components.iter().any(|&x| x >= from.dst.m) {
            return Err(Error::OutOfRange);
        }
        let t = NatTrans {
            from,
            to,
            comp: components.into(),
        };
        t.verify()?;
        Ok(t)
    }

    pub fn identity(f: &'a Functor<'a>) -> Self {
        let comp = (0..f.src.n).map(|a| f.dst.id(f.obj(a))).collect();
        NatTrans {
            from: f,
            to: f,
            comp,
        }
    }

    /// Vertical composition β · α (α: F ⇒ G, β: G ⇒ H).
    pub fn vertical(beta: &NatTrans<'a>, alpha: &NatTrans<'a>) -> Result<Self> {
        if !std::ptr::eq(alpha.to, beta.from) {
            return Err(Error::Mismatch);
        }
        let d = alpha.from.dst;
        let comp = alpha
            .comp
            .iter()
            .zip(beta.comp.iter())
            .map(|(&a, &b)| d.compose(b, a).ok_or(Error::Missing { g: b, f: a }))
            .collect::<Result<Box<[Mor]>>>()?;
        Ok(NatTrans {
            from: alpha.from,
            to: beta.to,
            comp,
        })
    }

    #[inline]
    pub fn at(&self, a: Obj) -> Mor {
        self.comp[a as usize]
    }

    pub fn verify(&self) -> Result<()> {
        let (c, d, ff, gg) = (self.from.src, self.from.dst, self.from, self.to);
        for a in 0..c.n {
            let x = self.at(a);
            if d.src(x) != ff.obj(a) || d.dst(x) != gg.obj(a) {
                return Err(Error::ComponentType(a));
            }
        }
        for f in 0..c.m {
            let l = d.compose(gg.mor(f), self.at(c.src(f)));
            let r = d.compose(self.at(c.dst(f)), ff.mor(f));
            if l.is_none() || l != r {
                return Err(Error::Naturality(f));
            }
        }
        Ok(())
    }
}

// ───────────────────────────── Tests ─────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// Cyclic group Z/k as a one-object category.
    fn cyclic(k: u32) -> Category {
        let mut b = Builder::new();
        let o = b.object();
        let e = b.id(o);
        let g: Vec<Mor> = std::iter::once(e)
            .chain((1..k).map(|_| b.morphism(o, o)))
            .collect();
        for i in 0..k {
            for j in 0..k {
                b.compose(g[i as usize], g[j as usize], g[((i + j) % k) as usize]);
            }
        }
        b.build().unwrap()
    }

    fn arrow() -> (Category, Mor) {
        let mut b = Builder::new();
        let (x, y) = (b.object(), b.object());
        let f = b.morphism(x, y);
        (b.build().unwrap(), f)
    }

    #[test]
    fn category_laws() {
        let c = cyclic(5);
        c.verify().unwrap();
        assert_eq!(c.compose(2, 3), Some(0)); // g²∘g³ = g⁵ = e (IDs: 0=e, i=gⁱ)
        assert_eq!(c.compose(2, 4), Some(1));
        assert_eq!(c.hom(0, 0).len(), 5);
        c.op().verify().unwrap();
    }

    #[test]
    fn detects_errors() {
        let mut b = Builder::new();
        let x = b.object();
        let f = b.morphism(x, x);
        assert!(b.build().unwrap().verify().is_err()); // f∘f is missing
        let e = b.id(x);
        b.compose(f, f, f).compose(f, f, e);
        assert!(matches!(b.build(), Err(Error::Conflict { .. })));
    }

    #[test]
    fn functor_and_nat() {
        let z4 = cyclic(4);
        let z2 = cyclic(2);
        // Z/4 → Z/2, i ↦ i mod 2
        let red = Functor::new(&z4, &z2, &[0], &[0, 1, 0, 1]).unwrap();
        assert!(Functor::new(&z4, &z2, &[0], &[0, 1, 1, 1]).is_err());
        let idf = Functor::identity(&z2);
        let comp = Functor::compose(&idf, &red).unwrap();
        comp.verify().unwrap();

        // Abelian group: every element is a natural transformation id ⇒ id
        let id4 = Functor::identity(&z4);
        let a = NatTrans::new(&id4, &id4, &[1]).unwrap();
        let b = NatTrans::vertical(&a, &a).unwrap();
        assert_eq!(b.at(0), 2);
    }

    #[test]
    fn product_and_hom() {
        let (a, f) = arrow();
        let p = Category::product(&a, &a);
        assert_eq!(p.objects(), 4);
        assert_eq!(p.morphisms(), 9);
        p.verify().unwrap();
        let ff = f * a.morphisms() + f;
        assert_eq!(p.hom(0, 3), &[ff]);
        assert_eq!(p.hom(0, 3).len(), 1);
    }

    #[test]
    fn nat_trans_on_arrow() {
        // Two functors 1 → arrow, component f: x ⇒ y
        let mut b = Builder::new();
        b.object();
        let one = b.build().unwrap();
        let (ar, f) = arrow();
        let fx = Functor::new(&one, &ar, &[0], &[ar.id(0)]).unwrap();
        let fy = Functor::new(&one, &ar, &[1], &[ar.id(1)]).unwrap();
        NatTrans::new(&fx, &fy, &[f]).unwrap();
        assert!(NatTrans::new(&fy, &fx, &[f]).is_err());
    }
}
