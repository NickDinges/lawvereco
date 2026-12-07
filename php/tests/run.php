<?php
// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Dependency-free tests: php tests/run.php
declare(strict_types=1);
require __DIR__ . '/../src/autoload.php';

use Lawvereco\{Category, Builder, CategoryException, Functor, NatTrans, NetworkBuilder, Kpi, Tropical, Solve, Planner};

function check(bool $ok, string $what): void { if (!$ok) { fwrite(STDERR, "FAIL: $what\n"); exit(1); } echo "ok  $what\n"; }
function throws(callable $f): bool { try { $f(); return false; } catch (CategoryException) { return true; } }
function cyclic(int $k): Category {
    $b = new Builder(); $o = $b->object(); $g = [$b->id($o)];
    for ($i = 1; $i < $k; $i++) $g[] = $b->morphism($o, $o);
    for ($i = 0; $i < $k; $i++) for ($j = 0; $j < $k; $j++) $b->compose($g[$i], $g[$j], $g[($i + $j) % $k]);
    return $b->build();
}

$z5 = cyclic(5); $z5->verify(); $z5->op()->verify();
check($z5->compose(2, 3) === 0 && $z5->compose(2, 4) === 1 && count($z5->hom(0, 0)) === 5, 'category laws, op, hom');

$b = new Builder(); $x = $b->object(); $f = $b->morphism($x, $x);
check(throws(fn() => $b->build()->verify()), 'missing composite detected');
$b->compose($f, $f, $f)->compose($f, $f, $b->id($x));
check(throws(fn() => $b->build()), 'conflict detected');

$z4 = cyclic(4); $z2 = cyclic(2);
$red = new Functor($z4, $z2, [0], [0, 1, 0, 1]);
check(throws(fn() => new Functor($z4, $z2, [0], [0, 1, 1, 1])), 'bad functor rejected');
Functor::compose(Functor::identity($z2), $red)->verify();
$id4 = Functor::identity($z4); $a = new NatTrans($id4, $id4, [1]);
check(NatTrans::vertical($a, $a)->at(0) === 2, 'functor composition, nat trans, vertical');

$ab = new Builder(); $p = $ab->object(); $q = $ab->object(); $arr = $ab->morphism($p, $q); $A = $ab->build();
$P = Category::product($A, $A); $P->verify();
check($P->objects() === 4 && $P->morphisms() === 9 && $P->hom(0, 3) === [$arr * $A->morphisms() + $arr], 'product');
$ob = new Builder(); $ob->object(); $one = $ob->build();
$fx = new Functor($one, $A, [0], [$A->id(0)]); $fy = new Functor($one, $A, [1], [$A->id(1)]);
new NatTrans($fx, $fy, [$arr]);
check(throws(fn() => new NatTrans($fy, $fx, [$arr])), 'naturality check');

$chain = Category::chain(3); $chain->verify();
$nb = (new NetworkBuilder($chain, 1))->step(0, 2, 0, new Tropical(1), 0);
check(throws(fn() => $nb->step(2, 1, 0, new Tropical(1), 0)), 'illegal step rejected');
$s1 = Category::chain(1);
$kn = (new NetworkBuilder($s1, 3))->transport(0, 0, 2, new Kpi(1, 100, .99, 10), 0)
    ->transport(0, 0, 1, new Kpi(2, 10, .99, 10), 1)->transport(0, 1, 2, new Kpi(2, 10, .99, 10), 2)->build();
$tn = (new NetworkBuilder($s1, 3))->transport(0, 0, 2, new Tropical(1), 0)
    ->transport(0, 0, 1, new Tropical(2), 1)->transport(0, 1, 2, new Tropical(2), 2)->build();
$kf = Solve::paretoSearch($kn, [[0, Kpi::unit()]], fn() => true, 16)->at(2);
$tf = Solve::paretoSearch($tn, [[0, Tropical::unit()]], fn() => true, 16)->at(2);
check(count($kf) === 2 && count($tf) === 1 && $tf[0]->value->value == 1.0, 'pareto front vs shortest path');
$tb = new NetworkBuilder(Category::chain(1), 2);
foreach ([[1, 30], [2, 20], [3, 10]] as $i => [$d, $e]) $tb->transport(0, 0, 1, new Kpi($d, $e, 1, 1), $i);
$tnet = $tb->build();
$full = Solve::paretoSearch($tnet, [[0, Kpi::unit()]], fn() => true, 16);
$cut = Solve::paretoSearch($tnet, [[0, Kpi::unit()]], fn() => true, 2);
check(count($full->at(1)) === 3 && $full->truncated() === 0 && count($cut->at(1)) === 2 && $cut->truncated() === 1, 'truncation is reported');
check(count(Solve::combine([[new Kpi(1, 10, 1, 1), new Kpi(3, 5, 1, 1)], [new Kpi(2, 1, 1, 1)]], 100, fn($p) => $p[0]->par($p[1]))) === 2, 'combine');

$fp = new Planner(10); $fr = $fp->resource(0.5); $fo = $fp->order(0, 100, 0, 0); $fopt = $fp->option($fo, 0); $fp->op($fopt, $fr, 1, 0.5);
$pl = $fp->evaluate([0], [$fopt]);
check(abs($pl->finish[0] - 2.5) < 1e-9 && abs($pl->used($fr, 0, 10) - 1) < 1e-9, 'fluid capacity model');
$sp = new Planner(60); $m1 = $sp->resource(1); $m2 = $sp->resource(1); $sp->reserve($m2, 0, 3, 1);
foreach ([[5, 1000], [6, 1000], [12, 100]] as [$dl, $late]) {
    $o = $sp->order(0, $dl, $late, 1e6);
    $oa = $sp->option($o, 100); $sp->op($oa, $m1, 4, 0);
    $obb = $sp->option($o, 300); $w = $sp->op($obb, Planner::NO_RES, 0, 1); $sp->op($obb, $m2, 4, 0, [$w]);
}
$h = $sp->solve(20); $e = $sp->solveExact(1_000_000);
$capOk = true;
for ($r = 0; $r < 2; $r++) for ($d = 0; $d < 60; $d++) $capOk = $capOk && $h->used($r, $d, $d + 1) <= 1 + 1e-9;
check(abs($h->objective - $e->objective) < 1e-6 && $capOk, 'planner heuristic = exact optimum, capacity respected');

$cp = new Planner(30); $cm = $cp->resource(1);
$cx = $cp->order(0, 4, 100, 99999); $cp->op($cp->option($cx, 1000), $cm, 4, 0);
$cy = $cp->order(0, 5, 500, 99999); $cp->op($cp->option($cy, 800), $cm, 3, 0);
$cp->op($cp->option($cy, 1500), Planner::NO_RES, 0, 4);
check(abs($cp->solve(20)->objective - 2100) < 1e-9, 'compound move (reorder + reassign)');

$btiny = $sp->solveWithBudget(50, 1); $bfull = $sp->solve(50);
check($btiny->objective >= $bfull->objective - 1e-9 && !in_array(null, $btiny->choice, true), 'budget still gives a valid plan');

// metric laws on random dyadic values (exact in floating point)
$lseed = 7;
$nxt = function (int $m) use (&$lseed): int { $lseed = ($lseed * 1103515245 + 12345) % 2147483648; return $lseed % $m; };
$sample = fn() => new Kpi($nxt(21) * 0.25, (float)$nxt(101), 0.25 * (1 + $nxt(4)), $nxt(5) === 0 ? INF : 1.0 + $nxt(10));
$eq = fn(Kpi $x, Kpi $y) => $x->days === $y->days && $x->eur === $y->eur && $x->pOk === $y->pOk && $x->cap === $y->cap;
$lawsOk = true;
for ($i = 0; $i < 500; $i++) {
    [$a, $b, $c, $d] = [$sample(), $sample(), $sample(), $sample()];
    $lawsOk = $lawsOk && $eq(Kpi::unit()->seq($a), $a) && $eq($a->seq(Kpi::unit()), $a)
        && $eq($a->seq($b)->seq($c), $a->seq($b->seq($c)))
        && $eq($a->par($b)->par($c), $a->par($b->par($c))) && $eq($a->par($b), $b->par($a))
        && $a->leq($a) && (!($a->leq($b) && $b->leq($c)) || $a->leq($c))
        && (!$a->leq($b) || ($a->seq($c)->leq($b->seq($c)) && $c->seq($a)->leq($c->seq($b)) && $a->par($c)->leq($b->par($c))))
        && $a->leq($a->seq($b))
        && $a->seq($c)->par($b->seq($d))->leq($a->par($b)->seq($c->par($d)));
}
check($lawsOk, 'metric laws (monoids, preorder, monotonicity, lax interchange)');
