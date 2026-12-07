// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Stress test for the capacity planner on random instances (part of the conformance suite).
//! Run: cargo run --release --example stress

use lawvereco::plan::{NO_RES, Planner};

/// Linear congruential generator, identical in all five languages.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, m: u64) -> u64 {
        self.0 = (self.0 * 1103515245 + 12345) % 2147483648;
        self.0 % m
    }
}

fn instance(n: usize, rng: &mut Lcg) -> Planner {
    let mut p = Planner::new(200);
    let res: Vec<u32> = (0..12)
        .map(|i| p.resource(0.5 + (i % 3) as f64 * 0.25))
        .collect();
    for o in 0..n {
        let ord = p.order(
            0.0,
            8.0 + (o % 10) as f64,
            100.0 + rng.next(900) as f64,
            1e6,
        );
        for _ in 0..6 {
            let opt = p.option(ord, 1000.0 + rng.next(5000) as f64).unwrap();
            let mut prev: Vec<u32> = Vec::new();
            for _ in 0..3 {
                let r = res[rng.next(12) as usize];
                let units = 1.0 + rng.next(30) as f64 / 10.0;
                let delay = rng.next(3) as f64;
                prev = vec![p.op(opt, r, units, delay, &prev).unwrap()];
            }
            p.op(opt, NO_RES, 0.0, 1.0, &prev).unwrap();
        }
    }
    p
}

fn main() {
    let mut rng = Lcg(42);
    for n in [8, 16, 24] {
        let p = instance(n, &mut rng);
        let plan = p.solve(50);
        let late: f64 = (0..n as u32).map(|o| plan.lateness(&p, o)).sum();
        let rejected = plan.choice.iter().filter(|c| c.is_none()).count();
        println!(
            "orders {n:2}: objective {:.4}, total lateness {:.4}, rejected {rejected}",
            plan.objective, late
        );
    }
}
