# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [0.1.0] – 2026-12-07

First public release. Identical functionality in Rust, Go, C#, Python and PHP.

### Added
- Finite categories, functors and natural transformations with law checking; opposite
  categories, products and the ordinals `[n]`.
- Exchangeable calculation rules (`Kpi`, `Tropical`) with in-sequence and side-by-side
  composition and a partial order; randomized tests for the monoid, order, monotonicity
  and lax-interchange laws.
- Typed networks over (state, location) whose process steps are checked against a state
  category; multi-criteria Pareto search with truncation reporting; bill-of-materials
  combination.
- Capacity planner for many orders: fluid capacity model, multi-start heuristic with
  incremental evaluation, evaluation budget and an exact solver for small instances.
- Examples (`quickstart`, `bike`, `stress`), a cross-language conformance suite with
  golden outputs, documentation in English and German, and CI for all five languages.
