// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Quick start: the three building blocks of the library in three small examples.
//! Run: cargo run --example quickstart

use lawvereco::plan::{NO_RES, Planner};
use lawvereco::solve::{Kpi, Metric, NetworkBuilder, Tropical, pareto_search};
use lawvereco::{Builder, Category, Functor};

const INF: f64 = f64::INFINITY;

fn main() {
    // ── Part A: a category – the "4-hour clock" ──
    let mut b = Builder::new();
    let o = b.object(); // a single object
    let mut g = vec![b.id(o)];
    for _ in 1..4 {
        g.push(b.morphism(o, o)); // g[k] = "turn forward k hours"
    }
    for i in 0..4 {
        for j in 0..4 {
            b.compose(g[i], g[j], g[(i + j) % 4]); // i hours after j hours
        }
    }
    let clock = b.build().unwrap();
    clock.verify().unwrap(); // checks associativity and completeness
    println!(
        "A) 3 hours, then 1 hour = {} hours (12 o'clock = 0)",
        clock.compose(g[1], g[3]).unwrap()
    );

    let mut b2 = Builder::new();
    let o2 = b2.object();
    let h = [b2.id(o2), b2.morphism(o2, o2)];
    for i in 0..2 {
        for j in 0..2 {
            b2.compose(h[i], h[j], h[(i + j) % 2]);
        }
    }
    let parity = b2.build().unwrap();
    let f = Functor::new(&clock, &parity, &[0], &[0, 1, 0, 1]).unwrap(); // checked on creation
    println!(
        "A) Functor ok: 3 hours is {}",
        if f.mor(g[3]) == 1 { "odd" } else { "even" }
    );

    // ── Part B: finding trade-offs (Pareto front) ──
    let (raw, done) = (0, 1);
    let (warehouse, north, south) = (0, 1, 2);
    let states = Category::chain(2); // raw → done
    let mut nb = NetworkBuilder::new(&states, 3);
    nb.transport(raw, warehouse, north, Kpi::new(1.0, 50.0, 1.0, INF), 0)
        .unwrap();
    nb.transport(raw, warehouse, south, Kpi::new(2.0, 30.0, 1.0, INF), 1)
        .unwrap();
    nb.step(raw, done, north, Kpi::new(3.0, 400.0, 1.0, INF), 2)
        .unwrap(); // fast, expensive
    nb.step(raw, done, south, Kpi::new(5.0, 250.0, 1.0, INF), 3)
        .unwrap(); // slow, cheap
    nb.transport(done, north, warehouse, Kpi::new(1.0, 50.0, 1.0, INF), 4)
        .unwrap();
    nb.transport(done, south, warehouse, Kpi::new(2.0, 30.0, 1.0, INF), 5)
        .unwrap();
    let net = nb.build();
    let front = pareto_search(
        &net,
        &[(net.node(raw, warehouse), Kpi::unit())],
        |_| true,
        16,
    );
    let mut offers = front.at(net.node(done, warehouse));
    offers.sort_by(|a, b| a.value.days.total_cmp(&b.value.days));
    for c in &offers {
        println!("B) Offer: {:.0} days, {:.0} €", c.value.days, c.value.eur);
    }

    // same search, different calculation rule: only days = classic shortest path
    let mut nt = NetworkBuilder::new(&states, 3);
    for e in net.edges() {
        let (s1, s2, l1, l2) = (
            net.state(e.src),
            net.state(e.dst),
            net.loc(e.src),
            net.loc(e.dst),
        );
        let v = Tropical(e.value.days);
        if s1 == s2 {
            nt.transport(s1, l1, l2, v, e.tag).unwrap()
        } else {
            nt.step(s1, s2, l1, v, e.tag).unwrap()
        }
    }
    let sp = nt.build();
    let t = pareto_search(
        &sp,
        &[(sp.node(raw, warehouse), Tropical::unit())],
        |_| true,
        16,
    )
    .at(sp.node(done, warehouse));
    println!("B) Shortest path: {:.0} days", t[0].value.0);

    // ── Part C: two orders, one machine ──
    let mut p = Planner::new(30); // planning horizon: 30 days
    let mill = p.resource(1.0); // 1 machine-day per day
    let x = p.order(0.0, 4.0, 100.0, 99999.0); // due day 4, €100 per day late
    let ox = p.option(x, 1000.0).unwrap();
    p.op(ox, mill, 4.0, 0.0, &[]).unwrap(); // 4 machine-days
    let y = p.order(0.0, 5.0, 500.0, 99999.0);
    let oy = p.option(y, 800.0).unwrap();
    p.op(oy, mill, 3.0, 0.0, &[]).unwrap(); // own mill
    let oy_ext = p.option(y, 1500.0).unwrap();
    p.op(oy_ext, NO_RES, 0.0, 4.0, &[]).unwrap(); // external: 4 days, no machine
    let plan = p.solve(20);
    for (order, name) in [(x, "X"), (y, "Y")] {
        let choice = if plan.choice[order as usize] == Some(oy_ext) {
            "external"
        } else {
            "own mill"
        };
        println!(
            "C) Order {name}: {choice}, finished on day {:.0}, late by {:.0} days",
            plan.finish[order as usize],
            plan.lateness(&p, order)
        );
    }
    println!("C) Total cost incl. penalties: {:.0} €", plan.objective);
}
