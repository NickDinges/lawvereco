// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! solve – multi-criteria path search over typed, enriched networks.
//!
//! In category-theoretic terms (summary):
//! * A [`Metric`] is a "calculation rule": `seq` (in sequence, ∘) and `par`
//!   (side by side, ⊗) with a partial order `leq` ("at least as good as").
//!   The network thus becomes a free category enriched over `M`.
//! * Valid process steps are checked against a **state category** (e.g.
//!   [`Category::chain`]): a step a → b is only allowed if Hom(a, b) ≠ ∅.
//!   Nonsensical orders of steps cannot even be entered.
//! * The result is not a single solution but a **Pareto front** (antichain).
//!   With [`Tropical`] (one number, `seq` = +) this is exactly the classic shortest path.
//!
//! Memory: network as CSR (two contiguous arrays), search labels in a single
//! arena with intrusive lists per node – no allocation per label set.

use crate::{Category, Error, Obj, Result};
use std::collections::VecDeque;

/// Calculation rule for metrics.
///
/// Requirement for the search: `seq` must never improve (`a.seq(b)` is never better than `a`),
/// otherwise termination on cycles is not guaranteed.
pub trait Metric: Copy {
    /// Neutral element for `seq`.
    fn unit() -> Self;
    /// In sequence: first `self`, then `next`.
    fn seq(self, next: Self) -> Self;
    /// Side by side (sub-parts made in parallel).
    fn par(self, other: Self) -> Self;
    /// `self` is at least as good as `other` in every criterion.
    fn leq(self, other: Self) -> bool;
}

/// A single number; `seq` = +, `par` = max, smaller is better (tropical semiring).
/// With it, the search is exactly the classic shortest path.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Tropical(pub f64);

impl Metric for Tropical {
    fn unit() -> Self {
        Tropical(0.0)
    }
    fn seq(self, n: Self) -> Self {
        Tropical(self.0 + n.0)
    }
    fn par(self, o: Self) -> Self {
        Tropical(self.0.max(o.0))
    }
    fn leq(self, o: Self) -> bool {
        self.0 <= o.0
    }
}

/// Supply-chain metrics with the following rules:
///
/// | Field | in sequence | side by side | better |
/// |---|---|---|---|
/// | `days` | + | max | smaller |
/// | `eur`  | + | + | smaller |
/// | `p_ok` (reliability) | × | × | larger |
/// | `cap` (pieces/week) | min | min | larger |
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kpi {
    pub days: f64,
    pub eur: f64,
    pub p_ok: f64,
    pub cap: f64,
}

impl Kpi {
    pub const fn new(days: f64, eur: f64, p_ok: f64, cap: f64) -> Self {
        Kpi {
            days,
            eur,
            p_ok,
            cap,
        }
    }
    /// Cost only (e.g. set-up costs; discounts as a negative number).
    pub const fn cost(eur: f64) -> Self {
        Kpi::new(0.0, eur, 1.0, f64::INFINITY)
    }
}

impl Metric for Kpi {
    fn unit() -> Self {
        Kpi::new(0.0, 0.0, 1.0, f64::INFINITY)
    }
    fn seq(self, n: Self) -> Self {
        Kpi::new(
            self.days + n.days,
            self.eur + n.eur,
            self.p_ok * n.p_ok,
            self.cap.min(n.cap),
        )
    }
    fn par(self, o: Self) -> Self {
        Kpi::new(
            self.days.max(o.days),
            self.eur + o.eur,
            self.p_ok * o.p_ok,
            self.cap.min(o.cap),
        )
    }
    fn leq(self, o: Self) -> bool {
        self.days <= o.days && self.eur <= o.eur && self.p_ok >= o.p_ok && self.cap >= o.cap
    }
}

// ───────────────────────────── Network ─────────────────────────────

pub type Node = u32;
const NONE: u32 = u32::MAX;

/// Edge of the network. `tag` refers to the caller's domain data (e.g. an index into a step table).
#[derive(Clone, Copy, Debug)]
pub struct Edge<M> {
    pub src: Node,
    pub dst: Node,
    pub value: M,
    pub tag: u32,
}

/// Immutable network over nodes (state, location). CSR layout.
pub struct Network<M> {
    locs: u32,
    nodes: u32,
    off: Box<[u32]>,
    edges: Box<[Edge<M>]>,
}

impl<M: Metric> Network<M> {
    #[inline]
    pub fn node(&self, state: Obj, loc: u32) -> Node {
        state * self.locs + loc
    }
    #[inline]
    pub fn state(&self, n: Node) -> Obj {
        n / self.locs
    }
    #[inline]
    pub fn loc(&self, n: Node) -> u32 {
        n % self.locs
    }
    pub fn nodes(&self) -> u32 {
        self.nodes
    }
    /// All edges; paths in [`Candidate::path`] are indices into this slice.
    pub fn edges(&self) -> &[Edge<M>] {
        &self.edges
    }
    #[inline]
    fn out_range(&self, n: Node) -> std::ops::Range<usize> {
        self.off[n as usize] as usize..self.off[n as usize + 1] as usize
    }
    pub fn out(&self, n: Node) -> &[Edge<M>] {
        &self.edges[self.out_range(n)]
    }
}

/// Builds a [`Network`]. Process steps are checked against the state category.
pub struct NetworkBuilder<'c, M> {
    states: &'c Category,
    locs: u32,
    edges: Vec<Edge<M>>,
}

impl<'c, M: Metric> NetworkBuilder<'c, M> {
    pub fn new(states: &'c Category, locations: u32) -> Self {
        NetworkBuilder {
            states,
            locs: locations,
            edges: Vec::new(),
        }
    }
    fn node(&self, s: Obj, l: u32) -> Node {
        s * self.locs + l
    }

    /// Process step at location `loc`: state `from` → `to`. Error if Hom(from, to) is empty.
    pub fn step(&mut self, from: Obj, to: Obj, loc: u32, value: M, tag: u32) -> Result<()> {
        if from >= self.states.objects() || to >= self.states.objects() || loc >= self.locs {
            return Err(Error::OutOfRange);
        }
        if self.states.hom(from, to).is_empty() {
            return Err(Error::IllegalStep { from, to });
        }
        self.edges.push(Edge {
            src: self.node(from, loc),
            dst: self.node(to, loc),
            value,
            tag,
        });
        Ok(())
    }

    /// Hand-over / transport in state `state` from location `a` to location `b`.
    pub fn transport(&mut self, state: Obj, a: u32, b: u32, value: M, tag: u32) -> Result<()> {
        if state >= self.states.objects() || a >= self.locs || b >= self.locs {
            return Err(Error::OutOfRange);
        }
        self.edges.push(Edge {
            src: self.node(state, a),
            dst: self.node(state, b),
            value,
            tag,
        });
        Ok(())
    }

    pub fn build(mut self) -> Network<M> {
        let nodes = self.states.objects() * self.locs;
        self.edges.sort_by_key(|e| e.src);
        let mut off = vec![0u32; nodes as usize + 1];
        for e in &self.edges {
            off[e.src as usize + 1] += 1;
        }
        for i in 0..nodes as usize {
            off[i + 1] += off[i];
        }
        Network {
            locs: self.locs,
            nodes,
            off: off.into(),
            edges: self.edges.into(),
        }
    }
}

// ─────────────────────────── Pareto search ───────────────────────────

#[derive(Clone, Copy)]
struct Label<M> {
    value: M,
    pred: u32,
    edge: u32,
    next: u32,
    alive: bool,
}

/// A Pareto-optimal path to a node.
#[derive(Clone, Debug)]
pub struct Candidate<M> {
    pub value: M,
    /// Edge indices (into [`Network::edges`]) in order.
    pub path: Vec<u32>,
}

/// Result of [`pareto_search`]: Pareto fronts at all nodes.
pub struct Fronts<M> {
    labels: Vec<Label<M>>,
    head: Box<[u32]>,
    truncated: usize,
}

impl<M: Metric> Fronts<M> {
    fn insert(&mut self, node: Node, value: M, pred: u32, edge: u32, max: usize) -> Option<u32> {
        let mut alive = 0;
        let mut i = self.head[node as usize];
        while i != NONE {
            let l = &mut self.labels[i as usize];
            if l.alive {
                if l.value.leq(value) {
                    return None; // dominated or equal
                }
                if value.leq(l.value) {
                    l.alive = false;
                } else {
                    alive += 1;
                }
            }
            i = l.next;
        }
        if alive >= max {
            self.truncated += 1;
            return None;
        }
        let id = self.labels.len() as u32;
        self.labels.push(Label {
            value,
            pred,
            edge,
            next: self.head[node as usize],
            alive: true,
        });
        self.head[node as usize] = id;
        Some(id)
    }

    /// Pareto front at node `n` (with reconstructed paths).
    pub fn at(&self, n: Node) -> Vec<Candidate<M>> {
        let mut out = Vec::new();
        let mut i = self.head[n as usize];
        while i != NONE {
            let l = self.labels[i as usize];
            if l.alive {
                let mut path = Vec::new();
                let mut j = i;
                while self.labels[j as usize].edge != NONE {
                    path.push(self.labels[j as usize].edge);
                    j = self.labels[j as usize].pred;
                }
                path.reverse();
                out.push(Candidate {
                    value: l.value,
                    path,
                });
            }
            i = l.next;
        }
        out
    }

    /// Number of labels created (a measure of effort).
    pub fn labels_created(&self) -> usize {
        self.labels.len()
    }

    /// Number of non-dominated labels dropped because a front reached `max_per_node`.
    /// `0` means every front is complete; otherwise raise `max_per_node`.
    pub fn truncated(&self) -> usize {
        self.truncated
    }
}

/// Multi-criteria path search (label-correcting, Martins' algorithm).
///
/// * `sources`: start nodes with start value (usually `M::unit()`).
/// * `allow`: constraint filter per edge (certificates, zones, hand-overs …).
/// * `max_per_node`: upper bound on the front size per node (guards against blow-up).
pub fn pareto_search<M: Metric>(
    net: &Network<M>,
    sources: &[(Node, M)],
    allow: impl Fn(&Edge<M>) -> bool,
    max_per_node: usize,
) -> Fronts<M> {
    let mut f = Fronts {
        labels: Vec::with_capacity(net.nodes as usize * 2),
        head: vec![NONE; net.nodes as usize].into(),
        truncated: 0,
    };
    let mut q = VecDeque::new();
    for &(n, v) in sources {
        if let Some(id) = f.insert(n, v, NONE, NONE, max_per_node) {
            q.push_back((id, n));
        }
    }
    while let Some((id, n)) = q.pop_front() {
        let l = f.labels[id as usize];
        if !l.alive {
            continue;
        }
        for ei in net.out_range(n) {
            let e = &net.edges[ei];
            if !allow(e) {
                continue;
            }
            if let Some(nid) = f.insert(e.dst, l.value.seq(e.value), id, ei as u32, max_per_node) {
                q.push_back((nid, e.dst));
            }
        }
    }
    f
}

/// Inserts `(value, item)` into a Pareto front. `false` if dominated.
pub fn pareto_insert<M: Metric, T>(front: &mut Vec<(M, T)>, value: M, item: T) -> bool {
    if front.iter().any(|(v, _)| v.leq(value)) {
        return false;
    }
    front.retain(|(v, _)| !value.leq(*v));
    front.push((value, item));
    true
}

/// Combines one option per part (bill of materials) and returns the Pareto front of the combinations.
///
/// `eval` evaluates a selection (e.g. `par` of the parts plus bundling effects) or
/// discards it with `None`. Result: (value, chosen index per part).
pub fn combine<M: Metric, T>(
    options: &[Vec<T>],
    limit: usize,
    mut eval: impl FnMut(&[&T]) -> Option<M>,
) -> Result<Vec<(M, Vec<usize>)>> {
    let mut total: usize = 1;
    for o in options {
        total = total.checked_mul(o.len()).ok_or(Error::TooLarge)?;
    }
    if total == 0 {
        return Ok(Vec::new());
    }
    if total > limit {
        return Err(Error::TooLarge);
    }
    let k = options.len();
    let mut idx = vec![0usize; k];
    let mut pick: Vec<&T> = Vec::with_capacity(k);
    let mut out = Vec::new();
    loop {
        pick.clear();
        pick.extend(idx.iter().zip(options).map(|(&i, o)| &o[i]));
        if let Some(v) = eval(&pick) {
            pareto_insert(&mut out, v, idx.clone());
        }
        let mut d = 0;
        loop {
            if d == k {
                return Ok(out);
            }
            idx[d] += 1;
            if idx[d] < options[d].len() {
                break;
            }
            idx[d] = 0;
            d += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Random metric values on a dyadic grid (exact in floating point).
    fn sample(seed: &mut u64) -> Kpi {
        let mut next = |m: u64| {
            *seed = (*seed * 1103515245 + 12345) % 2147483648;
            *seed % m
        };
        let cap = if next(5) == 0 {
            f64::INFINITY
        } else {
            1.0 + next(10) as f64
        };
        Kpi::new(
            next(21) as f64 * 0.25,
            next(101) as f64,
            0.25 * (1 + next(4)) as f64,
            cap,
        )
    }

    /// The calculation rules satisfy the laws the solver relies on.
    #[test]
    fn metric_laws() {
        let mut seed = 7;
        for _ in 0..500 {
            let (a, b, c, d) = (
                sample(&mut seed),
                sample(&mut seed),
                sample(&mut seed),
                sample(&mut seed),
            );
            // monoid laws
            assert_eq!(Kpi::unit().seq(a), a);
            assert_eq!(a.seq(Kpi::unit()), a);
            assert_eq!(a.seq(b).seq(c), a.seq(b.seq(c)));
            assert_eq!(a.par(b).par(c), a.par(b.par(c)));
            assert_eq!(a.par(b), b.par(a));
            // preorder
            assert!(a.leq(a));
            if a.leq(b) && b.leq(c) {
                assert!(a.leq(c));
            }
            // monotone, and seq never improves (termination of the search)
            if a.leq(b) {
                assert!(a.seq(c).leq(b.seq(c)) && c.seq(a).leq(c.seq(b)) && a.par(c).leq(b.par(c)));
            }
            assert!(a.leq(a.seq(b)));
            // lax interchange: running in parallel first is never worse
            assert!(a.seq(c).par(b.seq(d)).leq(a.par(b).seq(c.par(d))));
            // Tropical is the one-dimensional special case
            let (x, y, z) = (Tropical(a.days), Tropical(b.days), Tropical(c.days));
            assert_eq!(x.seq(y).seq(z), x.seq(y.seq(z)));
            assert!(x.seq(z).par(y.seq(z)).leq(x.par(y).seq(z.par(z))));
        }
    }

    #[test]
    fn chain_and_illegal_step() {
        let s = Category::chain(3);
        s.verify().unwrap();
        let mut b = NetworkBuilder::<Tropical>::new(&s, 1);
        assert!(b.step(0, 2, 0, Tropical(1.0), 0).is_ok());
        assert_eq!(
            b.step(2, 1, 0, Tropical(1.0), 0),
            Err(Error::IllegalStep { from: 2, to: 1 })
        );
    }

    #[test]
    fn tropical_is_shortest_path_and_kpi_gives_front() {
        // Two paths 0→2 in state 0: direct (fast, expensive) and via 1 (slow, cheap)
        let s = Category::chain(1);
        let mk = |vals: [Kpi; 3]| {
            let mut b = NetworkBuilder::new(&s, 3);
            b.transport(0, 0, 2, vals[0], 0).unwrap();
            b.transport(0, 0, 1, vals[1], 1).unwrap();
            b.transport(0, 1, 2, vals[2], 2).unwrap();
            b.build()
        };
        let net = mk([
            Kpi::new(1.0, 100.0, 0.99, 10.0),
            Kpi::new(2.0, 10.0, 0.99, 10.0),
            Kpi::new(2.0, 10.0, 0.99, 10.0),
        ]);
        let fr = pareto_search(&net, &[(0, Kpi::unit())], |_| true, 16);
        assert_eq!(fr.at(2).len(), 2);
        let mut b = NetworkBuilder::new(&s, 3);
        b.transport(0, 0, 2, Tropical(1.0), 0).unwrap();
        b.transport(0, 0, 1, Tropical(2.0), 1).unwrap();
        b.transport(0, 1, 2, Tropical(2.0), 2).unwrap();
        let t = b.build();
        let ft = pareto_search(&t, &[(0, Tropical(0.0))], |_| true, 16);
        let r = ft.at(2);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].value, Tropical(1.0));
    }

    #[test]
    fn truncation_is_reported() {
        let s = Category::chain(1);
        let mut b = NetworkBuilder::new(&s, 2);
        for (i, (d, e)) in [(1.0, 30.0), (2.0, 20.0), (3.0, 10.0)]
            .into_iter()
            .enumerate()
        {
            b.transport(0, 0, 1, Kpi::new(d, e, 1.0, 1.0), i as u32)
                .unwrap();
        }
        let net = b.build();
        let all = pareto_search(&net, &[(0, Kpi::unit())], |_| true, 16);
        assert_eq!((all.at(1).len(), all.truncated()), (3, 0));
        let cut = pareto_search(&net, &[(0, Kpi::unit())], |_| true, 2);
        assert_eq!((cut.at(1).len(), cut.truncated()), (2, 1));
    }

    #[test]
    fn combine_pareto() {
        let a = vec![Kpi::new(1.0, 10.0, 1.0, 1.0), Kpi::new(3.0, 5.0, 1.0, 1.0)];
        let b = vec![Kpi::new(2.0, 1.0, 1.0, 1.0)];
        let r = combine(&[a, b], 100, |p| Some(p[0].par(*p[1]))).unwrap();
        assert_eq!(r.len(), 2);
        assert!(combine(&[vec![1; 10], vec![1; 10]], 50, |_| Some(Tropical(0.0))).is_err());
    }
}
