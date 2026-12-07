// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use lawvereco::Builder;
use std::{hint::black_box, time::Instant};

fn main() {
    let k = 256u32;
    let mut b = Builder::with_capacity(1, k as usize, (k * k) as usize);
    let o = b.object();
    let g: Vec<u32> = std::iter::once(b.id(o))
        .chain((1..k).map(|_| b.morphism(o, o)))
        .collect();
    for i in 0..k {
        for j in 0..k {
            b.compose(g[i as usize], g[j as usize], g[((i + j) % k) as usize]);
        }
    }
    let c = b.build().unwrap();
    c.verify().unwrap();
    let n = 100_000_000u32;
    let t = Instant::now();
    let mut s = 0u32;
    for i in 0..n {
        s = s.wrapping_add(
            c.compose(black_box(i & 255), black_box((i >> 8) & 255))
                .unwrap(),
        );
    }
    let dt = t.elapsed();
    println!(
        "Compose: {:.2} ns/op ({} Byte Heap, 1 Allokation) chk {}",
        dt.as_nanos() as f64 / n as f64,
        c.heap_bytes(),
        s
    );
}
