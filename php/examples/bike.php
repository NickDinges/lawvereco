<?php
// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * Example: bike frame assembly (pilot scenario). All partners, prices and times are FICTITIOUS.
 *
 * Bill of materials per assembly: 1 tube (CFRP or Al), 2 dropouts (Al), plus 1 bonding jig
 * → assembly at an ISO 9001 partner → shipped to the customer.
 *
 * Pipeline: 1 find candidates, 2 availability (cache), 3 hand-overs, 4 zones,
 * 5 pricing (set-up costs), 6 combining (combined shipping), 7 capacity planning across multiple orders.
 *
 * Run: php examples/bike.php
 */

declare(strict_types=1);
require __DIR__ . '/../src/autoload.php';

use Lawvereco\{Category, CategoryException, Kpi, Tropical, NetworkBuilder, Network, Solve, Planner, Plan};

const RAW = 0, MACHINED = 1, FINISHED = 2, INSPECTED = 3;  // manufacturing states
const EU = 1, NATO = 2;                          // zones
const MARKET = 0, CUSTOMER = 8;
const TUBE = 0, DROPOUT = 1, JIG = 2;
const MATERIAL = 0, PROCESS = 1, TRANSPORT = 2;
const OK = 0, CAPABILITY = 1, CERTIFICATE = 2, HANDOVER = 3, ZONE = 4;
const ASSEMBLY_SITES = [1, 4, 7];
const ASSEMBLY_CAP = 50.0;   // assemblies per week
const REJECT_PENALTY = 100000.0;
const HORIZON = 120;

// Partner: [name, country, zone, ISO 9001, NDA, utilisation from the availability cache]
const PARTNERS = [
    ['Material market', '--', EU | NATO, true, true, 0.0],
    ['Alpha Milling', 'DE', EU | NATO, true, true, 0.5],
    ['Beta Composites', 'DE', EU | NATO, true, true, 0.3],
    ['Gamma Machining', 'PL', EU | NATO, true, true, 0.3],
    ['Delta Finishing', 'DE', EU | NATO, true, true, 0.4],
    ['Epsilon Precision', 'CH', 0, true, true, 0.2],
    ['Zeta Print', 'DE', EU | NATO, false, true, 0.3],
    ['Eta Works', 'DE', EU | NATO, true, false, 0.1],
    ['Customer (pilot)', 'DE', EU | NATO, true, true, 0.0],
];
// Parts: [name, pieces per assembly (0 = one piece once), target state, ISO 9001 required, EU-only]
const PARTS = [
    ['Tube', 1, INSPECTED, true, true],
    ['Dropout', 2, INSPECTED, true, true],
    ['Bonding jig', 0, MACHINED, false, false],
];
// Orders: [name, assemblies, due (day), penalty € per day late]
const ORDERS = [
    ['A1 Pilot batch', 20, 26, 800],
    ['A2 City bikes', 30, 30, 500],
    ['A3 Rush order', 10, 20, 2000],
    ['A4 Series', 40, 42, 300],
    ['A5 Spare parts', 15, 28, 600],
];

/** Pads text to a width (per character, correct for non-ASCII letters). */
function pad(string $s, int $w, bool $left = true): string
{
    return mb_str_pad($s, $w, ' ', $left ? STR_PAD_RIGHT : STR_PAD_LEFT);
}

/** Number without decimals if it is integral (20.0 → "20"). */
function num(float $x): string
{
    return floor($x) == $x ? (string)(int)$x : (string)$x;
}

function bit(int $i): int
{
    return 1 << $i;
}

/** Transport between two locations: [days, € per shipment, reliability] */
function leg(int $a, int $b): array
{
    $la = PARTNERS[$a][1];
    $lb = PARTNERS[$b][1];
    if ($a === $b) return [0.0, 0.0, 1.0];
    if ($la === 'CH' || $lb === 'CH') return [3.0, 320.0, 0.98];
    if ($la === $lb || $la === '--') return [1.0, 120.0, 0.995];
    return [2.0, 220.0, 0.99];
}

/** Step: [kind, name, a, b, from, to, parts, unit, setup, days, p, cap] as an associative array */
function makeSteps(): array
{
    $v = [];
    $mat = function (int $at, string $name, int $ps, float $unit) use (&$v) {
        $v[] = ['kind' => MATERIAL, 'name' => "Material $name", 'a' => MARKET, 'b' => $at, 'from' => RAW, 'to' => RAW,
            'parts' => $ps, 'unit' => $unit, 'setup' => 0.0, 'days' => 2.0, 'p' => 0.995, 'cap' => INF];
    };
    $pr = function (int $at, string $name, int $from, int $to, int $ps, float $unit, float $setup, float $days, float $p, float $cap) use (&$v) {
        $v[] = ['kind' => PROCESS, 'name' => $name, 'a' => $at, 'b' => $at, 'from' => $from, 'to' => $to,
            'parts' => $ps, 'unit' => $unit, 'setup' => $setup, 'days' => $days, 'p' => $p, 'cap' => $cap];
    };
    $mat(1, 'Al 7075', bit(TUBE) | bit(DROPOUT), 25);
    $mat(3, 'Al 7075', bit(TUBE) | bit(DROPOUT) | bit(JIG), 25);
    $mat(5, 'Al 7075', bit(TUBE) | bit(DROPOUT), 25);
    $mat(2, 'CFRP prepreg', bit(TUBE), 60);
    $mat(6, 'PA12 powder', bit(JIG), 30);
    $pr(1, 'Milling Al tube', RAW, MACHINED, bit(TUBE), 85, 600, 3, 0.97, 40);
    $pr(3, 'Milling Al tube', RAW, MACHINED, bit(TUBE), 60, 400, 4, 0.95, 30);
    $pr(5, 'Milling Al tube', RAW, MACHINED, bit(TUBE), 70, 500, 2, 0.99, 60);
    $pr(2, 'Laminating CFRP tube', RAW, FINISHED, bit(TUBE), 140, 900, 3, 0.995, 40);
    $pr(1, 'Milling dropout', RAW, MACHINED, bit(DROPOUT), 22, 350, 2, 0.98, 120);
    $pr(3, 'Milling dropout', RAW, MACHINED, bit(DROPOUT), 15, 300, 3, 0.96, 80);
    $pr(5, 'Milling dropout', RAW, MACHINED, bit(DROPOUT), 18, 250, 1, 0.99, 200);
    $hb = bit(TUBE) | bit(DROPOUT);
    $pr(3, 'Anodising', MACHINED, FINISHED, $hb, 12, 150, 2, 0.99, 200);
    $pr(4, 'Anodising', MACHINED, FINISHED, $hb, 15, 120, 1, 0.995, 300);
    $pr(4, 'Inspection (CT + dimensional)', FINISHED, INSPECTED, $hb, 8, 200, 1, 0.99, 500);
    $pr(5, 'Inspection (CT + dimensional)', FINISHED, INSPECTED, $hb, 6, 150, 1, 0.995, 500);
    $pr(6, 'Inspection (visual)', FINISHED, INSPECTED, $hb, 4, 80, 1, 0.98, 500);
    $pr(7, 'Inspection (CT + dimensional)', FINISHED, INSPECTED, $hb, 5, 100, 1, 0.99, 500);
    $pr(6, 'Printing jig (3D)', RAW, MACHINED, bit(JIG), 240, 50, 1, 0.99, 10);
    $pr(3, 'Milling jig', RAW, MACHINED, bit(JIG), 400, 200, 4, 0.99, 5);
    foreach ([MACHINED, FINISHED, INSPECTED] as $s) {
        for ($a = 1; $a < CUSTOMER; $a++) {
            for ($b = 1; $b < CUSTOMER; $b++) {
                if ($a === $b) continue;
                [$d, $e, $p] = leg($a, $b);
                $v[] = ['kind' => TRANSPORT, 'name' => 'Shipping', 'a' => $a, 'b' => $b, 'from' => $s, 'to' => $s,
                    'parts' => 0xFFFFFFFF, 'unit' => $e, 'setup' => 0.0, 'days' => $d, 'p' => $p, 'cap' => INF];
            }
        }
    }
    return $v;
}

$STEPS = makeSteps();

function qty(int $pi, float $assemblies): float
{
    return PARTS[$pi][1] > 0 ? PARTS[$pi][1] * $assemblies : 1.0;
}

/** Step 2: convert availability from the cache into metrics. */
function kpi(array $s, float $q, float $assemblies): Kpi
{
    if ($s['kind'] === MATERIAL) return new Kpi($s['days'], $s['unit'] * $q, $s['p'], $s['cap']);
    if ($s['kind'] === TRANSPORT) return new Kpi($s['days'], $s['unit'], $s['p'], $s['cap']);
    $load = PARTNERS[$s['a']][5];
    $queue = 10 * $load * $load * $load;
    $prod = 7 * $q / $s['cap'];
    return new Kpi($s['days'] + $prod + $queue, $s['unit'] * $q, $s['p'] * (1 - 0.15 * $load * $load), $s['cap'] / ($q / $assemblies));
}

/** Steps 3 + 4: constraints. OK or the reason. */
function check(array $s, int $pi): int
{
    [, , , $iso9001, $euOnly] = PARTS[$pi];
    if (($s['parts'] & bit($pi)) === 0) return CAPABILITY;
    $pa = PARTNERS[$s['a']];
    $pb = PARTNERS[$s['b']];
    if ($euOnly && (($pa[2] & EU) === 0 || ($pb[2] & EU) === 0)) return ZONE; // EU-only sourcing rule
    if ($s['kind'] === PROCESS && $iso9001 && !$pa[3]) return CERTIFICATE;
    if ($s['kind'] === TRANSPORT && $s['a'] !== $s['b'] && !($pa[4] && $pb[4])) return HANDOVER;
    return OK;
}

function buildNet(Category $states, callable $f): Network
{
    global $STEPS;
    $b = new NetworkBuilder($states, count(PARTNERS));
    foreach ($STEPS as $i => $s) {
        if ($s['kind'] === PROCESS) $b->step($s['from'], $s['to'], $s['a'], $f($s), $i);
        else $b->transport($s['from'], $s['a'], $s['b'], $f($s), $i);
    }
    return $b->build();
}

/** Bundling: the same shipment (start → destination) for several parts is paid only once. */
function savings(array $pick): float
{
    global $STEPS;
    $legs = [];
    foreach ($pick as $c) {
        foreach ($c['steps'] as $t) {
            if ($STEPS[$t]['kind'] === TRANSPORT) $legs[] = [$STEPS[$t]['a'], $STEPS[$t]['b']];
        }
    }
    sort($legs);
    $sum = 0.0;
    for ($i = 1; $i < count($legs); $i++) {
        if ($legs[$i] === $legs[$i - 1]) $sum += leg(...$legs[$i])[1];
    }
    return $sum;
}

function assemblyKpi(float $assemblies): Kpi
{
    return new Kpi(2 + 7 * $assemblies / ASSEMBLY_CAP, 30 * $assemblies + 300, 0.99, ASSEMBLY_CAP);
}

/** Steps 1–6 for $assemblies assemblies; offers [value, site, parts] sorted by days. */
function offers(Category $states, float $assemblies, bool $log): array
{
    global $STEPS;
    $fronts = [];  // [part][assembly site] → list of ['value' => Kpi, 'steps' => int[]]
    $labels = 0;
    foreach (PARTS as $pi => $part) {
        $q = qty($pi, $assemblies);
        $net = buildNet($states, fn($s) => kpi($s, $q, $assemblies));
        $fr = Solve::paretoSearch($net, [[$net->node(RAW, MARKET), Kpi::unit()]], fn($e) => check($STEPS[$e->tag], $pi) === OK, 64);
        $labels += $fr->labelsCreated();
        foreach (ASSEMBLY_SITES as $m) {
            $priced = [];
            foreach ($fr->at($net->node($part[2], $m)) as $c) {
                $tags = array_map(fn($e) => $net->edges[$e]->tag, $c->path);
                $v = $c->value;
                foreach ($tags as $t) $v = $v->seq(Kpi::cost($STEPS[$t]['setup'])); // set-up costs
                Solve::paretoInsert($priced, $v, $tags);
            }
            $fronts[$pi][] = array_map(fn($x) => ['value' => $x[0], 'steps' => $x[1]], $priced);
        }
    }
    if ($log) {
        echo "\nSearch: $labels labels created\n";
        $q = qty(TUBE, $assemblies);
        $net = buildNet($states, fn($s) => new Tropical(kpi($s, $q, $assemblies)->days));
        $t = Solve::paretoSearch($net, [[$net->node(RAW, MARKET), Tropical::unit()]], fn($e) => check($STEPS[$e->tag], TUBE) === OK, 64)
            ->at($net->node(INSPECTED, 4));
        $kf = $fronts[TUBE][1];
        printf("Tube → Delta Finishing: shortest path (Tropical) = %.1f days, 1 solution; Kpi Pareto front = %d solutions, fastest %.1f days\n",
            $t[0]->value->value, count($kf), min(array_map(fn($c) => $c['value']->days, $kf)));
    }

    $front = [];
    foreach (ASSEMBLY_SITES as $mi => $m) {
        $pm = PARTNERS[$m];
        if (!$pm[3] || !$pm[4]) {
            if ($log) echo 'Assembly site ' . pad($pm[0], 18) . " rejected (ISO 9001/NDA missing)\n";
            continue;
        }
        $opts = array_map(fn($pi) => $fronts[$pi][$mi], array_keys(PARTS));
        [$d, $e, $p] = leg($m, CUSTOMER);
        $shipping = new Kpi($d, $e, $p, INF);
        $res = Solve::combine($opts, 1000000, function (array $pick) use ($assemblies, $shipping) {
            $v = $pick[0]['value'];
            foreach (array_slice($pick, 1) as $c) $v = $v->par($c['value']);
            return $v->seq(Kpi::cost(-savings($pick)))->seq(assemblyKpi($assemblies))->seq($shipping);
        });
        foreach ($res as [$v, $ch]) {
            $parts = [];
            foreach ($ch as $pi => $ci) $parts[] = $opts[$pi][$ci];
            Solve::paretoInsert($front, $v, ['value' => $v, 'site' => $m, 'parts' => $parts]);
        }
    }
    $out = array_map(fn($x) => $x[1], $front);
    usort($out, fn($a, $b) => $a['value']->days <=> $b['value']->days);
    return $out;
}

function describe(array $c): string
{
    global $STEPS;
    $ps = [];
    foreach ($c['steps'] as $t) {
        if ($STEPS[$t]['kind'] === PROCESS) $ps[] = $STEPS[$t]['name'] . ' @ ' . PARTNERS[$STEPS[$t]['a']][0];
    }
    return implode(' → ', $ps);
}

function brief(array $c): string
{
    global $STEPS;
    foreach ($c['steps'] as $t) {
        $s = $STEPS[$t];
        if ($s['kind'] === PROCESS) return (str_contains($s['name'], 'CFRP') ? 'CFRP' : 'Al') . ' @ ' . PARTNERS[$s['a']][0];
    }
    return '';
}

function fmtK(Kpi $k): string
{
    return sprintf('%5.1f days | %6.0f € | reliability %4.1f %% | bottleneck %3.0f asm/week', $k->days, $k->eur, 100 * $k->pOk, $k->cap);
}

// ── Step 7: capacity planning ──

function family(string $name): string
{
    return explode(' ', $name)[0];
}

/** Machine group = (partner, process family); capacity 1 machine-day per day minus base load. */
function resources(Planner $p): array
{
    global $STEPS;
    $ids = [];
    $names = [];
    $keys = [];
    foreach ($STEPS as $s) if ($s['kind'] === PROCESS) $keys[] = [$s['a'], family($s['name'])];
    foreach (ASSEMBLY_SITES as $m) $keys[] = [$m, 'Assembly'];
    foreach ($keys as [$partner, $v]) {
        $k = "$partner/$v";
        if (!isset($ids[$k])) {
            $ids[$k] = $p->resource(1 - PARTNERS[$partner][5]);
            $names[] = PARTNERS[$partner][0] . " / $v";
        }
    }
    return [$ids, $names];
}

/** Offer → planning option (DAG of operations). */
function asOption(Planner $p, array $ids, int $order, float $assemblies, array $a): void
{
    global $STEPS;
    $opt = $p->option($order, $a['value']->eur);
    $ends = [];
    foreach ($a['parts'] as $pi => $c) {
        $q = qty($pi, $assemblies);
        $delay = 0.0;
        $prev = [];
        foreach ($c['steps'] as $t) {
            $s = $STEPS[$t];
            if ($s['kind'] === PROCESS) {
                $prev = [$p->op($opt, $ids[$s['a'] . '/' . family($s['name'])], 7 * $q / $s['cap'], $delay + $s['days'], $prev)];
                $delay = 0.0;
            } else {
                $delay += $s['days'];
            }
        }
        $ends[] = $delay > 0 ? $p->op($opt, Planner::NO_RES, 0, $delay, $prev) : $prev[0];
    }
    $mo = $p->op($opt, $ids[$a['site'] . '/Assembly'], 7 * $assemblies / ASSEMBLY_CAP, 2, $ends);
    $p->op($opt, Planner::NO_RES, 0, leg($a['site'], CUSTOMER)[0], [$mo]);
}

function report(string $title, Planner $p, Plan $plan, array $catalog): void
{
    echo "\n$title\n";
    echo "  Order                Asm    Due  | Tube                    | Assembly site     | finish   late       cost\n";
    $cost = $lateness = $penalty = 0.0;
    foreach (ORDERS as $o => [$name, $assemblies, $due, $pen]) {
        $x = $plan->choice[$o];
        if ($x === null) {
            printf("  %s %3s %6.0f  | rejected\n", pad($name, 20), num($assemblies), $due);
            continue;
        }
        $offs = $catalog[$o][array_search($x, $p->optionsOf($o), true)];
        $late = $plan->lateness($p, $o);
        $c = $p->optionCost($x);
        $cost += $c;
        $lateness += $late;
        $penalty += $late * $pen;
        printf("  %s %3s %6.0f  | %s | %s | %5.1f %6.1f d %9.0f €\n", pad($name, 20), num($assemblies), $due,
            pad(brief($offs['parts'][TUBE]), 23), pad(PARTNERS[$offs['site']][0], 17), $plan->finish[$o], $late, $c);
    }
    printf("  Total: cost %.0f €, lateness %.1f days, penalties %.0f €, objective %.0f €\n", $cost, $lateness, $penalty, $plan->objective);
}

// ───────── Main ─────────
$states = Category::chain(4);  // raw → machined → surface-finished → inspected
$states->verify();

try {
    (new NetworkBuilder($states, 1))->step(INSPECTED, FINISHED, 0, Kpi::unit(), 0);
} catch (CategoryException $e) {
    echo "Type check 'anodising after inspection' (inspected → surface-finished): {$e->getMessage()}\n\n";
}

echo "== Constraints (steps 3 + 4) ==\n";
foreach (PARTS as $pi => $part) {
    $c = array_fill(0, 5, 0);
    foreach ($STEPS as $s) $c[check($s, $pi)]++;
    printf("%s excluded: %3d capability, %3d certificate, %3d hand-over (NDA), %3d zone\n", pad($part[0], 17), $c[1], $c[2], $c[3], $c[4]);
}

$assemblies = 20.0;
$front = offers($states, $assemblies, true);
printf("\n== Pareto front: %d offers for %s bike frames ==\n", count($front), num($assemblies));
echo " #  Days      EUR  Rel.  | Tube                    | Dropout                 | Assembly site\n";
foreach ($front as $i => $a) {
    $v = $a['value'];
    printf("%2d %5.1f %8.0f %4.1f%% | %s | %s | %s\n", $i + 1, $v->days, $v->eur, 100 * $v->pOk,
        pad(brief($a['parts'][TUBE]), 23), pad(brief($a['parts'][DROPOUT]), 23), PARTNERS[$a['site']][0]);
}
$best = function (callable $key) use ($front): int {
    $b = 0;
    foreach ($front as $i => $a) if ($key($a['value']) < $key($front[$b]['value'])) $b = $i;
    return $b;
};
foreach ([['Fastest', $best(fn($k) => $k->days)], ['Cheapest', $best(fn($k) => $k->eur)], ['Most reliable', $best(fn($k) => -$k->pOk)]] as [$title, $i]) {
    $a = $front[$i];
    printf("\n%s (No. %d): %s\n", $title, $i + 1, fmtK($a['value']));
    foreach ($a['parts'] as $pi => $c) echo '  ' . pad(PARTS[$pi][0], 17) . ' ' . describe($c) . "\n";
    echo '  ' . pad('Assembly', 17) . ' Bonding @ ' . PARTNERS[$a['site']][0] . ' → shipped to ' . PARTNERS[CUSTOMER][0] . "\n";
    $e = savings($a['parts']);
    if ($e > 0) printf("  %s %.0f € saved by combined shipping\n", pad('Bundling', 17), $e);
}

// Step 7: several orders compete for the same capacities
printf("\n\n== Step 7: capacity planning across %d orders ==\n", count(ORDERS));
$p = new Planner(HORIZON);
[$ids, $names] = resources($p);
$autoclave = $ids['2/Laminating'];  // availability cache: maintenance
$p->reserve($autoclave, 3, 10, 1.0);
printf("%d machine groups, maintenance: %s blocked on days 3–10\n", count($names), $names[$autoclave]);

$catalog = [];
foreach (ORDERS as [$name, $asm, $due, $pen]) {
    $o = $p->order(0, $due, $pen, REJECT_PENALTY);
    $offs = offers($states, (float)$asm, false);
    foreach ($offs as $x) asOption($p, $ids, $o, (float)$asm, $x);
    printf("  %s %3s asm, due day %2s, %4.0f €/day late: %d offers\n", pad($name, 20), num($asm), num($due), $pen, count($offs));
    $catalog[] = $offs;
}

$seq = array_keys(ORDERS);
usort($seq, fn($a, $b) => ORDERS[$a][2] <=> ORDERS[$b][2]);
$naive = $p->evaluate($seq, array_map(fn($o) => $p->optionsOf($o)[0], array_keys(ORDERS)));
report('Naive (every order picks its fastest offer as if it were alone):', $p, $naive, $catalog);

$plan = $p->solve(50);
report('Planned (multi-start heuristic + local search, shared capacities):', $p, $plan, $catalog);
printf("  Savings vs. naive: %.0f €\n", $naive->objective - $plan->objective);

echo "\nMachine-group utilisation on days 0–30 (planned):\n";
$util = [];
foreach ($names as $r => $nm) {
    $c = $p->capacity($r, 0, 30);
    $u = $c > 0 ? $plan->used($r, 0, 30) / $c : 0.0;
    if ($u > 0) $util[] = [$u, $r];
}
usort($util, fn($a, $b) => [$b[0], $a[1]] <=> [$a[0], $b[1]]);
foreach (array_slice($util, 0, 6) as [$u, $r]) printf("  %s %5.1f %%\n", pad($names[$r], 38), 100 * $u);
