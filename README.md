# lawvereco

[![CI](https://github.com/NickDinges/lawvereco/actions/workflows/ci.yml/badge.svg)](https://github.com/NickDinges/lawvereco/actions/workflows/ci.yml)
[![License: MPL 2.0](https://img.shields.io/badge/License-MPL_2.0-brightgreen.svg)](LICENSE)
![Languages](https://img.shields.io/badge/Rust%20·%20Go%20·%20C%23%20·%20Python%20·%20PHP-5%20languages-blue)

**Category theory that plans real supply chains.** A minimal, allocation-free category-theory core, a multi-criteria Pareto solver and a capacity planner for distributed manufacturing – implemented five times, in Rust, Go, C#, Python and PHP, with byte-identical results.

*Deutsch: [README.de.md](README.de.md) · [Live demo](https://nickdinges.github.io/lawvereco/demo/) · [Beginner's guide](docs/INTRODUCTION.md) · [Theory](docs/THEORY.md)*

![Pareto front of the bike-frame example: delivery time versus cost](docs/assets/pareto.svg)

## Why "lawvereco"?

Say it as **"Lawvere & Co."** The name is a pun with three readings:

- **Lawvere & Co.** – In 1973 the mathematician F. William Lawvere noticed that distances behave like the arrows of a category: you can chain them, and chaining adds them up ("+" is composition, "≤" says which is better). Every calculation rule in this library – days, euros, reliability, capacity – is a small cousin of that idea. Lawvere is the inspiration; the library is "his idea and company".
- **Co-design** – the solver follows the monotone *co-design* approach of Censi and Zardini: requirements and resources are ordered, and the answer is a set of Pareto-optimal trade-offs rather than one number.
- **"co-"** – in category theory the prefix *co-* marks the mirror-image notion (product/coproduct, limit/colimit). The library can build the opposite category of any finite category.

The full story is in [docs/THEORY.md](docs/THEORY.md#why-lawvereco).

## What it does

| Building block | Question it answers |
|---|---|
| **Categories, functors, natural transformations** | Do these pieces fit together? Laws are checked when an object is built, so a bad table fails early. |
| **Pareto search** (`solve`) | Which routes through a network of partners and process steps are *not beaten* on time, cost, reliability and capacity? The calculation rule is a plug-in; shortest path is the special case with one number. |
| **Capacity planning** (`plan`) | Several orders compete for the same machines – who gets which offer and when? Multi-start heuristic with local search, plus an exact solver for small cases. |

## Ten-line quick start (Python)

```python
from lawvereco import Category, NetworkBuilder, Kpi, pareto_search
INF = float("inf"); RAW, DONE = 0, 1; WH, NORTH, SOUTH = 0, 1, 2

nb = NetworkBuilder(Category.chain(2), 3)                  # states raw → done, 3 locations
nb.transport(RAW, WH, NORTH, Kpi(1, 50, 1, INF), 0);  nb.transport(RAW, WH, SOUTH, Kpi(2, 30, 1, INF), 1)
nb.step(RAW, DONE, NORTH, Kpi(3, 400, 1, INF), 2);    nb.step(RAW, DONE, SOUTH, Kpi(5, 250, 1, INF), 3)
nb.transport(DONE, NORTH, WH, Kpi(1, 50, 1, INF), 4); nb.transport(DONE, SOUTH, WH, Kpi(2, 30, 1, INF), 5)
net = nb.build()
front = pareto_search(net, [(net.node(RAW, WH), Kpi.unit())], lambda e: True, 16)
for c in sorted(front.at(net.node(DONE, WH)), key=lambda c: c.value.days):
    print(f"{c.value.days:.0f} days, {c.value.eur:.0f} €")
```

```
5 days, 500 €
9 days, 310 €
```

Both offers survive because neither is faster *and* cheaper than the other. That is a Pareto front.

## The flagship example: 20 bike frames, 7 partners, 5 orders

`bike` walks through the whole pipeline "search first, then price": typed process steps, capability/certificate/NDA/zone constraints, a Pareto search per sub-part, combination of bills of materials with shipping bundles, and finally capacity planning across five competing orders. All partners and numbers are fictitious.

- **One order:** 8 Pareto offers, from the fastest (CFRP tube, 19.2 days, €10,430) to the cheapest (aluminium, 23.6 days, €7,580).
- **Five orders at once:** if every order naively takes its fastest offer, they all queue at the carbon-fibre partner – objective €70,470. The planner spreads the load and reaches **€57,977, about €12,500 less**, with the rush order on time.

Try it without installing anything in the **[live demo](https://nickdinges.github.io/lawvereco/demo/)**: it runs the Python library in your browser (Pyodide), and sliders change a due date, partner utilisation and an EU-only rule.

## Run it

| Language | Tests | Quick start | Flagship example |
|---|---|---|---|
| Python ≥ 3.10 | `cd python && python3 -m unittest discover -s tests` | `python3 examples/quickstart.py` | `python3 examples/bike.py` |
| PHP ≥ 8.2 | `cd php && php tests/run.php` | `php examples/quickstart.php` | `php examples/bike.php` |
| Go ≥ 1.22 | `cd go && go test ./...` | `go run ./examples/quickstart` | `go run ./examples/bike` |
| C# / .NET 8 | `cd csharp && dotnet run --project Tests` | `dotnet run --project Quickstart` | `dotnet run --project Bike` |
| Rust ≥ 1.85 | `cd rust && cargo test` | `cargo run --example quickstart` | `cargo run --release --example bike` |

No external dependencies in any language.

## Design

- **Fast.** `compose` is a hash lookup in one flat buffer: 3–8 ns in Rust, Go and C#, no allocation. Python and PHP use the same data layout and are roughly 10–25× slower, as expected for interpreters.
- **Little memory fragmentation.** Every category is one contiguous block `[src | dst | ident | perm | table]`, networks are CSR arrays, search labels live in an arena, and the planner uses an undo log and prefix snapshots instead of copying plans.
- **Simple interface.** Objects, arrows, locations and resources are plain integer IDs.
- **Checked mathematics.** Category laws, functoriality and naturality are verified on construction; the metric laws (associativity, unit, monotonicity, lax interchange) are property-tested with exact dyadic random values.

### Scaling of the capacity planner (Rust, random instances, 8 options per order)

| Orders | 20 | 40 | 80 | 160 |
|---|---|---|---|---|
| Time | ≈ 0.1 s | ≈ 0.5 s | ≈ 1.7 s | ≈ 11 s |

`cargo run --release --example scaling` reproduces it. `solve_with_budget(rounds, max_evaluations)` caps the running time and still returns a valid plan.

### Five languages, one result

`conformance/run.sh` runs the examples (including 24-order stress instances) in all five languages and compares the output byte for byte against golden files. Same random generator, same tie-breaking, same floating-point order – so a plan computed in a PHP web shop matches the one from a Rust backend.

## How it relates to other tools

lawvereco is deliberately small. If you need a full applied-category-theory environment, look at [Catlab.jl](https://github.com/AlgebraicJulia/Catlab.jl); for categorical databases, at [CQL](https://categoricaldata.net/); for industrial-scale scheduling with constraint programming, at [Google OR-Tools](https://developers.google.com/optimization). lawvereco sits in between: a dependency-free library you can drop into an existing Rust, Go, .NET, Python or PHP code base, with one coherent idea – ordered monoids – running from the category core to the planner.

## Documentation

- [docs/INTRODUCTION.md](docs/INTRODUCTION.md) – beginner's guide, high-school mathematics only (German: [EINFUEHRUNG.md](docs/EINFUEHRUNG.md))
- [docs/THEORY.md](docs/THEORY.md) – the mathematics, design decisions and references
- Per-language notes in `rust/`, `go/`, `csharp/`, `python/`, `php/`
- [CONTRIBUTING.md](CONTRIBUTING.md), [CHANGELOG.md](CHANGELOG.md), [SECURITY.md](SECURITY.md)

## Layout

```
rust/  go/  csharp/  python/  php/   the five implementations, each with tests and examples
conformance/                        cross-language golden-output check
demo/                               browser demo (Pyodide) and standalone builder
docs/                               guides, theory, figures
```

## Limitations

- The export and zone rules in the example are heavily simplified and are **not a legal assessment**.
- Reliabilities are fixed numbers; stochastic models (Markov categories) are not included yet.
- Feedback loops (traced monoidal categories) are not modelled; jigs are treated as sub-parts.
- The planner finds very good plans, but optimality is only guaranteed by the exact solver for small cases.

## License

Copyright (c) 2026 Nick Dinges. Licensed under the [Mozilla Public License 2.0](LICENSE). You may use the library in proprietary software; changes *to the library's own files* must be published under the MPL 2.0. If you use it in research, see [CITATION.cff](CITATION.cff).
