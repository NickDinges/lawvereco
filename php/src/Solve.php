<?php
// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * Multi-criteria path search over typed, enriched networks (co-design core).
 *
 * - A metric is a calculation rule: seq (in sequence), par (side by side),
 *   leq ("at least as good as").
 * - Process steps are checked against a state category: a → b only if Hom(a, b) ≠ ∅.
 * - The result is a Pareto front. With Tropical this is exactly the shortest path.
 */

declare(strict_types=1);

namespace Lawvereco;

interface Metric
{
    public function seq(Metric $next): static;
    public function par(Metric $other): static;
    public function leq(Metric $other): bool;
}

/** A single number; seq = +, par = max, smaller is better. */
final class Tropical implements Metric
{
    public function __construct(public readonly float $value)
    {
    }

    public static function unit(): self
    {
        return new self(0.0);
    }

    public function seq(Metric $n): static
    {
        return new self($this->value + $n->value);
    }

    public function par(Metric $o): static
    {
        return new self(max($this->value, $o->value));
    }

    public function leq(Metric $o): bool
    {
        return $this->value <= $o->value;
    }
}

/** Days (+ / max), euros (+ / +), reliability (× / ×), capacity (min / min). */
final class Kpi implements Metric
{
    public function __construct(public readonly float $days, public readonly float $eur,
                                public readonly float $pOk, public readonly float $cap)
    {
    }

    public static function unit(): self
    {
        return new self(0.0, 0.0, 1.0, INF);
    }

    public static function cost(float $eur): self
    {
        return new self(0.0, $eur, 1.0, INF);
    }

    public function seq(Metric $n): static
    {
        return new self($this->days + $n->days, $this->eur + $n->eur, $this->pOk * $n->pOk, min($this->cap, $n->cap));
    }

    public function par(Metric $o): static
    {
        return new self(max($this->days, $o->days), $this->eur + $o->eur, $this->pOk * $o->pOk, min($this->cap, $o->cap));
    }

    public function leq(Metric $o): bool
    {
        return $this->days <= $o->days && $this->eur <= $o->eur && $this->pOk >= $o->pOk && $this->cap >= $o->cap;
    }
}

final class Edge
{
    public function __construct(public readonly int $src, public readonly int $dst,
                                public readonly Metric $value, public readonly int $tag)
    {
    }
}

/** Immutable network over nodes (state, location), CSR layout. */
final class Network
{
    /** @param int[] $off @param Edge[] $edges */
    public function __construct(public readonly int $locs, public readonly int $nodes,
                                public readonly array $off, public readonly array $edges)
    {
    }

    public function node(int $state, int $loc): int
    {
        return $state * $this->locs + $loc;
    }

    public function state(int $n): int
    {
        return intdiv($n, $this->locs);
    }

    public function loc(int $n): int
    {
        return $n % $this->locs;
    }

    /** @return Edge[] */
    public function out(int $n): array
    {
        return array_slice($this->edges, $this->off[$n], $this->off[$n + 1] - $this->off[$n]);
    }
}

/** Builds a network; process steps are checked against the state category. */
final class NetworkBuilder
{
    private array $edges = [];

    public function __construct(private Category $states, private int $locs)
    {
    }

    /** Process step at location $loc: state $from → $to. Error if Hom(from, to) is empty. */
    public function step(int $from, int $to, int $loc, Metric $value, int $tag): self
    {
        if ($from >= $this->states->objects() || $to >= $this->states->objects() || $loc >= $this->locs) {
            throw new CategoryException('out of range');
        }
        if (count($this->states->hom($from, $to)) === 0) {
            throw new CategoryException('illegal step', "$from → $to");
        }
        $this->edges[] = new Edge($from * $this->locs + $loc, $to * $this->locs + $loc, $value, $tag);
        return $this;
    }

    /** Hand-over in state $state from location $a to location $b. */
    public function transport(int $state, int $a, int $b, Metric $value, int $tag): self
    {
        if ($state >= $this->states->objects() || $a >= $this->locs || $b >= $this->locs) {
            throw new CategoryException('out of range');
        }
        $this->edges[] = new Edge($state * $this->locs + $a, $state * $this->locs + $b, $value, $tag);
        return $this;
    }

    public function build(): Network
    {
        $nodes = $this->states->objects() * $this->locs;
        $edges = $this->edges;
        usort($edges, fn(Edge $x, Edge $y) => $x->src <=> $y->src); // stable (PHP ≥ 8.0)
        $off = array_fill(0, $nodes + 1, 0);
        foreach ($edges as $e) {
            $off[$e->src + 1]++;
        }
        for ($i = 0; $i < $nodes; $i++) {
            $off[$i + 1] += $off[$i];
        }
        return new Network($this->locs, $nodes, $off, $edges);
    }
}

final class Candidate
{
    /** @param int[] $path edge indices into Network::$edges */
    public function __construct(public readonly Metric $value, public readonly array $path)
    {
    }
}

/** Pareto fronts at all nodes. Labels are stored in parallel, packed arrays. */
final class Fronts
{
    public const NONE = -1;
    /** @internal */ public array $values = [];
    /** @internal */ public array $pred = [];
    /** @internal */ public array $edge = [];
    /** @internal */ public array $next = [];
    /** @internal */ public array $alive = [];
    /** @internal */ public array $head;
    private int $truncated = 0;

    public function __construct(int $nodes)
    {
        $this->head = array_fill(0, $nodes, self::NONE);
    }

    /** @internal */
    public function insert(int $node, Metric $v, int $pred, int $edge, int $max): ?int
    {
        $alive = 0;
        for ($i = $this->head[$node]; $i !== self::NONE; $i = $this->next[$i]) {
            if (!$this->alive[$i]) {
                continue;
            }
            $lv = $this->values[$i];
            if ($lv->leq($v)) {
                return null;
            }
            if ($v->leq($lv)) {
                $this->alive[$i] = false;
            } else {
                $alive++;
            }
        }
        if ($alive >= $max) {
            $this->truncated++;
            return null;
        }
        $id = count($this->values);
        $this->values[] = $v;
        $this->pred[] = $pred;
        $this->edge[] = $edge;
        $this->next[] = $this->head[$node];
        $this->alive[] = true;
        $this->head[$node] = $id;
        return $id;
    }

    /** @return Candidate[] Pareto front at node $n */
    public function at(int $n): array
    {
        $out = [];
        for ($i = $this->head[$n]; $i !== self::NONE; $i = $this->next[$i]) {
            if (!$this->alive[$i]) {
                continue;
            }
            $path = [];
            for ($j = $i; $this->edge[$j] !== self::NONE; $j = $this->pred[$j]) {
                $path[] = $this->edge[$j];
            }
            $out[] = new Candidate($this->values[$i], array_reverse($path));
        }
        return $out;
    }

    public function labelsCreated(): int
    {
        return count($this->values);
    }

    /** Number of non-dominated labels dropped because a front reached $maxPerNode (0 = complete). */
    public function truncated(): int
    {
        return $this->truncated;
    }
}

final class Solve
{
    /**
     * Multi-criteria path search (label-correcting, Martins).
     * @param array<array{0:int,1:Metric}> $sources
     * @param callable(Edge):bool $allow constraint filter per edge
     */
    public static function paretoSearch(Network $net, array $sources, callable $allow, int $maxPerNode): Fronts
    {
        $f = new Fronts($net->nodes);
        $q = [];
        foreach ($sources as [$n, $v]) {
            $id = $f->insert($n, $v, Fronts::NONE, Fronts::NONE, $maxPerNode);
            if ($id !== null) {
                $q[] = [$id, $n];
            }
        }
        for ($qi = 0; $qi < count($q); $qi++) {
            [$id, $n] = $q[$qi];
            if (!$f->alive[$id]) {
                continue;
            }
            $v = $f->values[$id];
            for ($ei = $net->off[$n], $ee = $net->off[$n + 1]; $ei < $ee; $ei++) {
                $e = $net->edges[$ei];
                if (!$allow($e)) {
                    continue;
                }
                $nid = $f->insert($e->dst, $v->seq($e->value), $id, $ei, $maxPerNode);
                if ($nid !== null) {
                    $q[] = [$nid, $e->dst];
                }
            }
        }
        return $f;
    }

    /**
     * Inserts [$value, $item] into a Pareto front; false if dominated.
     * @param array<array{0:Metric,1:mixed}> $front
     */
    public static function paretoInsert(array &$front, Metric $value, mixed $item): bool
    {
        foreach ($front as [$v]) {
            if ($v->leq($value)) {
                return false;
            }
        }
        $front = array_values(array_filter($front, fn($x) => !$value->leq($x[0])));
        $front[] = [$value, $item];
        return true;
    }

    /**
     * Pick one option per part; Pareto front of the combinations [value, indices].
     * @param callable(array):?Metric $eval
     */
    public static function combine(array $options, int $limit, callable $eval): array
    {
        $total = 1;
        foreach ($options as $o) {
            $total *= count($o);
        }
        if ($total === 0) {
            return [];
        }
        if ($total > $limit) {
            throw new CategoryException('combination too large');
        }
        $k = count($options);
        $idx = array_fill(0, $k, 0);
        $out = [];
        while (true) {
            $pick = [];
            for ($d = 0; $d < $k; $d++) {
                $pick[] = $options[$d][$idx[$d]];
            }
            $v = $eval($pick);
            if ($v !== null) {
                self::paretoInsert($out, $v, $idx);
            }
            $d = 0;
            while (true) {
                if ($d === $k) {
                    return $out;
                }
                if (++$idx[$d] < count($options[$d])) {
                    break;
                }
                $idx[$d++] = 0;
            }
        }
    }
}
