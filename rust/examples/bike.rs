// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Example: bike frame assembly (pilot scenario "one part, 3–7 partners").
//! All partners, prices and times are FICTITIOUS.
//!
//! Bill of materials (20 assemblies):
//!   Tube (20×)          – CFRP laminated OR Al milled + anodised, inspected, ISO 9001, EU-only
//!   Dropout (40×)       – Al milled + anodised, inspected, ISO 9001, EU-only
//!   Bonding jig (1×)    – 3D-printed (PA12) or Al milled, no certification
//!   → assembly (bonding) at an ISO 9001 partner → shipped to the customer
//!
//! Pipeline:
//!   1 find candidates   2 availability (cache)   3 hand-overs   4 zones
//!   5 pricing (set-up costs)   6 combining (combined-shipping bundling)
//!   7 capacity planning across multiple orders (assignment + scheduling)
//!
//! Run: cargo run --release --example bike

use lawvereco::Category;
use lawvereco::plan::{NO_RES, Plan, Planner};
use lawvereco::solve::*;
use std::collections::HashMap;

// manufacturing states (objects of the state category [4])
const RAW: u32 = 0;
const MACHINED: u32 = 1;
const FINISHED: u32 = 2;
const INSPECTED: u32 = 3;

// zones
const EU: u8 = 1;
const NATO: u8 = 2;

struct Partner {
    name: &'static str,
    country: &'static str,
    zone: u8,
    iso9001: bool,
    nda: bool,
    load: f64, // utilisation from the availability cache (0..1)
}

const MARKET: u32 = 0;
const CUSTOMER: u32 = 8;
#[rustfmt::skip]
const PARTNERS: [Partner; 9] = [
    Partner { name: "Material market",       country: "--", zone: EU | NATO, iso9001: true,  nda: true,  load: 0.0 },
    Partner { name: "Alpha Milling",        country: "DE", zone: EU | NATO, iso9001: true,  nda: true,  load: 0.5 },
    Partner { name: "Beta Composites",      country: "DE", zone: EU | NATO, iso9001: true,  nda: true,  load: 0.3 },
    Partner { name: "Gamma Machining",    country: "PL", zone: EU | NATO, iso9001: true,  nda: true,  load: 0.3 },
    Partner { name: "Delta Finishing",   country: "DE", zone: EU | NATO, iso9001: true,  nda: true,  load: 0.4 },
    Partner { name: "Epsilon Precision",         country: "CH", zone: 0,         iso9001: true,  nda: true,  load: 0.2 },
    Partner { name: "Zeta Print",   country: "DE", zone: EU | NATO, iso9001: false, nda: true,  load: 0.3 },
    Partner { name: "Eta Works",     country: "DE", zone: EU | NATO, iso9001: true,  nda: false, load: 0.1 },
    Partner { name: "Customer (pilot)",   country: "DE", zone: EU | NATO, iso9001: true,  nda: true,  load: 0.0 },
];

struct Part {
    name: &'static str,
    per_assembly: f64, // pieces per assembly (0 = one piece once, e.g. a jig)
    target: u32,
    iso9001: bool,
    eu_only: bool,
}
const TUBE: usize = 0;
const DROPOUT: usize = 1;
const JIG: usize = 2;
#[rustfmt::skip]
const PARTS: [Part; 3] = [
    Part { name: "Tube",             per_assembly: 1.0, target: INSPECTED,  iso9001: true,  eu_only: true },
    Part { name: "Dropout",         per_assembly: 2.0, target: INSPECTED,  iso9001: true,  eu_only: true },
    Part { name: "Bonding jig", per_assembly: 0.0, target: MACHINED, iso9001: false, eu_only: false },
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Material,
    Process,
    Transport,
}

#[derive(Clone)]
struct Step {
    kind: Kind,
    name: String,
    a: u32, // location (process) or start (transport)
    b: u32, // Ziel (Transport)
    from: u32,
    to: u32,
    parts: u32, // bit mask: which parts this step can make
    unit: f64,  // € per piece
    setup: f64, // set-up costs (priced only in step 5)
    days: f64,
    p: f64,
    cap: f64, // pieces/week
}

fn bit(i: usize) -> u32 {
    1 << i
}

/// Transport leg between two locations: (days, € per shipment, reliability)
fn leg(a: u32, b: u32) -> (f64, f64, f64) {
    let (la, lb) = (PARTNERS[a as usize].country, PARTNERS[b as usize].country);
    match (la, lb) {
        _ if a == b => (0.0, 0.0, 1.0),
        ("CH", _) | (_, "CH") => (3.0, 320.0, 0.98), // Zoll
        ("PL", "PL") | ("DE", "DE") | ("--", _) => (1.0, 120.0, 0.995),
        _ => (2.0, 220.0, 0.99),
    }
}

#[rustfmt::skip]
fn steps() -> Vec<Step> {
    let mut v = Vec::new();
    let mut mat = |at: u32, name: &str, parts: u32, unit: f64| v.push(Step {
        kind: Kind::Material, name: format!("Material {name}"), a: MARKET, b: at, from: RAW, to: RAW,
        parts, unit, setup: 0.0, days: 2.0, p: 0.995, cap: f64::INFINITY });
    mat(1, "Al 7075", bit(TUBE) | bit(DROPOUT), 25.0);
    mat(3, "Al 7075", bit(TUBE) | bit(DROPOUT) | bit(JIG), 25.0);
    mat(5, "Al 7075", bit(TUBE) | bit(DROPOUT), 25.0);
    mat(2, "CFRP prepreg", bit(TUBE), 60.0);
    mat(6, "PA12 powder", bit(JIG), 30.0);

    let mut pr = |at: u32, name: &str, from, to, parts, unit, setup, days, p, cap| v.push(Step {
        kind: Kind::Process, name: name.into(), a: at, b: at, from, to, parts, unit, setup, days, p, cap });
    // tube
    pr(1, "Milling Al tube",          RAW, MACHINED, bit(TUBE), 85.0, 600.0, 3.0, 0.97, 40.0);
    pr(3, "Milling Al tube",          RAW, MACHINED, bit(TUBE), 60.0, 400.0, 4.0, 0.95, 30.0);
    pr(5, "Milling Al tube",          RAW, MACHINED, bit(TUBE), 70.0, 500.0, 2.0, 0.99, 60.0);
    pr(2, "Laminating CFRP tube",      RAW, FINISHED, bit(TUBE), 140.0, 900.0, 3.0, 0.995, 40.0);
    // dropout
    pr(1, "Milling dropout",          RAW, MACHINED, bit(DROPOUT), 22.0, 350.0, 2.0, 0.98, 120.0);
    pr(3, "Milling dropout",          RAW, MACHINED, bit(DROPOUT), 15.0, 300.0, 3.0, 0.96, 80.0);
    pr(5, "Milling dropout",          RAW, MACHINED, bit(DROPOUT), 18.0, 250.0, 1.0, 0.99, 200.0);
    // surface finishing + inspection (tube and dropout)
    let hb = bit(TUBE) | bit(DROPOUT);
    pr(3, "Anodising",                MACHINED, FINISHED, hb, 12.0, 150.0, 2.0, 0.99, 200.0);
    pr(4, "Anodising",                MACHINED, FINISHED, hb, 15.0, 120.0, 1.0, 0.995, 300.0);
    pr(4, "Inspection (CT + dimensional)",        FINISHED, INSPECTED,  hb, 8.0, 200.0, 1.0, 0.99, 500.0);
    pr(5, "Inspection (CT + dimensional)",        FINISHED, INSPECTED,  hb, 6.0, 150.0, 1.0, 0.995, 500.0);
    pr(6, "Inspection (visual)",           FINISHED, INSPECTED,  hb, 4.0, 80.0, 1.0, 0.98, 500.0);
    pr(7, "Inspection (CT + dimensional)",        FINISHED, INSPECTED,  hb, 5.0, 100.0, 1.0, 0.99, 500.0);
    // bonding jig
    pr(6, "Printing jig (3D)",     RAW, MACHINED, bit(JIG), 240.0, 50.0, 1.0, 0.99, 10.0);
    pr(3, "Milling jig",       RAW, MACHINED, bit(JIG), 400.0, 200.0, 4.0, 0.99, 5.0);

    // transports between all partners for machined/finished/inspected parts
    for s in [MACHINED, FINISHED, INSPECTED] {
        for a in 1..CUSTOMER {
            for b in 1..CUSTOMER {
                if a == b { continue; }
                let (days, eur, p) = leg(a, b);
                v.push(Step { kind: Kind::Transport, name: "Shipping".into(), a, b, from: s, to: s,
                    parts: u32::MAX, unit: eur, setup: 0.0, days, p, cap: f64::INFINITY });
            }
        }
    }
    v
}

fn qty(pi: usize, assemblies: f64) -> f64 {
    if PARTS[pi].per_assembly > 0.0 {
        PARTS[pi].per_assembly * assemblies
    } else {
        1.0
    }
}

// ── Step 2: convert availability from the cache into metrics ──
fn kpi(s: &Step, q: f64, assemblies: f64) -> Kpi {
    match s.kind {
        Kind::Material => Kpi::new(s.days, s.unit * q, s.p, s.cap),
        Kind::Transport => Kpi::new(s.days, s.unit, s.p, s.cap),
        Kind::Process => {
            let load = PARTNERS[s.a as usize].load;
            let queue = 10.0 * load * load * load; // waiting time grows sharply with utilisation
            let prod = 7.0 * q / s.cap;
            // capacity in assemblies per week (bottleneck across all parts = min)
            let cap = s.cap / (q / assemblies);
            Kpi::new(
                s.days + prod + queue,
                s.unit * q,
                s.p * (1.0 - 0.15 * load * load),
                cap,
            )
        }
    }
}

// ── Steps 3 + 4: constraints ──
#[derive(Debug, Clone, Copy, PartialEq)]
enum Reject {
    Capability,
    Certificate,
    Handover,
    Zone,
}

fn check(s: &Step, pi: usize) -> Result<(), Reject> {
    let part = &PARTS[pi];
    if s.parts & bit(pi) == 0 {
        return Err(Reject::Capability);
    }
    let (pa, pb) = (&PARTNERS[s.a as usize], &PARTNERS[s.b as usize]);
    // zone rule (simplified): EU-only parts are only made/moved inside the EU (customer requirement)
    if part.eu_only && (pa.zone & EU == 0 || pb.zone & EU == 0) {
        return Err(Reject::Zone);
    }
    if s.kind == Kind::Process && part.iso9001 && !pa.iso9001 {
        return Err(Reject::Certificate);
    }
    // hand-over A → B only with an NDA on both sides
    if s.kind == Kind::Transport && s.a != s.b && !(pa.nda && pb.nda) {
        return Err(Reject::Handover);
    }
    Ok(())
}

fn build_net<M: Metric>(states: &Category, steps: &[Step], f: impl Fn(&Step) -> M) -> Network<M> {
    let mut b = NetworkBuilder::new(states, PARTNERS.len() as u32);
    for (i, s) in steps.iter().enumerate() {
        let r = match s.kind {
            Kind::Process => b.step(s.from, s.to, s.a, f(s), i as u32),
            _ => b.transport(s.from, s.a, s.b, f(s), i as u32),
        };
        r.expect("step");
    }
    b.build()
}

/// A priced candidate for one part at one assembly site.
#[derive(Clone)]
struct Priced {
    value: Kpi,
    steps: Vec<u32>, // indices into the step table
}

/// A complete offer (result of steps 1–6).
#[derive(Clone)]
struct Offer {
    value: Kpi,
    site: u32,
    parts: Vec<Priced>, // per part
}

/// Bundling: the same shipment (start → destination) for several parts is paid only once.
fn savings<'a>(steps: &[Step], pick: impl IntoIterator<Item = &'a Priced>) -> f64 {
    let mut legs: Vec<(u32, u32)> = pick
        .into_iter()
        .flat_map(|c| c.steps.iter().map(|&t| &steps[t as usize]))
        .filter(|s| s.kind == Kind::Transport)
        .map(|s| (s.a, s.b))
        .collect();
    legs.sort_unstable();
    legs.windows(2)
        .filter(|w| w[0] == w[1])
        .map(|w| leg(w[0].0, w[0].1).1)
        .sum()
}

const ASSEMBLY_SITES: [u32; 3] = [1, 4, 7];
const ASSEMBLY_CAP: f64 = 50.0; // assemblies per week

fn assembly_kpi(assemblies: f64) -> Kpi {
    Kpi::new(
        2.0 + 7.0 * assemblies / ASSEMBLY_CAP,
        30.0 * assemblies + 300.0,
        0.99,
        ASSEMBLY_CAP,
    )
}

/// Steps 1–6 for `assemblies` assemblies. Returns the Pareto front of offers (sorted by days).
fn offers(states: &Category, steps: &[Step], assemblies: f64, log: bool) -> Vec<Offer> {
    // Step 1 (+2): Pareto candidates per part; step 5: pricing
    let mut fronts: Vec<Vec<Vec<Priced>>> = vec![vec![]; PARTS.len()]; // [part][assembly site]
    let mut labels = 0;
    for (pi, part) in PARTS.iter().enumerate() {
        let q = qty(pi, assemblies);
        let net = build_net(states, steps, |s| kpi(s, q, assemblies));
        let fr = pareto_search(
            &net,
            &[(net.node(RAW, MARKET), Kpi::unit())],
            |e| check(&steps[e.tag as usize], pi).is_ok(),
            64,
        );
        labels += fr.labels_created();
        for &m in &ASSEMBLY_SITES {
            let mut priced: Vec<(Kpi, Vec<u32>)> = Vec::new();
            for c in fr.at(net.node(part.target, m)) {
                let tags: Vec<u32> = c
                    .path
                    .iter()
                    .map(|&e| net.edges()[e as usize].tag)
                    .collect();
                // exact pricing: add set-up costs per process step
                let v = tags.iter().fold(c.value, |acc, &t| {
                    acc.seq(Kpi::cost(steps[t as usize].setup))
                });
                pareto_insert(&mut priced, v, tags);
            }
            fronts[pi].push(
                priced
                    .into_iter()
                    .map(|(value, steps)| Priced { value, steps })
                    .collect(),
            );
        }
    }
    if log {
        println!("\nSearch: {labels} labels created");
        // Aside: the same search with the rule "time only, add" = classic shortest path
        let q = qty(TUBE, assemblies);
        let net = build_net(states, steps, |s| Tropical(kpi(s, q, assemblies).days));
        let fr = pareto_search(
            &net,
            &[(net.node(RAW, MARKET), Tropical(0.0))],
            |e| check(&steps[e.tag as usize], TUBE).is_ok(),
            64,
        );
        let t = fr.at(net.node(INSPECTED, 4));
        let kpi_front = &fronts[TUBE][1];
        println!(
            "Tube → Delta Finishing: shortest path (Tropical) = {:.1} days, 1 solution; \
                  Kpi Pareto front = {} solutions, fastest {:.1} days",
            t[0].value.0,
            kpi_front.len(),
            kpi_front
                .iter()
                .map(|c| c.value.days)
                .fold(f64::INFINITY, f64::min)
        );
    }

    // Step 6: combine (⊗ of the parts, bundling, assembly, shipping)
    let mut front: Vec<(Kpi, Offer)> = Vec::new();
    for (mi, &m) in ASSEMBLY_SITES.iter().enumerate() {
        let pm = &PARTNERS[m as usize];
        if !pm.iso9001 || !pm.nda {
            if log {
                println!(
                    "Assembly site {:<18} rejected (ISO 9001/NDA missing)",
                    pm.name
                );
            }
            continue;
        }
        let opts: Vec<Vec<Priced>> = (0..PARTS.len()).map(|pi| fronts[pi][mi].clone()).collect();
        let (d, e, p) = leg(m, CUSTOMER);
        let shipping = Kpi::new(d, e, p, f64::INFINITY);
        let res = combine(&opts, 1_000_000, |pick| {
            let mut v = pick[0].value;
            for c in &pick[1..] {
                v = v.par(c.value);
            }
            Some(
                v.seq(Kpi::cost(-savings(steps, pick.iter().copied())))
                    .seq(assembly_kpi(assemblies))
                    .seq(shipping),
            )
        })
        .unwrap();
        for (v, ch) in res {
            let parts = ch
                .iter()
                .enumerate()
                .map(|(pi, &ci)| opts[pi][ci].clone())
                .collect();
            pareto_insert(
                &mut front,
                v,
                Offer {
                    value: v,
                    site: m,
                    parts,
                },
            );
        }
    }
    let mut out: Vec<Offer> = front.into_iter().map(|(_, a)| a).collect();
    out.sort_by(|a, b| a.value.days.total_cmp(&b.value.days));
    out
}

fn describe(steps: &[Step], c: &Priced) -> String {
    c.steps
        .iter()
        .map(|&i| &steps[i as usize])
        .filter(|s| s.kind == Kind::Process)
        .map(|s| format!("{} @ {}", s.name, PARTNERS[s.a as usize].name))
        .collect::<Vec<_>>()
        .join(" → ")
}

fn brief(steps: &[Step], c: &Priced) -> String {
    let first = c
        .steps
        .iter()
        .map(|&t| &steps[t as usize])
        .find(|s| s.kind == Kind::Process)
        .unwrap();
    let mat = if first.name.contains("CFRP") {
        "CFRP"
    } else {
        "Al"
    };
    format!("{mat} @ {}", PARTNERS[first.a as usize].name)
}

fn fmt(k: &Kpi) -> String {
    format!(
        "{:5.1} days | {:>6.0} € | reliability {:4.1} % | bottleneck {:>3.0} asm/week",
        k.days,
        k.eur,
        100.0 * k.p_ok,
        k.cap
    )
}

// ── Step 7: capacity planning ──

struct Order {
    name: &'static str,
    assemblies: f64,
    due: f64,
    penalty: f64, // € per day late
}

#[rustfmt::skip]
const ORDERS: [Order; 5] = [
    Order { name: "A1 Pilot batch", assemblies: 20.0, due: 26.0, penalty: 800.0 },
    Order { name: "A2 City bikes",        assemblies: 30.0, due: 30.0, penalty: 500.0 },
    Order { name: "A3 Rush order",        assemblies: 10.0, due: 20.0, penalty: 2000.0 },
    Order { name: "A4 Series",             assemblies: 40.0, due: 42.0, penalty: 300.0 },
    Order { name: "A5 Spare parts",      assemblies: 15.0, due: 28.0, penalty: 600.0 },
];
const REJECT_PENALTY: f64 = 100_000.0;
const HORIZON: u32 = 120;

/// Machine group = (partner, process family). Capacity: 1 machine-day per day minus base load from the cache.
struct Resources {
    ids: HashMap<(u32, String), u32>,
    names: Vec<String>,
}

fn family(name: &str) -> String {
    name.split(' ').next().unwrap().to_string()
}

fn resources(p: &mut Planner, steps: &[Step]) -> Resources {
    let mut r = Resources {
        ids: HashMap::new(),
        names: Vec::new(),
    };
    let keys = steps
        .iter()
        .filter(|s| s.kind == Kind::Process)
        .map(|s| (s.a, family(&s.name)))
        .chain(ASSEMBLY_SITES.iter().map(|&m| (m, "Assembly".to_string())));
    for k in keys {
        if !r.ids.contains_key(&k) {
            let id = p.resource(1.0 - PARTNERS[k.0 as usize].load);
            r.names
                .push(format!("{} / {}", PARTNERS[k.0 as usize].name, k.1));
            r.ids.insert(k, id);
        }
    }
    r
}

/// Translates an offer into a planning option (DAG of operations).
fn as_option(
    p: &mut Planner,
    res: &Resources,
    steps: &[Step],
    order: u32,
    assemblies: f64,
    a: &Offer,
) {
    let opt = p.option(order, a.value.eur).unwrap();
    let mut ends = Vec::new();
    for (pi, c) in a.parts.iter().enumerate() {
        let q = qty(pi, assemblies);
        let (mut delay, mut prev): (f64, Option<u32>) = (0.0, None);
        for &t in &c.steps {
            let s = &steps[t as usize];
            match s.kind {
                Kind::Material | Kind::Transport => delay += s.days,
                Kind::Process => {
                    let r = res.ids[&(s.a, family(&s.name))];
                    let units = 7.0 * q / s.cap; // machine-days
                    let after: Vec<u32> = prev.into_iter().collect();
                    prev = Some(p.op(opt, r, units, delay + s.days, &after).unwrap());
                    delay = 0.0;
                }
            }
        }
        let after: Vec<u32> = prev.into_iter().collect();
        ends.push(if delay > 0.0 {
            p.op(opt, NO_RES, 0.0, delay, &after).unwrap()
        } else {
            prev.unwrap()
        });
    }
    let m = p
        .op(
            opt,
            res.ids[&(a.site, "Assembly".to_string())],
            7.0 * assemblies / ASSEMBLY_CAP,
            2.0,
            &ends,
        )
        .unwrap();
    p.op(opt, NO_RES, 0.0, leg(a.site, CUSTOMER).0, &[m])
        .unwrap();
}

fn report(title: &str, p: &Planner, plan: &Plan, offers: &[Vec<Offer>], steps: &[Step]) {
    println!("\n{title}");
    println!(
        "  Order                Asm    Due  | Tube                    | Assembly site     | finish   late       cost"
    );
    let (mut cost, mut lateness, mut penalty) = (0.0, 0.0, 0.0);
    for (o, a) in ORDERS.iter().enumerate() {
        match plan.choice[o] {
            None => println!(
                "  {:<20} {:>3} {:>6.0}  | rejected",
                a.name, a.assemblies, a.due
            ),
            Some(x) => {
                let k = p.options_of(o as u32).iter().position(|&y| y == x).unwrap();
                let offs = &offers[o][k];
                let late = plan.lateness(p, o as u32);
                let c = p.option_cost(x);
                cost += c;
                lateness += late;
                penalty += late * a.penalty;
                println!(
                    "  {:<20} {:>3} {:>6.0}  | {:<23} | {:<17} | {:>5.1} {:>6.1} d {:>9.0} €",
                    a.name,
                    a.assemblies,
                    a.due,
                    brief(steps, &offs.parts[TUBE]),
                    PARTNERS[offs.site as usize].name,
                    plan.finish[o],
                    late,
                    c
                );
            }
        }
    }
    println!(
        "  Total: cost {cost:.0} €, lateness {lateness:.1} days, penalties {penalty:.0} €, objective {:.0} €",
        plan.objective
    );
}

fn main() {
    // state category: raw → machined → surface-finished → inspected (forward only)
    let states = Category::chain(4);
    states.verify().unwrap();
    let steps = steps();

    // type check: an invalid order of steps cannot even be entered
    let mut probe = NetworkBuilder::<Kpi>::new(&states, 1);
    println!(
        "Type check 'anodising after inspection' (inspected → surface-finished): {:?}\n",
        probe
            .step(INSPECTED, FINISHED, 0, Kpi::unit(), 0)
            .unwrap_err()
    );

    // Constraint-Report
    println!("== Constraints (steps 3 + 4) ==");
    for (pi, part) in PARTS.iter().enumerate() {
        let mut c = [0usize; 4];
        for s in &steps {
            if let Err(r) = check(s, pi) {
                c[r as usize] += 1;
            }
        }
        println!(
            "{:<17} excluded: {:>3} capability, {:>3} certificate, {:>3} hand-over (NDA), {:>3} zone",
            part.name, c[0], c[1], c[2], c[3]
        );
    }

    // ── One order: steps 1–6 ──
    let assemblies = 20.0;
    let front = offers(&states, &steps, assemblies, true);
    println!(
        "\n== Pareto front: {} offers for {assemblies} bike frames ==",
        front.len()
    );
    println!(
        " #  Days      EUR  Rel.  | Tube                    | Dropout                 | Assembly site"
    );
    for (i, a) in front.iter().enumerate() {
        let v = a.value;
        println!(
            "{:>2} {:5.1} {:>8.0} {:4.1}% | {:<23} | {:<23} | {}",
            i + 1,
            v.days,
            v.eur,
            100.0 * v.p_ok,
            brief(&steps, &a.parts[TUBE]),
            brief(&steps, &a.parts[DROPOUT]),
            PARTNERS[a.site as usize].name
        );
    }

    let best = |key: &dyn Fn(&Kpi) -> f64| {
        (0..front.len())
            .min_by(|&a, &b| key(&front[a].value).total_cmp(&key(&front[b].value)))
            .unwrap()
    };
    let picks = [
        ("Fastest", best(&|k| k.days)),
        ("Cheapest", best(&|k| k.eur)),
        ("Most reliable", best(&|k| -k.p_ok)),
    ];
    for (title, i) in picks {
        let a = &front[i];
        println!("\n{title} (No. {}): {}", i + 1, fmt(&a.value));
        for (pi, c) in a.parts.iter().enumerate() {
            println!("  {:<17} {}", PARTS[pi].name, describe(&steps, c));
        }
        println!(
            "  {:<17} Bonding @ {} → shipped to {}",
            "Assembly", PARTNERS[a.site as usize].name, PARTNERS[CUSTOMER as usize].name
        );
        let e = savings(&steps, &a.parts);
        if e > 0.0 {
            println!("  {:<17} {:.0} € saved by combined shipping", "Bundling", e);
        }
    }

    // ── Step 7: several orders compete for the same capacities ──
    println!(
        "\n\n== Step 7: capacity planning across {} orders ==",
        ORDERS.len()
    );
    let mut p = Planner::new(HORIZON);
    let res = resources(&mut p, &steps);
    // availability cache: autoclave maintenance at Beta Composites on days 3–10
    let autoclave = res.ids[&(2, "Laminating".to_string())];
    p.reserve(autoclave, 3, 10, 1.0).unwrap();
    println!(
        "{} machine groups, maintenance: {} blocked on days 3–10",
        res.names.len(),
        res.names[autoclave as usize]
    );

    let mut catalog: Vec<Vec<Offer>> = Vec::new();
    for a in &ORDERS {
        let o = p.order(0.0, a.due, a.penalty, REJECT_PENALTY);
        let offs = offers(&states, &steps, a.assemblies, false);
        for x in &offs {
            as_option(&mut p, &res, &steps, o, a.assemblies, x);
        }
        println!(
            "  {:<20} {:>3} asm, due day {:>2}, {:>4.0} €/day late: {} offers",
            a.name,
            a.assemblies,
            a.due,
            a.penalty,
            offs.len()
        );
        catalog.push(offs);
    }

    // naive: every order takes its fastest stand-alone offer, scheduled by due date
    let mut seq: Vec<u32> = (0..ORDERS.len() as u32).collect();
    seq.sort_by(|&a, &b| ORDERS[a as usize].due.total_cmp(&ORDERS[b as usize].due));
    let naive_choice: Vec<Option<u32>> = (0..ORDERS.len() as u32)
        .map(|o| Some(p.options_of(o)[0]))
        .collect();
    let naive = p.evaluate(&seq, &naive_choice);
    report(
        "Naive (every order picks its fastest offer as if it were alone):",
        &p,
        &naive,
        &catalog,
        &steps,
    );

    let plan = p.solve(50);
    report(
        "Planned (multi-start heuristic + local search, shared capacities):",
        &p,
        &plan,
        &catalog,
        &steps,
    );
    println!(
        "  Savings vs. naive: {:.0} €",
        naive.objective - plan.objective
    );

    // bottlenecks
    println!("\nMachine-group utilisation on days 0–30 (planned):");
    let mut util: Vec<(f64, usize)> = (0..res.names.len())
        .map(|r| {
            let cap = p.capacity(r as u32, 0, 30);
            (
                if cap > 0.0 {
                    plan.used(r as u32, 0, 30) / cap
                } else {
                    0.0
                },
                r,
            )
        })
        .filter(|x| x.0 > 0.0)
        .collect();
    util.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    for (u, r) in util.iter().take(6) {
        println!("  {:<38} {:5.1} %", res.names[*r], 100.0 * u);
    }
}
