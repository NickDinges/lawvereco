// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package lawvereco

import (
	"errors"
	"math"
	"testing"
)

func TestChainAndIllegalStep(t *testing.T) {
	s := Chain(3)
	if err := s.Verify(); err != nil {
		t.Fatal(err)
	}
	b := NewNetworkBuilder[Tropical](s, 1)
	if b.Step(0, 2, 0, 1, 0) != nil {
		t.Fatal("legal step rejected")
	}
	if err := b.Step(2, 1, 0, 1, 0); !errors.Is(err, ErrIllegalStep) {
		t.Fatal("illegal step accepted")
	}
}

func TestTropicalVsKpi(t *testing.T) {
	s := Chain(1)
	kb := NewNetworkBuilder[Kpi](s, 3)
	kb.Transport(0, 0, 2, Kpi{1, 100, 0.99, 10}, 0)
	kb.Transport(0, 0, 1, Kpi{2, 10, 0.99, 10}, 1)
	kb.Transport(0, 1, 2, Kpi{2, 10, 0.99, 10}, 2)
	kn := kb.Build()
	if got := len(ParetoSearch(kn, []Source[Kpi]{{0, KpiUnit()}}, func(*Edge[Kpi]) bool { return true }, 16).At(2)); got != 2 {
		t.Fatalf("kpi front = %d", got)
	}
	tb := NewNetworkBuilder[Tropical](s, 3)
	tb.Transport(0, 0, 2, 1, 0)
	tb.Transport(0, 0, 1, 2, 1)
	tb.Transport(0, 1, 2, 2, 2)
	r := ParetoSearch(tb.Build(), []Source[Tropical]{{0, 0}}, func(*Edge[Tropical]) bool { return true }, 16).At(2)
	if len(r) != 1 || r[0].Value != 1 {
		t.Fatal("tropical != shortest path")
	}
}

func TestCombine(t *testing.T) {
	a := []Kpi{{1, 10, 1, 1}, {3, 5, 1, 1}}
	b := []Kpi{{2, 1, 1, 1}}
	r, err := Combine([][]Kpi{a, b}, 100, func(p []*Kpi) (Kpi, bool) { return p[0].Par(*p[1]), true })
	if err != nil || len(r) != 2 {
		t.Fatal("combine")
	}
	if _, err := Combine([][]int{make([]int, 10), make([]int, 10)}, 50, func([]*int) (Tropical, bool) { return 0, true }); err == nil {
		t.Fatal("limit not enforced")
	}
}

func TestTruncationIsReported(t *testing.T) {
	b := NewNetworkBuilder[Kpi](Chain(1), 2)
	for i, x := range [][2]float64{{1, 30}, {2, 20}, {3, 10}} {
		b.Transport(0, 0, 1, Kpi{x[0], x[1], 1, 1}, uint32(i))
	}
	net := b.Build()
	all := ParetoSearch(net, []Source[Kpi]{{0, KpiUnit()}}, func(*Edge[Kpi]) bool { return true }, 16)
	cut := ParetoSearch(net, []Source[Kpi]{{0, KpiUnit()}}, func(*Edge[Kpi]) bool { return true }, 2)
	if len(all.At(1)) != 3 || all.Truncated() != 0 || len(cut.At(1)) != 2 || cut.Truncated() != 1 {
		t.Fatal("truncation not reported")
	}
}

// sample returns random metric values on a dyadic grid (exact in floating point).
func sample(seed *uint64) Kpi {
	next := func(m uint64) uint64 {
		*seed = (*seed*1103515245 + 12345) % 2147483648
		return *seed % m
	}
	c := math.Inf(1)
	if next(5) != 0 {
		c = 1 + float64(next(10))
	}
	return Kpi{float64(next(21)) * 0.25, float64(next(101)), 0.25 * float64(1+next(4)), c}
}

// TestMetricLaws checks the laws the solver relies on.
func TestMetricLaws(t *testing.T) {
	seed := uint64(7)
	for i := 0; i < 500; i++ {
		a, b, c, d := sample(&seed), sample(&seed), sample(&seed), sample(&seed)
		ok := KpiUnit().Seq(a) == a && a.Seq(KpiUnit()) == a &&
			a.Seq(b).Seq(c) == a.Seq(b.Seq(c)) &&
			a.Par(b).Par(c) == a.Par(b.Par(c)) && a.Par(b) == b.Par(a) &&
			a.Leq(a) && (!(a.Leq(b) && b.Leq(c)) || a.Leq(c)) &&
			(!a.Leq(b) || (a.Seq(c).Leq(b.Seq(c)) && c.Seq(a).Leq(c.Seq(b)) && a.Par(c).Leq(b.Par(c)))) &&
			a.Leq(a.Seq(b)) &&
			a.Seq(c).Par(b.Seq(d)).Leq(a.Par(b).Seq(c.Par(d)))
		x, y, z := Tropical(a.Days), Tropical(b.Days), Tropical(c.Days)
		ok = ok && x.Seq(y).Seq(z) == x.Seq(y.Seq(z)) && x.Seq(z).Par(y.Seq(z)).Leq(x.Par(y).Seq(z.Par(z)))
		if !ok {
			t.Fatalf("law violated for %v %v %v %v", a, b, c, d)
		}
	}
}
