// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! plan – capacity planning across multiple orders (assignment + scheduling).
//!
//! Model
//! * **Resource**: machine group with a capacity per day (e.g. 1.0 = one full machine;
//!   load that is already booked is subtracted via [`Planner::reserve`] → availability cache).
//! * **Order**: release, due date, lateness penalty (per day), rejection penalty.
//! * **Option**: a delivery alternative of an order (e.g. an offer from the Pareto front)
//!   with a fixed cost and a DAG of **operations**.
//! * **Operation**: waits for its predecessors, then `delay` days (transport, set-up, lead time),
//!   then `units` of work on a resource (fluid model: uses the free capacity of each day).
//!
//! Objective: sum over orders of `cost + penalty · lateness` (rejected: rejection penalty).
//! The problem is NP-hard. [`Planner::solve`] = multi-start construction + local search
//! (switch option, swap sequence). [`Planner::solve_exact`] = full enumeration for
//! small instances (to check the heuristic).
//!
//! Memory: all data in flat vectors; capacity as one array `[resource · horizon]`.
//! Tentative scheduling uses an undo log instead of copies.

use crate::{Error, Result};

/// Operation without a resource (pure waiting time / transport).
pub const NO_RES: u32 = u32::MAX;
const EPS: f64 = 1e-9;
/// Swap and relocate moves only consider positions within this distance (large-instance speed-up;
/// instances with up to WINDOW + 1 orders are searched exhaustively as before).
const WINDOW: usize = 10;

#[derive(Clone, Copy)]
struct Op {
    res: u32,
    units: f64,
    delay: f64,
    pred_lo: u32,
    pred_hi: u32,
}

#[derive(Clone, Copy)]
struct Opt {
    order: u32,
    cost: f64,
    op_lo: u32,
    op_hi: u32,
}

#[derive(Clone)]
struct Order {
    release: f64,
    deadline: f64,
    late: f64,
    reject: f64,
    options: Vec<u32>,
}

/// Result of a planning run.
#[derive(Clone, Debug)]
pub struct Plan {
    /// Objective value.
    pub objective: f64,
    /// Scheduling sequence of the orders.
    pub sequence: Vec<u32>,
    /// Chosen option per order (`None` = rejected).
    pub choice: Vec<Option<u32>>,
    /// Finish time per order (`NaN` if rejected).
    pub finish: Vec<f64>,
    /// Start of the resource work per operation (`NaN` if the option was not chosen).
    pub op_start: Vec<f64>,
    /// End per operation (`NaN` if the option was not chosen).
    pub op_finish: Vec<f64>,
    used: Box<[f64]>,
    horizon: usize,
}

impl Plan {
    /// Units of resource `r` used on days `[from, to)`.
    pub fn used(&self, r: u32, from: u32, to: u32) -> f64 {
        let b = r as usize * self.horizon;
        self.used[b + from as usize..b + (to as usize).min(self.horizon)]
            .iter()
            .sum()
    }
    /// Lateness of an order in days (0 if on time or rejected).
    pub fn lateness(&self, p: &Planner, order: u32) -> f64 {
        let f = self.finish[order as usize];
        if f.is_nan() {
            0.0
        } else {
            (f - p.orders[order as usize].deadline).max(0.0)
        }
    }
}

/// Planning problem (builder + solver).
#[derive(Clone)]
pub struct Planner {
    horizon: usize,
    cap: Vec<f64>, // [r * horizon + d] available units per day
    nres: u32,
    orders: Vec<Order>,
    opts: Vec<Opt>,
    ops: Vec<Op>,
    preds: Vec<u32>,
}

/// Scratch memory for the simulation (reused → no allocation per evaluation).
struct Scratch {
    free: Vec<f64>,
    log: Vec<(u32, f64)>,
    fin: Vec<f64>,
    evals: u64,
    budget: u64,
}

/// Baseline of the current solution for incremental evaluation: snapshots of the free
/// capacity every `stride` positions and running score sums (`prefix[k]` = Σ scores before k).
/// A move that changes the plan from position `p` on only re-simulates from the nearest
/// snapshot at or before `p`; the results are bit-identical to a full evaluation.
struct Base {
    stride: usize,
    snaps: Vec<f64>,
    prefix: Vec<f64>,
}

impl Planner {
    /// New problem with a planning horizon in days.
    pub fn new(horizon_days: u32) -> Self {
        Planner {
            horizon: horizon_days as usize,
            cap: Vec::new(),
            nres: 0,
            orders: Vec::new(),
            opts: Vec::new(),
            ops: Vec::new(),
            preds: Vec::new(),
        }
    }

    pub fn horizon(&self) -> u32 {
        self.horizon as u32
    }

    /// Resource with `per_day` units of capacity per day.
    pub fn resource(&mut self, per_day: f64) -> u32 {
        self.cap
            .extend(std::iter::repeat_n(per_day.max(0.0), self.horizon));
        self.nres += 1;
        self.nres - 1
    }

    /// Subtracts capacity that is already booked (`units_per_day` on days `[from, to)`).
    pub fn reserve(&mut self, r: u32, from: u32, to: u32, units_per_day: f64) -> Result<()> {
        if r >= self.nres {
            return Err(Error::OutOfRange);
        }
        let b = r as usize * self.horizon;
        for d in from as usize..(to as usize).min(self.horizon) {
            self.cap[b + d] = (self.cap[b + d] - units_per_day).max(0.0);
        }
        Ok(())
    }

    /// New order.
    pub fn order(
        &mut self,
        release: f64,
        deadline: f64,
        late_per_day: f64,
        reject_penalty: f64,
    ) -> u32 {
        self.orders.push(Order {
            release,
            deadline,
            late: late_per_day,
            reject: reject_penalty,
            options: Vec::new(),
        });
        (self.orders.len() - 1) as u32
    }

    /// New option (delivery alternative) for an order. Its operations must follow immediately.
    pub fn option(&mut self, order: u32, cost: f64) -> Result<u32> {
        let o = self
            .orders
            .get_mut(order as usize)
            .ok_or(Error::OutOfRange)?;
        let id = self.opts.len() as u32;
        o.options.push(id);
        let n = self.ops.len() as u32;
        self.opts.push(Opt {
            order,
            cost,
            op_lo: n,
            op_hi: n,
        });
        Ok(id)
    }

    /// Operation of option `option` (must be the most recently created one).
    /// `after`: predecessors (operation IDs of the same option).
    pub fn op(
        &mut self,
        option: u32,
        res: u32,
        units: f64,
        delay: f64,
        after: &[u32],
    ) -> Result<u32> {
        if option as usize + 1 != self.opts.len() {
            return Err(Error::Mismatch);
        }
        if res != NO_RES && res >= self.nres {
            return Err(Error::OutOfRange);
        }
        let id = self.ops.len() as u32;
        let lo = self.opts[option as usize].op_lo;
        if after.iter().any(|&p| p < lo || p >= id) {
            return Err(Error::Mismatch);
        }
        let pl = self.preds.len() as u32;
        self.preds.extend_from_slice(after);
        self.ops.push(Op {
            res,
            units: units.max(0.0),
            delay: delay.max(0.0),
            pred_lo: pl,
            pred_hi: self.preds.len() as u32,
        });
        self.opts[option as usize].op_hi = id + 1;
        Ok(id)
    }

    /// Available capacity of resource `r` on days `[from, to)` (after reservations).
    pub fn capacity(&self, r: u32, from: u32, to: u32) -> f64 {
        let b = r as usize * self.horizon;
        self.cap[b + from as usize..b + (to as usize).min(self.horizon)]
            .iter()
            .sum()
    }

    pub fn orders(&self) -> u32 {
        self.orders.len() as u32
    }
    pub fn options_of(&self, order: u32) -> &[u32] {
        &self.orders[order as usize].options
    }
    pub fn option_cost(&self, option: u32) -> f64 {
        self.opts[option as usize].cost
    }
    pub fn deadline(&self, order: u32) -> f64 {
        self.orders[order as usize].deadline
    }

    // ───────────────────── Simulation ─────────────────────

    fn scratch(&self) -> Scratch {
        Scratch {
            free: self.cap.clone(),
            log: Vec::new(),
            fin: Vec::new(),
            evals: 0,
            budget: u64::MAX,
        }
    }

    /// Fluid consumption of `units` on resource `r` from time `t`. Returns the end time.
    fn consume(&self, s: &mut Scratch, r: u32, t: f64, units: f64) -> Option<f64> {
        if units <= EPS {
            return Some(t);
        }
        let b = r as usize * self.horizon;
        let mut rem = units;
        let mut t = t;
        let mut d = t.floor() as usize;
        while d < self.horizon {
            let frac = (d as f64 + 1.0 - t).min(1.0);
            let avail = s.free[b + d].min(self.cap[b + d] * frac);
            if avail > EPS {
                let i = (b + d) as u32;
                if rem <= avail + EPS {
                    s.free[b + d] -= rem;
                    s.log.push((i, rem));
                    return Some(t + frac * (rem / avail).min(1.0));
                }
                s.free[b + d] -= avail;
                s.log.push((i, avail));
                rem -= avail;
            }
            d += 1;
            t = d as f64;
        }
        None
    }

    fn undo(s: &mut Scratch, mark: usize) {
        while s.log.len() > mark {
            let (i, a) = s.log.pop().unwrap();
            s.free[i as usize] += a;
        }
    }

    /// Schedules an option; returns its end (and optionally records start/end per operation).
    fn run(
        &self,
        s: &mut Scratch,
        opt: u32,
        mut times: Option<(&mut [f64], &mut [f64])>,
    ) -> Option<f64> {
        let o = self.opts[opt as usize];
        let release = self.orders[o.order as usize].release;
        s.fin.clear();
        let mut end = release;
        for k in o.op_lo..o.op_hi {
            let op = self.ops[k as usize];
            let ready = self.preds[op.pred_lo as usize..op.pred_hi as usize]
                .iter()
                .map(|&p| s.fin[(p - o.op_lo) as usize])
                .fold(release, f64::max);
            let start = ready + op.delay;
            let f = if op.res == NO_RES {
                start
            } else {
                self.consume(s, op.res, start, op.units)?
            };
            if let Some((st, fi)) = times.as_mut() {
                st[k as usize] = start;
                fi[k as usize] = f;
            }
            s.fin.push(f);
            end = end.max(f);
        }
        Some(end)
    }

    fn score(&self, order: u32, opt: Option<u32>, finish: Option<f64>) -> f64 {
        let o = &self.orders[order as usize];
        match (opt, finish) {
            (Some(x), Some(f)) => self.opts[x as usize].cost + o.late * (f - o.deadline).max(0.0),
            _ => o.reject,
        }
    }

    /// Fully evaluates an assignment (sequence + option per order).
    pub fn evaluate(&self, sequence: &[u32], choice: &[Option<u32>]) -> Plan {
        let n = self.orders.len();
        let mut s = self.scratch();
        let mut plan = Plan {
            objective: 0.0,
            sequence: sequence.to_vec(),
            choice: choice.to_vec(),
            finish: vec![f64::NAN; n],
            op_start: vec![f64::NAN; self.ops.len()],
            op_finish: vec![f64::NAN; self.ops.len()],
            used: Box::new([]),
            horizon: self.horizon,
        };
        for &o in sequence {
            let c = choice[o as usize];
            let mark = s.log.len();
            let f = c
                .and_then(|x| self.run(&mut s, x, Some((&mut plan.op_start, &mut plan.op_finish))));
            if f.is_none() {
                Self::undo(&mut s, mark); // infeasible → rejected
                if let Some(x) = c {
                    let op = self.opts[x as usize];
                    for k in op.op_lo..op.op_hi {
                        plan.op_start[k as usize] = f64::NAN;
                        plan.op_finish[k as usize] = f64::NAN;
                    }
                }
                plan.choice[o as usize] = None;
            }
            plan.finish[o as usize] = f.unwrap_or(f64::NAN);
            plan.objective += self.score(o, plan.choice[o as usize], f);
        }
        plan.used = self.cap.iter().zip(&s.free).map(|(c, f)| c - f).collect();
        plan
    }

    /// Schedules one order on top of the current state and returns its score.
    fn order_score(&self, s: &mut Scratch, o: u32, choice: &[Option<u32>]) -> f64 {
        let c = choice[o as usize];
        let mark = s.log.len();
        let f = c.and_then(|x| self.run(s, x, None));
        if f.is_none() {
            Self::undo(s, mark);
        }
        self.score(o, if f.is_some() { c } else { None }, f)
    }

    fn objective(&self, s: &mut Scratch, sequence: &[u32], choice: &[Option<u32>]) -> f64 {
        s.free.copy_from_slice(&self.cap);
        s.log.clear();
        let mut acc = 0.0;
        for &o in sequence {
            acc += self.order_score(s, o, choice);
        }
        acc
    }

    /// Simulates the full solution and records snapshots + prefix sums.
    fn rebuild(&self, s: &mut Scratch, seq: &[u32], choice: &[Option<u32>], b: &mut Base) -> f64 {
        s.free.copy_from_slice(&self.cap);
        s.log.clear();
        b.snaps.clear();
        b.prefix.clear();
        let mut acc = 0.0;
        for (k, &o) in seq.iter().enumerate() {
            if k % b.stride == 0 {
                b.snaps.extend_from_slice(&s.free);
            }
            b.prefix.push(acc);
            acc += self.order_score(s, o, choice);
        }
        b.prefix.push(acc);
        acc
    }

    /// Objective of `trial`, which agrees with the baseline before position `p`.
    fn eval_from(
        &self,
        s: &mut Scratch,
        trial: &[u32],
        choice: &[Option<u32>],
        p: usize,
        b: &Base,
    ) -> f64 {
        s.evals += 1;
        let k0 = p / b.stride * b.stride;
        let len = self.cap.len();
        let si = k0 / b.stride;
        s.free.copy_from_slice(&b.snaps[si * len..(si + 1) * len]);
        s.log.clear();
        let mut acc = b.prefix[k0];
        for &o in &trial[k0..] {
            acc += self.order_score(s, o, choice);
        }
        acc
    }

    // ───────────────────── Solver ─────────────────────

    /// Heuristic: four starting solutions (regret, EDD-greedy, EDD-cheapest, EDD-fastest),
    /// each improved by local search (max. `max_rounds` rounds); the best one wins.
    pub fn solve(&self, max_rounds: u32) -> Plan {
        self.solve_with_budget(max_rounds, u64::MAX)
    }

    /// Like [`Planner::solve`], but stops improving once `max_evaluations` trial plans have
    /// been evaluated (summed over all four starts). Use it to bound the running time on
    /// large instances; the result is always a valid plan.
    pub fn solve_with_budget(&self, max_rounds: u32, max_evaluations: u64) -> Plan {
        let mut s = self.scratch();
        s.budget = max_evaluations;
        let starts = [
            self.construct_regret(&mut s),
            self.construct_edd(&mut s, Rule::Greedy),
            self.construct_edd(&mut s, Rule::Cheapest),
            self.construct_edd(&mut s, Rule::Fastest),
        ];
        let mut best: Option<(f64, Vec<u32>, Vec<Option<u32>>)> = None;
        for (mut seq, mut choice) in starts {
            let v = self.local_search(&mut s, &mut seq, &mut choice, max_rounds);
            if best.as_ref().is_none_or(|b| v < b.0 - EPS) {
                best = Some((v, seq, choice));
            }
        }
        let (_, seq, choice) = best.unwrap();
        self.evaluate(&seq, &choice)
    }

    /// Best score and option of an order given the current load (without committing).
    fn best_two(&self, s: &mut Scratch, o: u32) -> (f64, f64, Option<u32>) {
        let (mut b1, mut b2, mut bo) = (self.orders[o as usize].reject, f64::INFINITY, None);
        for &x in &self.orders[o as usize].options {
            let mark = s.log.len();
            let f = self.run(s, x, None);
            Self::undo(s, mark);
            let sc = self.score(o, Some(x), f);
            if sc < b1 - EPS {
                b2 = b1;
                b1 = sc;
                bo = Some(x);
            } else if sc < b2 {
                b2 = sc;
            }
        }
        (b1, b2, bo)
    }

    fn commit(&self, s: &mut Scratch, x: Option<u32>) -> Option<u32> {
        let x = x?;
        let mark = s.log.len();
        if self.run(s, x, None).is_none() {
            Self::undo(s, mark);
            return None;
        }
        Some(x)
    }

    /// Regret: schedule first the order that loses most if it does not get its best option.
    fn construct_regret(&self, s: &mut Scratch) -> (Vec<u32>, Vec<Option<u32>>) {
        let n = self.orders.len();
        s.free.copy_from_slice(&self.cap);
        s.log.clear();
        let mut choice = vec![None; n];
        let mut seq = Vec::with_capacity(n);
        let mut open: Vec<u32> = (0..n as u32).collect();
        while !open.is_empty() {
            let mut pick = (0usize, None, f64::NEG_INFINITY);
            for (i, &o) in open.iter().enumerate() {
                let (b1, b2, bo) = self.best_two(s, o);
                let regret = b2 - b1;
                if regret > pick.2 + EPS
                    || ((regret - pick.2).abs() <= EPS
                        && self.deadline(o) < self.deadline(open[pick.0]))
                {
                    pick = (i, bo, regret);
                }
            }
            let o = open.remove(pick.0);
            choice[o as usize] = self.commit(s, pick.1);
            seq.push(o);
        }
        (seq, choice)
    }

    /// Scheduling by due date (EDD) with a fixed selection rule.
    fn construct_edd(&self, s: &mut Scratch, rule: Rule) -> (Vec<u32>, Vec<Option<u32>>) {
        let n = self.orders.len();
        let mut seq: Vec<u32> = (0..n as u32).collect();
        seq.sort_by(|&a, &b| {
            self.deadline(a)
                .total_cmp(&self.deadline(b))
                .then(a.cmp(&b))
        });
        let mut choice = vec![None; n];
        s.free.copy_from_slice(&self.cap);
        s.log.clear();
        for &o in &seq {
            let opts = &self.orders[o as usize].options;
            let x = match rule {
                Rule::Greedy => self.best_two(s, o).2,
                Rule::Cheapest => opts
                    .iter()
                    .copied()
                    .min_by(|&a, &b| self.option_cost(a).total_cmp(&self.option_cost(b))),
                Rule::Fastest => {
                    // duration as if the order were alone (empty capacity)
                    let mut alone = self.scratch();
                    let mut best: Option<(f64, u32)> = None;
                    for &x in opts {
                        let f = self.run(&mut alone, x, None).unwrap_or(f64::INFINITY);
                        Self::undo(&mut alone, 0);
                        if best.is_none_or(|b| f < b.0) {
                            best = Some((f, x));
                        }
                    }
                    best.map(|b| b.1)
                }
            };
            choice[o as usize] = self.commit(s, x);
        }
        (seq, choice)
    }

    /// Local search (first improvement). Simple moves: switch the option of an order, swap two
    /// orders in the sequence. Only when these no longer help does the compound move come in:
    /// relocate an order AND switch its option. Trial plans are evaluated incrementally.
    fn local_search(
        &self,
        s: &mut Scratch,
        seq: &mut Vec<u32>,
        choice: &mut [Option<u32>],
        max_rounds: u32,
    ) -> f64 {
        let n = self.orders.len();
        let mut b = Base {
            stride: (n / 16).max(1),
            snaps: Vec::new(),
            prefix: Vec::with_capacity(n + 1),
        };
        let mut best = self.rebuild(s, seq, choice, &mut b);
        for _ in 0..max_rounds {
            if s.evals >= s.budget {
                break;
            }
            if self.simple_moves(s, seq, choice, &mut best, &mut b) {
                continue;
            }
            if !self.compound_moves(s, seq, choice, &mut best, &mut b) {
                break;
            }
        }
        best
    }

    fn simple_moves(
        &self,
        s: &mut Scratch,
        seq: &mut [u32],
        choice: &mut [Option<u32>],
        best: &mut f64,
        b: &mut Base,
    ) -> bool {
        let n = self.orders.len();
        let mut improved = false;
        let mut pos = vec![0usize; n];
        for o in 0..n {
            for (k, &x) in seq.iter().enumerate() {
                pos[x as usize] = k;
            }
            for k in 0..=self.orders[o].options.len() {
                if s.evals >= s.budget {
                    return improved;
                }
                let c = if k == 0 {
                    None
                } else {
                    Some(self.orders[o].options[k - 1])
                };
                if c == choice[o] {
                    continue;
                }
                let old = choice[o];
                choice[o] = c;
                let v = self.eval_from(s, seq, choice, pos[o], b);
                if v < *best - EPS {
                    *best = self.rebuild(s, seq, choice, b);
                    improved = true;
                } else {
                    choice[o] = old;
                }
            }
        }
        for i in 0..n {
            for j in i + 1..n.min(i + 1 + WINDOW) {
                if s.evals >= s.budget {
                    return improved;
                }
                seq.swap(i, j);
                let v = self.eval_from(s, seq, choice, i, b);
                if v < *best - EPS {
                    *best = self.rebuild(s, seq, choice, b);
                    improved = true;
                } else {
                    seq.swap(i, j);
                }
            }
        }
        improved
    }

    fn compound_moves(
        &self,
        s: &mut Scratch,
        seq: &mut Vec<u32>,
        choice: &mut [Option<u32>],
        best: &mut f64,
        b: &mut Base,
    ) -> bool {
        let n = self.orders.len();
        let mut improved = false;
        let mut trial: Vec<u32> = Vec::with_capacity(n);
        for o in 0..n as u32 {
            let pos = seq.iter().position(|&x| x == o).unwrap();
            'order: for k in 0..=self.orders[o as usize].options.len() {
                let c = if k == 0 {
                    None
                } else {
                    Some(self.orders[o as usize].options[k - 1])
                };
                for np in pos.saturating_sub(WINDOW)..n.min(pos + WINDOW + 1) {
                    if s.evals >= s.budget {
                        return improved;
                    }
                    if c == choice[o as usize] && np == pos {
                        continue;
                    }
                    trial.clear();
                    trial.extend(seq.iter().copied().filter(|&x| x != o));
                    trial.insert(np, o);
                    let old = choice[o as usize];
                    choice[o as usize] = c;
                    let v = self.eval_from(s, &trial, choice, pos.min(np), b);
                    if v < *best - EPS {
                        seq.clone_from(&trial);
                        *best = self.rebuild(s, seq, choice, b);
                        improved = true;
                        break 'order;
                    }
                    choice[o as usize] = old;
                }
            }
        }
        improved
    }

    /// Exact solution by full enumeration (sequences × options incl. rejection).
    /// Error if there are more than `limit` combinations.
    pub fn solve_exact(&self, limit: u64) -> Result<Plan> {
        let n = self.orders.len();
        let mut total: u64 = (1..=n as u64).product();
        for o in &self.orders {
            total = total
                .checked_mul(o.options.len() as u64 + 1)
                .ok_or(Error::TooLarge)?;
        }
        if total > limit {
            return Err(Error::TooLarge);
        }
        let mut s = self.scratch();
        let mut seq: Vec<u32> = (0..n as u32).collect();
        let mut best = (f64::INFINITY, seq.clone(), vec![None; n]);
        let mut idx = vec![0usize; n];
        let mut choice: Vec<Option<u32>> = vec![None; n];
        loop {
            for o in 0..n {
                choice[o] = if idx[o] == 0 {
                    None
                } else {
                    Some(self.orders[o].options[idx[o] - 1])
                };
            }
            seq.sort_unstable();
            loop {
                let v = self.objective(&mut s, &seq, &choice);
                if v < best.0 - EPS {
                    best = (v, seq.clone(), choice.clone());
                }
                if !next_permutation(&mut seq) {
                    break;
                }
            }
            let mut d = 0;
            loop {
                if d == n {
                    return Ok(self.evaluate(&best.1, &best.2));
                }
                idx[d] += 1;
                if idx[d] <= self.orders[d].options.len() {
                    break;
                }
                idx[d] = 0;
                d += 1;
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Rule {
    Greedy,
    Cheapest,
    Fastest,
}

fn next_permutation(v: &mut [u32]) -> bool {
    if v.len() < 2 {
        return false;
    }
    let mut i = v.len() - 1;
    while i > 0 && v[i - 1] >= v[i] {
        i -= 1;
    }
    if i == 0 {
        return false;
    }
    let mut j = v.len() - 1;
    while v[j] <= v[i - 1] {
        j -= 1;
    }
    v.swap(i - 1, j);
    v[i..].reverse();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Orders compete for one machine; fallback option on a second machine (more expensive).
    fn small() -> Planner {
        let mut p = Planner::new(60);
        let m1 = p.resource(1.0);
        let m2 = p.resource(1.0);
        p.reserve(m2, 0, 3, 1.0).unwrap(); // m2 is booked for the first 3 days
        for (dl, late) in [(5.0, 1000.0), (6.0, 1000.0), (12.0, 100.0)] {
            let o = p.order(0.0, dl, late, 1e6);
            let a = p.option(o, 100.0).unwrap();
            p.op(a, m1, 4.0, 0.0, &[]).unwrap();
            let b = p.option(o, 300.0).unwrap();
            let x = p.op(b, NO_RES, 0.0, 1.0, &[]).unwrap();
            p.op(b, m2, 4.0, 0.0, &[x]).unwrap();
        }
        p
    }

    #[test]
    fn fluid_consumption() {
        let mut p = Planner::new(10);
        let r = p.resource(0.5);
        let o = p.order(0.0, 100.0, 0.0, 0.0);
        let x = p.option(o, 0.0).unwrap();
        p.op(x, r, 1.0, 0.5, &[]).unwrap();
        let plan = p.evaluate(&[0], &[Some(x)]);
        assert!((plan.finish[0] - 2.5).abs() < 1e-9, "{}", plan.finish[0]);
        assert!((plan.used(r, 0, 10) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn heuristic_matches_exact_on_small_instance() {
        let p = small();
        let h = p.solve(20);
        let e = p.solve_exact(1_000_000).unwrap();
        assert!(
            (h.objective - e.objective).abs() < 1e-6,
            "heur {} exact {}",
            h.objective,
            e.objective
        );
        // capacity never exceeded
        for r in 0..2 {
            for d in 0..60 {
                assert!(h.used(r, d, d + 1) <= 1.0 + 1e-9);
            }
        }
    }

    /// The optimum requires changing sequence and option at the same time.
    #[test]
    fn compound_move() {
        let mut p = Planner::new(30);
        let m = p.resource(1.0);
        let x = p.order(0.0, 4.0, 100.0, 99999.0);
        let ox = p.option(x, 1000.0).unwrap();
        p.op(ox, m, 4.0, 0.0, &[]).unwrap();
        let y = p.order(0.0, 5.0, 500.0, 99999.0);
        let oy = p.option(y, 800.0).unwrap();
        p.op(oy, m, 3.0, 0.0, &[]).unwrap();
        let oe = p.option(y, 1500.0).unwrap();
        p.op(oe, NO_RES, 0.0, 4.0, &[]).unwrap();
        let h = p.solve(20);
        assert!((h.objective - 2100.0).abs() < 1e-9, "{}", h.objective);
        assert!((p.solve_exact(1000).unwrap().objective - 2100.0).abs() < 1e-9);
    }

    #[test]
    fn budget_still_gives_valid_plan() {
        let p = small();
        let tiny = p.solve_with_budget(50, 1);
        let full = p.solve(50);
        assert!(tiny.objective >= full.objective - 1e-9);
        assert!(tiny.choice.iter().all(|c| c.is_some()));
    }

    #[test]
    fn op_validation() {
        let mut p = Planner::new(5);
        let o = p.order(0.0, 1.0, 0.0, 0.0);
        let a = p.option(o, 0.0).unwrap();
        let _b = p.option(o, 0.0).unwrap();
        assert_eq!(p.op(a, NO_RES, 0.0, 0.0, &[]), Err(Error::Mismatch));
        assert_eq!(p.op(_b, 7, 0.0, 0.0, &[]), Err(Error::OutOfRange));
    }
}
