// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Stress test for the capacity planner on random instances (part of the conformance suite).
// Run: go run ./examples/stress
package main

import (
	"fmt"

	lc "github.com/NickDinges/lawvereco/go"
)

// lcg is a linear congruential generator, identical in all five languages.
type lcg struct{ s uint64 }

func (g *lcg) next(m uint64) uint64 {
	g.s = (g.s*1103515245 + 12345) % 2147483648
	return g.s % m
}

func instance(n int, rng *lcg) *lc.Planner {
	p := lc.NewPlanner(200)
	res := make([]uint32, 12)
	for i := range res {
		res[i] = p.Resource(0.5 + float64(i%3)*0.25)
	}
	for o := 0; o < n; o++ {
		ord := p.Order(0, 8+float64(o%10), 100+float64(rng.next(900)), 1e6)
		for k := 0; k < 6; k++ {
			opt, _ := p.Option(ord, 1000+float64(rng.next(5000)))
			var prev []uint32
			for j := 0; j < 3; j++ {
				r := res[rng.next(12)]
				units := 1 + float64(rng.next(30))/10
				delay := float64(rng.next(3))
				id, _ := p.Op(opt, r, units, delay, prev...)
				prev = []uint32{id}
			}
			p.Op(opt, lc.NoRes, 0, 1, prev...)
		}
	}
	return p
}

func main() {
	rng := &lcg{42}
	for _, n := range []int{8, 16, 24} {
		p := instance(n, rng)
		plan := p.Solve(50)
		late, rejected := 0.0, 0
		for o := 0; o < n; o++ {
			late += plan.Lateness(p, uint32(o))
			if plan.Choice[o] == lc.Rejected {
				rejected++
			}
		}
		fmt.Printf("orders %2d: objective %.4f, total lateness %.4f, rejected %d\n", n, plan.Objective, late, rejected)
	}
}
