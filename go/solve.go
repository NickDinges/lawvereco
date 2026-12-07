// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package lawvereco

// Multi-criteria path search over typed, enriched networks (co-design core).
//
//   - Metric is a "calculation rule": Seq (in sequence, ∘), Par (side by side, ⊗),
//     Leq ("at least as good as", partial order).
//   - Process steps are checked against a state category (e.g. Chain):
//     a → b is only allowed if Hom(a, b) ≠ ∅.
//   - The result is a Pareto front. With Tropical this is exactly the shortest path.
//
// Memory: network as CSR, search labels in an arena with intrusive lists per node.

import (
	"errors"
	"fmt"
	"math"
	"sort"
)

var (
	ErrTooLarge    = errors.New("lawvereco: combination too large")
	ErrIllegalStep = errors.New("lawvereco: illegal step (empty hom-set in state category)")
)

// Metric is a calculation rule. Seq must never improve a value (otherwise no termination on cycles).
type Metric[M any] interface {
	Seq(next M) M
	Par(other M) M
	Leq(other M) bool
}

// Tropical: a single number; Seq = +, Par = max, smaller is better.
type Tropical float64

func (a Tropical) Seq(b Tropical) Tropical { return a + b }
func (a Tropical) Par(b Tropical) Tropical { return Tropical(math.Max(float64(a), float64(b))) }
func (a Tropical) Leq(b Tropical) bool     { return a <= b }

// Kpi: days (+ / max), euros (+ / +), reliability (× / ×), capacity (min / min).
type Kpi struct{ Days, EUR, POk, Cap float64 }

func KpiUnit() Kpi            { return Kpi{0, 0, 1, math.Inf(1)} }
func KpiCost(eur float64) Kpi { return Kpi{0, eur, 1, math.Inf(1)} }

func (a Kpi) Seq(b Kpi) Kpi {
	return Kpi{a.Days + b.Days, a.EUR + b.EUR, a.POk * b.POk, math.Min(a.Cap, b.Cap)}
}
func (a Kpi) Par(b Kpi) Kpi {
	return Kpi{math.Max(a.Days, b.Days), a.EUR + b.EUR, a.POk * b.POk, math.Min(a.Cap, b.Cap)}
}
func (a Kpi) Leq(b Kpi) bool {
	return a.Days <= b.Days && a.EUR <= b.EUR && a.POk >= b.POk && a.Cap >= b.Cap
}

// Chain returns the linear order [n] = 0 → 1 → … → n-1 as a category.
func Chain(n uint32) *Category {
	b := NewBuilder(int(n), int(n*n), 0)
	for i := uint32(0); i < n; i++ {
		b.Object()
	}
	mor := make([]Mor, n*n)
	for a := uint32(0); a < n; a++ {
		mor[a*n+a] = b.ID(a)
		for c := a + 1; c < n; c++ {
			mor[a*n+c] = b.Morphism(a, c)
		}
	}
	for a := uint32(0); a < n; a++ {
		for x := a + 1; x < n; x++ {
			for y := x + 1; y < n; y++ {
				b.Compose(mor[x*n+y], mor[a*n+x], mor[a*n+y])
			}
		}
	}
	c, err := b.Build()
	if err != nil {
		panic(err)
	}
	return c
}

// ───────────────────────────── Network ─────────────────────────────

type Node = uint32

const none = ^uint32(0)

// Edge is an edge; Tag refers to the caller's domain data.
type Edge[M any] struct {
	Src, Dst Node
	Value    M
	Tag      uint32
}

// Network is an immutable network over nodes (state, location) in CSR layout.
type Network[M Metric[M]] struct {
	locs, nodes uint32
	off         []uint32
	edges       []Edge[M]
}

func (n *Network[M]) Node(state Obj, loc uint32) Node { return state*n.locs + loc }
func (n *Network[M]) State(x Node) Obj                { return x / n.locs }
func (n *Network[M]) Loc(x Node) uint32               { return x % n.locs }
func (n *Network[M]) Nodes() uint32                   { return n.nodes }
func (n *Network[M]) Edges() []Edge[M]                { return n.edges }
func (n *Network[M]) Out(x Node) []Edge[M]            { return n.edges[n.off[x]:n.off[x+1]] }

// NetworkBuilder builds a Network; process steps are checked against the state category.
type NetworkBuilder[M Metric[M]] struct {
	states *Category
	locs   uint32
	edges  []Edge[M]
}

func NewNetworkBuilder[M Metric[M]](states *Category, locations uint32) *NetworkBuilder[M] {
	return &NetworkBuilder[M]{states: states, locs: locations}
}

// Step adds a process step at location loc, state from → to. Error if Hom(from, to) is empty.
func (b *NetworkBuilder[M]) Step(from, to Obj, loc uint32, value M, tag uint32) error {
	if from >= b.states.n || to >= b.states.n || loc >= b.locs {
		return ErrOutOfRange
	}
	if len(b.states.Hom(from, to)) == 0 {
		return fmt.Errorf("%w: %d → %d", ErrIllegalStep, from, to)
	}
	b.edges = append(b.edges, Edge[M]{from*b.locs + loc, to*b.locs + loc, value, tag})
	return nil
}

// Transport adds a hand-over in state "state" from location a to location c.
func (b *NetworkBuilder[M]) Transport(state Obj, a, c uint32, value M, tag uint32) error {
	if state >= b.states.n || a >= b.locs || c >= b.locs {
		return ErrOutOfRange
	}
	b.edges = append(b.edges, Edge[M]{state*b.locs + a, state*b.locs + c, value, tag})
	return nil
}

func (b *NetworkBuilder[M]) Build() *Network[M] {
	nodes := b.states.n * b.locs
	edges := append([]Edge[M](nil), b.edges...)
	sort.SliceStable(edges, func(i, j int) bool { return edges[i].Src < edges[j].Src })
	off := make([]uint32, nodes+1)
	for _, e := range edges {
		off[e.Src+1]++
	}
	for i := uint32(0); i < nodes; i++ {
		off[i+1] += off[i]
	}
	return &Network[M]{b.locs, nodes, off, edges}
}

// ─────────────────────────── Pareto search ───────────────────────────

type label[M any] struct {
	value            M
	pred, edge, next uint32
	alive            bool
}

// Candidate is a Pareto-optimal path; Path holds edge indices into Network.Edges().
type Candidate[M any] struct {
	Value M
	Path  []uint32
}

// Fronts holds the Pareto fronts at all nodes.
type Fronts[M Metric[M]] struct {
	labels    []label[M]
	head      []uint32
	truncated int
}

// Source is a start node with a start value.
type Source[M any] struct {
	Node  Node
	Value M
}

func (f *Fronts[M]) insert(node Node, v M, pred, edge uint32, max int) (uint32, bool) {
	alive := 0
	for i := f.head[node]; i != none; i = f.labels[i].next {
		l := &f.labels[i]
		if !l.alive {
			continue
		}
		if l.value.Leq(v) {
			return 0, false
		}
		if v.Leq(l.value) {
			l.alive = false
		} else {
			alive++
		}
	}
	if alive >= max {
		f.truncated++
		return 0, false
	}
	id := uint32(len(f.labels))
	f.labels = append(f.labels, label[M]{v, pred, edge, f.head[node], true})
	f.head[node] = id
	return id, true
}

// At returns the Pareto front at node n with reconstructed paths.
func (f *Fronts[M]) At(n Node) []Candidate[M] {
	var out []Candidate[M]
	for i := f.head[n]; i != none; i = f.labels[i].next {
		l := f.labels[i]
		if !l.alive {
			continue
		}
		var path []uint32
		for j := i; f.labels[j].edge != none; j = f.labels[j].pred {
			path = append(path, f.labels[j].edge)
		}
		for a, b := 0, len(path)-1; a < b; a, b = a+1, b-1 {
			path[a], path[b] = path[b], path[a]
		}
		out = append(out, Candidate[M]{l.value, path})
	}
	return out
}

func (f *Fronts[M]) LabelsCreated() int { return len(f.labels) }

// Truncated returns the number of non-dominated labels dropped because a front reached
// maxPerNode. 0 means every front is complete; otherwise raise maxPerNode.
func (f *Fronts[M]) Truncated() int { return f.truncated }

// ParetoSearch: multi-criteria path search (label-correcting, Martins).
// allow is the constraint filter per edge; maxPerNode limits the front size.
func ParetoSearch[M Metric[M]](net *Network[M], sources []Source[M], allow func(*Edge[M]) bool, maxPerNode int) *Fronts[M] {
	f := &Fronts[M]{labels: make([]label[M], 0, 2*net.nodes), head: make([]uint32, net.nodes)}
	for i := range f.head {
		f.head[i] = none
	}
	type qe struct{ id, node uint32 }
	var q []qe
	for _, s := range sources {
		if id, ok := f.insert(s.Node, s.Value, none, none, maxPerNode); ok {
			q = append(q, qe{id, s.Node})
		}
	}
	for qi := 0; qi < len(q); qi++ {
		id, n := q[qi].id, q[qi].node
		l := f.labels[id]
		if !l.alive {
			continue
		}
		for ei := net.off[n]; ei < net.off[n+1]; ei++ {
			e := &net.edges[ei]
			if !allow(e) {
				continue
			}
			if nid, ok := f.insert(e.Dst, l.value.Seq(e.Value), id, ei, maxPerNode); ok {
				q = append(q, qe{nid, e.Dst})
			}
		}
	}
	return f
}

// Item is an entry of a Pareto front.
type Item[M any, T any] struct {
	Value M
	Item  T
}

// ParetoInsert inserts (v, it); false if dominated.
func ParetoInsert[M Metric[M], T any](front []Item[M, T], v M, it T) ([]Item[M, T], bool) {
	for _, x := range front {
		if x.Value.Leq(v) {
			return front, false
		}
	}
	out := front[:0]
	for _, x := range front {
		if !v.Leq(x.Value) {
			out = append(out, x)
		}
	}
	return append(out, Item[M, T]{v, it}), true
}

// Combine picks one option per part and returns the Pareto front of the combinations.
// eval evaluates a selection or discards it (ok=false). Item = chosen index per part.
func Combine[M Metric[M], T any](options [][]T, limit int, eval func(pick []*T) (M, bool)) ([]Item[M, []int], error) {
	total := 1
	for _, o := range options {
		if len(o) == 0 {
			return nil, nil
		}
		if total > limit/len(o) {
			return nil, ErrTooLarge
		}
		total *= len(o)
	}
	k := len(options)
	idx := make([]int, k)
	pick := make([]*T, k)
	var out []Item[M, []int]
	for {
		for d := range idx {
			pick[d] = &options[d][idx[d]]
		}
		if v, ok := eval(pick); ok {
			out, _ = ParetoInsert(out, v, append([]int(nil), idx...))
		}
		d := 0
		for {
			if d == k {
				return out, nil
			}
			idx[d]++
			if idx[d] < len(options[d]) {
				break
			}
			idx[d] = 0
			d++
		}
	}
}
