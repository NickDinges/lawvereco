// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Example: bike frame assembly (pilot scenario). All partners, prices and times are FICTITIOUS.
//
// Bill of materials (20 assemblies): tube 20× (CFRP or Al), dropout 40× (Al), bonding jig 1×
// → assembly at an ISO 9001 partner → shipped to the customer.
//
// Pipeline: 1 find candidates, 2 availability (cache), 3 hand-overs, 4 zones,
// 5 pricing (set-up costs), 6 combining (combined-shipping bundling),
// 7 capacity planning across multiple orders.
//
// Run: go run ./examples/bike
package main

import (
	"fmt"
	"math"
	"sort"
	"strings"

	mc "github.com/NickDinges/lawvereco/go"
)

const (
	RAW, MACHINED, FINISHED, INSPECTED = 0, 1, 2, 3
	EU, NATO                           = 1, 2
	MARKET, CUSTOMER                   = 0, 8
	TUBE, DROPOUT, JIG                 = 0, 1, 2
)

type Partner struct {
	Name, Country string
	Zone          uint8
	ISO9001, NDA  bool
	Load          float64 // utilisation from the availability cache
}

var partners = []Partner{
	{"Material market", "--", EU | NATO, true, true, 0},
	{"Alpha Milling", "DE", EU | NATO, true, true, 0.5},
	{"Beta Composites", "DE", EU | NATO, true, true, 0.3},
	{"Gamma Machining", "PL", EU | NATO, true, true, 0.3},
	{"Delta Finishing", "DE", EU | NATO, true, true, 0.4},
	{"Epsilon Precision", "CH", 0, true, true, 0.2},
	{"Zeta Print", "DE", EU | NATO, false, true, 0.3},
	{"Eta Works", "DE", EU | NATO, true, false, 0.1},
	{"Customer (pilot)", "DE", EU | NATO, true, true, 0},
}

type Part struct {
	Name            string
	PerAssembly     float64 // pieces per assembly (0 = one piece once)
	Target          uint32
	ISO9001, EUOnly bool
}

var parts = []Part{
	{"Tube", 1, INSPECTED, true, true},
	{"Dropout", 2, INSPECTED, true, true},
	{"Bonding jig", 0, MACHINED, false, false},
}

type Kind int

const (
	Material Kind = iota
	Process
	Transport
)

type Step struct {
	Kind                      Kind
	Name                      string
	A, B, From, To, Parts     uint32
	Unit, Setup, Days, P, Cap float64
}

func bit(i int) uint32 { return 1 << i }

// leg: transport between two locations (days, € per shipment, reliability)
func leg(a, b uint32) (float64, float64, float64) {
	la, lb := partners[a].Country, partners[b].Country
	switch {
	case a == b:
		return 0, 0, 1
	case la == "CH" || lb == "CH":
		return 3, 320, 0.98
	case la == lb || la == "--":
		return 1, 120, 0.995
	}
	return 2, 220, 0.99
}

func steps() []Step {
	var v []Step
	inf := math.Inf(1)
	mat := func(at uint32, name string, ps uint32, unit float64) {
		v = append(v, Step{Material, "Material " + name, MARKET, at, RAW, RAW, ps, unit, 0, 2, 0.995, inf})
	}
	mat(1, "Al 7075", bit(TUBE)|bit(DROPOUT), 25)
	mat(3, "Al 7075", bit(TUBE)|bit(DROPOUT)|bit(JIG), 25)
	mat(5, "Al 7075", bit(TUBE)|bit(DROPOUT), 25)
	mat(2, "CFRP prepreg", bit(TUBE), 60)
	mat(6, "PA12 powder", bit(JIG), 30)
	pr := func(at uint32, name string, from, to, ps uint32, unit, setup, days, p, cap float64) {
		v = append(v, Step{Process, name, at, at, from, to, ps, unit, setup, days, p, cap})
	}
	pr(1, "Milling Al tube", RAW, MACHINED, bit(TUBE), 85, 600, 3, 0.97, 40)
	pr(3, "Milling Al tube", RAW, MACHINED, bit(TUBE), 60, 400, 4, 0.95, 30)
	pr(5, "Milling Al tube", RAW, MACHINED, bit(TUBE), 70, 500, 2, 0.99, 60)
	pr(2, "Laminating CFRP tube", RAW, FINISHED, bit(TUBE), 140, 900, 3, 0.995, 40)
	pr(1, "Milling dropout", RAW, MACHINED, bit(DROPOUT), 22, 350, 2, 0.98, 120)
	pr(3, "Milling dropout", RAW, MACHINED, bit(DROPOUT), 15, 300, 3, 0.96, 80)
	pr(5, "Milling dropout", RAW, MACHINED, bit(DROPOUT), 18, 250, 1, 0.99, 200)
	hb := bit(TUBE) | bit(DROPOUT)
	pr(3, "Anodising", MACHINED, FINISHED, hb, 12, 150, 2, 0.99, 200)
	pr(4, "Anodising", MACHINED, FINISHED, hb, 15, 120, 1, 0.995, 300)
	pr(4, "Inspection (CT + dimensional)", FINISHED, INSPECTED, hb, 8, 200, 1, 0.99, 500)
	pr(5, "Inspection (CT + dimensional)", FINISHED, INSPECTED, hb, 6, 150, 1, 0.995, 500)
	pr(6, "Inspection (visual)", FINISHED, INSPECTED, hb, 4, 80, 1, 0.98, 500)
	pr(7, "Inspection (CT + dimensional)", FINISHED, INSPECTED, hb, 5, 100, 1, 0.99, 500)
	pr(6, "Printing jig (3D)", RAW, MACHINED, bit(JIG), 240, 50, 1, 0.99, 10)
	pr(3, "Milling jig", RAW, MACHINED, bit(JIG), 400, 200, 4, 0.99, 5)
	for _, s := range []uint32{MACHINED, FINISHED, INSPECTED} {
		for a := uint32(1); a < CUSTOMER; a++ {
			for b := uint32(1); b < CUSTOMER; b++ {
				if a == b {
					continue
				}
				d, e, p := leg(a, b)
				v = append(v, Step{Transport, "Shipping", a, b, s, s, ^uint32(0), e, 0, d, p, inf})
			}
		}
	}
	return v
}

func qty(pi int, assemblies float64) float64 {
	if parts[pi].PerAssembly > 0 {
		return parts[pi].PerAssembly * assemblies
	}
	return 1
}

// Step 2: convert availability from the cache into metrics
func kpi(s *Step, q, assemblies float64) mc.Kpi {
	switch s.Kind {
	case Material:
		return mc.Kpi{Days: s.Days, EUR: s.Unit * q, POk: s.P, Cap: s.Cap}
	case Transport:
		return mc.Kpi{Days: s.Days, EUR: s.Unit, POk: s.P, Cap: s.Cap}
	}
	load := partners[s.A].Load
	queue := 10 * load * load * load
	prod := 7 * q / s.Cap
	return mc.Kpi{Days: s.Days + prod + queue, EUR: s.Unit * q, POk: s.P * (1 - 0.15*load*load), Cap: s.Cap / (q / assemblies)}
}

// Steps 3 + 4: constraints. 0 = ok, otherwise the reason.
const (
	OK = iota
	Capability
	Certificate
	Handover
	Zone
)

func check(s *Step, pi int) int {
	part := &parts[pi]
	if s.Parts&bit(pi) == 0 {
		return Capability
	}
	pa, pb := &partners[s.A], &partners[s.B]
	if part.EUOnly && (pa.Zone&EU == 0 || pb.Zone&EU == 0) { // EU-only sourcing rule
		return Zone
	}
	if s.Kind == Process && part.ISO9001 && !pa.ISO9001 {
		return Certificate
	}
	if s.Kind == Transport && s.A != s.B && !(pa.NDA && pb.NDA) {
		return Handover
	}
	return OK
}

func buildNet[M mc.Metric[M]](states *mc.Category, st []Step, f func(*Step) M) *mc.Network[M] {
	b := mc.NewNetworkBuilder[M](states, uint32(len(partners)))
	for i := range st {
		s := &st[i]
		var err error
		if s.Kind == Process {
			err = b.Step(s.From, s.To, s.A, f(s), uint32(i))
		} else {
			err = b.Transport(s.From, s.A, s.B, f(s), uint32(i))
		}
		if err != nil {
			panic(err)
		}
	}
	return b.Build()
}

type Priced struct {
	Value mc.Kpi
	Steps []uint32
}

// Offer: result of steps 1–6.
type Offer struct {
	Value mc.Kpi
	Site  uint32
	Parts []*Priced
}

func savings(st []Step, pick []*Priced) float64 {
	var legs [][2]uint32
	for _, c := range pick {
		for _, t := range c.Steps {
			if st[t].Kind == Transport {
				legs = append(legs, [2]uint32{st[t].A, st[t].B})
			}
		}
	}
	sort.Slice(legs, func(i, j int) bool {
		return legs[i][0] < legs[j][0] || (legs[i][0] == legs[j][0] && legs[i][1] < legs[j][1])
	})
	sum := 0.0
	for i := 1; i < len(legs); i++ {
		if legs[i] == legs[i-1] {
			_, e, _ := leg(legs[i][0], legs[i][1])
			sum += e
		}
	}
	return sum
}

var assemblySites = []uint32{1, 4, 7}

const assemblyCap = 50.0 // assemblies per week

func assemblyKpi(assemblies float64) mc.Kpi {
	return mc.Kpi{Days: 2 + 7*assemblies/assemblyCap, EUR: 30*assemblies + 300, POk: 0.99, Cap: assemblyCap}
}

// offers runs steps 1–6 for the given number of assemblies; Pareto front sorted by days.
func offers(states *mc.Category, st []Step, assemblies float64, log bool) []Offer {
	fronts := make([][][]Priced, len(parts)) // [part][assembly site]
	labels := 0
	for pi := range parts {
		part := &parts[pi]
		q := qty(pi, assemblies)
		net := buildNet(states, st, func(s *Step) mc.Kpi { return kpi(s, q, assemblies) })
		fr := mc.ParetoSearch(net, []mc.Source[mc.Kpi]{{Node: net.Node(RAW, MARKET), Value: mc.KpiUnit()}},
			func(e *mc.Edge[mc.Kpi]) bool { return check(&st[e.Tag], pi) == OK }, 64)
		labels += fr.LabelsCreated()
		for _, m := range assemblySites {
			var priced []mc.Item[mc.Kpi, []uint32]
			for _, c := range fr.At(net.Node(part.Target, m)) {
				v := c.Value
				tags := make([]uint32, len(c.Path))
				for i, e := range c.Path {
					tags[i] = net.Edges()[e].Tag
					v = v.Seq(mc.KpiCost(st[tags[i]].Setup)) // set-up costs
				}
				priced, _ = mc.ParetoInsert(priced, v, tags)
			}
			ps := make([]Priced, len(priced))
			for i, x := range priced {
				ps[i] = Priced{x.Value, x.Item}
			}
			fronts[pi] = append(fronts[pi], ps)
		}
	}
	if log {
		fmt.Printf("\nSearch: %d labels created\n", labels)
		q := qty(TUBE, assemblies)
		net := buildNet(states, st, func(s *Step) mc.Tropical { return mc.Tropical(kpi(s, q, assemblies).Days) })
		fr := mc.ParetoSearch(net, []mc.Source[mc.Tropical]{{Node: net.Node(RAW, MARKET), Value: 0}},
			func(e *mc.Edge[mc.Tropical]) bool { return check(&st[e.Tag], TUBE) == OK }, 64)
		t := fr.At(net.Node(INSPECTED, 4))
		minD := math.Inf(1)
		for _, c := range fronts[TUBE][1] {
			minD = math.Min(minD, c.Value.Days)
		}
		fmt.Printf("Tube → Delta Finishing: shortest path (Tropical) = %.1f days, 1 solution; Kpi Pareto front = %d solutions, fastest %.1f days\n",
			float64(t[0].Value), len(fronts[TUBE][1]), minD)
	}

	var front []mc.Item[mc.Kpi, Offer]
	for mi, m := range assemblySites {
		pm := &partners[m]
		if !pm.ISO9001 || !pm.NDA {
			if log {
				fmt.Printf("Assembly site %-18s rejected (ISO 9001/NDA missing)\n", pm.Name)
			}
			continue
		}
		opts := make([][]Priced, len(parts))
		for pi := range parts {
			opts[pi] = fronts[pi][mi]
		}
		d, e, p := leg(m, CUSTOMER)
		shipping := mc.Kpi{Days: d, EUR: e, POk: p, Cap: math.Inf(1)}
		res, err := mc.Combine(opts, 1_000_000, func(pick []*Priced) (mc.Kpi, bool) {
			v := pick[0].Value
			for _, c := range pick[1:] {
				v = v.Par(c.Value)
			}
			return v.Seq(mc.KpiCost(-savings(st, pick))).Seq(assemblyKpi(assemblies)).Seq(shipping), true
		})
		if err != nil {
			panic(err)
		}
		for _, r := range res {
			ps := make([]*Priced, len(parts))
			for pi, ci := range r.Item {
				ps[pi] = &opts[pi][ci]
			}
			front, _ = mc.ParetoInsert(front, r.Value, Offer{r.Value, m, ps})
		}
	}
	out := make([]Offer, len(front))
	for i, g := range front {
		out[i] = g.Item
	}
	sort.SliceStable(out, func(i, j int) bool { return out[i].Value.Days < out[j].Value.Days })
	return out
}

func describe(st []Step, c *Priced) string {
	var ps []string
	for _, t := range c.Steps {
		if st[t].Kind == Process {
			ps = append(ps, st[t].Name+" @ "+partners[st[t].A].Name)
		}
	}
	return strings.Join(ps, " → ")
}

func brief(st []Step, c *Priced) string {
	for _, t := range c.Steps {
		if s := st[t]; s.Kind == Process {
			mat := "Al"
			if strings.Contains(s.Name, "CFRP") {
				mat = "CFRP"
			}
			return mat + " @ " + partners[s.A].Name
		}
	}
	return ""
}

func fmtK(k mc.Kpi) string {
	return fmt.Sprintf("%5.1f days | %6.0f € | reliability %4.1f %% | bottleneck %3.0f asm/week", k.Days, k.EUR, 100*k.POk, k.Cap)
}

// ── Step 7: capacity planning ──

type Order struct {
	Name                     string
	Assemblies, Due, Penalty float64
}

var orders = []Order{
	{"A1 Pilot batch", 20, 26, 800},
	{"A2 City bikes", 30, 30, 500},
	{"A3 Rush order", 10, 20, 2000},
	{"A4 Series", 40, 42, 300},
	{"A5 Spare parts", 15, 28, 600},
}

const (
	rejectPenalty = 100_000.0
	horizon       = 120
)

type resKey struct {
	partner uint32
	family  string
}

type Resources struct {
	ids   map[resKey]uint32
	names []string
}

func family(name string) string { return strings.SplitN(name, " ", 2)[0] }

func resources(p *mc.Planner, st []Step) *Resources {
	r := &Resources{ids: map[resKey]uint32{}}
	var keys []resKey
	for _, s := range st {
		if s.Kind == Process {
			keys = append(keys, resKey{s.A, family(s.Name)})
		}
	}
	for _, m := range assemblySites {
		keys = append(keys, resKey{m, "Assembly"})
	}
	for _, k := range keys {
		if _, ok := r.ids[k]; !ok {
			r.ids[k] = p.Resource(1 - partners[k.partner].Load)
			r.names = append(r.names, partners[k.partner].Name+" / "+k.family)
		}
	}
	return r
}

// asOption translates an offer into a planning option (DAG of operations).
func asOption(p *mc.Planner, res *Resources, st []Step, order uint32, assemblies float64, a *Offer) {
	opt, _ := p.Option(order, a.Value.EUR)
	must := func(id uint32, err error) uint32 {
		if err != nil {
			panic(err)
		}
		return id
	}
	var ends []uint32
	for pi, c := range a.Parts {
		q := qty(pi, assemblies)
		delay := 0.0
		var prev []uint32
		for _, t := range c.Steps {
			s := &st[t]
			switch s.Kind {
			case Material, Transport:
				delay += s.Days
			case Process:
				r := res.ids[resKey{s.A, family(s.Name)}]
				prev = []uint32{must(p.Op(opt, r, 7*q/s.Cap, delay+s.Days, prev...))}
				delay = 0
			}
		}
		if delay > 0 {
			ends = append(ends, must(p.Op(opt, mc.NoRes, 0, delay, prev...)))
		} else {
			ends = append(ends, prev[0])
		}
	}
	m := must(p.Op(opt, res.ids[resKey{a.Site, "Assembly"}], 7*assemblies/assemblyCap, 2, ends...))
	d, _, _ := leg(a.Site, CUSTOMER)
	must(p.Op(opt, mc.NoRes, 0, d, m))
}

func report(title string, p *mc.Planner, plan *mc.Plan, catalog [][]Offer, st []Step) {
	fmt.Printf("\n%s\n", title)
	fmt.Println("  Order                Asm    Due  | Tube                    | Assembly site     | finish   late       cost")
	cost, lateness, penalty := 0.0, 0.0, 0.0
	for o, a := range orders {
		x := plan.Choice[o]
		if x == mc.Rejected {
			fmt.Printf("  %-20s %3.0f %6.0f  | rejected\n", a.Name, a.Assemblies, a.Due)
			continue
		}
		k := 0
		for i, y := range p.OptionsOf(uint32(o)) {
			if int64(y) == x {
				k = i
			}
		}
		offs := &catalog[o][k]
		late := plan.Lateness(p, uint32(o))
		c := p.OptionCost(uint32(x))
		cost += c
		lateness += late
		penalty += late * a.Penalty
		fmt.Printf("  %-20s %3.0f %6.0f  | %-23s | %-17s | %5.1f %6.1f d %9.0f €\n",
			a.Name, a.Assemblies, a.Due, brief(st, offs.Parts[TUBE]), partners[offs.Site].Name, plan.Finish[o], late, c)
	}
	fmt.Printf("  Total: cost %.0f €, lateness %.1f days, penalties %.0f €, objective %.0f €\n", cost, lateness, penalty, plan.Objective)
}

func main() {
	states := mc.Chain(4) // raw → machined → surface-finished → inspected
	if err := states.Verify(); err != nil {
		panic(err)
	}
	st := steps()

	probe := mc.NewNetworkBuilder[mc.Kpi](states, 1)
	fmt.Printf("Type check 'anodising after inspection' (inspected → surface-finished): %v\n\n", probe.Step(INSPECTED, FINISHED, 0, mc.KpiUnit(), 0))

	fmt.Println("== Constraints (steps 3 + 4) ==")
	for pi, p := range parts {
		var c [5]int
		for i := range st {
			c[check(&st[i], pi)]++
		}
		fmt.Printf("%-17s excluded: %3d capability, %3d certificate, %3d hand-over (NDA), %3d zone\n",
			p.Name, c[Capability], c[Certificate], c[Handover], c[Zone])
	}

	// One order: steps 1–6
	assemblies := 20.0
	front := offers(states, st, assemblies, true)
	fmt.Printf("\n== Pareto front: %d offers for %.0f bike frames ==\n", len(front), assemblies)
	fmt.Println(" #  Days      EUR  Rel.  | Tube                    | Dropout                 | Assembly site")
	for i, a := range front {
		v := a.Value
		fmt.Printf("%2d %5.1f %8.0f %4.1f%% | %-23s | %-23s | %s\n", i+1, v.Days, v.EUR, 100*v.POk,
			brief(st, a.Parts[TUBE]), brief(st, a.Parts[DROPOUT]), partners[a.Site].Name)
	}
	best := func(key func(mc.Kpi) float64) int {
		b := 0
		for i := range front {
			if key(front[i].Value) < key(front[b].Value) {
				b = i
			}
		}
		return b
	}
	for _, x := range []struct {
		t string
		i int
	}{
		{"Fastest", best(func(k mc.Kpi) float64 { return k.Days })},
		{"Cheapest", best(func(k mc.Kpi) float64 { return k.EUR })},
		{"Most reliable", best(func(k mc.Kpi) float64 { return -k.POk })},
	} {
		a := &front[x.i]
		fmt.Printf("\n%s (No. %d): %s\n", x.t, x.i+1, fmtK(a.Value))
		for pi, c := range a.Parts {
			fmt.Printf("  %-17s %s\n", parts[pi].Name, describe(st, c))
		}
		fmt.Printf("  %-17s Bonding @ %s → shipped to %s\n", "Assembly", partners[a.Site].Name, partners[CUSTOMER].Name)
		if e := savings(st, a.Parts); e > 0 {
			fmt.Printf("  %-17s %.0f € saved by combined shipping\n", "Bundling", e)
		}
	}

	// Step 7: several orders compete for the same capacities
	fmt.Printf("\n\n== Step 7: capacity planning across %d orders ==\n", len(orders))
	p := mc.NewPlanner(horizon)
	res := resources(p, st)
	autoclave := res.ids[resKey{2, "Laminating"}] // availability cache: maintenance
	p.Reserve(autoclave, 3, 10, 1)
	fmt.Printf("%d machine groups, maintenance: %s blocked on days 3–10\n", len(res.names), res.names[autoclave])

	var catalog [][]Offer
	for _, a := range orders {
		o := p.Order(0, a.Due, a.Penalty, rejectPenalty)
		offs := offers(states, st, a.Assemblies, false)
		for i := range offs {
			asOption(p, res, st, o, a.Assemblies, &offs[i])
		}
		fmt.Printf("  %-20s %3.0f asm, due day %2.0f, %4.0f €/day late: %d offers\n", a.Name, a.Assemblies, a.Due, a.Penalty, len(offs))
		catalog = append(catalog, offs)
	}

	seq := make([]uint32, len(orders))
	for i := range seq {
		seq[i] = uint32(i)
	}
	sort.SliceStable(seq, func(i, j int) bool { return orders[seq[i]].Due < orders[seq[j]].Due })
	naiveChoice := make([]int64, len(orders))
	for o := range naiveChoice {
		naiveChoice[o] = int64(p.OptionsOf(uint32(o))[0])
	}
	naive := p.Evaluate(seq, naiveChoice)
	report("Naive (every order picks its fastest offer as if it were alone):", p, naive, catalog, st)

	plan := p.Solve(50)
	report("Planned (multi-start heuristic + local search, shared capacities):", p, plan, catalog, st)
	fmt.Printf("  Savings vs. naive: %.0f €\n", naive.Objective-plan.Objective)

	fmt.Println("\nMachine-group utilisation on days 0–30 (planned):")
	type ut struct {
		u float64
		r int
	}
	var util []ut
	for r := range res.names {
		c := p.Capacity(uint32(r), 0, 30)
		u := 0.0
		if c > 0 {
			u = plan.Used(uint32(r), 0, 30) / c
		}
		if u > 0 {
			util = append(util, ut{u, r})
		}
	}
	sort.SliceStable(util, func(i, j int) bool { return util[i].u > util[j].u })
	for _, x := range util[:min(6, len(util))] {
		fmt.Printf("  %-38s %5.1f %%\n", res.names[x.r], 100*x.u)
	}
}
