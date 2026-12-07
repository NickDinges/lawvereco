<?php
// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Quick start: the three building blocks of the library in three small examples.
// Run: php examples/quickstart.php

declare(strict_types=1);
require __DIR__ . '/../src/autoload.php';

use Lawvereco\{Category, Builder, Functor, Kpi, Tropical, NetworkBuilder, Solve, Planner};

// ── Part A: a category – the "4-hour clock" ──
$b = new Builder();
$o = $b->object();                                   // a single object
$g = [$b->id($o)];
for ($k = 1; $k < 4; $k++) $g[] = $b->morphism($o, $o);   // g[k] = "turn forward k hours"
for ($i = 0; $i < 4; $i++)
    for ($j = 0; $j < 4; $j++) $b->compose($g[$i], $g[$j], $g[($i + $j) % 4]);
$clock = $b->build();
$clock->verify();                                      // checks associativity and completeness
echo "A) 3 hours, then 1 hour = {$clock->compose($g[1], $g[3])} hours (12 o'clock = 0)\n";

$b2 = new Builder();
$o2 = $b2->object();
$h = [$b2->id($o2), $b2->morphism($o2, $o2)];
for ($i = 0; $i < 2; $i++)
    for ($j = 0; $j < 2; $j++) $b2->compose($h[$i], $h[$j], $h[($i + $j) % 2]);
$parity = $b2->build();
$F = new Functor($clock, $parity, [0], [0, 1, 0, 1]);    // checked on creation
echo 'A) Functor ok: 3 hours is ' . ($F->mor($g[3]) === 1 ? 'odd' : 'even') . "\n";

// ── Part B: finding trade-offs (Pareto front) ──
[$raw, $done, $warehouse, $north, $south] = [0, 1, 0, 1, 2];
$states = Category::chain(2);                     // raw → done
$net = (new NetworkBuilder($states, 3))
    ->transport($raw, $warehouse, $north, new Kpi(1, 50, 1, INF), 0)
    ->transport($raw, $warehouse, $south, new Kpi(2, 30, 1, INF), 1)
    ->step($raw, $done, $north, new Kpi(3, 400, 1, INF), 2)   // fast, expensive
    ->step($raw, $done, $south, new Kpi(5, 250, 1, INF), 3)   // slow, cheap
    ->transport($done, $north, $warehouse, new Kpi(1, 50, 1, INF), 4)
    ->transport($done, $south, $warehouse, new Kpi(2, 30, 1, INF), 5)
    ->build();
$offers = Solve::paretoSearch($net, [[$net->node($raw, $warehouse), Kpi::unit()]], fn() => true, 16)->at($net->node($done, $warehouse));
usort($offers, fn($a, $c) => $a->value->days <=> $c->value->days);
foreach ($offers as $c) printf("B) Offer: %.0f days, %.0f €\n", $c->value->days, $c->value->eur);

// same search, different calculation rule: only days = classic shortest path
$nt = new NetworkBuilder($states, 3);
foreach ($net->edges as $e) {
    [$s1, $s2, $l1, $l2] = [$net->state($e->src), $net->state($e->dst), $net->loc($e->src), $net->loc($e->dst)];
    if ($s1 === $s2) $nt->transport($s1, $l1, $l2, new Tropical($e->value->days), $e->tag);
    else $nt->step($s1, $s2, $l1, new Tropical($e->value->days), $e->tag);
}
$sp = $nt->build();
$t = Solve::paretoSearch($sp, [[$sp->node($raw, $warehouse), Tropical::unit()]], fn() => true, 16)->at($sp->node($done, $warehouse));
printf("B) Shortest path: %.0f days\n", $t[0]->value->value);

// ── Part C: two orders, one machine ──
$p = new Planner(30);                                // planning horizon: 30 days
$mill = $p->resource(1.0);                         // 1 machine-day per day
$x = $p->order(0, 4, 100, 99999);                    // due day 4, €100 per day late
$ox = $p->option($x, 1000); $p->op($ox, $mill, 4, 0);          // 4 machine-days
$y = $p->order(0, 5, 500, 99999);
$oy = $p->option($y, 800); $p->op($oy, $mill, 3, 0);           // own mill
$oyExt = $p->option($y, 1500); $p->op($oyExt, Planner::NO_RES, 0, 4); // external, no machine
$plan = $p->solve(20);
foreach ([[$x, 'X'], [$y, 'Y']] as [$id, $name]) {
    $choice = $plan->choice[$id] === $oyExt ? 'external' : 'own mill';
    printf("C) Order %s: %s, finished on day %.0f, late by %.0f days\n", $name, $choice, $plan->finish[$id], $plan->lateness($p, $id));
}
printf("C) Total cost incl. penalties: %.0f €\n", $plan->objective);
