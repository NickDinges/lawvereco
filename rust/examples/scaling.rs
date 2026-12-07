// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Scaling benchmark for the capacity planner on random instances.
//! Run: cargo run --release --example scaling

use lawvereco::plan::{NO_RES, Planner};
use std::time::Instant;

fn instance(n: usize, k: usize) -> Planner {
    let mut p = Planner::new(400);
    let res: Vec<u32> = (0..30)
        .map(|i| p.resource(0.5 + (i % 3) as f64 * 0.25))
        .collect();
    let mut seed = 12345u64;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for o in 0..n {
        let ord = p.order(
            0.0,
            10.0 + (o % 20) as f64,
            100.0 + (rnd() % 900) as f64,
            1e6,
        );
        for _ in 0..k {
            let opt = p.option(ord, 1000.0 + (rnd() % 5000) as f64).unwrap();
            let mut prev = Vec::new();
            for _ in 0..4 {
                let r = res[(rnd() % 30) as usize];
                let id = p
                    .op(
                        opt,
                        r,
                        1.0 + (rnd() % 30) as f64 / 10.0,
                        (rnd() % 3) as f64,
                        &prev,
                    )
                    .unwrap();
                prev = vec![id];
            }
            p.op(opt, NO_RES, 0.0, 1.0, &prev).unwrap();
        }
    }
    p
}

fn main() {
    println!("orders  options  time [s]   objective");
    for &n in &[10usize, 20, 40, 80, 160] {
        let p = instance(n, 8);
        let t = Instant::now();
        let plan = p.solve(50);
        println!(
            "{n:6}  {:7}  {:8.2}  {:10.0}",
            8,
            t.elapsed().as_secs_f64(),
            plan.objective
        );
    }
}
