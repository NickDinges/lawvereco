<?php
// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Stress test for the capacity planner on random instances (part of the conformance suite).
// Run: php examples/stress.php

declare(strict_types=1);
require __DIR__ . '/../src/autoload.php';

use Lawvereco\Planner;

/** Linear congruential generator, identical in all five languages. */
final class Lcg
{
    public function __construct(private int $s)
    {
    }

    public function next(int $m): int
    {
        $this->s = ($this->s * 1103515245 + 12345) % 2147483648;
        return $this->s % $m;
    }
}

function instance(int $n, Lcg $rng): Planner
{
    $p = new Planner(200);
    $res = [];
    for ($i = 0; $i < 12; $i++) $res[] = $p->resource(0.5 + ($i % 3) * 0.25);
    for ($o = 0; $o < $n; $o++) {
        $order = $p->order(0, 8 + $o % 10, 100 + $rng->next(900), 1e6);
        for ($k = 0; $k < 6; $k++) {
            $opt = $p->option($order, 1000 + $rng->next(5000));
            $prev = [];
            for ($j = 0; $j < 3; $j++) {
                $r = $res[$rng->next(12)];
                $units = 1 + $rng->next(30) / 10;
                $delay = $rng->next(3);
                $prev = [$p->op($opt, $r, $units, $delay, $prev)];
            }
            $p->op($opt, Planner::NO_RES, 0, 1, $prev);
        }
    }
    return $p;
}

$rng = new Lcg(42);
foreach ([8, 16, 24] as $n) {
    $p = instance($n, $rng);
    $plan = $p->solve(50);
    $late = 0.0;
    for ($o = 0; $o < $n; $o++) $late += $plan->lateness($p, $o);
    $rejected = count(array_filter($plan->choice, fn($c) => $c === null));
    printf("orders %2d: objective %.4f, total lateness %.4f, rejected %d\n", $n, $plan->objective, $late, $rejected);
}
