// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package lawvereco

// Capacity planning across multiple orders (assignment + scheduling).
//
// Model:
//   - Resource: machine group with a capacity per day; subtract load already booked via Reserve.
//   - Order: release, due date, lateness penalty (per day), rejection penalty.
//   - Option: delivery alternative of an order (e.g. a Pareto offer) with a cost and
//     a DAG of operations.
//   - Operation: waits for its predecessors, then Delay days, then Units of work on a resource
//     (fluid model: uses the free capacity of each day).
//
// Objective: Σ cost + penalty · lateness (rejected: rejection penalty). NP-hard.
// Solve = multi-start (regret, EDD-greedy, EDD-cheapest, EDD-fastest) + local search.
// SolveExact = full enumeration for small instances.

import (
	"math"
	"slices"
)

// NoRes marks an operation without a resource (pure waiting time / transport).
const NoRes = ^uint32(0)

const eps = 1e-9

// window: swap and relocate moves only consider positions within this distance
// (large-instance speed-up; instances with up to window+1 orders are searched exhaustively).
const window = 10

type pop struct {
	res            uint32
	units, delay   float64
	predLo, predHi uint32
}

type popt struct {
	order      uint32
	cost       float64
	opLo, opHi uint32
}

type porder struct {
	release, deadline, late, reject float64
	options                         []uint32
}

// Plan is the result of a planning run.
type Plan struct {
	Objective float64
	Sequence  []uint32
	Choice    []int64   // chosen option per order, -1 = rejected
	Finish    []float64 // NaN if rejected
	OpStart   []float64
	OpFinish  []float64
	used      []float64
	horizon   int
}

// Rejected is the value in Plan.Choice for "rejected".
const Rejected int64 = -1

// Used returns the units of resource r used on days [from, to).
func (pl *Plan) Used(r, from, to uint32) float64 {
	b := int(r) * pl.horizon
	sum := 0.0
	for d := int(from); d < min(int(to), pl.horizon); d++ {
		sum += pl.used[b+d]
	}
	return sum
}

// Lateness returns the lateness of an order in days.
func (pl *Plan) Lateness(p *Planner, order uint32) float64 {
	f := pl.Finish[order]
	if math.IsNaN(f) {
		return 0
	}
	return math.Max(f-p.orders[order].deadline, 0)
}

// Planner is the planning problem and solver.
type Planner struct {
	horizon int
	cap     []float64
	nres    uint32
	orders  []porder
	opts    []popt
	ops     []pop
	preds   []uint32
}

type scratch struct {
	free          []float64
	log           []undoEntry
	fin           []float64
	evals, budget int64
}

// base is the baseline of the current solution for incremental evaluation: snapshots of the
// free capacity every stride positions and running score sums (prefix[k] = Σ scores before k).
// A move that changes the plan from position p on only re-simulates from the nearest snapshot
// at or before p; the results are bit-identical to a full evaluation.
type base struct {
	stride int
	snaps  []float64
	prefix []float64
}

type undoEntry struct {
	i uint32
	a float64
}

func NewPlanner(horizonDays uint32) *Planner { return &Planner{horizon: int(horizonDays)} }

func (p *Planner) Horizon() uint32 { return uint32(p.horizon) }

// Resource adds a resource with perDay units per day.
func (p *Planner) Resource(perDay float64) uint32 {
	v := math.Max(perDay, 0)
	for i := 0; i < p.horizon; i++ {
		p.cap = append(p.cap, v)
	}
	p.nres++
	return p.nres - 1
}

// Reserve subtracts booked capacity (unitsPerDay on days [from, to)).
func (p *Planner) Reserve(r, from, to uint32, unitsPerDay float64) error {
	if r >= p.nres {
		return ErrOutOfRange
	}
	b := int(r) * p.horizon
	for d := int(from); d < min(int(to), p.horizon); d++ {
		p.cap[b+d] = math.Max(p.cap[b+d]-unitsPerDay, 0)
	}
	return nil
}

// Capacity returns the available capacity of resource r on days [from, to).
func (p *Planner) Capacity(r, from, to uint32) float64 {
	b := int(r) * p.horizon
	sum := 0.0
	for d := int(from); d < min(int(to), p.horizon); d++ {
		sum += p.cap[b+d]
	}
	return sum
}

// Order adds an order.
func (p *Planner) Order(release, deadline, latePerDay, rejectPenalty float64) uint32 {
	p.orders = append(p.orders, porder{release, deadline, latePerDay, rejectPenalty, nil})
	return uint32(len(p.orders) - 1)
}

// Option adds a delivery alternative; its operations must follow immediately.
func (p *Planner) Option(order uint32, cost float64) (uint32, error) {
	if int(order) >= len(p.orders) {
		return 0, ErrOutOfRange
	}
	id := uint32(len(p.opts))
	p.orders[order].options = append(p.orders[order].options, id)
	n := uint32(len(p.ops))
	p.opts = append(p.opts, popt{order, cost, n, n})
	return id, nil
}

// Op adds an operation to the most recently created option. after = predecessors in the same option.
func (p *Planner) Op(option, res uint32, units, delay float64, after ...uint32) (uint32, error) {
	if int(option)+1 != len(p.opts) {
		return 0, ErrMismatch
	}
	if res != NoRes && res >= p.nres {
		return 0, ErrOutOfRange
	}
	id := uint32(len(p.ops))
	lo := p.opts[option].opLo
	for _, x := range after {
		if x < lo || x >= id {
			return 0, ErrMismatch
		}
	}
	pl := uint32(len(p.preds))
	p.preds = append(p.preds, after...)
	p.ops = append(p.ops, pop{res, math.Max(units, 0), math.Max(delay, 0), pl, uint32(len(p.preds))})
	p.opts[option].opHi = id + 1
	return id, nil
}

func (p *Planner) Orders() uint32                   { return uint32(len(p.orders)) }
func (p *Planner) OptionsOf(order uint32) []uint32  { return p.orders[order].options }
func (p *Planner) OptionCost(option uint32) float64 { return p.opts[option].cost }
func (p *Planner) Deadline(order uint32) float64    { return p.orders[order].deadline }

// ───────────────────── Simulation ─────────────────────

func (p *Planner) scratch() *scratch {
	return &scratch{free: slices.Clone(p.cap), budget: math.MaxInt64}
}

func (p *Planner) reset(s *scratch) {
	copy(s.free, p.cap)
	s.log = s.log[:0]
}

func (p *Planner) consume(s *scratch, r uint32, t, units float64) (float64, bool) {
	if units <= eps {
		return t, true
	}
	b := int(r) * p.horizon
	rem := units
	d := int(math.Floor(t))
	for d < p.horizon {
		frac := math.Min(float64(d)+1-t, 1)
		avail := math.Min(s.free[b+d], p.cap[b+d]*frac)
		if avail > eps {
			i := uint32(b + d)
			if rem <= avail+eps {
				s.free[b+d] -= rem
				s.log = append(s.log, undoEntry{i, rem})
				return t + frac*math.Min(rem/avail, 1), true
			}
			s.free[b+d] -= avail
			s.log = append(s.log, undoEntry{i, avail})
			rem -= avail
		}
		d++
		t = float64(d)
	}
	return 0, false
}

func undo(s *scratch, mark int) {
	for len(s.log) > mark {
		e := s.log[len(s.log)-1]
		s.log = s.log[:len(s.log)-1]
		s.free[e.i] += e.a
	}
}

func (p *Planner) run(s *scratch, opt uint32, st, fi []float64) (float64, bool) {
	o := p.opts[opt]
	release := p.orders[o.order].release
	s.fin = s.fin[:0]
	end := release
	for k := o.opLo; k < o.opHi; k++ {
		op := p.ops[k]
		ready := release
		for _, x := range p.preds[op.predLo:op.predHi] {
			ready = math.Max(ready, s.fin[x-o.opLo])
		}
		start := ready + op.delay
		f := start
		if op.res != NoRes {
			var ok bool
			if f, ok = p.consume(s, op.res, start, op.units); !ok {
				return 0, false
			}
		}
		if st != nil {
			st[k], fi[k] = start, f
		}
		s.fin = append(s.fin, f)
		end = math.Max(end, f)
	}
	return end, true
}

func (p *Planner) score(order uint32, opt int64, finish float64, ok bool) float64 {
	o := &p.orders[order]
	if opt < 0 || !ok {
		return o.reject
	}
	return p.opts[opt].cost + o.late*math.Max(finish-o.deadline, 0)
}

// Evaluate evaluates an assignment (sequence + option per order, -1 = reject).
func (p *Planner) Evaluate(sequence []uint32, choice []int64) *Plan {
	n := len(p.orders)
	s := p.scratch()
	pl := &Plan{
		Sequence: slices.Clone(sequence), Choice: slices.Clone(choice),
		Finish: nanSlice(n), OpStart: nanSlice(len(p.ops)), OpFinish: nanSlice(len(p.ops)), horizon: p.horizon,
	}
	for _, o := range sequence {
		c := choice[o]
		mark := len(s.log)
		f, ok := 0.0, false
		if c >= 0 {
			f, ok = p.run(s, uint32(c), pl.OpStart, pl.OpFinish)
		}
		if !ok {
			undo(s, mark)
			if c >= 0 {
				x := p.opts[c]
				for k := x.opLo; k < x.opHi; k++ {
					pl.OpStart[k], pl.OpFinish[k] = math.NaN(), math.NaN()
				}
			}
			pl.Choice[o] = Rejected
		} else {
			pl.Finish[o] = f
		}
		pl.Objective += p.score(o, pl.Choice[o], f, ok)
	}
	pl.used = make([]float64, len(p.cap))
	for i := range p.cap {
		pl.used[i] = p.cap[i] - s.free[i]
	}
	return pl
}

func nanSlice(n int) []float64 {
	v := make([]float64, n)
	for i := range v {
		v[i] = math.NaN()
	}
	return v
}

// orderScore schedules one order on top of the current state and returns its score.
func (p *Planner) orderScore(s *scratch, o uint32, choice []int64) float64 {
	c := choice[o]
	mark := len(s.log)
	f, ok := 0.0, false
	if c >= 0 {
		f, ok = p.run(s, uint32(c), nil, nil)
	}
	if !ok {
		undo(s, mark)
	}
	return p.score(o, c, f, ok)
}

func (p *Planner) objective(s *scratch, sequence []uint32, choice []int64) float64 {
	p.reset(s)
	sum := 0.0
	for _, o := range sequence {
		sum += p.orderScore(s, o, choice)
	}
	return sum
}

// rebuild simulates the full solution and records snapshots and prefix sums.
func (p *Planner) rebuild(s *scratch, seq []uint32, choice []int64, b *base) float64 {
	p.reset(s)
	b.snaps = b.snaps[:0]
	b.prefix = b.prefix[:0]
	acc := 0.0
	for k, o := range seq {
		if k%b.stride == 0 {
			b.snaps = append(b.snaps, s.free...)
		}
		b.prefix = append(b.prefix, acc)
		acc += p.orderScore(s, o, choice)
	}
	b.prefix = append(b.prefix, acc)
	return acc
}

// evalFrom returns the objective of trial, which agrees with the baseline before position pos.
func (p *Planner) evalFrom(s *scratch, trial []uint32, choice []int64, pos int, b *base) float64 {
	s.evals++
	k0 := pos / b.stride * b.stride
	n := len(p.cap)
	si := k0 / b.stride
	copy(s.free, b.snaps[si*n:(si+1)*n])
	s.log = s.log[:0]
	acc := b.prefix[k0]
	for _, o := range trial[k0:] {
		acc += p.orderScore(s, o, choice)
	}
	return acc
}

// ───────────────────── Solver ─────────────────────

type rule int

const (
	ruleGreedy rule = iota
	ruleCheapest
	ruleFastest
)

// Solve: four starting solutions, each improved by local search (max. maxRounds rounds); the best one wins.
func (p *Planner) Solve(maxRounds int) *Plan {
	return p.SolveWithBudget(maxRounds, math.MaxInt64)
}

// SolveWithBudget is like Solve but stops improving once maxEvaluations trial plans have been
// evaluated (summed over all four starts). It bounds the running time on large instances;
// the result is always a valid plan.
func (p *Planner) SolveWithBudget(maxRounds int, maxEvaluations int64) *Plan {
	s := p.scratch()
	s.budget = maxEvaluations
	type start struct {
		seq    []uint32
		choice []int64
	}
	var starts []start
	seq, ch := p.constructRegret(s)
	starts = append(starts, start{seq, ch})
	for _, r := range []rule{ruleGreedy, ruleCheapest, ruleFastest} {
		seq, ch := p.constructEDD(s, r)
		starts = append(starts, start{seq, ch})
	}
	bestV := math.Inf(1)
	var best start
	for _, st := range starts {
		v := p.localSearch(s, st.seq, st.choice, maxRounds)
		if v < bestV-eps {
			bestV, best = v, st
		}
	}
	return p.Evaluate(best.seq, best.choice)
}

func (p *Planner) bestTwo(s *scratch, o uint32) (float64, float64, int64) {
	b1, b2, bo := p.orders[o].reject, math.Inf(1), Rejected
	for _, x := range p.orders[o].options {
		mark := len(s.log)
		f, ok := p.run(s, x, nil, nil)
		undo(s, mark)
		sc := p.score(o, int64(x), f, ok)
		if sc < b1-eps {
			b2, b1, bo = b1, sc, int64(x)
		} else if sc < b2 {
			b2 = sc
		}
	}
	return b1, b2, bo
}

func (p *Planner) commit(s *scratch, x int64) int64 {
	if x < 0 {
		return Rejected
	}
	mark := len(s.log)
	if _, ok := p.run(s, uint32(x), nil, nil); !ok {
		undo(s, mark)
		return Rejected
	}
	return x
}

func (p *Planner) constructRegret(s *scratch) ([]uint32, []int64) {
	n := len(p.orders)
	p.reset(s)
	choice := make([]int64, n)
	for i := range choice {
		choice[i] = Rejected
	}
	var seq []uint32
	open := make([]uint32, n)
	for i := range open {
		open[i] = uint32(i)
	}
	for len(open) > 0 {
		pi, po, pr := 0, Rejected, math.Inf(-1)
		for i, o := range open {
			b1, b2, bo := p.bestTwo(s, o)
			regret := b2 - b1
			if regret > pr+eps || (math.Abs(regret-pr) <= eps && p.Deadline(o) < p.Deadline(open[pi])) {
				pi, po, pr = i, bo, regret
			}
		}
		o := open[pi]
		open = slices.Delete(open, pi, pi+1)
		choice[o] = p.commit(s, po)
		seq = append(seq, o)
	}
	return seq, choice
}

func (p *Planner) constructEDD(s *scratch, r rule) ([]uint32, []int64) {
	n := len(p.orders)
	seq := make([]uint32, n)
	for i := range seq {
		seq[i] = uint32(i)
	}
	slices.SortStableFunc(seq, func(a, b uint32) int {
		da, db := p.Deadline(a), p.Deadline(b)
		switch {
		case da < db:
			return -1
		case da > db:
			return 1
		}
		return 0
	})
	choice := make([]int64, n)
	p.reset(s)
	for _, o := range seq {
		opts := p.orders[o].options
		x := Rejected
		switch r {
		case ruleGreedy:
			_, _, x = p.bestTwo(s, o)
		case ruleCheapest:
			for _, y := range opts {
				if x < 0 || p.OptionCost(y) < p.OptionCost(uint32(x)) {
					x = int64(y)
				}
			}
		case ruleFastest:
			alone := p.scratch()
			bf := math.Inf(1)
			for _, y := range opts {
				f, ok := p.run(alone, y, nil, nil)
				undo(alone, 0)
				if !ok {
					f = math.Inf(1)
				}
				if x < 0 || f < bf {
					bf, x = f, int64(y)
				}
			}
		}
		choice[o] = p.commit(s, x)
	}
	return seq, choice
}

// localSearch: first simple moves (switch option, swap two orders) until no improvement,
// then the compound move (relocate the order AND switch its option). Trial plans are
// evaluated incrementally.
func (p *Planner) localSearch(s *scratch, seq []uint32, choice []int64, maxRounds int) float64 {
	n := len(p.orders)
	b := &base{stride: max(n/16, 1)}
	best := p.rebuild(s, seq, choice, b)
	for round := 0; round < maxRounds; round++ {
		if s.evals >= s.budget {
			break
		}
		if p.simpleMoves(s, seq, choice, &best, b) {
			continue
		}
		if !p.compoundMoves(s, seq, choice, &best, b) {
			break
		}
	}
	return best
}

func (p *Planner) simpleMoves(s *scratch, seq []uint32, choice []int64, best *float64, b *base) bool {
	n := len(p.orders)
	improved := false
	pos := make([]int, n)
	for o := 0; o < n; o++ {
		for k, x := range seq {
			pos[x] = k
		}
		for k := 0; k <= len(p.orders[o].options); k++ {
			if s.evals >= s.budget {
				return improved
			}
			c := Rejected
			if k > 0 {
				c = int64(p.orders[o].options[k-1])
			}
			if c == choice[o] {
				continue
			}
			old := choice[o]
			choice[o] = c
			if v := p.evalFrom(s, seq, choice, pos[o], b); v < *best-eps {
				*best, improved = p.rebuild(s, seq, choice, b), true
			} else {
				choice[o] = old
			}
		}
	}
	for i := 0; i < n; i++ {
		for j := i + 1; j < min(n, i+1+window); j++ {
			if s.evals >= s.budget {
				return improved
			}
			seq[i], seq[j] = seq[j], seq[i]
			if v := p.evalFrom(s, seq, choice, i, b); v < *best-eps {
				*best, improved = p.rebuild(s, seq, choice, b), true
			} else {
				seq[i], seq[j] = seq[j], seq[i]
			}
		}
	}
	return improved
}

func (p *Planner) compoundMoves(s *scratch, seq []uint32, choice []int64, best *float64, b *base) bool {
	n := len(p.orders)
	improved := false
	trial := make([]uint32, 0, n)
	for o := uint32(0); o < uint32(n); o++ {
		pos := slices.Index(seq, o)
	order:
		for k := 0; k <= len(p.orders[o].options); k++ {
			c := Rejected
			if k > 0 {
				c = int64(p.orders[o].options[k-1])
			}
			for np := max(pos-window, 0); np < min(n, pos+window+1); np++ {
				if s.evals >= s.budget {
					return improved
				}
				if c == choice[o] && np == pos {
					continue
				}
				trial = trial[:0]
				for _, x := range seq {
					if x != o {
						trial = append(trial, x)
					}
				}
				trial = slices.Insert(trial, np, o)
				old := choice[o]
				choice[o] = c
				if v := p.evalFrom(s, trial, choice, min(pos, np), b); v < *best-eps {
					copy(seq, trial)
					*best, improved = p.rebuild(s, seq, choice, b), true
					break order
				}
				choice[o] = old
			}
		}
	}
	return improved
}

// SolveExact: full enumeration (sequences × options incl. rejection); ErrTooLarge above limit.
func (p *Planner) SolveExact(limit uint64) (*Plan, error) {
	n := len(p.orders)
	total := uint64(1)
	for i := 2; i <= n; i++ {
		total *= uint64(i)
	}
	for _, o := range p.orders {
		k := uint64(len(o.options) + 1)
		if total > limit/k {
			return nil, ErrTooLarge
		}
		total *= k
	}
	if total > limit {
		return nil, ErrTooLarge
	}
	s := p.scratch()
	seq := make([]uint32, n)
	idx := make([]int, n)
	choice := make([]int64, n)
	bestV := math.Inf(1)
	var bestSeq []uint32
	var bestCh []int64
	for {
		for o := 0; o < n; o++ {
			choice[o] = Rejected
			if idx[o] > 0 {
				choice[o] = int64(p.orders[o].options[idx[o]-1])
			}
		}
		for i := range seq {
			seq[i] = uint32(i)
		}
		for {
			if v := p.objective(s, seq, choice); v < bestV-eps {
				bestV, bestSeq, bestCh = v, slices.Clone(seq), slices.Clone(choice)
			}
			if !nextPermutation(seq) {
				break
			}
		}
		d := 0
		for {
			if d == n {
				return p.Evaluate(bestSeq, bestCh), nil
			}
			idx[d]++
			if idx[d] <= len(p.orders[d].options) {
				break
			}
			idx[d] = 0
			d++
		}
	}
}

func nextPermutation(v []uint32) bool {
	i := len(v) - 1
	for i > 0 && v[i-1] >= v[i] {
		i--
	}
	if i <= 0 {
		return false
	}
	j := len(v) - 1
	for v[j] <= v[i-1] {
		j--
	}
	v[i-1], v[j] = v[j], v[i-1]
	slices.Reverse(v[i:])
	return true
}
