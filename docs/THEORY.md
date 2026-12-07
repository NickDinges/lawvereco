# The mathematics behind lawvereco

*Copyright (c) 2026 Nick Dinges · License: Mozilla Public License 2.0*

This note is for readers who know some category theory and want to see exactly which structures the library implements and where it stops. Beginners should start with [INTRODUCTION.md](INTRODUCTION.md).

## Why "lawvereco"?

The name is a pun with three readings:

- **Lawvere & Co.** – In 1973 F. William Lawvere observed that a metric space is a category *enriched* over the monoidal poset of non-negative reals, with "+" as composition and "≤" as the hom-relation. Every calculation rule in this library is a small cousin of that idea: a monoid (how values combine) on top of a partial order (which value is better). The library is "Lawvere's idea and company".
- **Co-design** – the solver follows the monotone co-design programme of Censi and Zardini: requirements and resources are ordered, and the answer is a set of Pareto-optimal trade-offs, not a single number.
- **"co-"** – in category theory, the prefix "co-" names the dual notion (limit/colimit, product/coproduct). The library can compute the opposite category of any finite category.

## 1. Finite categories

A `Category` stores objects and morphisms as integer IDs, together with a composition table. `verify()` checks that composition is total on composable pairs and associative; identities are implicit. `Functor` and `NatTrans` check functoriality and naturality when they are created. The opposite category (`op`), finite products (`product`) and the ordinals `[n]` (`chain`) are provided.

**Memory layout.** One contiguous buffer `[src | dst | ident | perm | table]`. `perm` sorts the morphisms by (source, target), so every hom-set `Hom(a, b)` is a contiguous sub-slice. Composition is an open-addressing hash lookup.

## 2. Calculation rules as ordered monoids

A *metric* `M` provides

| operation | meaning | laws checked by the tests |
|---|---|---|
| `unit` | the empty process | neutral for `seq` |
| `seq` (∘) | in sequence | associative |
| `par` (⊗) | side by side | associative, commutative |
| `leq` (≤) | "at least as good as" | reflexive, transitive (preorder) |

plus two compatibility conditions that the solver relies on:

- **Monotonicity:** `a ≤ b` implies `a;c ≤ b;c`, `c;a ≤ c;b` and `a⊗c ≤ b⊗c`.
- **No improvement by extension:** `a ≤ a;b`. This makes label-correcting search terminate on cyclic networks.

`Kpi` (days, euros, reliability, capacity) combines four such structures componentwise:

| field | `seq` | `par` | order |
|---|---|---|---|
| days | + | max | ≤ |
| euros | + | + | ≤ |
| reliability | × | × | ≥ |
| capacity | min | min | ≥ |

`Tropical` is the one-dimensional case (`seq` = +, `par` = max, order ≤): the classic min-plus (tropical) semiring, for which the search reduces to a shortest-path computation.

**Lax interchange.** For `Kpi`, sequential and parallel composition do not commute strictly, but satisfy

    (a ; c) ⊗ (b ; d)  ≤  (a ⊗ b) ; (c ⊗ d)

(for days: max(a+c, b+d) ≤ max(a,b) + max(c,d)). Running two chains in parallel first is never worse than synchronising in the middle. In the language of monoidal categories, there is a canonical comparison 2-cell rather than an equality. All of these laws are tested on random inputs in every language.

## 3. Typed networks and the Pareto search

A `Network` is a directed graph whose nodes are pairs (state, location). Process steps change the state; transports change the location. Every process step `a → b` is checked against a **state category** (usually `chain(n)`): it is rejected unless `Hom(a, b) ≠ ∅`. Equivalently, the network comes with a graph morphism into the state category, and that morphism extends to a functor from the free category on the network. Every path is therefore well-typed by construction.

Path values are computed in the free category on the graph, enriched over the chosen metric. Because the order is only partial, the "distance" between two nodes is not a single value but an **antichain**: the Pareto front. `pareto_search` is a label-correcting algorithm in the style of Martins (1984). Each node keeps an antichain of labels in an arena with intrusive lists. `truncated()` reports whether any front hit the `max_per_node` bound, so incomplete fronts are never silent.

`combine` forms products of fronts for bills of materials and filters them back to an antichain under a user-supplied evaluation, which is typically `par` plus domain effects such as shared shipments.

## 4. Capacity planning – where the category theory stops

Assigning many orders to shared machines (assignment + scheduling with a fluid capacity model) is NP-hard. The planner is **plain operations research**: a multi-start heuristic (regret insertion and three earliest-due-date rules) followed by local search with incremental evaluation. Moves are option switches, swaps within a window, and relocate-and-switch within a window. `solve_exact` enumerates everything for small instances and is used in the tests to check the heuristic. We make no categorical claims about this part.

## 5. What is not (yet) implemented

- Feedback loops (traced monoidal structure, fixed points à la Kleene/Tarski); a jig that must be made first is modelled as a sub-part instead.
- Stochastic reliabilities (Markov categories); reliabilities are fixed numbers.
- Functorial data migration (Δ, Σ, Π) for heterogeneous partner data; `Functor` is the building block, but there is no migration engine.
- Feasibility relations as profunctors and the full co-design composition operators.

## References

- F. W. Lawvere, *Metric spaces, generalized logic, and closed categories*, Rendiconti del Seminario Matematico e Fisico di Milano 43 (1973); reprinted in Reprints in Theory and Applications of Categories 1 (2002).
- B. Fong, D. I. Spivak, *An Invitation to Applied Category Theory: Seven Sketches in Compositionality*, Cambridge University Press (2019).
- A. Censi, *A Mathematical Theory of Co-Design*, arXiv:1512.08055 (2015).
- M. Gondran, M. Minoux, *Graphs, Dioids and Semirings*, Springer (2008).
- M. Mohri, *Semiring frameworks and algorithms for shortest-distance problems*, Journal of Automata, Languages and Combinatorics 7(3) (2002).
- E. Q. V. Martins, *On a multicriteria shortest path problem*, European Journal of Operational Research 16 (1984).
