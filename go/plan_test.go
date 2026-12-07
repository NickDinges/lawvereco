// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package lawvereco

import (
	"math"
	"testing"
)

func smallPlanner() *Planner {
	p := NewPlanner(60)
	m1, m2 := p.Resource(1), p.Resource(1)
	p.Reserve(m2, 0, 3, 1)
	for _, x := range [][2]float64{{5, 1000}, {6, 1000}, {12, 100}} {
		o := p.Order(0, x[0], x[1], 1e6)
		a, _ := p.Option(o, 100)
		p.Op(a, m1, 4, 0)
		b, _ := p.Option(o, 300)
		w, _ := p.Op(b, NoRes, 0, 1)
		p.Op(b, m2, 4, 0, w)
	}
	return p
}

func TestFluid(t *testing.T) {
	p := NewPlanner(10)
	r := p.Resource(0.5)
	o := p.Order(0, 100, 0, 0)
	x, _ := p.Option(o, 0)
	p.Op(x, r, 1, 0.5)
	pl := p.Evaluate([]uint32{0}, []int64{int64(x)})
	if math.Abs(pl.Finish[0]-2.5) > 1e-9 || math.Abs(pl.Used(r, 0, 10)-1) > 1e-9 {
		t.Fatal(pl.Finish[0])
	}
}

func TestHeuristicMatchesExact(t *testing.T) {
	p := smallPlanner()
	h := p.Solve(20)
	e, err := p.SolveExact(1_000_000)
	if err != nil || math.Abs(h.Objective-e.Objective) > 1e-6 {
		t.Fatalf("heur %v exact %v %v", h.Objective, e.Objective, err)
	}
	for r := uint32(0); r < 2; r++ {
		for d := uint32(0); d < 60; d++ {
			if h.Used(r, d, d+1) > 1+1e-9 {
				t.Fatal("capacity exceeded")
			}
		}
	}
}

func TestOpValidation(t *testing.T) {
	p := NewPlanner(5)
	o := p.Order(0, 1, 0, 0)
	a, _ := p.Option(o, 0)
	b, _ := p.Option(o, 0)
	if _, err := p.Op(a, NoRes, 0, 0); err != ErrMismatch {
		t.Fatal("expected mismatch")
	}
	if _, err := p.Op(b, 7, 0, 0); err != ErrOutOfRange {
		t.Fatal("expected out of range")
	}
}

// The optimum requires changing sequence and option at the same time.
func TestCompoundMove(t *testing.T) {
	p := NewPlanner(30)
	m := p.Resource(1)
	x := p.Order(0, 4, 100, 99999)
	ox, _ := p.Option(x, 1000)
	p.Op(ox, m, 4, 0)
	y := p.Order(0, 5, 500, 99999)
	oy, _ := p.Option(y, 800)
	p.Op(oy, m, 3, 0)
	oe, _ := p.Option(y, 1500)
	p.Op(oe, NoRes, 0, 4)
	if h := p.Solve(20); math.Abs(h.Objective-2100) > 1e-9 {
		t.Fatal(h.Objective)
	}
}

func TestBudgetStillGivesValidPlan(t *testing.T) {
	p := smallPlanner()
	tiny, full := p.SolveWithBudget(50, 1), p.Solve(50)
	if tiny.Objective < full.Objective-1e-9 {
		t.Fatal("budget run better than full run")
	}
	for _, c := range tiny.Choice {
		if c == Rejected {
			t.Fatal("budget run rejected an order")
		}
	}
}
