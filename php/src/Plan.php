<?php
// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * Capacity planning across multiple orders (assignment + scheduling).
 *
 * - Resource: machine group with a capacity per day; subtract booked load via reserve().
 * - Order: release, due date, lateness penalty (per day), rejection penalty.
 * - Option: delivery alternative with a cost and a DAG of operations.
 * - Operation: waits for its predecessors, then delay days, then units of work on a resource
 *   (fluid model: uses the free capacity of each day).
 *
 * Objective: Σ cost + penalty · lateness (rejected: rejection penalty). NP-hard.
 * solve() = multi-start (regret, EDD-greedy, EDD-cheapest, EDD-fastest) + local search.
 * solveExact() = full enumeration for small instances.
 */

declare(strict_types=1);

namespace Lawvereco;

final class Plan
{
    public float $objective = 0.0;
    /** @var int[] */ public array $sequence = [];
    /** @var (int|null)[] chosen option per order, null = rejected */ public array $choice = [];
    /** @var float[] NAN if rejected */ public array $finish = [];
    /** @var float[] */ public array $opStart = [];
    /** @var float[] */ public array $opFinish = [];
    /** @internal */ public array $used = [];

    public function __construct(private int $horizon)
    {
    }

    /** Units of resource $r used on days [$from, $to). */
    public function used(int $r, int $from, int $to): float
    {
        $b = $r * $this->horizon;
        $s = 0.0;
        for ($d = $from, $e = min($to, $this->horizon); $d < $e; $d++) {
            $s += $this->used[$b + $d];
        }
        return $s;
    }

    public function lateness(Planner $p, int $order): float
    {
        $f = $this->finish[$order];
        return is_nan($f) ? 0.0 : max($f - $p->deadline($order), 0.0);
    }
}

/** @internal Scratch memory of the simulation (reused). */
final class PlanScratch
{
    public array $log = [];
    public array $fin = [];
    public int $evals = 0;
    public int $budget = PHP_INT_MAX;

    public function __construct(public array $free)
    {
    }
}

/**
 * @internal Baseline of the current solution for incremental evaluation: snapshots of the free
 * capacity every $stride positions and running score sums ($prefix[k] = Σ scores before k).
 * A move that changes the plan from position p on only re-simulates from the nearest snapshot
 * at or before p; the results are bit-identical to a full evaluation.
 */
final class PlanBase
{
    public array $snaps = [];
    public array $prefix = [];

    public function __construct(public int $stride)
    {
    }
}

final class Planner
{
    public const NO_RES = -1;
    private const EPS = 1e-9;
    /** Swap and relocate moves only consider positions within this distance (large-instance speed-up). */
    private const WINDOW = 10;

    private array $cap = [];
    private int $nres = 0;
    private array $release = [], $deadline = [], $late = [], $reject = [], $options = [];
    private array $optOrder = [], $optCost = [], $optLo = [], $optHi = [];
    private array $opRes = [], $opUnits = [], $opDelay = [], $opPlo = [], $opPhi = [], $preds = [];

    public function __construct(private int $horizon)
    {
    }

    public function horizon(): int
    {
        return $this->horizon;
    }

    /** Resource with $perDay units of capacity per day. */
    public function resource(float $perDay): int
    {
        for ($i = 0; $i < $this->horizon; $i++) {
            $this->cap[] = max($perDay, 0.0);
        }
        return $this->nres++;
    }

    /** Subtracts booked capacity ($unitsPerDay on days [$from, $to)). */
    public function reserve(int $r, int $from, int $to, float $unitsPerDay): void
    {
        if ($r >= $this->nres) {
            throw new CategoryException('out of range');
        }
        $b = $r * $this->horizon;
        for ($d = $from, $e = min($to, $this->horizon); $d < $e; $d++) {
            $this->cap[$b + $d] = max($this->cap[$b + $d] - $unitsPerDay, 0.0);
        }
    }

    public function capacity(int $r, int $from, int $to): float
    {
        $b = $r * $this->horizon;
        $s = 0.0;
        for ($d = $from, $e = min($to, $this->horizon); $d < $e; $d++) {
            $s += $this->cap[$b + $d];
        }
        return $s;
    }

    public function order(float $release, float $deadline, float $latePerDay, float $rejectPenalty): int
    {
        $this->release[] = $release;
        $this->deadline[] = $deadline;
        $this->late[] = $latePerDay;
        $this->reject[] = $rejectPenalty;
        $this->options[] = [];
        return count($this->release) - 1;
    }

    /** New option; its operations must follow immediately. */
    public function option(int $order, float $cost): int
    {
        if ($order >= count($this->release)) {
            throw new CategoryException('out of range');
        }
        $id = count($this->optCost);
        $this->options[$order][] = $id;
        $n = count($this->opRes);
        $this->optOrder[] = $order;
        $this->optCost[] = $cost;
        $this->optLo[] = $n;
        $this->optHi[] = $n;
        return $id;
    }

    /** Operation of the most recently created option; $after = predecessors in the same option. */
    public function op(int $option, int $res, float $units, float $delay, array $after = []): int
    {
        if ($option + 1 !== count($this->optCost)) {
            throw new CategoryException('mismatch', 'operations must follow their option');
        }
        if ($res !== self::NO_RES && ($res < 0 || $res >= $this->nres)) {
            throw new CategoryException('out of range');
        }
        $id = count($this->opRes);
        $lo = $this->optLo[$option];
        foreach ($after as $p) {
            if ($p < $lo || $p >= $id) {
                throw new CategoryException('mismatch', 'predecessor');
            }
        }
        $this->opPlo[] = count($this->preds);
        foreach ($after as $p) {
            $this->preds[] = $p;
        }
        $this->opPhi[] = count($this->preds);
        $this->opRes[] = $res;
        $this->opUnits[] = max($units, 0.0);
        $this->opDelay[] = max($delay, 0.0);
        $this->optHi[$option] = $id + 1;
        return $id;
    }

    public function orders(): int
    {
        return count($this->release);
    }

    /** @return int[] */
    public function optionsOf(int $order): array
    {
        return $this->options[$order];
    }

    public function optionCost(int $option): float
    {
        return $this->optCost[$option];
    }

    public function deadline(int $order): float
    {
        return $this->deadline[$order];
    }

    // ───────── Simulation ─────────

    private function reset(PlanScratch $s): void
    {
        $s->free = $this->cap;
        $s->log = [];
    }

    private function consume(PlanScratch $s, int $r, float $t, float $units): ?float
    {
        if ($units <= self::EPS) {
            return $t;
        }
        $b = $r * $this->horizon;
        $rem = $units;
        $d = (int)floor($t);
        while ($d < $this->horizon) {
            $frac = min($d + 1.0 - $t, 1.0);
            $avail = min($s->free[$b + $d], $this->cap[$b + $d] * $frac);
            if ($avail > self::EPS) {
                if ($rem <= $avail + self::EPS) {
                    $s->free[$b + $d] -= $rem;
                    $s->log[] = [$b + $d, $rem];
                    return $t + $frac * min($rem / $avail, 1.0);
                }
                $s->free[$b + $d] -= $avail;
                $s->log[] = [$b + $d, $avail];
                $rem -= $avail;
            }
            $d++;
            $t = (float)$d;
        }
        return null;
    }

    private static function undo(PlanScratch $s, int $mark): void
    {
        while (count($s->log) > $mark) {
            [$i, $a] = array_pop($s->log);
            $s->free[$i] += $a;
        }
    }

    private function run(PlanScratch $s, int $opt, ?array &$st = null, ?array &$fi = null): ?float
    {
        $lo = $this->optLo[$opt];
        $hi = $this->optHi[$opt];
        $release = $this->release[$this->optOrder[$opt]];
        $s->fin = [];
        $end = $release;
        for ($k = $lo; $k < $hi; $k++) {
            $ready = $release;
            for ($j = $this->opPlo[$k], $je = $this->opPhi[$k]; $j < $je; $j++) {
                $ready = max($ready, $s->fin[$this->preds[$j] - $lo]);
            }
            $start = $ready + $this->opDelay[$k];
            $res = $this->opRes[$k];
            if ($res === self::NO_RES) {
                $f = $start;
            } else {
                $f = $this->consume($s, $res, $start, $this->opUnits[$k]);
                if ($f === null) {
                    return null;
                }
            }
            if ($st !== null) {
                $st[$k] = $start;
                $fi[$k] = $f;
            }
            $s->fin[] = $f;
            $end = max($end, $f);
        }
        return $end;
    }

    private function score(int $order, ?int $opt, ?float $finish): float
    {
        if ($opt === null || $finish === null) {
            return $this->reject[$order];
        }
        return $this->optCost[$opt] + $this->late[$order] * max($finish - $this->deadline[$order], 0.0);
    }

    /** Evaluates an assignment (sequence + option per order, null = reject). */
    public function evaluate(array $sequence, array $choice): Plan
    {
        $s = new PlanScratch($this->cap);
        $plan = new Plan($this->horizon);
        $plan->sequence = $sequence;
        $plan->choice = $choice;
        $plan->finish = array_fill(0, count($this->release), NAN);
        $nops = count($this->opRes);
        $plan->opStart = $nops ? array_fill(0, $nops, NAN) : [];
        $plan->opFinish = $plan->opStart;
        foreach ($sequence as $o) {
            $c = $choice[$o];
            $mark = count($s->log);
            $f = $c !== null ? $this->run($s, $c, $plan->opStart, $plan->opFinish) : null;
            if ($f === null) {
                self::undo($s, $mark);
                if ($c !== null) {
                    for ($k = $this->optLo[$c]; $k < $this->optHi[$c]; $k++) {
                        $plan->opStart[$k] = $plan->opFinish[$k] = NAN;
                    }
                }
                $plan->choice[$o] = null;
            } else {
                $plan->finish[$o] = $f;
            }
            $plan->objective += $this->score($o, $plan->choice[$o], $f);
        }
        foreach ($this->cap as $i => $c) {
            $plan->used[$i] = $c - $s->free[$i];
        }
        return $plan;
    }

    /** Schedules one order on top of the current state and returns its score. */
    private function orderScore(PlanScratch $s, int $o, array $choice): float
    {
        $c = $choice[$o];
        $mark = count($s->log);
        $f = $c !== null ? $this->run($s, $c) : null;
        if ($f === null) {
            self::undo($s, $mark);
        }
        return $this->score($o, $c, $f);
    }

    private function objective(PlanScratch $s, array $sequence, array $choice): float
    {
        $this->reset($s);
        $sum = 0.0;
        foreach ($sequence as $o) {
            $sum += $this->orderScore($s, $o, $choice);
        }
        return $sum;
    }

    /** Simulates the full solution and records snapshots and prefix sums. */
    private function rebuild(PlanScratch $s, array $seq, array $choice, PlanBase $b): float
    {
        $this->reset($s);
        $b->snaps = [];
        $b->prefix = [];
        $acc = 0.0;
        foreach ($seq as $k => $o) {
            if ($k % $b->stride === 0) {
                $b->snaps[] = $s->free;
            }
            $b->prefix[] = $acc;
            $acc += $this->orderScore($s, $o, $choice);
        }
        $b->prefix[] = $acc;
        return $acc;
    }

    /** Objective of $trial, which agrees with the baseline before position $p. */
    private function evalFrom(PlanScratch $s, array $trial, array $choice, int $p, PlanBase $b): float
    {
        $s->evals++;
        $k0 = intdiv($p, $b->stride) * $b->stride;
        $s->free = $b->snaps[intdiv($k0, $b->stride)];
        $s->log = [];
        $acc = $b->prefix[$k0];
        for ($k = $k0, $n = count($trial); $k < $n; $k++) {
            $acc += $this->orderScore($s, $trial[$k], $choice);
        }
        return $acc;
    }

    // ───────── Solver ─────────

    /** Four starting solutions, each improved by local search (max. $maxRounds rounds); the best one wins. */
    public function solve(int $maxRounds): Plan
    {
        return $this->solveWithBudget($maxRounds, PHP_INT_MAX);
    }

    /**
     * Like solve(), but stops improving once $maxEvaluations trial plans have been evaluated
     * (summed over all four starts). Bounds the running time; the result is always a valid plan.
     */
    public function solveWithBudget(int $maxRounds, int $maxEvaluations): Plan
    {
        $s = new PlanScratch($this->cap);
        $s->budget = $maxEvaluations;
        $starts = [$this->constructRegret($s)];
        foreach (['greedy', 'cheapest', 'fastest'] as $rule) {
            $starts[] = $this->constructEdd($s, $rule);
        }
        $best = null;
        foreach ($starts as [$seq, $ch]) {
            $v = $this->localSearch($s, $seq, $ch, $maxRounds);
            if ($best === null || $v < $best[0] - self::EPS) {
                $best = [$v, $seq, $ch];
            }
        }
        return $this->evaluate($best[1], $best[2]);
    }

    private function bestTwo(PlanScratch $s, int $o): array
    {
        $b1 = $this->reject[$o];
        $b2 = INF;
        $bo = null;
        foreach ($this->options[$o] as $x) {
            $mark = count($s->log);
            $f = $this->run($s, $x);
            self::undo($s, $mark);
            $sc = $this->score($o, $x, $f);
            if ($sc < $b1 - self::EPS) {
                [$b2, $b1, $bo] = [$b1, $sc, $x];
            } elseif ($sc < $b2) {
                $b2 = $sc;
            }
        }
        return [$b1, $b2, $bo];
    }

    private function commit(PlanScratch $s, ?int $x): ?int
    {
        if ($x === null) {
            return null;
        }
        $mark = count($s->log);
        if ($this->run($s, $x) === null) {
            self::undo($s, $mark);
            return null;
        }
        return $x;
    }

    private function constructRegret(PlanScratch $s): array
    {
        $n = count($this->release);
        $this->reset($s);
        $choice = array_fill(0, $n, null);
        $seq = [];
        $open = $n ? range(0, $n - 1) : [];
        while ($open) {
            $pi = 0;
            $po = null;
            $pr = -INF;
            foreach ($open as $i => $o) {
                [$b1, $b2, $bo] = $this->bestTwo($s, $o);
                $regret = $b2 - $b1;
                if ($regret > $pr + self::EPS || (abs($regret - $pr) <= self::EPS && $this->deadline($o) < $this->deadline($open[$pi]))) {
                    [$pi, $po, $pr] = [$i, $bo, $regret];
                }
            }
            $o = $open[$pi];
            array_splice($open, $pi, 1);
            $choice[$o] = $this->commit($s, $po);
            $seq[] = $o;
        }
        return [$seq, $choice];
    }

    private function constructEdd(PlanScratch $s, string $rule): array
    {
        $n = count($this->release);
        $seq = $n ? range(0, $n - 1) : [];
        usort($seq, fn($a, $b) => $this->deadline[$a] <=> $this->deadline[$b]);
        $choice = array_fill(0, $n, null);
        $this->reset($s);
        foreach ($seq as $o) {
            $x = null;
            if ($rule === 'greedy') {
                $x = $this->bestTwo($s, $o)[2];
            } elseif ($rule === 'cheapest') {
                foreach ($this->options[$o] as $y) {
                    if ($x === null || $this->optCost[$y] < $this->optCost[$x]) {
                        $x = $y;
                    }
                }
            } else {
                $alone = new PlanScratch($this->cap);
                $bf = INF;
                foreach ($this->options[$o] as $y) {
                    $f = $this->run($alone, $y) ?? INF;
                    self::undo($alone, 0);
                    if ($x === null || $f < $bf) {
                        [$bf, $x] = [$f, $y];
                    }
                }
            }
            $choice[$o] = $this->commit($s, $x);
        }
        return [$seq, $choice];
    }

    /** Simple moves until no improvement, then the compound move (relocate + option); incremental evaluation. */
    private function localSearch(PlanScratch $s, array &$seq, array &$choice, int $maxRounds): float
    {
        $b = new PlanBase(max(intdiv(count($this->release), 16), 1));
        $best = $this->rebuild($s, $seq, $choice, $b);
        for ($round = 0; $round < $maxRounds; $round++) {
            if ($s->evals >= $s->budget) {
                break;
            }
            if ($this->simpleMoves($s, $seq, $choice, $best, $b)) {
                continue;
            }
            if (!$this->compoundMoves($s, $seq, $choice, $best, $b)) {
                break;
            }
        }
        return $best;
    }

    private function simpleMoves(PlanScratch $s, array &$seq, array &$choice, float &$best, PlanBase $b): bool
    {
        $n = count($this->release);
        $improved = false;
        for ($o = 0; $o < $n; $o++) {
            $pos = array_search($o, $seq, true);
            foreach (array_merge([null], $this->options[$o]) as $c) {
                if ($s->evals >= $s->budget) {
                    return $improved;
                }
                if ($c === $choice[$o]) {
                    continue;
                }
                $old = $choice[$o];
                $choice[$o] = $c;
                $v = $this->evalFrom($s, $seq, $choice, $pos, $b);
                if ($v < $best - self::EPS) {
                    [$best, $improved] = [$this->rebuild($s, $seq, $choice, $b), true];
                } else {
                    $choice[$o] = $old;
                }
            }
        }
        for ($i = 0; $i < $n; $i++) {
            for ($j = $i + 1, $je = min($n, $i + 1 + self::WINDOW); $j < $je; $j++) {
                if ($s->evals >= $s->budget) {
                    return $improved;
                }
                [$seq[$i], $seq[$j]] = [$seq[$j], $seq[$i]];
                $v = $this->evalFrom($s, $seq, $choice, $i, $b);
                if ($v < $best - self::EPS) {
                    [$best, $improved] = [$this->rebuild($s, $seq, $choice, $b), true];
                } else {
                    [$seq[$i], $seq[$j]] = [$seq[$j], $seq[$i]];
                }
            }
        }
        return $improved;
    }

    private function compoundMoves(PlanScratch $s, array &$seq, array &$choice, float &$best, PlanBase $b): bool
    {
        $n = count($this->release);
        $improved = false;
        for ($o = 0; $o < $n; $o++) {
            $pos = array_search($o, $seq, true);
            foreach (array_merge([null], $this->options[$o]) as $c) {
                for ($np = max($pos - self::WINDOW, 0), $ne = min($n, $pos + self::WINDOW + 1); $np < $ne; $np++) {
                    if ($s->evals >= $s->budget) {
                        return $improved;
                    }
                    if ($c === $choice[$o] && $np === $pos) {
                        continue;
                    }
                    $trial = array_values(array_filter($seq, fn($x) => $x !== $o));
                    array_splice($trial, $np, 0, [$o]);
                    $old = $choice[$o];
                    $choice[$o] = $c;
                    $v = $this->evalFrom($s, $trial, $choice, min($pos, $np), $b);
                    if ($v < $best - self::EPS) {
                        $seq = $trial;
                        [$best, $improved] = [$this->rebuild($s, $seq, $choice, $b), true];
                        continue 3;
                    }
                    $choice[$o] = $old;
                }
            }
        }
        return $improved;
    }

    /** Full enumeration (sequences × options incl. rejection); error above $limit. */
    public function solveExact(int $limit): Plan
    {
        $n = count($this->release);
        $total = 1;
        for ($i = 2; $i <= $n; $i++) {
            $total *= $i;
        }
        foreach ($this->options as $o) {
            $total *= count($o) + 1;
            if ($total > $limit) {
                throw new CategoryException('combination too large');
            }
        }
        $s = new PlanScratch($this->cap);
        $idx = array_fill(0, $n, 0);
        $best = [INF, null, null];
        while (true) {
            $choice = [];
            for ($o = 0; $o < $n; $o++) {
                $choice[] = $idx[$o] === 0 ? null : $this->options[$o][$idx[$o] - 1];
            }
            $seq = range(0, $n - 1);
            do {
                $v = $this->objective($s, $seq, $choice);
                if ($v < $best[0] - self::EPS) {
                    $best = [$v, $seq, $choice];
                }
            } while (self::nextPermutation($seq));
            $d = 0;
            while (true) {
                if ($d === $n) {
                    return $this->evaluate($best[1], $best[2]);
                }
                if (++$idx[$d] <= count($this->options[$d])) {
                    break;
                }
                $idx[$d++] = 0;
            }
        }
    }

    private static function nextPermutation(array &$v): bool
    {
        $i = count($v) - 1;
        while ($i > 0 && $v[$i - 1] >= $v[$i]) {
            $i--;
        }
        if ($i <= 0) {
            return false;
        }
        $j = count($v) - 1;
        while ($v[$j] <= $v[$i - 1]) {
            $j--;
        }
        [$v[$i - 1], $v[$j]] = [$v[$j], $v[$i - 1]];
        $tail = array_reverse(array_slice($v, $i));
        array_splice($v, $i, count($tail), $tail);
        return true;
    }
}
