# lawvereco – An Introduction for Beginners

*Copyright (c) 2026 Nick Dinges · License: Mozilla Public License 2.0 (see `LICENSE`)*
*Deutsche Fassung: [EINFUEHRUNG.md](EINFUEHRUNG.md)*

This guide explains the **lawvereco** library so that anyone with high-school mathematics (roughly German *Abitur* / A-level / end of high school) can understand and use it. You only need to program in *one* of the five languages (Python, PHP, Go, C#, Rust). All examples are written in Python because it is the easiest to read. The code looks almost the same in the other languages (see chapter 8).

## Why is it called "lawvereco"?

Say it as **"Lawvere & Co."**. F. William Lawvere was the mathematician who noticed in 1973 that distances (like travel times) behave like the arrows of a category: you can chain them, and chaining them adds them up. This library builds on exactly that idea. Lawvere is the inspiration, and the library is "his idea and company". The name also contains **co-design**, the engineering method the solver follows, and **"co-"**, which in category theory marks the "mirror-image" version of a concept. For the mathematical background see [THEORY.md](THEORY.md).

---

## Contents

1. [What is it about?](#1-what-is-it-about)
2. [The core idea in one picture: Lego for supply chains](#2-the-core-idea-in-one-picture-lego-for-supply-chains)
3. [Maths you already know: composition of functions](#3-maths-you-already-know-composition-of-functions)
4. [Categories – objects, arrows, composition](#4-categories--objects-arrows-composition)
5. [Functors and natural transformations](#5-functors-and-natural-transformations)
6. [From principle to manufacturing: calculation rules and the Pareto front](#6-from-principle-to-manufacturing-calculation-rules-and-the-pareto-front)
7. [Many orders, limited machines: capacity planning](#7-many-orders-limited-machines-capacity-planning)
8. [Installation and first steps in all five languages](#8-installation-and-first-steps-in-all-five-languages)
9. [The big example: a bike frame](#9-the-big-example-a-bike-frame)
10. [Overview of all functions](#10-overview-of-all-functions)
11. [Limitations and common errors](#11-limitations-and-common-errors)
12. [Glossary](#12-glossary)

---

## 1. What is it about?

There are almost always many ways to fulfil a manufacturing order. A part can be made by different partners, with different processes (milling, 3D printing, laminating) and from different materials. In between there are transports. Each variant takes a different amount of time, costs a different amount and has a different reliability.

lawvereco answers three questions:

| Question | Building block in lawvereco |
|---|---|
| Which work steps fit together at all? | **Categories** (chapters 4–5) |
| Which routes are *good trade-offs* between time, cost and risk? | **Pareto search** (chapter 6) |
| How do I distribute *several* orders across machines that do not have unlimited time? | **Capacity planning** (chapter 7) |

---

## 2. The core idea in one picture: Lego for supply chains

Think of every work step as a **box with one input and one output**:

```
  [aluminium block] ──milling──▶ [milled part] ──anodising──▶ [finished-surface part]
```

You may only plug two boxes together if **the output of the first matches the input of the second**. The result is again a box, just a bigger one. This is how the whole supply chain is built from many small steps. A nonsensical order (for example "inspect first, then mill") cannot even be assembled.

Each box also carries a **number** (e.g. duration in days). When boxes are plugged together, the numbers are combined according to a **calculation rule**:

| Metric | Steps one after another | Steps at the same time (parallel) |
|---|---|---|
| Time | add: 2 days + 1 day = 3 days | maximum: the slower branch decides |
| Cost | add | add |
| Reliability | multiply: 90 % · 80 % = 72 % | multiply |
| Capacity | minimum (the bottleneck counts) | minimum |

The blueprint always stays the same; only the calculation rule changes. This separation is exactly what the mathematics of **category theory** makes possible.

---

## 3. Maths you already know: composition of functions

From school you know the **composition** of two functions:

$$ (g \circ f)(x) = g(f(x)) $$

It is read as "g after f": **first f, then g**. For example with f(x) = x + 2 and g(x) = 3x:

$$ (g \circ f)(1) = g(f(1)) = g(3) = 9 $$

Three properties of composition are crucial:

1. **Matching domains:** g ∘ f only makes sense if f produces values that g can process.
2. **Associativity:** with three functions the brackets do not matter: h ∘ (g ∘ f) = (h ∘ g) ∘ f. So you can simply write "h ∘ g ∘ f".
3. **Identity:** the function id(x) = x changes nothing: f ∘ id = f and id ∘ f = f.

Category theory takes **exactly these three properties** and forgets everything else. It no longer has to be about numbers or functions. It is about *any kind of things* and *any kind of transitions* between them, as long as the three rules hold.

> **Important for the library:** `compose(g, f)` always means g ∘ f, i.e. **first f, then g**, exactly as at school.

---

## 4. Categories – objects, arrows, composition

### 4.1 Definition in plain words

A **category** consists of

- **objects** (points, e.g. manufacturing states such as "raw", "milled", "inspected"),
- **arrows** (also called *morphisms*) from one object to another (e.g. the work step "milling" from "raw" to "milled"),
- a **composition** of arrows whenever the end of one is the start of the other,
- an **identity arrow** at every object ("do nothing"),

and **associativity** and the **identity rule** from chapter 3 hold.

In lawvereco, objects and arrows are simply **numbers** (0, 1, 2, …). That sounds dry, but it is the reason for the high speed: the computer does not have to manage complicated objects, only numbers in a table.

### 4.2 First example: the clock with 4 hours

Imagine a clock with only 4 hours (0, 1, 2, 3; after 3 comes 0 again). It has a single object ("the clock") and four arrows: "turn forward by 0, 1, 2 or 3 hours". Turning 3 hours and then 1 hour gives 4 hours, which is 0 again. This is arithmetic *modulo 4*.

```python
from lawvereco import Builder

b = Builder()
o = b.object()                                         # a single object
g = [b.id(o)] + [b.morphism(o, o) for _ in range(3)]   # g[k] = "turn forward k hours"
for i in range(4):
    for j in range(4):
        b.compose(g[i], g[j], g[(i + j) % 4])          # i hours after j hours
clock = b.build()
clock.verify()                                         # checks the laws
print(clock.compose(g[1], g[3]))                       # → 0
```

What happens here?

- `b.object()` creates an object. Its identity arrow is created **automatically**; `b.id(o)` returns it.
- `b.morphism(a, b)` creates an arrow from a to b and returns its number.
- `b.compose(g, f, h)` records: "g after f gives h".
- `b.build()` produces the finished, immutable category.
- `verify()` checks that all required compositions are recorded and that associativity holds. If something is missing you get an error, and that is intended: mistakes in the model show up immediately.

### 4.3 Second example: manufacturing states (the "chain")

For manufacturing we need a particularly simple category: states in a fixed order, and you may only move **forward**.

```
  raw (0) ──▶ machined (1) ──▶ surface-finished (2) ──▶ inspected (3)
```

From every state to every *later* state there is exactly one arrow; there are none going backwards. lawvereco builds this category with a single command:

```python
from lawvereco import Category
states = Category.chain(4)       # raw → machined → surface-finished → inspected
```

Later the library checks every work step against this category. A step "inspected → surface-finished" (i.e. anodising *after* inspection) is rejected because no such arrow exists.

### 4.4 How the category is stored in memory

For the curious: a finished category is stored in **one single contiguous block of memory**, like one long row of numbers:

```
[ source of each arrow | target of each arrow | identities | sorted arrows | composition table ]
```

This has two advantages:

- **Fast:** a lookup takes a few nanoseconds.
- **Hardly any memory fragmentation:** memory is not split into many small pieces.

The composition table is a *hash table*: a formula computes directly from the numbers of g and f where the result is stored.

---

## 5. Functors and natural transformations

### 5.1 Functor = structure-preserving translation

A **functor** translates one category into another: every object gets an image object, every arrow an image arrow. Composition must be **preserved**:

$$ F(g \circ f) = F(g) \circ F(f) \qquad \text{and} \qquad F(\mathrm{id}) = \mathrm{id} $$

**Example "even/odd":** we translate the 4-hour clock into a 2-hour clock by only remembering whether the number of hours is even (0) or odd (1). This is a functor, because "even + odd = odd" holds both before and after the translation.

```python
from lawvereco import Functor
F = Functor(clock, parity, [0], [0, 1, 0, 1])   # arrow 0→0, 1→1, 2→0, 3→1
```

The functor is **checked when it is created**. If the translation were not structure-preserving (for example `[0, 1, 1, 1]`), the library would report an error.

**What is it good for in practice?** The partners' data come in different formats. A translation between two data formats can be described as a functor. Then it is guaranteed that no relationships are lost in translation.

### 5.2 Natural transformation = switching between two translations

If you have two functors F and G between the same categories, you can ask whether you can switch "smoothly" from F to G. A **natural transformation** picks, for every object, an arrow from F(object) to G(object). Every "square" must commute:

```
  F(a) ──F(f)──▶ F(b)
   │              │
  α_a            α_b        Condition:  G(f) ∘ α_a  =  α_b ∘ F(f)
   ▼              ▼
  G(a) ──G(f)──▶ G(b)
```

In lawvereco: `NatTrans(F, G, components)`. Again the condition is checked on creation. You do not need this tool to get started with manufacturing planning. It is intended for advanced data models.

---

## 6. From principle to manufacturing: calculation rules and the Pareto front

### 6.1 The network

We now combine **state** and **location**: a node in the network is a pair such as "raw, in the warehouse" or "finished, at Mill North". There are two kinds of edges:

- **Process step** (`step`): changes the state at one location, e.g. "milling at Mill North: raw → finished". It is checked against the state category.
- **Transport** (`transport`): changes the location; the state stays the same.

Each edge carries a **metric** (`Kpi` in the code): days, euros, reliability, capacity.

### 6.2 What is a Pareto front?

Suppose there are two routes:

| Route | Days | Cost |
|---|---|---|
| via Mill North | 5 | €500 |
| via Mill South | 9 | €310 |

Neither is better in *every* respect: North is faster, South is cheaper. Both are therefore **good trade-offs**. A third route with 10 days and €600, on the other hand, would be worse than North in every respect. It is said to be **dominated**, and it is dropped.

> **Pareto front** = the set of all solutions that are not beaten by any other solution in *all* criteria.

It is named after the economist Vilfredo Pareto. The library always returns this front rather than a single "best" solution. The decision ("Do we want fast or cheap?") stays with a human, but it is well prepared.

### 6.3 Example in code

```python
import math
from lawvereco import Category, Kpi, NetworkBuilder, pareto_search

RAW, DONE = 0, 1                        # states
WAREHOUSE, NORTH, SOUTH = 0, 1, 2       # locations
states = Category.chain(2)              # raw → done

nb = NetworkBuilder(states, 3)          # 3 locations
#              state  from       to         Kpi(days, euros, reliability, capacity)  tag
nb.transport(RAW,  WAREHOUSE, NORTH,     Kpi(1,  50, 1, math.inf), 0)
nb.transport(RAW,  WAREHOUSE, SOUTH,     Kpi(2,  30, 1, math.inf), 1)
nb.step(RAW, DONE, NORTH,                Kpi(3, 400, 1, math.inf), 2)   # fast, expensive
nb.step(RAW, DONE, SOUTH,                Kpi(5, 250, 1, math.inf), 3)   # slow, cheap
nb.transport(DONE, NORTH, WAREHOUSE,     Kpi(1,  50, 1, math.inf), 4)
nb.transport(DONE, SOUTH, WAREHOUSE,     Kpi(2,  30, 1, math.inf), 5)
net = nb.build()

front = pareto_search(net,
                      [(net.node(RAW, WAREHOUSE), Kpi.unit())],   # start: raw in the warehouse
                      lambda edge: True,                          # all edges allowed
                      16)                                         # at most 16 solutions per node
for c in front.at(net.node(DONE, WAREHOUSE)):                      # goal: done, in the warehouse
    print(c.value.days, "days,", c.value.eur, "€")
```

Output (sorted):

```
B) Offer: 5 days, 500 €
B) Offer: 9 days, 310 €
```

The last number on each edge (0, 1, 2, …) is a freely chosen **tag**. It lets you find out later which of your business data belongs to an edge.

### 6.4 Constraints

The third argument of `pareto_search` is a function that returns `True` (allowed) or `False` (forbidden) for every edge. With it you express rules such as

- "this partner does not hold the EN 9100 certificate",
- "there is no non-disclosure agreement (NDA) between these two partners",
- "dual-use parts must not leave the EU".

### 6.5 Swapping the calculation rule: the shortest path as a special case

If you replace `Kpi` with `Tropical` (a single number, e.g. only the days, which are added), *the same* search returns exactly **one** route: the shortest one. The well-known "shortest path" (as in a sat-nav) is therefore a special case of the more general method.

```
B) Shortest path: 5 days
```

### 6.6 Combining several parts

If a product consists of several parts (bill of materials), you first compute the Pareto front for each part. Then `combine` picks one variant per part and again keeps only the good trade-offs. For parts made in parallel the "side by side" rule (`par`) applies: time is the **maximum**, costs are **added**.

---

## 7. Many orders, limited machines: capacity planning

### 7.1 The problem

The Pareto search looks at each order **on its own**. In reality, several orders compete for the same machines. If every order picks its "fastest" route, in the end they all queue at the same machine and finish late.

### 7.2 The model

| Term | Meaning | Example |
|---|---|---|
| **Resource** | machine group with a capacity per day | "Mill North: 1 machine-day per day" |
| **Reservation** | capacity that is already taken | "autoclave in maintenance on days 3–10" |
| **Order** | has a due date and a penalty per day of delay | "due on day 20, €2,000 per day" |
| **Option** | a delivery alternative with fixed costs | an offer from the Pareto front |
| **Operation** | one work step of an option: first wait (`delay`), then work on a resource (`units`) | "2 days of transport, then 3.5 machine-days of milling" |

**The water-glass model:** imagine each day's capacity as a glass. An order pours its work into it. When a day's glass is full, the rest overflows into the next day. Waiting times thus arise by themselves, without having to be estimated.

**The goal:** the sum of costs and contractual penalties should be as small as possible. An order that cannot be delivered at all is charged a (high) rejection penalty.

### 7.3 Why is this hard?

With 5 orders, each with 8 offers (plus "reject"), and all possible sequences, there are

$$ 5! \cdot 9^5 = 120 \cdot 59\,049 \approx 7.1 \text{ million} $$

possibilities. With 20 orders there would be more than any computer could ever try. Experts call such problems **NP-hard**.

lawvereco therefore solves it with a **heuristic**, i.e. a clever approximation method:

1. **Four starting solutions** are generated:
   - "most urgent order first" in three variants: each time the currently best, the cheapest or the fastest offer,
   - "regret": the order that would lose the most if it did not get its preferred offer goes first.
2. Each starting solution is improved by **local search**. Small changes are tried, and every improvement is kept:
   - switch the offer of an order,
   - swap two orders in the sequence,
   - move an order and switch its offer at the same time.
3. The best of the four solutions wins.

Two tricks keep this fast. A move changes the plan only from some position in the sequence onwards, so the planner remembers intermediate states and re-computes only the rest. Swaps and moves only look at positions up to 10 places away. On random test instances with 8 options per order, the Rust version needs about 0.1 s for 20 orders, 0.5 s for 40, 1.7 s for 80 and 11 s for 160 (`cargo run --release --example scaling`). With `solve_with_budget(rounds, max_evaluations)` you can cap the running time; the result is then still a valid, possibly slightly worse plan.

For **small** problems there is also `solve_exact`, which really tries all possibilities. It lets you check the heuristic, and the included tests do exactly that.

### 7.4 Example: two orders, one milling machine

```python
from lawvereco import NO_RES, Planner

p = Planner(30)                       # planning horizon: 30 days
mill = p.resource(1.0)                # 1 machine-day per day

x = p.order(0, 4, 100, 99999)         # order X: from day 0, due day 4, €100 per day late
ox = p.option(x, 1000)                #   only option: costs €1000
p.op(ox, mill, 4, 0)                  #   needs 4 machine-days on the mill

y = p.order(0, 5, 500, 99999)         # order Y: due day 5, €500 per day late
oy = p.option(y, 800)                 #   option 1: own mill, €800
p.op(oy, mill, 3, 0)                  #     3 machine-days
oy_ext = p.option(y, 1500)            #   option 2: external supplier, €1500
p.op(oy_ext, NO_RES, 0, 4)            #     4 days waiting, no machine needed

plan = p.solve(20)                    # at most 20 improvement rounds
```

Output:

```
C) Order X: own mill, finished on day 7, late by 3 days
C) Order Y: own mill, finished on day 3, late by 0 days
C) Total cost incl. penalties: 2100 €
```

**Check the result:** Y goes on the mill first (days 0–3), then X (days 3–7). X is 3 days late, which costs 3 · €100 = €300 in penalties. That makes 1000 + 800 + 300 = €2,100 in total. The alternatives are more expensive:

- **Y external:** 1000 + 1500 = €2,500.
- **X first, then Y:** Y would be 2 days late, which costs 1000 + 800 + 1000 = €2,800.

So it pays to let the order with the smaller penalty wait.

> **Important:** the operations of an option must be created **directly after** `option(...)`, before the next option starts.

---

## 8. Installation and first steps in all five languages

All five versions have the same structure and the same functions, and they produce **character-for-character identical output** for the examples. Pick the language you know.

| Language | Requirement | Tests | Quick start | Big example |
|---|---|---|---|---|
| Python | Python ≥ 3.10 | `cd python && python3 -m unittest discover -s tests` | `python3 examples/quickstart.py` | `python3 examples/bike.py` |
| PHP | PHP ≥ 8.2 (examples: 8.3, mbstring) | `cd php && php tests/run.php` | `php examples/quickstart.php` | `php examples/bike.php` |
| Go | Go ≥ 1.22 | `cd go && go test ./...` | `go run ./examples/quickstart` | `go run ./examples/bike` |
| C# | .NET 8 SDK | `cd csharp && dotnet run --project Tests` | `dotnet run --project Quickstart` | `dotnet run --project Bike` |
| Rust | Rust ≥ 1.85 (edition 2024) | `cd rust && cargo test` | `cargo run --example quickstart` | `cargo run --release --example bike` |

No version needs external packages. Using it in your own project:

- **Python:** copy the folder `python/lawvereco` into your project or run `pip install ./python`, then `from lawvereco import …`.
- **PHP:** `require 'php/src/autoload.php';` or via Composer (`composer.json` is included), then `use Lawvereco\…;`.
- **Go:** module `github.com/NickDinges/lawvereco/go` (adjust the path in `go/go.mod` to your own repository).
- **C#:** project reference to `csharp/Lawvereco/Lawvereco.csproj`, then `using Lawvereco;`.
- **Rust:** `lawvereco = { path = "rust" }` in `Cargo.toml`, then `use lawvereco::…;`.

### Naming differences between the languages

The functions have the same names everywhere, just in each language's usual style:

| Python / Rust | PHP | Go | C# |
|---|---|---|---|
| `pareto_search` | `Solve::paretoSearch` | `ParetoSearch` | `Solve.ParetoSearch` |
| `Builder` | `Builder` | `NewBuilder(…)` | `Category.Builder` |
| `planner.order(…)` | `$p->order(…)` | `p.Order(…)` | `p.Order(…)` |
| `planner.option(…)` | `$p->option(…)` | `p.Option(…)` | `p.Option(…)` |
| `planner.op(…)` | `$p->op(…)` | `p.Op(…)` | `p.Op(…)` |
| `NO_RES` | `Planner::NO_RES` | `NoRes` | `Planner.NoRes` |
| rejected: `None` | `null` | `Rejected` (−1) | `null` |
| errors: `CategoryError` | `CategoryException` | `error` return value | `CategoryException` |

---

## 9. The big example: a bike frame

The `bike` example runs through a realistic scenario. **All partners, prices and times in it are fictitious; the partners are simply called Alpha to Eta.**

**Product:** 20 bike frames. Each frame consists of

- 1 main tube (either laminated carbon fibre (CFRP) or milled and anodised aluminium),
- 2 aluminium dropouts (the parts that hold the rear wheel),
- and a bonding jig that is needed once (3D-printed or milled).

At the end the parts are bonded (assembly) and shipped to the customer.

**The pipeline in 7 steps:**

| Step | What happens | Where in the code |
|---|---|---|
| 1 Find candidates | Pareto search per part | `pareto_search` |
| 2 Availability | partner utilisation increases the lead time | function `kpi` |
| 3 Hand-overs | parts are only passed between partners with an NDA | function `check` |
| 4 Zones | the customer wants EU-only sourcing for tube and dropouts | function `check` |
| 5 Pricing | set-up costs are added | `Kpi.cost(setup)` |
| 6 Combining | merge parts; shared shipments are paid only once | `combine`, `savings` |
| 7 Capacity planning | 5 orders share the machines | `Planner` |

**How to read the output:**

1. **Type check:** the library rejects "anodising after inspection".
2. **Constraints:** for each part the output shows how many possibilities are dropped and why (capability, certificate, hand-over, zone). For example, "Epsilon Precision" (Switzerland) is dropped by the EU-only rule, and "Eta Works" because it has no NDA.
3. **Pareto front:** 8 good offers remain for a single order, from the fastest (CFRP tube, 19.2 days, €10,430) to the cheapest (all aluminium from Gamma Machining, 23.6 days, €7,580).
4. **Step 7:** five orders run at the same time.
   - **Naive:** every order takes its fastest offer. Then they all queue at the CFRP partner, and the objective reaches €70,470.
   - **Planned:** the planner spreads the orders across different partners and reaches €57,977. It **saves about €12,500** and delivers the rush order on time.
5. **Utilisation:** the list shows the bottlenecks, i.e. which machine groups are busiest in the first 30 days.

**Try it yourself:** in `bike.py`, change for example the due date of the rush order or the utilisation (`load`) of a partner, and watch how the plan changes.

---

## 10. Overview of all functions

Written here in Python style.

### Categories (`category`)

| Function | Meaning |
|---|---|
| `Builder()` | start a new blueprint |
| `.object()` | create an object (its identity is created automatically) |
| `.morphism(a, b)` | create an arrow a → b |
| `.compose(g, f, h)` | record: g ∘ f = h |
| `.id(a)` | identity arrow of a |
| `.build()` | produce the finished category |
| `cat.compose(g, f)` | look up g ∘ f (`None` if not defined) |
| `cat.src(f)`, `cat.dst(f)` | start and end object of an arrow |
| `cat.hom(a, b)` | all arrows from a to b |
| `cat.out(a)` | all arrows starting at a |
| `cat.verify()` | check the laws (error if violated) |
| `cat.op()` | opposite category (all arrows reversed) |
| `Category.product(C, D)` | product category C × D |
| `Category.chain(n)` | chain 0 → 1 → … → n−1 |
| `Functor(C, D, obj, mor)` | create and check a functor |
| `Functor.identity(C)`, `Functor.compose(G, F)` | identity, composition G ∘ F |
| `NatTrans(F, G, components)` | create and check a natural transformation |
| `NatTrans.vertical(β, α)` | composition β · α |

### Pareto search (`solve`)

| Function | Meaning |
|---|---|
| `Kpi(days, euros, reliability, capacity)` | metric with the rules from chapter 2 |
| `Kpi.unit()`, `Kpi.cost(euros)` | "nothing" and pure cost |
| `Tropical(number)` | a single number, added, smaller is better |
| `a.seq(b)`, `a.par(b)`, `a.leq(b)` | one after another, side by side, "at least as good as" |
| `NetworkBuilder(states, locations)` | start a network |
| `.step(from, to, location, value, tag)` | process step (checked against the states) |
| `.transport(state, loc_a, loc_b, value, tag)` | transport |
| `.build()` | finish the network |
| `net.node(state, location)` | node number |
| `pareto_search(net, starts, allowed, max)` | compute Pareto fronts |
| `fronts.at(node)` | list of solutions (`value`, `path`) |
| `fronts.truncated()` | how many solutions were dropped because `max` was reached (0 = complete) |
| `pareto_insert(list, value, entry)` | add an entry to a front |
| `combine(options, limit, evaluate)` | bill-of-materials combinations |

### Capacity planning (`plan`)

| Function | Meaning |
|---|---|
| `Planner(horizon_days)` | new planning problem |
| `.resource(per_day)` | create a resource |
| `.reserve(r, from, to, per_day)` | block capacity (maintenance, other jobs) |
| `.capacity(r, from, to)` | available capacity |
| `.order(release, due, penalty_per_day, reject_penalty)` | create an order |
| `.option(order, cost)` | create a delivery alternative |
| `.op(option, resource, units, delay, predecessors)` | create a work step (`NO_RES` = no machine) |
| `.evaluate(sequence, choice)` | evaluate one specific assignment |
| `.solve(rounds)` | heuristic |
| `.solve_with_budget(rounds, max_evaluations)` | heuristic with a cap on the running time |
| `.solve_exact(limit)` | exact solution (small problems only) |
| `plan.objective`, `plan.choice`, `plan.finish` | result: objective value, chosen options, finish times |
| `plan.lateness(p, order)`, `plan.used(r, from, to)` | delay, utilisation |

---

## 11. Limitations and common errors

**Deliberate simplifications:**

- The **zone and export rules** in the example are heavily simplified and are **not a legal assessment**.
- **Reliabilities** are fixed numbers. Real failure probabilities (stochastics) are not modelled yet.
- **Feedback loops** (e.g. "the jig must be printed first") are modelled as an additional part of the bill of materials, not as a true loop.
- **The heuristic finds very good plans, but they are not guaranteed to be optimal.** For small problems you can check with `solve_exact`.
- **Speed:** Python and PHP are roughly 10–25 times slower than Rust and Go (measured with the `stress` example). For several hundred orders, use one of the compiled languages or `solve_with_budget`.

**Common error messages:**

| Message | Cause | Fix |
|---|---|---|
| `missing composite` | a composition g ∘ f is missing | record it with `compose(g, f, h)` |
| `conflict` | two different results were recorded for g ∘ f | remove the duplicate entry |
| `illegal step` | a process step runs "backwards" in the state category | check the order of the states |
| `functor composition` / `naturality` | the translation is not structure-preserving | check the arrow mapping |
| `mismatch` in the planner | an operation does not belong to the most recently created option, or a predecessor comes from another option | create operations directly after their option |
| `combination too large` | too many combinations | raise the limit or make the fronts smaller |

---

## 12. Glossary

| Term | Explanation |
|---|---|
| **Associativity** | brackets do not matter: (h ∘ g) ∘ f = h ∘ (g ∘ f) |
| **Category** | objects + arrows + composition + identities, with the associativity and identity laws |
| **Composition (∘)** | doing one thing after another: g ∘ f means "first f, then g" |
| **Dominated** | solution A dominates B if A is worse in no criterion and better in at least one |
| **Functor** | structure-preserving translation between two categories |
| **Heuristic** | approximation method that quickly finds good (not guaranteed best) solutions |
| **Identity** | the "do nothing" arrow; it changes nothing when composed |
| **Kpi** | bundle of metrics: days, euros, reliability, capacity |
| **Local search** | try small changes and keep the improvements |
| **Morphism** | another word for arrow |
| **Natural transformation** | a "smooth" transition between two functors |
| **NP-hard** | class of problems for which no fast exact method is known |
| **Pareto front** | all solutions that are not dominated by any other |
| **Resource** | machine group with a limited capacity per day |
| **Tropical** | calculation rule "one number, add, smaller is better"; yields the shortest path |

---

*lawvereco – Copyright (c) 2026 Nick Dinges. This software is licensed under the Mozilla Public License 2.0. The full text is in the file `LICENSE` and online at https://mozilla.org/MPL/2.0/.*
