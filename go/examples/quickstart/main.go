// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Quick start: the three building blocks of the library in three small examples.
// Run: go run ./examples/quickstart
package main

import (
	"fmt"
	"math"
	"sort"

	mc "github.com/NickDinges/lawvereco/go"
)

func main() {
	inf := math.Inf(1)

	// ── Part A: a category – the "4-hour clock" ──
	b := mc.NewBuilder(1, 4, 16)
	o := b.Object() // a single object
	g := []uint32{b.ID(o)}
	for k := 1; k < 4; k++ {
		g = append(g, b.Morphism(o, o)) // g[k] = "turn forward k hours"
	}
	for i := 0; i < 4; i++ {
		for j := 0; j < 4; j++ {
			b.Compose(g[i], g[j], g[(i+j)%4]) // i hours after j hours
		}
	}
	clock, _ := b.Build()
	if err := clock.Verify(); err != nil { // checks associativity and completeness
		panic(err)
	}
	h13, _ := clock.Compose(g[1], g[3])
	fmt.Printf("A) 3 hours, then 1 hour = %d hours (12 o'clock = 0)\n", h13)

	b2 := mc.NewBuilder(1, 2, 4)
	o2 := b2.Object()
	h := []uint32{b2.ID(o2), b2.Morphism(o2, o2)}
	for i := 0; i < 2; i++ {
		for j := 0; j < 2; j++ {
			b2.Compose(h[i], h[j], h[(i+j)%2])
		}
	}
	parity, _ := b2.Build()
	F, err := mc.NewFunctor(clock, parity, []uint32{0}, []uint32{0, 1, 0, 1}) // checked on creation
	if err != nil {
		panic(err)
	}
	parity_name := "even"
	if F.Mor(g[3]) == 1 {
		parity_name = "odd"
	}
	fmt.Printf("A) Functor ok: 3 hours is %s\n", parity_name)

	// ── Part B: finding trade-offs (Pareto front) ──
	const raw, done = 0, 1
	const warehouse, north, south = 0, 1, 2
	states := mc.Chain(2) // raw → done
	nb := mc.NewNetworkBuilder[mc.Kpi](states, 3)
	nb.Transport(raw, warehouse, north, mc.Kpi{Days: 1, EUR: 50, POk: 1, Cap: inf}, 0)
	nb.Transport(raw, warehouse, south, mc.Kpi{Days: 2, EUR: 30, POk: 1, Cap: inf}, 1)
	nb.Step(raw, done, north, mc.Kpi{Days: 3, EUR: 400, POk: 1, Cap: inf}, 2) // fast, expensive
	nb.Step(raw, done, south, mc.Kpi{Days: 5, EUR: 250, POk: 1, Cap: inf}, 3) // slow, cheap
	nb.Transport(done, north, warehouse, mc.Kpi{Days: 1, EUR: 50, POk: 1, Cap: inf}, 4)
	nb.Transport(done, south, warehouse, mc.Kpi{Days: 2, EUR: 30, POk: 1, Cap: inf}, 5)
	net := nb.Build()
	catalog := func(*mc.Edge[mc.Kpi]) bool { return true }
	offers := mc.ParetoSearch(net, []mc.Source[mc.Kpi]{{Node: net.Node(raw, warehouse), Value: mc.KpiUnit()}}, catalog, 16).At(net.Node(done, warehouse))
	sort.Slice(offers, func(i, j int) bool { return offers[i].Value.Days < offers[j].Value.Days })
	for _, c := range offers {
		fmt.Printf("B) Offer: %.0f days, %.0f €\n", c.Value.Days, c.Value.EUR)
	}

	// same search, different calculation rule: only days = classic shortest path
	nt := mc.NewNetworkBuilder[mc.Tropical](states, 3)
	for _, e := range net.Edges() {
		s1, s2, l1, l2 := net.State(e.Src), net.State(e.Dst), net.Loc(e.Src), net.Loc(e.Dst)
		if s1 == s2 {
			nt.Transport(s1, l1, l2, mc.Tropical(e.Value.Days), e.Tag)
		} else {
			nt.Step(s1, s2, l1, mc.Tropical(e.Value.Days), e.Tag)
		}
	}
	sp := nt.Build()
	t := mc.ParetoSearch(sp, []mc.Source[mc.Tropical]{{Node: sp.Node(raw, warehouse), Value: 0}},
		func(*mc.Edge[mc.Tropical]) bool { return true }, 16).At(sp.Node(done, warehouse))
	fmt.Printf("B) Shortest path: %.0f days\n", float64(t[0].Value))

	// ── Part C: two orders, one machine ──
	p := mc.NewPlanner(30)         // planning horizon: 30 days
	mill := p.Resource(1.0)        // 1 machine-day per day
	x := p.Order(0, 4, 100, 99999) // due day 4, €100 per day late
	ox, _ := p.Option(x, 1000)
	p.Op(ox, mill, 4, 0) // 4 machine-days
	y := p.Order(0, 5, 500, 99999)
	oy, _ := p.Option(y, 800)
	p.Op(oy, mill, 3, 0) // own mill
	oyExt, _ := p.Option(y, 1500)
	p.Op(oyExt, mc.NoRes, 0, 4) // external: 4 days, no machine
	plan := p.Solve(20)
	for _, a := range []struct {
		id   uint32
		name string
	}{{x, "X"}, {y, "Y"}} {
		choice := "own mill"
		if plan.Choice[a.id] == int64(oyExt) {
			choice = "external"
		}
		fmt.Printf("C) Order %s: %s, finished on day %.0f, late by %.0f days\n", a.name, choice, plan.Finish[a.id], plan.Lateness(p, a.id))
	}
	fmt.Printf("C) Total cost incl. penalties: %.0f €\n", plan.Objective)
}
